use crate::state::AppState;
use chrono::Utc;
use sage_overlay::SystemToast;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, LogicalPosition, Manager, State, WebviewUrl, WebviewWindowBuilder};

const TOAST_W: f64 = 364.0;
const TOAST_H_PER_ITEM: f64 = 96.0;
const TOAST_GAP: f64 = 10.0;
const TOAST_DURATION_MS: u64 = 10_000;
const MAX_VISIBLE_TOASTS: usize = 3;

fn prune_expired(list: &mut Vec<SystemToast>) {
    let now_ms = Utc::now().timestamp_millis();
    list.retain(|t| t.expires_at_ms > now_ms);
}

fn ensure_toast_window(app: &AppHandle, count: usize) {
    let h = ((count.max(1) as f64) * TOAST_H_PER_ITEM) + ((count.saturating_sub(1) as f64) * TOAST_GAP) + 16.0;
    let (x, y) = if let Ok(Some(mon)) = app.primary_monitor() {
        let scale = mon.scale_factor().max(1.0);
        let sw = mon.size().width as f64 / scale;
        let ox = mon.position().x as f64 / scale;
        let oy = mon.position().y as f64 / scale;
        ((ox + sw - TOAST_W - 18.0).max(8.0), oy + 18.0)
    } else {
        (980.0, 18.0)
    };

    if let Some(win) = app.get_webview_window("system-toast") {
        let _ = win.set_size(tauri::LogicalSize::new(TOAST_W, h));
        let _ = win.set_position(LogicalPosition::new(x, y));
        let _ = win.show();
        return;
    }
    let url = WebviewUrl::App("index.html".into());
    let res = WebviewWindowBuilder::new(app, "system-toast", url)
        .title("Sage Alert")
        .initialization_script("window.__SAGE_VIEW__ = 'system_toast';")
        .inner_size(TOAST_W, h)
        .min_inner_size(TOAST_W, 92.0)
        .always_on_top(true)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .focused(false)
        .position(x, y)
        .build();
    if let Ok(win) = res {
        let _ = win.set_position(LogicalPosition::new(x, y));
    } else if let Err(e) = res {
        tracing::warn!("Could not open system toast window: {e}");
    }
}

fn sync_toast_window(app: &AppHandle, state: &Arc<AppState>, sound: Option<&str>) {
    let list = {
        let mut guard = state.active_toasts.lock().unwrap();
        prune_expired(&mut guard);
        guard.clone()
    };
    if list.is_empty() {
        if let Some(win) = app.get_webview_window("system-toast") {
            let _ = win.close();
        }
        return;
    }
    ensure_toast_window(app, list.len());
    let _ = app.emit_to("system-toast", "sage:toasts", &list);
    if let Some(kind) = sound {
        let _ = app.emit_to("system-toast", "sage:toast-sound", kind);
        // Also nudge main WebView so audio still plays cleanly while system-toast initializes.
        let _ = app.emit_to("main", "sage:chime", kind);
    }
}

/// Pushes a top-right floating alert that stays visible for 10 seconds and plays a notification chime.
pub fn push_toast(
    app: &AppHandle,
    state: &Arc<AppState>,
    severity: &str,
    category: &str,
    title: &str,
    message: &str,
    metric_label: Option<String>,
) {
    let now_ms = Utc::now().timestamp_millis();
    let id = sage_core::new_id("toast");
    let toast = SystemToast {
        id: id.clone(),
        severity: severity.to_string(),
        category: category.to_string(),
        title: title.to_string(),
        message: message.to_string(),
        metric_label,
        created_at_ms: now_ms,
        expires_at_ms: now_ms + TOAST_DURATION_MS as i64,
        duration_ms: TOAST_DURATION_MS,
    };
    {
        let mut guard = state.active_toasts.lock().unwrap();
        prune_expired(&mut guard);
        // Refresh in-place if the same alert category is already visible.
        guard.retain(|t| t.category != category);
        guard.insert(0, toast);
        guard.truncate(MAX_VISIBLE_TOASTS);
    }
    let sound_kind = if severity == "warning" || severity == "error" {
        "alert_warning"
    } else {
        "alert_info"
    };
    // Emit sound once on the main hidden WebView (always warm) to avoid double-chime races.
    let sound = if category == "timer" && !state.settings.lock().unwrap().focus.timer_chime_enabled {
        None
    } else if app.get_webview_window("main").is_some() {
        let _ = app.emit_to("main", "sage:chime", sound_kind);
        None
    } else {
        Some(sound_kind)
    };
    sync_toast_window(app, state, sound);

    let expire_app = app.clone();
    let expire_state = Arc::clone(state);
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(TOAST_DURATION_MS + 150)).await;
        {
            let mut guard = expire_state.active_toasts.lock().unwrap();
            guard.retain(|t| t.id != id);
            prune_expired(&mut guard);
        }
        sync_toast_window(&expire_app, &expire_state, None);
    });
}

#[tauri::command]
pub fn get_system_toasts(state: State<'_, Arc<AppState>>) -> Vec<SystemToast> {
    let mut guard = state.active_toasts.lock().unwrap();
    prune_expired(&mut guard);
    guard.clone()
}

#[tauri::command]
pub fn dismiss_system_toast(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) {
    {
        let mut guard = state.active_toasts.lock().unwrap();
        guard.retain(|t| t.id != id);
        prune_expired(&mut guard);
    }
    sync_toast_window(&app, state.inner(), None);
}
