use crate::live::{start_live_session, stop_live_session, LiveOutgoing};
use crate::pills::{apply_bar_style, open_compact_bar, sync_timer_pills_async};
use crate::state::AppState;
use crate::tray::refresh_tray_menu;
use chrono::{Duration, Utc};
use sage_core::{
    derive_palette, parse_local_intent, AppSettings, ApprovalDecision, ApprovalRequest, AuditEntry,
    ChatMessage, ChatSession, ControlMode, KeyStatus, LocalIntent, MemoryEntry, RuntimeSnapshot,
    SageRequest, StepStatus, TaskRun, TaskStep, ThemePalette, VoiceState,
};
use sage_focus::{FocusSnapshot, TimerEntry, TimerKind};
use sage_hermes::{HermesCapabilities, HermesClient};
use sage_mcp::{McpServerStatus, McpToolInfo};
use sage_models::{ConnectionTestResult, LiveModelInfo};
use sage_overlay::{Annotation, AnnotationOp};
use sage_store::{HermesRunRecord, McpServerConfig};
use sage_vision::CaptureSource;
use sage_widgets::{
    build_isolated_srcdoc, toggle_checklist_item, update_checklist_item, update_text_block,
    NamedLayout, UpdateOutcome, WidgetRecord,
};
use sage_windows::{
    build_settings_catalog, coverage_report, discover_apps, execute_power_action,
    media_control_action, open_path_or_uri, resolve_app_launch, sample_system_status, AppEntry,
    AppLaunchResult, SettingsCoverageReport, SystemStatusSnapshot, WindowsSettingEntry,
};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapPayload {
    pub settings: AppSettings,
    pub palette: ThemePalette,
    pub runtime: RuntimeSnapshot,
    pub focus: FocusSnapshot,
    pub widgets: Vec<WidgetRecord>,
    pub layouts: Vec<NamedLayout>,
    pub key_statuses: Vec<KeyStatus>,
    pub sessions: Vec<ChatSession>,
    pub tasks: Vec<TaskRun>,
    pub mcp_servers: Vec<McpServerConfig>,
    pub hermes_runs: Vec<HermesRunRecord>,
    pub audio: sage_audio::AudioPipelineStatus,
    pub cua: sage_cua::CuaDriverStatus,
    pub shortcuts: std::collections::HashMap<String, String>,
    pub tool_descriptors: Vec<sage_tools::ToolDescriptor>,
    pub pending_approvals: Vec<ApprovalRequest>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsCatalogPayload {
    pub entries: Vec<WindowsSettingEntry>,
    pub report: SettingsCoverageReport,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatTurnResponse {
    pub session_id: String,
    pub user_message: ChatMessage,
    pub assistant_message: ChatMessage,
    pub task_run: Option<TaskRun>,
    pub approval: Option<ApprovalRequest>,
    pub navigate_to: Option<String>,
    pub focus: FocusSnapshot,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendChatPayload {
    pub session_id: String,
    pub text: String,
    pub workspace: String,
    pub private_mode: bool,
    pub excluded_memory_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerConfirmChallenge {
    pub token: String,
    pub action: String,
    pub message: String,
    pub expires_at: String,
}

#[tauri::command]
pub fn get_bootstrap(
    state: State<'_, Arc<AppState>>,
    session_id: Option<String>,
    private_mode: Option<bool>,
) -> Result<BootstrapPayload, String> {
    let mut settings = state.settings.lock().expect("settings lock").clone();
    let tool_descriptors = crate::tools::descriptors(&state);
    for descriptor in &tool_descriptors {
        let mode = settings
            .tool_permissions
            .entry(descriptor.name.clone())
            .or_insert_with(|| sage_policy::PolicyEngine::default_mode(&descriptor.name));
        if matches!(
            descriptor.name.as_str(),
            "power_control" | "respond_hermes_approval"
        ) && *mode != sage_core::ToolPermissionMode::Disabled
        {
            *mode = sage_core::ToolPermissionMode::Ask;
        }
    }
    let tv = *state.theme_version.lock().expect("tv lock");
    let palette = derive_palette(&settings.appearance.accent_color, settings.appearance.theme_mode, tv);
    let runtime = state.runtime_snapshot();
    let focus = state.focus.lock().expect("focus lock").snapshot();
    let widgets = state.store.list_widgets().map_err(|e| e.to_string())?;
    let layouts = state.store.list_layouts().map_err(|e| e.to_string())?;
    let key_statuses = state.store.list_key_statuses();
    let sessions = state.store.list_sessions().map_err(|e| e.to_string())?;
    state.discard_approvals(|p| p.request.expires_at.is_some_and(|end| end <= Utc::now()));
    let tasks = state.store.list_task_runs().map_err(|e| e.to_string())?;
    let mcp_servers = state.store.list_mcp_servers().map_err(|e| e.to_string())?;
    let hermes_runs = state.store.list_hermes_runs(None).map_err(|e| e.to_string())?;
    let audio = state.audio.lock().expect("audio lock").clone();
    let cua = {
        let mut c = state.cua.lock().expect("cua lock");
        c.refresh_foreground_status();
        c.status.clone()
    };
    let shortcuts = state.shortcut_status.lock().expect("sc lock").clone();
    let pending_approvals = state
        .pending_approvals
        .lock()
        .expect("apr lock")
        .values()
        .filter(|p| session_id.as_ref() == Some(&p.run.session_id) && p.private == private_mode.unwrap_or(false))
        .map(|p| p.request.clone())
        .collect();

    Ok(BootstrapPayload {
        settings,
        palette,
        runtime,
        focus,
        widgets,
        layouts,
        key_statuses,
        sessions,
        tasks,
        mcp_servers,
        hermes_runs,
        audio,
        cua,
        shortcuts,
        tool_descriptors,
        pending_approvals,
    })
}

#[tauri::command]
pub fn get_runtime_snapshot(state: State<'_, Arc<AppState>>) -> RuntimeSnapshot {
    state.runtime_snapshot()
}

#[tauri::command]
pub fn preview_accent(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    accent_color: String,
    mode: sage_core::ThemeMode,
) -> ThemePalette {
    let mut tv = state.theme_version.lock().expect("tv lock");
    *tv += 1;
    let palette = derive_palette(&accent_color, mode, *tv);
    let _ = app.emit("sage:theme", &palette);
    palette
}

#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    new_settings: AppSettings,
) -> Result<ThemePalette, String> {
    if sage_store::SageStore::offline_required() && !new_settings.providers.local_only {
        return Err("SAGE_LOCAL_ONLY enforces Offline mode. Remove it and restart Sage to go online.".into());
    }
    let mut new_settings = new_settings;
    new_settings.focus.eye_care_interval_secs = new_settings.focus.eye_care_interval_secs.max(60);
    new_settings.focus.eye_care_break_secs = new_settings.focus.eye_care_break_secs.max(5);
    if state.is_eye_care_blackout() && !new_settings.focus.strict_eye_care_enabled {
        return Err("Cannot disable 20-20-20 Eye Care during an active break.".into());
    }
    if state.is_eye_care_blackout()
        && state.focus.lock().unwrap().eye_care.strict_mode
        && !new_settings.focus.eye_care_strict_mode
    {
        return Err("Cannot disable Strict mode during an active 20-20-20 break.".into());
    }
    let old = state.settings.lock().unwrap().clone();
    crate::validate_shortcuts(&new_settings.shortcuts)?;
    if !new_settings.providers.hermes_base_url.trim().is_empty() {
        HermesClient::new(
            &new_settings.providers.hermes_base_url,
            None,
            &new_settings.providers.hermes_profile,
        )
        .map_err(|e| e.to_string())?;
    }
    state
        .store
        .save_settings(&new_settings)
        .map_err(|e| e.to_string())?;

    {
        let mut policy = state.policy.lock().expect("policy lock");
        policy.local_only = new_settings.providers.local_only;
        policy.execution_mode = new_settings.tool_execution_mode;
        policy.permissions = new_settings.tool_permissions.clone();
    }
    if new_settings.providers.local_only
        || old.providers.hermes_base_url != new_settings.providers.hermes_base_url
        || old.providers.hermes_profile != new_settings.providers.hermes_profile
    {
        for token in state.hermes_monitors.lock().unwrap().values() {
            token.cancel();
        }
    }
    if new_settings.providers.local_only {
        state.cancel_dictation();
        stop_live_session(&app, &state);
    }
    {
        let mut focus = state.focus.lock().expect("focus lock");
        focus.eye_care.interval_secs = new_settings.focus.eye_care_interval_secs.max(60);
        focus.eye_care.break_secs = new_settings.focus.eye_care_break_secs.max(5);
        focus.eye_care.warning_secs = new_settings.focus.eye_care_warning_secs;
        focus.eye_care.blank_screen = new_settings.focus.eye_care_blank_screen;
        focus.eye_care.strict_mode = new_settings.focus.eye_care_strict_mode;
        focus.eye_care.allow_media_pause = new_settings.focus.eye_care_allow_media_pause;
        focus.pills_hidden = new_settings.focus.timer_pills_hidden;
        focus.set_eye_care_enabled(new_settings.focus.strict_eye_care_enabled)?;
    }
    {
        let mut audio = state.audio.lock().expect("audio lock");
        audio.set_muted(new_settings.voice.muted);
        audio.wake_enabled = new_settings.voice.wake_word_enabled;
        audio.selected_input = new_settings.voice.input_device.clone();
    }

    let palette = {
        let mut tv = state.theme_version.lock().expect("tv lock");
        *tv += 1;
        derive_palette(
            &new_settings.appearance.accent_color,
            new_settings.appearance.theme_mode,
            *tv,
        )
    };
    let shortcuts_changed =
        crate::bindings(&old.shortcuts) != crate::bindings(&new_settings.shortcuts);
    *state.settings.lock().expect("settings lock") = new_settings;
    if shortcuts_changed {
        crate::register_shortcuts(&app, &state, true);
    }
    sync_timer_pills_async(app.clone(), state.inner().clone());
    apply_bar_style(&app, state.inner());
    refresh_tray_menu(&app, state.inner());
    let _ = app.emit("sage:theme", &palette);
    let _ = app.emit("sage:state-changed", ());
    Ok(palette)
}

#[tauri::command]
pub fn list_key_statuses(state: State<'_, Arc<AppState>>) -> Vec<KeyStatus> {
    state.store.list_key_statuses()
}

#[tauri::command]
pub fn save_secret(
    state: State<'_, Arc<AppState>>,
    key_name: String,
    value: String,
) -> Result<Vec<KeyStatus>, String> {
    state
        .store
        .set_secret(&key_name, &value)
        .map_err(|e| e.to_string())?;
    let _ = state.store.append_audit(&AuditEntry {
        id: sage_core::new_id("aud"),
        session_id: None,
        timestamp: Utc::now(),
        source: "settings".into(),
        action: "save_secret".into(),
        decision: "user".into(),
        duration_ms: 0,
        status: "ok".into(),
        summary: format!("Updated credential reference '{key_name}' in Vault."),
    });
    Ok(state.store.list_key_statuses())
}

#[tauri::command]
pub fn delete_secret(
    state: State<'_, Arc<AppState>>,
    key_name: String,
) -> Result<Vec<KeyStatus>, String> {
    state
        .store
        .delete_secret(&key_name)
        .map_err(|e| e.to_string())?;
    Ok(state.store.list_key_statuses())
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, state: State<'_, Arc<AppState>>, enabled: bool) -> Result<bool, String> {
    let mgr = app.autolaunch();
    if enabled {
        mgr.enable().map_err(|e| e.to_string())?;
    } else {
        mgr.disable().map_err(|e| e.to_string())?;
    }
    let mut settings = state.settings.lock().expect("settings lock");
    settings.launch_at_sign_in = enabled;
    let _ = state.store.save_settings(&settings);
    Ok(enabled)
}

#[tauri::command]
pub fn list_sessions(state: State<'_, Arc<AppState>>) -> Result<Vec<ChatSession>, String> {
    state.store.list_sessions().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn create_session(
    state: State<'_, Arc<AppState>>,
    title: String,
    workspace: String,
    private_mode: bool,
) -> Result<ChatSession, String> {
    let now = Utc::now();
    let sess = ChatSession {
        id: sage_core::new_id("sess"),
        title,
        workspace,
        private_mode,
        created_at: now,
        updated_at: now,
    };
    state
        .store
        .upsert_session(&sess)
        .map_err(|e| e.to_string())?;
    Ok(sess)
}

#[tauri::command]
pub fn get_messages(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    private_mode: bool,
) -> Result<Vec<ChatMessage>, String> {
    if private_mode {
        return Ok(state
            .private_messages
            .lock()
            .expect("priv lock")
            .get(&session_id)
            .cloned()
            .unwrap_or_default());
    }
    state
        .store
        .list_messages(&session_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_session(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    private_mode: bool,
) -> Result<(), String> {
    state.discard_approvals(|p| p.run.session_id == session_id && p.private == private_mode);
    if private_mode {
        state.private_audit.lock().unwrap().remove(&session_id);
        state
            .private_messages
            .lock()
            .expect("priv lock")
            .remove(&session_id);
        return Ok(());
    }
    state
        .store
        .clear_messages(&session_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn send_chat_message(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    payload: SendChatPayload,
) -> Result<ChatTurnResponse, String> {
    let settings = state.settings.lock().expect("settings lock").clone();
    let now = Utc::now();

    // Workspace-scoped memories (excluded in private mode or if user unchecked).
    let included_memories = if payload.private_mode {
        Vec::new()
    } else {
        state
            .store
            .recall_memories(&payload.workspace, None)
            .unwrap_or_default()
            .into_iter()
            .filter(|m| !payload.excluded_memory_ids.contains(&m.id))
            .take(settings.memory_limit.min(24))
            .collect::<Vec<_>>()
    };
    let included_labels: Vec<String> = included_memories
        .iter()
        .map(|m| format!("{}: {}", m.category, m.content))
        .collect();

    let user_msg = ChatMessage {
        id: sage_core::new_id("msg"),
        session_id: payload.session_id.clone(),
        role: "user".into(),
        content: payload.text.clone(),
        route: None,
        attachments: vec![],
        included_context: included_labels.clone(),
        created_at: now,
    };

    if payload.private_mode {
        state
            .private_messages
            .lock()
            .expect("priv lock")
            .entry(payload.session_id.clone())
            .or_default()
            .push(user_msg.clone());
    } else {
        let sess = ChatSession {
            id: payload.session_id.clone(),
            title: payload.text.chars().take(42).collect(),
            workspace: payload.workspace.clone(),
            private_mode: false,
            created_at: now,
            updated_at: now,
        };
        state.store.upsert_session(&sess).map_err(|e| e.to_string())?;
        state.store.save_message(&user_msg, false).map_err(|e| e.to_string())?;
    }

    let intent = parse_local_intent(&payload.text);
    let mut task_run: Option<TaskRun> = None;
    let mut approval: Option<ApprovalRequest> = None;
    let mut navigate_to: Option<String> = None;
    let mut route_label = "Local".to_string();

    let action = crate::tools::chat_action(&intent);
    *state.active_session_id.lock().unwrap() = payload.session_id.clone();
    let note_mode = state.policy.lock().unwrap().mode("save_note");
    let authorization = if let Some(name) = action {
        crate::tools::authorize_chat(
            &app,
            &state,
            &payload.session_id,
            payload.private_mode,
            name,
            &payload.text,
        )
        .await
    } else {
        Ok(())
    };
    let assistant_text = match intent {
        _ if authorization.is_err() => authorization.unwrap_err(),
        LocalIntent::Help => {
            "Local commands work offline without API keys:\n- `Start a 25-minute timer` (or `and save my plan: ...`)\n- `/stopwatch`, `/pomodoro 25/5`, `/202020` (start 20-20-20 eye care)\n- `/hide-timers`, `/show-timers`, `pause all timers`, `resume all timers`, `stop all timers`\n- `sqrt(144) + 25 * 4` or `/calc ...`\n- `/time` or `/status`\n- `/note <text>` to preview appending to Focus.md\n- `/search`, `/weather`, `/wiki` (blocked in Offline mode)\n- `/open <app or https://url>`\n- `/widget <description>` to open the widget builder\n- `/stop` for emergency stop · configure voice and dictation shortcuts in Settings".to_string()
        }
        LocalIntent::StopAllControl => state.emergency_stop_all(&app),
        LocalIntent::DateTime => {
            let dt = sage_tools::get_current_datetime(None);
            format!(
                "{} {} | {} (12h: {}) | {}",
                dt["weekday"].as_str().unwrap_or(""),
                dt["date"].as_str().unwrap_or(""),
                dt["time24h"].as_str().unwrap_or(""),
                dt["time12h"].as_str().unwrap_or(""),
                dt["timeZone"].as_str().unwrap_or("")
            )
        }
        LocalIntent::SystemStatus => {
            let s = sample_system_status();
            let bat = match s.battery_pct {
                Some(pct) => format!("{pct}% ({})", if s.battery_charging == Some(true) { "charging" } else { "on battery" }),
                None => s.battery_note.clone(),
            };
            format!(
                "CPU: {}% | RAM: {:.2}/{:.2} GB ({}%) | Disk: {:.1}/{:.1} GB | Battery: {} | OS: {}",
                s.cpu_usage_pct, s.ram_used_gb, s.ram_total_gb, s.ram_usage_pct, s.disk_used_gb, s.disk_total_gb, bat, s.os_name
            )
        }
        LocalIntent::Calculate { expression } => match sage_tools::calculate(&expression) {
            Ok(v) => format!("`{expression}` = **{}**", v["result"]),
            Err(e) => format!("Could not calculate `{expression}`: {e}"),
        },
        LocalIntent::StartStopwatch { label } => {
            let req_id = sage_core::new_id("req");
            let sw = state.focus.lock().expect("focus lock").start_stopwatch(&req_id, &label);
            sync_timer_pills_async(app.clone(), state.inner().clone());
            refresh_tray_menu(&app, state.inner());
            format!("Stopwatch **{}** running with a floating pill (`{}`).", sw.label, sw.id)
        }
        LocalIntent::StartPomodoro { focus_mins, break_mins } => {
            let req_id = sage_core::new_id("req");
            let timer=state.focus.lock().expect("focus lock").start_pomodoro(&req_id,focus_mins,break_mins,4);
            match timer {
                Ok(p) => {
                    sync_timer_pills_async(app.clone(), state.inner().clone());
                    refresh_tray_menu(&app, state.inner());
                    format!("Started **{}** (4 cycles, phase: Focus) with a floating pill.", p.label)
                }
                Err(e) => e,
            }
        }
        LocalIntent::StartEyeCareTimer { enabled } => {
            let res = state.focus.lock().expect("focus lock").set_eye_care_enabled(enabled);
            match res {
                Ok(()) => {
                    let mut s = state.settings.lock().expect("settings lock");
                    s.focus.strict_eye_care_enabled = enabled;
                    let _ = state.store.save_settings(&s);
                    drop(s);
                    sync_timer_pills_async(app.clone(), state.inner().clone());
                    refresh_tray_menu(&app, state.inner());
                    if enabled {
                        "Started **20-20-20 Eye Care** timer with a floating pill. Rest for 20 seconds every 20 minutes. Press Esc to skip a rest.".to_string()
                    } else {
                        "Future 20-20-20 eye breaks disabled.".to_string()
                    }
                }
                Err(e) => e,
            }
        }
        LocalIntent::SetTimerPillsHidden { hidden } => {
            state.focus.lock().expect("focus lock").set_pills_hidden(hidden);
            let mut s = state.settings.lock().expect("settings lock");
            s.focus.timer_pills_hidden = hidden;
            let _ = state.store.save_settings(&s);
            drop(s);
            sync_timer_pills_async(app.clone(), state.inner().clone());
            refresh_tray_menu(&app, state.inner());
            if hidden {
                "Hid all floating timer pills. Running timers keep ticking in the background and tray menu.".to_string()
            } else {
                "Showing floating pills for active timers.".to_string()
            }
        }
        LocalIntent::ManageTimersBulk { action } => {
            let n = if action == "pause_all" {
                state.focus.lock().expect("focus lock").pause_all_timers()
            } else {
                state.focus.lock().expect("focus lock").resume_all_timers()
            };
            refresh_tray_menu(&app, state.inner());
            if action == "pause_all" {
                format!("Paused {n} running timer(s).")
            } else {
                format!("Resumed {n} paused timer(s).")
            }
        }
        LocalIntent::StopAllTimers => {
            let n = state.focus.lock().expect("focus lock").stop_all_timers();
            sync_timer_pills_async(app.clone(), state.inner().clone());
            refresh_tray_menu(&app, state.inner());
            format!("Stopped {n} timer(s). Strict 20-20-20 eye breaks are excluded from Stop all timers.")
        }
        LocalIntent::InvalidTimer => "Use a positive duration such as /timer 30s, /timer 10m or /timer 1h30m. No timer started.".into(),
        LocalIntent::StartTimer { label, duration_secs, note_text } => {
            let run_id = sage_core::new_id("run");
            let req_id = sage_core::new_id("req");
            let timer = state
                .focus
                .lock()
                .expect("focus lock")
                .start_countdown(&req_id, &label, duration_secs, TimerKind::Countdown)?;
            sync_timer_pills_async(app.clone(), state.inner().clone());
            refresh_tray_menu(&app, state.inner());
            let mut steps = vec![TaskStep {
                id: sage_core::new_id("stp"),
                run_id: run_id.clone(),
                seq: 1,
                title: format!("Timer running ({})", format_secs(duration_secs)),
                tool_name: "start_timer".into(),
                status: StepStatus::Completed,
                detail: format!("{} remaining", format_secs(timer.remaining_secs)),
                undo_token: None,
                approval_id: None,
            }];
            let mut msg = format!("Timer running: **{}** ({}).", timer.label, format_secs(timer.remaining_secs));

            if let Some(text) = note_text {
                if note_mode==sage_core::ToolPermissionMode::Disabled{
                    msg.push_str(" Note saving is disabled.");
                } else if note_mode==sage_core::ToolPermissionMode::Automatic && !text.trim().is_empty(){
                    sage_tools::save_note_append(&state.store,&req_id,Path::new(&settings.notes_dir),"Focus.md",&text).map_err(|e|e.to_string())?;
                    msg.push_str(" Note saved to Focus.md.");
                } else if text.trim().is_empty() {
                    msg.push_str("\n\nI did not invent a note. Type `/note <your plan>` or tell me what to append to `Focus.md`.");
                } else {
                    let step_id = sage_core::new_id("stp");
                    let sreq = SageRequest::new(
                        &payload.session_id,
                        &payload.workspace,
                        "chat",
                        "save_note",
                        serde_json::json!({"filename": "Focus.md", "content": text}),
                    );
                    let target = format!("{}/Focus.md", settings.notes_dir);
                    let apr = state.policy.lock().expect("policy lock").build_approval(
                        &run_id,
                        &step_id,
                        &sreq,
                        sage_policy::ApprovalPreview {
                            target,
                            title: "Append to Focus.md?".into(),
                            preview: text.clone(),
                            destination: None,
                            expires_in_secs: Some(300),
                            editable: true,
                        },
                    );
                    steps.push(TaskStep {
                        id: step_id,
                        run_id: run_id.clone(),
                        seq: 2,
                        title: "Append note to Focus.md".into(),
                        tool_name: "save_note".into(),
                        status: StepStatus::NeedsApproval,
                        detail: "Awaiting note approval.".into(),
                        undo_token: None,
                        approval_id: Some(apr.id.clone()),
                    });
                    approval = Some(apr);
                    msg.push_str("\n\nReview step 2 of 2: approve, edit, or skip appending to `Focus.md`. The timer keeps running either way.");
                }
            }
            let run = TaskRun {
                id: run_id,
                session_id: payload.session_id.clone(),
                title: label,
                source: "local".into(),
                status: if approval.is_some() { StepStatus::NeedsApproval } else { StepStatus::Completed },
                route_label: "Local".into(),
                steps,
                created_at: now,
                updated_at: Utc::now(),
            };
            task_run = Some(run);
            msg
        }
        LocalIntent::SaveNote {filename,content} if note_mode==sage_core::ToolPermissionMode::Automatic=>{
            sage_tools::save_note_append(&state.store,&sage_core::new_id("note"),Path::new(&settings.notes_dir),&filename,&content).map_err(|e|e.to_string())?;
            format!("Note saved to {filename}.")
        }
        LocalIntent::SaveNote { filename, content } => {
            let run_id = sage_core::new_id("run");
            let step_id = sage_core::new_id("stp");
            let target = format!("{}/{filename}", settings.notes_dir);
            let sreq = SageRequest::new(
                &payload.session_id,
                &payload.workspace,
                "chat",
                "save_note",
                serde_json::json!({"filename": filename, "content": content}),
            );
            let apr = state.policy.lock().expect("policy lock").build_approval(
                &run_id,
                &step_id,
                &sreq,
                sage_policy::ApprovalPreview {
                    target,
                    title: format!("Append to {filename}?"),
                    preview: content.clone(),
                    destination: None,
                    expires_in_secs: Some(300),
                    editable: true,
                },
            );
            let run = TaskRun {
                id: run_id.clone(),
                session_id: payload.session_id.clone(),
                title: format!("Save note to {filename}"),
                source: "local".into(),
                status: StepStatus::NeedsApproval,
                route_label: "Local".into(),
                steps: vec![TaskStep {
                    id: step_id,
                    run_id: run_id.clone(),
                    seq: 1,
                    title: format!("Append to {filename}"),
                    tool_name: "save_note".into(),
                    status: StepStatus::NeedsApproval,
                    detail: "Awaiting note approval.".into(),
                    undo_token: None,
                    approval_id: Some(apr.id.clone()),
                }],
                created_at: now,
                updated_at: Utc::now(),
            };
            approval = Some(apr);
            task_run = Some(run);
            format!("Preview ready for `{filename}`. Choose Allow once, Edit, or Skip.")
        }
        LocalIntent::WebSearch { query } => {
            route_label = "DuckDuckGo".into();
            match sage_tools::web_search(&query, 5, settings.providers.local_only).await {
                Ok(v) => {
                    let items = v["results"].as_array().cloned().unwrap_or_default();
                    if items.is_empty() {
                        format!("No instant results for `{query}`.")
                    } else {
                        items
                            .iter()
                            .map(|r| format!("- [{}]({}): {}", r["title"].as_str().unwrap_or(""), r["url"].as_str().unwrap_or(""), r["snippet"].as_str().unwrap_or("")))
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                }
                Err(e) => e.to_string(),
            }
        }
        LocalIntent::Weather { location } => {
            route_label = "Open-Meteo".into();
            match sage_tools::get_weather(&location, settings.providers.local_only).await {
                Ok(v) => {
                    if v["found"] == true {
                        let w = &v["weather"];
                        let others = v["otherMatches"].as_array().map(|a| {
                            a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")
                        }).unwrap_or_default();
                        let extra = if others.is_empty() { String::new() } else { format!(" (Other matches: {others})") };
                        format!(
                            "**{}**{extra}: {}°C, humidity {}%, wind {} km/h (sampled {}).",
                            v["location"].as_str().unwrap_or(&location),
                            w["temperatureC"], w["humidityPct"], w["windKmh"], w["time"].as_str().unwrap_or("")
                        )
                    } else {
                        v["message"].as_str().unwrap_or("Location not found.").to_string()
                    }
                }
                Err(e) => e.to_string(),
            }
        }
        LocalIntent::Wikipedia { topic } => {
            route_label = "Wikipedia".into();
            match sage_tools::wikipedia_summary(&topic, settings.providers.local_only).await {
                Ok(v) if v["found"] == true => format!(
                    "**{}**\n\n{}\n\nSource: {}",
                    v["title"].as_str().unwrap_or(&topic),
                    v["extract"].as_str().unwrap_or(""),
                    v["url"].as_str().unwrap_or("")
                ),
                Ok(v) => v["message"].as_str().unwrap_or("Not found.").to_string(),
                Err(e) => e.to_string(),
            }
        }
        LocalIntent::OpenWebsite { target } => {
            match sage_tools::resolve_website_url(&target, &settings.site_aliases) {
                Ok(url) => match open_path_or_uri(&url) {
                    Ok(m) => m,
                    Err(e) => e,
                },
                Err(e) => e.to_string(),
            }
        }
        LocalIntent::OpenApplication { name } => {
            let aliases = state.store.list_app_aliases().unwrap_or_default();
            let catalog = discover_apps(&aliases);
            let res = resolve_app_launch(&name, &catalog);
            if res.status == "found" && !res.matches.is_empty() {
                match open_path_or_uri(&res.matches[0].path) {
                    Ok(_) => format!("Launched **{}**.", res.matches[0].name),
                    Err(e) => e,
                }
            } else {
                res.message
            }
        }
        LocalIntent::MediaControl { action, value } => {
            match media_control_action(&action, value) {
                Ok(m) => m,
                Err(e) => e,
            }
        }
        LocalIntent::CreateWidgetPrompt { description } => {
            navigate_to = Some("widgets".to_string());
            format!("Opened **Widgets** so you can preview and pin: *{description}*.")
        }
        LocalIntent::ModelQuery { prompt } => {
            if settings.providers.local_only {
                "Offline mode is enabled. Local commands (`/timer`, `/calc`, `/status`, `/time`, `/note`, `/stopwatch`, `/pomodoro`, `/help`) work right now. Turn off Offline mode in **Connections** to use Gemini Live.".to_string()
            } else {
                // Drop MutexGuard before awaiting the channel send so the future stays Send.
                let live_handle = state.live.lock().expect("live lock").clone();
                if let Some(handle) = live_handle.filter(|h| h.session_id == payload.session_id && h.private == payload.private_mode) {
                    route_label = format!("Gemini Live ({})", handle.model);
                    match handle.tx.send(LiveOutgoing::Text { text: prompt }).await {
                        Ok(()) => "Sent to your active Gemini Live session. Listen for the spoken reply or live transcript.".to_string(),
                        Err(_) => "Gemini Live session ended before your message could be sent. Click **Start Live** to reconnect.".to_string(),
                    }
                } else {
                    route_label = "Local".into();
                    "Text-only models are disabled in Sage. Click **Start Live** to talk with Gemini Live (voice + screen share), or use offline commands like `/timer`, `/calc`, `/status`, `/time`, `/note`, and `/help`.".to_string()
                }
            }
        }
    };

    if let Some(run) = &task_run {
        if !payload.private_mode {
            state.store.save_task_run(run).map_err(|e| e.to_string())?;
        }
        if let Some(request) = &approval {
            state.pending_approvals.lock().unwrap().insert(request.id.clone(), crate::state::PendingNote {
                request: request.clone(),
                run: run.clone(),
                private: payload.private_mode,
            });
        }
    }
    if payload.private_mode {
        task_run = None;
    }

    let assistant_msg = ChatMessage {
        id: sage_core::new_id("msg"),
        session_id: payload.session_id.clone(),
        role: "assistant".into(),
        content: assistant_text,
        route: Some(route_label),
        attachments: vec![],
        included_context: included_labels,
        created_at: Utc::now(),
    };

    if payload.private_mode {
        state
            .private_messages
            .lock()
            .expect("priv lock")
            .entry(payload.session_id.clone())
            .or_default()
            .push(assistant_msg.clone());
    } else {
        state.store.save_message(&assistant_msg, false).map_err(|e| e.to_string())?;
    }

    let focus = state.focus.lock().expect("focus lock").snapshot();
    let _ = app.emit("sage:state-changed", ());
    Ok(ChatTurnResponse {
        session_id: payload.session_id,
        user_message: user_msg,
        assistant_message: assistant_msg,
        task_run,
        approval,
        navigate_to,
        focus,
    })
}

#[tauri::command]
pub fn decide_approval(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    approval_id: String,
    decision: ApprovalDecision,
    edited_text: Option<String>,
) -> Result<String, String> {
    let pending = state.pending_approvals.lock().unwrap().remove(&approval_id)
        .ok_or("Approval request not found or already resolved.")?;
    let apr = &pending.request;
    let skipped = matches!(decision, ApprovalDecision::Skip | ApprovalDecision::Deny);
    let result: Result<String, String> = (|| {
        if skipped {
            return Ok("Skipped. No changes were written.".into());
        }
        if decision != ApprovalDecision::AllowOnce || apr.tool_name != "save_note" {
            return Err("This action requires a one-time note approval.".into());
        }
        if apr.expires_at.is_some_and(|end| end <= Utc::now())
            || state.policy.lock().unwrap().mode("save_note") == sage_core::ToolPermissionMode::Disabled
            || state.cua.lock().unwrap().emergency_stopped
        {
            return Err("Approval expired, tool disabled or Sage stopped.".into());
        }
        let dir = state.settings.lock().unwrap().notes_dir.clone();
        let filename = apr.arguments["filename"].as_str().ok_or("Missing note filename.")?;
        if apr.target != format!("{dir}/{filename}") {
            return Err("Notes folder changed. Review a fresh request before saving.".into());
        }
        let content = edited_text.as_deref().filter(|_| apr.editable).unwrap_or(&apr.preview);
        let res = sage_tools::save_note_append(&state.store, &apr.id, Path::new(&dir), filename, content)
            .map_err(|e| e.to_string())?;
        Ok(format!("Saved to {} (undo token: {}).",
            res["path"].as_str().unwrap_or(filename), res["undoToken"].as_str().unwrap_or("")))
    })();
    let (status, label, detail) = match &result {
        Err(_) => (StepStatus::Failed, "failed", "Note approval failed."),
        Ok(_) if skipped => (StepStatus::Skipped, "skipped", "Note skipped."),
        Ok(_) => (StepStatus::Completed, "ok", "Note saved."),
    };
    state.record_audit(AuditEntry {
        id: sage_core::new_id("aud"),
        session_id: Some(pending.run.session_id.clone()),
        timestamp: Utc::now(),
        source: "approval".into(),
        action: apr.tool_name.clone(),
        decision: format!("{decision:?}"),
        duration_ms: 0,
        status: label.into(),
        summary: detail.into(),
    }, pending.private);
    let saved = pending.finish(&state.store, status, detail);
    let _ = app.emit("sage:state-changed", ());
    let message = result?;
    saved.map_err(|e| format!("{message} Could not update task history: {e}"))?;
    Ok(message)
}

#[tauri::command]
pub fn undo_note(state: State<'_, Arc<AppState>>, undo_token: String) -> Result<String, String> {
    sage_tools::undo_note_append(&state.store, &undo_token).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_tasks(state: State<'_, Arc<AppState>>) -> Result<Vec<TaskRun>, String> {
    state.store.list_task_runs().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_audit(state: State<'_, Arc<AppState>>) -> Result<Vec<AuditEntry>, String> {
    state.store.list_audit(100).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_session_audit(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    private_mode: Option<bool>,
    limit: Option<usize>,
) -> Result<Vec<AuditEntry>, String> {
    let cap = limit.unwrap_or(200);
    if private_mode.unwrap_or(false) {
        return Ok(state
            .private_audit
            .lock()
            .unwrap()
            .get(&session_id)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .take(cap)
            .collect());
    }
    state
        .store
        .list_audit_for_session(&session_id, cap)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_session(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: String,
) -> Result<(), String> {
    state.discard_approvals(|p| p.run.session_id == session_id);
    state.private_messages.lock().unwrap().remove(&session_id);
    state.private_audit.lock().unwrap().remove(&session_id);
    state
        .store
        .delete_session(&session_id)
        .map_err(|e| e.to_string())?;
    let _ = app.emit("sage:state-changed", ());
    Ok(())
}

#[tauri::command]
pub fn set_active_session(state: State<'_, Arc<AppState>>, session_id: String) {
    if !session_id.trim().is_empty() {
        *state.active_session_id.lock().unwrap() = session_id;
    }
}

#[tauri::command]
pub fn set_tool_execution_mode(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    mode: sage_core::ToolExecutionMode,
) -> Result<AppSettings, String> {
    let updated = {
        let mut s = state.settings.lock().unwrap();
        s.tool_execution_mode = mode;
        state.store.save_settings(&s).map_err(|e| e.to_string())?;
        s.clone()
    };
    state.policy.lock().unwrap().execution_mode = mode;
    let _ = state.store.append_audit(&AuditEntry {
        id: sage_core::new_id("aud"),
        session_id: Some(state.active_session_id.lock().unwrap().clone()),
        timestamp: Utc::now(),
        source: "settings".into(),
        action: "tool_execution_mode".into(),
        decision: format!("{mode:?}"),
        duration_ms: 0,
        status: "ok".into(),
        summary: format!("Switched tool execution mode to {mode:?}."),
    });
    refresh_tray_menu(&app, state.inner());
    let _ = app.emit("sage:state-changed", ());
    Ok(updated)
}

#[tauri::command]
pub async fn start_native_screen_share(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    all_monitors: Option<bool>,
) -> Result<serde_json::Value, String> {
    crate::vision::start_native_screen_share(&app, state.inner(), all_monitors.unwrap_or(false))
        .await
}

#[tauri::command]
pub fn toggle_compact_bar_cmd(app: AppHandle, mode: String) {
    crate::pills::toggle_compact_bar(&app, &mode);
}

#[tauri::command]
pub fn test_system_alert(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let snap = sage_windows::sample_system_status();
    let metric = if let Some(pct) = snap.battery_pct {
        format!("BAT {pct}% · RAM {:.0}%", snap.ram_usage_pct)
    } else {
        format!("CPU {:.0}% · RAM {:.0}%", snap.cpu_usage_pct, snap.ram_usage_pct)
    };
    let msg = match snap.temp_c {
        Some(t) => format!(
            "CPU {:.0}% · RAM {:.0}% ({:.1}/{:.1} GB) · Temp {:.0}°C. Closes in 10 seconds.",
            snap.cpu_usage_pct, snap.ram_usage_pct, snap.ram_used_gb, snap.ram_total_gb, t
        ),
        None => format!(
            "CPU {:.0}% · RAM {:.0}% ({:.1}/{:.1} GB). Closes in 10 seconds.",
            snap.cpu_usage_pct, snap.ram_usage_pct, snap.ram_used_gb, snap.ram_total_gb
        ),
    };
    crate::notifications::push_toast(
        &app,
        state.inner(),
        "warning",
        "test_health",
        "System Health Preview",
        &msg,
        Some(metric),
    );
    Ok(())
}

#[tauri::command]
pub fn emergency_stop(app: AppHandle, state: State<'_, Arc<AppState>>) -> String {
    let msg = state.emergency_stop_all(&app);
    refresh_tray_menu(&app, state.inner());
    let _ = app.emit("sage:state-changed", ());
    msg
}

#[tauri::command]
pub fn resume_from_stop(state: State<'_, Arc<AppState>>) {
    state.cua.lock().expect("cua lock").emergency_stopped = false;
}

#[tauri::command]
pub fn get_focus_snapshot(state: State<'_, Arc<AppState>>) -> FocusSnapshot {
    state.focus.lock().expect("focus lock").snapshot()
}

#[tauri::command]
pub fn start_timer(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    request_id: Option<String>,
    label: String,
    duration_secs: u64,
    is_reminder: bool,
) -> Result<TimerEntry, String> {
    let rid = request_id.unwrap_or_else(|| sage_core::new_id("req"));
    let kind = if is_reminder { TimerKind::Reminder } else { TimerKind::Countdown };
    let entry = state
        .focus
        .lock()
        .expect("focus lock")
        .start_countdown(&rid, &label, duration_secs, kind)?;
    sync_timer_pills_async(app.clone(), state.inner().clone());
    apply_bar_style(&app, state.inner());
    refresh_tray_menu(&app, state.inner());
    let _ = app.emit("sage:state-changed", ());
    Ok(entry)
}

#[tauri::command]
pub fn start_stopwatch(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    label: String,
) -> TimerEntry {
    let rid = sage_core::new_id("req");
    let sw = state
        .focus
        .lock()
        .expect("focus lock")
        .start_stopwatch(&rid, &label);
    sync_timer_pills_async(app.clone(), state.inner().clone());
    apply_bar_style(&app, state.inner());
    refresh_tray_menu(&app, state.inner());
    let _ = app.emit("sage:state-changed", ());
    sw
}

#[tauri::command]
pub fn start_pomodoro(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    focus_mins: u32,
    break_mins: u32,
    cycles: u32,
) -> Result<TimerEntry, String> {
    let rid = sage_core::new_id("req");
    let p = state
        .focus
        .lock()
        .expect("focus lock")
        .start_pomodoro(&rid, focus_mins, break_mins, cycles)?;
    sync_timer_pills_async(app.clone(), state.inner().clone());
    apply_bar_style(&app, state.inner());
    refresh_tray_menu(&app, state.inner());
    let _ = app.emit("sage:state-changed", ());
    Ok(p)
}

#[tauri::command]
pub fn manage_timer(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    action: String,
) -> Result<TimerEntry, String> {
    let res = state.focus.lock().expect("focus lock").manage_timer(&id, &action)?;
    sync_timer_pills_async(app.clone(), state.inner().clone());
    apply_bar_style(&app, state.inner());
    refresh_tray_menu(&app, state.inner());
    let _ = app.emit("sage:state-changed", ());
    Ok(res)
}

#[tauri::command]
pub fn dismiss_timer(app: AppHandle, state: State<'_, Arc<AppState>>, id: String) {
    state.focus.lock().expect("focus lock").remove_timer(&id);
    sync_timer_pills_async(app.clone(), state.inner().clone());
    apply_bar_style(&app, state.inner());
    refresh_tray_menu(&app, state.inner());
    let _ = app.emit("sage:state-changed", ());
}

#[tauri::command]
pub fn pause_all_timers(app: AppHandle, state: State<'_, Arc<AppState>>) -> usize {
    let n = state.focus.lock().expect("focus lock").pause_all_timers();
    refresh_tray_menu(&app, state.inner());
    let _ = app.emit("sage:state-changed", ());
    n
}

#[tauri::command]
pub fn resume_all_timers(app: AppHandle, state: State<'_, Arc<AppState>>) -> usize {
    let n = state.focus.lock().expect("focus lock").resume_all_timers();
    refresh_tray_menu(&app, state.inner());
    let _ = app.emit("sage:state-changed", ());
    n
}

#[tauri::command]
pub fn set_timer_pills_hidden(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    hidden: bool,
) -> FocusSnapshot {
    let snap = {
        let mut focus = state.focus.lock().expect("focus lock");
        focus.set_pills_hidden(hidden);
        focus.snapshot()
    };
    let mut settings = state.settings.lock().expect("settings lock");
    settings.focus.timer_pills_hidden = hidden;
    let _ = state.store.save_settings(&settings);
    drop(settings);
    sync_timer_pills_async(app.clone(), state.inner().clone());
    apply_bar_style(&app, state.inner());
    refresh_tray_menu(&app, state.inner());
    let _ = app.emit("sage:state-changed", ());
    snap
}

#[tauri::command]
pub fn set_eye_care_pill_hidden(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    hidden: bool,
) -> FocusSnapshot {
    let snap = {
        let mut focus = state.focus.lock().expect("focus lock");
        focus.set_eye_care_pill_hidden(hidden);
        focus.snapshot()
    };
    sync_timer_pills_async(app.clone(), state.inner().clone());
    apply_bar_style(&app, state.inner());
    refresh_tray_menu(&app, state.inner());
    let _ = app.emit("sage:state-changed", ());
    snap
}

#[tauri::command]
pub fn reset_eye_care(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<FocusSnapshot, String> {
    let snap = {
        let mut focus = state.focus.lock().expect("focus lock");
        focus.reset_eye_care()?;
        focus.snapshot()
    };
    refresh_tray_menu(&app, state.inner());
    let _ = app.emit("sage:state-changed", ());
    Ok(snap)
}

#[tauri::command]
pub fn stop_all_timers(app: AppHandle, state: State<'_, Arc<AppState>>) -> usize {
    let n = state.focus.lock().expect("focus lock").stop_all_timers();
    sync_timer_pills_async(app.clone(), state.inner().clone());
    apply_bar_style(&app, state.inner());
    refresh_tray_menu(&app, state.inner());
    let _ = app.emit("sage:state-changed", ());
    n
}

#[tauri::command]
pub fn set_strict_eye_care(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<FocusSnapshot, String> {
    let snap = {
        let mut focus = state.focus.lock().expect("focus lock");
        focus.set_eye_care_enabled(enabled)?;
        focus.snapshot()
    };
    let mut settings = state.settings.lock().expect("settings lock");
    settings.focus.strict_eye_care_enabled = enabled;
    let _ = state.store.save_settings(&settings);
    drop(settings);
    sync_timer_pills_async(app.clone(), state.inner().clone());
    apply_bar_style(&app, state.inner());
    refresh_tray_menu(&app, state.inner());
    let _ = app.emit("sage:state-changed", ());
    Ok(snap)
}

#[tauri::command]
pub fn list_widgets(state: State<'_, Arc<AppState>>) -> Result<Vec<WidgetRecord>, String> {
    state.store.list_widgets().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_widget(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    mut widget: WidgetRecord,
) -> Result<WidgetRecord, String> {
    // Reject invalid HTML/CSS blocks without replacing working version.
    for block in &widget.blocks {
        if let sage_widgets::WidgetBlock::Html { html, css, .. } = block {
            sage_widgets::sanitize_widget_html(html, css)?;
        }
    }
    if let Ok(existing) = state.store.list_widgets() {
        if let Some(prev) = existing.iter().find(|w| w.id == widget.id) {
            state
                .widget_history
                .lock()
                .expect("hist lock")
                .record_before_edit(prev);
        }
    }
    widget.revision += 1;
    widget.updated_at = Utc::now();
    state.store.save_widget(&widget).map_err(|e| e.to_string())?;
    if let Some(win) = app.get_webview_window(&format!("widget-{}", widget.id)) {
        let _ = win.set_always_on_top(widget.window.always_on_top);
        let _ = win.set_ignore_cursor_events(widget.window.click_through);
    }
    let _ = app.emit("sage:widgets-changed", ());
    let _ = app.emit("sage:state-changed", ());
    Ok(widget)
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
    let widgets = state.store.list_widgets().map_err(|e| e.to_string())?;
    let current = widgets
        .into_iter()
        .find(|w| w.id == widget_id)
        .ok_or_else(|| "Widget not found.".to_string())?;
    let outcome = update_checklist_item(&current, &block_id, item_index, new_text, expected_revision);
    if outcome.applied {
        state
            .widget_history
            .lock()
            .expect("hist lock")
            .record_before_edit(&current);
        state
            .store
            .save_widget(&outcome.widget)
            .map_err(|e| e.to_string())?;
        let _ = app.emit("sage:widgets-changed", ());
        let _ = app.emit("sage:state-changed", ());
    }
    Ok(outcome)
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
    let widgets = state.store.list_widgets().map_err(|e| e.to_string())?;
    let current = widgets
        .into_iter()
        .find(|w| w.id == widget_id)
        .ok_or_else(|| "Widget not found.".to_string())?;
    let outcome = toggle_checklist_item(&current, &block_id, item_index, expected_revision);
    if outcome.applied {
        state
            .widget_history
            .lock()
            .expect("hist lock")
            .record_before_edit(&current);
        state
            .store
            .save_widget(&outcome.widget)
            .map_err(|e| e.to_string())?;
        let _ = app.emit("sage:widgets-changed", ());
        let _ = app.emit("sage:state-changed", ());
    }
    Ok(outcome)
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
    let widgets = state.store.list_widgets().map_err(|e| e.to_string())?;
    let current = widgets
        .into_iter()
        .find(|w| w.id == widget_id)
        .ok_or_else(|| "Widget not found.".to_string())?;
    let outcome = update_text_block(&current, &block_id, new_value, expected_revision);
    if outcome.applied {
        state
            .widget_history
            .lock()
            .expect("hist lock")
            .record_before_edit(&current);
        state
            .store
            .save_widget(&outcome.widget)
            .map_err(|e| e.to_string())?;
        let _ = app.emit("sage:widgets-changed", ());
        let _ = app.emit("sage:state-changed", ());
    }
    Ok(outcome)
}

#[tauri::command]
pub fn delete_widget(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), String> {
    state.store.delete_widget(&id).map_err(|e| e.to_string())?;
    if let Some(w) = app.get_webview_window(&format!("widget-{id}")) {
        let _ = w.close();
    }
    let _ = app.emit("sage:widgets-changed", ());
    let _ = app.emit("sage:state-changed", ());
    Ok(())
}

#[tauri::command]
pub fn undo_widget(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Option<WidgetRecord>, String> {
    let current = state
        .store
        .list_widgets()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|w| w.id == id);
    let Some(cur) = current else { return Ok(None) };
    let prev = state.widget_history.lock().expect("hist lock").undo(&cur);
    if let Some(ref w) = prev {
        state.store.save_widget(w).map_err(|e| e.to_string())?;
        let _ = app.emit("sage:widgets-changed", ());
        let _ = app.emit("sage:state-changed", ());
    }
    Ok(prev)
}

#[tauri::command]
pub fn redo_widget(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Option<WidgetRecord>, String> {
    let current = state
        .store
        .list_widgets()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|w| w.id == id);
    let Some(cur) = current else { return Ok(None) };
    let next = state.widget_history.lock().expect("hist lock").redo(&cur);
    if let Some(ref w) = next {
        state.store.save_widget(w).map_err(|e| e.to_string())?;
        let _ = app.emit("sage:widgets-changed", ());
        let _ = app.emit("sage:state-changed", ());
    }
    Ok(next)
}

#[tauri::command]
pub fn render_widget_srcdoc(
    state: State<'_, Arc<AppState>>,
    html: String,
    css: String,
) -> Result<String, String> {
    let settings = state.settings.lock().expect("settings lock").clone();
    let tv = *state.theme_version.lock().expect("tv lock");
    let palette = derive_palette(&settings.appearance.accent_color, settings.appearance.theme_mode, tv);
    build_isolated_srcdoc(&html, &css, &palette)
}

#[tauri::command]
pub fn save_layout(state: State<'_, Arc<AppState>>, name: String) -> Result<NamedLayout, String> {
    let widgets = state.store.list_widgets().map_err(|e| e.to_string())?;
    let layout = NamedLayout {
        name,
        widgets: widgets.into_iter().map(|w| (w.id, w.window)).collect(),
        saved_at: Utc::now(),
    };
    state.store.save_layout(&layout).map_err(|e| e.to_string())?;
    Ok(layout)
}

#[tauri::command]
pub fn unlock_all_panels(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<usize, String> {
    let widgets = state.store.list_widgets().map_err(|e| e.to_string())?;
    let mut count = 0;
    for mut w in widgets {
        if w.window.click_through || w.window.locked {
            w.window.click_through = false;
            w.window.locked = false;
            state.store.save_widget(&w).map_err(|e| e.to_string())?;
            if let Some(win) = app.get_webview_window(&format!("widget-{}", w.id)) {
                let _ = win.set_ignore_cursor_events(false);
            }
            count += 1;
        }
    }
    let _ = app.emit("sage:state-changed", ());
    Ok(count)
}

#[tauri::command]
pub async fn open_widget_window(app: AppHandle, widget: WidgetRecord) -> Result<(), String> {
    let label = format!("widget-{}", widget.id);
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.set_always_on_top(widget.window.always_on_top);
        let _ = win.set_ignore_cursor_events(widget.window.click_through);
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        return Ok(());
    }
    let widget_id_json = serde_json::to_string(&widget.id).unwrap_or_else(|_| "\"\"".into());
    let init_script = format!(
        "window.__SAGE_VIEW__ = 'widget'; window.__SAGE_WIDGET_ID__ = {widget_id_json};"
    );
    // Keep WebviewUrl::App clean ("index.html") so embedded asset lookup never breaks on Windows WebView2.
    let url = WebviewUrl::App("index.html".into());
    let w = widget.window.bounds_dip[2].clamp(240, 1200) as f64;
    let h = widget.window.bounds_dip[3].clamp(150, 900) as f64;
    let win = WebviewWindowBuilder::new(&app, &label, url)
        .title(&widget.title)
        .initialization_script(&init_script)
        .inner_size(w, h)
        .min_inner_size(220.0, 130.0)
        .always_on_top(widget.window.always_on_top)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(true)
        .skip_taskbar(true)
        .center()
        .build()
        .map_err(|e| e.to_string())?;
    let _ = win.set_ignore_cursor_events(widget.window.click_through);
    Ok(())
}

#[tauri::command]
pub async fn show_window(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    label: String,
) -> Result<(), String> {
    match label.as_str() {
        "compact" | "compact-ai" => return open_compact_bar(&app, state.inner(), "ai", false),
        "compact-dictation" => return open_compact_bar(&app, state.inner(), "dictation", false),
        "compact-translate" => return open_compact_bar(&app, state.inner(), "translate", false),
        _ => {}
    }
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        return Ok(());
    }
    Ok(())
}

#[tauri::command]
pub fn close_window(app: AppHandle, label: String) -> Result<(), String> {
    if label == "main" {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.hide();
        }
        return Ok(());
    }
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.close();
    }
    Ok(())
}

#[tauri::command]
pub fn list_apps(state: State<'_, Arc<AppState>>) -> Vec<AppEntry> {
    let aliases = state.store.list_app_aliases().unwrap_or_default();
    discover_apps(&aliases)
}

#[tauri::command]
pub fn launch_app(state: State<'_, Arc<AppState>>, query: String) -> AppLaunchResult {
    let aliases = state.store.list_app_aliases().unwrap_or_default();
    let catalog = discover_apps(&aliases);
    let mut res = resolve_app_launch(&query, &catalog);
    if res.status == "found" && !res.matches.is_empty() {
        match open_path_or_uri(&res.matches[0].path) {
            Ok(msg) => {
                res.status = "launched".into();
                res.message = msg;
            }
            Err(e) => {
                res.status = "blocked".into();
                res.message = e;
            }
        }
    }
    res
}

#[tauri::command]
pub fn save_app_alias(state: State<'_, Arc<AppState>>, alias: String, target_path: String) -> Result<(), String> {
    state
        .store
        .save_app_alias(&alias, &target_path)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_settings_catalog() -> SettingsCatalogPayload {
    let entries = build_settings_catalog();
    let report = coverage_report(&entries);
    SettingsCatalogPayload { entries, report }
}

#[tauri::command]
pub fn open_windows_setting(uri: String) -> Result<String, String> {
    if !uri.starts_with("ms-settings:") {
        return Err("Only ms-settings: URIs are allowed here.".into());
    }
    open_path_or_uri(&uri)
}

#[tauri::command]
pub fn sample_system() -> SystemStatusSnapshot {
    sample_system_status()
}

#[tauri::command]
pub fn media_control(action: String, value: Option<u8>) -> Result<String, String> {
    media_control_action(&action, value)
}

#[tauri::command]
pub fn request_power_action(
    state: State<'_, Arc<AppState>>,
    action: String,
) -> PowerConfirmChallenge {
    let token = sage_core::new_id("pwr");
    let exp = Utc::now() + Duration::seconds(60);
    let mut challenges = state.pending_power_tokens.lock().expect("pwr lock");
    challenges.clear();
    challenges.insert(token.clone(), (action.clone(), exp));
    PowerConfirmChallenge {
        token,
        action: action.clone(),
        message: format!("Confirm {action} now? Save work before proceeding. This request expires in 60 seconds."),
        expires_at: exp.to_rfc3339(),
    }
}

#[tauri::command]
pub async fn confirm_power_action(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    token: String,
) -> Result<String, String> {
    let (action, exp) = state
        .pending_power_tokens
        .lock()
        .expect("pwr lock")
        .remove(&token)
        .ok_or_else(|| "Confirmation token invalid or already used.".to_string())?;
    if Utc::now() > exp {
        return Err("Power confirmation expired. No action was executed.".into());
    }
    sage_tools::validate_power_action(&action)?;
    let cancelled = state.cancel_token.lock().unwrap().clone();
    let check_mode = || {
        if cancelled.is_cancelled()
            || state.is_eye_care_blackout()
            || state.cua.lock().unwrap().emergency_stopped
        {
            return None;
        }
        let m = state.policy.lock().unwrap().mode("power_control");
        (m != sage_core::ToolPermissionMode::Disabled).then_some(m)
    };
    let Some(mode) = check_mode() else {
        return Err("Power control disabled.".into());
    };
    // In Normal mode, a WebView token alone is never consent; Turbo executes immediately.
    if mode == sage_core::ToolPermissionMode::Ask {
        crate::tools::confirm(
            &app,
            &action,
            "Save your work before proceeding. This affects your Windows session.",
        )
        .await?;
    }
    if Utc::now() > exp || check_mode().is_none() {
        return Err("Confirmation expired or cancelled.".into());
    }
    execute_power_action(&action)
}

#[tauri::command]
pub fn list_annotations(state: State<'_, Arc<AppState>>) -> Vec<Annotation> {
    let mut ov = state.overlay.lock().expect("ov lock");
    let _ = ov.expire_stale();
    ov.list()
}

#[tauri::command]
pub fn apply_annotation_op(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    op: AnnotationOp,
) -> Vec<Annotation> {
    let list = {
        let mut ov = state.overlay.lock().expect("ov lock");
        ov.apply(op);
        ov.list()
    };
    crate::overlay::sync_overlay(&app, state.inner());
    list
}

#[tauri::command]
pub fn clear_guide_overlay(app: AppHandle, state: State<'_, Arc<AppState>>) {
    crate::overlay::clear_annotations(&app, state.inner());
}

#[tauri::command]
pub fn preview_guide_demo(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    kind: String,
) -> Vec<Annotation> {
    let m = sage_windows::get_screen_metrics();
    let (scale, _, _, _, _) = crate::overlay::monitor_scale_and_bounds(&app);
    let sf = scale.max(1.0) as f32;
    let sw = (m.primary_width.max(1) as f32) / sf;
    let sh = (m.primary_height.max(1) as f32) / sf;
    let accent = state.settings.lock().unwrap().appearance.accent_color.clone();
    let ann = match kind.as_str() {
        "arrow" => Annotation {
            id: sage_core::new_id("ann"),
            kind: sage_overlay::AnnotationKind::Arrow,
            monitor_id: "primary".into(),
            x: sw * 0.34,
            y: sh * 0.28,
            width: sw * 0.16,
            height: sh * 0.12,
            stroke_width: 3.5,
            corner_radius: 8.0,
            color: accent,
            fill_color: None,
            opacity: 0.96,
            text: Some("Click this control".into()),
            emoji: None,
            font_size: 14.0,
            pulse: true,
            anchor_id: None,
            accessible_label: "Click this control".into(),
            created_at: Utc::now(),
            lifetime_secs: Some(6),
            end_x: Some(sw * 0.50),
            end_y: Some(sh * 0.44),
            step_number: Some(1),
        },
        "spotlight" => Annotation {
            id: sage_core::new_id("ann"),
            kind: sage_overlay::AnnotationKind::Spotlight,
            monitor_id: "primary".into(),
            x: sw * 0.35,
            y: sh * 0.34,
            width: (sw * 0.30).max(200.0),
            height: 92.0,
            stroke_width: 3.0,
            corner_radius: 16.0,
            color: accent,
            fill_color: None,
            opacity: 0.96,
            text: Some("Focus here · click passes straight through".into()),
            emoji: None,
            font_size: 14.0,
            pulse: true,
            anchor_id: None,
            accessible_label: "Spotlight demo".into(),
            created_at: Utc::now(),
            lifetime_secs: Some(6),
            end_x: None,
            end_y: None,
            step_number: None,
        },
        _ => Annotation {
            id: sage_core::new_id("ann"),
            kind: sage_overlay::AnnotationKind::Pointer,
            monitor_id: "primary".into(),
            x: sw * 0.50,
            y: sh * 0.42,
            width: 58.0,
            height: 58.0,
            stroke_width: 3.0,
            corner_radius: 999.0,
            color: accent,
            fill_color: None,
            opacity: 0.96,
            text: Some("Click here (Sage Guide)".into()),
            emoji: None,
            font_size: 14.0,
            pulse: true,
            anchor_id: None,
            accessible_label: "Click here".into(),
            created_at: Utc::now(),
            lifetime_secs: Some(6),
            end_x: None,
            end_y: None,
            step_number: Some(1),
        },
    };
    crate::overlay::push_annotation(&app, state.inner(), ann)
}

#[tauri::command]
pub fn set_control_mode(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    mode: ControlMode,
) -> RuntimeSnapshot {
    state.set_control_mode(mode);
    let snap = state.runtime_snapshot();
    let _ = app.emit("sage:state-changed", ());
    snap
}

#[tauri::command]
pub fn cua_self_test(state: State<'_, Arc<AppState>>) -> sage_cua::CuaDriverStatus {
    state.cua.lock().expect("cua lock").run_self_test()
}

#[tauri::command]
pub fn cua_list_windows() -> Vec<sage_windows::WindowInfo> {
    sage_windows::list_open_windows()
}

#[tauri::command]
pub fn cua_screen_info() -> sage_windows::ScreenMetrics {
    sage_windows::get_screen_metrics()
}

#[tauri::command]
pub fn cua_focus_window(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    query: String,
    hwnd: Option<isize>,
) -> sage_cua::CuaExecutionResult {
    let res = state
        .cua
        .lock()
        .expect("cua lock")
        .execute_action(&sage_cua::CuaAction::FocusWindow { query, hwnd }, 0, false);
    let _ = app.emit("sage:state-changed", ());
    res
}

#[tauri::command]
pub async fn cua_execute(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    action: sage_cua::CuaAction,
) -> Result<sage_cua::CuaExecutionResult, String> {
    let speed = state.settings.lock().unwrap().cursor_speed;
    let token = state.cancel_token.lock().unwrap().clone();
    let state_bg = Arc::clone(state.inner());
    let action_bg = action.clone();
    let is_text_entry = matches!(action, sage_cua::CuaAction::TypeText { .. });
    let audit_action = match &action {
        sage_cua::CuaAction::FindControl { .. } => "find_control",
        sage_cua::CuaAction::ReadValue { .. } => "read_value",
        sage_cua::CuaAction::Highlight { .. } => "highlight",
        sage_cua::CuaAction::WaitFor { .. } => "wait_for",
        sage_cua::CuaAction::FocusWindow { .. } => "focus_window",
        sage_cua::CuaAction::Move { .. } => "move",
        sage_cua::CuaAction::Click { .. } => "click",
        sage_cua::CuaAction::Scroll { .. } => "scroll",
        sage_cua::CuaAction::Drag { .. } => "drag",
        sage_cua::CuaAction::TypeText { .. } => "type_text",
        sage_cua::CuaAction::PressKeys { .. } => "press_keys",
        sage_cua::CuaAction::Invoke { .. } => "invoke",
    };
    let res = tokio::task::spawn_blocking(move || {
        let watch = match sage_cua::takeover::Watch::begin() {
            Ok(w) => w,
            Err(err) => {
                let m = sage_windows::get_screen_metrics();
                let (fg_title, fg_proc) = sage_windows::get_active_window_summary();
                return sage_cua::CuaExecutionResult {
                    ok: false,
                    outcome: "blocked".into(),
                    summary: err,
                    foreground_window: fg_title,
                    foreground_process: fg_proc,
                    cursor_x: m.cursor_x,
                    cursor_y: m.cursor_y,
                };
            }
        };
        let is_sensitive = if is_text_entry {
            match sage_cua::access::password_focused() {
                Ok(flag) => flag,
                Err(err) => {
                    let m = sage_windows::get_screen_metrics();
                    let (fg_title, fg_proc) = sage_windows::get_active_window_summary();
                    return sage_cua::CuaExecutionResult {
                        ok: false,
                        outcome: "blocked".into(),
                        summary: err,
                        foreground_window: fg_title,
                        foreground_process: fg_proc,
                        cursor_x: m.cursor_x,
                        cursor_y: m.cursor_y,
                    };
                }
            }
        } else {
            false
        };
        let active = || !token.is_cancelled() && watch.active();
        state_bg.cua.lock().unwrap().execute_guarded(
            &action_bg,
            0,
            is_sensitive,
            &sage_cua::Motion {
                speed,
                active: &active,
            },
        )
    })
    .await
    .unwrap_or_else(|e| {
        let m = sage_windows::get_screen_metrics();
        sage_cua::CuaExecutionResult {
            ok: false,
            outcome: "failed".into(),
            summary: format!("Desktop action task failed: {e}"),
            foreground_window: None,
            foreground_process: None,
            cursor_x: m.cursor_x,
            cursor_y: m.cursor_y,
        }
    });
    if let sage_cua::CuaAction::Highlight { ref label, .. } = action {
        if res.ok {
            let m = sage_windows::get_screen_metrics();
            let (scale, _, _, _, _) = crate::overlay::monitor_scale_and_bounds(&app);
            let sf = scale.max(1.0) as f32;
            let sw = (m.primary_width.max(1) as f32) / sf;
            let sh = (m.primary_height.max(1) as f32) / sf;
            let ann = Annotation {
                id: sage_core::new_id("ann"),
                kind: sage_overlay::AnnotationKind::Pointer,
                monitor_id: "primary".to_string(),
                x: sw * 0.50,
                y: sh * 0.42,
                width: 60.0,
                height: 60.0,
                stroke_width: 3.0,
                corner_radius: 999.0,
                color: state
                    .settings
                    .lock()
                    .expect("settings lock")
                    .appearance
                    .accent_color
                    .clone(),
                fill_color: None,
                opacity: 0.96,
                text: Some(label.clone()),
                emoji: None,
                font_size: 14.0,
                pulse: true,
                anchor_id: None,
                accessible_label: label.clone(),
                created_at: Utc::now(),
                lifetime_secs: Some(6),
                end_x: None,
                end_y: None,
                step_number: Some(1),
            };
            crate::overlay::push_annotation(&app, state.inner(), ann);
        }
    }
    let decision_label = if state.policy.lock().unwrap().execution_mode == sage_core::ToolExecutionMode::Turbo {
        "Turbo (auto)"
    } else {
        "default_mode"
    };
    let _ = state.store.append_audit(&AuditEntry {
        id: sage_core::new_id("aud"),
        session_id: Some(state.active_session_id.lock().unwrap().clone()),
        timestamp: Utc::now(),
        source: "cua".into(),
        action: audit_action.into(),
        decision: decision_label.into(),
        duration_ms: 0,
        status: if res.ok { "ok".into() } else { res.outcome.clone() },
        summary: res.summary.clone(),
    });
    let _ = app.emit("sage:state-changed", ());
    Ok(res)
}

#[tauri::command]
pub fn cua_grant_app(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    process_name: String,
    window_title: String,
) -> sage_cua::CuaGrant {
    let s = state.settings.lock().expect("settings lock").clone();
    let g = state.cua.lock().expect("cua lock").grant_execute(
        process_name,
        window_title,
        s.cua_max_actions,
        s.cua_max_duration_secs,
    );
    let _ = app.emit("sage:state-changed", ());
    g
}

#[tauri::command]
pub fn cua_clear_grant(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> RuntimeSnapshot {
    state.cua.lock().expect("cua lock").clear_grant();
    let snap = state.runtime_snapshot();
    let _ = app.emit("sage:state-changed", ());
    snap
}

#[tauri::command]
pub fn trigger_voice_toggle(app: AppHandle, state: State<'_, Arc<AppState>>) {
    crate::tray::trigger_voice_toggle(&app, state.inner());
}

#[tauri::command]
pub fn start_sharing_metadata(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    source: CaptureSource,
    recipient_model: String,
) -> Result<RuntimeSnapshot, String> {
    if state.settings.lock().expect("settings lock").providers.local_only {
        return Err("Live cloud screen sharing is blocked in Local only mode.".into());
    }
    if state.live.lock().unwrap().is_none() {
        return Err("Start Live before sharing.".into());
    }
    *state.frame_filter.lock().unwrap() = Default::default();
    let mut share = state.share.lock().expect("share lock");
    share.active = true;
    share.mode = "live".into();
    share.source = Some(source);
    share.recipient_model = Some(recipient_model);
    share.started_at = Some(Utc::now());
    drop(share);
    refresh_tray_menu(&app, state.inner());
    let snap = state.runtime_snapshot();
    let _ = app.emit("sage:state-changed", ());
    Ok(snap)
}

#[tauri::command]
pub fn stop_sharing(app: AppHandle, state: State<'_, Arc<AppState>>) -> RuntimeSnapshot {
    crate::vision::stop_native_screen_share(&state);
    {
        let mut share = state.share.lock().expect("share lock");
        let mut q = state.frame_queue.lock().expect("q lock");
        share.stop("user_stopped", &mut q);
    }
    refresh_tray_menu(&app, state.inner());
    let snap = state.runtime_snapshot();
    let _ = app.emit("sage:state-changed", ());
    snap
}

#[tauri::command]
pub fn set_audio_muted(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    muted: bool,
) -> sage_audio::AudioPipelineStatus {
    if muted {
        state.cancel_dictation();
    }
    let status = {
        let mut audio = state.audio.lock().expect("audio lock");
        audio.set_muted(muted);
        audio.clone()
    };
    let live_handle = state.live.lock().expect("live lock").clone();
    if let Some(handle) = live_handle {
        if muted {
            let _ = handle.tx.try_send(LiveOutgoing::AudioStreamEnd);
            *state.voice_state.lock().expect("voice lock") = VoiceState::Ready;
        } else {
            *state.voice_state.lock().expect("voice lock") = VoiceState::Listening;
        }
    }
    let mut settings = state.settings.lock().expect("settings lock");
    settings.voice.muted = muted;
    let _ = state.store.save_settings(&settings);
    drop(settings);
    refresh_tray_menu(&app, state.inner());
    let _ = app.emit("sage:state-changed", ());
    status
}

#[tauri::command]
pub async fn live_start(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    session_id: Option<String>,
    workspace: String,
    private_mode: bool,
    excluded_memory_ids: Vec<String>,
) -> Result<serde_json::Value, String> {
    let (model, api_version, setup_mode) = start_live_session(
        app,
        state.inner().clone(),
        session_id,
        workspace,
        private_mode,
        excluded_memory_ids,
    )
    .await?;
    Ok(serde_json::json!({
        "model": model,
        "apiVersion": api_version,
        "setupMode": setup_mode,
    }))
}

#[tauri::command]
pub fn live_stop(app: AppHandle, state: State<'_, Arc<AppState>>) {
    stop_live_session(&app, &state);
}

#[tauri::command]
pub async fn live_send_audio(
    state: State<'_, Arc<AppState>>,
    data: String,
    sample_rate: u32,
) -> Result<(), String> {
    if state.audio.lock().expect("audio lock").muted {
        return Ok(());
    }
    let maybe_tx = state.live.lock().expect("live lock").as_ref().map(|h| h.tx.clone());
    let Some(tx) = maybe_tx else {
        return Ok(());
    };
    tx.try_send(LiveOutgoing::Audio {
        data,
        sample_rate: if sample_rate == 0 { 16_000 } else { sample_rate },
    })
    .map_err(|_| "Audio queue full or Gemini Live session closed.".to_string())
}

#[tauri::command]
pub async fn live_send_video(
    state: State<'_, Arc<AppState>>,
    data: String,
    mime_type: Option<String>,
    force: Option<bool>,
) -> Result<(), String> {
    if !state.share.lock().unwrap().active {
        return Err("Select a screen before sending images.".into());
    }
    if !state
        .frame_filter
        .lock()
        .unwrap()
        .accept(data.as_bytes(), force.unwrap_or(false))
    {
        return Ok(());
    }
    let live=state.live.lock().unwrap().clone().ok_or("Start Gemini Live first.")?;
    let mut gate=live.vision.gate.lock().await;
    if gate.is_some_and(|t| t.elapsed()<std::time::Duration::from_secs(1)){return Ok(())}
    if !state.share.lock().unwrap().active || state.settings.lock().unwrap().providers.local_only || state.is_eye_care_blackout(){return Err("Capture stopped.".into())}
    let (sent,ack)=tokio::sync::oneshot::channel();
    let live_cancel=live.cancel.clone();
    live.tx.try_send(LiveOutgoing::Video {
        data, mime_type:mime_type.unwrap_or_else(||"image/jpeg".to_string()),
        sent:Some(sent),cancel:Some(live.cancel),
    }).map_err(|_|"Video frame dropped.")?;
    tokio::select!{
        biased;
        _=live_cancel.cancelled()=>return Err("Video stopped.".into()),
        res=tokio::time::timeout(std::time::Duration::from_secs(8),ack)=>match res{
            Ok(Ok(()))=>{},
            _=>return Err("Video stopped.".into()),
        }
    }
    *gate=Some(std::time::Instant::now());
    *live.vision.latest.lock().unwrap()=None;
    Ok(())
}

#[tauri::command]
pub async fn live_send_text(state: State<'_, Arc<AppState>>, text: String) -> Result<(), String> {
    let maybe_tx = state.live.lock().expect("live lock").as_ref().map(|h| h.tx.clone());
    let Some(tx) = maybe_tx else {
        return Err("Start Gemini Live first.".to_string());
    };
    tx.send(LiveOutgoing::Text { text })
        .await
        .map_err(|_| "Gemini Live session closed.".to_string())
}

#[tauri::command]
pub async fn list_gemini_live_models(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<LiveModelInfo>, String> {
    let local_only = state.settings.lock().expect("settings lock").providers.local_only;
    let key = state.store.get_secret("GEMINI_API_KEY").unwrap_or_default();
    sage_models::list_gemini_live_models(&key, local_only)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_preset_live_models() -> Vec<LiveModelInfo> {
    sage_models::preset_live_models()
}

#[tauri::command]
pub fn list_memories(
    state: State<'_, Arc<AppState>>,
    workspace: String,
    query: Option<String>,
) -> Result<Vec<MemoryEntry>, String> {
    state
        .store
        .recall_memories(&workspace, query.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_memory(
    state: State<'_, Arc<AppState>>,
    workspace: String,
    category: String,
    content: String,
    pinned: bool,
    private_mode: bool,
) -> Result<MemoryEntry, String> {
    let now = Utc::now();
    let entry = MemoryEntry {
        id: sage_core::new_id("mem"),
        workspace,
        category,
        content,
        pinned,
        created_at: now,
        updated_at: now,
    };
    state
        .store
        .save_memory(&entry, private_mode)
        .map_err(|e| e.to_string())?;
    Ok(entry)
}

#[tauri::command]
pub fn delete_memory(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    state.store.delete_memory(&id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_memories(state: State<'_, Arc<AppState>>, workspace: String) -> Result<(), String> {
    state
        .store
        .clear_memories(&workspace)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn test_provider(
    state: State<'_, Arc<AppState>>,
    provider: String,
) -> Result<ConnectionTestResult, String> {
    let settings = state.settings.lock().expect("settings lock").clone();
    match provider.as_str() {
        "gemini_live" => {
            let key = state.store.get_secret("GEMINI_API_KEY").unwrap_or_default();
            sage_models::test_gemini_live(
                &key,
                &settings.providers.gemini_live_model,
                &settings.providers.gemini_live_api_version,
                &settings.voice.voice_name,
                settings.providers.local_only,
            )
            .await
            .map_err(|e| e.to_string())
        }
        other => Err(format!("Unsupported provider: {other} (only Gemini Live is enabled).")),
    }
}

#[tauri::command]
pub fn list_mcp_servers(state: State<'_, Arc<AppState>>) -> Result<Vec<McpServerConfig>, String> {
    state.store.list_mcp_servers().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_mcp_server(
    state: State<'_, Arc<AppState>>,
    server: McpServerConfig,
) -> Result<Vec<McpServerConfig>, String> {
    if server.transport == "builtin" {
        return Err("The built-in server is managed by Sage.".into());
    }
    sage_mcp::validate(&server, false).map_err(|e| e.to_string())?;
    state.mcp_tools.lock().unwrap().remove(&server.id);
    state
        .store
        .save_mcp_server(&server)
        .map_err(|e| e.to_string())?;
    state.store.list_mcp_servers().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_mcp_server(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Vec<McpServerConfig>, String> {
    if id == "sage-local-utilities" {
        return Err("Built-in utilities cannot be removed.".into());
    }
    state.mcp_tools.lock().unwrap().remove(&id);
    state
        .store
        .delete_mcp_server(&id)
        .map_err(|e| e.to_string())?;
    state.store.list_mcp_servers().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn probe_mcp(
    state: State<'_, Arc<AppState>>,
    server: McpServerConfig,
) -> Result<McpServerStatus, String> {
    Ok(crate::integrations::discover(&state, &server).await)
}

#[tauri::command]
pub fn list_builtin_mcp_tools() -> Vec<McpToolInfo> {
    sage_mcp::builtin_local_tools("sage-local-utilities")
}

#[tauri::command]
pub fn call_builtin_mcp_tool(
    name: String,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    sage_mcp::call_builtin_local_tool(&name, &args).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_hermes_runs(state: State<'_, Arc<AppState>>) -> Result<Vec<HermesRunRecord>, String> {
    let profile = state.settings.lock().expect("settings lock").providers.hermes_profile.clone();
    state
        .store
        .list_hermes_runs(Some(&profile))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn hermes_capabilities(
    state: State<'_, Arc<AppState>>,
) -> Result<HermesCapabilities, String> {
    let settings = state.settings.lock().expect("settings lock").clone();
    let key = state.store.get_secret("HERMES_API_KEY");
    let client = HermesClient::new(
        &settings.providers.hermes_base_url,
        key,
        &settings.providers.hermes_profile,
    )
    .map_err(|e| e.to_string())?;
    client
        .get_capabilities(settings.providers.local_only)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delegate_to_hermes(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    instruction: String,
) -> Result<HermesRunRecord, String> {
    crate::integrations::delegate(&app, &state, &instruction).await
}
#[tauri::command]
pub async fn manage_hermes(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    local_request_id: String,
    action: String,
    input: Option<String>,
    approval_id: Option<String>,
) -> Result<HermesRunRecord, String> {
    crate::integrations::manage(
        &app,
        &state,
        &local_request_id,
        &action,
        &input.unwrap_or_default(),
        &approval_id.unwrap_or_default(),
    )
    .await
}
#[tauri::command]
pub fn pin_memory(
    state: State<'_, Arc<AppState>>,
    workspace: String,
    id: String,
    pinned: bool,
) -> Result<(), String> {
    state
        .store
        .pin_memory(&workspace, &id, pinned)
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn control_eye_care(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    action: String,
) -> Result<(), String> {
    state.focus.lock().unwrap().control_eye_care(&action)?;
    refresh_tray_menu(&app, &state);
    let _ = app.emit("sage:state-changed", ());
    Ok(())
}

#[tauri::command]
pub fn export_profile(state: State<'_, Arc<AppState>>) -> Result<serde_json::Value, String> {
    state
        .store
        .export_sanitized_profile()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_local_path(state: State<'_, Arc<AppState>>, path: String) -> Result<String, String> {
    let settings = state.settings.lock().unwrap().clone();
    let mut roots = settings.approved_folders;
    roots.extend([settings.notes_dir, settings.output_dir]);
    let safe = sage_tools::ensure_within_approved(Path::new(&path), &roots)
        .map_err(|e| e.to_string())?;
    let extension = safe.extension().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase();
    let supported_file = safe.is_file() && matches!(extension.as_str(),
        "txt" | "md" | "json" | "jpg" | "jpeg" | "png" | "webp");
    if !safe.is_dir() && !supported_file {
        return Err("Select an approved folder, note, export or image.".into());
    }
    open_path_or_uri(&safe.to_string_lossy())
}

#[tauri::command]
pub fn list_dictations(
    state: State<'_, Arc<AppState>>,
    query: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<sage_store::DictationRecord>, String> {
    state
        .store
        .list_dictations(query.as_deref(), limit.unwrap_or(200))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_dictation(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    state
        .store
        .delete_dictation(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_dictations(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    state.store.clear_dictations().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dictation_stats(
    state: State<'_, Arc<AppState>>,
) -> Result<sage_store::DictationStats, String> {
    state.store.dictation_stats().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn export_dictations(state: State<'_, Arc<AppState>>) -> Result<serde_json::Value, String> {
    let out_dir = crate::tools::resolved_output_dir(&state);
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let path = out_dir.join(format!(
        "dictations_{}.json", chrono::Local::now().format("%Y%m%d_%H%M%S_%f")
    ));
    let file = std::fs::File::create_new(&path).map_err(|e| e.to_string())?;
    let count = state.store.write_dictation_export(std::io::BufWriter::new(file)).map_err(|e| {
        let _ = std::fs::remove_file(&path);
        e.to_string()
    })?;
    Ok(serde_json::json!({
        "path": path.to_string_lossy(),
        "count": count,
    }))
}

#[tauri::command]
pub fn copy_text_clipboard(text: String) -> Result<(), String> {
    sage_tools::write_clipboard_text(&text).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn take_screenshot(
    state: State<'_, Arc<AppState>>,
    filename: Option<String>,
) -> Result<serde_json::Value, String> {
    let dir = crate::tools::resolved_output_dir(&state).join("Screenshots");
    sage_windows::capture_primary_screen_png(&dir, filename.as_deref())
}

#[tauri::command]
pub async fn generate_image(
    state: State<'_, Arc<AppState>>,
    prompt: String,
) -> Result<serde_json::Value, String> {
    let local_only = state.settings.lock().unwrap().providers.local_only;
    let key = state
        .store
        .get_secret("GEMINI_API_KEY")
        .ok_or("Save a Gemini API key in Connections first.")?;
    let out_dir = crate::tools::resolved_output_dir(&state);
    sage_tools::generate_image_gemini(&key, &prompt, &out_dir, local_only)
        .await
        .map_err(|e| e.to_string())
}

fn format_secs(secs: u64) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}
