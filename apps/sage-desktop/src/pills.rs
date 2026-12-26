use crate::state::AppState;
use sage_focus::{EyeCarePhase, TimerState};
use std::collections::HashSet;
use std::sync::Arc;
use tauri::{AppHandle, LogicalPosition, Manager, WebviewUrl, WebviewWindowBuilder};

const COMPACT_W: f64 = 368.0;
const COMPACT_H: f64 = 52.0;
const PILL_W: f64 = 248.0;
const PILL_H: f64 = 46.0;
const PILL_GAP: f64 = 8.0;

/// Creates or reveals the ultra-compact floating glass control bar without query strings
/// in `WebviewUrl::App` (which breaks embedded asset lookup on Windows WebView2).
pub fn open_compact_window(app: &AppHandle, steal_focus: bool) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("compact") {
        let _ = win.show();
        let _ = win.unminimize();
        if steal_focus {
            let _ = win.set_focus();
        }
        return Ok(());
    }
    let url = WebviewUrl::App("index.html".into());
    let mut builder = WebviewWindowBuilder::new(app, "compact", url)
        .title("Sage Control")
        .initialization_script("window.__SAGE_VIEW__ = 'compact';")
        .inner_size(COMPACT_W, COMPACT_H)
        .min_inner_size(280.0, 46.0)
        .always_on_top(true)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .focused(steal_focus);

    if let Ok(Some(mon)) = app.primary_monitor() {
        let scale = mon.scale_factor().max(1.0);
        let sw = mon.size().width as f64 / scale;
        let ox = mon.position().x as f64 / scale;
        let oy = mon.position().y as f64 / scale;
        let x = ox + ((sw - COMPACT_W) / 2.0).max(8.0);
        let y = oy + 16.0;
        builder = builder.position(x, y);
    } else {
        builder = builder.center();
    }

    builder.build().map_err(|e| e.to_string())?;
    Ok(())
}

/// Spawns floating pill synchronization off the caller thread so synchronous Tauri commands
/// and tray callbacks never block WebView2 window creation on Windows.
pub fn sync_timer_pills_async(app: AppHandle, state: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        sync_timer_pills(&app, &state);
    });
}

/// Opens, positions, or closes borderless floating timer pills (`timer-<id>` / `timer-eyecare`)
/// to match active timer states and user hide/show preferences.
pub fn sync_timer_pills(app: &AppHandle, state: &Arc<AppState>) {
    let snap = state.focus.lock().expect("focus lock").snapshot();
    let in_blackout = snap.eye_care.phase == EyeCarePhase::Blackout;

    // Desired visible pill specs: (window_label, timer_id, title)
    let mut desired: Vec<(String, String, String)> = Vec::new();
    if !snap.pills_hidden && !in_blackout {
        if snap.eye_care.enabled && !snap.eye_care.pill_hidden {
            desired.push((
                "timer-eyecare".to_string(),
                "eyecare".to_string(),
                "20-20-20 Eye Care".to_string(),
            ));
        }
        for t in &snap.timers {
            let show_state = matches!(
                t.state,
                TimerState::Running | TimerState::Paused | TimerState::Completed
            );
            if show_state && !t.hidden {
                desired.push((
                    format!("timer-{}", t.id),
                    t.id.clone(),
                    t.label.clone(),
                ));
            }
        }
    }

    let wanted_labels: HashSet<&str> = desired.iter().map(|(lbl, _, _)| lbl.as_str()).collect();

    // Close pills for stopped, hidden, or globally hidden timers.
    let existing_labels: Vec<String> = app
        .webview_windows()
        .keys()
        .filter(|lbl| lbl.starts_with("timer-"))
        .cloned()
        .collect();
    for lbl in existing_labels {
        if !wanted_labels.contains(lbl.as_str()) {
            if let Some(win) = app.get_webview_window(&lbl) {
                let _ = win.close();
            }
        }
    }

    let (base_x, base_y) = if let Ok(Some(mon)) = app.primary_monitor() {
        let scale = mon.scale_factor().max(1.0);
        let sw = mon.size().width as f64 / scale;
        let ox = mon.position().x as f64 / scale;
        let oy = mon.position().y as f64 / scale;
        ((ox + sw - PILL_W - 18.0).max(8.0), oy + 18.0)
    } else {
        (1000.0, 18.0)
    };

    for (idx, (label, timer_id, title)) in desired.iter().enumerate() {
        if let Some(win) = app.get_webview_window(label) {
            if !win.is_visible().unwrap_or(false) {
                let _ = win.show();
            }
            continue;
        }
        let timer_id_json = serde_json::to_string(timer_id).unwrap_or_else(|_| "\"\"".into());
        let init_script = format!(
            "window.__SAGE_VIEW__ = 'timer_pill'; window.__SAGE_TIMER_ID__ = {timer_id_json};"
        );
        let url = WebviewUrl::App("index.html".into());
        let py = base_y + (idx as f64) * (PILL_H + PILL_GAP);
        let res = WebviewWindowBuilder::new(app, label, url)
            .title(title)
            .initialization_script(&init_script)
            .inner_size(PILL_W, PILL_H)
            .min_inner_size(210.0, 42.0)
            .always_on_top(true)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .focused(false)
            .position(base_x, py)
            .build();
        if let Ok(win) = res {
            let _ = win.set_position(LogicalPosition::new(base_x, py));
        } else if let Err(e) = res {
            tracing::warn!("Could not open timer pill {label}: {e}");
        }
    }
}
