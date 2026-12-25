use crate::state::AppState;
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use sage_core::VoiceState;
use sage_focus::TimerKind;
use sage_models::{
    build_audio_stream_end_msg, build_client_text_msg, build_realtime_audio_msg,
    build_realtime_video_msg, build_tool_response_msg, connect_gemini_live_with_fallback,
};
use sage_overlay::{Annotation, AnnotationKind, AnnotationOp};
use serde::Serialize;
use serde_json::json;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

pub enum LiveOutgoing {
    Audio { data: String, sample_rate: u32 },
    Video { data: String, mime_type: String },
    AudioStreamEnd,
    Text { text: String },
    Stop,
}

#[derive(Clone)]
pub struct LiveSessionHandle {
    pub tx: mpsc::Sender<LiveOutgoing>,
    pub model: String,
    pub api_version: String,
    pub setup_mode: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LiveEventPayload {
    Ready {
        model: String,
        #[serde(rename = "apiVersion")]
        api_version: String,
        #[serde(rename = "setupMode")]
        setup_mode: String,
    },
    Audio {
        data: String,
        #[serde(rename = "sampleRate")]
        sample_rate: u32,
    },
    InputTranscript {
        text: String,
    },
    OutputTranscript {
        text: String,
    },
    ModelText {
        text: String,
    },
    Interrupted,
    TurnComplete,
    ToolCall {
        name: String,
        summary: String,
    },
    GoAway {
        message: String,
    },
    Error {
        message: String,
    },
    Closed {
        reason: String,
    },
}

fn emit_live(app: &AppHandle, event: LiveEventPayload) {
    let _ = app.emit("sage:live-event", &event);
}

fn parse_pcm_sample_rate(mime_type: &str) -> u32 {
    for part in mime_type.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix("rate=") {
            if let Ok(rate) = val.trim().parse::<u32>() {
                if (8_000..=48_000).contains(&rate) {
                    return rate;
                }
            }
        }
    }
    24_000
}

fn execute_live_tool(
    app: &AppHandle,
    state: &Arc<AppState>,
    name: &str,
    args: &serde_json::Value,
) -> (serde_json::Value, String) {
    match name {
        "get_current_datetime" => {
            let dt = sage_tools::get_current_datetime(None);
            let summary = format!(
                "{} {}",
                dt["date"].as_str().unwrap_or(""),
                dt["time24h"].as_str().unwrap_or("")
            );
            (json!({ "output": dt }), summary)
        }
        "get_system_status" => {
            let s = sage_windows::sample_system_status();
            let summary = format!("CPU {}%, RAM {}%", s.cpu_usage_pct, s.ram_usage_pct);
            (json!({ "output": s }), summary)
        }
        "calculate" => {
            let expr = args["expression"].as_str().unwrap_or("");
            match sage_tools::calculate(expr) {
                Ok(v) => {
                    let summary = format!("{expr} = {}", v["result"]);
                    (json!({ "output": v }), summary)
                }
                Err(e) => (json!({ "error": e.to_string() }), format!("Calc error: {e}")),
            }
        }
        "start_timer" => {
            let label = args["label"].as_str().unwrap_or("Live timer");
            let secs = args["duration_secs"].as_u64().unwrap_or(300).max(1);
            let rid = sage_core::new_id("req");
            match state
                .focus
                .lock()
                .expect("focus lock")
                .start_countdown(&rid, label, secs, TimerKind::Countdown)
            {
                Ok(entry) => {
                    let _ = app.emit("sage:state-changed", ());
                    (json!({ "output": entry }), format!("Started {label} ({secs}s)"))
                }
                Err(e) => (json!({ "error": e }), format!("Timer error: {e}")),
            }
        }
        "stop_all_timers" => {
            let stopped = state.focus.lock().expect("focus lock").stop_all_timers();
            let _ = app.emit("sage:state-changed", ());
            (
                json!({ "output": { "stopped": stopped } }),
                format!("Stopped {stopped} timer(s)"),
            )
        }
        "highlight" => {
            let label = args["label"].as_str().unwrap_or("Look here").to_string();
            let nx = args["norm_x"].as_f64().unwrap_or(0.25) as f32;
            let ny = args["norm_y"].as_f64().unwrap_or(0.25) as f32;
            let nw = args["norm_w"].as_f64().unwrap_or(0.2) as f32;
            let nh = args["norm_h"].as_f64().unwrap_or(0.1) as f32;
            let ann = Annotation {
                id: sage_core::new_id("ann"),
                kind: AnnotationKind::Rect,
                monitor_id: "primary".to_string(),
                x: nx.clamp(0.0, 1.0) * 1920.0,
                y: ny.clamp(0.0, 1.0) * 1080.0,
                width: nw.clamp(0.01, 1.0) * 1920.0,
                height: nh.clamp(0.01, 1.0) * 1080.0,
                stroke_width: 3.0,
                corner_radius: 8.0,
                color: state
                    .settings
                    .lock()
                    .expect("settings lock")
                    .appearance
                    .accent_color
                    .clone(),
                fill_color: None,
                opacity: 0.95,
                text: Some(label.clone()),
                emoji: None,
                font_size: 14.0,
                pulse: true,
                anchor_id: None,
                accessible_label: label.clone(),
                created_at: Utc::now(),
                lifetime_secs: Some(8),
            };
            let list = {
                let mut ov = state.overlay.lock().expect("ov lock");
                ov.apply(AnnotationOp::Create { annotation: ann });
                ov.list()
            };
            let _ = app.emit("sage:annotations", &list);
            (
                json!({ "output": { "ok": true, "label": label } }),
                format!("Highlight: {label}"),
            )
        }
        other => (
            json!({ "error": format!("Unsupported tool: {other}") }),
            format!("Unsupported tool: {other}"),
        ),
    }
}

pub async fn start_live_session(
    app: AppHandle,
    state: Arc<AppState>,
    workspace: String,
    private_mode: bool,
    excluded_memory_ids: Vec<String>,
) -> Result<(String, String, String), String> {
    // Stop any previous session before establishing a new socket.
    stop_live_session(&app, &state);

    let settings = state.settings.lock().expect("settings lock").clone();
    if settings.providers.local_only {
        return Err("Offline mode is enabled. Turn it off in Connections to start Gemini Live.".into());
    }
    let key = state
        .store
        .get_secret("GEMINI_API_KEY")
        .ok_or_else(|| "GEMINI_API_KEY is not configured. Save it in Connections → API Keys Vault.".to_string())?;

    let mut sys_prompt = settings.assistant_instructions.clone();
    if !private_mode {
        let mems = state
            .store
            .recall_memories(&workspace, None)
            .unwrap_or_default()
            .into_iter()
            .filter(|m| !excluded_memory_ids.contains(&m.id))
            .map(|m| format!("{}: {}", m.category, m.content))
            .collect::<Vec<_>>();
        if !mems.is_empty() {
            sys_prompt.push_str(&format!("\n\nWorkspace context ({workspace}):\n- {}", mems.join("\n- ")));
        }
    }
    sys_prompt.push_str("\n\nYou are Sage, a concise real-time Windows 11 desktop voice assistant. When the user shares their screen, analyze the live JPEG frames clearly and concisely. Keep spoken answers natural and brief unless asked for detail.");

    *state.voice_state.lock().expect("voice lock") = VoiceState::Thinking;
    *state.last_error.lock().expect("err lock") = None;
    let _ = app.emit("sage:state-changed", ());

    let sess = match connect_gemini_live_with_fallback(
        &key,
        &settings.providers.gemini_live_model,
        &settings.providers.gemini_live_api_version,
        &settings.voice.voice_name,
        &sys_prompt,
        settings.providers.local_only,
    )
    .await
    {
        Ok(s) => s,
        Err(e) => {
            let msg = e.to_string();
            *state.voice_state.lock().expect("voice lock") = VoiceState::Disconnected;
            *state.last_error.lock().expect("err lock") = Some(msg.clone());
            emit_live(&app, LiveEventPayload::Error { message: msg.clone() });
            let _ = app.emit("sage:state-changed", ());
            return Err(msg);
        }
    };

    let model = sess.model.clone();
    let api_version = sess.api_version.clone();
    let setup_mode = sess.setup_mode.clone();

    let (tx, mut rx) = mpsc::channel::<LiveOutgoing>(128);
    let handle = LiveSessionHandle {
        tx: tx.clone(),
        model: model.clone(),
        api_version: api_version.clone(),
        setup_mode: setup_mode.clone(),
    };
    *state.live.lock().expect("live lock") = Some(handle);
    let is_muted = state.audio.lock().expect("audio lock").muted;
    *state.voice_state.lock().expect("voice lock") = if is_muted {
        VoiceState::Ready
    } else {
        VoiceState::Listening
    };
    emit_live(
        &app,
        LiveEventPayload::Ready {
            model: model.clone(),
            api_version: api_version.clone(),
            setup_mode: setup_mode.clone(),
        },
    );
    let _ = app.emit("sage:state-changed", ());

    let (mut ws_sink, mut ws_stream) = sess.ws.split();
    let task_app = app.clone();
    let task_state = Arc::clone(&state);

    tauri::async_runtime::spawn(async move {
        let mut close_reason = "Session ended.".to_string();

        loop {
            tokio::select! {
                out_opt = rx.recv() => {
                    match out_opt {
                        Some(LiveOutgoing::Audio { data, sample_rate }) => {
                            let msg = build_realtime_audio_msg(&data, sample_rate);
                            if let Err(e) = ws_sink.send(Message::Text(msg.to_string().into())).await {
                                close_reason = format!("Audio send failed: {e}");
                                break;
                            }
                        }
                        Some(LiveOutgoing::Video { data, mime_type }) => {
                            let msg = build_realtime_video_msg(&data, &mime_type);
                            if let Err(e) = ws_sink.send(Message::Text(msg.to_string().into())).await {
                                close_reason = format!("Video frame send failed: {e}");
                                break;
                            }
                        }
                        Some(LiveOutgoing::AudioStreamEnd) => {
                            let msg = build_audio_stream_end_msg();
                            if let Err(e) = ws_sink.send(Message::Text(msg.to_string().into())).await {
                                close_reason = format!("Stream end send failed: {e}");
                                break;
                            }
                        }
                        Some(LiveOutgoing::Text { text }) => {
                            let msg = build_client_text_msg(&text);
                            if let Err(e) = ws_sink.send(Message::Text(msg.to_string().into())).await {
                                close_reason = format!("Text send failed: {e}");
                                break;
                            }
                        }
                        Some(LiveOutgoing::Stop) | None => {
                            let _ = ws_sink.close().await;
                            close_reason = "Stopped by user.".to_string();
                            break;
                        }
                    }
                }
                in_opt = ws_stream.next() => {
                    match in_opt {
                        Some(Ok(Message::Text(txt))) => {
                            handle_server_json(&task_app, &task_state, &mut ws_sink, txt.as_str()).await;
                        }
                        Some(Ok(Message::Binary(bytes))) => {
                            if let Ok(txt) = std::str::from_utf8(&bytes) {
                                handle_server_json(&task_app, &task_state, &mut ws_sink, txt).await;
                            }
                        }
                        Some(Ok(Message::Close(frame))) => {
                            close_reason = frame
                                .map(|f| format!("Closed by server ({}): {}", f.code, f.reason))
                                .unwrap_or_else(|| "Closed by server.".to_string());
                            break;
                        }
                        Some(Ok(_)) => {}
                        Some(Err(e)) => {
                            close_reason = format!("WebSocket error: {e}");
                            emit_live(&task_app, LiveEventPayload::Error { message: close_reason.clone() });
                            break;
                        }
                        None => {
                            close_reason = "Gemini Live stream closed.".to_string();
                            break;
                        }
                    }
                }
            }
        }

        // Only clear global state if this task is still the active handle.
        {
            let mut slot = task_state.live.lock().expect("live lock");
            if slot.as_ref().map(|h| h.tx.same_channel(&tx)).unwrap_or(false) {
                *slot = None;
                let mut share = task_state.share.lock().expect("share lock");
                let mut q = task_state.frame_queue.lock().expect("q lock");
                if share.active {
                    share.stop("live_closed", &mut q);
                }
                *task_state.voice_state.lock().expect("voice lock") = VoiceState::Ready;
            }
        }
        emit_live(&task_app, LiveEventPayload::Closed { reason: close_reason });
        let _ = task_app.emit("sage:state-changed", ());
    });

    Ok((model, api_version, setup_mode))
}

async fn handle_server_json<S>(
    app: &AppHandle,
    state: &Arc<AppState>,
    ws_sink: &mut S,
    raw: &str,
) where
    S: futures_util::Sink<Message> + Unpin,
    S::Error: std::fmt::Display,
{
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
        return;
    };

    if let Some(go_away) = val.get("goAway") {
        let time_left = go_away["timeLeft"].as_str().unwrap_or("soon");
        emit_live(
            app,
            LiveEventPayload::GoAway {
                message: format!("Gemini Live session renewing soon ({time_left})."),
            },
        );
    }

    if let Some(sc) = val.get("serverContent") {
        if sc["interrupted"].as_bool() == Some(true) {
            {
                let mut audio = state.audio.lock().expect("audio lock");
                audio.speaking_active = false;
            }
            *state.voice_state.lock().expect("voice lock") = VoiceState::Listening;
            emit_live(app, LiveEventPayload::Interrupted);
        }

        if let Some(txt) = sc["inputTranscription"]["text"].as_str() {
            if !txt.is_empty() {
                emit_live(app, LiveEventPayload::InputTranscript { text: txt.to_string() });
            }
        }

        if let Some(txt) = sc["outputTranscription"]["text"].as_str() {
            if !txt.is_empty() {
                emit_live(app, LiveEventPayload::OutputTranscript { text: txt.to_string() });
            }
        }

        if let Some(parts) = sc["modelTurn"]["parts"].as_array() {
            for part in parts {
                if let Some(inline) = part.get("inlineData") {
                    let mime = inline["mimeType"].as_str().unwrap_or("audio/pcm;rate=24000");
                    if mime.starts_with("audio/") {
                        if let Some(data) = inline["data"].as_str() {
                            if !data.is_empty() {
                                {
                                    let mut audio = state.audio.lock().expect("audio lock");
                                    audio.speaking_active = true;
                                }
                                *state.voice_state.lock().expect("voice lock") = VoiceState::Speaking;
                                emit_live(
                                    app,
                                    LiveEventPayload::Audio {
                                        data: data.to_string(),
                                        sample_rate: parse_pcm_sample_rate(mime),
                                    },
                                );
                            }
                        }
                    }
                } else if part["thought"].as_bool() != Some(true) {
                    if let Some(txt) = part["text"].as_str() {
                        if !txt.is_empty() {
                            emit_live(app, LiveEventPayload::ModelText { text: txt.to_string() });
                        }
                    }
                }
            }
        }

        if sc["turnComplete"].as_bool() == Some(true) {
            let muted = {
                let mut audio = state.audio.lock().expect("audio lock");
                audio.speaking_active = false;
                audio.muted
            };
            *state.voice_state.lock().expect("voice lock") = if muted {
                VoiceState::Ready
            } else {
                VoiceState::Listening
            };
            emit_live(app, LiveEventPayload::TurnComplete);
        }
    }

    if let Some(calls) = val["toolCall"]["functionCalls"].as_array() {
        let mut responses = Vec::new();
        for call in calls {
            let id = call["id"].as_str().unwrap_or("").to_string();
            let name = call["name"].as_str().unwrap_or("").to_string();
            let args = &call["args"];
            let (output, summary) = execute_live_tool(app, state, &name, args);
            emit_live(
                app,
                LiveEventPayload::ToolCall {
                    name: name.clone(),
                    summary,
                },
            );
            responses.push((id, name, output));
        }
        if !responses.is_empty() {
            let reply = build_tool_response_msg(responses);
            let _ = ws_sink.send(Message::Text(reply.to_string().into())).await;
        }
    }
}

pub fn stop_live_session(app: &AppHandle, state: &Arc<AppState>) {
    let maybe_handle = state.live.lock().expect("live lock").take();
    if let Some(handle) = maybe_handle {
        let _ = handle.tx.try_send(LiveOutgoing::Stop);
    }
    {
        let mut audio = state.audio.lock().expect("audio lock");
        audio.stop_speech();
    }
    {
        let mut share = state.share.lock().expect("share lock");
        let mut q = state.frame_queue.lock().expect("q lock");
        if share.active {
            share.stop("live_stopped", &mut q);
        }
    }
    *state.voice_state.lock().expect("voice lock") = VoiceState::Ready;
    let _ = app.emit("sage:state-changed", ());
}
