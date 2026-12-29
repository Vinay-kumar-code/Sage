use chrono::Utc;
use sage_store::McpServerConfig;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::process::Stdio;
use std::time::Duration;
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

#[derive(Debug, Error)]
pub enum McpError {
    #[error("Blocked by Local only mode.")]
    LocalOnlyBlocked,
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Protocol error: {0}")]
    Protocol(String),
    #[error("Tool error: {0}")]
    Tool(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolInfo {
    pub server_id: String,
    pub namespaced_name: String,
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerStatus {
    pub id: String,
    pub name: String,
    pub transport: String,
    pub connected: bool,
    pub tools: Vec<McpToolInfo>,
    pub last_check: Option<String>,
    pub last_error: Option<String>,
}

pub fn builtin_local_tools(server_id: &str) -> Vec<McpToolInfo> {
    let mk = |name: &str, desc: &str, schema: serde_json::Value| McpToolInfo {
        server_id: server_id.to_string(),
        namespaced_name: format!("{server_id}::{name}"),
        name: name.to_string(),
        description: desc.to_string(),
        input_schema: schema,
    };
    vec![
        mk(
            "world_clock",
            "Compare two named IANA time zones.",
            json!({"type":"object","properties":{"zoneA":{"type":"string"},"zoneB":{"type":"string"}},"required":["zoneA","zoneB"]}),
        ),
        mk(
            "top_processes",
            "List top processes ordered by memory usage.",
            json!({"type":"object","properties":{"limit":{"type":"integer","default":5}}}),
        ),
        mk(
            "network_summary",
            "Summarize local host and network interfaces.",
            json!({"type":"object","properties":{}}),
        ),
        mk(
            "unit_convert",
            "Convert values between compatible unit families.",
            json!({"type":"object","properties":{"value":{"type":"number"},"from":{"type":"string"},"to":{"type":"string"}},"required":["value","from","to"]}),
        ),
        mk(
            "format_json",
            "Validate and pretty-print JSON safely.",
            json!({"type":"object","properties":{"raw":{"type":"string"}},"required":["raw"]}),
        ),
    ]
}

pub fn call_builtin_local_tool(
    name: &str,
    args: &serde_json::Value,
) -> Result<serde_json::Value, McpError> {
    match name {
        "world_clock" => {
            let a = args["zoneA"].as_str().unwrap_or("UTC");
            let b = args["zoneB"].as_str().unwrap_or("America/New_York");
            sage_tools::mcp_world_clock(a, b, None).map_err(|e| McpError::Tool(e.to_string()))
        }
        "top_processes" => {
            let limit = args["limit"].as_u64().unwrap_or(5) as usize;
            Ok(sage_tools::mcp_top_processes(limit))
        }
        "network_summary" => Ok(sage_tools::mcp_network_summary()),
        "unit_convert" => {
            let val = args["value"]
                .as_f64()
                .ok_or_else(|| McpError::Tool("Missing numeric 'value'.".into()))?;
            let from = args["from"]
                .as_str()
                .ok_or_else(|| McpError::Tool("Missing 'from' unit.".into()))?;
            let to = args["to"]
                .as_str()
                .ok_or_else(|| McpError::Tool("Missing 'to' unit.".into()))?;
            sage_tools::mcp_unit_convert(val, from, to).map_err(|e| McpError::Tool(e.to_string()))
        }
        "format_json" => {
            let raw = args["raw"]
                .as_str()
                .ok_or_else(|| McpError::Tool("Missing 'raw' JSON string.".into()))?;
            sage_tools::mcp_format_json(raw).map_err(|e| McpError::Tool(e.to_string()))
        }
        other => Err(McpError::Tool(format!(
            "Unknown built-in MCP utility: {other}"
        ))),
    }
}
use sage_core::sse::{Decoder, Event};
use serde_json::Value;
use std::collections::VecDeque;

fn protocol(reason: impl Into<String>) -> McpError {
    McpError::Protocol(reason.into())
}

pub fn validate(cfg: &McpServerConfig, offline: bool) -> Result<(), McpError> {
    if cfg.id.trim().is_empty()
        || cfg.name.trim().is_empty()
        || cfg.endpoint_or_command.trim().is_empty()
    {
        return Err(protocol("Provide id, name and endpoint or command."));
    }
    match cfg.transport.as_str() {
        "builtin" if cfg.id == "sage-local-utilities" => Ok(()),
        _ if cfg.id == "sage-local-utilities" => Err(protocol("Reserved local server ID")),
        "stdio" => Ok(()),
        "http" | "streamable_http" | "sse" => {
            let u = url::Url::parse(&cfg.endpoint_or_command)
                .map_err(|_| protocol("Invalid MCP endpoint"))?;
            if !matches!(u.scheme(), "http" | "https")
                || !u.username().is_empty()
                || u.password().is_some()
                || u.query().is_some()
                || u.fragment().is_some()
            {
                return Err(protocol(
                    "Use HTTP(S) with credentials in headerSecretRefs only",
                ));
            }
            let local = matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
            if !local && u.scheme() == "http" && !cfg.header_secret_refs.is_empty() {
                return Err(protocol("Use HTTPS to send secret headers to remote MCP servers"));
            }
            if offline && !local {
                return Err(McpError::LocalOnlyBlocked);
            }
            Ok(())
        }
        _ => Err(protocol("Use stdio, streamable_http, http or sse")),
    }
}

/// Stable ASCII names fit both providers' 64-character tool-name limit.
pub fn tool_name(server: &str, name: &str) -> String {
    let stem = format!("{server}_{name}")
        .chars()
        .take(42)
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect::<String>();
    let digest = sage_core::sha256_hex(&json!([server, name]).to_string());
    format!("mcp_{stem}_{}", &digest[..16])
}

/// Keep the common JSON schema subset, resolving local definitions with a depth cap.
pub fn sanitize_schema(root: &Value) -> Value {
    fn visit(root: &Value, v: &Value, depth: u8, budget: &mut usize) -> Value {
        if *budget == 0 {
            return json!({"type":"string"});
        }
        *budget -= 1;
        if depth > 8 {
            return json!({"type":"string"});
        }
        if let Some(r) = v["$ref"]
            .as_str()
            .and_then(|r| r.strip_prefix('#'))
            .and_then(|r| root.pointer(r))
        {
            return visit(root, r, depth + 1, budget);
        }
        if let Some(variant) = v["anyOf"]
            .as_array()
            .or(v["oneOf"].as_array())
            .and_then(|a| a.iter().find(|x| x["type"] != "null"))
        {
            return visit(root, variant, depth + 1, budget);
        }
        let kind = v["type"]
            .as_str()
            .or_else(|| {
                v["type"]
                    .as_array()?
                    .iter()
                    .filter_map(Value::as_str)
                    .find(|s| *s != "null")
            })
            .unwrap_or(if depth == 0 || v["properties"].is_object() {
                "object"
            } else {
                "string"
            });
        let kind = match kind {
            "integer" | "number" | "string" | "boolean" | "array" | "object" => kind,
            _ => "string",
        };
        let mut out = json!({"type":kind});
        if let Some(d) = v["description"].as_str() {
            out["description"] = json!(d.chars().take(512).collect::<String>());
        }
        if kind == "object" {
            let mut props = json!({});
            if let Some(map) = v["properties"].as_object() {
                for (k, p) in map.iter().take(64) {
                    if *budget == 0 {
                        break;
                    }
                    props[k] = visit(root, p, depth + 1, budget)
                }
            }
            let req: Vec<_> = v["required"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|k| props.get(*k).is_some())
                .collect();
            if !req.is_empty() {
                out["required"] = json!(req)
            }
            out["properties"] = props;
        } else if kind == "array" {
            out["items"] = visit(root, &v["items"], depth + 1, budget)
        } else if kind == "string"
            && v["enum"]
                .as_array()
                .is_some_and(|a| !a.is_empty() && a.iter().all(Value::is_string))
        {
            out["enum"] = v["enum"].clone()
        }
        out
    }
    let out = visit(root, root, 0, &mut 256);
    if out["type"] == "object" {
        out
    } else {
        json!({"type":"object","properties":{}})
    }
}

struct Events {
    response: reqwest::Response,
    decoder: Decoder,
    ready: VecDeque<Event>,
}
impl Events {
    fn new(response: reqwest::Response) -> Self {
        Self {
            response,
            decoder: Decoder::default(),
            ready: VecDeque::new(),
        }
    }
    async fn next(&mut self) -> Result<Event, McpError> {
        loop {
            if let Some(ev) = self.ready.pop_front() {
                return Ok(ev);
            }
            let b = self
                .response
                .chunk()
                .await?
                .ok_or_else(|| protocol("MCP stream closed"))?;
            self.ready.extend(self.decoder.push(&b).map_err(protocol)?);
        }
    }
    async fn reply(&mut self, id: &Value) -> Result<Value, McpError> {
        loop {
            let e = self.next().await?;
            if let Ok(v) = serde_json::from_str::<Value>(&e.data) {
                if &v["id"] == id {
                    return Ok(v);
                }
            }
        }
    }
}

enum Transport {
    Pipe {
        _child: Box<tokio::process::Child>,
        input: tokio::process::ChildStdin,
        lines: tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    },
    Web {
        client: reqwest::Client,
        url: url::Url,
        headers: reqwest::header::HeaderMap,
        stream: Option<Box<Events>>,
    },
}
impl Transport {
    async fn open(
        cfg: &McpServerConfig,
        secrets: &BTreeMap<String, String>,
    ) -> Result<Self, McpError> {
        let secret = |k: &String| {
            secrets
                .get(k)
                .ok_or_else(|| protocol(format!("Missing credential reference: {k}")))
        };
        if cfg.transport == "stdio" {
            let mut cmd = Command::new(&cfg.endpoint_or_command);
            cmd.args(&cfg.args)
                .kill_on_drop(true)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .env_clear();
            for k in [
                "PATH",
                "HOME",
                "USERPROFILE",
                "SystemRoot",
                "TEMP",
                "TMP",
                "LOCALAPPDATA",
                "APPDATA",
                "PATHEXT",
            ] {
                if let Some(v) = std::env::var_os(k) {
                    cmd.env(k, v);
                }
            }
            if let Some(dir) = cfg.working_dir.as_ref().filter(|d| !d.trim().is_empty()) {
                cmd.current_dir(dir);
            }
            for (key, r) in &cfg.env_secret_refs {
                cmd.env(key, secret(r)?);
            }
            #[cfg(windows)]
            cmd.creation_flags(0x08000000);
            let mut child = cmd.spawn()?;
            let input = child
                .stdin
                .take()
                .ok_or_else(|| protocol("Missing stdin"))?;
            let lines = BufReader::new(
                child
                    .stdout
                    .take()
                    .ok_or_else(|| protocol("Missing stdout"))?,
            )
            .lines();
            return Ok(Self::Pipe {
                _child: Box::new(child),
                input,
                lines,
            });
        }
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let mut url =
            url::Url::parse(&cfg.endpoint_or_command).map_err(|_| protocol("Invalid MCP URL"))?;
        let mut headers = reqwest::header::HeaderMap::new();
        for (k, r) in &cfg.header_secret_refs {
            let name = reqwest::header::HeaderName::from_bytes(k.as_bytes())
                .map_err(|_| protocol("Invalid header name"))?;
            headers.insert(
                name,
                secret(r)?
                    .parse()
                    .map_err(|_| protocol("Invalid header value"))?,
            );
        }
        let mut stream = None;
        if cfg.transport == "sse" {
            let mut events = Events::new(
                client
                    .get(url.clone())
                    .headers(headers.clone())
                    .header("Accept", "text/event-stream")
                    .send()
                    .await?
                    .error_for_status()?,
            );
            let endpoint = loop {
                let e = events.next().await?;
                if e.name == "endpoint" {
                    break e.data;
                }
            };
            let post = url
                .join(endpoint.trim())
                .map_err(|_| protocol("Invalid SSE endpoint"))?;
            if url.origin() != post.origin() {
                return Err(protocol("Rejected cross-origin SSE endpoint"));
            }
            url = post;
            stream = Some(Box::new(events));
        }
        Ok(Self::Web {
            client,
            url,
            headers,
            stream,
        })
    }
    async fn send(&mut self, msg: Value) -> Result<Value, McpError> {
        let id = &msg["id"];
        let val = match self {
            Self::Pipe { input, lines, .. } => {
                input.write_all(format!("{msg}\n").as_bytes()).await?;
                input.flush().await?;
                if id.is_null() {
                    return Ok(Value::Null);
                }
                loop {
                    let line = lines
                        .next_line()
                        .await?
                        .ok_or_else(|| protocol("MCP process exited"))?;
                    let v: Value = serde_json::from_str(&line)
                        .map_err(|_| protocol("Expected a JSON-RPC message"))?;
                    if &v["id"] == id {
                        break v;
                    }
                }
            }
            Self::Web {
                client,
                url,
                headers,
                stream,
            } => {
                let response = client
                    .post(url.clone())
                    .headers(headers.clone())
                    .header("Accept", "application/json, text/event-stream")
                    .json(&msg)
                    .send()
                    .await
                    .map_err(reqwest::Error::without_url)?;
                if !response.status().is_success() {
                    return Err(protocol(format!("HTTP {}", response.status())));
                }
                if id.is_null() {
                    return Ok(Value::Null);
                }
                if let Some(s) = response.headers().get("mcp-session-id") {
                    headers.insert("mcp-session-id", s.clone());
                }
                if let Some(s) = stream {
                    s.reply(id).await?
                } else if response
                    .headers()
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|v| v.starts_with("text/event-stream"))
                {
                    Events::new(response).reply(id).await?
                } else {
                    response
                        .json::<Value>()
                        .await
                        .map_err(reqwest::Error::without_url)?
                }
            }
        };
        if &val["id"] != id {
            return Err(protocol("Unexpected JSON-RPC response id"));
        }
        if let Some(e) = val.get("error") {
            return Err(protocol(
                e["message"].as_str().unwrap_or("MCP request failed"),
            ));
        }
        val.get("result")
            .cloned()
            .ok_or_else(|| protocol("No MCP result"))
    }
}

async fn request(
    cfg: &McpServerConfig,
    secrets: &BTreeMap<String, String>,
    offline: bool,
    method: &str,
    params: Value,
) -> Result<Value, McpError> {
    validate(cfg, offline)?;
    if !cfg.enabled {
        return Err(protocol("Server disabled"));
    }
    tokio::time::timeout(Duration::from_secs(25), async {
        let mut session = Transport::open(cfg, secrets).await?;
        let init = session
            .send(json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-06-18",
                    "capabilities": {},
                    "clientInfo": {"name": "sage", "version": env!("CARGO_PKG_VERSION")}
                }
            }))
            .await?;
        if let Transport::Web { headers, .. } = &mut session {
            if let Some(v) = init["protocolVersion"].as_str() {
                headers.insert(
                    "mcp-protocol-version",
                    v.parse().map_err(|_| protocol("Invalid MCP version"))?,
                );
            }
        }
        session
            .send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
            .await?;
        let result = session
            .send(json!({
                "jsonrpc": "2.0", "id": 2, "method": method, "params": params
            }))
            .await;
        // Release stateful HTTP sessions even if the tools request failed.
        if let Transport::Web {
            client,
            url,
            headers,
            stream: None,
        } = &session
        {
            if headers.contains_key("mcp-session-id") {
                let _ = client
                    .delete(url.clone())
                    .headers(headers.clone())
                    .timeout(Duration::from_secs(1))
                    .send()
                    .await;
            }
        }
        result
    })
    .await
    .map_err(|_| protocol("MCP request timed out"))?
}

pub async fn call_tool(
    cfg: &McpServerConfig,
    secrets: &BTreeMap<String, String>,
    offline: bool,
    name: &str,
    args: &Value,
) -> Result<Value, McpError> {
    if !cfg.enabled {
        return Err(protocol("Server disabled"));
    }
    if cfg.transport == "builtin" {
        return call_builtin_local_tool(name, args);
    }
    let result = request(
        cfg,
        secrets,
        offline,
        "tools/call",
        json!({"name":name,"arguments":args}),
    )
    .await?;
    if result["isError"] == true {
        return Err(protocol("MCP server reported a tool error"));
    }
    Ok(result)
}

pub async fn probe_mcp_server(
    cfg: &McpServerConfig,
    secrets: &BTreeMap<String, String>,
    offline: bool,
) -> McpServerStatus {
    let result = if cfg.transport == "builtin" && cfg.enabled {
        Ok(builtin_local_tools(&cfg.id))
    } else {
        request(cfg, secrets, offline, "tools/list", json!({}))
            .await
            .and_then(|v| {
                let tools = v["tools"]
                    .as_array()
                    .ok_or_else(|| protocol("Missing tools list"))?;
                Ok(tools
                    .iter()
                    .take(64)
                    .filter_map(|t| {
                        let name = t["name"].as_str()?;
                        Some(McpToolInfo {
                            server_id: cfg.id.clone(),
                            name: name.into(),
                            namespaced_name: tool_name(&cfg.id, name),
                            description: t["description"]
                                .as_str()
                                .unwrap_or_default()
                                .chars()
                                .take(512)
                                .collect(),
                            input_schema: sanitize_schema(&t["inputSchema"]),
                        })
                    })
                    .collect())
            })
    };
    McpServerStatus {
        id: cfg.id.clone(),
        name: cfg.name.clone(),
        transport: cfg.transport.clone(),
        connected: result.is_ok(),
        last_check: Some(Utc::now().to_rfc3339()),
        last_error: result.as_ref().err().map(ToString::to_string),
        tools: result.unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sanitizes_and_namespaces() {
        assert_ne!(tool_name("a-b", "x"), tool_name("a_b", "x"));
        assert!(tool_name("a", &"!".repeat(200)).len() <= 64);
        let schema = json!({"type":"object","$defs":{"s":{"type":"string","default":"b"}},"properties":{"key":{"$ref":"#/$defs/s"}},"required":["key","missing"]});
        assert_eq!(
            sanitize_schema(&schema),
            json!({"type":"object","properties":{"key":{"type":"string"}},"required":["key"]})
        );
    }
    #[test]
    fn reject_remote_secret_headers_without_https() {
        let mut cfg: McpServerConfig = serde_json::from_value(
            json!({"name":"x","id":"a","transport":"http","url":"http://example.org/mcp"}),
        ).unwrap();
        assert!(validate(&cfg, false).is_ok());
        cfg.header_secret_refs.insert("Authorization".into(), "EXAMPLE".into());
        assert!(validate(&cfg, false).is_err());
    }

    #[test]
    fn reject_lookalike_loopback() {
        let cfg: McpServerConfig = serde_json::from_value(
            json!({"name":"x","id":"a","transport":"http","url":"http://localhost.example/mcp"}),
        )
        .unwrap();
        assert!(matches!(
            validate(&cfg, true),
            Err(McpError::LocalOnlyBlocked)
        ));
    }
    #[test]
    fn builtin_local_utilities_work_offline() {
        let tools = builtin_local_tools("sage-local-utilities");
        assert_eq!(tools.len(), 5);
        let conv =
            call_builtin_local_tool("unit_convert", &json!({"value": 0, "from": "c", "to": "f"}))
                .unwrap();
        assert_eq!(conv["result"], 32.0);
    }
}
