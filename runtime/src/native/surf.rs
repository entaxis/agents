//! Spec-governed web browsing adapter backed by Entaxis `surf` and `surf-agent`.
//! Pure URL and action rules live in `runtime/native/policy.spec`.
use super::{policy, protocol::ExtraTool as McpExtraTool};
use serde_json::{Value, json};
use std::{
    env,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
};

pub const MAX_SURF_OUTPUT_BYTES: usize = 64 * 1024;
pub const DEFAULT_SURF_TIMEOUT_SECS: u64 = 30;

static BROWSE_ENABLED: AtomicBool = AtomicBool::new(false);

/// Whether model-callable `surf__*` browsing tools are enabled (`--browse` or `/browse on`).
pub fn browse_enabled() -> bool {
    BROWSE_ENABLED.load(Ordering::Acquire)
}

/// Enable or disable model-callable `surf__*` browsing tools.
pub fn set_browse_enabled(enabled: bool) {
    BROWSE_ENABLED.store(enabled, Ordering::Release);
}

/// A live `surf-agent` browser session whose token stays in memory only.
#[derive(Debug)]
pub struct SurfSession {
    id: String,
    token: String,
    closed: bool,
}

impl SurfSession {
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Start a new `surf-agent` session, optionally loading `url` as Markdown.
    pub fn open(url: Option<&str>) -> Result<(Self, String), String> {
        if !policy::surf_action_allowed("open") {
            return Err("surf-action-denied:open".into());
        }
        let mut args: Vec<&str> = vec!["open"];
        if let Some(u) = url {
            if !policy::surf_url_allowed(u) {
                return Err(format!("surf-url-denied:{u}"));
            }
            args.push(u);
            args.push("--as");
            args.push("markdown");
        }
        let raw = run_bin("surf-agent", &args, None, None)?;
        let (id, token, redacted) = parse_open_output(&raw)?;
        Ok((
            Self {
                id,
                token,
                closed: false,
            },
            redacted,
        ))
    }

    fn call(
        &self,
        action: &str,
        extra_args: &[&str],
        stdin_data: Option<&str>,
    ) -> Result<String, String> {
        if !policy::surf_action_allowed(action) {
            return Err(format!("surf-action-denied:{action}"));
        }
        let mut args = Vec::with_capacity(1 + extra_args.len());
        args.push(action);
        args.extend_from_slice(extra_args);
        run_bin(
            "surf-agent",
            &args,
            Some((&self.id, &self.token)),
            stdin_data,
        )
    }

    pub fn go(&self, url: &str) -> Result<String, String> {
        if !policy::surf_url_allowed(url) {
            return Err(format!("surf-url-denied:{url}"));
        }
        self.call("go", &[url, "--as", "markdown"], None)
    }

    pub fn look(&self) -> Result<String, String> {
        self.call("look", &["--as", "markdown"], None)
    }

    pub fn follow(&self, handle: &str) -> Result<String, String> {
        self.call("follow", &[handle], None)
    }

    pub fn fill(&self, handle: &str, value: &str) -> Result<String, String> {
        self.call("fill", &[handle, "-"], Some(value))
    }

    pub fn pick(&self, handle: &str, option: &str) -> Result<String, String> {
        self.call("pick", &[handle, "--", option], None)
    }

    pub fn press(&self, handle: &str) -> Result<String, String> {
        self.call("press", &[handle], None)
    }

    pub fn back(&self) -> Result<String, String> {
        self.call("back", &[], None)
    }

    pub fn forward(&self) -> Result<String, String> {
        self.call("forward", &[], None)
    }

    pub fn log(&self) -> Result<String, String> {
        self.call("log", &[], None)
    }

    pub fn close(mut self) -> Result<String, String> {
        self.closed = true;
        self.call("close", &[], None)
    }
}

impl Drop for SurfSession {
    fn drop(&mut self) {
        if !self.closed {
            let _ = self.call("close", &[], None);
        }
    }
}

/// One-shot page fetch via `surf <url> --as markdown` (no daemon session needed).
pub fn fetch_markdown(url: &str) -> Result<String, String> {
    if !policy::surf_action_allowed("fetch") {
        return Err("surf-action-denied:fetch".into());
    }
    if !policy::surf_url_allowed(url) {
        return Err(format!("surf-url-denied:{url}"));
    }
    run_bin("surf", &[url, "--as", "markdown"], None, None)
}

/// Dispatch an interactive `/browse` or `/surf` command against an optional session.
pub fn dispatch_command(session: &mut Option<SurfSession>, input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed == "on" {
        set_browse_enabled(true);
        return Ok(
            "Model browsing (--browse) is ON. Every surf tool call requires Ctrl+Y approval."
                .into(),
        );
    }
    if trimmed == "off" {
        set_browse_enabled(false);
        return Ok("Model browsing (--browse) is OFF.".into());
    }
    if trimmed.is_empty() {
        let model_state = if browse_enabled() { "ON" } else { "OFF" };
        return Ok(match session.as_ref() {
            Some(s) => format!(
                "surf session {} active · model browsing: {model_state} · commands: /browse on|off, go <url>, look, follow <h>, fill <h> <v>, press <h>, back, forward, log, close",
                s.id()
            ),
            None => format!(
                "No surf session open · model browsing: {model_state} · use /browse <url>, /browse open <url>, or /browse on|off"
            ),
        });
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return fetch_markdown(trimmed);
    }
    let mut parts = trimmed.splitn(3, char::is_whitespace);
    let action = parts.next().unwrap_or_default();
    let arg1 = parts.next().map(str::trim).filter(|s| !s.is_empty());
    let arg2 = parts.next().map(str::trim).filter(|s| !s.is_empty());

    match action {
        "open" => {
            if let Some(old) = session.take() {
                let _ = old.close();
            }
            let (new_session, output) = SurfSession::open(arg1)?;
            *session = Some(new_session);
            Ok(output)
        }
        "close" => match session.take() {
            Some(s) => s.close(),
            None => Ok("No surf session open.".into()),
        },
        "go" => {
            let url = arg1.ok_or("Usage: /browse go <url>")?;
            if let Some(s) = session.as_ref() {
                s.go(url)
            } else {
                let (new_session, output) = SurfSession::open(Some(url))?;
                *session = Some(new_session);
                Ok(output)
            }
        }
        "look" => session
            .as_ref()
            .ok_or_else(|| "No surf session open · use /browse open <url>".to_string())?
            .look(),
        "follow" => {
            let h = arg1.ok_or("Usage: /browse follow <handle>")?;
            session
                .as_ref()
                .ok_or_else(|| "No surf session open · use /browse open <url>".to_string())?
                .follow(h)
        }
        "fill" => {
            let (h, v) = match (arg1, arg2) {
                (Some(h), Some(v)) => (h, v),
                _ => return Err("Usage: /browse fill <handle> <value>".into()),
            };
            session
                .as_ref()
                .ok_or_else(|| "No surf session open · use /browse open <url>".to_string())?
                .fill(h, v)
        }
        "pick" => {
            let (h, opt) = match (arg1, arg2) {
                (Some(h), Some(opt)) => (h, opt),
                _ => return Err("Usage: /browse pick <handle> <option>".into()),
            };
            session
                .as_ref()
                .ok_or_else(|| "No surf session open · use /browse open <url>".to_string())?
                .pick(h, opt)
        }
        "press" => {
            let h = arg1.ok_or("Usage: /browse press <handle>")?;
            session
                .as_ref()
                .ok_or_else(|| "No surf session open · use /browse open <url>".to_string())?
                .press(h)
        }
        "back" => session
            .as_ref()
            .ok_or_else(|| "No surf session open · use /browse open <url>".to_string())?
            .back(),
        "forward" => session
            .as_ref()
            .ok_or_else(|| "No surf session open · use /browse open <url>".to_string())?
            .forward(),
        "log" => session
            .as_ref()
            .ok_or_else(|| "No surf session open · use /browse open <url>".to_string())?
            .log(),
        _ => Err(format!(
            "Unknown /browse action '{action}'. Use /browse <url> or open|go|look|follow|fill|pick|press|back|forward|log|close."
        )),
    }
}

/// Model-callable `ExtraTool` definitions when opt-in `--browse` is enabled.
pub fn extra_tools() -> Vec<McpExtraTool> {
    vec![
        McpExtraTool {
            name: "surf__fetch".into(),
            description: "Fetch an http(s) web URL as Markdown via Entaxis surf. Only use when asked to browse or fetch a web URL.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "url": { "type": "string" } },
                "required": ["url"]
            }),
        },
        McpExtraTool {
            name: "surf__go".into(),
            description: "Open or navigate the surf-agent browser session to an http(s) web URL. Only use when asked to browse a web URL.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "url": { "type": "string" } },
                "required": ["url"]
            }),
        },
        McpExtraTool {
            name: "surf__look".into(),
            description: "Inspect the currently open surf-agent web page after surf__go. Only use during an active web browsing session.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
        },
        McpExtraTool {
            name: "surf__follow".into(),
            description: "Follow a link handle (such as l1) in the active surf-agent session."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": { "handle": { "type": "string" } },
                "required": ["handle"]
            }),
        },
        McpExtraTool {
            name: "surf__fill".into(),
            description: "Fill a form field handle (such as f1) in the active surf-agent session."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "handle": { "type": "string" },
                    "value": { "type": "string" }
                },
                "required": ["handle", "value"]
            }),
        },
        McpExtraTool {
            name: "surf__pick".into(),
            description: "Pick a select option or checkbox state (on/off) by handle in the active surf-agent session."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "handle": { "type": "string" },
                    "option": { "type": "string" }
                },
                "required": ["handle", "option"]
            }),
        },
        McpExtraTool {
            name: "surf__press".into(),
            description: "Press a button handle (such as b1) in the active surf-agent session."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": { "handle": { "type": "string" } },
                "required": ["handle"]
            }),
        },
        McpExtraTool {
            name: "surf__back".into(),
            description: "Navigate back in the active surf-agent session.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
        },
        McpExtraTool {
            name: "surf__close".into(),
            description: "Close the active surf-agent session.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
        },
    ]
}

/// Parse `surf-agent open` output into `(session_id, token, redacted_output)`.
pub fn parse_open_output(raw: &str) -> Result<(String, String, String), String> {
    let mut id: Option<String> = None;
    let mut token: Option<String> = None;
    let mut kept = Vec::new();
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("surf 1 session ")
            && let Some(found) = rest.split_whitespace().next()
        {
            id = Some(found.to_string());
            kept.push(line);
        } else if let Some(rest) = line.strip_prefix("token ") {
            let tok = rest.trim();
            if !tok.is_empty() {
                token = Some(tok.to_string());
            }
        } else {
            kept.push(line);
        }
    }
    let id = id.ok_or("surf-open-missing-session")?;
    let token = token.ok_or("surf-open-missing-token")?;
    Ok((id, token, kept.join("\n")))
}

/// Whether `surf` is installed and reachable (via `$SURF_BIN`, sibling binary, or `PATH`).
pub fn surf_available() -> bool {
    let bin = find_bin("surf");
    if bin.components().count() > 1 {
        return bin.is_file();
    }
    env::var_os("PATH")
        .is_some_and(|paths| env::split_paths(&paths).any(|dir| dir.join(&bin).is_file()))
}

fn find_bin(name: &str) -> PathBuf {
    let env_key = if name == "surf" {
        "SURF_BIN"
    } else {
        "SURF_AGENT_BIN"
    };
    if let Ok(explicit) = env::var(env_key)
        && !explicit.trim().is_empty()
    {
        return PathBuf::from(explicit);
    }
    if let Ok(exe) = env::current_exe() {
        let sibling = exe.with_file_name(name);
        if sibling.is_file() {
            return sibling;
        }
    }
    PathBuf::from(name)
}

fn wait_with_timeout(
    child: &mut std::process::Child,
    timeout: std::time::Duration,
) -> Result<std::process::ExitStatus, String> {
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("surf timed out after {}s", timeout.as_secs()));
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("surf wait failed: {e}"));
            }
        }
    }
}

/// Copy only safe base variables into `cmd` so host secrets never reach `surf`.
fn apply_isolated_env(cmd: &mut Command) {
    const SAFE_KEYS: [&str; 6] = [
        "PATH",
        "HOME",
        "XDG_RUNTIME_DIR",
        "TMPDIR",
        "LANG",
        "LC_ALL",
    ];
    cmd.env_clear();
    for key in SAFE_KEYS {
        if let Some(value) = env::var_os(key) {
            cmd.env(key, value);
        }
    }
}

fn run_bin(
    name: &str,
    args: &[&str],
    session: Option<(&str, &str)>,
    stdin_data: Option<&str>,
) -> Result<String, String> {
    let bin = find_bin(name);
    let mut cmd = Command::new(&bin);
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(if stdin_data.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
    apply_isolated_env(&mut cmd);
    if let Some((id, token)) = session {
        cmd.env("SURF_SESSION", id).env("SURF_TOKEN", token);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot start {name} ({}): {e}", bin.display()))?;
    if let Some(data) = stdin_data
        && let Some(mut stdin) = child.stdin.take()
    {
        let _ = stdin.write_all(data.as_bytes());
    }
    let mut child_stdout = child.stdout.take();
    let stdout_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = child_stdout.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });
    let mut child_stderr = child.stderr.take();
    let stderr_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = child_stderr.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });
    let status = wait_with_timeout(
        &mut child,
        std::time::Duration::from_secs(DEFAULT_SURF_TIMEOUT_SECS),
    );
    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();
    let status = status?;
    let mut combined = String::from_utf8_lossy(&stdout).into_owned();
    let stderr = String::from_utf8_lossy(&stderr);
    if !stderr.trim().is_empty() {
        if !combined.is_empty() && !combined.ends_with('\n') {
            combined.push('\n');
        }
        combined.push_str(&stderr);
    }
    if combined.len() > MAX_SURF_OUTPUT_BYTES {
        combined.truncate(MAX_SURF_OUTPUT_BYTES);
        combined.push_str("\n(output truncated at 64 KiB)");
    }
    if status.success() {
        Ok(combined.trim_end().to_string())
    } else {
        Err(if combined.trim().is_empty() {
            format!("{name} exited with {}", status)
        } else {
            combined.trim().to_string()
        })
    }
}

/// Helper to read a required string field from JSON tool arguments.
pub fn execute_tool(
    session: &mut Option<SurfSession>,
    name: &str,
    arguments: &Value,
) -> Result<String, String> {
    let field = |k: &str| {
        arguments
            .get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("missing required field '{k}' for {name}"))
    };
    match name {
        "surf__fetch" => fetch_markdown(field("url")?),
        "surf__go" => dispatch_command(session, &format!("go {}", field("url")?)),
        "surf__look" => dispatch_command(session, "look"),
        "surf__follow" => dispatch_command(session, &format!("follow {}", field("handle")?)),
        "surf__fill" => dispatch_command(
            session,
            &format!("fill {} {}", field("handle")?, field("value")?),
        ),
        "surf__pick" => dispatch_command(
            session,
            &format!("pick {} {}", field("handle")?, field("option")?),
        ),
        "surf__press" => dispatch_command(session, &format!("press {}", field("handle")?)),
        "surf__back" => dispatch_command(session, "back"),
        "surf__close" => dispatch_command(session, "close"),
        _ => Err(format!("unknown surf tool: {name}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surf_parse_open_redacts_token() {
        let raw = "surf 1 session abc-123 open\ntoken secret-tok-999\npage 200 \"text/html\" \"https://example.org/\" \"Example\"\n";
        let (id, tok, redacted) = parse_open_output(raw).unwrap();
        assert_eq!(id, "abc-123");
        assert_eq!(tok, "secret-tok-999");
        assert!(!redacted.contains("secret-tok-999"));
        assert!(redacted.contains("Example"));
    }

    #[test]
    fn surf_session_closes_on_drop() {
        // A session already marked closed drops without touching `surf-agent`.
        let session = SurfSession {
            id: "s1".into(),
            token: "t1".into(),
            closed: true,
        };
        assert_eq!(session.id(), "s1");
        drop(session);
    }

    #[test]
    fn surf_policy_rejects_bad_urls() {
        assert!(fetch_markdown("file:///etc/passwd").is_err());
        assert!(fetch_markdown("https://example.org/bad url").is_err());
    }

    #[test]
    fn surf_wait_times_out_cleanly() {
        let mut child = Command::new("/bin/sleep").arg("5").spawn().unwrap();
        let err = wait_with_timeout(&mut child, std::time::Duration::from_millis(100)).unwrap_err();
        assert!(err.contains("timed out"), "unexpected error: {err}");
    }

    #[test]
    fn surf_extra_tools_list_actions() {
        let names: Vec<String> = extra_tools().into_iter().map(|t| t.name).collect();
        assert!(names.contains(&"surf__fetch".to_string()));
        assert!(names.contains(&"surf__go".to_string()));
        assert!(names.contains(&"surf__follow".to_string()));
        assert!(names.contains(&"surf__pick".to_string()));
    }

    #[test]
    fn surf_run_bin_isolates_secret_env() {
        let mut cmd = Command::new("/bin/sh");
        cmd.env("OPENROUTER_API_KEY", "leak")
            .arg("-c")
            .arg("printf '%s' \"${OPENROUTER_API_KEY:-clean}\"");
        apply_isolated_env(&mut cmd);
        let out = cmd.output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "clean");
    }

    #[test]
    fn surf_dispatch_handles_toggle_and_status() {
        let mut session = None;
        let status = dispatch_command(&mut session, "").unwrap();
        assert!(status.contains("No surf session open"));
        assert!(status.contains("model browsing: OFF"));
        let on = dispatch_command(&mut session, "on").unwrap();
        assert!(on.contains("is ON"));
        assert!(browse_enabled());
        let off = dispatch_command(&mut session, "off").unwrap();
        assert!(off.contains("is OFF"));
        assert!(!browse_enabled());
        let closed = dispatch_command(&mut session, "close").unwrap();
        assert_eq!(closed, "No surf session open.");
        let err = dispatch_command(&mut session, "bogus").unwrap_err();
        assert!(err.contains("Unknown /browse action 'bogus'"));
        assert!(!browse_enabled());
    }
}
