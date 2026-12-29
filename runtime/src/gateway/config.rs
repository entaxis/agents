//! Configuration and credential handles live only in this executable.
use agents_runtime::native::{
    Result,
    protocol::{Quote, RouteDetail, price},
    routing::*,
};
use rustix::{
    fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create},
    process::geteuid,
};
use serde::Deserialize;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use zeroize::Zeroizing;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Wire {
    ChatCompletions,
    Responses,
    Messages,
}
impl Wire {
    pub fn path(self) -> &'static str {
        match self {
            Self::ChatCompletions => "chat/completions",
            Self::Responses => "responses",
            Self::Messages => "messages",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::ChatCompletions => "chat-completions",
            _ => self.path(),
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Credential {
    Keychain { service: String, account: String },
    File { path: PathBuf },
    Local,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upstream {
    pub name: String,
    pub base_url: String,
    pub wire: Wire,
    credential: Credential,
    #[serde(skip)]
    pub secret: Option<Zeroizing<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provider {
    pub slug: String,
    pub name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Route {
    pub alias: String,
    pub model: String,
    pub upstreams: Vec<String>,
    pub limit: i64,
    pub context: i64,
    pub output: i64,
    pub prompt_micros_per_million: i64,
    pub completion_micros_per_million: i64,
    pub provider: Option<Provider>,
    /// How much the model may think. Absent sends nothing about it.
    pub effort: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub version: u8,
    pub upstreams: Vec<Upstream>,
    pub routes: Vec<Route>,
    #[serde(skip)]
    revision: i64,
}

fn private_file(path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| "credential-unavailable")?;
    let m = file.metadata().map_err(|_| "credential-unavailable")?;
    if !path.is_absolute()
        || !m.is_file()
        || m.uid() != geteuid().as_raw()
        || m.mode() & 0o077 != 0
        || m.nlink() != 1
    {
        return Err("private-credential-file-required".into());
    }
    Ok(file)
}

fn keychain(service: &str, account: &str) -> Result<File> {
    if !label(service) || !label(account) {
        return Err("invalid-keychain-reference".into());
    }
    let mut file = File::from(
        memfd_create(
            "model-credential",
            MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
        )
        .map_err(|_| "no-private-credential-file")?,
    );
    let mut child = Command::new("/usr/bin/secret-tool");
    child.env_clear();
    for var in ["DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR", "HOME"] {
        if let Some(value) = std::env::var_os(var) {
            child.env(var, value);
        }
    }
    let status = child
        .args(["lookup", "service", service, "account", account])
        .stdin(Stdio::null())
        .stdout(Stdio::from(
            file.try_clone().map_err(|_| "keychain-unavailable")?,
        ))
        .stderr(Stdio::null())
        .status()
        .map_err(|_| "secret-tool-unavailable")?;
    if !status.success() {
        return Err("keychain-entry-unavailable".into());
    }
    fcntl_add_seals(
        &file,
        SealFlags::WRITE | SealFlags::SHRINK | SealFlags::GROW | SealFlags::SEAL,
    )
    .map_err(|_| "keychain-seal")?;
    file.rewind().map_err(|_| "keychain-read")?;
    Ok(file)
}

fn label(name: &str) -> bool {
    name.as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && name.len() <= 64
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

impl Upstream {
    pub fn openrouter(&self) -> bool {
        self.base_url == "https://openrouter.ai/api/v1"
    }

    /// The credential as it is, and as JSON writes it inside a string.
    pub fn spellings(&self) -> impl Iterator<Item = Zeroizing<String>> {
        self.secret.iter().flat_map(|key| {
            let mut quoted = Zeroizing::new(String::with_capacity(2 * key.len()));
            for c in key.chars() {
                if matches!(c, '"' | '\\') {
                    quoted.push('\\');
                }
                quoted.push(c);
            }
            [key.clone(), quoted]
        })
    }

    pub fn private_in(&self, text: &str) -> bool {
        self.spellings().any(|key| text.contains(key.as_str()))
    }

    fn validate(&self) -> Result<()> {
        let url = url::Url::parse(&self.base_url).map_err(|_| "invalid-upstream-url")?;
        if !label(&self.name)
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || self.base_url.ends_with('/')
            || url.as_str() != self.base_url
            || !url.has_host()
        {
            return Err("invalid-upstream-url".into());
        }
        let local = matches!(self.credential, Credential::Local);
        if local
            && !(url.scheme() == "http" && matches!(url.host_str(), Some("127.0.0.1" | "[::1]")))
            || !local && url.scheme() != "https"
        {
            return Err("invalid-upstream-transport".into());
        }
        if let Credential::Keychain { service, account } = &self.credential {
            if !label(service) || !label(account) {
                return Err("invalid-keychain-reference".into());
            }
            if service == "entaxis" && account == "openrouter" && !self.openrouter() {
                return Err("openrouter-credential-destination".into());
            }
        }
        if let Credential::File { path } = &self.credential
            && !path.is_absolute()
        {
            return Err("private-credential-file-required".into());
        }
        Ok(())
    }

    fn unlock(&mut self) -> Result<()> {
        let file = match &self.credential {
            Credential::Keychain { service, account } => keychain(service, account)?,
            Credential::File { path } => private_file(path)?,
            Credential::Local => return Ok(()),
        };
        let mut secret = Zeroizing::new(String::new());
        file.take(8193)
            .read_to_string(&mut secret)
            .map_err(|_| "credential-unreadable")?;
        if secret.ends_with('\n') {
            secret.pop();
        }
        if secret.is_empty() || secret.len() > 8191 || !secret.bytes().all(|c| c.is_ascii_graphic())
        {
            return Err("invalid-credential".into());
        }
        self.secret = Some(secret);
        Ok(())
    }

    fn value(&self) -> Val {
        // Only a public binding ID enters the generated routing table.
        record(
            "agentic-dev::Upstream",
            &[
                ("name", text(&self.name)),
                ("base_url", text(&self.base_url)),
                ("credential", text(&self.name)),
                ("wire", member("agentic-dev::Wire", self.wire.label())),
            ],
        )
    }
}

impl Route {
    fn value(&self) -> Val {
        record(
            "agentic-dev::Route",
            &[
                ("alias", text(&self.alias)),
                ("upstreams", strings(&self.upstreams)),
                ("model", text(&self.model)),
                ("limit", V2_Int(self.limit)),
            ],
        )
    }
    pub fn cost(&self, input: i64, output: i64) -> Result<i64> {
        price(
            input,
            output,
            self.prompt_micros_per_million,
            self.completion_micros_per_million,
        )
    }
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        // Open once and read from the same descriptor. `O_NOFOLLOW` keeps a
        // symlink from being swapped in between the metadata check and the
        // read, and `O_NONBLOCK` avoids blocking on anything but a regular
        // file. The descriptor, not the path, is the authority for both.
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
            .map_err(|_| "config-not-found")?;
        let meta = file.metadata().map_err(|_| "config-not-found")?;
        if !meta.is_file()
            || meta.len() > 1024 * 1024
            || meta.mode() & 0o022 != 0
            || (meta.uid() != geteuid().as_raw() && meta.uid() != 0)
        {
            return Err("unsafe-config".into());
        }
        let mut bytes = Vec::new();
        file.take(1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "config-unreadable")?;
        if bytes.len() > 1024 * 1024 {
            return Err("unsafe-config".into());
        }
        let mut cfg: Self = serde_json::from_slice(&bytes).map_err(|_| "bad-config")?;
        cfg.validate()?;
        let mut id = [0; 4];
        getrandom::getrandom(&mut id).map_err(|_| "no-revision")?;
        // At most 2^32. The probe of a worker sends a higher one.
        cfg.revision = i64::from(u32::from_be_bytes(id)) + 1;
        Ok(cfg)
    }

    pub fn unlock(&mut self) -> Result<()> {
        for u in &mut self.upstreams {
            u.unlock()?;
        }
        Ok(())
    }

    pub(super) fn validate(&self) -> Result<()> {
        if self.version != 1
            || self.routes.is_empty()
            || self.routes.len() > 128
            || self.upstreams.len() > 64
        {
            return Err("invalid-routing-table".into());
        }
        for u in &self.upstreams {
            u.validate()?;
        }
        for r in &self.routes {
            if !label(&r.alias)
                || r.context <= r.output
                || r.output <= 0
                || r.context > 4194304
                || r.model.len() > 256
                || !r
                    .model
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-/:".contains(&b))
            {
                return Err("invalid-route".into());
            }
            self.select(&r.alias, &[], 0, 1)?;
            if let Some(effort) = &r.effort {
                if !["none", "low", "high", "max"].contains(&effort.as_str()) {
                    return Err("unknown-effort".into());
                }
                // The messages wire has no such field.
                let mut used = self
                    .upstreams
                    .iter()
                    .filter(|u| r.upstreams.contains(&u.name));
                if used.any(|u| u.wire == Wire::Messages) {
                    return Err("effort-not-on-messages".into());
                }
            }
            let uses_router = self
                .upstreams
                .iter()
                .any(|u| r.upstreams.contains(&u.name) && u.openrouter());
            if uses_router
                && (r
                    .provider
                    .as_ref()
                    .is_none_or(|p| p.name.is_empty() || p.slug.is_empty())
                    || self
                        .upstreams
                        .iter()
                        .any(|u| r.upstreams.contains(&u.name) && !u.openrouter()))
            {
                return Err("openrouter-requires-pinned-provider".into());
            }
            if uses_router
                && (r.model.contains(':')
                    || r.model.split('/').count() != 2
                    || r.model.split('/').any(str::is_empty))
            {
                return Err("openrouter-requires-fixed-model".into());
            }
            if r.limit > 0 && r.limit < r.context {
                return Err("route-limit-below-reservation".into());
            }
            r.cost(r.context, r.output)?;
        }
        Ok(())
    }

    pub fn quote(&self, alias: &str) -> Result<Quote> {
        let (r, _) = self.select(alias, &[], 0, 1)?;
        Ok(Quote {
            alias: r.alias.clone(),
            context: r.context,
            output: r.output,
            ceiling: r.cost(r.context, r.output)?,
            revision: self.revision,
        })
    }

    /// The public side of a route. Its credential and the address of its
    /// provider stay here.
    pub fn detail(&self, alias: &str, used: i64) -> Result<RouteDetail> {
        let (r, _) = self.select(alias, &[], 0, 1)?;
        Ok(RouteDetail {
            alias: r.alias.clone(),
            model: r.model.clone(),
            upstreams: r.upstreams.clone(),
            provider: r.provider.as_ref().map(|p| p.name.clone()),
            prompt: r.prompt_micros_per_million,
            completion: r.completion_micros_per_million,
            limit: r.limit,
            used,
        })
    }

    pub fn select(
        &self,
        alias: &str,
        down: &[String],
        used: i64,
        requested: i64,
    ) -> Result<(&Route, &Upstream)> {
        let routes = V2_ListOf(&self.routes.iter().map(Route::value).collect());
        let upstreams = V2_ListOf(&self.upstreams.iter().map(Upstream::value).collect());
        let choice = V2F_0_agentic_dev__select_route(
            &Map_::default(),
            0,
            &routes,
            &upstreams,
            &text(alias),
            &strings(down),
            &V2_Int(used),
            &V2_Int(requested),
            // No loop calls it here, so no index of a loop is handed on.
            &Default::default(),
        );
        let selected = &*choice.kind == b"variant"
            && (choice.n == V2_MemberNumber(&key("agentic-dev::RouteDecision.selected"))
                || &*choice.s == b"agentic-dev::RouteDecision.selected");
        if !selected {
            return Err(match decode::<String>(&choice)?.as_str() {
                "modelUnknown" => "model-unknown",
                "noUpstream" => "no-upstream",
                "overLimit" => "over-limit",
                "duplicateRoute" => "duplicate-route",
                "duplicateUpstream" => "duplicate-upstream",
                "unknownUpstream" => "unknown-upstream",
                _ => "invalid-routing",
            }
            .into());
        }
        let result = V2_Payload(&choice);
        let upstream: String = decode(&V2_MemberOf(&result, &key("upstream")))?;
        let model: String = decode(&V2_MemberOf(&result, &key("model")))?;
        let wire: String = decode(&V2_MemberOf(&result, &key("wire")))?;
        let route = self
            .routes
            .iter()
            .find(|r| r.alias == alias && r.model == model)
            .ok_or("lost-route")?;
        let selected = self
            .upstreams
            .iter()
            .find(|u| u.name == upstream && u.wire.label() == wire)
            .ok_or("lost-upstream")?;
        Ok((route, selected))
    }
}
