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
        mk("world_clock", "Compare two named IANA time zones.", json!({"type":"object","properties":{"zoneA":{"type":"string"},"zoneB":{"type":"string"}},"required":["zoneA","zoneB"]})),
        mk("top_processes", "List top processes ordered by memory usage.", json!({"type":"object","properties":{"limit":{"type":"integer","default":5}}})),
        mk("network_summary", "Summarize local host and network interfaces.", json!({"type":"object","properties":{}})),
        mk("unit_convert", "Convert values between compatible unit families.", json!({"type":"object","properties":{"value":{"type":"number"},"from":{"type":"string"},"to":{"type":"string"}},"required":["value","from","to"]})),
        mk("format_json", "Validate and pretty-print JSON safely.", json!({"type":"object","properties":{"raw":{"type":"string"}},"required":["raw"]})),
    ]
}

pub fn call_builtin_local_tool(name: &str, args: &serde_json::Value) -> Result<serde_json::Value, McpError> {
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
            let val = args["value"].as_f64().ok_or_else(|| McpError::Tool("Missing numeric 'value'.".into()))?;
            let from = args["from"].as_str().ok_or_else(|| McpError::Tool("Missing 'from' unit.".into()))?;
            let to = args["to"].as_str().ok_or_else(|| McpError::Tool("Missing 'to' unit.".into()))?;
            sage_tools::mcp_unit_convert(val, from, to).map_err(|e| McpError::Tool(e.to_string()))
        }
        "format_json" => {
            let raw = args["raw"].as_str().ok_or_else(|| McpError::Tool("Missing 'raw' JSON string.".into()))?;
            sage_tools::mcp_format_json(raw).map_err(|e| McpError::Tool(e.to_string()))
        }
        other => Err(McpError::Tool(format!("Unknown built-in MCP utility: {other}"))),
    }
}

pub async fn probe_mcp_server(
    cfg: &McpServerConfig,
    resolved_secrets: &BTreeMap<String, String>,
    local_only: bool,
) -> McpServerStatus {
    let now = Utc::now().to_rfc3339();
    if cfg.transport == "builtin" {
        return McpServerStatus {
            id: cfg.id.clone(),
            name: cfg.name.clone(),
            transport: cfg.transport.clone(),
            connected: true,
            tools: builtin_local_tools(&cfg.id),
            last_check: Some(now),
            last_error: None,
        };
    }

    if local_only && matches!(cfg.transport.as_str(), "streamable_http" | "sse") {
        let is_local = cfg.endpoint_or_command.starts_with("http://127.0.0.1")
            || cfg.endpoint_or_command.starts_with("http://localhost");
        if !is_local {
            return McpServerStatus {
                id: cfg.id.clone(),
                name: cfg.name.clone(),
                transport: cfg.transport.clone(),
                connected: false,
                tools: vec![],
                last_check: Some(now),
                last_error: Some("Blocked by Local only mode.".into()),
            };
        }
    }

    let result = match cfg.transport.as_str() {
        "stdio" => discover_stdio(cfg, resolved_secrets).await,
        "streamable_http" | "sse" => discover_http(cfg, resolved_secrets).await,
        other => Err(McpError::Protocol(format!("Unsupported transport: {other}"))),
    };

    match result {
        Ok(tools) => McpServerStatus {
            id: cfg.id.clone(),
            name: cfg.name.clone(),
            transport: cfg.transport.clone(),
            connected: true,
            tools,
            last_check: Some(now),
            last_error: None,
        },
        Err(err) => McpServerStatus {
            id: cfg.id.clone(),
            name: cfg.name.clone(),
            transport: cfg.transport.clone(),
            connected: false,
            tools: vec![],
            last_check: Some(now),
            last_error: Some(err.to_string()),
        },
    }
}

async fn discover_stdio(
    cfg: &McpServerConfig,
    resolved_secrets: &BTreeMap<String, String>,
) -> Result<Vec<McpToolInfo>, McpError> {
    let mut cmd = Command::new(&cfg.endpoint_or_command);
    cmd.args(&cfg.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(dir) = &cfg.working_dir {
        if !dir.trim().is_empty() {
            cmd.current_dir(dir);
        }
    }
    for (env_key, secret_ref) in &cfg.env_secret_refs {
        if let Some(val) = resolved_secrets.get(secret_ref) {
            cmd.env(env_key, val);
        }
    }

    let mut child = cmd.spawn()?;
    let mut stdin = child.stdin.take().ok_or_else(|| McpError::Protocol("No stdin pipe".into()))?;
    let stdout = child.stdout.take().ok_or_else(|| McpError::Protocol("No stdout pipe".into()))?;
    let mut lines = BufReader::new(stdout).lines();

    let init = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "sage-desktop", "version": env!("CARGO_PKG_VERSION") }
        }
    });
    stdin.write_all(format!("{init}\n").as_bytes()).await?;
    stdin.flush().await?;
    let _ = tokio::time::timeout(Duration::from_secs(5), lines.next_line()).await;

    let list_req = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} });
    stdin.write_all(format!("{list_req}\n").as_bytes()).await?;
    stdin.flush().await?;

    let reply = tokio::time::timeout(Duration::from_secs(8), lines.next_line())
        .await
        .map_err(|_| McpError::Protocol("Timed out waiting for tools/list".into()))??
        .ok_or_else(|| McpError::Protocol("Server closed stdout before responding".into()))?;

    let _ = child.kill().await;
    parse_tools_list(&cfg.id, &reply)
}

async fn discover_http(
    cfg: &McpServerConfig,
    resolved_secrets: &BTreeMap<String, String>,
) -> Result<Vec<McpToolInfo>, McpError> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()?;
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} });
    let mut req = client
        .post(&cfg.endpoint_or_command)
        .header("Accept", "application/json, text/event-stream")
        .json(&body);
    for (hdr, secret_ref) in &cfg.header_secret_refs {
        if let Some(val) = resolved_secrets.get(secret_ref) {
            req = req.header(hdr, val);
        }
    }
    let resp = req.send().await?;
    let status = resp.status();
    let text = resp.text().await?;
    if !status.is_success() {
        return Err(McpError::Protocol(format!("HTTP {status}: {text}")));
    }
    let json_text = if text.contains("data:") {
        text.lines()
            .find_map(|l| l.strip_prefix("data:").map(|s| s.trim().to_string()))
            .unwrap_or(text)
    } else {
        text
    };
    parse_tools_list(&cfg.id, &json_text)
}

fn parse_tools_list(server_id: &str, raw_json: &str) -> Result<Vec<McpToolInfo>, McpError> {
    let val: serde_json::Value =
        serde_json::from_str(raw_json).map_err(|e| McpError::Protocol(e.to_string()))?;
    let arr = val["result"]["tools"]
        .as_array()
        .ok_or_else(|| McpError::Protocol("Response missing result.tools array".into()))?;
    Ok(arr
        .iter()
        .filter_map(|t| {
            let name = t["name"].as_str()?;
            Some(McpToolInfo {
                server_id: server_id.to_string(),
                namespaced_name: format!("{server_id}::{name}"),
                name: name.to_string(),
                description: t["description"].as_str().unwrap_or("").to_string(),
                input_schema: t["inputSchema"].clone(),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namespaces_same_named_tools_by_server_id() {
        let raw = r#"{"jsonrpc":"2.0","id":1,"result":{"tools":[{"name":"search","description":"s","inputSchema":{}}]}}"#;
        let a = parse_tools_list("srv-a", raw).unwrap();
        let b = parse_tools_list("srv-b", raw).unwrap();
        assert_ne!(a[0].namespaced_name, b[0].namespaced_name);
        assert_eq!(a[0].namespaced_name, "srv-a::search");
    }

    #[test]
    fn builtin_local_utilities_work_offline() {
        let tools = builtin_local_tools("sage-local-utilities");
        assert_eq!(tools.len(), 5);
        let conv = call_builtin_local_tool("unit_convert", &json!({"value": 0, "from": "c", "to": "f"})).unwrap();
        assert_eq!(conv["result"], 32.0);
    }
}
