use crate::state::AppState;
use sage_focus::{EyeCarePhase, TimerState};
use std::collections::HashSet;
use std::sync::Arc;
use tauri::{AppHandle, LogicalPosition, Manager, WebviewUrl, WebviewWindowBuilder};

const PILL_W: f64 = 248.0;
const PILL_H: f64 = 46.0;
const PILL_GAP: f64 = 8.0;

fn compact_spec(mode: &str) -> (&'static str, &'static str, &'static str, f64, f64, f64) {
    match mode {
        "dictation" => ("compact-dictation", "dictation", "Sage Dictation", 448.0, 56.0, 74.0),
        "translate" => ("compact-translate", "translate", "Sage Translate", 498.0, 56.0, 136.0),
        _ => ("compact-ai", "ai", "Sage AI", 446.0, 54.0, 16.0),
    }
}

pub fn toggle_compact_bar(app: &AppHandle, mode: &str) {
    let (label, _, _, _, _, _) = compact_spec(mode);
    if let Some(w) = app.get_webview_window(label) {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
            return;
        }
    }
    let app = app.clone();
    let mode = mode.to_string();
    tauri::async_runtime::spawn(async move {
        let _ = open_compact_bar(&app, &mode, false);
    });
}

/// Creates or reveals a section-specific compact floating bar (`ai`, `dictation`, or `translate`)
/// without query strings in `WebviewUrl::App`.
pub fn open_compact_bar(app: &AppHandle, mode: &str, steal_focus: bool) -> Result<(), String> {
    let (label, bar_mode, title, bar_w, bar_h, default_y_off) = compact_spec(mode);
    if let Some(win) = app.get_webview_window(label) {
        let _ = win.show();
        let _ = win.unminimize();
        if steal_focus {
            let _ = win.set_focus();
        }
        return Ok(());
    }
    let url = WebviewUrl::App("index.html".into());
    let init_script = format!(
        "window.__SAGE_VIEW__ = 'compact'; window.__SAGE_BAR_MODE__ = '{bar_mode}';"
    );
    let mut builder = WebviewWindowBuilder::new(app, label, url)
        .title(title)
        .initialization_script(&init_script)
        .inner_size(bar_w, bar_h)
        .min_inner_size(300.0, 46.0)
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
        let any_other_visible = ["compact-ai", "compact-dictation", "compact-translate"]
            .into_iter()
            .filter(|l| *l != label)
            .any(|l| {
                app.get_webview_window(l)
                    .and_then(|w| w.is_visible().ok())
                    .unwrap_or(false)
            });
        let y_off = if any_other_visible { default_y_off } else { 16.0 };
        let x = ox + ((sw - bar_w) / 2.0).max(8.0);
        let y = oy + y_off;
        builder = builder.position(x, y);
    } else {
        builder = builder.center();
    }

    builder.build().map_err(|e| e.to_string())?;
    Ok(())
}

/// Opens or reveals the Sage AI floating bar.
#[allow(dead_code)]
pub fn open_compact_window(app: &AppHandle, steal_focus: bool) -> Result<(), String> {
    open_compact_bar(app, "ai", steal_focus)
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
