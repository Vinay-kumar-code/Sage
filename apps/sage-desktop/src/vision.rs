use crate::{
    live::{LiveOutgoing, LiveSessionHandle},
    state::AppState,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::Utc;
use sage_vision::{CaptureSource, ImageMap};
use serde_json::{json, Value};
use std::{
    hash::{DefaultHasher, Hasher},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

const CLOUD_PERIOD: Duration = Duration::from_secs(1);
pub const FRAME_VALIDITY: Duration = Duration::from_millis(2500);
const POLL: Duration = Duration::from_millis(160);

#[derive(Clone)]
pub struct Frame {
    pub map: ImageMap,
    pub window: isize,
    pub captured: Instant,
    pub signature: u64,
    pub cancel: CancellationToken,
    pub digest: u64,
    pub detail: bool,
}

#[derive(Default)]
pub struct Stream {
    // Shared by live, manual and detail frames. Never sleep on the audio socket.
    pub(crate) gate: tokio::sync::Mutex<Option<Instant>>,
    pub latest: Mutex<Option<Frame>>,
    pub inspected: Mutex<Option<(sage_cua::access::Scope, Instant)>>,
}

pub fn stop_native_screen_share(state: &AppState) {
    if let Some(tok) = state.native_share_cancel.lock().unwrap().take() {
        tok.cancel()
    }
}

fn area_for(all: bool, crop: Option<[i32; 4]>) -> Result<[i32; 4], String> {
    let screen = sage_windows::screen_area(all);
    let Some([x, y, w, h]) = crop else {
        return Ok(screen);
    };
    let [ox, oy, sw, sh] = screen;
    if !(1..=1920).contains(&w)
        || !(1..=1920).contains(&h)
        || x < ox
        || y < oy
        || i64::from(x) + i64::from(w) > i64::from(ox) + i64::from(sw)
        || i64::from(y) + i64::from(h) > i64::from(oy) + i64::from(sh)
    {
        return Err("Detail crop must fit the selected desktop and be at most 1920×1920.".into());
    }
    Ok([x, y, w, h])
}

fn allowed(state: &AppState) -> Result<(), String> {
    if state.settings.lock().unwrap().providers.local_only || state.is_eye_care_blackout() {
        return Err("Capture unavailable in Offline mode or during an eye break.".into());
    }
    Ok(())
}

enum Capture {
    First,
    Automatic,
    Inspect(Option<[i32; 4]>),
}

async fn send_frame(
    state: &AppState,
    live: &LiveSessionHandle,
    all: bool,
    capture: Capture,
    token: &CancellationToken,
) -> Result<(Frame, Option<String>), String> {
    let mut gate = live.vision.gate.lock().await;
    if let Some(last) = *gate {
        tokio::select! {
            _=token.cancelled()=>return Err("Capture stopped.".into()),
            _=tokio::time::sleep(CLOUD_PERIOD.saturating_sub(last.elapsed()))=>{}
        }
    }
    allowed(state)?;
    if token.is_cancelled() {
        return Err("Capture stopped.".into());
    }
    let crop = match capture {
        Capture::Inspect(rect) => rect,
        _ => None,
    };
    // Never replace a just-requested crop with a differently scaled live frame
    // while input based on that crop is still valid. The gate serializes senders.
    if matches!(capture, Capture::Automatic) {
        let hold = live
            .vision
            .latest
            .lock()
            .unwrap()
            .as_ref()
            .filter(|f| f.detail && !f.cancel.is_cancelled())
            .map(|f| FRAME_VALIDITY.saturating_sub(f.captured.elapsed()));
        if let Some(delay) = hold {
            tokio::select! {
                _ = token.cancelled() => return Err("Capture stopped.".into()),
                _ = tokio::time::sleep(delay) => {}
            }
            allowed(state)?;
        }
    }
    let area = area_for(all, crop)?;
    let auto = matches!(capture, Capture::Automatic);
    let detail = matches!(capture, Capture::Inspect(_));
    let cancel = token.clone();
    let (frame, jpeg) = tokio::task::spawn_blocking(move || {
        let captured = Instant::now();
        let window = sage_cua::access::foreground();
        let signature = sage_windows::preview_signature(area)?;
        let width = if detail || all || area[2] > 2400 {
            1920
        } else {
            1440
        };
        let (jpeg, w, h) = sage_windows::capture_area(area, width, if detail { 90 } else { 76 })?;
        // A transition frame may be displayed but cannot authorize pointer input.
        let window = if window == sage_cua::access::foreground() {
            window
        } else {
            0
        };
        let mut hash = DefaultHasher::new();
        hash.write(&jpeg);
        Ok::<_, String>((
            Frame {
                map: ImageMap { area, size: [w, h] },
                window,
                captured,
                signature,
                cancel,
                detail,
                digest: hash.finish(),
            },
            jpeg,
        ))
    })
    .await
    .map_err(|e| e.to_string())??;
    allowed(state)?;
    if token.is_cancelled() {
        return Err("Capture stopped.".into());
    }
    if auto {
        let mut latest = live.vision.latest.lock().unwrap();
        if latest.as_ref().is_some_and(|old| {
            old.map == frame.map
                && old.digest == frame.digest
                && old.window == frame.window
                && !old.cancel.is_cancelled()
        }) {
            *latest = Some(frame.clone());
            return Ok((frame, None));
        }
    }
    let data = STANDARD.encode(jpeg);
    let (sent, ack) = tokio::sync::oneshot::channel();
    let pending_frame = token.child_token();
    let _pending_guard = pending_frame.drop_guard_ref();
    live.tx
        .try_send(LiveOutgoing::Video {
            data: data.clone(),
            mime_type: "image/jpeg".into(),
            cancel: Some(pending_frame.clone()),
            sent: Some(sent),
        })
        .map_err(|_| "Live video queue unavailable.")?;
    tokio::select! {
        biased;
        _=token.cancelled()=>return Err("Capture stopped.".into()),
        res=tokio::time::timeout(Duration::from_secs(8),ack)=>match res{
            Ok(Ok(()))=>{},
            _=>{pending_frame.cancel();return Err("Capture cancelled or socket closed.".into())},
        }
    }
    *gate = Some(Instant::now());
    if token.is_cancelled() {
        return Err("Capture stopped.".into());
    }
    *live.vision.latest.lock().unwrap() = Some(frame.clone());
    Ok((frame, Some(data)))
}

pub async fn capture_and_send_once(
    state: &AppState,
    all: bool,
    crop: Option<[i32; 4]>,
    ctx: &crate::tools::Context,
) -> Result<Value, String> {
    let live = state
        .live
        .lock()
        .unwrap()
        .clone()
        .ok_or("Start Gemini Live first.")?;
    if !Arc::ptr_eq(&live.vision, &ctx.vision) {
        return Err("Session changed.".into());
    }
    let (frame, _) = send_frame(state, &live, all, Capture::Inspect(crop), &ctx.cancel).await?;
    Ok(
        json!({"ok":true,"mode":"single_frame","area":frame.map.area,"imageSize":frame.map.size,
        "note":"Area is desktop x,y,width,height. Use frame pixels for visual targets."}),
    )
}

pub async fn start_native_screen_share(
    app: &AppHandle,
    state: &Arc<AppState>,
    all: bool,
) -> Result<Value, String> {
    allowed(state)?;
    let (live, cancel) = {
        let guard = state.live.lock().unwrap();
        let live = guard.as_ref().cloned().ok_or("Start Gemini Live first.")?;
        let cancel = Arc::new(live.cancel.child_token());
        let mut slot = state.native_share_cancel.lock().unwrap();
        if let Some(old) = slot.replace(cancel.clone()) {
            old.cancel()
        }
        state
            .share
            .lock()
            .unwrap()
            .stop("restarting", &mut state.frame_queue.lock().unwrap());
        (live, cancel)
    };
    // Also cancel a queued first frame if the Live tool future is interrupted.
    let startup = cancel.drop_guard_ref();
    let (first, data) = match send_frame(state, &live, all, Capture::First, &cancel).await {
        Ok(result) => result,
        Err(e) => {
            end_capture(app, state, &cancel);
            return Err(e);
        }
    };
    let title = if all {
        "All monitors (native)"
    } else {
        "Primary screen (native)"
    };
    let [x, y, w, h] = first.map.area;
    {
        let slot = state.native_share_cancel.lock().unwrap();
        if cancel.is_cancelled() || !slot.as_ref().is_some_and(|c| Arc::ptr_eq(c, &cancel)) {
            return Err("Screen sharing cancelled.".into());
        }
        let mut share = state.share.lock().unwrap();
        share.active = true;
        share.mode = "live".into();
        share.source = Some(CaptureSource {
            id: if all { "native-all" } else { "native-primary" }.into(),
            kind: "display".into(),
            title: title.into(),
            x,
            y,
            width: w as u32,
            height: h as u32,
            dpi_scale: 1.,
        });
        share.recipient_model = Some(live.model.clone());
        share.started_at = Some(Utc::now());
        share.frames_sent = 1;
        share.stop_reason = None;
    }
    if let Some(data) = data {
        let _ = app.emit_to(
            "main",
            "sage:screen-frame",
            format!("data:image/jpeg;base64,{data}"),
        );
    }
    crate::tray::refresh_tray_menu(app, state);
    let _ = app.emit("sage:state-changed", ());
    let response = json!({"ok":true,"mode":"live","source":title,"area":first.map.area,"imageSize":first.map.size,"recipientModel":live.model,"note":"Changed frames at most once a second. Use frame pixels."});
    startup.disarm();
    let (state, app) = (state.clone(), app.clone());
    tauri::async_runtime::spawn(async move {
        let mut previous = first;
        loop {
            tokio::select! {
                _=cancel.cancelled()=>break,
                _=tokio::time::sleep(POLL)=>{}
            }
            if allowed(&state).is_err()
                || live.tx.is_closed()
                || !state.share.lock().unwrap().active
            {
                break;
            }
            let area = sage_windows::screen_area(all);
            let sig =
                tokio::task::spawn_blocking(move || sage_windows::preview_signature(area)).await;
            // Refresh the full image periodically even when small changes evade the thumbnail.
            if previous.window == sage_cua::access::foreground()
                && previous.map.area == area
                && matches!(sig,Ok(Ok(v)) if v==previous.signature)
                && previous.captured.elapsed() < Duration::from_secs(2)
            {
                continue;
            }
            match send_frame(&state, &live, all, Capture::Automatic, &cancel).await {
                Ok((next, data)) => {
                    previous = next;
                    if let Some(data) = data {
                        let slot = state.native_share_cancel.lock().unwrap();
                        if cancel.is_cancelled()
                            || !slot.as_ref().is_some_and(|c| Arc::ptr_eq(c, &cancel))
                        {
                            break;
                        }
                        state.share.lock().unwrap().frames_sent += 1;
                        let _ = app.emit_to(
                            "main",
                            "sage:screen-frame",
                            format!("data:image/jpeg;base64,{data}"),
                        );
                    }
                }
                Err(e) => {
                    if !cancel.is_cancelled() {
                        let _ = app.emit_to("main", "sage:notice", e);
                    }
                    break;
                }
            }
        }
        end_capture(&app, &state, &cancel);
    });
    Ok(response)
}
fn end_capture(app: &AppHandle, state: &Arc<AppState>, cancel: &Arc<CancellationToken>) {
    {
        let mut slot = state.native_share_cancel.lock().unwrap();
        if !slot.as_ref().is_some_and(|c| Arc::ptr_eq(c, cancel)) {
            return;
        }
        cancel.cancel();
        *slot = None;
        state
            .share
            .lock()
            .unwrap()
            .stop("native_share_ended", &mut state.frame_queue.lock().unwrap());
    }
    crate::tray::refresh_tray_menu(app, state);
    let _ = app.emit("sage:state-changed", ());
}
