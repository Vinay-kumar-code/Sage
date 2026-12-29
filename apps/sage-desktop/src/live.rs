use crate::pills::sync_timer_pills_async;
use crate::state::AppState;
use crate::tray::refresh_tray_menu;
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use sage_core::VoiceState;
use sage_cua::CuaAction;
use sage_focus::TimerKind;
use sage_models::{
    build_audio_stream_end_msg, build_client_text_msg, build_realtime_audio_msg,
    build_realtime_video_msg, build_tool_response_msg, connect_gemini_live_with_fallback,
};
use sage_overlay::{Annotation, AnnotationKind};
use serde::Serialize;
use serde_json::json;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

pub enum LiveOutgoing {
    Audio { data: String, sample_rate: u32 },
    Video { data: String, mime_type: String, cancel: Option<tokio_util::sync::CancellationToken> },
    AudioStreamEnd,
    ToolReply(serde_json::Value),
    Text { text: String },
    Stop,
}

#[derive(Clone)]
pub struct LiveSessionHandle {
    pub session_id: String,
    pub private: bool,
    pub tx: mpsc::Sender<LiveOutgoing>,
    pub cancel: tokio_util::sync::CancellationToken,
    pub model: String,
    pub api_version: String,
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
    let _ = app.emit_to("main", "sage:live-event", &event);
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

pub(crate) fn execute_live_tool(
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
            let is_reminder = args["is_reminder"].as_bool().unwrap_or(false);
            let kind = if is_reminder {
                TimerKind::Reminder
            } else {
                TimerKind::Countdown
            };
            let rid = sage_core::new_id("req");
            let result = state
                .focus
                .lock()
                .unwrap()
                .start_countdown(&rid, label, secs, kind);
            match result {
                Ok(entry) => {
                    sync_timer_pills_async(app.clone(), Arc::clone(state));
                    refresh_tray_menu(app, state);
                    let _ = app.emit("sage:state-changed", ());
                    (json!({ "output": entry }), format!("Started {label} ({secs}s)"))
                }
                Err(e) => (json!({ "error": e }), format!("Timer error: {e}")),
            }
        }
        "start_stopwatch" => {
            let label = args["label"].as_str().unwrap_or("Stopwatch");
            let rid = sage_core::new_id("req");
            let entry = state.focus.lock().expect("focus lock").start_stopwatch(&rid, label);
            sync_timer_pills_async(app.clone(), Arc::clone(state));
            refresh_tray_menu(app, state);
            let _ = app.emit("sage:state-changed", ());
            (json!({ "output": entry }), format!("Started stopwatch {label}"))
        }
        "start_pomodoro" => {
            let focus_mins = args["focus_mins"].as_u64().unwrap_or(25).clamp(1, 180) as u32;
            let break_mins = args["break_mins"].as_u64().unwrap_or(5).clamp(1, 60) as u32;
            let cycles = args["cycles"].as_u64().unwrap_or(4).clamp(1, 12) as u32;
            let rid = sage_core::new_id("req");
            let result = state
                .focus
                .lock()
                .unwrap()
                .start_pomodoro(&rid, focus_mins, break_mins, cycles);
            match result {
                Ok(entry) => {
                    sync_timer_pills_async(app.clone(), Arc::clone(state));
                    refresh_tray_menu(app, state);
                    let _ = app.emit("sage:state-changed", ());
                    (
                        json!({ "output": entry }),
                        format!("Started Pomodoro {focus_mins}/{break_mins} ({cycles} cycles)"),
                    )
                }
                Err(e) => (json!({ "error": e }), format!("Pomodoro error: {e}")),
            }
        }
        "start_eye_care_timer" => {
            let enabled = args["enabled"].as_bool().unwrap_or(true);
            let res = state.focus.lock().expect("focus lock").set_eye_care_enabled(enabled);
            match res {
                Ok(()) => {
                    {
                        let mut settings = state.settings.lock().expect("settings lock");
                        settings.focus.strict_eye_care_enabled = enabled;
                        let _ = state.store.save_settings(&settings);
                    }
                    sync_timer_pills_async(app.clone(), Arc::clone(state));
                    refresh_tray_menu(app, state);
                    let _ = app.emit("sage:state-changed", ());
                    let msg = if enabled {
                        "20-20-20 eye care timer started"
                    } else {
                        "Future 20-20-20 breaks disabled"
                    };
                    (json!({ "output": { "enabled": enabled } }), msg.to_string())
                }
                Err(e) => (json!({ "error": e }), format!("Eye care blocked: {e}")),
            }
        }
        "manage_timer" => {
            let action = args["action"].as_str().unwrap_or("");
            let id_opt = args["id"].as_str().filter(|s| !s.trim().is_empty()).map(String::from);
            let target_id = id_opt.or_else(|| {
                state
                    .focus
                    .lock()
                    .expect("focus lock")
                    .find_latest_active_id(None)
            });
            let Some(tid) = target_id else {
                return (
                    json!({ "error": "No active timer found." }),
                    "No active timer".to_string(),
                );
            };
            let changed = state.focus.lock().unwrap().manage_timer(&tid, action);
            match changed {
                Ok(entry) => {
                    sync_timer_pills_async(app.clone(), Arc::clone(state));
                    refresh_tray_menu(app, state);
                    let _ = app.emit("sage:state-changed", ());
                    (json!({ "output": entry }), format!("Timer {}: {action}", entry.label))
                }
                Err(e) => (json!({ "error": e }), format!("Timer error: {e}")),
            }
        }
        "set_timer_pills_hidden" => {
            let hidden = args["hidden"].as_bool().unwrap_or(false);
            state.focus.lock().expect("focus lock").set_pills_hidden(hidden);
            {
                let mut settings = state.settings.lock().expect("settings lock");
                settings.focus.timer_pills_hidden = hidden;
                let _ = state.store.save_settings(&settings);
            }
            sync_timer_pills_async(app.clone(), Arc::clone(state));
            refresh_tray_menu(app, state);
            let _ = app.emit("sage:state-changed", ());
            let label = if hidden { "Timer pills hidden" } else { "Timer pills shown" };
            (json!({ "output": { "hidden": hidden } }), label.to_string())
        }
        "stop_all_timers" => {
            let stopped = state.focus.lock().expect("focus lock").stop_all_timers();
            sync_timer_pills_async(app.clone(), Arc::clone(state));
            refresh_tray_menu(app, state);
            let _ = app.emit("sage:state-changed", ());
            (
                json!({ "output": { "stopped": stopped } }),
                format!("Stopped {stopped} timer(s)"),
            )
        }
        "list_open_windows" => {
            let windows = sage_windows::list_open_windows();
            let count = windows.len();
            (json!({ "output": windows }), format!("Observed {count} window(s)"))
        }
        "get_screen_info" => {
            let metrics = sage_windows::get_screen_metrics();
            let (title, proc_name) = sage_windows::get_active_window_summary();
            let summary = format!(
                "{}x{}, cursor ({},{})",
                metrics.virtual_width, metrics.virtual_height, metrics.cursor_x, metrics.cursor_y
            );
            (
                json!({
                    "output": {
                        "metrics": metrics,
                        "activeWindowTitle": title,
                        "activeProcessName": proc_name
                    }
                }),
                summary,
            )
        }
        "highlight" => {
            let label = args["label"].as_str().unwrap_or("Click here").to_string();
            let shape = args["shape"].as_str().unwrap_or("pointer").trim().to_ascii_lowercase();
            let m = sage_windows::get_screen_metrics();
            let (scale, _, _, _, _) = crate::overlay::monitor_scale_and_bounds(app);
            let scale_f = scale.max(1.0) as f32;
            let sw = (m.primary_width.max(1) as f32) / scale_f;
            let sh = (m.primary_height.max(1) as f32) / scale_f;

            let (x, y, w, h) = if let (Some(px), Some(py)) = (args["x"].as_f64(), args["y"].as_f64()) {
                let pw = args["width"].as_f64().unwrap_or(120.0) as f32 / scale_f;
                let ph = args["height"].as_f64().unwrap_or(56.0) as f32 / scale_f;
                (px as f32 / scale_f, py as f32 / scale_f, pw.max(24.0), ph.max(24.0))
            } else {
                let nx = args["norm_x"].as_f64().unwrap_or(0.5) as f32;
                let ny = args["norm_y"].as_f64().unwrap_or(0.5) as f32;
                let nw = args["norm_w"].as_f64().unwrap_or(0.14) as f32;
                let nh = args["norm_h"].as_f64().unwrap_or(0.08) as f32;
                (
                    nx.clamp(0.0, 1.0) * sw,
                    ny.clamp(0.0, 1.0) * sh,
                    nw.clamp(0.01, 1.0) * sw,
                    nh.clamp(0.01, 1.0) * sh,
                )
            };
            let kind = match shape.as_str() {
                "circle" | "ring" => AnnotationKind::Circle,
                "oval" => AnnotationKind::Oval,
                "arrow" => AnnotationKind::Arrow,
                "line" => AnnotationKind::Line,
                "rect" | "box" => AnnotationKind::Rect,
                "spotlight" => AnnotationKind::Spotlight,
                "step" => AnnotationKind::Step,
                "text" | "textbox" => AnnotationKind::TextBox,
                _ => AnnotationKind::Pointer,
            };
            let end_x = args["end_x"]
                .as_f64()
                .map(|v| v as f32 / scale_f)
                .or_else(|| args["norm_end_x"].as_f64().map(|v| (v as f32).clamp(0.0, 1.0) * sw));
            let end_y = args["end_y"]
                .as_f64()
                .map(|v| v as f32 / scale_f)
                .or_else(|| args["norm_end_y"].as_f64().map(|v| (v as f32).clamp(0.0, 1.0) * sh));
            let step_number = args["step"].as_u64().map(|v| v as u32);
            let lifetime_secs = Some(args["duration_secs"].as_u64().unwrap_or(8).clamp(1, 30));
            let color = args["color"]
                .as_str()
                .filter(|s| s.starts_with('#'))
                .map(String::from)
                .unwrap_or_else(|| {
                    state
                        .settings
                        .lock()
                        .expect("settings lock")
                        .appearance
                        .accent_color
                        .clone()
                });
            let ann = Annotation {
                id: sage_core::new_id("ann"),
                kind,
                monitor_id: "primary".to_string(),
                x,
                y,
                width: w,
                height: h,
                stroke_width: 3.0,
                corner_radius: 12.0,
                color,
                fill_color: None,
                opacity: 0.96,
                text: Some(label.clone()),
                emoji: None,
                font_size: 14.0,
                pulse: true,
                anchor_id: None,
                accessible_label: label.clone(),
                created_at: Utc::now(),
                lifetime_secs,
                end_x,
                end_y,
                step_number,
            };
            crate::overlay::push_annotation(app, state, ann);
            (
                json!({ "output": { "ok": true, "shape": shape, "label": label, "x": x, "y": y } }),
                format!("Guide ({shape}): {label}"),
            )
        }
        "clear_guide" => {
            crate::overlay::clear_annotations(app, state);
            (json!({ "output": { "ok": true } }), "Cleared visual guide".to_string())
        }
        "focus_window" => {
            let query = args["query"].as_str().unwrap_or("").to_string();
            let res = state
                .cua
                .lock()
                .expect("cua lock")
                .execute_action(&CuaAction::FocusWindow { query, hwnd: None }, 0, false);
            let _ = app.emit("sage:state-changed", ());
            (json!({ "output": res }), res.summary.clone())
        }
        "cua_click" => {
            let x = args["x"].as_i64().unwrap_or(0) as i32;
            let y = args["y"].as_i64().unwrap_or(0) as i32;
            let button = args["button"].as_str().unwrap_or("left").to_string();
            let (scale, ox, oy, _, _) = crate::overlay::monitor_scale_and_bounds(app);
            let sf = scale.max(1.0) as f32;
            let accent = state.settings.lock().unwrap().appearance.accent_color.clone();
            crate::overlay::push_annotation(
                app,
                state,
                Annotation {
                    id: sage_core::new_id("clk"),
                    kind: AnnotationKind::Pointer,
                    monitor_id: "primary".to_string(),
                    x: x as f32 / sf - ox as f32,
                    y: y as f32 / sf - oy as f32,
                    width: 44.0,
                    height: 44.0,
                    stroke_width: 2.5,
                    corner_radius: 999.0,
                    color: accent,
                    fill_color: None,
                    opacity: 0.92,
                    text: None,
                    emoji: None,
                    font_size: 12.0,
                    pulse: true,
                    anchor_id: None,
                    accessible_label: format!("Clicking {button}"),
                    created_at: Utc::now(),
                    lifetime_secs: Some(2),
                    end_x: None,
                    end_y: None,
                    step_number: None,
                },
            );
            let res = state
                .cua
                .lock()
                .expect("cua lock")
                .execute_action(&CuaAction::Click { x, y, button }, 0, false);
            (json!({ "output": res }), res.summary.clone())
        }
        "cua_drag" => {
            let from_x = args["from_x"].as_i64().unwrap_or(0) as i32;
            let from_y = args["from_y"].as_i64().unwrap_or(0) as i32;
            let to_x = args["to_x"].as_i64().unwrap_or(0) as i32;
            let to_y = args["to_y"].as_i64().unwrap_or(0) as i32;
            let res = state.cua.lock().expect("cua lock").execute_action(
                &CuaAction::Drag { from_x, from_y, to_x, to_y },
                0,
                false,
            );
            (json!({ "output": res }), res.summary.clone())
        }
        "cua_scroll" => {
            let delta_y = args["delta_y"].as_i64().unwrap_or(-3) as i32;
            let x = args["x"].as_i64().map(|v| v as i32);
            let y = args["y"].as_i64().map(|v| v as i32);
            let res = state
                .cua
                .lock()
                .expect("cua lock")
                .execute_action(&CuaAction::Scroll { delta_y, x, y }, 0, false);
            (json!({ "output": res }), res.summary.clone())
        }
        "cua_type_text" => {
            let text = args["text"].as_str().unwrap_or("").to_string();
            let res = state
                .cua
                .lock()
                .expect("cua lock")
                .execute_action(&CuaAction::TypeText { text }, 0, false);
            (json!({ "output": res }), res.summary.clone())
        }
        "cua_press_keys" => {
            let keys: Vec<String> = args["keys"]
                .as_array()
                .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default();
            let res = state
                .cua
                .lock()
                .expect("cua lock")
                .execute_action(&CuaAction::PressKeys { keys }, 0, false);
            (json!({ "output": res }), res.summary.clone())
        }
        "open_application" => {
            let name = args["name"].as_str().unwrap_or("");
            let aliases = state.store.list_app_aliases().unwrap_or_default();
            let catalog = sage_windows::discover_apps(&aliases);
            let res = sage_windows::resolve_app_launch(name, &catalog);
            if res.status == "found" && !res.matches.is_empty() {
                match sage_windows::open_path_or_uri(&res.matches[0].path) {
                    Ok(_) => {
                        let msg = format!("Launched {}", res.matches[0].name);
                        (json!({ "output": { "ok": true, "app": res.matches[0] } }), msg)
                    }
                    Err(e) => (json!({ "error": e }), format!("Launch error: {e}")),
                }
            } else {
                (json!({ "output": res }), res.message.clone())
            }
        }
        "open_website" => {
            let target = args["target"].as_str().unwrap_or("");
            let aliases = state.settings.lock().expect("settings lock").site_aliases.clone();
            match sage_tools::resolve_website_url(target, &aliases) {
                Ok(url) => match sage_windows::open_path_or_uri(&url) {
                    Ok(m) => (json!({ "output": { "ok": true, "url": url } }), m),
                    Err(e) => (json!({ "error": e }), e),
                },
                Err(e) => (json!({ "error": e.to_string() }), e.to_string()),
            }
        }
        "media_control" => {
            let action = args["action"].as_str().unwrap_or("");
            match sage_windows::media_control_action(action, None) {
                Ok(m) => (json!({ "output": { "ok": true, "message": m } }), m),
                Err(e) => (json!({ "error": e }), e),
            }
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
    session_id: Option<String>,
    workspace: String,
    private_mode: bool,
    excluded_memory_ids: Vec<String>,
) -> Result<(String, String, String), String> {
    if state.dictation.lock().unwrap().is_some() {
        return Err("Finish dictation before starting voice chat.".into());
    }
    if state.cua.lock().unwrap().emergency_stopped || state.is_eye_care_blackout() {
        return Err("Resume Sage before starting voice.".into());
    }
    let emergency = state.cancel_token.lock().unwrap().clone();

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
        sys_prompt.push_str(
            &state
                .store
                .memory_context(&workspace, settings.memory_limit, &excluded_memory_ids)
                .map_err(|e| e.to_string())?,
        );
    }
    let resolved_session = session_id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| state.active_session_id.lock().unwrap().clone());

    let context = crate::tools::Context {
        session_id: resolved_session,
        workspace,
        private: private_mode,
        excluded: excluded_memory_ids,
        cancel: emergency.child_token(),
    };
    let mut extra = crate::tools::extra(&state);
    if private_mode {
        extra.retain(|v| !v["name"].as_str().unwrap_or_default().contains("memor"));
    }
    let tool_mode_note = if settings.tool_execution_mode == sage_core::ToolExecutionMode::Turbo {
        "Tool mode is TURBO: execute needed tools directly without asking for consent prompts."
    } else {
        "Tool mode is NORMAL: sensitive actions (like power control, file writes, clipboard edits, screen capture) will ask the user for consent."
    };
    sys_prompt.push_str(&format!("\n\nYou are Sage, a concise real-time Windows 11 desktop voice assistant running in Default unified mode (Observe, Guide, and Execute tools are all available together). {tool_mode_note} You can start normal timers, stopwatches, Pomodoro timers, and 20-20-20 eye-care timers, control floating timer pills, inspect open windows, draw Skydive-style visual guides directly on top of the user's screen with `highlight` (shapes: `pointer`, `arrow`, `circle`, `rect`, `spotlight`, `step`, with either normalized `norm_x`/`norm_y` or pixel `x`/`y`, and `clear_guide` to erase them), focus apps, click, drag, scroll, type text (never passwords), press keyboard shortcuts, search the web, fetch webpages, check weather and Wikipedia, read/write the clipboard, inspect approved folders, save notes, take screenshots, generate images, run local utilities, remember facts, delegate to Hermes, and request power actions. Calling inspect_screen captures and sends a fresh full-screen frame directly with no button click; calling toggle_live_screen_vision(enabled=true) starts continuous full-screen live vision automatically every 2 seconds (pass monitor='all' for multi-monitor). When guiding a user on where to click, call `highlight` with shape='pointer' (or 'arrow' / 'circle' / 'spotlight' / 'step') so a glowing click-through indicator appears right over the button on their screen. Keep spoken answers natural and brief unless asked for detail."));

    {
        let mut pending = state.connecting.lock().unwrap();
        if pending.is_some() || state.live.lock().unwrap().is_some() {
            return Err("A Live session is already active or connecting.".into());
        }
        if context.cancel.is_cancelled() || state.settings.lock().unwrap().providers.local_only
            || state.dictation.lock().unwrap().is_some() || state.cua.lock().unwrap().emergency_stopped {
            return Err("Voice start cancelled".into());
        }
        *pending = Some(context.cancel.clone());
        *state.active_session_id.lock().unwrap() = context.session_id.clone();
        *state.voice_state.lock().unwrap() = VoiceState::Thinking;
    }
    *state.last_error.lock().expect("err lock") = None;
    let _ = app.emit("sage:state-changed", ());

    let result = tokio::select! {
        biased;
        _ = context.cancel.cancelled() => return Err("Voice start cancelled".into()),
        result = connect_gemini_live_with_fallback(
        &key,
        &settings.providers.gemini_live_model,
        &settings.providers.gemini_live_api_version,
        &settings.voice.voice_name,
        &sys_prompt,
        settings.providers.local_only,
        &extra,
        ) => result,
    };
    let mut pending = state.connecting.lock().unwrap();
    if context.cancel.is_cancelled() {
        return Err("Voice start cancelled".into());
    }
    *pending = None;
    let sess = match result {
        Ok(s) => s,
        Err(e) => {
            let msg = e.to_string();
            *state.voice_state.lock().expect("voice lock") = VoiceState::Disconnected;
            *state.last_error.lock().expect("err lock") = Some(msg.clone());
            drop(pending);
            emit_live(&app, LiveEventPayload::Error { message: msg.clone() });
            let _ = app.emit("sage:state-changed", ());
            return Err(msg);
        }
    };

    if state.settings.lock().unwrap().providers.local_only || state.dictation.lock().unwrap().is_some() {
        *state.voice_state.lock().unwrap() = VoiceState::Ready;
        drop(pending);
        let _ = app.emit("sage:state-changed", ());
        return Err("Voice start cancelled".into());
    }
    *state.frame_filter.lock().unwrap() = Default::default();
    let model = sess.model.clone();
    let api_version = sess.api_version.clone();
    let setup_mode = sess.setup_mode.clone();

    let (tx, mut rx) = mpsc::channel::<LiveOutgoing>(128);
    let handle = LiveSessionHandle {
        session_id: context.session_id.clone(),
        private: context.private,
        cancel: context.cancel.clone(),
        tx: tx.clone(),
        model: model.clone(),
        api_version: api_version.clone(),
    };
    *state.live.lock().expect("live lock") = Some(handle);
    let is_muted = state.audio.lock().expect("audio lock").muted;
    *state.voice_state.lock().expect("voice lock") = if is_muted {
        VoiceState::Ready
    } else {
        VoiceState::Listening
    };
    drop(pending);
    let _ = crate::pills::open_compact_bar(&app, &state, "ai", false);
    if context.cancel.is_cancelled() {
        if state.live.lock().unwrap().is_none() {
            crate::pills::close_compact_bar(&app, "ai");
        }
        return Err("Voice start cancelled".into());
    }
    emit_live(
        &app,
        LiveEventPayload::Ready {
            model: model.clone(),
            api_version: api_version.clone(),
            setup_mode: setup_mode.clone(),
        },
    );
    refresh_tray_menu(&app, &state);
    let _ = app.emit("sage:state-changed", ());

    let (mut ws_sink, mut ws_stream) = sess.ws.split();
    let task_app = app.clone();
    let task_state = Arc::clone(&state);

    tauri::async_runtime::spawn(async move {
        let close_reason: String;

        loop {
            tokio::select! {
                biased;
                _=context.cancel.cancelled()=>{close_reason="Stopped by user.".into();break}
                out_opt = rx.recv() => {
                    match out_opt {
                        Some(LiveOutgoing::Audio { data, sample_rate }) => {
                            let msg = build_realtime_audio_msg(&data, sample_rate);
                            if let Err(e) = ws_sink.send(Message::Text(msg.to_string().into())).await {
                                close_reason = format!("Audio send failed: {e}");
                                break;
                            }
                        }
                        Some(LiveOutgoing::Video { data, mime_type, cancel }) => {
                            if cancel.is_some_and(|token| token.is_cancelled()) { continue; }
                            let msg = build_realtime_video_msg(&data, &mime_type);
                            if let Err(e) = ws_sink.send(Message::Text(msg.to_string().into())).await {
                                close_reason = format!("Video frame send failed: {e}");
                                break;
                            }
                        }
                        Some(LiveOutgoing::ToolReply(reply))=>{
                            if let Err(e)=ws_sink.send(Message::Text(reply.to_string().into())).await{close_reason=e.to_string();break}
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
                            handle_server_json(&task_app, &task_state, &tx,&context,txt.as_str());
                        }
                        Some(Ok(Message::Binary(bytes))) => {
                            if let Ok(txt) = std::str::from_utf8(&bytes) {
                                handle_server_json(&task_app, &task_state, &tx,&context,txt);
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

        context.cancel.cancel();
        // Only clear global state if this task is still the active handle.
        let owned = {
            let mut slot = task_state.live.lock().expect("live lock");
            let owned = slot.as_ref().is_some_and(|h| h.tx.same_channel(&tx));
            if owned {
                *slot = None;
                crate::vision::stop_native_screen_share(&task_state);
                task_state.audio.lock().unwrap().stop_speech();
                let mut share = task_state.share.lock().expect("share lock");
                let mut q = task_state.frame_queue.lock().expect("q lock");
                if share.active {
                    share.stop("live_closed", &mut q);
                }
                *task_state.voice_state.lock().expect("voice lock") = VoiceState::Ready;
            }
            owned
        };
        if owned && task_state.live.lock().unwrap().is_none() {
            crate::pills::close_compact_bar(&task_app, "ai");
            emit_live(
                &task_app,
                LiveEventPayload::Closed {
                    reason: close_reason,
                },
            );
        }
        refresh_tray_menu(&task_app, &task_state);
        let _ = task_app.emit("sage:state-changed", ());
    });

    Ok((model, api_version, setup_mode))
}

fn handle_server_json(
    app: &AppHandle,
    state: &Arc<AppState>,
    tx: &mpsc::Sender<LiveOutgoing>,
    ctx: &crate::tools::Context,
    raw: &str,
) {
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
        let (app, state, tx, ctx, calls) = (
            app.clone(),
            state.clone(),
            tx.clone(),
            ctx.clone(),
            calls.clone(),
        );
        tauri::async_runtime::spawn(async move {
            let mut responses = Vec::new();
            for call in calls {
                let id = call["id"].as_str().unwrap_or_default().to_string();
                let name = call["name"].as_str().unwrap_or_default().to_string();
                let (output, summary) = tokio::select! {
                    biased;
                    _=ctx.cancel.cancelled()=>return,
                    res=crate::tools::execute(&app,&state,&ctx,&name,&call["args"])=>res
                };
                emit_live(
                    &app,
                    LiveEventPayload::ToolCall {
                        name: name.clone(),
                        summary: summary.clone(),
                    },
                );
                if !ctx.private {
                    let now = Utc::now();
                    let _ = state.store.upsert_session(&sage_core::ChatSession {
                        id: ctx.session_id.clone(),
                        title: format!("Voice · {}", name.replace('_', " ")),
                        workspace: ctx.workspace.clone(),
                        private_mode: false,
                        created_at: now,
                        updated_at: now,
                    });
                    let _ = state.store.save_message(
                        &sage_core::ChatMessage {
                            id: sage_core::new_id("msg"),
                            session_id: ctx.session_id.clone(),
                            role: "tool".into(),
                            content: format!("Tool `{name}`: {summary}"),
                            route: Some("Gemini Live".into()),
                            attachments: vec![],
                            included_context: vec![],
                            created_at: now,
                        },
                        false,
                    );
                }
                responses.push((id, name, output));
            }
            if !responses.is_empty() {
                let _ = tx
                    .send(LiveOutgoing::ToolReply(build_tool_response_msg(responses)))
                    .await;
            }
        });
    }
}

pub fn stop_live_session(app: &AppHandle, state: &Arc<AppState>) {
    if let Some(start) = state.connecting.lock().unwrap().take() {
        start.cancel();
    }
    crate::vision::stop_native_screen_share(state);
    let maybe_handle = state.live.lock().expect("live lock").take();
    if let Some(handle) = maybe_handle {
        handle.cancel.cancel();
        let _ = handle.tx.try_send(LiveOutgoing::Stop);
        emit_live(app, LiveEventPayload::Closed { reason: "Stopped by user.".into() });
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
    crate::pills::close_compact_bar(app, "ai");
    refresh_tray_menu(app, state);
    let _ = app.emit("sage:state-changed", ());
}
