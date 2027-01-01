//! A dedicated, tool-free socket. The WebView owns the microphone, Rust owns the key and target.
use crate::state::AppState;
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use sage_audio::{SpeechGate, Transcript};
use sage_models::{build_audio_stream_end_msg, build_realtime_audio_msg};
use sage_overlay::DictationStatus;
use sage_store::DictationRecord;
use std::{sync::Arc, time::Duration};
use tauri::{AppHandle, Emitter, State};
use tokio::{
    sync::mpsc,
    time::{timeout, Instant},
};
use tokio_tungstenite::tungstenite::Message;
use tokio_util::sync::CancellationToken;

pub struct Session {
    pub mode: &'static str,
    tx: mpsc::Sender<String>,
    finish: CancellationToken,
    pub cancel: CancellationToken,
}

fn status(app: &AppHandle, state: &AppState, mode: &str, phase: &str, preview: &str, message: &str) {
    let value = DictationStatus {
        phase: phase.into(),
        mode: mode.into(),
        preview: preview.into(),
        message: message.into(),
    };
    *state.dictation_status.lock().unwrap() = value.clone();
    let _ = app.emit_to("main", "sage:dictation", &value);
    let _ = app.emit_to("compact-dictation", "sage:dictation", &value);
    let _ = app.emit_to("compact-translate", "sage:dictation", &value);
}

fn emit_chime(app: &AppHandle, enabled: bool, kind: &str) {
    if enabled {
        let _ = app.emit_to("main", "sage:chime", kind);
    }
}

#[tauri::command]
pub fn dictation_status(state: State<'_, Arc<AppState>>) -> DictationStatus {
    state.dictation_status.lock().unwrap().clone()
}

#[tauri::command]
pub fn dictation_audio(state: State<'_, Arc<AppState>>, data: String) -> Result<(), String> {
    if state.audio.lock().unwrap().muted {
        return Ok(());
    }
    if let Some(session) = state.dictation.lock().unwrap().as_ref() {
        if !session.finish.is_cancelled() && session.tx.try_send(data).is_err() {
            session.cancel.cancel();
            return Err("Dictation could not keep up. Recording stopped.".into());
        }
    }
    Ok(())
}

#[tauri::command]
pub fn cancel_dictation(state: State<'_, Arc<AppState>>) {
    state.cancel_dictation()
}

#[tauri::command]
pub fn toggle_dictation(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    toggle_mode(&app, state.inner(), Some(false))
}

#[tauri::command]
pub fn toggle_translate(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    toggle_mode(&app, state.inner(), Some(true))
}

#[allow(dead_code)]
pub fn toggle(app: &AppHandle, state: &Arc<AppState>) -> Result<(), String> {
    toggle_mode(app, state, Some(false))
}

pub fn toggle_mode(
    app: &AppHandle,
    state: &Arc<AppState>,
    force_translate: Option<bool>,
) -> Result<(), String> {
    if let Some(s) = state.dictation.lock().unwrap().as_ref() {
        if force_translate.is_some_and(|translate| translate != (s.mode == "translate")) {
            return Err("Finish the current recording before switching modes.".into());
        }
        s.finish.cancel();
        return Ok(());
    }
    let settings = state.settings.lock().unwrap().clone();
    if settings.providers.local_only
        || state.is_eye_care_blackout()
        || state.cua.lock().unwrap().emergency_stopped
    {
        return Err("Dictation is unavailable while offline or paused.".into());
    }
    if state.live.lock().unwrap().is_some()
        || *state.voice_state.lock().unwrap() == sage_core::VoiceState::Thinking
    {
        return Err("End voice chat before dictating.".into());
    }
    if state.audio.lock().unwrap().muted {
        return Err("Unmute the microphone first.".into());
    }
    let key = state
        .store
        .get_secret("GEMINI_API_KEY")
        .filter(|k| !k.trim().is_empty())
        .ok_or("Save a Gemini key in Connections first.")?;

    let mut effective_voice = settings.voice.clone();
    let translate_mode = match force_translate {
        Some(false) => {
            effective_voice.translate_to.clear();
            false
        }
        Some(true) => {
            if effective_voice.translate_to.trim().is_empty() {
                effective_voice.translate_to = "en".into();
            }
            true
        }
        None => !effective_voice.translate_to.trim().is_empty(),
    };
    let target_lang = translate_mode.then(|| effective_voice.translate_to.trim().to_string());
    let bar_mode = if translate_mode {
        "translate"
    } else {
        "dictation"
    };
    let mode_label = if translate_mode {
        "translate"
    } else if effective_voice.verbatim {
        "verbatim"
    } else {
        "smart"
    };

    let target = sage_windows::dictation_target();
    let (tx, rx) = mpsc::channel(100);
    let cancel = CancellationToken::new();
    let finish = CancellationToken::new();
    {
        let pending = state.connecting.lock().unwrap();
        if pending.is_some() || state.live.lock().unwrap().is_some() {
            return Err("End voice chat before dictating.".into());
        }
        let mut slot = state.dictation.lock().unwrap();
        if slot.is_some() {
            return Ok(());
        }
        *slot = Some(Session {
            mode: bar_mode,
            tx,
            cancel: cancel.clone(),
            finish: finish.clone(),
        });
    }
    let recording = state.recording_number.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    crate::tray::refresh_tray_menu(app, state);
    let app = app.clone();
    let state = Arc::clone(state);
    let chimes = effective_voice.chime_enabled;
    status(
        &app,
        &state,
        bar_mode,
        "connecting",
        "",
        if translate_mode {
            "Connecting translation…"
        } else {
            "Connecting…"
        },
    );
    tauri::async_runtime::spawn(async move {
        let _ = crate::pills::open_compact_bar(&app, &state, bar_mode, true);
        let started_at = Instant::now();
        let result = tokio::select! {
            biased;
            _ = cancel.cancelled() => Err("Dictation cancelled".to_string()),
            res = record(&app, &state, bar_mode, &key, &effective_voice, rx, finish) => res,
        };
        let duration_ms = started_at.elapsed().as_millis() as u64;
        let auto_close_delay_ms: u64 = match result {
            Ok(text) if !cancel.is_cancelled() => {
                let inserted = effective_voice.auto_insert
                    && target.is_some_and(|t| {
                        sage_cua::insert_dictation_if_active(
                            t,
                            &text,
                            effective_voice.copy_to_clipboard,
                            effective_voice.paste_multiline,
                            || !cancel.is_cancelled(),
                        )
                        .is_ok()
                    });
                if cancel.is_cancelled() && !inserted {
                    status(&app, &state, bar_mode, "idle", "", "Cancelled");
                    *state.dictation.lock().unwrap() = None;
                    crate::pills::close_compact_bar(&app, bar_mode);
                    crate::tray::refresh_tray_menu(&app, &state);
                    return;
                }
                let copied = if !inserted && effective_voice.copy_to_clipboard {
                    sage_tools::write_clipboard_text(&text).is_ok()
                } else {
                    effective_voice.copy_to_clipboard
                };
                let word_count = text.split_whitespace().count();
                let saved = state.store.save_dictation(&DictationRecord {
                    id: sage_core::new_id("dict"),
                    created_at: Utc::now(),
                    text: text.clone(),
                    mode: mode_label.to_string(),
                    target_lang,
                    duration_ms,
                    word_count,
                    inserted,
                });
                if let Err(error) = &saved {
                    let _ = app.emit_to("main", "sage:notice", format!("Could not save dictation history: {error}"));
                } else {
                    let _ = app.emit_to("main", "sage:dictations-changed", ());
                }
                emit_chime(&app, chimes, "dict_done");
                status(
                    &app,
                    &state,
                    bar_mode,
                    "done",
                    &text,
                    if inserted {
                        "Inserted"
                    } else if copied {
                        "Copied"
                    } else if saved.is_ok() {
                        "Saved"
                    } else {
                        "Could not save"
                    },
                );
                1350
            }
            Err(e) => {
                if !cancel.is_cancelled() {
                    emit_chime(&app, chimes, "dict_error");
                    crate::notifications::push_toast(
                        &app,
                        &state,
                        "error",
                        bar_mode,
                        if bar_mode == "translate" { "Sage Translate" } else { "Sage Dictation" },
                        &e,
                        None,
                    );
                } else {
                    emit_chime(&app, chimes, "dict_stop");
                }
                status(&app, &state, bar_mode, if cancel.is_cancelled() { "idle" } else { "error" }, "", &e);
                0
            }
            _ => {
                emit_chime(&app, chimes, "dict_stop");
                status(&app, &state, bar_mode, "idle", "", "Cancelled");
                0
            }
        };
        *state.dictation.lock().unwrap() = None;
        crate::tray::refresh_tray_menu(&app, &state);
        if auto_close_delay_ms == 0 {
            crate::pills::close_compact_bar(&app, bar_mode);
        } else {
            let close_app = app.clone();
            let close_state = Arc::clone(&state);
            let close_mode = bar_mode.to_string();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(auto_close_delay_ms)).await;
                let current = close_state.dictation_status.lock().unwrap().clone();
                if current.mode != close_mode || close_state.recording_number.load(std::sync::atomic::Ordering::Relaxed) == recording {
                    crate::pills::close_compact_bar(&close_app, &close_mode);
                }
            });
        }
    });
    Ok(())
}

/// Pace translation tail silence while still receiving output. Transcribe Live may
/// never send turnComplete, so both modes have a bounded drain window.
async fn record(
    app: &AppHandle,
    state: &AppState,
    bar_mode: &str,
    key: &str,
    voice: &sage_core::VoiceSettings,
    mut rx: mpsc::Receiver<String>,
    finish: CancellationToken,
) -> Result<String, String> {
    let session = tokio::select! {
        _ = finish.cancelled() => return Err("Stopped before recording".into()),
        s = sage_models::connect_dictation(key, voice) => s.map_err(|e| e.to_string())?
    };
    let translate = !voice.translate_to.trim().is_empty();
    let requested_model = sage_models::normalize_model_with_default(
        if translate {
            &voice.translation_model
        } else {
            &voice.dictation_model
        },
        if translate {
            sage_models::DEFAULT_TRANSLATION_MODEL
        } else {
            sage_models::DEFAULT_DICTATION_MODEL
        },
    );
    let expected_mode = if translate { "translate" } else { "dictation" };
    if !session.model.eq_ignore_ascii_case(&requested_model)
        || session.setup_mode != expected_mode
    {
        let _ = app.emit_to(
            "main",
            "sage:notice",
            format!(
                "Using {} via {} ({}).",
                session.model, session.api_version, session.setup_mode
            ),
        );
    }
    let (mut sink, mut stream) = session.ws.split();
    let mut gate = SpeechGate::default();
    let mut transcript = Transcript::default();
    let mut deadline = Instant::now() + Duration::from_secs(600);
    let mut finishing = false;
    let mut tail = 0;
    let mut next = Instant::now();
    let mut preview = String::new();
    emit_chime(app, voice.chime_enabled, "dict_start");
    status(
        app,
        state,
        bar_mode,
        "listening",
        "",
        if translate {
            "Translating"
        } else {
            "Listening"
        },
    );
    loop {
        let packet = tokio::select! {
            _ = tokio::time::sleep_until(deadline) => {
                if finishing { break }
                finish.cancel(); continue;
            }
            _ = finish.cancelled(), if !finishing => {
                finishing = true;
                // A stop shortcut can beat the last microphone packets already queued.
                rx.close();
                while let Ok(data) = rx.try_recv() {
                    gate.push(&STANDARD.decode(&data).map_err(|_| "Invalid microphone data")?);
                    let packet = build_realtime_audio_msg(&data, 16000);
                    timeout(Duration::from_secs(8), sink.send(Message::Text(packet.to_string().into())))
                        .await.map_err(|_| "Audio upload timed out")?.map_err(|e| e.to_string())?;
                }
                if !gate.heard() { return Err("No speech detected".into()) }
                emit_chime(app, voice.chime_enabled, "dict_stop");
                status(app, state, bar_mode, "processing", &preview, "Finishing…");
                tail = if translate { 11 } else { 4 };
                next = Instant::now();
                deadline = Instant::now() + Duration::from_millis(if translate { 8000 } else { 5000 });
                continue;
            }
            _ = tokio::time::sleep_until(next), if tail > 0 => {
                tail -= 1;
                next = Instant::now() + Duration::from_millis(100);
                if tail == 0 {
                    build_audio_stream_end_msg()
                } else {
                    build_realtime_audio_msg(&STANDARD.encode([0u8; 3200]), 16000)
                }
            }
            chunk = rx.recv(), if !finishing => {
                let data = chunk.ok_or("Microphone disconnected")?;
                gate.push(&STANDARD.decode(&data).map_err(|_| "Invalid microphone data")?);
                if gate.should_finish(voice.silence_ms) { finish.cancel() }
                build_realtime_audio_msg(&data, 16000)
            }
            frame = stream.next() => {
                let msg = match frame {
                    Some(Ok(Message::Text(t))) => t.as_bytes().to_vec(),
                    Some(Ok(Message::Binary(b))) => b.to_vec(),
                    Some(Ok(Message::Ping(p))) => { sink.send(Message::Pong(p)).await.map_err(|e| e.to_string())?; continue; }
                    Some(Ok(Message::Pong(_))) => continue,
                    Some(Ok(Message::Close(frame))) => {
                        let normal_close = frame.as_ref().is_none_or(|f| {
                            f.code == tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::Normal
                        });
                        if finishing && tail == 0 && (normal_close || !transcript.text().trim().is_empty()) {
                            break;
                        }
                        let detail = frame
                            .map(|f| format!("{} {}", f.code, f.reason))
                            .unwrap_or_else(|| "closed".into());
                        return Err(format!("Dictation disconnected ({detail}). No text inserted."));
                    }
                    _ if finishing && tail == 0 => break,
                    _ => return Err("Dictation disconnected. No text inserted.".into())
                };
                let v: serde_json::Value = serde_json::from_slice(&msg).map_err(|_| "Invalid dictation event")?;
                if let Some(err) = v.get("error") {
                    let msg = err["message"].as_str().unwrap_or("request rejected");
                    let clean: String = msg.chars().take(200).collect();
                    return Err(format!("Session rejected: {clean}"));
                }
                if v.get("goAway").is_some() {
                    if !transcript.text().trim().is_empty() {
                        break;
                    }
                    return Err("Session expired (goAway). No text inserted.".into());
                }
                let content = &v["serverContent"];
                let turn_done = content["turnComplete"].as_bool() == Some(true)
                    || content["generationComplete"].as_bool() == Some(true);
                let updated = transcript.update(content, translate);
                if gate.heard() && updated != preview {
                    preview = updated;
                    status(
                        app,
                        state,
                        bar_mode,
                        if finishing { "processing" } else { "listening" },
                        &preview,
                        if finishing {
                            "Finishing…"
                        } else if translate {
                            "Translating"
                        } else {
                            "Dictating"
                        },
                    );
                }
                if finishing && tail == 0 && turn_done && !transcript.text().trim().is_empty() {
                    break;
                }
                if transcript.text().len() > 64000 {
                    return Err("Dictation too long".into());
                }
                continue;
            }
        };
        timeout(
            Duration::from_secs(8),
            sink.send(Message::Text(packet.to_string().into())),
        )
        .await
        .map_err(|_| "Audio upload timed out")?
        .map_err(|e| e.to_string())?;
    }
    let text_full = transcript.text();
    let text = text_full.trim();
    if text.is_empty() {
        Err("No final transcript received. Check your language and model.".into())
    } else {
        Ok(text.to_owned())
    }
}
