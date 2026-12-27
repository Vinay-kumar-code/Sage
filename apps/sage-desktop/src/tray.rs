use crate::live;
use crate::pills::{open_compact_bar, sync_timer_pills_async, toggle_compact_bar};
use crate::state::AppState;
use sage_focus::{EyeCarePhase, TimerKind, TimerState};
use std::sync::Arc;
use tauri::{
    menu::{Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager,
};

pub const TRAY_ID: &str = "sage-tray";

fn format_mm_ss(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Computes a structural signature so we only rebuild the tray menu when items actually change
/// (avoiding flickering/closing an open Windows context menu every second).
pub fn tray_menu_signature(state: &Arc<AppState>) -> String {
    let snap = state.focus.lock().expect("focus lock").snapshot();
    let live_active = state.live.lock().expect("live lock").is_some();
    let muted = state.audio.lock().expect("audio lock").muted;
    let sharing = state.share.lock().expect("share lock").active;
    let tool_mode = state.settings.lock().unwrap().tool_execution_mode;

    let mut sig = format!(
        "l={live_active}|m={muted}|s={sharing}|tm={tool_mode:?}|ph={}|ec={}:{:?}:{}:{}:{}:{}",
        snap.pills_hidden,
        snap.eye_care.enabled,
        snap.eye_care.phase,
        snap.eye_care.pill_hidden,
        snap.eye_care.blank_screen,
        snap.eye_care.strict_mode,
        snap.eye_care.allow_media_pause
    );
    sig.push_str(&format!(
        "|dict={}|pause={}",
        state.dictation.lock().unwrap().is_some(),
        snap.eye_care.paused
    ));
    for t in &snap.timers {
        if matches!(t.state, TimerState::Running | TimerState::Paused | TimerState::Completed) {
            sig.push_str(&format!("|{}:{:?}:{}:{}", t.id, t.state, t.hidden, t.label));
        }
    }
    sig
}

fn build_tray_menu(app: &AppHandle, state: &Arc<AppState>) -> tauri::Result<Menu<tauri::Wry>> {
    let snap = state.focus.lock().expect("focus lock").snapshot();
    let live_active = state.live.lock().expect("live lock").is_some();
    let muted = state.audio.lock().expect("audio lock").muted;
    let sharing = state.share.lock().expect("share lock").active;

    let settings_snapshot = state.settings.lock().unwrap().clone();
    let sc = settings_snapshot.shortcuts;
    let tool_mode = settings_snapshot.tool_execution_mode;
    let show_item = MenuItemBuilder::with_id("show", "Open Sage (History & Tool Calls)").build(app)?;
    let ai_bar_item =
        MenuItemBuilder::with_id("bar_ai", format!("Show / Hide AI Bar ({})", sc.summon))
            .build(app)?;
    let dict_bar_item =
        MenuItemBuilder::with_id("bar_dictation", format!("Show / Hide Dictation Bar ({})", sc.dictation_bar))
            .build(app)?;
    let trans_bar_item =
        MenuItemBuilder::with_id("bar_translate", format!("Show / Hide Translate Bar ({})", sc.translate_bar))
            .build(app)?;
    let tool_mode_item = MenuItemBuilder::with_id(
        "toggle_tool_mode",
        if tool_mode == sage_core::ToolExecutionMode::Turbo {
            "Tool Mode: TURBO (Switch to Normal)"
        } else {
            "Tool Mode: Normal (Switch to Turbo)"
        },
    )
    .build(app)?;
    let dictating = state.dictation.lock().unwrap().is_some();
    let dictate_item = MenuItemBuilder::with_id(
        "dictation",
        format!(
            "{} Dictation ({})",
            if dictating { "Finish" } else { "Start" },
            sc.dictation
        ),
    )
    .enabled(!live_active)
    .build(app)?;
    let translate_item = MenuItemBuilder::with_id(
        "translate",
        format!(
            "{} Translate ({})",
            if dictating { "Finish" } else { "Start" },
            sc.translate_dictation
        ),
    )
    .enabled(!live_active)
    .build(app)?;
    let screenshot_item = MenuItemBuilder::with_id("screenshot", "Take Screenshot").build(app)?;
    let vision_item = MenuItemBuilder::with_id(
        "vision",
        if sharing {
            "Stop Full-Screen Share"
        } else {
            "Start Full-Screen Share"
        },
    )
    .enabled(!dictating)
    .build(app)?;
    let voice_label = format!(
        "{} Voice ({})",
        if live_active { "End" } else { "Start" },
        sc.voice_toggle
    );
    let voice_item = MenuItemBuilder::with_id("voice_toggle", voice_label)
        .enabled(!dictating)
        .build(app)?;
    let mute_label = if muted { "Unmute Mic" } else { "Mute Mic" };
    let mute_item = MenuItemBuilder::with_id("mute", mute_label).build(app)?;

    // --- Timers submenu ---
    let active_timers: Vec<_> = snap
        .timers
        .iter()
        .filter(|t| matches!(t.state, TimerState::Running | TimerState::Paused | TimerState::Completed))
        .cloned()
        .collect();
    let running_count = active_timers
        .iter()
        .filter(|t| t.state == TimerState::Running)
        .count()
        + usize::from(snap.eye_care.enabled && !snap.eye_care.paused);

    let status_text = format!(
        "{running_count} running · Pills {}",
        if snap.pills_hidden { "hidden" } else { "visible" }
    );
    let status_item = MenuItemBuilder::with_id("tmr_status", status_text)
        .enabled(false)
        .build(app)?;

    let start_1 = MenuItemBuilder::with_id("start_tmr_60", "1 minute").build(app)?;
    let start_5 = MenuItemBuilder::with_id("start_tmr_300", "5 minutes").build(app)?;
    let start_10 = MenuItemBuilder::with_id("start_tmr_600", "10 minutes").build(app)?;
    let start_15 = MenuItemBuilder::with_id("start_tmr_900", "15 minutes").build(app)?;
    let start_25 = MenuItemBuilder::with_id("start_tmr_1500", "25 minutes").build(app)?;
    let start_45 = MenuItemBuilder::with_id("start_tmr_2700", "45 minutes").build(app)?;
    let start_60 = MenuItemBuilder::with_id("start_tmr_3600", "60 minutes").build(app)?;
    let start_timer_sub = SubmenuBuilder::new(app, "Start Normal Timer")
        .items(&[
            &start_1, &start_5, &start_10, &start_15, &start_25, &start_45, &start_60,
        ])
        .build()?;

    let start_sw = MenuItemBuilder::with_id("start_sw", "Start Stopwatch").build(app)?;

    let pom_25 = MenuItemBuilder::with_id("start_pom_25_5", "25 / 5 min (4 cycles)").build(app)?;
    let pom_50 = MenuItemBuilder::with_id("start_pom_50_10", "50 / 10 min (2 cycles)").build(app)?;
    let pom_15 = MenuItemBuilder::with_id("start_pom_15_3", "15 / 3 min (4 cycles)").build(app)?;
    let start_pom_sub = SubmenuBuilder::new(app, "Start Pomodoro")
        .items(&[&pom_25, &pom_50, &pom_15])
        .build()?;

    let in_blackout = snap.eye_care.phase == EyeCarePhase::Blackout;
    let ec_toggle_label = if snap.eye_care.enabled {
        "Disable future 20-20-20 breaks"
    } else {
        "Enable 20-20-20 Eye Care"
    };
    let ec_toggle = MenuItemBuilder::with_id("ec_toggle", ec_toggle_label)
        .enabled(!in_blackout)
        .build(app)?;
    let ec_reset = MenuItemBuilder::with_id("ec_reset", "Restart 20-min countdown")
        .enabled(snap.eye_care.enabled && !in_blackout)
        .build(app)?;
    let ec_pill = MenuItemBuilder::with_id(
        "ec_pill_toggle",
        if snap.eye_care.pill_hidden {
            "Show 20-20-20 pill"
        } else {
            "Hide 20-20-20 pill"
        },
    )
    .enabled(snap.eye_care.enabled)
    .build(app)?;
    let ec_pause = MenuItemBuilder::with_id(
        "ec_pause",
        if snap.eye_care.paused {
            "Resume"
        } else {
            "Pause"
        },
    )
    .enabled(snap.eye_care.enabled && !in_blackout)
    .build(app)?;
    let ec_skip = MenuItemBuilder::with_id(
        "ec_skip",
        if snap.eye_care.phase == EyeCarePhase::Preparing {
            if snap.eye_care.strict_mode {
                "Strict break starting soon"
            } else {
                "Skip next rest"
            }
        } else {
            "Rest now"
        },
    )
    .enabled(
        snap.eye_care.enabled
            && !snap.eye_care.paused
            && !in_blackout
            && !(snap.eye_care.phase == EyeCarePhase::Preparing && snap.eye_care.strict_mode),
    )
    .build(app)?;
    let ec_sub = SubmenuBuilder::new(app, "20-20-20 Eye Care")
        .items(&[&ec_toggle, &ec_pause, &ec_skip, &ec_reset, &ec_pill])
        .build()?;

    let mut timers_builder = SubmenuBuilder::new(app, "Timers")
        .item(&status_item)
        .separator()
        .item(&start_timer_sub)
        .item(&start_sw)
        .item(&start_pom_sub)
        .item(&ec_sub);

    if !active_timers.is_empty() {
        timers_builder = timers_builder.separator();
        for t in active_timers.iter().take(6) {
            let state_tag = match t.state {
                TimerState::Running => "Running",
                TimerState::Paused => "Paused",
                TimerState::Completed => "Done",
                TimerState::Stopped => "Stopped",
            };
            let title = format!("{} ({state_tag})", t.label);
            let mut item_sub = SubmenuBuilder::new(app, title);
            if t.state == TimerState::Running {
                let it = MenuItemBuilder::with_id(format!("tmr:pause:{}", t.id), "Pause").build(app)?;
                item_sub = item_sub.item(&it);
            } else if t.state == TimerState::Paused {
                let it = MenuItemBuilder::with_id(format!("tmr:resume:{}", t.id), "Resume").build(app)?;
                item_sub = item_sub.item(&it);
            }
            match t.kind {
                TimerKind::Stopwatch => {
                    let it = MenuItemBuilder::with_id(format!("tmr:lap:{}", t.id), "Lap").build(app)?;
                    item_sub = item_sub.item(&it);
                }
                TimerKind::Pomodoro => {
                    let it = MenuItemBuilder::with_id(format!("tmr:skip_phase:{}", t.id), "Skip phase").build(app)?;
                    item_sub = item_sub.item(&it);
                }
                TimerKind::Countdown | TimerKind::Reminder => {
                    let it = MenuItemBuilder::with_id(format!("tmr:add_minute:{}", t.id), "+1 min").build(app)?;
                    item_sub = item_sub.item(&it);
                }
            }
            let reset_it = MenuItemBuilder::with_id(format!("tmr:reset:{}", t.id), "Reset").build(app)?;
            let pill_it = MenuItemBuilder::with_id(
                format!("tmr:{}:{}", if t.hidden { "show" } else { "hide" }, t.id),
                if t.hidden { "Show pill" } else { "Hide pill" },
            )
            .build(app)?;
            let stop_it = MenuItemBuilder::with_id(format!("tmr:stop:{}", t.id), "Stop").build(app)?;
            let built_sub = item_sub
                .item(&reset_it)
                .item(&pill_it)
                .item(&stop_it)
                .build()?;
            timers_builder = timers_builder.item(&built_sub);
        }
    }

    let toggle_pills = MenuItemBuilder::with_id(
        "pills_toggle",
        if snap.pills_hidden {
            "Show All Timer Pills"
        } else {
            "Hide All Timer Pills"
        },
    )
    .build(app)?;
    let pause_all = MenuItemBuilder::with_id("pause_all_timers", "Pause All Timers").build(app)?;
    let resume_all = MenuItemBuilder::with_id("resume_all_timers", "Resume All Timers").build(app)?;
    let stop_all = MenuItemBuilder::with_id("stop_all_timers", "Stop All Timers").build(app)?;
    let open_timers = MenuItemBuilder::with_id("timers", "Open Timers View").build(app)?;

    let timers_submenu = timers_builder
        .separator()
        .item(&toggle_pills)
        .item(&pause_all)
        .item(&resume_all)
        .item(&stop_all)
        .separator()
        .item(&open_timers)
        .build()?;

    let root = MenuBuilder::new(app)
        .item(&ai_bar_item)
        .item(&dict_bar_item)
        .item(&trans_bar_item)
        .separator()
        .item(&voice_item)
        .item(&dictate_item)
        .item(&translate_item)
        .item(&vision_item)
        .item(&screenshot_item)
        .item(&mute_item)
        .separator()
        .item(&tool_mode_item)
        .separator()
        .item(&timers_submenu)
        .separator();

    let stop_ctrl = MenuItemBuilder::with_id("stop_control", "Stop Control (Emergency Stop)").build(app)?;
    let widgets_item = MenuItemBuilder::with_id("widgets", "Widgets").build(app)?;
    let unlock_item = MenuItemBuilder::with_id("unlock_panels", "Unlock Panels").build(app)?;
    let connections_item = MenuItemBuilder::with_id("connections", "Connections & MCP").build(app)?;
    let settings_item = MenuItemBuilder::with_id("settings", "Settings").build(app)?;
    let quit_item = MenuItemBuilder::with_id("quit", "Quit Sage").build(app)?;

    root.item(&stop_ctrl)
        .item(&show_item)
        .item(&widgets_item)
        .item(&unlock_item)
        .item(&connections_item)
        .item(&settings_item)
        .separator()
        .item(&quit_item)
        .build()
}

pub fn setup_tray(app: &tauri::App, state: &Arc<AppState>) -> tauri::Result<()> {
    let handle = app.handle();
    let menu = build_tray_menu(handle, state)?;

    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("Sage · Voice, dictation and timers")
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                let state = app.state::<Arc<AppState>>();
                if state.is_eye_care_blackout() {
                    return;
                }
                if let Some(win) = app.get_webview_window("main") {
                    if win.is_visible().unwrap_or(false) {
                        let _ = win.hide();
                    } else {
                        let _ = win.show();
                        let _ = win.unminimize();
                        let _ = win.set_focus();
                    }
                }
            }
        })
        .on_menu_event(|app, event| {
            handle_tray_menu_event(app, event.id().as_ref());
        });

    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    let _ = tray.build(app)?;
    Ok(())
}

pub fn refresh_tray_menu(app: &AppHandle, state: &Arc<AppState>) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(menu) = build_tray_menu(app, state) {
            let _ = tray.set_menu(Some(menu));
        }
    }
}

pub fn update_tray_tooltip(app: &AppHandle, state: &Arc<AppState>) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let snap = state.focus.lock().expect("focus lock").snapshot();
    let live_active = state.live.lock().expect("live lock").is_some();
    let mut parts: Vec<String> = vec![if live_active {
        "Sage (Live)".to_string()
    } else {
        "Sage".to_string()
    }];
    if state.dictation.lock().unwrap().is_some() {
        parts.push("Dictation".into());
    }
    if state.share.lock().unwrap().active {
        parts.push("Screen shared".into());
    }
    if snap.eye_care.paused {
        parts.push("Eye care paused".into());
    }
    if let Some(t) = snap.timers.iter().find(|t| t.state == TimerState::Running) {
        let secs = if t.kind == TimerKind::Stopwatch {
            t.elapsed_secs
        } else {
            t.remaining_secs
        };
        parts.push(format!("{}: {}", t.label, format_mm_ss(secs)));
    }
    if snap.eye_care.enabled {
        let rem = snap
            .eye_care
            .interval_secs
            .saturating_sub(snap.eye_care.active_elapsed_secs);
        parts.push(format!("20-20-20: {}", format_mm_ss(rem)));
    }
    let _ = tray.set_tooltip(Some(parts.join(" · ")));
}

pub fn toggle_bar(app: &AppHandle, mode: &str) {
    toggle_compact_bar(app, mode);
}

pub fn toggle_native_vision(app: &AppHandle, state: &Arc<AppState>, action: &str) {
    let is_sharing = state.share.lock().unwrap().active;
    let should_stop = action == "stop" || (action == "toggle" && is_sharing);
    if should_stop {
        crate::vision::stop_native_screen_share(state);
        {
            let mut share = state.share.lock().unwrap();
            let mut q = state.frame_queue.lock().unwrap();
            share.stop("user_stopped", &mut q);
        }
        refresh_tray_menu(app, state);
        let _ = app.emit("sage:state-changed", ());
        return;
    }
    let app = app.clone();
    let state = Arc::clone(state);
    tauri::async_runtime::spawn(async move {
        if state.live.lock().unwrap().is_none() {
            let s = state.settings.lock().unwrap().clone();
            let sid = state.active_session_id.lock().unwrap().clone();
            if let Err(e) = live::start_live_session(
                app.clone(),
                Arc::clone(&state),
                Some(sid),
                s.active_workspace,
                false,
                vec![],
            )
            .await
            {
                crate::notifications::push_toast(
                    &app,
                    &state,
                    "error",
                    "screen_share",
                    "Screen Share",
                    &e,
                    None,
                );
                return;
            }
            let _ = open_compact_bar(&app, "ai", false);
        }
        if let Err(e) = crate::vision::start_native_screen_share(&app, &state, false).await {
            crate::notifications::push_toast(
                &app,
                &state,
                "error",
                "screen_share",
                "Screen Share",
                &e,
                None,
            );
        }
    });
}

pub fn dictate(app: &AppHandle, state: &Arc<AppState>) {
    if let Err(message) = crate::dictation::toggle_mode(app, state, Some(false)) {
        crate::notifications::push_toast(
            app,
            state,
            "error",
            "dictation",
            "Sage Dictation",
            &message,
            None,
        );
        let _ = app.emit_to("main", "sage:notice", message);
    }
}

pub fn translate(app: &AppHandle, state: &Arc<AppState>) {
    if let Err(message) = crate::dictation::toggle_mode(app, state, Some(true)) {
        crate::notifications::push_toast(
            app,
            state,
            "error",
            "translate",
            "Sage Translate",
            &message,
            None,
        );
        let _ = app.emit_to("main", "sage:notice", message);
    }
}

pub fn trigger_voice_toggle(app: &AppHandle, state: &Arc<AppState>) {
    if state.is_eye_care_blackout() {
        return;
    }
    let is_live = state.live.lock().expect("live lock").is_some();
    if is_live {
        live::stop_live_session(app, state);
        let _ = app.emit("sage:toggle-live", "stop");
    } else {
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            let _ = open_compact_bar(&handle, "ai", false);
        });
        let _ = app.emit("sage:toggle-live", "start");
    }
    refresh_tray_menu(app, state);
}

fn handle_tray_menu_event(app: &AppHandle, id: &str) {
    let state = app.state::<Arc<AppState>>().inner().clone();
    if state.is_eye_care_blackout() && id != "quit" {
        return;
    }

    if let Some(rest) = id.strip_prefix("start_tmr_") {
        if let Ok(secs) = rest.parse::<u64>() {
            let mins = secs / 60;
            let label = format!("{mins}-minute timer");
            let rid = sage_core::new_id("req");
            let _ = state
                .focus
                .lock()
                .expect("focus lock")
                .start_countdown(&rid, &label, secs, TimerKind::Countdown);
            let _ = app.emit("sage:state-changed", ());
            sync_timer_pills_async(app.clone(), Arc::clone(&state));
            refresh_tray_menu(app, &state);
        }
        return;
    }

    if let Some(rest) = id.strip_prefix("tmr:") {
        let mut parts = rest.splitn(2, ':');
        if let (Some(action), Some(tmr_id)) = (parts.next(), parts.next()) {
            let _ = state.focus.lock().expect("focus lock").manage_timer(tmr_id, action);
            let _ = app.emit("sage:state-changed", ());
            sync_timer_pills_async(app.clone(), Arc::clone(&state));
            refresh_tray_menu(app, &state);
        }
        return;
    }

    match id {
        "show" => {
            let _ = app.emit_to("main", "sage:navigate", "chat");
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.show();
                let _ = win.unminimize();
                let _ = win.set_focus();
            }
        }
        "bar_ai" => toggle_bar(app, "ai"),
        "bar_dictation" => toggle_bar(app, "dictation"),
        "bar_translate" => toggle_bar(app, "translate"),
        "toggle_tool_mode" => {
            let next = {
                let mut s = state.settings.lock().unwrap();
                let target = if s.tool_execution_mode == sage_core::ToolExecutionMode::Turbo {
                    sage_core::ToolExecutionMode::Normal
                } else {
                    sage_core::ToolExecutionMode::Turbo
                };
                s.tool_execution_mode = target;
                let _ = state.store.save_settings(&s);
                target
            };
            state.policy.lock().unwrap().execution_mode = next;
            let (sev, label) = if next == sage_core::ToolExecutionMode::Turbo {
                ("warning", "TURBO mode active: tool calls run immediately without prompts.")
            } else {
                ("info", "Normal mode active: sensitive tool calls ask for consent.")
            };
            crate::notifications::push_toast(
                app,
                &state,
                sev,
                "tool_mode",
                "Tool Mode",
                label,
                Some(if next == sage_core::ToolExecutionMode::Turbo { "TURBO".into() } else { "NORMAL".into() }),
            );
            let _ = app.emit("sage:state-changed", ());
            refresh_tray_menu(app, &state);
        }
        "dictation" => dictate(app, &state),
        "translate" => translate(app, &state),
        "screenshot" => {
            let dir = crate::tools::resolved_output_dir(&state).join("Screenshots");
            match sage_windows::capture_primary_screen_png(&dir, None) {
                Ok(v) => {
                    crate::notifications::push_toast(
                        app,
                        &state,
                        "info",
                        "screenshot",
                        "Screenshot Saved",
                        v["path"].as_str().unwrap_or("Saved to Screenshots"),
                        None,
                    );
                }
                Err(e) => {
                    crate::notifications::push_toast(
                        app,
                        &state,
                        "error",
                        "screenshot",
                        "Screenshot Failed",
                        &e,
                        None,
                    );
                }
            }
        }
        "vision" => toggle_native_vision(app, &state, "toggle"),
        "ec_pause" | "ec_skip" => {
            let mut f = state.focus.lock().unwrap();
            let action = if id == "ec_skip" {
                "skip"
            } else if f.eye_care.paused {
                "resume"
            } else {
                "pause"
            };
            let _ = f.control_eye_care(action);
            drop(f);
            refresh_tray_menu(app, &state);
        }
        "voice_toggle" => {
            trigger_voice_toggle(app, &state);
        }
        "mute" => {
            let next_muted = {
                let mut audio = state.audio.lock().expect("audio lock");
                let m = !audio.muted;
                audio.set_muted(m);
                m
            };
            {
                let mut settings = state.settings.lock().unwrap();
                settings.voice.muted = next_muted;
                let _ = state.store.save_settings(&settings);
            }
            if next_muted {
                state.cancel_dictation();
                if let Some(handle) = state.live.lock().expect("live lock").clone() {
                    let _ = handle.tx.try_send(live::LiveOutgoing::AudioStreamEnd);
                }
            }
            let _ = app.emit("sage:state-changed", ());
            refresh_tray_menu(app, &state);
        }
        "start_sw" => {
            let rid = sage_core::new_id("req");
            let _ = state.focus.lock().expect("focus lock").start_stopwatch(&rid, "Stopwatch");
            let _ = app.emit("sage:state-changed", ());
            sync_timer_pills_async(app.clone(), Arc::clone(&state));
            refresh_tray_menu(app, &state);
        }
        "start_pom_25_5" | "start_pom_50_10" | "start_pom_15_3" => {
            let (f, b, c) = match id {
                "start_pom_50_10" => (50, 10, 2),
                "start_pom_15_3" => (15, 3, 4),
                _ => (25, 5, 4),
            };
            let rid = sage_core::new_id("req");
            let _ = state.focus.lock().expect("focus lock").start_pomodoro(&rid, f, b, c);
            let _ = app.emit("sage:state-changed", ());
            sync_timer_pills_async(app.clone(), Arc::clone(&state));
            refresh_tray_menu(app, &state);
        }
        "ec_toggle" => {
            let next = {
                let mut focus = state.focus.lock().expect("focus lock");
                let target = !focus.eye_care.enabled;
                if focus.set_eye_care_enabled(target).is_ok() {
                    Some(target)
                } else {
                    None
                }
            };
            if let Some(enabled) = next {
                let mut settings = state.settings.lock().expect("settings lock");
                settings.focus.strict_eye_care_enabled = enabled;
                let _ = state.store.save_settings(&settings);
            }
            let _ = app.emit("sage:state-changed", ());
            sync_timer_pills_async(app.clone(), Arc::clone(&state));
            refresh_tray_menu(app, &state);
        }
        "ec_reset" => {
            let _ = state.focus.lock().expect("focus lock").reset_eye_care();
            let _ = app.emit("sage:state-changed", ());
            refresh_tray_menu(app, &state);
        }
        "ec_pill_toggle" => {
            let mut focus = state.focus.lock().expect("focus lock");
            let next = !focus.eye_care.pill_hidden;
            focus.set_eye_care_pill_hidden(next);
            drop(focus);
            let _ = app.emit("sage:state-changed", ());
            sync_timer_pills_async(app.clone(), Arc::clone(&state));
            refresh_tray_menu(app, &state);
        }
        "pills_toggle" => {
            let next = {
                let mut focus = state.focus.lock().expect("focus lock");
                let h = !focus.pills_hidden;
                focus.set_pills_hidden(h);
                h
            };
            let mut settings = state.settings.lock().expect("settings lock");
            settings.focus.timer_pills_hidden = next;
            let _ = state.store.save_settings(&settings);
            drop(settings);
            let _ = app.emit("sage:state-changed", ());
            sync_timer_pills_async(app.clone(), Arc::clone(&state));
            refresh_tray_menu(app, &state);
        }
        "pause_all_timers" => {
            let _ = state.focus.lock().expect("focus lock").pause_all_timers();
            let _ = app.emit("sage:state-changed", ());
            refresh_tray_menu(app, &state);
        }
        "resume_all_timers" => {
            let _ = state.focus.lock().expect("focus lock").resume_all_timers();
            let _ = app.emit("sage:state-changed", ());
            refresh_tray_menu(app, &state);
        }
        "stop_all_timers" => {
            let _ = state.focus.lock().expect("focus lock").stop_all_timers();
            let _ = app.emit("sage:state-changed", ());
            sync_timer_pills_async(app.clone(), Arc::clone(&state));
            refresh_tray_menu(app, &state);
        }
        "stop_control" => {
            let _ = state.emergency_stop_all();
            let _ = app.emit("sage:state-changed", ());
            refresh_tray_menu(app, &state);
        }
        "stop_sharing" => {
            let mut share = state.share.lock().expect("share lock");
            let mut q = state.frame_queue.lock().expect("q lock");
            share.stop("tray", &mut q);
            drop(q);
            drop(share);
            let _ = app.emit("sage:state-changed", ());
            refresh_tray_menu(app, &state);
        }
        "timers" | "widgets" | "connections" | "settings" => {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.show();
                let _ = win.unminimize();
                let _ = win.set_focus();
                let _ = app.emit("sage:navigate", id);
            }
        }
        "unlock_panels" => {
            if let Ok(widgets) = state.store.list_widgets() {
                for mut w in widgets {
                    w.window.click_through = false;
                    w.window.locked = false;
                    let _ = state.store.save_widget(&w);
                    if let Some(win) = app.get_webview_window(&format!("widget-{}", w.id)) {
                        let _ = win.set_ignore_cursor_events(false);
                    }
                }
            }
            let _ = app.emit("sage:widgets-changed", ());
            let _ = app.emit("sage:state-changed", ());
        }
        "quit" => {
            state.emergency_stop_all();
            for token in state.hermes_monitors.lock().unwrap().values() {
                token.cancel();
            }
            state.blackout.lock().unwrap().release();
            app.exit(0);
        }
        _ => {}
    }
}
