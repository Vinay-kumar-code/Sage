#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod blackout;
mod commands;
mod live;
mod state;

use sage_focus::EyeCarePhase;
use state::AppState;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// Creates or reveals the frameless transparent floating compact bar without putting
/// query strings inside `WebviewUrl::App` (which breaks embedded asset lookup on Windows WebView2).
pub fn open_compact_window(app: &AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("compact") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        return Ok(());
    }
    let url = WebviewUrl::App("index.html".into());
    WebviewWindowBuilder::new(app, "compact", url)
        .title("Sage Control")
        .initialization_script("window.__SAGE_VIEW__ = 'compact';")
        .inner_size(600.0, 76.0)
        .min_inner_size(420.0, 64.0)
        .always_on_top(true)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .center()
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn main() {
    // Load optional local `.env` overrides without failing when absent.
    let _ = dotenvy::dotenv();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("SAGE_LOG")
                .or_else(|_| tracing_subscriber::EnvFilter::try_from_default_env())
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let app_state = Arc::new(AppState::load().expect("Failed to initialize Sage local store"));
    let start_hidden = std::env::args().any(|a| a == "--hidden");

    tauri::Builder::default()
        // 1. Single instance MUST be registered first per Tauri v2 docs.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.show();
                let _ = win.unminimize();
                let _ = win.set_focus();
            }
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let state = app.state::<Arc<AppState>>();
                    let sc = state.settings.lock().expect("settings lock").shortcuts.clone();
                    let pressed = shortcut.to_string().to_lowercase();
                    // Ignore normal Sage shortcuts during an active strict eye-care blackout.
                    if state.is_eye_care_blackout() {
                        return;
                    }
                    if pressed == sc.emergency_stop.to_lowercase() || pressed.contains("end") {
                        let _ = state.emergency_stop_all();
                        let _ = app.emit("sage:state-changed", ());
                    } else if pressed == sc.summon.to_lowercase()
                        || (sc.legacy_alt_j && pressed == "alt+j")
                    {
                        let _ = open_compact_window(app);
                    } else if pressed == sc.screen_picker.to_lowercase() {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                            let _ = app.emit("sage:navigate", "chat");
                        }
                    } else if pressed == sc.push_to_talk.to_lowercase() {
                        let _ = state.audio.lock().expect("audio lock").start_ptt();
                        let _ = app.emit("sage:state-changed", ());
                    }
                })
                .build(),
        )
        .manage(Arc::clone(&app_state))
        .setup(move |app| {
            let handle = app.handle().clone();

            if start_hidden {
                if let Some(main_win) = app.get_webview_window("main") {
                    let _ = main_win.hide();
                }
            }

            // Build system tray menu matching SAGE.md Section 1.
            let show_item = MenuItem::with_id(app, "show", "Show Sage", true, None::<&str>)?;
            let compact_item = MenuItem::with_id(app, "compact", "Compact control", true, None::<&str>)?;
            let mute_item = MenuItem::with_id(app, "mute", "Mute / Unmute mic", true, None::<&str>)?;
            let stop_ctrl_item = MenuItem::with_id(app, "stop_control", "Stop control", true, None::<&str>)?;
            let stop_share_item = MenuItem::with_id(app, "stop_sharing", "Stop sharing", true, None::<&str>)?;
            let timers_item = MenuItem::with_id(app, "timers", "Timers", true, None::<&str>)?;
            let widgets_item = MenuItem::with_id(app, "widgets", "Widgets", true, None::<&str>)?;
            let unlock_item = MenuItem::with_id(app, "unlock_panels", "Unlock panels", true, None::<&str>)?;
            let settings_item = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit Sage", true, None::<&str>)?;

            let menu = Menu::with_items(
                app,
                &[
                    &show_item,
                    &compact_item,
                    &mute_item,
                    &stop_ctrl_item,
                    &stop_share_item,
                    &timers_item,
                    &widgets_item,
                    &unlock_item,
                    &settings_item,
                    &sep,
                    &quit_item,
                ],
            )?;

            let mut tray = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Sage — Smart Agent for Guidance and Execution")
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
                    let state = app.state::<Arc<AppState>>();
                    if state.is_eye_care_blackout() && event.id.as_ref() != "quit" {
                        return;
                    }
                    match event.id.as_ref() {
                        "show" => {
                            if let Some(win) = app.get_webview_window("main") {
                                let _ = win.show();
                                let _ = win.unminimize();
                                let _ = win.set_focus();
                            }
                        }
                        "compact" => {
                            let _ = open_compact_window(app);
                        }
                        "mute" => {
                            let next_muted = {
                                let mut audio = state.audio.lock().expect("audio lock");
                                let m = !audio.muted;
                                audio.set_muted(m);
                                m
                            };
                            if next_muted {
                                if let Some(handle) = state.live.lock().expect("live lock").clone() {
                                    let _ = handle.tx.try_send(live::LiveOutgoing::AudioStreamEnd);
                                }
                            }
                            let _ = app.emit("sage:state-changed", ());
                        }
                        "stop_control" => {
                            let _ = state.emergency_stop_all();
                            let _ = app.emit("sage:state-changed", ());
                        }
                        "stop_sharing" => {
                            let mut share = state.share.lock().expect("share lock");
                            let mut q = state.frame_queue.lock().expect("q lock");
                            share.stop("tray", &mut q);
                            drop(q);
                            drop(share);
                            let _ = app.emit("sage:state-changed", ());
                        }
                        "timers" | "widgets" | "settings" => {
                            if let Some(win) = app.get_webview_window("main") {
                                let _ = win.show();
                                let _ = win.set_focus();
                                let _ = app.emit("sage:navigate", event.id.as_ref());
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
                            app.exit(0);
                        }
                        _ => {}
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            let _ = tray.build(app)?;

            // Register configured global shortcuts gracefully (conflict never crashes startup).
            let sc = app_state.settings.lock().expect("settings lock").shortcuts.clone();
            let mut bindings = vec![
                ("summon", sc.summon.as_str()),
                ("push_to_talk", sc.push_to_talk.as_str()),
                ("screen_picker", sc.screen_picker.as_str()),
                ("emergency_stop", sc.emergency_stop.as_str()),
            ];
            if sc.legacy_alt_j {
                bindings.push(("legacy_alt_j", "Alt+J"));
            }
            let mut sc_map = app_state.shortcut_status.lock().expect("sc lock");
            for (name, combo) in bindings {
                match app.global_shortcut().register(combo) {
                    Ok(()) => {
                        sc_map.insert(name.to_string(), format!("Registered ({combo})"));
                    }
                    Err(e) => {
                        tracing::warn!("Shortcut conflict for {name} ({combo}): {e}");
                        sc_map.insert(name.to_string(), format!("Conflict ({combo}): {e}"));
                    }
                }
            }
            drop(sc_map);

            // Spawn monotonic Rust scheduler loop independent of web UI, network, or model.
            let tick_state = Arc::clone(&app_state);
            let tick_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut last = Instant::now();
                let mut last_phase = EyeCarePhase::Disabled;
                loop {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    let delta = last.elapsed().as_secs().max(1);
                    last = Instant::now();

                    let (events, phase, break_secs) = {
                        let mut focus = tick_state.focus.lock().expect("focus lock");
                        let evs = focus.tick(delta);
                        (evs, focus.eye_care.phase, focus.eye_care.break_secs)
                    };

                    // Transition INTO strict 20-20-20 blackout.
                    if phase == EyeCarePhase::Blackout && last_phase != EyeCarePhase::Blackout {
                        tick_state.policy.lock().expect("policy lock").strict_blackout_active = true;
                        let _ = tick_state.emergency_stop_all();
                        let mut hidden = Vec::new();
                        for (label, win) in tick_handle.webview_windows() {
                            if win.is_visible().unwrap_or(false) {
                                let _ = win.hide();
                                hidden.push(label);
                            }
                        }
                        *tick_state.windows_hidden_for_blackout.lock().expect("hidden lock") = hidden;
                        let covered = tick_state.blackout.lock().expect("bo lock").engage(break_secs);
                        tick_state
                            .focus
                            .lock()
                            .expect("focus lock")
                            .set_eye_care_coverage(covered);
                        let _ = tick_handle.emit("sage:state-changed", ());
                    }

                    // Transition OUT of strict blackout only after full uninterrupted coverage.
                    if phase != EyeCarePhase::Blackout && last_phase == EyeCarePhase::Blackout {
                        tick_state.blackout.lock().expect("bo lock").release();
                        tick_state.policy.lock().expect("policy lock").strict_blackout_active = false;
                        let to_restore = std::mem::take(
                            &mut *tick_state.windows_hidden_for_blackout.lock().expect("hidden lock"),
                        );
                        for label in to_restore {
                            if let Some(win) = tick_handle.get_webview_window(&label) {
                                let _ = win.show();
                            }
                        }
                        let _ = tick_handle.emit("sage:state-changed", ());
                    }

                    last_phase = phase;
                    if !events.is_empty() {
                        let _ = tick_handle.emit("sage:timer-events", &events);
                    }
                    let snap = tick_state.focus.lock().expect("focus lock").snapshot();
                    let _ = tick_handle.emit("sage:focus-tick", &snap);
                }
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the main window hides Sage to tray so timers, strict breaks, and hotkeys stay alive.
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap,
            commands::get_runtime_snapshot,
            commands::preview_accent,
            commands::save_settings,
            commands::list_key_statuses,
            commands::save_secret,
            commands::delete_secret,
            commands::set_autostart,
            commands::list_sessions,
            commands::create_session,
            commands::get_messages,
            commands::clear_session,
            commands::send_chat_message,
            commands::decide_approval,
            commands::undo_note,
            commands::list_tasks,
            commands::list_audit,
            commands::emergency_stop,
            commands::resume_from_stop,
            commands::get_focus_snapshot,
            commands::start_timer,
            commands::start_stopwatch,
            commands::start_pomodoro,
            commands::manage_timer,
            commands::stop_all_timers,
            commands::set_strict_eye_care,
            commands::list_widgets,
            commands::save_widget,
            commands::update_widget_task,
            commands::toggle_widget_task,
            commands::update_widget_text,
            commands::delete_widget,
            commands::undo_widget,
            commands::redo_widget,
            commands::render_widget_srcdoc,
            commands::save_layout,
            commands::unlock_all_panels,
            commands::open_widget_window,
            commands::show_window,
            commands::close_window,
            commands::list_apps,
            commands::launch_app,
            commands::save_app_alias,
            commands::get_settings_catalog,
            commands::open_windows_setting,
            commands::sample_system,
            commands::media_control,
            commands::request_power_action,
            commands::confirm_power_action,
            commands::list_annotations,
            commands::apply_annotation_op,
            commands::set_control_mode,
            commands::cua_self_test,
            commands::start_sharing_metadata,
            commands::stop_sharing,
            commands::set_audio_muted,
            commands::live_start,
            commands::live_stop,
            commands::live_send_audio,
            commands::live_send_video,
            commands::live_send_text,
            commands::list_gemini_live_models,
            commands::list_preset_live_models,
            commands::list_memories,
            commands::save_memory,
            commands::delete_memory,
            commands::clear_memories,
            commands::test_provider,
            commands::list_mcp_servers,
            commands::save_mcp_server,
            commands::delete_mcp_server,
            commands::probe_mcp,
            commands::list_builtin_mcp_tools,
            commands::call_builtin_mcp_tool,
            commands::list_hermes_runs,
            commands::hermes_capabilities,
            commands::delegate_to_hermes,
            commands::poll_hermes_run,
            commands::stop_hermes_run,
            commands::export_profile,
            commands::open_local_path,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Sage");
}
