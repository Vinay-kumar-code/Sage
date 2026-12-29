use crate::live::LiveOutgoing;
use crate::state::AppState;
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::Utc;
use sage_vision::CaptureSource;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

const CAPTURE_MAX_WIDTH: u32 = 1280;
const CAPTURE_QUALITY: u8 = 72;
const CAPTURE_INTERVAL: Duration = Duration::from_secs(2);

pub fn stop_native_screen_share(state: &AppState) {
    if let Some(tok) = state.native_share_cancel.lock().unwrap().take() {
        tok.cancel();
    }
}

/// Captures a single full-screen JPEG frame in native Rust and pushes it straight into Gemini Live
/// without requiring the user to click a button or pick a source.
pub async fn capture_and_send_once(
    _app: &AppHandle,
    state: &Arc<AppState>,
    all_monitors: bool,
) -> Result<Value, String> {
    if state.settings.lock().unwrap().providers.local_only {
        return Err("Offline mode is enabled. Turn it off before inspecting the screen.".into());
    }
    let live = state
        .live
        .lock()
        .unwrap()
        .as_ref()
        .cloned()
        .ok_or_else(|| "Start Gemini Live before inspecting the screen.".to_string())?;

    let (jpeg, w, h, ox, oy) = tokio::task::spawn_blocking(move || {
        sage_windows::capture_screen_jpeg_bytes(CAPTURE_MAX_WIDTH, CAPTURE_QUALITY, all_monitors)
    })
    .await
    .map_err(|e| format!("Screen capture task failed: {e}"))??;

    let b64 = STANDARD.encode(&jpeg);
    let _ = state.frame_filter.lock().unwrap().accept(&jpeg, true);
    if live.cancel.is_cancelled() {
        return Err("Screen inspection cancelled.".into());
    }
    live.tx.try_send(LiveOutgoing::Video {
        cancel: Some(live.cancel),
        data: b64,
        mime_type: "image/jpeg".to_string(),
    })
    .map_err(|_| "Could not deliver screen frame to Gemini Live.".to_string())?;

    Ok(json!({
        "ok": true,
        "mode": "single_frame",
        "monitor": if all_monitors { "all" } else { "primary" },
        "width": w,
        "height": h,
        "origin": [ox, oy],
        "bytes": jpeg.len(),
        "note": "Fresh full-screen JPEG frame was captured and delivered directly to Gemini Live."
    }))
}

/// Starts continuous native full-screen sharing directly into the active Gemini Live session
/// with Adler-32 frame deduplication (~2s cadence), requiring zero UI clicks.
pub async fn start_native_screen_share(
    app: &AppHandle,
    state: &Arc<AppState>,
    all_monitors: bool,
) -> Result<Value, String> {
    if state.settings.lock().unwrap().providers.local_only {
        return Err("Live cloud screen sharing is blocked in Offline mode.".into());
    }
    if state.is_eye_care_blackout() {
        return Err("Screen sharing is unavailable during a 20-20-20 rest blackout.".into());
    }
    // Reserve this session before the blocking grab so Stop can cancel even the first frame.
    let (tx, model, cancel) = {
        let guard = state.live.lock().unwrap();
        let handle = guard.as_ref().ok_or("Start Gemini Live before starting screen sharing.")?;
        let cancel = Arc::new(handle.cancel.child_token());
        let mut slot = state.native_share_cancel.lock().unwrap();
        if let Some(previous) = slot.replace(cancel.clone()) {
            previous.cancel();
        }
        let mut share = state.share.lock().unwrap();
        share.stop("restarting", &mut state.frame_queue.lock().unwrap());
        (handle.tx.clone(), handle.model.clone(), cancel)
    };
    let result = tokio::task::spawn_blocking(move || {
        sage_windows::capture_screen_jpeg_bytes(CAPTURE_MAX_WIDTH, CAPTURE_QUALITY, all_monitors)
    })
    .await
    .map_err(|e| format!("Screen capture task failed: {e}"))
    .and_then(|result| result);
    let (first_jpeg, fw, fh, ox, oy) = match result {
        Ok(frame) => frame,
        Err(error) => {
            end_capture(app, state, &cancel);
            return Err(error);
        }
    };

    let title = if all_monitors {
        "All monitors (native)".to_string()
    } else {
        "Primary screen (native)".to_string()
    };
    let first_b64 = STANDARD.encode(&first_jpeg);
    {
        let slot = state.native_share_cancel.lock().unwrap();
        if cancel.is_cancelled() || !slot.as_ref().is_some_and(|c| Arc::ptr_eq(c, &cancel)) {
            return Err("Screen sharing cancelled.".into());
        }
        *state.frame_filter.lock().unwrap() = Default::default();
        if tx.try_send(LiveOutgoing::Video {
            data: first_b64.clone(),
            mime_type: "image/jpeg".into(),
            cancel: Some((*cancel).clone()),
        }).is_err() {
            drop(slot);
            end_capture(app, state, &cancel);
            return Err("Could not deliver the first screen frame to Gemini Live.".into());
        }
        state.frame_filter.lock().unwrap().accept(&first_jpeg, true);
        let mut share = state.share.lock().unwrap();
        share.active = true;
        share.mode = "live".into();
        share.source = Some(CaptureSource {
            id: if all_monitors {
                "native-all".into()
            } else {
                "native-primary".into()
            },
            kind: "display".into(),
            title: title.clone(),
            x: ox,
            y: oy,
            width: fw,
            height: fh,
            dpi_scale: 1.0,
        });
        share.recipient_model = Some(model.clone());
        share.started_at = Some(Utc::now());
        share.frames_sent = 1;
        share.stop_reason = None;
    }

    let _ = app.emit_to("main", "sage:screen-frame", format!("data:image/jpeg;base64,{first_b64}"));
    crate::tray::refresh_tray_menu(app, state);
    let _ = app.emit("sage:state-changed", ());

    let loop_app = app.clone();
    let loop_state = Arc::clone(state);
    let loop_cancel = Arc::clone(&cancel);
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::select! {
                biased;
                _ = loop_cancel.cancelled() => break,
                _ = tokio::time::sleep(CAPTURE_INTERVAL) => {}
            }
            if loop_state.is_eye_care_blackout() {
                break;
            }
            if !loop_state.share.lock().unwrap().active || tx.is_closed() {
                break;
            }
            let captured = tokio::task::spawn_blocking(move || {
                sage_windows::capture_screen_jpeg_bytes(
                    CAPTURE_MAX_WIDTH,
                    CAPTURE_QUALITY,
                    all_monitors,
                )
            })
            .await;
            let Ok(Ok((jpeg, _, _, _, _))) = captured else {
                let _ = loop_app.emit_to("main", "sage:notice", "Capture failed. Screen sharing stopped.");
                break;
            };
            let slot = loop_state.native_share_cancel.lock().unwrap();
            if loop_cancel.is_cancelled() || !slot.as_ref().is_some_and(|c| Arc::ptr_eq(c, &loop_cancel)) {
                break;
            }
            if !loop_state.frame_filter.lock().unwrap().accept(&jpeg, false) {
                continue;
            }
            let b64 = STANDARD.encode(&jpeg);
            if tx
                .try_send(LiveOutgoing::Video {
                    data: b64.clone(),
                    cancel: Some((*loop_cancel).clone()),
                    mime_type: "image/jpeg".to_string(),
                })
                .is_err()
            {
                break;
            }
            loop_state.share.lock().unwrap().frames_sent += 1;
            drop(slot);
            let _ = loop_app.emit_to(
                "main",
                "sage:screen-frame",
                format!("data:image/jpeg;base64,{b64}"),
            );
        }

        end_capture(&loop_app, &loop_state, &loop_cancel);
    });

    Ok(json!({
        "ok": true,
        "mode": "live",
        "source": title,
        "width": fw,
        "height": fh,
        "recipientModel": model,
        "note": "Full-screen live vision is now streaming automatically every 2 seconds (changed frames only)."
    }))
}

fn end_capture(app: &AppHandle, state: &Arc<AppState>, cancel: &Arc<CancellationToken>) {
    {
        let mut slot = state.native_share_cancel.lock().unwrap();
        if !slot.as_ref().is_some_and(|c| Arc::ptr_eq(c, cancel)) {
            return;
        }
        cancel.cancel();
        *slot = None;
        state.share.lock().unwrap().stop("native_share_ended", &mut state.frame_queue.lock().unwrap());
    }
    crate::tray::refresh_tray_menu(app, state);
    let _ = app.emit("sage:state-changed", ());
}
