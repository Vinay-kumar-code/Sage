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
    app: &AppHandle,
    state: &Arc<AppState>,
    all_monitors: bool,
) -> Result<Value, String> {
    if state.settings.lock().unwrap().providers.local_only {
        return Err("Offline mode is enabled. Turn it off before inspecting the screen.".into());
    }
    let tx = state
        .live
        .lock()
        .unwrap()
        .as_ref()
        .map(|h| h.tx.clone())
        .ok_or_else(|| "Start Gemini Live before inspecting the screen.".to_string())?;

    let (jpeg, w, h, ox, oy) = tokio::task::spawn_blocking(move || {
        sage_windows::capture_screen_jpeg_bytes(CAPTURE_MAX_WIDTH, CAPTURE_QUALITY, all_monitors)
    })
    .await
    .map_err(|e| format!("Screen capture task failed: {e}"))??;

    let b64 = STANDARD.encode(&jpeg);
    let _ = state.frame_filter.lock().unwrap().accept(&jpeg, true);
    tx.try_send(LiveOutgoing::Video {
        data: b64.clone(),
        mime_type: "image/jpeg".to_string(),
    })
    .map_err(|_| "Could not deliver screen frame to Gemini Live.".to_string())?;

    let preview_url = format!("data:image/jpeg;base64,{b64}");
    let _ = app.emit_to("main", "sage:screen-frame", preview_url);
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
    let (tx, model) = {
        let guard = state.live.lock().unwrap();
        let Some(handle) = guard.as_ref() else {
            return Err("Start Gemini Live before starting screen sharing.".into());
        };
        (handle.tx.clone(), handle.model.clone())
    };

    // Replace any existing native capture loop cleanly.
    stop_native_screen_share(state);
    *state.frame_filter.lock().unwrap() = Default::default();

    // Capture the first frame immediately so Gemini can see the screen right away.
    let (first_jpeg, fw, fh, ox, oy) = tokio::task::spawn_blocking(move || {
        sage_windows::capture_screen_jpeg_bytes(CAPTURE_MAX_WIDTH, CAPTURE_QUALITY, all_monitors)
    })
    .await
    .map_err(|e| format!("Screen capture task failed: {e}"))??;

    let title = if all_monitors {
        "All monitors (native)".to_string()
    } else {
        "Primary screen (native)".to_string()
    };
    {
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

    let first_b64 = STANDARD.encode(&first_jpeg);
    let _ = state.frame_filter.lock().unwrap().accept(&first_jpeg, true);
    let _ = tx.try_send(LiveOutgoing::Video {
        data: first_b64.clone(),
        mime_type: "image/jpeg".to_string(),
    });
    let _ = app.emit_to("main", "sage:screen-frame", format!("data:image/jpeg;base64,{first_b64}"));

    let cancel = Arc::new(CancellationToken::new());
    *state.native_share_cancel.lock().unwrap() = Some(Arc::clone(&cancel));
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
            let maybe_tx = {
                let live_guard = loop_state.live.lock().unwrap();
                let active = loop_state.share.lock().unwrap().active;
                if active {
                    live_guard.as_ref().map(|h| h.tx.clone())
                } else {
                    None
                }
            };
            let Some(tx) = maybe_tx else {
                break;
            };
            let captured = tokio::task::spawn_blocking(move || {
                sage_windows::capture_screen_jpeg_bytes(
                    CAPTURE_MAX_WIDTH,
                    CAPTURE_QUALITY,
                    all_monitors,
                )
            })
            .await;
            let Ok(Ok((jpeg, _, _, _, _))) = captured else {
                continue;
            };
            if loop_cancel.is_cancelled() {
                break;
            }
            if !loop_state.frame_filter.lock().unwrap().accept(&jpeg, false) {
                continue;
            }
            let b64 = STANDARD.encode(&jpeg);
            if tx
                .try_send(LiveOutgoing::Video {
                    data: b64.clone(),
                    mime_type: "image/jpeg".to_string(),
                })
                .is_err()
            {
                break;
            }
            loop_state.share.lock().unwrap().frames_sent += 1;
            let _ = loop_app.emit_to(
                "main",
                "sage:screen-frame",
                format!("data:image/jpeg;base64,{b64}"),
            );
        }

        // Only clear global state if this loop still owns the cancel token.
        let mut slot = loop_state.native_share_cancel.lock().unwrap();
        let still_owner = slot
            .as_ref()
            .map(|c| Arc::ptr_eq(c, &loop_cancel))
            .unwrap_or(false);
        if still_owner {
            *slot = None;
        }
        drop(slot);
        if !loop_cancel.is_cancelled() {
            let mut share = loop_state.share.lock().unwrap();
            let mut q = loop_state.frame_queue.lock().unwrap();
            if share.active {
                share.stop("native_share_ended", &mut q);
            }
            drop(q);
            drop(share);
            crate::tray::refresh_tray_menu(&loop_app, &loop_state);
            let _ = loop_app.emit("sage:state-changed", ());
        }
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
