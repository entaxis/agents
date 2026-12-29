//! An env-isolated host-side MCP JSON-RPC 2.0 stdio client with explicit
//! tool allowlists. Each server runs in its own process group under setpriv
//! with an explicit environment and a bounded line reader.
use super::{os, policy};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    env,
    ffi::OsString,
    fs,
    io::{BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Stdio},
    time::Duration,
};

pub const MAX_MCP_LINE_BYTES: usize = 1024 * 1024;
pub const MAX_MCP_OUTPUT_BYTES: usize = 64 * 1024;
pub const DEFAULT_MCP_TIMEOUT_MS: u64 = 30_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpServerConfig {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub allowed_tools: Vec<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub auto_approve: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpConfig {
    #[serde(default)]
    pub servers: BTreeMap<String, McpServerConfig>,
}

/// `$AGENTS_MCP_CONFIG`, else `${XDG_CONFIG_HOME:-~/.config}/entaxis/agents/mcp.json`.
pub fn default_config_path() -> Option<PathBuf> {
    let config = env::var("AGENTS_MCP_CONFIG").ok();
    let xdg = env::var("XDG_CONFIG_HOME").ok();
    let home = env::var("HOME").ok();
    policy::mcp_config_path(config.as_deref(), xdg.as_deref(), home.as_deref())
        .ok()
        .flatten()
        .map(PathBuf::from)
}

/// A missing file is an empty configuration.
pub fn load_config(path: &Path) -> Result<McpConfig, String> {
    if !path.exists() {
        return Ok(McpConfig::default());
    }
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read MCP config {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("invalid MCP config {}: {e}", path.display()))
}

/// Write `config` atomically to `path` with mode `0600`, creating private parent dirs.
pub fn save_config(path: &Path, config: &McpConfig) -> Result<(), String> {
    let mut bytes = serde_json::to_vec_pretty(config)
        .map_err(|e| format!("cannot serialize MCP config: {e}"))?;
    bytes.push(b'\n');
    os::write_private_atomic(path, &bytes)
        .map_err(|e| format!("cannot write MCP config {}: {e}", path.display()))
}

/// Allow one tool on an existing server. Returns `Ok(true)` if newly added.
pub fn allow_tool(config: &mut McpConfig, server: &str, tool: &str) -> Result<bool, String> {
    let entry = config
        .servers
        .get_mut(server)
        .ok_or_else(|| format!("unknown MCP server: {server}"))?;
    if entry.allowed_tools.iter().any(|t| t == tool) {
        return Ok(false);
    }
    entry.allowed_tools.push(tool.to_string());
    Ok(true)
}

/// Toggle `auto_approve` on an existing server.
pub fn set_auto_approve(config: &mut McpConfig, server: &str, enabled: bool) -> Result<(), String> {
    let entry = config
        .servers
        .get_mut(server)
        .ok_or_else(|| format!("unknown MCP server: {server}"))?;
    entry.auto_approve = enabled;
    Ok(())
}

pub struct McpBroker {
    servers: BTreeMap<String, RefCell<McpClient>>,
    allowed_counts: BTreeMap<String, usize>,
    auto_approve: BTreeSet<String>,
}

impl McpBroker {
    pub fn from_config(config: &McpConfig) -> Result<Self, String> {
        let mut servers = BTreeMap::new();
        let mut allowed_counts = BTreeMap::new();
        let mut auto_approve = BTreeSet::new();
        for (name, server) in &config.servers {
            let client =
                McpClient::connect(server).map_err(|e| format!("MCP server {name}: {e}"))?;
            allowed_counts.insert(
                name.clone(),
                server.allowed_tools.iter().collect::<BTreeSet<_>>().len(),
            );
            if server.auto_approve {
                auto_approve.insert(name.clone());
            }
            servers.insert(name.clone(), RefCell::new(client));
        }
        Ok(Self {
            servers,
            allowed_counts,
            auto_approve,
        })
    }

    pub fn is_auto_approved(&self, namespaced: &str) -> bool {
        policy::mcp_tool_server(namespaced).is_some_and(|s| self.auto_approve.contains(&s))
    }

    /// The configured server names, in map order.
    pub fn server_names(&self) -> Vec<String> {
        self.servers.keys().cloned().collect()
    }

    pub fn list_tools(&mut self) -> Result<Vec<(String, McpTool)>, String> {
        let mut listed = Vec::new();
        for (name, client) in &mut self.servers {
            for tool in client
                .get_mut()
                .list_tools()
                .map_err(|e| format!("MCP server {name}: {e}"))?
            {
                listed.push((name.clone(), tool));
            }
        }
        Ok(listed)
    }

    fn list_tools_for(&self, server: &str) -> Result<Vec<McpTool>, String> {
        let client = self
            .servers
            .get(server)
            .ok_or_else(|| format!("unknown MCP server: {server}"))?;
        client
            .borrow_mut()
            .list_tools()
            .map_err(|e| format!("MCP server {server}: {e}"))
    }

    /// All allowlisted tools of every configured server, skipping servers
    /// that fail to answer.
    pub fn list_all_allowlisted_tools(&self) -> Vec<(String, McpToolInfo)> {
        let mut listed = Vec::new();
        for server in self.server_names() {
            if let Ok(tools) = self.list_tools_for(&server) {
                for tool in tools {
                    listed.push((server.clone(), tool));
                }
            }
        }
        listed
    }

    pub fn call(&mut self, server: &str, tool: &str, arguments: Value) -> Result<String, String> {
        if !self.allowed_counts.contains_key(server) {
            return Err(format!("unknown MCP server: {server}"));
        }
        let client = self
            .servers
            .get_mut(server)
            .ok_or_else(|| format!("unknown MCP server: {server}"))?;
        client.get_mut().call_tool(tool, arguments)
    }

    /// Call a tool addressed by its `mcp__server__tool` namespaced name.
    pub fn call_namespaced(
        &mut self,
        namespaced: &str,
        arguments: Value,
    ) -> Result<String, String> {
        let Some(server) = policy::mcp_tool_server(namespaced) else {
            return Err(format!("unknown MCP tool: {namespaced}"));
        };
        let Some(tool) = policy::mcp_tool_member(namespaced) else {
            return Err(format!("unknown MCP tool: {namespaced}"));
        };
        self.call(&server, &tool, arguments)
    }

    /// Every allowlisted tool of every configured server, as agent-facing
    /// tool definitions under its `mcp__server__tool` namespaced name.
    pub fn tool_definitions(&self) -> Vec<(String, String, Value)> {
        self.list_all_allowlisted_tools()
            .into_iter()
            .map(|(server, tool)| {
                (
                    policy::mcp_tool_name(&server, &tool.name),
                    tool.description,
                    tool.input_schema,
                )
            })
            .collect()
    }

    /// The allowlisted tools of every configured server, as protocol tools.
    pub fn extra_tools(&self) -> Vec<super::protocol::ExtraTool> {
        self.tool_definitions()
            .into_iter()
            .map(
                |(name, description, input_schema)| super::protocol::ExtraTool {
                    name,
                    description,
                    input_schema,
                },
            )
            .collect()
    }

    /// Call a tool addressed by its namespaced name with JSON arguments text.
    pub fn execute_call(
        &mut self,
        namespaced: &str,
        arguments_json: &str,
    ) -> super::protocol::Observation {
        let arguments = if arguments_json.trim().is_empty() {
            json!({})
        } else {
            match serde_json::from_str::<Value>(arguments_json) {
                Ok(arguments) => arguments,
                Err(err) => {
                    return super::protocol::Observation {
                        ok: false,
                        output: format!("invalid MCP arguments JSON: {err}"),
                    };
                }
            }
        };
        match self.call_namespaced(namespaced, arguments) {
            Ok(output) => super::protocol::Observation { ok: true, output },
            Err(output) => super::protocol::Observation { ok: false, output },
        }
    }

    pub fn format_status(config: &McpConfig, path: Option<&Path>) -> String {
        let names: Vec<String> = config.servers.keys().cloned().collect();
        let counts: Vec<usize> = config
            .servers
            .values()
            .map(|server| server.allowed_tools.iter().collect::<BTreeSet<_>>().len())
            .collect();
        let path_text = path.map(|path| path.to_string_lossy().into_owned());
        let mut summary = policy::mcp_status_summary(&names, &counts, path_text.as_deref())
            .unwrap_or_else(|_| "MCP status unavailable.".into());
        let auto_on: Vec<&str> = config
            .servers
            .iter()
            .filter(|(_, s)| s.auto_approve)
            .map(|(name, _)| name.as_str())
            .collect();
        if !auto_on.is_empty() {
            summary.push_str(&format!("\nauto_approve: {}", auto_on.join(", ")));
        }
        summary
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpTool {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, rename = "inputSchema")]
    pub input_schema: Value,
}

pub type McpToolInfo = McpTool;

pub struct McpClient {
    child: Child,
    stdin: BufWriter<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
    allowed: Vec<String>,
    timeout: Duration,
}

impl McpClient {
    pub fn connect(config: &McpServerConfig) -> Result<Self, String> {
        if config.command.is_empty() {
            return Err("mcp command is empty".into());
        }
        let mut envs: Vec<(OsString, OsString)> = Vec::new();
        for key in ["PATH", "HOME", "LANG", "TZ"] {
            if let Some(value) = env::var_os(key) {
                envs.push((OsString::from(key), value));
            }
        }
        envs.extend(
            config
                .env
                .iter()
                .map(|(key, value)| (OsString::from(key), OsString::from(value))),
        );
        let mut command = os::setpriv_command(&config.command, &config.args, &envs);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        os::close_extra_fds();
        let mut child = command
            .spawn()
            .map_err(|e| format!("mcp server failed to start: {e}"))?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            os::terminate_group(&mut child);
            return Err("mcp server pipes are unavailable".into());
        };
        let allowed: Vec<String> = config
            .allowed_tools
            .iter()
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let timeout =
            Duration::from_millis(config.timeout_ms.unwrap_or(DEFAULT_MCP_TIMEOUT_MS).max(1));
        let mut client = Self {
            child,
            stdin: BufWriter::new(stdin),
            stdout: BufReader::new(stdout),
            next_id: 0,
            allowed,
            timeout,
        };
        client.initialize()?;
        Ok(client)
    }
    fn initialize(&mut self) -> Result<(), String> {
        let params = json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": {"name": "entaxis-agents", "version": "0.1.0"},
        });
        self.request("initialize", params)?;
        self.notify("notifications/initialized", json!({}))
    }
    fn send(&mut self, message: &Value) -> Result<(), String> {
        serde_json::to_writer(&mut self.stdin, message).map_err(|_| "cannot encode mcp request")?;
        self.stdin
            .write_all(b"\n")
            .map_err(|e| format!("mcp write failed: {e}"))?;
        self.stdin
            .flush()
            .map_err(|e| format!("mcp write failed: {e}"))
    }
    fn notify(&mut self, method: &str, params: Value) -> Result<(), String> {
        self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }
    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        loop {
            let line = self.read_bounded_line()?;
            let reply: Value = serde_json::from_str(&line).map_err(|_| "invalid mcp response")?;
            if reply.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            let Some(error) = reply.get("error") else {
                return Ok(reply.get("result").cloned().unwrap_or(Value::Null));
            };
            let message = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("mcp error");
            return Err(format!("mcp error: {message}"));
        }
    }
    fn read_bounded_line(&mut self) -> Result<String, String> {
        if self.stdout.buffer().is_empty()
            && !os::wait_readable(self.stdout.get_ref(), self.timeout)?
        {
            return Err("mcp server timed out".into());
        }
        match os::read_bounded_line(&mut self.stdout, MAX_MCP_LINE_BYTES) {
            Ok(Some(line)) => Ok(line),
            Ok(None) => Err("mcp server closed its output".into()),
            Err(error) if error == "line exceeded limit" => {
                Err("mcp response exceeded line limit".into())
            }
            Err(error) => Err(format!("mcp read failed: {error}")),
        }
    }
    pub fn list_tools(&mut self) -> Result<Vec<McpTool>, String> {
        let result = self.request("tools/list", json!({}))?;
        let listed = result.get("tools").cloned().unwrap_or_else(|| json!([]));
        let tools: Vec<McpTool> =
            serde_json::from_value(listed).map_err(|_| "invalid mcp tool list")?;
        // Fail closed: an empty allowlist refuses every tool.
        let allowed = &self.allowed;
        Ok(tools
            .into_iter()
            .filter(|tool| policy::mcp_tool_allowed(allowed, &tool.name))
            .collect())
    }
    pub fn call_tool(&mut self, name: &str, arguments: Value) -> Result<String, String> {
        if !policy::mcp_tool_allowed(&self.allowed, name) {
            return Err(format!("tool not allowed: {name}"));
        }
        let result = self.request("tools/call", json!({"name": name, "arguments": arguments}))?;
        let mut text = content_text(&result);
        if result.get("isError").and_then(Value::as_bool) == Some(true) {
            return Err(format!("mcp tool failed: {name} {text}")
                .trim_end()
                .to_owned());
        }
        if text.len() > MAX_MCP_OUTPUT_BYTES {
            let mut end = MAX_MCP_OUTPUT_BYTES;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            text.truncate(end);
            text.push_str("\n[output truncated]");
        }
        Ok(text)
    }
}

/// Join the text content items of a tool result.
fn content_text(result: &Value) -> String {
    result
        .get("content")
        .and_then(Value::as_array)
        .map_or_else(String::new, |items| {
            items
                .iter()
                .filter(|i| i.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|i| i.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n")
        })
}

impl Drop for McpClient {
    fn drop(&mut self) {
        let _ = self.stdin.flush();
        // End the whole server process group before reaping the wrapper.
        os::terminate_group(&mut self.child);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{process::Command, time::Instant};

    const SCRIPT: &str = r#"while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9][0-9]*\).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      env printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":"2024-11-05","capabilities":{},"serverInfo":{"name":"mock","version":"0"}}}\n' "$id" ;;
    *'"method":"notifications/initialized"'*) ;;
    *'"method":"tools/list"'*)
      env printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[{"name":"ping","description":"Ping","inputSchema":{}},{"name":"env","description":"Env","inputSchema":{}},{"name":"hidden","description":"Hidden","inputSchema":{}}]}}\n' "$id" ;;
    *'"method":"tools/call"'*)
      case "$line" in
        *'"name":"ping"'*) env printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"pong"}]}}\n' "$id" ;;
        *'"name":"env"'*) env printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"token=%s key=%s"}]}}\n' "$id" "$MCP_TEST_TOKEN" "$OPENROUTER_API_KEY" ;;
        *) env printf '{"jsonrpc":"2.0","id":%s,"result":{"isError":true,"content":[{"type":"text","text":"unknown"}]}}\n' "$id" ;;
      esac ;;
  esac
done"#;

    fn mock_config() -> McpServerConfig {
        McpServerConfig {
            command: "/bin/sh".into(),
            args: vec!["-c".into(), SCRIPT.into()],
            env: BTreeMap::from([("MCP_TEST_TOKEN".into(), "secret-token".into())]),
            allowed_tools: vec!["ping".into(), "env".into()],
            timeout_ms: None,
            auto_approve: false,
        }
    }

    #[test]
    fn mcp_connect_lists_calls_and_isolates_env() {
        // An ambient provider key must never reach the server.
        unsafe {
            env::set_var("OPENROUTER_API_KEY", "ambient-provider-key");
        }
        let mut client = McpClient::connect(&mock_config()).unwrap();
        let tools = client.list_tools().unwrap();
        let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["ping", "env"]);
        let env_text = client.call_tool("env", json!({})).unwrap();
        assert!(env_text.contains("token=secret-token"), "{env_text}");
        assert!(env_text.ends_with("key="), "{env_text}");
        assert!(!env_text.contains("ambient-provider-key"), "{env_text}");
        // Refused before anything reaches the wire, so the next call stays in sync.
        assert_eq!(
            client.call_tool("hidden", json!({})).unwrap_err(),
            "tool not allowed: hidden"
        );
        assert_eq!(client.call_tool("ping", json!({})).unwrap(), "pong");
        drop(client);
        unsafe {
            env::remove_var("OPENROUTER_API_KEY");
        }
    }

    #[test]
    fn mcp_empty_allowlist_refuses_all_tools() {
        let mut config = mock_config();
        config.allowed_tools = Vec::new();
        let mut client = McpClient::connect(&config).unwrap();
        assert!(client.list_tools().unwrap().is_empty());
        assert_eq!(
            client.call_tool("ping", json!({})).unwrap_err(),
            "tool not allowed: ping"
        );
        assert_eq!(
            client.call_tool("env", json!({})).unwrap_err(),
            "tool not allowed: env"
        );
    }

    #[test]
    fn config_load_handles_file_variants() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.json");
        assert!(load_config(&missing).unwrap().servers.is_empty());

        let valid = dir.path().join("mcp.json");
        fs::write(
            &valid,
            r#"{"servers":{"mock":{"command":"/bin/sh","args":["-c","x"],"env":{"K":"V"},"allowed_tools":["ping"]}}}"#,
        )
        .unwrap();
        let config = load_config(&valid).unwrap();
        let server = config.servers.get("mock").unwrap();
        assert_eq!(server.command, "/bin/sh");
        assert_eq!(server.args, ["-c", "x"]);
        assert_eq!(server.env.get("K").map(String::as_str), Some("V"));
        assert_eq!(server.allowed_tools, ["ping"]);

        let invalid = dir.path().join("invalid.json");
        fs::write(&invalid, "{not json").unwrap();
        let error = load_config(&invalid).unwrap_err();
        assert!(error.contains("invalid.json"), "{error}");
    }

    #[test]
    fn broker_lists_calls_named_servers() {
        let mut beta = mock_config();
        beta.allowed_tools = vec!["ping".into()];
        let config = McpConfig {
            servers: BTreeMap::from([("alpha".into(), mock_config()), ("beta".into(), beta)]),
        };
        let mut broker = McpBroker::from_config(&config).unwrap();
        let listed: Vec<(String, String)> = broker
            .list_tools()
            .unwrap()
            .into_iter()
            .map(|(server, tool)| (server, tool.name))
            .collect();
        assert_eq!(
            listed,
            [
                ("alpha".into(), "ping".into()),
                ("alpha".into(), "env".into()),
                ("beta".into(), "ping".into()),
            ]
        );
        assert_eq!(broker.call("alpha", "ping", json!({})).unwrap(), "pong");
        assert_eq!(broker.call("beta", "ping", json!({})).unwrap(), "pong");
        assert_eq!(
            broker.call("missing", "ping", json!({})).unwrap_err(),
            "unknown MCP server: missing"
        );
        assert_eq!(
            broker.call("alpha", "hidden", json!({})).unwrap_err(),
            "tool not allowed: hidden"
        );
        let status = McpBroker::format_status(&config, Some(Path::new("/tmp/mcp.json")));
        assert_eq!(
            status,
            "MCP servers (2):\n  - alpha: 2 allowed tools\n  - beta: 1 allowed tool"
        );
        let empty = McpConfig::default();
        assert_eq!(
            McpBroker::format_status(&empty, Some(Path::new("/tmp/mcp.json"))),
            "No MCP servers configured (/tmp/mcp.json)."
        );
        assert_eq!(
            McpBroker::format_status(&empty, None),
            "No MCP servers configured."
        );
    }

    #[test]
    fn mcp_broker_tool_definitions_and_namespaced_calls() {
        let config = McpConfig {
            servers: BTreeMap::from([("alpha".into(), mock_config())]),
        };
        let mut broker = McpBroker::from_config(&config).unwrap();
        let definitions = broker.tool_definitions();
        let names: Vec<&str> = definitions
            .iter()
            .map(|(name, _, _)| name.as_str())
            .collect();
        assert_eq!(names, ["mcp__alpha__ping", "mcp__alpha__env"]);
        assert_eq!(definitions[0].1, "Ping");
        assert_eq!(definitions[0].2, json!({}));
        assert_eq!(definitions[1].1, "Env");
        assert_eq!(
            broker
                .call_namespaced("mcp__alpha__ping", json!({}))
                .unwrap(),
            "pong"
        );
        let env_text = broker
            .call_namespaced("mcp__alpha__env", json!({}))
            .unwrap();
        assert!(env_text.contains("token=secret-token"), "{env_text}");
        assert_eq!(
            broker.call_namespaced("not-a-tool", json!({})).unwrap_err(),
            "unknown MCP tool: not-a-tool"
        );
        assert_eq!(
            broker
                .call_namespaced("mcp__alpha__hidden", json!({}))
                .unwrap_err(),
            "tool not allowed: hidden"
        );
    }

    #[test]
    fn mcp_broker_extra_tools_and_execute_call() {
        let config = McpConfig {
            servers: BTreeMap::from([("alpha".into(), mock_config())]),
        };
        let mut broker = McpBroker::from_config(&config).unwrap();

        let extra = broker.extra_tools();
        let names: Vec<&str> = extra.iter().map(|tool| tool.name.as_str()).collect();
        assert_eq!(names, ["mcp__alpha__ping", "mcp__alpha__env"]);
        assert_eq!(extra[0].description, "Ping");
        assert_eq!(extra[0].input_schema, json!({}));
        assert_eq!(extra[1].description, "Env");

        let valid = broker.execute_call("mcp__alpha__ping", r#"{"n": 1}"#);
        assert!(valid.ok);
        assert_eq!(valid.output, "pong");

        let empty = broker.execute_call("mcp__alpha__ping", "  ");
        assert!(empty.ok);
        assert_eq!(empty.output, "pong");

        let bad = broker.execute_call("mcp__alpha__ping", "{not json");
        assert!(!bad.ok);
        assert!(
            bad.output.starts_with("invalid MCP arguments JSON: "),
            "unexpected output: {}",
            bad.output
        );

        let denied = broker.execute_call("mcp__alpha__hidden", "{}");
        assert!(!denied.ok);
        assert_eq!(denied.output, "tool not allowed: hidden");
    }

    #[test]
    fn mcp_line_reader_rejects_oversized_response() {
        let mut child = Command::new("/bin/sh")
            .args(["-c", "head -c 1048600 /dev/zero | tr '\\0' x"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = BufWriter::new(child.stdin.take().unwrap());
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut client = McpClient {
            child,
            stdin,
            stdout,
            next_id: 0,
            allowed: Vec::new(),
            timeout: Duration::from_secs(30),
        };
        assert_eq!(
            client.read_bounded_line().unwrap_err(),
            "mcp response exceeded line limit"
        );
    }

    #[test]
    fn mcp_client_times_out_on_hung_server() {
        let config = McpServerConfig {
            command: "/bin/sh".into(),
            args: vec!["-c".into(), "sleep 30".into()],
            env: BTreeMap::new(),
            allowed_tools: Vec::new(),
            timeout_ms: Some(100),
            auto_approve: false,
        };
        let started = Instant::now();
        let error = McpClient::connect(&config)
            .err()
            .expect("connect should time out");
        assert!(error.contains("timed out"), "{error}");
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn policy_mcp_tool_names_round_trip() {
        let name = policy::mcp_tool_name("alpha", "ping");
        assert_eq!(name, "mcp__alpha__ping");
        assert_eq!(policy::mcp_tool_server(&name).as_deref(), Some("alpha"));
        assert_eq!(policy::mcp_tool_member(&name).as_deref(), Some("ping"));
        assert_eq!(policy::mcp_tool_server("not-a-tool"), None);
        assert_eq!(policy::mcp_tool_member("not-a-tool"), None);
    }

    #[test]
    fn mcp_config_allow_and_auto_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("mcp.json");
        let mut config = McpConfig::default();
        config.servers.insert(
            "demo".into(),
            McpServerConfig {
                command: "/bin/true".into(),
                args: vec![],
                env: BTreeMap::new(),
                allowed_tools: vec![],
                timeout_ms: None,
                auto_approve: false,
            },
        );
        assert_eq!(allow_tool(&mut config, "demo", "ping"), Ok(true));
        assert_eq!(allow_tool(&mut config, "demo", "ping"), Ok(false));
        assert!(allow_tool(&mut config, "missing", "ping").is_err());
        assert_eq!(set_auto_approve(&mut config, "demo", true), Ok(()));
        assert!(set_auto_approve(&mut config, "missing", true).is_err());
        save_config(&path, &config).unwrap();
        let loaded = load_config(&path).unwrap();
        let server = loaded.servers.get("demo").unwrap();
        assert_eq!(server.allowed_tools, vec!["ping"]);
        assert!(server.auto_approve);
        assert!(McpBroker::format_status(&loaded, Some(&path)).contains("auto_approve: demo"));
    }
}
