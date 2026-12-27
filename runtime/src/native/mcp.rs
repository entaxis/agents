//! An env-isolated host-side MCP JSON-RPC 2.0 stdio client with explicit
//! tool allowlists. Each server runs in its own process group under setpriv
//! with an explicit environment and a bounded line reader.
use super::{os, policy};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    ffi::OsString,
    io::{BufReader, BufWriter, Write},
    process::{Child, ChildStdin, ChildStdout, Stdio},
};

pub const MAX_MCP_LINE_BYTES: usize = 1024 * 1024;
pub const MAX_MCP_OUTPUT_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpServerConfig {
    pub command: String,
    #[serde(default)] pub args: Vec<String>,
    #[serde(default)] pub env: BTreeMap<String, String>,
    #[serde(default)] pub allowed_tools: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpTool {
    pub name: String,
    #[serde(default)] pub description: String,
    #[serde(default, rename = "inputSchema")] pub input_schema: Value,
}

pub struct McpClient {
    child: Child,
    stdin: BufWriter<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
    allowed: Vec<String>,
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
            config.env.iter().map(|(key, value)| (OsString::from(key), OsString::from(value))),
        );
        let mut command = os::setpriv_command(&config.command, &config.args, &envs);
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        os::close_extra_fds();
        let mut child = command.spawn().map_err(|e| format!("mcp server failed to start: {e}"))?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            os::terminate_group(&mut child);
            return Err("mcp server pipes are unavailable".into());
        };
        let allowed: Vec<String> = config.allowed_tools.iter().cloned().collect::<BTreeSet<_>>().into_iter().collect();
        let mut client = Self { child, stdin: BufWriter::new(stdin), stdout: BufReader::new(stdout), next_id: 0, allowed };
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
        self.stdin.write_all(b"\n").map_err(|e| format!("mcp write failed: {e}"))?;
        self.stdin.flush().map_err(|e| format!("mcp write failed: {e}"))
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
            if reply.get("id").and_then(Value::as_u64) != Some(id) { continue; }
            let Some(error) = reply.get("error") else {
                return Ok(reply.get("result").cloned().unwrap_or(Value::Null));
            };
            let message = error.get("message").and_then(Value::as_str).unwrap_or("mcp error");
            return Err(format!("mcp error: {message}"));
        }
    }
    fn read_bounded_line(&mut self) -> Result<String, String> {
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
        let tools: Vec<McpTool> = serde_json::from_value(listed).map_err(|_| "invalid mcp tool list")?;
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
            return Err(format!("mcp tool failed: {name} {text}").trim_end().to_owned());
        }
        if text.len() > MAX_MCP_OUTPUT_BYTES {
            let mut end = MAX_MCP_OUTPUT_BYTES;
            while !text.is_char_boundary(end) { end -= 1; }
            text.truncate(end);
            text.push_str("\n[output truncated]");
        }
        Ok(text)
    }
}

/// Join the text content items of a tool result.
fn content_text(result: &Value) -> String {
    result.get("content").and_then(Value::as_array).map_or_else(String::new, |items| {
        items.iter().filter(|i| i.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|i| i.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n")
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
    use std::process::Command;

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
        }
    }

    #[test]
    fn mcp_connect_lists_calls_and_isolates_env() {
        // An ambient provider key must never reach the server.
        unsafe { env::set_var("OPENROUTER_API_KEY", "ambient-provider-key"); }
        let mut client = McpClient::connect(&mock_config()).unwrap();
        let tools = client.list_tools().unwrap();
        let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["ping", "env"]);
        let env_text = client.call_tool("env", json!({})).unwrap();
        assert!(env_text.contains("token=secret-token"), "{env_text}");
        assert!(env_text.ends_with("key="), "{env_text}");
        assert!(!env_text.contains("ambient-provider-key"), "{env_text}");
        // Refused before anything reaches the wire, so the next call stays in sync.
        assert_eq!(client.call_tool("hidden", json!({})).unwrap_err(), "tool not allowed: hidden");
        assert_eq!(client.call_tool("ping", json!({})).unwrap(), "pong");
        drop(client);
        unsafe { env::remove_var("OPENROUTER_API_KEY"); }
    }

    #[test]
    fn mcp_empty_allowlist_refuses_all_tools() {
        let mut config = mock_config();
        config.allowed_tools = Vec::new();
        let mut client = McpClient::connect(&config).unwrap();
        assert!(client.list_tools().unwrap().is_empty());
        assert_eq!(client.call_tool("ping", json!({})).unwrap_err(), "tool not allowed: ping");
        assert_eq!(client.call_tool("env", json!({})).unwrap_err(), "tool not allowed: env");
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
        let mut client = McpClient { child, stdin, stdout, next_id: 0, allowed: Vec::new() };
        assert_eq!(client.read_bounded_line().unwrap_err(), "mcp response exceeded line limit");
    }
}
