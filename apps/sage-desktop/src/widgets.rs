//! Keep the read, revision check, write and history change under one lock.
//! Release it before making any native window calls.
use crate::state::AppState;
use chrono::Utc;
use sage_core::derive_palette;
use sage_widgets::{
    build_isolated_srcdoc, clamp_bounds_to_work_areas, prepare_save, toggle_checklist_item,
    update_checklist_item, update_text_block, MonitorWorkArea, NamedLayout, UpdateOutcome,
    WidgetRecord, WidgetWindow,
};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

fn current(state: &AppState, id: &str) -> Result<WidgetRecord, String> {
    state
        .store
        .get_widget(id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Widget no longer exists.".into())
}

fn configure(win: &WebviewWindow, prefs: &WidgetWindow) -> tauri::Result<()> {
    win.set_ignore_cursor_events(prefs.click_through)?;
    win.set_always_on_top(prefs.always_on_top)?;
    win.set_resizable(!prefs.locked)
}

fn sync_window(app: &AppHandle, widget: &WidgetRecord) -> Result<(), String> {
    let _ = app.emit("sage:widgets-changed", ());
    if let Some(win) = app.get_webview_window(&format!("widget-{}", widget.id)) {
        configure(&win, &widget.window)
            .map_err(|e| format!("Saved, but could not update the floating window: {e}"))?;
    }
    Ok(())
}

fn save(state: &AppState, widget: WidgetRecord) -> Result<WidgetRecord, String> {
    let mut history = state.widget_history.lock().unwrap();
    let prev = state
        .store
        .get_widget(&widget.id)
        .map_err(|e| e.to_string())?;
    let next = prepare_save(widget, prev.as_ref())?;
    state.store.save_widget(&next).map_err(|e| e.to_string())?;
    if let Some(w) = &prev {
        history.record_before_edit(w);
    }
    Ok(next)
}

fn edit(
    app: &AppHandle,
    state: &AppState,
    id: &str,
    change: impl FnOnce(&WidgetRecord) -> UpdateOutcome,
) -> Result<UpdateOutcome, String> {
    let mut history = state.widget_history.lock().unwrap();
    let old = current(state, id)?;
    let outcome = change(&old);
    if outcome.applied {
        state
            .store
            .save_widget(&outcome.widget)
            .map_err(|e| e.to_string())?;
        history.record_before_edit(&old);
        drop(history);
        let _ = app.emit("sage:widgets-changed", ());
    }
    Ok(outcome)
}

// Floating windows do not need chat sessions, key status, tool catalogs or other panels.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetSnapshot {
    widget: WidgetRecord,
    focus: sage_focus::FocusSnapshot,
    palette: sage_core::ThemePalette,
    reduced_motion: bool,
}

#[tauri::command]
pub fn get_widget_snapshot(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<WidgetSnapshot, String> {
    let widget = current(&state, &id)?;
    let appearance = state.settings.lock().unwrap().appearance.clone();
    let version = *state.theme_version.lock().unwrap();
    let focus = state.focus.lock().unwrap().snapshot();
    Ok(WidgetSnapshot {
        widget,
        focus,
        palette: derive_palette(&appearance.accent_color, appearance.theme_mode, version),
        reduced_motion: appearance.reduced_motion,
    })
}

#[tauri::command]
pub async fn widget_load() -> Result<[f32; 2], String> {
    tokio::task::spawn_blocking(|| {
        let (cpu, _, _, ram) = sage_windows::sample_load();
        [cpu, ram]
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_widgets(state: State<'_, Arc<AppState>>) -> Result<Vec<WidgetRecord>, String> {
    state.store.list_widgets().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_widget(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    widget: WidgetRecord,
) -> Result<WidgetRecord, String> {
    let next = save(&state, widget)?;
    sync_window(&app, &next)?;
    Ok(next)
}

#[tauri::command]
pub fn update_widget_task(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    widget_id: String,
    block_id: String,
    item_index: usize,
    new_text: String,
    expected_revision: Option<u32>,
) -> Result<UpdateOutcome, String> {
    edit(&app, &state, &widget_id, |current| {
        update_checklist_item(current, &block_id, item_index, new_text, expected_revision)
    })
}

#[tauri::command]
pub fn toggle_widget_task(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    widget_id: String,
    block_id: String,
    item_index: usize,
    expected_revision: Option<u32>,
) -> Result<UpdateOutcome, String> {
    edit(&app, &state, &widget_id, |current| {
        toggle_checklist_item(current, &block_id, item_index, expected_revision)
    })
}

#[tauri::command]
pub fn update_widget_text(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    widget_id: String,
    block_id: String,
    new_value: String,
    expected_revision: Option<u32>,
) -> Result<UpdateOutcome, String> {
    edit(&app, &state, &widget_id, |current| {
        update_text_block(current, &block_id, new_value, expected_revision)
    })
}

#[tauri::command]
pub fn delete_widget(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), String> {
    let mut history = state.widget_history.lock().unwrap();
    state.store.delete_widget(&id).map_err(|e| e.to_string())?;
    history.forget(&id);
    drop(history);
    if let Some(w) = app.get_webview_window(&format!("widget-{id}")) {
        let _ = w.close();
    }
    let _ = app.emit("sage:widgets-changed", ());
    Ok(())
}

fn restore_edit(
    app: &AppHandle,
    state: &AppState,
    id: &str,
    redo: bool,
) -> Result<Option<WidgetRecord>, String> {
    let mut history = state.widget_history.lock().unwrap();
    let old = current(state, id)?;
    let result = history.restore(&old, redo, |next| {
        state.store.save_widget(next).map_err(|e| e.to_string())
    })?;
    drop(history);
    if let Some(widget) = &result {
        sync_window(app, widget)?;
    }
    Ok(result)
}

#[tauri::command]
pub fn undo_widget(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Option<WidgetRecord>, String> {
    restore_edit(&app, &state, &id, false)
}

#[tauri::command]
pub fn redo_widget(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Option<WidgetRecord>, String> {
    restore_edit(&app, &state, &id, true)
}

#[tauri::command]
pub fn render_widget_srcdoc(
    state: State<'_, Arc<AppState>>,
    html: String,
    css: String,
) -> Result<String, String> {
    let settings = state.settings.lock().expect("settings lock").clone();
    let tv = *state.theme_version.lock().expect("tv lock");
    let palette = derive_palette(
        &settings.appearance.accent_color,
        settings.appearance.theme_mode,
        tv,
    );
    build_isolated_srcdoc(&html, &css, &palette)
}

#[tauri::command]
pub fn unlock_all_panels(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<usize, String> {
    unlock_panels(&app, &state)
}

pub fn unlock_panels(app: &AppHandle, state: &AppState) -> Result<usize, String> {
    let mut count = 0;
    for mut w in state.store.list_widgets().map_err(|e| e.to_string())? {
        if w.window.click_through || w.window.locked {
            w.window.click_through = false;
            w.window.locked = false;
            w = save(state, w)?;
            count += 1;
        }
        // Also repair a native window out of sync with its saved settings.
        if let Some(win) = app.get_webview_window(&format!("widget-{}", w.id)) {
            configure(&win, &w.window).map_err(|e| e.to_string())?;
        }
    }
    let _ = app.emit("sage:widgets-changed", ());
    Ok(count)
}

fn monitor_id(m: &tauri::Monitor) -> String {
    m.name()
        .cloned()
        .unwrap_or_else(|| format!("{},{}", m.position().x, m.position().y))
}

// Store offsets relative to the monitor work area, in device-independent pixels.
// A moved taskbar, disconnected monitor or new DPI must not strand the title bar.
fn snapshot_window(win: &WebviewWindow, mut prefs: WidgetWindow) -> tauri::Result<WidgetWindow> {
    let Some(m) = win.current_monitor()? else {
        return Ok(prefs);
    };
    let origin = m.work_area().position;
    let pos = win.outer_position()?;
    let size = win.inner_size()?;
    let dip = |n: i32| (n as f64 / m.scale_factor()).round() as i32;
    prefs.monitor = monitor_id(&m);
    prefs.bounds_dip = [
        dip(pos.x - origin.x),
        dip(pos.y - origin.y),
        dip(size.width as i32),
        dip(size.height as i32),
    ];
    prefs.visible = true;
    Ok(prefs)
}

fn place(app: &AppHandle, win: &WebviewWindow, prefs: &WidgetWindow) -> tauri::Result<()> {
    let monitor = app
        .available_monitors()?
        .into_iter()
        .find(|m| monitor_id(m) == prefs.monitor)
        .or(app.primary_monitor()?);
    let Some(m) = monitor else {
        return win.center();
    };
    let work = m.work_area();
    let scale = m.scale_factor();
    let safe = clamp_bounds_to_work_areas(
        prefs,
        &[MonitorWorkArea {
            id: monitor_id(&m),
            x: 0,
            y: 0,
            width: (work.size.width as f64 / scale).floor() as i32,
            height: (work.size.height as f64 / scale).floor() as i32,
        }],
    );
    let [x, y, w, h] = safe.bounds_dip;
    let px = |n: i32| (n as f64 * scale).round() as i32;
    win.set_position(tauri::PhysicalPosition::new(
        work.position.x + px(x),
        work.position.y + px(y),
    ))?;
    win.set_size(tauri::PhysicalSize::new(px(w) as u32, px(h) as u32))
}

#[tauri::command]
pub fn save_layout(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    name: String,
) -> Result<NamedLayout, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give this layout a name.".into());
    }
    let mut widgets = Vec::new();
    for w in state.store.list_widgets().map_err(|e| e.to_string())? {
        if let Some(win) = app.get_webview_window(&format!("widget-{}", w.id)) {
            if win.is_minimized().map_err(|e| e.to_string())? {
                return Err("Unminimize floating panels before saving this layout.".into());
            }
            widgets.push((
                w.id,
                snapshot_window(&win, w.window).map_err(|e| e.to_string())?,
            ));
        }
    }
    if widgets.is_empty() {
        return Err("Float a widget before saving the layout.".into());
    }
    let layout = NamedLayout {
        name: name.to_owned(),
        widgets,
        saved_at: Utc::now(),
    };
    state
        .store
        .save_layout(&layout)
        .map_err(|e| e.to_string())?;
    Ok(layout)
}

#[tauri::command]
pub async fn restore_layout(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    name: String,
) -> Result<usize, String> {
    let layout = state
        .store
        .list_layouts()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|l| l.name == name)
        .ok_or("Layout not found.")?;
    let widgets = state.store.list_widgets().map_err(|e| e.to_string())?;
    let mut count = 0;
    for (id, prefs) in layout.widgets {
        if !prefs.visible {
            continue;
        }
        // Never recreate deleted panels, replace their content or close other windows.
        if let Some(mut w) = widgets.iter().find(|w| w.id == id).cloned() {
            w.window = prefs;
            let next = save(&state, w)?;
            let _ = app.emit("sage:widgets-changed", ());
            float(&app, &next, true)
                .map_err(|e| format!("Restored {count} panels. {}: {e}", next.title))?;
            count += 1;
        }
    }
    Ok(count)
}

#[tauri::command]
pub async fn open_widget_window(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    widget: WidgetRecord,
) -> Result<(), String> {
    let w = current(&state, &widget.id)?;
    float(&app, &w, false).map_err(|e| e.to_string())
}

fn float(app: &AppHandle, widget: &WidgetRecord, restore: bool) -> tauri::Result<()> {
    let label = format!("widget-{}", widget.id);
    let prefs = &widget.window;
    let existing = app.get_webview_window(&label);
    let reposition = restore || existing.is_none();
    let win = if let Some(win) = existing {
        win.unminimize()?;
        win
    } else {
        let id = serde_json::json!(widget.id);
        WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
            .title(&widget.title)
            .initialization_script(format!(
                "window.__SAGE_VIEW__ = 'widget'; window.__SAGE_WIDGET_ID__ = {id};"
            ))
            .visible(false)
            .focused(false)
            .inner_size(340., 280.)
            .min_inner_size(220., 130.)
            .always_on_top(prefs.always_on_top)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(!prefs.locked)
            .skip_taskbar(true)
            .build()?
    };
    if reposition {
        place(app, &win, prefs)?;
    }
    configure(&win, prefs)?;
    win.show()?;
    if !prefs.click_through && !restore {
        win.set_focus()?;
    }
    Ok(())
}
