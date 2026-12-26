#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod blackout;
mod commands;
mod live;
mod pills;
mod state;
mod tray;

use sage_focus::EyeCarePhase;
use state::AppState;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

fn matches_combo(pressed: &Shortcut, combo: &str) -> bool {
    combo
        .trim()
        .parse::<Shortcut>()
        .map(|s| s == *pressed)
        .unwrap_or(false)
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
                    let state = app.state::<Arc<AppState>>().inner().clone();
                    let sc = state.settings.lock().expect("settings lock").shortcuts.clone();

                    // Ignore normal Sage shortcuts during an active strict eye-care blackout.
                    if state.is_eye_care_blackout() {
                        return;
                    }

                    if matches_combo(shortcut, &sc.emergency_stop) {
                        let _ = state.emergency_stop_all();
                        tray::refresh_tray_menu(app, &state);
                        let _ = app.emit("sage:state-changed", ());
                    } else if matches_combo(shortcut, &sc.voice_toggle)
                        || (sc.legacy_alt_j && matches_combo(shortcut, "Alt+J"))
                    {
                        tray::trigger_voice_toggle(app, &state);
                    } else if matches_combo(shortcut, &sc.summon) {
                        let _ = pills::open_compact_window(app, true);
                    } else if matches_combo(shortcut, &sc.screen_picker) {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                            let _ = app.emit("sage:navigate", "chat");
                        }
                    } else if matches_combo(shortcut, &sc.push_to_talk) {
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

            // Build the single system tray icon with rich dynamic timer controls.
            tray::setup_tray(app, &app_state)?;

            // Register configured global shortcuts gracefully (conflict never crashes startup).
            let sc = app_state.settings.lock().expect("settings lock").shortcuts.clone();
            let mut bindings: Vec<(&str, String)> = vec![
                ("voice_toggle", sc.voice_toggle.clone()),
                ("summon", sc.summon.clone()),
                ("push_to_talk", sc.push_to_talk.clone()),
                ("screen_picker", sc.screen_picker.clone()),
                ("emergency_stop", sc.emergency_stop.clone()),
            ];
            if sc.legacy_alt_j && !sc.voice_toggle.eq_ignore_ascii_case("Alt+J") {
                bindings.push(("legacy_alt_j", "Alt+J".to_string()));
            }
            let mut sc_map = app_state.shortcut_status.lock().expect("sc lock");
            for (name, combo) in bindings {
                let parsed = match combo.trim().parse::<Shortcut>() {
                    Ok(s) => s,
                    Err(e) => {
                        sc_map.insert(name.to_string(), format!("Invalid ({combo}): {e}"));
                        continue;
                    }
                };
                match app.global_shortcut().register(parsed) {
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

            // Sync floating timer pills on startup if eye care is already enabled.
            pills::sync_timer_pills_async(handle.clone(), Arc::clone(&app_state));

            // Spawn monotonic Rust scheduler loop independent of web UI, network, or model.
            let tick_state = Arc::clone(&app_state);
            let tick_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut last = Instant::now();
                let mut last_phase = EyeCarePhase::Disabled;
                let mut last_tray_sig = String::new();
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
                        pills::sync_timer_pills_async(tick_handle.clone(), Arc::clone(&tick_state));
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
                        pills::sync_timer_pills_async(tick_handle.clone(), Arc::clone(&tick_state));
                    }

                    last_phase = phase;
                    if !events.is_empty() {
                        let _ = tick_handle.emit("sage:timer-events", &events);
                        pills::sync_timer_pills_async(tick_handle.clone(), Arc::clone(&tick_state));
                    }

                    let snap = tick_state.focus.lock().expect("focus lock").snapshot();
                    let _ = tick_handle.emit("sage:focus-tick", &snap);

                    // Tooltip updates freely without dismissing an open Windows context menu.
                    tray::update_tray_tooltip(&tick_handle, &tick_state);
                    let sig = tray::tray_menu_signature(&tick_state);
                    if sig != last_tray_sig {
                        last_tray_sig = sig;
                        tray::refresh_tray_menu(&tick_handle, &tick_state);
                    }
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
            commands::dismiss_timer,
            commands::pause_all_timers,
            commands::resume_all_timers,
            commands::set_timer_pills_hidden,
            commands::set_eye_care_pill_hidden,
            commands::reset_eye_care,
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
            commands::cua_list_windows,
            commands::cua_screen_info,
            commands::cua_focus_window,
            commands::cua_execute,
            commands::cua_grant_app,
            commands::cua_clear_grant,
            commands::trigger_voice_toggle,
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
