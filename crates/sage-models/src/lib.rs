use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Duration;
use thiserror::Error;
use tokio_tungstenite::{connect_async, tungstenite::Message};

#[derive(Debug, Error)]
pub enum ModelError {
    #[error("Blocked by Local only mode: {0}")]
    LocalOnlyBlocked(String),
    #[error("Missing credentials: {0}")]
    MissingKey(String),
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Provider returned error: {0}")]
    Provider(String),
    #[error("WebSocket error: {0}")]
    WebSocket(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelReply {
    pub route: String,
    pub model: String,
    pub text: String,
    pub tool_calls: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionTestResult {
    pub provider: String,
    pub ok: bool,
    pub message: String,
    pub models: Vec<String>,
    pub supports_tools: bool,
    pub supports_live_audio: bool,
    pub supports_live_video: bool,
}

pub fn is_loopback_url(raw: &str) -> bool {
    let Ok(parsed) = url::Url::parse(raw) else {
        return false;
    };
    matches!(
        parsed.host_str(),
        Some("127.0.0.1") | Some("localhost") | Some("::1")
    )
}

fn http_client() -> Result<reqwest::Client, ModelError> {
    Ok(reqwest::Client::builder()
        .timeout(Duration::from_secs(45))
        .build()?)
}

pub async fn query_gemini_text(
    api_key: &str,
    model: &str,
    system_instruction: &str,
    prompt: &str,
    local_only: bool,
) -> Result<ModelReply, ModelError> {
    if local_only {
        return Err(ModelError::LocalOnlyBlocked("Gemini text requires cloud access.".into()));
    }
    if api_key.trim().is_empty() {
        return Err(ModelError::MissingKey("GEMINI_API_KEY is not configured.".into()));
    }
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={api_key}"
    );
    let body = json!({
        "systemInstruction": {
            "parts": [{ "text": system_instruction }]
        },
        "contents": [{
            "role": "user",
            "parts": [{ "text": prompt }]
        }]
    });
    let resp = http_client()?.post(&url).json(&body).send().await?;
    let status = resp.status();
    let json: serde_json::Value = resp.json().await?;
    if !status.is_success() {
        let msg = json["error"]["message"].as_str().unwrap_or("Unknown Gemini error");
        return Err(ModelError::Provider(format!("{status}: {msg}")));
    }
    let text = json["candidates"][0]["content"]["parts"]
        .as_array()
        .map(|parts| {
            parts
                .iter()
                .filter_map(|p| p["text"].as_str())
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default();

    Ok(ModelReply {
        route: "gemini_text".to_string(),
        model: model.to_string(),
        text,
        tool_calls: Vec::new(),
    })
}

/// Tests Gemini Live WebSocket handshake + `BidiGenerateContent` setup frame acknowledgement.
pub async fn test_gemini_live(
    api_key: &str,
    model: &str,
    local_only: bool,
) -> Result<ConnectionTestResult, ModelError> {
    if local_only {
        return Err(ModelError::LocalOnlyBlocked("Gemini Live requires cloud access.".into()));
    }
    if api_key.trim().is_empty() {
        return Err(ModelError::MissingKey("GEMINI_API_KEY is not configured.".into()));
    }
    let normalized_model = if model.starts_with("models/") {
        model.to_string()
    } else {
        format!("models/{model}")
    };
    let ws_url = format!(
        "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent?key={api_key}"
    );
    let (mut ws, _) = tokio::time::timeout(Duration::from_secs(12), connect_async(&ws_url))
        .await
        .map_err(|_| ModelError::WebSocket("Gemini Live handshake timed out.".into()))?
        .map_err(|e| ModelError::WebSocket(e.to_string()))?;

    let setup = json!({
        "setup": {
            "model": normalized_model,
            "generationConfig": {
                "responseModalities": ["AUDIO"],
                "speechConfig": {
                    "voiceConfig": {
                        "prebuiltVoiceConfig": {
                            "voiceName": "Puck"
                        }
                    }
                }
            },
            "systemInstruction": {
                "parts": [{ "text": "You are Sage, a concise Windows 11 desktop assistant." }]
            }
        }
    });
    ws.send(Message::Text(setup.to_string().into()))
        .await
        .map_err(|e| ModelError::WebSocket(e.to_string()))?;

    let ack = tokio::time::timeout(Duration::from_secs(10), ws.next()).await;
    let _ = ws.close(None).await;

    match ack {
        Ok(Some(Ok(Message::Text(txt)))) if txt.contains("setupComplete") => {
            Ok(ConnectionTestResult {
                provider: "gemini_live".to_string(),
                ok: true,
                message: "Gemini Live setupComplete acknowledged.".to_string(),
                models: vec![normalized_model],
                supports_tools: true,
                supports_live_audio: true,
                supports_live_video: true,
            })
        }
        Ok(Some(Ok(Message::Text(txt)))) => Ok(ConnectionTestResult {
            provider: "gemini_live".to_string(),
            ok: false,
            message: format!("Unexpected Live response: {}", txt.chars().take(240).collect::<String>()),
            models: vec![normalized_model],
            supports_tools: false,
            supports_live_audio: false,
            supports_live_video: false,
        }),
        Ok(Some(Ok(Message::Close(frame)))) => {
            let reason = frame.map(|f| f.reason.to_string()).unwrap_or_else(|| "closed".into());
            Err(ModelError::WebSocket(format!("Gemini Live closed connection: {reason}")))
        }
        Ok(Some(Err(e))) => Err(ModelError::WebSocket(e.to_string())),
        Ok(None) => Err(ModelError::WebSocket("Gemini Live closed before acknowledging setup.".into())),
        Err(_) => Err(ModelError::WebSocket("Timed out waiting for setupComplete.".into())),
        _ => Err(ModelError::WebSocket("Received non-text frame during setup check.".into())),
    }
}

pub async fn query_openrouter(
    api_key: &str,
    model: &str,
    system_instruction: &str,
    prompt: &str,
    local_only: bool,
) -> Result<ModelReply, ModelError> {
    if local_only {
        return Err(ModelError::LocalOnlyBlocked("OpenRouter requires cloud access.".into()));
    }
    if api_key.trim().is_empty() {
        return Err(ModelError::MissingKey("OPENROUTER_API_KEY is not configured.".into()));
    }
    let body = json!({
        "model": model,
        "messages": [
            { "role": "system", "content": system_instruction },
            { "role": "user", "content": prompt }
        ]
    });
    let resp = http_client()?
        .post("https://openrouter.ai/api/v1/chat/completions")
        .bearer_auth(api_key)
        .header("X-Title", "Sage Desktop")
        .json(&body)
        .send()
        .await?;
    let status = resp.status();
    let json: serde_json::Value = resp.json().await?;
    if !status.is_success() {
        let msg = json["error"]["message"].as_str().unwrap_or("OpenRouter error");
        return Err(ModelError::Provider(format!("{status}: {msg}")));
    }
    let text = json["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    Ok(ModelReply {
        route: "openrouter".to_string(),
        model: model.to_string(),
        text,
        tool_calls: Vec::new(),
    })
}

pub async fn list_openrouter_models(api_key: &str, local_only: bool) -> Result<Vec<String>, ModelError> {
    if local_only {
        return Err(ModelError::LocalOnlyBlocked("OpenRouter model refresh blocked in Local only mode.".into()));
    }
    let mut req = http_client()?.get("https://openrouter.ai/api/v1/models");
    if !api_key.trim().is_empty() {
        req = req.bearer_auth(api_key);
    }
    let resp = req.send().await?;
    let json: serde_json::Value = resp.json().await?;
    let mut models: Vec<String> = json["data"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m["id"].as_str().map(String::from))
                .take(150)
                .collect()
        })
        .unwrap_or_default();
    models.sort();
    Ok(models)
}

pub async fn list_ollama_models(base_url: &str, local_only: bool) -> Result<Vec<String>, ModelError> {
    if local_only && !is_loopback_url(base_url) {
        return Err(ModelError::LocalOnlyBlocked(
            "Only loopback Ollama URLs (127.0.0.1 / localhost) are permitted in Local only mode.".into(),
        ));
    }
    let endpoint = format!("{}/api/tags", base_url.trim_end_matches('/'));
    let resp = http_client()?.get(&endpoint).send().await?;
    let json: serde_json::Value = resp.json().await?;
    Ok(json["models"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m["name"].as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default())
}

pub async fn query_ollama(
    base_url: &str,
    model: &str,
    system_instruction: &str,
    prompt: &str,
    local_only: bool,
) -> Result<ModelReply, ModelError> {
    if local_only && !is_loopback_url(base_url) {
        return Err(ModelError::LocalOnlyBlocked(
            "Only loopback Ollama URLs are permitted in Local only mode.".into(),
        ));
    }
    let endpoint = format!("{}/api/chat", base_url.trim_end_matches('/'));
    let body = json!({
        "model": model,
        "stream": false,
        "messages": [
            { "role": "system", "content": system_instruction },
            { "role": "user", "content": prompt }
        ]
    });
    let resp = http_client()?.post(&endpoint).json(&body).send().await?;
    let status = resp.status();
    let json: serde_json::Value = resp.json().await?;
    if !status.is_success() {
        let msg = json["error"].as_str().unwrap_or("Ollama error");
        return Err(ModelError::Provider(format!("{status}: {msg}")));
    }
    let text = json["message"]["content"].as_str().unwrap_or_default().to_string();
    Ok(ModelReply {
        route: "ollama".to_string(),
        model: model.to_string(),
        text,
        tool_calls: Vec::new(),
    })
}

/// Builds the typed Gemini Live tool declarations matching Sage's local CUA/guidance contract.
pub fn sage_live_tool_declarations() -> serde_json::Value {
    json!([
        {
            "functionDeclarations": [
                {
                    "name": "highlight",
                    "description": "Outline a target control on screen with a floating instruction (Guide mode).",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "label": { "type": "STRING", "description": "Short instruction shown beside the control." },
                            "norm_x": { "type": "NUMBER" },
                            "norm_y": { "type": "NUMBER" },
                            "norm_w": { "type": "NUMBER" },
                            "norm_h": { "type": "NUMBER" }
                        },
                        "required": ["label", "norm_x", "norm_y", "norm_w", "norm_h"]
                    }
                },
                {
                    "name": "start_timer",
                    "description": "Start a local countdown timer.",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "label": { "type": "STRING" },
                            "duration_secs": { "type": "INTEGER" }
                        },
                        "required": ["label", "duration_secs"]
                    }
                },
                {
                    "name": "calculate",
                    "description": "Evaluate a safe math expression locally.",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "expression": { "type": "STRING" }
                        },
                        "required": ["expression"]
                    }
                }
            ]
        }
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_check_allows_only_local_ollama() {
        assert!(is_loopback_url("http://127.0.0.1:11434"));
        assert!(is_loopback_url("http://localhost:11434"));
        assert!(!is_loopback_url("https://api.example.com"));
    }
}
