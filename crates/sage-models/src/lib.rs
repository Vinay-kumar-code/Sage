#![recursion_limit = "256"]

use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Duration;
use thiserror::Error;
use tokio::net::TcpStream;
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

pub use sage_core::{DEFAULT_DICTATION_MODEL, DEFAULT_TRANSLATION_MODEL};

pub const DEFAULT_LIVE_MODEL: &str = "gemini-4-live";
pub const MAX_CUSTOM_VOCABULARY: usize = 1000;
pub const MAX_LANGUAGE_CODES: usize = 32;

/// Preset real-time transcription models for Dictation (`Ctrl+Alt+D`).
pub const PRESET_DICTATION_MODELS: &[&str] = &[
    DEFAULT_DICTATION_MODEL,
    "gemini-3.5-transcribe-live",
];

/// Preset real-time speech-to-speech translation models (`Ctrl+Alt+T`).
pub const PRESET_TRANSLATION_MODELS: &[&str] = &[
    DEFAULT_TRANSLATION_MODEL,
    "gemini-3.5-live-translate-preview",
];

/// Current Gemini Live model presets (users can also enter any custom model ID
/// or refresh the list directly from Google's `/v1beta/models` endpoint).
pub const PRESET_LIVE_MODELS: &[(&str, &str, &str)] = &[
    ("gemini-4-live", "Gemini 4 Live", "Latest stable low-latency Live audio/video model (BidiGenerateContent)"),
    ("gemini-3.8-live", "Gemini 3.8 Live", "Flagship low-latency voice and video dialogue (v1beta/v1alpha)"),
    ("gemini-3.8-live-extended-thinking", "Gemini 3.8 Live Extended Thinking", "Background reasoning during real-time audio sessions"),
    ("gemini-live-1", "Gemini Live 1", "Production GA conversational voice & tool-calling model"),
    ("gemini-3.1-flash-live-preview", "Gemini 3.1 Flash Live Preview", "Preview low-latency Live dialogue model"),
];

pub type LiveWsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Debug, Error)]
pub enum ModelError {
    #[error("Blocked by Offline mode: {0}")]
    OfflineBlocked(String),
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
pub struct LiveModelInfo {
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub source: String, // "api" | "preset"
    pub bidi_confirmed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionTestResult {
    pub provider: String,
    pub ok: bool,
    pub message: String,
    pub api_version: Option<String>,
    pub models: Vec<String>,
    pub supports_tools: bool,
    pub supports_live_audio: bool,
    pub supports_live_video: bool,
}

#[derive(Debug)]
pub struct ConnectedLiveSession {
    pub ws: LiveWsStream,
    pub model: String,
    pub api_version: String,
    pub setup_mode: String, // "full" | "minimal"
}

pub fn normalize_live_model(model: &str) -> String {
    normalize_model_with_default(model, DEFAULT_LIVE_MODEL)
}

pub fn normalize_model_with_default(model: &str, default_model: &str) -> String {
    let trimmed = model.trim();
    if trimmed.is_empty() {
        format!("models/{default_model}")
    } else if trimmed.starts_with("models/") {
        trimmed.to_string()
    } else {
        format!("models/{trimmed}")
    }
}

fn clean_string_list(items: &[String], max: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for raw in items {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_ascii_lowercase()) {
            out.push(trimmed.to_string());
            if out.len() >= max {
                break;
            }
        }
    }
    out
}

fn is_dedicated_transcription_or_translation_model(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    lower.contains("transcribe") || lower.contains("live-translate")
}

pub fn api_version_candidates(preferred: &str) -> Vec<&'static str> {
    match preferred.trim().to_ascii_lowercase().as_str() {
        "v1alpha" => vec!["v1alpha"],
        "v1beta" => vec!["v1beta"],
        _ => vec!["v1beta", "v1alpha"],
    }
}

pub fn gemini_live_ws_url(api_key: &str, api_version: &str) -> Result<String, ModelError> {
    gemini_live_ws_url_with_base("wss://generativelanguage.googleapis.com", api_key, api_version)
}

fn gemini_live_ws_url_with_base(
    ws_base: &str,
    api_key: &str,
    api_version: &str,
) -> Result<String, ModelError> {
    let ver = match api_version {
        "v1alpha" => "v1alpha",
        _ => "v1beta",
    };
    let trimmed_base = ws_base.trim_end_matches('/');
    let base = format!(
        "{trimmed_base}/ws/google.ai.generativelanguage.{ver}.GenerativeService.BidiGenerateContent"
    );
    let parsed = url::Url::parse_with_params(&base, &[("key", api_key.trim())])
        .map_err(|e| ModelError::WebSocket(format!("Invalid Live endpoint URL: {e}")))?;
    Ok(parsed.to_string())
}

pub fn build_live_setup_payload(
    normalized_model: &str,
    voice_name: &str,
    system_instruction: &str,
    include_transcriptions: bool,
    include_tools: bool,
) -> serde_json::Value {
    let voice = if voice_name.trim().is_empty() {
        "Puck"
    } else {
        voice_name.trim()
    };
    let mut setup = json!({
        "model": normalized_model,
        "generationConfig": {
            "responseModalities": ["AUDIO"],
            "speechConfig": {
                "voiceConfig": {
                    "prebuiltVoiceConfig": {
                        "voiceName": voice
                    }
                }
            }
        }
    });
    let sys = system_instruction.trim();
    if !sys.is_empty() {
        setup["systemInstruction"] = json!({
            "parts": [{ "text": sys }]
        });
    }
    if include_transcriptions {
        setup["inputAudioTranscription"] = json!({});
        setup["outputAudioTranscription"] = json!({});
    }
    if include_tools {
        setup["tools"] = sage_live_tool_declarations();
    }
    json!({ "setup": setup })
}

/// Non-deprecated `realtimeInput.audio` message (replaces deprecated `mediaChunks`).
pub fn build_realtime_audio_msg(pcm_base64: &str, sample_rate: u32) -> serde_json::Value {
    json!({
        "realtimeInput": {
            "audio": {
                "mimeType": format!("audio/pcm;rate={sample_rate}"),
                "data": pcm_base64
            }
        }
    })
}

/// Non-deprecated `realtimeInput.video` message (replaces deprecated `mediaChunks`).
pub fn build_realtime_video_msg(image_base64: &str, mime_type: &str) -> serde_json::Value {
    json!({
        "realtimeInput": {
            "video": {
                "mimeType": mime_type,
                "data": image_base64
            }
        }
    })
}

pub fn build_audio_stream_end_msg() -> serde_json::Value {
    json!({
        "realtimeInput": {
            "audioStreamEnd": true
        }
    })
}

pub fn build_client_text_msg(text: &str) -> serde_json::Value {
    json!({
        "clientContent": {
            "turns": [
                {
                    "role": "user",
                    "parts": [{ "text": text }]
                }
            ],
            "turnComplete": true
        }
    })
}

pub fn build_tool_response_msg(responses: Vec<(String, String, serde_json::Value)>) -> serde_json::Value {
    let function_responses: Vec<serde_json::Value> = responses
        .into_iter()
        .map(|(id, name, output)| {
            json!({
                "id": id,
                "name": name,
                "response": output
            })
        })
        .collect();
    json!({
        "toolResponse": {
            "functionResponses": function_responses
        }
    })
}

fn decode_ws_text(msg: &Message) -> Option<String> {
    match msg {
        Message::Text(txt) => Some(txt.to_string()),
        Message::Binary(bytes) => String::from_utf8(bytes.to_vec()).ok(),
        _ => None,
    }
}

pub fn dictation_api_version_candidates() -> &'static [&'static str] {
    &["v1beta", "v1alpha"]
}

fn dictation_model_candidates(model: &str, translate: bool) -> Vec<String> {
    let primary = normalize_model_with_default(
        model,
        if translate {
            DEFAULT_TRANSLATION_MODEL
        } else {
            DEFAULT_DICTATION_MODEL
        },
    );
    let mut out = vec![primary.clone()];
    if !translate {
        let short = primary.strip_prefix("models/").unwrap_or(&primary);
        if PRESET_DICTATION_MODELS
            .iter()
            .any(|preset| preset.eq_ignore_ascii_case(short))
        {
            for preset in PRESET_DICTATION_MODELS {
                let candidate = format!("models/{preset}");
                if !out.iter().any(|existing| existing.eq_ignore_ascii_case(&candidate)) {
                    out.push(candidate);
                }
            }
        }
    }
    out
}

fn build_dictation_setup_variant(
    normalized_model: &str,
    voice: &sage_core::VoiceSettings,
    variant: &str,
) -> serde_json::Value {
    let target = voice.translate_to.trim();
    if !target.is_empty() {
        // Live Translate models (gemini-4-live-translate and gemini-3.5-live-translate-preview)
        // only accept AUDIO output modality; translated text streams via outputAudioTranscription.
        // Keep inputAudioTranscription empty so transcribe-only fields (mode, languageCodes,
        // customVocabulary) do not trigger setup rejections (1007).
        let mut setup = json!({
            "model": normalized_model,
            "outputAudioTranscription": {},
            "generationConfig": {
                "responseModalities": ["AUDIO"],
                "translationConfig": {
                    "targetLanguageCode": target,
                    "echoTargetLanguage": false
                }
            }
        });
        if variant != "translate_minimal" {
            setup["inputAudioTranscription"] = json!({});
        }
        return json!({ "setup": setup });
    }
    let mut tx_cfg = serde_json::Map::new();
    if variant != "dictation_minimal" {
        let langs = clean_string_list(&voice.dictation_languages, MAX_LANGUAGE_CODES);
        if !langs.is_empty() {
            tx_cfg.insert("languageCodes".into(), json!(langs));
        }
        let vocab = clean_string_list(&voice.vocabulary, MAX_CUSTOM_VOCABULARY);
        if !vocab.is_empty() {
            tx_cfg.insert("customVocabulary".into(), json!(vocab));
        }
        if variant == "dictation" {
            tx_cfg.insert(
                "mode".into(),
                json!(if voice.verbatim { "VERBATIM" } else { "SMART" }),
            );
        }
    }
    json!({
        "setup": {
            "model": normalized_model,
            "generationConfig": { "responseModalities": ["TEXT"] },
            "inputAudioTranscription": serde_json::Value::Object(tx_cfg)
        }
    })
}

pub fn dictation_setup(voice: &sage_core::VoiceSettings) -> serde_json::Value {
    let translate = !voice.translate_to.trim().is_empty();
    let model = if translate {
        normalize_model_with_default(&voice.translation_model, DEFAULT_TRANSLATION_MODEL)
    } else {
        normalize_model_with_default(&voice.dictation_model, DEFAULT_DICTATION_MODEL)
    };
    let variant = if translate { "translate" } else { "dictation" };
    build_dictation_setup_variant(&model, voice, variant)
}

fn is_auth_or_fatal_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("timed out")
        || lower.contains("api key")
        || lower.contains("api_key")
        || lower.contains("unauthenticated")
        || lower.contains("permission_denied")
        || lower.contains("permission denied")
        || lower.contains("401")
        || lower.contains("403")
        || lower.contains("quota")
        || lower.contains("resource_exhausted")
}

fn is_model_unavailable_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("not found")
        || lower.contains("is not supported")
        || lower.contains("not supported for bidi")
        || lower.contains("does not support")
        || lower.contains("unsupported model")
        || lower.contains("unknown model")
        || lower.contains("invalid model")
        || lower.contains("404")
        || lower.contains("1008")
        || (lower.contains("model") && lower.contains("unavailable"))
}

fn is_setup_field_rejection(msg: &str) -> bool {
    if is_model_unavailable_error(msg) || is_auth_or_fatal_error(msg) {
        return false;
    }
    let lower = msg.to_ascii_lowercase();
    lower.contains("1007")
        || lower.contains("1003")
        || lower.contains("invalid_argument")
        || lower.contains("invalid argument")
        || lower.contains("unknown name")
        || lower.contains("cannot find field")
        || lower.contains("transcription")
        || lower.contains("customvocabulary")
        || lower.contains("custom_vocabulary")
        || lower.contains("languagecodes")
        || lower.contains("language_codes")
        || lower.contains("mode")
}

pub async fn connect_dictation(
    key: &str,
    voice: &sage_core::VoiceSettings,
) -> Result<ConnectedLiveSession, ModelError> {
    connect_dictation_with_base(
        "wss://generativelanguage.googleapis.com",
        key,
        voice,
        false,
    )
    .await
}

async fn connect_dictation_with_base(
    ws_base: &str,
    key: &str,
    voice: &sage_core::VoiceSettings,
    local_only: bool,
) -> Result<ConnectedLiveSession, ModelError> {
    if local_only {
        return Err(ModelError::OfflineBlocked(
            "Dictation and translation require cloud access.".into(),
        ));
    }
    if key.trim().is_empty() {
        return Err(ModelError::MissingKey(
            "GEMINI_API_KEY is not configured. Save it in Connections → API Keys Vault.".into(),
        ));
    }
    let translate = !voice.translate_to.trim().is_empty();
    let models = dictation_model_candidates(
        if translate {
            &voice.translation_model
        } else {
            &voice.dictation_model
        },
        translate,
    );
    let variants: &[&str] = if translate {
        &["translate", "translate_minimal"]
    } else {
        &["dictation", "dictation_no_mode", "dictation_minimal"]
    };
    let mut errors = Vec::new();
    for (model_idx, model) in models.iter().enumerate() {
        let mut saw_model_err = false;
        let mut stop_all = false;
        for ver in dictation_api_version_candidates() {
            let mut try_variants = true;
            for variant in variants.iter() {
                if !try_variants {
                    break;
                }
                let setup = build_dictation_setup_variant(model, voice, variant);
                match try_connect_once_at(ws_base, key, model, ver, setup, variant).await {
                    Ok(sess) => return Ok(sess),
                    Err(ModelError::WebSocket(msg)) => {
                        let fatal = is_auth_or_fatal_error(&msg);
                        let model_err = is_model_unavailable_error(&msg);
                        let field_err = is_setup_field_rejection(&msg);
                        if model_err {
                            saw_model_err = true;
                        }
                        errors.push(format!("{model} ({ver}/{variant}): {msg}"));
                        if fatal {
                            stop_all = true;
                            break;
                        }
                        if !field_err {
                            try_variants = false;
                        }
                    }
                    Err(err) => {
                        errors.push(err.to_string());
                        stop_all = true;
                        break;
                    }
                }
            }
            if stop_all {
                break;
            }
        }
        if stop_all || (model_idx + 1 < models.len() && !saw_model_err) {
            break;
        }
    }
    Err(ModelError::WebSocket(errors.join(" | ")))
}

/// Tests the dictation or live-translation WebSocket handshake without capturing audio.
pub async fn test_dictation_connection(
    api_key: &str,
    voice: &sage_core::VoiceSettings,
    translate_mode: bool,
    local_only: bool,
) -> Result<ConnectionTestResult, ModelError> {
    let mut effective = voice.clone();
    if translate_mode {
        if effective.translate_to.trim().is_empty() {
            effective.translate_to = "en".into();
        }
    } else {
        effective.translate_to.clear();
    }
    let mut sess = connect_dictation_with_base(
        "wss://generativelanguage.googleapis.com",
        api_key,
        &effective,
        local_only,
    )
    .await?;
    let _ = sess.ws.close(None).await;

    let label = if translate_mode {
        "gemini_translation"
    } else {
        "gemini_dictation"
    };
    let setup_note = match sess.setup_mode.as_str() {
        "dictation" => "full transcription config ready",
        "dictation_no_mode" => "connected without mode flag (fallback)",
        "dictation_minimal" => "connected with minimal transcription config (fallback)",
        "translate" => "audio output and live transcripts ready",
        "translate_minimal" => "connected without input transcription (fallback)",
        other => other,
    };
    Ok(ConnectionTestResult {
        provider: label.to_string(),
        ok: true,
        message: format!(
            "Connected to {} via {} ({setup_note}).",
            sess.model, sess.api_version
        ),
        api_version: Some(sess.api_version),
        models: vec![sess.model],
        supports_tools: false,
        supports_live_audio: translate_mode,
        supports_live_video: false,
    })
}

async fn try_connect_once(
    api_key: &str,
    normalized_model: &str,
    api_version: &str,
    setup: serde_json::Value,
    mode: &str,
) -> Result<ConnectedLiveSession, ModelError> {
    try_connect_once_at(
        "wss://generativelanguage.googleapis.com",
        api_key,
        normalized_model,
        api_version,
        setup,
        mode,
    )
    .await
}

async fn try_connect_once_at(
    ws_base: &str,
    api_key: &str,
    normalized_model: &str,
    api_version: &str,
    setup: serde_json::Value,
    mode: &str,
) -> Result<ConnectedLiveSession, ModelError> {
    let ws_url = gemini_live_ws_url_with_base(ws_base, api_key, api_version)?;
    let (mut ws, _) = tokio::time::timeout(Duration::from_secs(12), connect_async(&ws_url))
        .await
        .map_err(|_| {
            ModelError::WebSocket(format!(
                "Timed out connecting to Gemini Live ({api_version})."
            ))
        })?
        .map_err(|e| ModelError::WebSocket(format!("Connection failed ({api_version}): {e}")))?;

    ws.send(Message::Text(setup.to_string().into()))
        .await
        .map_err(|e| ModelError::WebSocket(format!("Failed sending setup ({api_version}): {e}")))?;

    let ack = tokio::time::timeout(Duration::from_secs(12), ws.next()).await;
    match ack {
        Ok(Some(Ok(msg))) => {
            if let Some(txt) = decode_ws_text(&msg) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&txt) {
                    if val.get("setupComplete").is_some() {
                        return Ok(ConnectedLiveSession {
                            ws,
                            model: normalized_model.to_string(),
                            api_version: api_version.to_string(),
                            setup_mode: mode.into(),
                        });
                    }
                    if let Some(err) = val.get("error") {
                        let detail = err["message"]
                            .as_str()
                            .unwrap_or("request rejected");
                        let code = err["code"]
                            .as_i64()
                            .map(|c| format!("{c} "))
                            .unwrap_or_default();
                        let _ = ws.close(None).await;
                        return Err(ModelError::WebSocket(format!(
                            "Server rejected setup ({api_version}): {code}{}",
                            detail.chars().take(280).collect::<String>()
                        )));
                    }
                }
                let _ = ws.close(None).await;
                return Err(ModelError::WebSocket(format!(
                    "Unexpected setup response ({api_version}): {}",
                    txt.chars().take(280).collect::<String>()
                )));
            }
            if let Message::Close(frame) = msg {
                let reason = frame
                    .map(|f| format!("{} {}", f.code, f.reason))
                    .unwrap_or_else(|| "closed".into());
                return Err(ModelError::WebSocket(format!(
                    "Server rejected setup ({api_version}): {reason}"
                )));
            }
            let _ = ws.close(None).await;
            Err(ModelError::WebSocket(format!(
                "Received unexpected frame during setup ({api_version})."
            )))
        }
        Ok(Some(Err(e))) => Err(ModelError::WebSocket(format!("WebSocket error ({api_version}): {e}"))),
        Ok(None) => Err(ModelError::WebSocket(format!(
            "Connection closed before setupComplete ({api_version})."
        ))),
        Err(_) => {
            let _ = ws.close(None).await;
            Err(ModelError::WebSocket(format!(
                "Timed out waiting for setupComplete ({api_version})."
            )))
        }
    }
}

/// Connects to Gemini Live (`BidiGenerateContent`) trying `v1beta` then `v1alpha` (when
/// `api_version == "auto"`), and falls back to minimal setup if a specific model rejects
/// optional transcription/tool fields.
pub async fn connect_gemini_live_with_fallback(
    api_key: &str,
    model: &str,
    preferred_api_version: &str,
    voice_name: &str,
    system_instruction: &str,
    local_only: bool,
    extra_tools: &[serde_json::Value],
) -> Result<ConnectedLiveSession, ModelError> {
    if local_only {
        return Err(ModelError::OfflineBlocked("Gemini Live requires cloud access.".into()));
    }
    if api_key.trim().is_empty() {
        return Err(ModelError::MissingKey(
            "GEMINI_API_KEY is not configured. Save it in Connections → API Keys Vault.".into(),
        ));
    }

    let normalized_model = normalize_live_model(model);
    let mut last_err = ModelError::WebSocket("No connection attempts made.".into());

    for ver in api_version_candidates(preferred_api_version) {
        let mut setup = build_live_setup_payload(
            &normalized_model,
            voice_name,
            system_instruction,
            true,
            true,
        );
        if let Some(decls) = setup["setup"]["tools"][0]["functionDeclarations"].as_array_mut() {
            decls.extend_from_slice(extra_tools)
        }
        match try_connect_once(api_key, &normalized_model, ver, setup, "full").await {
            Ok(sess) => return Ok(sess),
            Err(err_full) => {
                // Retry once without transcription/tools in case this model variant rejects optional setup fields.
                let err_text = err_full.to_string().to_lowercase();
                let maybe_field_rejection = err_text.contains("invalid")
                    || err_text.contains("unknown")
                    || err_text.contains("transcription")
                    || err_text.contains("tool")
                    || err_text.contains("1007")
                    || err_text.contains("1003");
                if maybe_field_rejection {
                    if !extra_tools.is_empty() {
                        let plain = build_live_setup_payload(
                            &normalized_model,
                            voice_name,
                            system_instruction,
                            true,
                            true,
                        );
                        if let Ok(sess) =
                            try_connect_once(api_key, &normalized_model, ver, plain, "builtin")
                                .await
                        {
                            return Ok(sess);
                        }
                    }
                    let minimal = build_live_setup_payload(
                        &normalized_model,
                        voice_name,
                        system_instruction,
                        false,
                        false,
                    );
                    if let Ok(sess) =
                        try_connect_once(api_key, &normalized_model, ver, minimal, "minimal").await
                    {
                        return Ok(sess);
                    }
                }
                last_err = err_full;
            }
        }
    }

    Err(last_err)
}

/// Tests Gemini Live WebSocket handshake + `BidiGenerateContent` setup frame acknowledgement.
pub async fn test_gemini_live(
    api_key: &str,
    model: &str,
    preferred_api_version: &str,
    voice_name: &str,
    local_only: bool,
) -> Result<ConnectionTestResult, ModelError> {
    let mut sess = connect_gemini_live_with_fallback(
        api_key,
        model,
        preferred_api_version,
        voice_name,
        "You are Sage, a concise Windows 11 desktop assistant.",
        local_only,
        &[],
    )
    .await?;
    let _ = sess.ws.close(None).await;

    let setup_note = if sess.setup_mode == "full" {
        "audio, video, transcriptions, and tools ready"
    } else {
        "minimal setup succeeded (transcriptions/tools rejected by this model variant)"
    };
    Ok(ConnectionTestResult {
        provider: "gemini_live".to_string(),
        ok: true,
        message: format!(
            "Connected to {} via {} ({setup_note}).",
            sess.model, sess.api_version
        ),
        api_version: Some(sess.api_version),
        models: vec![sess.model],
        supports_tools: sess.setup_mode == "full",
        supports_live_audio: true,
        supports_live_video: true,
    })
}

/// Lists Live-capable Gemini models reported by `/v1beta/models` (filtering for
/// `bidiGenerateContent`), merged with current presets so users always see options.
pub async fn list_gemini_live_models(
    api_key: &str,
    local_only: bool,
) -> Result<Vec<LiveModelInfo>, ModelError> {
    if local_only {
        return Err(ModelError::OfflineBlocked("Refreshing Gemini Live models requires cloud access.".into()));
    }
    if api_key.trim().is_empty() {
        return Err(ModelError::MissingKey("GEMINI_API_KEY is not configured.".into()));
    }

    let endpoint = url::Url::parse_with_params(
        "https://generativelanguage.googleapis.com/v1beta/models",
        &[("pageSize", "100")],
    )
    .map_err(|e| ModelError::Provider(e.to_string()))?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let resp = client
        .get(endpoint)
        .header("x-goog-api-key", api_key.trim())
        .send()
        .await
        .map_err(reqwest::Error::without_url)?;
    let status = resp.status();
    let json: serde_json::Value = resp.json().await.map_err(reqwest::Error::without_url)?;
    if !status.is_success() {
        let msg = json["error"]["message"].as_str().unwrap_or("Failed to list Gemini models");
        return Err(ModelError::Provider(format!("{status}: {msg}")));
    }

    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();

    if let Some(arr) = json["models"].as_array() {
        for m in arr {
            let raw_name = m["name"].as_str().unwrap_or("");
            let id = raw_name.strip_prefix("models/").unwrap_or(raw_name).trim();
            if id.is_empty() {
                continue;
            }
            let methods = m["supportedGenerationMethods"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let supports_bidi = methods
                .iter()
                .any(|meth| meth.eq_ignore_ascii_case("bidiGenerateContent"));
            let name_looks_live = id.contains("live") || id.contains("native-audio");
            if (supports_bidi || name_looks_live)
                && !is_dedicated_transcription_or_translation_model(id)
            {
                seen.insert(id.to_string());
                out.push(LiveModelInfo {
                    id: id.to_string(),
                    display_name: m["displayName"].as_str().unwrap_or(id).to_string(),
                    description: m["description"].as_str().unwrap_or("Live API model").chars().take(120).collect(),
                    source: "api".to_string(),
                    bidi_confirmed: supports_bidi,
                });
            }
        }
    }

    for (id, label, desc) in PRESET_LIVE_MODELS {
        if !seen.contains(*id) {
            out.push(LiveModelInfo {
                id: (*id).to_string(),
                display_name: (*label).to_string(),
                description: (*desc).to_string(),
                source: "preset".to_string(),
                bidi_confirmed: false,
            });
        }
    }

    Ok(out)
}

pub fn preset_live_models() -> Vec<LiveModelInfo> {
    PRESET_LIVE_MODELS
        .iter()
        .map(|(id, label, desc)| LiveModelInfo {
            id: (*id).to_string(),
            display_name: (*label).to_string(),
            description: (*desc).to_string(),
            source: "preset".to_string(),
            bidi_confirmed: false,
        })
        .collect()
}

/// Builds the typed Gemini Live tool declarations unifying Observe, Guide, Execute,
/// and all four timer types (countdown, stopwatch, Pomodoro, and 20-20-20 eye care).
pub fn sage_live_tool_declarations() -> serde_json::Value {
    json!([
        {
            "functionDeclarations": [
                {
                    "name": "get_current_datetime",
                    "description": "Return the local date, weekday, time zone, and 12/24-hour clock.",
                    "parameters": { "type": "OBJECT", "properties": {} }
                },
                {
                    "name": "get_system_status",
                    "description": "Return CPU, RAM, disk, and battery readings for this PC.",
                    "parameters": { "type": "OBJECT", "properties": {} }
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
                },
                {
                    "name": "start_timer",
                    "description": "Start a normal countdown timer or reminder with a floating pill.",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "label": { "type": "STRING" },
                            "duration_secs": { "type": "INTEGER" },
                            "is_reminder": { "type": "BOOLEAN" }
                        },
                        "required": ["label", "duration_secs"]
                    }
                },
                {
                    "name": "start_stopwatch",
                    "description": "Start a stopwatch timer with lap tracking and a floating pill.",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "label": { "type": "STRING" }
                        }
                    }
                },
                {
                    "name": "start_pomodoro",
                    "description": "Start a Pomodoro focus/break cycle timer with a floating pill.",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "focus_mins": { "type": "INTEGER" },
                            "break_mins": { "type": "INTEGER" },
                            "cycles": { "type": "INTEGER" }
                        }
                    }
                },
                {
                    "name": "start_eye_care_timer",
                    "description": "Start or stop the 20-20-20 eye-care break timer (cannot turn off during an active 20-second blackout).",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "enabled": { "type": "BOOLEAN" }
                        }
                    }
                },
                {
                    "name": "manage_timer",
                    "description": "Pause, resume, reset, stop, add_minute, lap, skip_phase, hide, or show a timer.",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "id": { "type": "STRING", "description": "Optional timer ID; omits to target latest active timer." },
                            "action": { "type": "STRING", "description": "pause, resume, reset, stop, add_minute, lap, skip_phase, hide, or show" }
                        },
                        "required": ["action"]
                    }
                },
                {
                    "name": "set_timer_pills_hidden",
                    "description": "Hide or show all floating timer pills on screen without stopping running timers.",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "hidden": { "type": "BOOLEAN" }
                        },
                        "required": ["hidden"]
                    }
                },
                {
                    "name": "stop_all_timers",
                    "description": "Stop all ordinary running timers (strict 20-20-20 eye breaks are excluded).",
                    "parameters": { "type": "OBJECT", "properties": {} }
                },
                {
                    "name": "list_open_windows",
                    "description": "Observe all visible desktop windows, their titles, process names, and screen coordinates.",
                    "parameters": { "type": "OBJECT", "properties": {} }
                },
                {
                    "name": "get_screen_info",
                    "description": "Observe virtual screen bounds, primary display size, active window, and cursor position.",
                    "parameters": { "type": "OBJECT", "properties": {} }
                },
                {
                    "name": "highlight",
                    "description": "Draw a glowing Skydive-style click-through visual guide directly on top of the user's screen (shapes: pointer, arrow, circle, rect, spotlight, step, textbox). Pass either pixel coords (x, y) or normalized coords [0..1] (norm_x, norm_y).",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "label": { "type": "STRING", "description": "Short action callout like 'Click here' or 'Enable Dark Mode'." },
                            "shape": { "type": "STRING", "description": "pointer, arrow, circle, rect, spotlight, step, line, or textbox" },
                            "norm_x": { "type": "NUMBER" },
                            "norm_y": { "type": "NUMBER" },
                            "norm_w": { "type": "NUMBER" },
                            "norm_h": { "type": "NUMBER" },
                            "norm_end_x": { "type": "NUMBER" },
                            "norm_end_y": { "type": "NUMBER" },
                            "x": { "type": "INTEGER" },
                            "y": { "type": "INTEGER" },
                            "width": { "type": "INTEGER" },
                            "height": { "type": "INTEGER" },
                            "end_x": { "type": "INTEGER" },
                            "end_y": { "type": "INTEGER" },
                            "step": { "type": "INTEGER", "description": "Optional step badge number (1, 2, 3...)" },
                            "duration_secs": { "type": "INTEGER" },
                            "color": { "type": "STRING" }
                        },
                        "required": ["label"]
                    }
                },
                {
                    "name": "clear_guide",
                    "description": "Remove all visual guide highlights, arrows, and pointers from the screen.",
                    "parameters": { "type": "OBJECT", "properties": {} }
                },
                {
                    "name": "focus_window",
                    "description": "Bring a visible desktop window to the foreground by title or process name.",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "query": { "type": "STRING" }
                        },
                        "required": ["query"]
                    }
                },
                {
                    "name": "cua_click",
                    "description": "Click inside the active window using a fresh image (under 2.5 seconds) in frame pixels by default. Prefer named controls.",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "space": {"type":"STRING","enum":["frame","desktop"],"description":"Default frame pixels in the last image. Use desktop only for physical screen coordinates."},
                            "expect": {"type":"STRING","description":"Exact name of a new control expected after this action."},
                            "x": { "type": "INTEGER" },
                            "y": { "type": "INTEGER" },
                            "button": { "type": "STRING", "enum": ["left", "right", "middle", "double"] }
                        },
                        "required": ["x", "y"]
                    }
                },
                {
                    "name": "cua_drag",
                    "description": "Drag between two image coordinates. Default space is frame.",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "space": {"type":"STRING","enum":["frame","desktop"],"description":"Default frame pixels in the last image. Use desktop only for physical screen coordinates."},
                            "expect": {"type":"STRING","description":"Exact name of a new control expected after this action."},
                            "from_x": { "type": "INTEGER" },
                            "from_y": { "type": "INTEGER" },
                            "to_x": { "type": "INTEGER" },
                            "to_y": { "type": "INTEGER" }
                        },
                        "required": ["from_x", "from_y", "to_x", "to_y"]
                    }
                },
                {
                    "name": "cua_scroll",
                    "description": "Scroll the mouse wheel vertically (negative scrolls down, positive scrolls up).",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "space": {"type":"STRING","enum":["frame","desktop"],"description":"Default frame pixels in the last image. Use desktop only for physical screen coordinates."},
                            "expect": {"type":"STRING","description":"Exact name of a new control expected after this action."},
                            "delta_y": { "type": "INTEGER" },
                            "x": { "type": "INTEGER" },
                            "y": { "type": "INTEGER" }
                        },
                        "required": ["delta_y"]
                    }
                },
                {
                    "name": "cua_type_text",
                    "description": "Type plain Unicode text in the focused field. Use separate key commands for Tab and Enter. Never type passwords or secrets.",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "expect": {"type":"STRING","description":"Exact name of a new control expected after this action."},
                            "text": { "type": "STRING" }
                        },
                        "required": ["text"]
                    }
                },
                {
                    "name": "cua_press_keys",
                    "description": "Press a key or keyboard shortcut combination such as [\"ctrl\", \"s\"] or [\"enter\"].",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "expect": {"type":"STRING","description":"Exact name of a new control expected after this action."},
                            "keys": {
                                "type": "ARRAY",
                                "items": { "type": "STRING" }
                            }
                        },
                        "required": ["keys"]
                    }
                },
                {
                    "name": "open_application",
                    "description": "Launch an installed Windows application by name or alias.",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "name": { "type": "STRING" }
                        },
                        "required": ["name"]
                    }
                },
                {
                    "name": "open_website",
                    "description": "Open an HTTPS URL or configured site alias in the default browser.",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "target": { "type": "STRING" }
                        },
                        "required": ["target"]
                    }
                },
                {
                    "name": "media_control",
                    "description": "Send media or volume key action: volume_up, volume_down, mute, play_pause, next, previous.",
                    "parameters": {
                        "type": "OBJECT",
                        "properties": {
                            "action": { "type": "STRING" }
                        },
                        "required": ["action"]
                    }
                }
            ]
        }
    ])
}

#[test]
fn dictation_is_isolated_and_translation_uses_audio_plus_transcriptions() {
    let mut v = sage_core::VoiceSettings::default();
    let payload = dictation_setup(&v);
    assert_eq!(payload["setup"]["model"], "models/gemini-transcribe-live-1");
    assert_eq!(payload["setup"]["generationConfig"]["responseModalities"], json!(["TEXT"]));
    assert_eq!(payload["setup"]["inputAudioTranscription"]["mode"], "SMART");
    assert!(payload["setup"]["inputAudioTranscription"].get("languageCodes").is_none());
    assert!(payload["setup"]["inputAudioTranscription"].get("customVocabulary").is_none());
    assert!(payload["setup"].get("outputAudioTranscription").is_none());
    assert!(payload["setup"].get("tools").is_none());

    // Blank model IDs must resolve to their dedicated defaults rather than DEFAULT_LIVE_MODEL.
    v.dictation_model = "   ".into();
    v.translation_model = "".into();
    v.dictation_languages = vec![" en-IN ".into(), "".into(), "EN-IN".into(), "hi-IN".into()];
    v.vocabulary = (0..1005).map(|i| format!("Term{i}")).chain([" ".into(), "term0".into()]).collect();
    let cleaned = dictation_setup(&v);
    assert_eq!(cleaned["setup"]["model"], "models/gemini-transcribe-live-1");
    assert_eq!(cleaned["setup"]["inputAudioTranscription"]["languageCodes"], json!(["en-IN", "hi-IN"]));
    assert_eq!(cleaned["setup"]["inputAudioTranscription"]["customVocabulary"].as_array().unwrap().len(), 1000);

    // Simulate user having dictation-only hints set; translation must omit them.
    v.translate_to = "te".into();
    v.dictation_languages = vec!["en-IN".into()];
    v.vocabulary = vec!["Sage".into()];
    v.verbatim = true;
    assert_eq!(dictation_setup(&v)["setup"]["model"], "models/gemini-4-live-translate");

    for model_id in ["gemini-4-live-translate", "gemini-3.5-live-translate-preview"] {
        v.translation_model = model_id.into();
        let tr = dictation_setup(&v);
        let setup = &tr["setup"];
        assert_eq!(setup["model"], format!("models/{model_id}"));
        assert_eq!(setup["generationConfig"]["responseModalities"], json!(["AUDIO"]));
        assert_eq!(
            setup["generationConfig"]["translationConfig"],
            json!({"targetLanguageCode": "te", "echoTargetLanguage": false})
        );
        assert_eq!(setup["inputAudioTranscription"], json!({}));
        assert_eq!(setup["outputAudioTranscription"], json!({}));
        assert!(setup.get("tools").is_none());
    }

    assert!(is_dedicated_transcription_or_translation_model("gemini-transcribe-live-1"));
    assert!(is_dedicated_transcription_or_translation_model("gemini-3.5-transcribe-live"));
    assert!(is_dedicated_transcription_or_translation_model("gemini-4-live-translate"));
    assert!(!is_dedicated_transcription_or_translation_model("gemini-4-live"));
    assert_eq!(dictation_api_version_candidates(), &["v1beta", "v1alpha"]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;
    use tokio_tungstenite::tungstenite::protocol::{frame::coding::CloseCode, CloseFrame};

    async fn spawn_mock_ws(
        handler: impl Fn(serde_json::Value) -> Result<(), (CloseCode, String)> + Send + Sync + 'static,
    ) -> (String, tokio::task::JoinHandle<Vec<(String, serde_json::Value)>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handler = std::sync::Arc::new(handler);
        let handle = tokio::spawn(async move {
            let mut seen = Vec::new();
            while let Ok(Ok((stream, _))) =
                tokio::time::timeout(Duration::from_millis(250), listener.accept()).await
            {
                let mut req_path = String::new();
                let mut ws = tokio_tungstenite::accept_hdr_async(
                    stream,
                    |req: &tokio_tungstenite::tungstenite::handshake::server::Request, resp| {
                        req_path = req.uri().path().to_string();
                        Ok(resp)
                    },
                )
                .await
                .unwrap();
                if let Some(Ok(Message::Text(txt))) = ws.next().await {
                    let parsed: serde_json::Value = serde_json::from_str(&txt).unwrap();
                    let ver = if req_path.contains("v1alpha") { "v1alpha" } else { "v1beta" }.to_string();
                    seen.push((ver, parsed.clone()));
                    match handler(parsed) {
                        Ok(()) => {
                            let _ = ws.send(Message::Text(r#"{"setupComplete":{}}"#.into())).await;
                            let _ = ws.close(None).await;
                            break;
                        }
                        Err((code, reason)) => {
                            let _ = ws
                                .close(Some(CloseFrame {
                                    code,
                                    reason: reason.into(),
                                }))
                                .await;
                        }
                    }
                }
            }
            seen
        });
        (format!("ws://{addr}"), handle)
    }

    #[tokio::test]
    async fn dictation_retries_without_rejected_mode_field() {
        let (base, handle) = spawn_mock_ws(|msg| {
            if msg["setup"]["inputAudioTranscription"].get("mode").is_some() {
                Err((CloseCode::Invalid, "Unknown name mode in inputAudioTranscription".into()))
            } else {
                Ok(())
            }
        })
        .await;
        let voice = sage_core::VoiceSettings::default();
        let sess = connect_dictation_with_base(&base, "test-key", &voice, false).await.unwrap();
        assert_eq!(sess.setup_mode, "dictation_no_mode");
        assert_eq!(sess.api_version, "v1beta");
        let seen = handle.await.unwrap();
        assert_eq!(seen.len(), 2);
    }

    #[tokio::test]
    async fn dictation_falls_back_between_preset_models_only() {
        let (base, handle) = spawn_mock_ws(|msg| {
            if msg["setup"]["model"] == "models/gemini-3.5-transcribe-live" {
                Err((CloseCode::Policy, "model is not found".into()))
            } else {
                Ok(())
            }
        })
        .await;
        let mut voice = sage_core::VoiceSettings {
            dictation_model: "gemini-3.5-transcribe-live".into(),
            ..Default::default()
        };
        let sess = connect_dictation_with_base(&base, "test-key", &voice, false).await.unwrap();
        assert_eq!(sess.model, "models/gemini-transcribe-live-1");
        let _ = handle.await.unwrap();

        let (base_custom, handle_custom) = spawn_mock_ws(|_| {
            Err((CloseCode::Policy, "model is not found".into()))
        })
        .await;
        voice.dictation_model = "custom-model-id".into();
        let err = connect_dictation_with_base(&base_custom, "test-key", &voice, false)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("custom-model-id"));
        let seen_custom = handle_custom.await.unwrap();
        assert!(seen_custom.iter().all(|(_, m)| m["setup"]["model"] == "models/custom-model-id"));
    }

    #[tokio::test]
    async fn dictation_stops_immediately_on_auth_error_and_ignores_fake_setup_complete_error() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let mut count = 0usize;
            while let Ok(Ok((stream, _))) =
                tokio::time::timeout(Duration::from_millis(250), listener.accept()).await
            {
                count += 1;
                let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
                let _ = ws.next().await;
                let _ = ws
                    .send(Message::Text(
                        r#"{"error":{"code":401,"message":"API key not valid before setupComplete"}}"#.into(),
                    ))
                    .await;
                let _ = ws.close(None).await;
            }
            count
        });
        let err = connect_dictation_with_base(
            &format!("ws://{addr}"),
            "bad-key",
            &sage_core::VoiceSettings::default(),
            false,
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("API key not valid"));
        assert_eq!(server.await.unwrap(), 1);
    }

    #[test]
    fn normalizes_model_names_and_api_versions() {
        assert_eq!(normalize_live_model("gemini-4-live"), "models/gemini-4-live");
        assert_eq!(normalize_live_model("models/gemini-3.8-live"), "models/gemini-3.8-live");
        assert_eq!(normalize_live_model("   "), "models/gemini-4-live");
        assert_eq!(api_version_candidates("auto"), vec!["v1beta", "v1alpha"]);
        assert_eq!(api_version_candidates("v1alpha"), vec!["v1alpha"]);
    }

    #[test]
    fn realtime_input_uses_non_deprecated_audio_and_video_fields() {
        let a = build_realtime_audio_msg("AAAA", 16000);
        assert!(a["realtimeInput"].get("mediaChunks").is_none());
        assert_eq!(a["realtimeInput"]["audio"]["mimeType"], "audio/pcm;rate=16000");

        let v = build_realtime_video_msg("BBBB", "image/jpeg");
        assert!(v["realtimeInput"].get("mediaChunks").is_none());
        assert_eq!(v["realtimeInput"]["video"]["mimeType"], "image/jpeg");
    }

    #[test]
    fn ws_url_encodes_api_key_cleanly() {
        let url = gemini_live_ws_url("abc+def=123", "v1alpha").unwrap();
        assert!(url.contains("v1alpha.GenerativeService.BidiGenerateContent"));
        assert!(url.contains("key=abc%2Bdef%3D123"));
    }
}
