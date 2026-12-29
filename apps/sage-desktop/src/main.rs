#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod blackout;
mod commands;
mod computer;
mod dictation;
mod integrations;
mod live;
mod notifications;
mod overlay;
mod pills;
mod state;
mod tools;
mod tray;
mod vision;
mod widgets;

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

pub fn bindings(sc: &sage_core::ShortcutBindings) -> [(&'static str, &str); 6] {
    [
        ("voice_toggle", &sc.voice_toggle),
        ("dictation", &sc.dictation),
        ("translate_dictation", &sc.translate_dictation),
        ("push_to_talk", &sc.push_to_talk),
        ("screen_picker", &sc.screen_picker),
        ("emergency_stop", &sc.emergency_stop),
    ]
}
fn validate_shortcuts(sc: &sage_core::ShortcutBindings) -> Result<(), String> {
    let mut seen = Vec::new();
    for (name, combo) in bindings(sc) {
        let parsed = combo
            .trim()
            .parse::<Shortcut>()
            .map_err(|e| format!("Invalid shortcut for {name}: {e}"))?;
        if !combo.contains('+') || seen.contains(&parsed) {
            return Err(format!(
                "Choose a unique combination with modifiers for {name}"
            ));
        }
        seen.push(parsed);
    }
    Ok(())
}
fn register_shortcuts(app: &tauri::AppHandle, state: &AppState, reset: bool) {
    let sc = state.settings.lock().unwrap().shortcuts.clone();
    if reset {
        let _ = app.global_shortcut().unregister_all();
    }
    let mut status = std::collections::HashMap::new();
    for (name, combo) in bindings(&sc) {
        let result = match combo.trim().parse::<Shortcut>() {
            Ok(key) => match app.global_shortcut().register(key) {
                Ok(()) => format!("Registered ({combo})"),
                Err(e) => format!("Conflict ({combo}): {e}"),
            },
            Err(e) => format!("Invalid ({combo}): {e}"),
        };
        status.insert(name.to_owned(), result);
    }
    *state.shortcut_status.lock().unwrap() = status;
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
                    let state = app.state::<Arc<AppState>>().inner().clone();
                    let sc = state.settings.lock().expect("settings lock").shortcuts.clone();

                    if event.state() != ShortcutState::Pressed {
                        if matches_combo(shortcut, &sc.push_to_talk) {
                            let mut audio = state.audio.lock().unwrap();
                            if audio.ptt_held {
                                audio.release_ptt();
                                drop(audio);
                                if let Some(handle) = state.live.lock().unwrap().as_ref() {
                                    let _ = handle.tx.try_send(live::LiveOutgoing::AudioStreamEnd);
                                }
                                let _ = app.emit_to("main", "sage:ptt", false);
                            }
                        }
                        return;
                    }
                    // Ignore normal Sage shortcuts during an active strict eye-care blackout.
                    if state.is_eye_care_blackout() {
                        return;
                    }

                    // Prevent Alt from activating the browser/app menu bar after Ctrl+Alt+* shortcuts.
                    if matches_combo(shortcut, &sc.dictation)
                        || matches_combo(shortcut, &sc.translate_dictation)
                        || matches_combo(shortcut, &sc.voice_toggle)
                        || matches_combo(shortcut, &sc.screen_picker)
                        || matches_combo(shortcut, &sc.push_to_talk)
                    {
                        sage_windows::mask_alt_menu_key();
                    }

                    if matches_combo(shortcut, &sc.emergency_stop) {
                        let _ = state.emergency_stop_all(app);
                        tray::refresh_tray_menu(app, &state);
                        let _ = app.emit("sage:state-changed", ());
                    } else if matches_combo(shortcut, &sc.voice_toggle) {
                        tray::trigger_voice_toggle(app, &state);
                    } else if matches_combo(shortcut, &sc.dictation) {
                        tray::dictate(app, &state);
                    } else if matches_combo(shortcut, &sc.translate_dictation) {
                        tray::translate(app, &state);
                    } else if matches_combo(shortcut, &sc.screen_picker) {
                        tray::toggle_native_vision(app, &state, "toggle");
                    } else if matches_combo(shortcut, &sc.push_to_talk) {
                        if state.live.lock().unwrap().is_some() {
                            let mut audio = state.audio.lock().unwrap();
                            if !audio.ptt_held && audio.start_ptt().is_ok() {
                                drop(audio);
                                let _ = app.emit_to("main", "sage:ptt", true);
                            }
                        } else {
                            let _ = app.emit_to("main", "sage:notice", "Start Live before using push to talk.");
                        }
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

            register_shortcuts(&handle, &app_state, false);
            integrations::on_start(handle.clone(), app_state.clone());

            // Sync floating timer pills on startup if eye care is already enabled.
            pills::sync_timer_pills_async(handle.clone(), Arc::clone(&app_state));

            // Spawn monotonic Rust scheduler loop independent of web UI, network, or model.
            let tick_state = Arc::clone(&app_state);
            let tick_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut last = Instant::now();
                let mut was_stopped = false;
                let mut last_phase = EyeCarePhase::Disabled;
                let mut last_tray_sig = String::new();
                let mut last_health_check = Instant::now();
                let mut high_cpu_streak: u32 = 0;
                let mut health_cooldowns: std::collections::HashMap<&'static str, Instant> =
                    std::collections::HashMap::new();
                loop {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    let delta = last.elapsed().as_secs().max(1);
                    last += Duration::from_secs(delta);

                    let (skip, cov_failed) = {
                        let bo = tick_state.blackout.lock().unwrap();
                        (bo.skip_requested(), bo.coverage_failed())
                    };
                    if cov_failed && tick_state.is_eye_care_blackout() {
                        tick_state.focus.lock().unwrap().abort_uncovered_blackout();
                    } else if skip && tick_state.is_eye_care_blackout() {
                        let _ = tick_state.focus.lock().unwrap().control_eye_care("skip");
                    }
                    let (events, phase, bo_opts) = {
                        let mut focus = tick_state.focus.lock().expect("focus lock");
                        let evs = focus.tick(delta);
                        let opts = blackout::BlackoutOptions {
                            break_secs: focus.eye_care.break_secs,
                            blank_screen: focus.eye_care.blank_screen,
                            strict_mode: focus.eye_care.strict_mode,
                            allow_media_pause: focus.eye_care.allow_media_pause,
                        };
                        (evs, focus.eye_care.phase, opts)
                    };

                    // Transition INTO 20-20-20 blackout.
                    if phase == EyeCarePhase::Blackout && last_phase != EyeCarePhase::Blackout {
                        tick_state
                            .policy
                            .lock()
                            .expect("policy lock")
                            .strict_blackout_active = true;
                        was_stopped = tick_state.cua.lock().unwrap().emergency_stopped;
                        let _ = tick_state.emergency_stop_all(&tick_handle);
                        if tick_state
                            .settings
                            .lock()
                            .unwrap()
                            .focus
                            .timer_chime_enabled
                        {
                            let _ = tick_handle.emit_to("main", "sage:chime", "rest");
                        }
                        let mut hidden = Vec::new();
                        for (label, win) in tick_handle.webview_windows() {
                            if win.is_visible().unwrap_or(false) {
                                let _ = win.hide();
                                hidden.push(label);
                            }
                        }
                        *tick_state.windows_hidden_for_blackout.lock().expect("hidden lock") = hidden;
                        let covered = tick_state.blackout.lock().expect("bo lock").engage(bo_opts);
                        tick_state
                            .focus
                            .lock()
                            .expect("focus lock")
                            .set_eye_care_coverage(covered);
                        if !covered {
                            tick_state.focus.lock().unwrap().abort_uncovered_blackout();
                        }
                        let _ = tick_handle.emit("sage:state-changed", ());
                        pills::sync_timer_pills_async(tick_handle.clone(), Arc::clone(&tick_state));
                    }

                    // Release the overlay after a completed or skipped rest.
                    if phase != EyeCarePhase::Blackout && last_phase == EyeCarePhase::Blackout {
                        tick_state.blackout.lock().expect("bo lock").release();
                        if !was_stopped {
                            tick_state.cua.lock().unwrap().resume();
                        }
                        if tick_state
                            .settings
                            .lock()
                            .unwrap()
                            .focus
                            .timer_chime_enabled
                        {
                            let _ = tick_handle.emit_to("main", "sage:chime", "done");
                        }
                        tick_state
                            .policy
                            .lock()
                            .expect("policy lock")
                            .strict_blackout_active = false;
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
                        if phase != EyeCarePhase::Blackout {
                            let summary = events.iter().map(|e| e.message.as_str()).collect::<Vec<_>>().join(" · ");
                            notifications::push_toast(&tick_handle, &tick_state, "info", "timer", "Sage Focus", &summary, None);
                        }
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

                    // Periodic 60s system health monitor (battery, RAM, sustained CPU, thermal).
                    if last_health_check.elapsed() >= Duration::from_secs(60) {
                        last_health_check = Instant::now();
                        let focus_cfg = tick_state.settings.lock().unwrap().focus.clone();
                        if focus_cfg.health_alerts_enabled
                            && !tick_state.is_eye_care_blackout()
                            && !(focus_cfg.quiet_hours_enabled
                                && in_quiet_hours(
                                    &focus_cfg.quiet_hours_start,
                                    &focus_cfg.quiet_hours_end,
                                    chrono::Local::now(),
                                ))
                        {
                            let Ok(snap) =
                                tokio::task::spawn_blocking(sage_windows::sample_system_status)
                                    .await
                            else {
                                continue;
                            };
                            let mut alerts: Vec<(&'static str, &'static str, &'static str, String, String, u64)> =
                                Vec::new();
                            if let (Some(pct), Some(charging)) =
                                (snap.battery_pct, snap.battery_charging)
                            {
                                if !charging && pct <= focus_cfg.battery_low_pct {
                                    alerts.push((
                                        "low_battery",
                                        "warning",
                                        "Low Battery",
                                        format!("Battery is at {pct}%. Plug in your charger."),
                                        format!("{pct}%"),
                                        900,
                                    ));
                                } else if charging && pct >= focus_cfg.battery_full_pct {
                                    alerts.push((
                                        "full_battery",
                                        "info",
                                        "Battery Charged",
                                        format!("Battery reached {pct}%. You can unplug your charger."),
                                        format!("{pct}%"),
                                        1800,
                                    ));
                                }
                            }
                            if snap.ram_usage_pct >= focus_cfg.high_ram_pct as f32 {
                                alerts.push((
                                    "high_ram",
                                    "warning",
                                    "High RAM Usage",
                                    format!(
                                        "Memory is at {:.0}% ({:.1}/{:.1} GB).",
                                        snap.ram_usage_pct, snap.ram_used_gb, snap.ram_total_gb
                                    ),
                                    format!("RAM {:.0}%", snap.ram_usage_pct),
                                    900,
                                ));
                            }
                            if snap.cpu_usage_pct >= focus_cfg.high_cpu_pct as f32 {
                                high_cpu_streak += 1;
                                if high_cpu_streak >= 3 {
                                    alerts.push((
                                        "high_cpu",
                                        "warning",
                                        "Sustained High CPU",
                                        format!(
                                            "CPU stayed near {:.0}% across the last 3 checks.",
                                            snap.cpu_usage_pct
                                        ),
                                        format!("CPU {:.0}%", snap.cpu_usage_pct),
                                        900,
                                    ));
                                }
                            } else {
                                high_cpu_streak = 0;
                            }
                            if let Some(temp) = snap.temp_c {
                                if temp >= focus_cfg.high_temp_c as f32 {
                                    alerts.push((
                                        "high_temp",
                                        "warning",
                                        "High System Temperature",
                                        format!("Thermal sensor reached {temp:.0}°C."),
                                        format!("{temp:.0}°C"),
                                        900,
                                    ));
                                }
                            }
                            for (key, severity, title, msg, metric, cd) in alerts {
                                let ready = health_cooldowns
                                    .get(key)
                                    .map(|t| t.elapsed() >= Duration::from_secs(cd))
                                    .unwrap_or(true);
                                if ready {
                                    health_cooldowns.insert(key, Instant::now());
                                    notifications::push_toast(
                                        &tick_handle,
                                        &tick_state,
                                        severity,
                                        key,
                                        title,
                                        &msg,
                                        Some(metric),
                                    );
                                }
                            }
                        }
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
            commands::list_session_audit,
            commands::delete_session,
            commands::set_active_session,
            commands::set_tool_execution_mode,
            commands::start_native_screen_share,
            commands::toggle_compact_bar_cmd,
            commands::test_system_alert,
            notifications::get_system_toasts,
            notifications::dismiss_system_toast,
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
            widgets::get_widget_snapshot,
            widgets::widget_load,
            widgets::list_widgets,
            widgets::save_widget,
            widgets::update_widget_task,
            widgets::toggle_widget_task,
            widgets::update_widget_text,
            widgets::delete_widget,
            widgets::undo_widget,
            widgets::redo_widget,
            widgets::render_widget_srcdoc,
            widgets::save_layout,
            widgets::restore_layout,
            widgets::unlock_all_panels,
            widgets::open_widget_window,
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
            commands::clear_guide_overlay,
            commands::preview_guide_demo,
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
            commands::manage_hermes,
            commands::pin_memory,
            commands::control_eye_care,
            dictation::dictation_audio,
            dictation::toggle_dictation,
            dictation::toggle_translate,
            dictation::cancel_dictation,
            dictation::dictation_status,
            commands::list_dictations,
            commands::delete_dictation,
            commands::clear_dictations,
            commands::dictation_stats,
            commands::export_dictations,
            commands::copy_text_clipboard,
            commands::take_screenshot,
            commands::generate_image,
            commands::export_profile,
            commands::open_local_path,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Sage");
}

fn parse_hh_mm(value: &str) -> Option<u32> {
    let (h, m) = value.trim().split_once(':')?;
    let h: u32 = h.parse().ok()?;
    let m: u32 = m.parse().ok()?;
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn in_quiet_hours(start: &str, end: &str, now: chrono::DateTime<chrono::Local>) -> bool {
    use chrono::Timelike;
    let (Some(s), Some(e)) = (parse_hh_mm(start), parse_hh_mm(end)) else {
        return false;
    };
    let cur = now.hour() * 60 + now.minute();
    if s == e {
        return false;
    }
    if s < e {
        cur >= s && cur < e
    } else {
        cur >= s || cur < e
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn quiet_hours_handles_overnight_windows() {
        let late = chrono::Local.with_ymd_and_hms(2026, 12, 27, 23, 15, 0).unwrap();
        let noon = chrono::Local.with_ymd_and_hms(2026, 12, 27, 12, 0, 0).unwrap();
        assert!(in_quiet_hours("22:00", "07:00", late));
        assert!(!in_quiet_hours("22:00", "07:00", noon));
        assert!(in_quiet_hours("09:00", "17:00", noon));
        assert!(!in_quiet_hours("09:00", "17:00", late));
    }
}
