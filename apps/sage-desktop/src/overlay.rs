//! Transparent, click-through, topmost desktop guide overlay (Skydive-style visual highlights,
//! glowing pointers, arrows, numbered steps, and spotlight cutouts).
use crate::state::AppState;
use sage_overlay::{Annotation, AnnotationOp};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder};

pub const OVERLAY_LABEL: &str = "overlay-primary";

/// Converts physical pixel coordinates on the primary monitor into logical DIP space for the
/// transparent overlay WebView.
pub fn monitor_scale_and_bounds(app: &AppHandle) -> (f64, f64, f64, f64, f64) {
    if let Ok(Some(mon)) = app.primary_monitor() {
        let scale = mon.scale_factor().max(1.0);
        let w = mon.size().width as f64 / scale;
        let h = mon.size().height as f64 / scale;
        let x = mon.position().x as f64 / scale;
        let y = mon.position().y as f64 / scale;
        (scale, x, y, w, h)
    } else {
        let m = sage_windows::get_screen_metrics();
        (1.0, 0.0, 0.0, m.primary_width.max(1) as f64, m.primary_height.max(1) as f64)
    }
}

/// Maps physical virtual-desktop bounds `[x, y, width, height]` into logical DIP coordinates
/// relative to the primary monitor, returning `None` if the rectangle does not intersect it.
pub fn map_bounds_to_primary(
    bounds: [i32; 4],
    scale: f64,
    origin_px: [i32; 2],
    size_px: [u32; 2],
) -> Option<(f32, f32, f32, f32)> {
    let [bx, by, bw, bh] = bounds;
    if bw <= 0 || bh <= 0 || size_px[0] == 0 || size_px[1] == 0 {
        return None;
    }
    let sf = scale.max(1.0);
    let left = i64::from(bx).max(i64::from(origin_px[0]));
    let top = i64::from(by).max(i64::from(origin_px[1]));
    let right = (i64::from(bx) + i64::from(bw)).min(i64::from(origin_px[0]) + i64::from(size_px[0]));
    let bottom = (i64::from(by) + i64::from(bh)).min(i64::from(origin_px[1]) + i64::from(size_px[1]));
    if right <= left || bottom <= top {
        return None;
    }
    let x = ((left - i64::from(origin_px[0])) as f64 / sf) as f32;
    let y = ((top - i64::from(origin_px[1])) as f64 / sf) as f32;
    let w = ((right - left) as f64 / sf).max(1.0) as f32;
    let h = ((bottom - top) as f64 / sf).max(1.0) as f32;
    Some((x, y, w, h))
}

pub fn primary_rect_to_logical(app: &AppHandle, bounds: [i32; 4]) -> Option<(f32, f32, f32, f32)> {
    if let Ok(Some(mon)) = app.primary_monitor() {
        map_bounds_to_primary(
            bounds,
            mon.scale_factor(),
            [mon.position().x, mon.position().y],
            [mon.size().width, mon.size().height],
        )
    } else {
        let m = sage_windows::get_screen_metrics();
        map_bounds_to_primary(
            bounds,
            1.0,
            [0, 0],
            [m.primary_width.max(0) as u32, m.primary_height.max(0) as u32],
        )
    }
}

pub fn ensure_overlay_window(app: &AppHandle) -> Result<(), String> {
    let (_, x, y, w, h) = monitor_scale_and_bounds(app);
    if let Some(win) = app.get_webview_window(OVERLAY_LABEL) {
        let _ = win.set_position(LogicalPosition::new(x, y));
        let _ = win.set_size(LogicalSize::new(w, h));
        let _ = win.set_always_on_top(true);
        let _ = win.set_ignore_cursor_events(true);
        let _ = win.show();
        return Ok(());
    }
    let url = WebviewUrl::App("index.html".into());
    let win = WebviewWindowBuilder::new(app, OVERLAY_LABEL, url)
        .title("Sage Guide")
        .initialization_script("window.__SAGE_VIEW__ = 'overlay';")
        .inner_size(w, h)
        .position(x, y)
        .always_on_top(true)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .focused(false)
        .build()
        .map_err(|e| e.to_string())?;
    #[cfg(windows)]
    if let Ok(hwnd) = win.hwnd() {
        sage_windows::set_window_noactivate(hwnd.0 as isize);
    }
    let _ = win.set_ignore_cursor_events(true);
    let _ = win.set_position(LogicalPosition::new(x, y));
    let _ = win.set_size(LogicalSize::new(w, h));
    Ok(())
}

pub fn close_overlay_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(OVERLAY_LABEL) {
        let _ = win.close();
    }
}

/// Syncs the click-through overlay window with the current `OverlayStore` contents.
pub fn sync_overlay(app: &AppHandle, state: &Arc<AppState>) {
    let list = {
        let mut ov = state.overlay.lock().unwrap();
        let _ = ov.expire_stale();
        ov.list()
    };
    if list.is_empty() {
        close_overlay_window(app);
        return;
    }
    if let Err(e) = ensure_overlay_window(app) {
        tracing::warn!("Could not open guide overlay: {e}");
        return;
    }
    let _ = app.emit_to(OVERLAY_LABEL, "sage:annotations", &list);
    let _ = app.emit_to("main", "sage:annotations", &list);

    // Also re-emit briefly after window creation so WebView2 never misses the first batch.
    let app_delayed = app.clone();
    let state_delayed = Arc::clone(state);
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(220)).await;
        let fresh = {
            let mut ov = state_delayed.overlay.lock().unwrap();
            let _ = ov.expire_stale();
            ov.list()
        };
        if !fresh.is_empty() {
            let _ = app_delayed.emit_to(OVERLAY_LABEL, "sage:annotations", &fresh);
        }
    });
}

/// Adds or updates an annotation, displays it on the desktop overlay immediately,
/// and automatically removes it once `lifetime_secs` expires.
pub fn push_annotation(app: &AppHandle, state: &Arc<AppState>, annotation: Annotation) -> Vec<Annotation> {
    let life = annotation.lifetime_secs;
    let id = annotation.id.clone();
    let list = {
        let mut ov = state.overlay.lock().unwrap();
        ov.apply(AnnotationOp::Create { annotation });
        ov.list()
    };
    sync_overlay(app, state);
    if let Some(secs) = life {
        let expire_app = app.clone();
        let expire_state = Arc::clone(state);
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(secs.saturating_mul(1000) + 120)).await;
            let changed = {
                let mut ov = expire_state.overlay.lock().unwrap();
                let expired = ov.expire_stale();
                if !expired {
                    let before = ov.annotations.len();
                    ov.annotations.remove(&id);
                    ov.annotations.len() != before
                } else {
                    true
                }
            };
            if changed {
                sync_overlay(&expire_app, &expire_state);
            }
        });
    }
    list
}

pub fn clear_annotations(app: &AppHandle, state: &Arc<AppState>) {
    {
        let mut ov = state.overlay.lock().unwrap();
        ov.apply(AnnotationOp::Clear { monitor_id: None });
    }
    close_overlay_window(app);
    let _ = app.emit_to("main", "sage:annotations", Vec::<Annotation>::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_hidpi_and_skips_off_primary_bounds() {
        assert_eq!(
            map_bounds_to_primary([150, 300, 300, 150], 1.5, [0, 0], [1920, 1080]),
            Some((100.0, 200.0, 200.0, 100.0))
        );
        assert_eq!(
            map_bounds_to_primary([-1000, 100, 200, 80], 1.0, [0, 0], [1920, 1080]),
            None
        );
        assert_eq!(
            map_bounds_to_primary([1820, 100, 300, 80], 1.0, [0, 0], [1920, 1080]),
            Some((1820.0, 100.0, 100.0, 80.0))
        );
    }
}
