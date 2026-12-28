use crate::state::AppState;
use sage_core::FloatingBarSettings;
use sage_focus::{EyeCarePhase, TimerState};
use std::collections::HashSet;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder};

const PILL_W: f64 = 248.0;
const PILL_H: f64 = 46.0;
const PILL_GAP: f64 = 8.0;

fn compact_label_and_title(mode: &str) -> (&'static str, &'static str, &'static str) {
    match mode {
        "dictation" => ("compact-dictation", "dictation", "Sage Dictation"),
        "translate" => ("compact-translate", "translate", "Sage Translate"),
        _ => ("compact-ai", "ai", "Sage AI"),
    }
}

fn bar_window_size(mode: &str, cfg: &FloatingBarSettings, expanded_feedback: bool) -> (f64, f64) {
    let bw = (cfg.width_px as f64).clamp(156.0, 320.0);
    let bh = (cfg.height_px as f64).clamp(32.0, 56.0);
    let extra_w = if cfg.show_labels { 34.0 } else { 0.0 };
    let base_w = bw + extra_w + 12.0;
    let base_h = bh + 10.0;
    if mode != "ai" && cfg.show_feedback_pill && expanded_feedback {
        let fw = (cfg.feedback_max_width as f64).clamp(220.0, 520.0) + 16.0;
        (base_w.max(fw), base_h + 74.0)
    } else {
        (base_w, base_h)
    }
}

fn bar_position(app: &AppHandle, cfg: &FloatingBarSettings, win_w: f64, win_h: f64) -> (f64, f64) {
    if let Ok(Some(mon)) = app.primary_monitor() {
        let scale = mon.scale_factor().max(1.0);
        let sw = mon.size().width as f64 / scale;
        let sh = mon.size().height as f64 / scale;
        let ox = mon.position().x as f64 / scale;
        let oy = mon.position().y as f64 / scale;
        let margin = if cfg.shape == sage_core::FloatingBarShape::Notch { 0.0 } else { 14.0 };
        match cfg.position.as_str() {
            "bottom_center" => (ox + ((sw - win_w) / 2.0).max(8.0), (oy + sh - win_h - 58.0).max(8.0)),
            "top_right" => ((ox + sw - win_w - 18.0).max(8.0), oy + margin),
            _ => (ox + ((sw - win_w) / 2.0).max(8.0), oy + margin),
        }
    } else {
        (560.0, 14.0)
    }
}

pub fn close_compact_bar(app: &AppHandle, mode: &str) {
    let (label, _, _) = compact_label_and_title(mode);
    if let Some(win) = app.get_webview_window(label) {
        let _ = win.close();
    }
}

/// Resizes and repositions any open compact bar windows to match updated `FloatingBarSettings`,
/// and notifies them via `sage:bar-style`.
pub fn apply_bar_style(app: &AppHandle, state: &Arc<AppState>) {
    let cfg = state.settings.lock().unwrap().floating_bar.clone();
    let dict_phase = state.dictation_status.lock().unwrap().phase.clone();
    let dict_mode = state.dictation_status.lock().unwrap().mode.clone();
    for mode in ["ai", "dictation", "translate"] {
        let (label, _, _) = compact_label_and_title(mode);
        let Some(win) = app.get_webview_window(label) else {
            continue;
        };
        let expanded = mode != "ai"
            && dict_mode == mode
            && matches!(dict_phase.as_str(), "connecting" | "listening" | "processing" | "done");
        let (w, h) = bar_window_size(mode, &cfg, expanded);
        let (x, y) = bar_position(app, &cfg, w, h);
        let _ = win.set_size(LogicalSize::new(w, h));
        let _ = win.set_position(LogicalPosition::new(x, y));
        let _ = app.emit_to(label, "sage:bar-style", &cfg);
    }
}

pub fn toggle_compact_bar(app: &AppHandle, mode: &str) {
    let (label, _, _) = compact_label_and_title(mode);
    if let Some(w) = app.get_webview_window(label) {
        if w.is_visible().unwrap_or(false) {
            let _ = w.close();
            return;
        }
    }
    let app = app.clone();
    let mode = mode.to_string();
    let state = app.state::<Arc<AppState>>().inner().clone();
    tauri::async_runtime::spawn(async move {
        let _ = open_compact_bar(&app, &state, &mode, false);
    });
}

/// Creates or reveals a section-specific compact floating bar (`ai`, `dictation`, or `translate`)
/// without stealing focus from the user's active editor or browser text box.
pub fn open_compact_bar(
    app: &AppHandle,
    state: &Arc<AppState>,
    mode: &str,
    expanded_feedback: bool,
) -> Result<(), String> {
    let (label, bar_mode, title) = compact_label_and_title(mode);
    let cfg = state.settings.lock().unwrap().floating_bar.clone();
    let (bar_w, bar_h) = bar_window_size(bar_mode, &cfg, expanded_feedback);
    let (x, y) = bar_position(app, &cfg, bar_w, bar_h);

    if let Some(win) = app.get_webview_window(label) {
        let _ = win.set_size(LogicalSize::new(bar_w, bar_h));
        let _ = win.set_position(LogicalPosition::new(x, y));
        let _ = win.set_always_on_top(true);
        let _ = win.show();
        let _ = app.emit_to(label, "sage:bar-style", &cfg);
        return Ok(());
    }
    let url = WebviewUrl::App("index.html".into());
    let cfg_json = serde_json::to_string(&cfg).unwrap_or_else(|_| "null".into());
    let init_script = format!(
        "window.__SAGE_VIEW__ = 'compact'; window.__SAGE_BAR_MODE__ = '{bar_mode}'; window.__SAGE_BAR_CONFIG__ = {cfg_json};"
    );
    let win = WebviewWindowBuilder::new(app, label, url)
        .title(title)
        .initialization_script(&init_script)
        .inner_size(bar_w, bar_h)
        .min_inner_size(150.0, 32.0)
        .always_on_top(true)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .focused(false)
        .position(x, y)
        .build()
        .map_err(|e| e.to_string())?;
    #[cfg(windows)]
    if let Ok(hwnd) = win.hwnd() {
        sage_windows::set_window_noactivate(hwnd.0 as isize);
    }
    let _ = win.set_position(LogicalPosition::new(x, y));
    let _ = win.set_size(LogicalSize::new(bar_w, bar_h));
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
