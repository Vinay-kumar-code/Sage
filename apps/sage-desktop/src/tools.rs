use crate::{integrations, state::AppState};
use chrono::Utc;
use sage_core::{AuditEntry, MemoryEntry, ToolPermissionMode as Mode};
use serde_json::{json, Value};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

#[derive(Clone)]
pub struct Context {
    pub session_id: String,
    pub workspace: String,
    pub private: bool,
    pub excluded: Vec<String>,
    pub cancel: tokio_util::sync::CancellationToken,
    pub vision: Arc<crate::vision::Stream>,
    pub pending: Arc<std::sync::Mutex<Option<tokio_util::sync::CancellationToken>>>,
    pub actions: Arc<tokio::sync::Mutex<()>>,
}

impl Context {
    pub fn batch(&self)->Self {
        let mut next=self.clone();
        next.cancel=self.pending.lock().unwrap().get_or_insert_with(||self.cancel.child_token()).child_token();
        next
    }
    pub fn interrupt(&self) {
        if let Some(old) = self.pending.lock().unwrap().take() {
            old.cancel()
        }
        *self.vision.inspected.lock().unwrap() = None;
        *self.vision.latest.lock().unwrap() = None;
    }
}

fn declaration(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    let mut p = json!({"type":"OBJECT","properties":properties});
    if !required.is_empty() {
        p["required"] = json!(required)
    }
    json!({"name":name,"description":description,"parameters":p})
}

pub fn extra(state: &AppState) -> Vec<Value> {
    let s = json!({"type":"STRING"});
    let b = json!({"type":"BOOLEAN"});
    let mut tools = vec![
        declaration(
            "get_active_window",
            "Read the foreground window title, application and bounds.",
            json!({}),
            &[],
        ),
        declaration(
            "cua_controls",
            "List visible accessible control names, roles and physical bounds in the active window. For browser page elements only set page=true. Query filters by substring, role by exact role. Use nextOffset as offset for more results.",
            json!({"page":b,"query":s,"role":s,"offset":{"type":"INTEGER"}}), &[],
        ),
        declaration(
            "cua_steps",
            "Execute 1-6 local steps on exact named controls in the window read by cua_controls. Match page scope. Inspect again after navigation or switching tabs. Use role to disambiguate. Fill replaces a field. Guide marks the current target. For activation supply expect (required in sequences), the exact name of a NEW control that should appear. Never handle secrets.",
            json!({"page":b,"steps":{"type":"ARRAY","items":{"type":"OBJECT","properties":{
                "action":{"type":"STRING","enum":["activate","fill","wait","guide"]},
                "name":s,"role":s,"text":s,"expect":s},"required":["name","action"]}}}),
            &["steps"],
        ),
        declaration(
            "inspect_screen",
            "Inspect a fresh image. Optional crop [x,y,width,height] in physical desktop pixels for fine details, maximum 1920 per side.",
            json!({"monitor":{"type":"STRING","enum":["primary","all"]},"crop":{"type":"ARRAY","items":{"type":"INTEGER"}}}),
            &[],
        ),
        declaration(
            "toggle_live_screen_vision",
            "Start or stop continuous full-screen live vision sharing immediately without requiring the user to click a button. Changed frames at most once per second.",
            json!({"enabled":b,"monitor":{"type":"STRING","enum":["primary","all"]}}),
            &["enabled"],
        ),
        declaration(
            "save_memory",
            "Save a fact explicitly requested by the user.",
            json!({"content":s,"category":s,"pinned":b}),
            &["content"],
        ),
        declaration(
            "recall_memories",
            "Search this workspace's memories.",
            json!({"query":s}),
            &[],
        ),
        declaration(
            "pin_memory",
            "Pin or unpin a memory by id.",
            json!({"id":s,"pinned":b}),
            &["id", "pinned"],
        ),
        declaration(
            "delete_memory",
            "Delete one memory by id.",
            json!({"id":s}),
            &["id"],
        ),
        declaration(
            "power_control",
            "Request a Windows power action. The user must approve locally.",
            json!({"action":{"type":"STRING","enum":["lock","sleep","restart","shutdown"]}}),
            &["action"],
        ),
        declaration(
            "delegate_to_hermes",
            "Delegate a user task to the configured Hermes server.",
            json!({"instruction":s}),
            &["instruction"],
        ),
        declaration(
            "list_hermes_tasks",
            "List recent Hermes task IDs and status.",
            json!({}),
            &[],
        ),
        declaration(
            "check_hermes_task",
            "Refresh a Hermes task by id.",
            json!({"id":s}),
            &["id"],
        ),
        declaration(
            "steer_hermes_task",
            "Give a running task further instructions.",
            json!({"id":s,"input":s}),
            &["id", "input"],
        ),
        declaration(
            "stop_hermes_task",
            "Stop a Hermes task.",
            json!({"id":s}),
            &["id"],
        ),
        declaration(
            "respond_hermes_approval",
            "Respond to a pending request after local confirmation.",
            json!({"id":s,"request_id":s,"choice":{"type":"STRING","enum":["once","deny"]}}),
            &["id", "request_id", "choice"],
        ),
        declaration(
            "web_search",
            "Search the web via DuckDuckGo for current facts, documentation, or news.",
            json!({"query":s,"limit":{"type":"INTEGER"}}),
            &["query"],
        ),
        declaration(
            "fetch_webpage",
            "Fetch and read clean text from an HTTP/HTTPS webpage URL.",
            json!({"url":s,"max_chars":{"type":"INTEGER"}}),
            &["url"],
        ),
        declaration(
            "get_weather",
            "Get current real-time weather temperature, humidity, and wind for a city.",
            json!({"city":s}),
            &["city"],
        ),
        declaration(
            "wikipedia_summary",
            "Fetch a concise Wikipedia summary for a topic, person, or concept.",
            json!({"topic":s}),
            &["topic"],
        ),
        declaration(
            "read_clipboard",
            "Read current text from the system clipboard after confirmation.",
            json!({}),
            &[],
        ),
        declaration(
            "write_clipboard",
            "Copy text to the system clipboard after confirmation.",
            json!({"text":s}),
            &["text"],
        ),
        declaration(
            "list_directory",
            "List files and subfolders inside an approved local folder.",
            json!({"path":s}),
            &["path"],
        ),
        declaration(
            "read_text_file",
            "Read bounded UTF-8 text from a file inside an approved local folder.",
            json!({"path":s,"max_bytes":{"type":"INTEGER"}}),
            &["path"],
        ),
        declaration(
            "save_note",
            "Append a Markdown note in Sage's notes folder with undo support.",
            json!({"filename":s,"content":s}),
            &["content"],
        ),
        declaration(
            "take_screenshot",
            "Capture the primary screen to a PNG file in Sage's output folder.",
            json!({"filename":s}),
            &[],
        ),
        declaration(
            "generate_image",
            "Generate an image from a descriptive prompt via Gemini and save it locally.",
            json!({"prompt":s}),
            &["prompt"],
        ),
    ];
    for tool in sage_mcp::builtin_local_tools("sage-local-utilities") {
        tools.push(json!({"name":tool.name,"description":tool.description,"parameters":sage_mcp::sanitize_schema(&tool.input_schema)}))
    }
    for tool in state
        .mcp_tools
        .lock()
        .unwrap()
        .values()
        .flatten()
        .filter(|tool| tool.namespaced_name.starts_with("mcp_"))
        .take(64)
    {
        tools.push(json!({"name":tool.namespaced_name,"description":tool.description,"parameters":tool.input_schema}))
    }
    // Gemini uses enum names for the type field. Preserve arbitrary property names.
    for tool in &mut tools {
        gemini_types(&mut tool["parameters"]);
    }
    tools
}
fn gemini_types(schema: &mut Value) {
    if let Some(name) = schema["type"].as_str() {
        schema["type"] = json!(name.to_ascii_uppercase());
    }
    if let Some(map) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        for sub in map.values_mut() {
            gemini_types(sub)
        }
    }
    if let Some(items) = schema.get_mut("items") {
        gemini_types(items)
    }
}

pub fn descriptors(state: &AppState) -> Vec<sage_tools::ToolDescriptor> {
    let mut tools = sage_tools::builtin_tool_descriptors();
    let builtins = sage_models::sage_live_tool_declarations();
    for d in builtins[0]["functionDeclarations"]
        .as_array()
        .unwrap()
        .iter()
        .chain(extra(state).iter())
    {
        let name = d["name"].as_str().unwrap_or_default();
        if !tools.iter().any(|t| t.name == name) {
            tools.push(sage_tools::ToolDescriptor {
                name: name.into(),
                category: "Live".into(),
                description: d["description"].as_str().unwrap_or_default().into(),
                cloud_required: sage_policy::PolicyEngine::is_cloud_tool(name),
            })
        }
    }
    tools
}

pub fn chat_action(intent: &sage_core::LocalIntent) -> Option<&'static str> {
    use sage_core::LocalIntent::*;
    Some(match intent {
        DateTime => "get_current_datetime",
        SystemStatus => "get_system_status",
        Calculate { .. } => "calculate",
        StartTimer { .. } => "start_timer",
        StartStopwatch { .. } => "start_stopwatch",
        StartPomodoro { .. } => "start_pomodoro",
        StartEyeCareTimer { .. } => "start_eye_care_timer",
        SetTimerPillsHidden { .. } => "set_timer_pills_hidden",
        StopAllTimers => "stop_all_timers",
        ManageTimersBulk { .. } => "manage_timer",
        SaveNote { .. } => "save_note",
        WebSearch { .. } => "web_search",
        Weather { .. } => "get_weather",
        Wikipedia { .. } => "wikipedia_summary",
        OpenWebsite { .. } => "open_website",
        OpenApplication { .. } => "open_application",
        MediaControl { .. } => "media_control",
        Help | InvalidTimer | StopAllControl | ModelQuery { .. } | CreateWidgetPrompt { .. } => return None,
    })
}

pub async fn authorize_chat(
    app: &AppHandle,
    state: &AppState,
    session_id: &str,
    private_mode: bool,
    name: &str,
    preview: &str,
) -> Result<(), String> {
    let (mode, exec_mode) = {
        let p = state.policy.lock().unwrap();
        (p.mode(name), p.execution_mode)
    };
    let start = Instant::now();
    let token = state.cancel_token.lock().unwrap().clone();
    let mut decision = match mode {
        Mode::Disabled => Err(format!("Tool unavailable: {name}.")),
        // File previews are editable and approved in the Tasks view.
        Mode::Ask if name != "save_note" => confirm(app, name, preview).await,
        _ => Ok(()),
    };
    if token.is_cancelled() || state.policy.lock().unwrap().mode(name) != mode {
        decision = Err("Request cancelled because permissions changed or Sage was stopped.".into());
    }
    let decision_label = if exec_mode == sage_core::ToolExecutionMode::Turbo && mode == Mode::Automatic {
        "Turbo (auto)".to_string()
    } else {
        format!("{mode:?}")
    };
    let safe_preview: String = sage_policy::redact_secrets(preview)
        .chars()
        .take(240)
        .collect();
    state.record_audit(
        AuditEntry {
            id: sage_core::new_id("aud"),
            session_id: Some(session_id.to_string()),
            timestamp: Utc::now(),
            source: "chat".into(),
            action: name.into(),
            decision: decision_label,
            duration_ms: start.elapsed().as_millis() as u64,
            status: if decision.is_err() {
                "blocked"
            } else if mode == Mode::Ask && name == "save_note" {
                "pending"
            } else {
                "allowed"
            }
            .into(),
            summary: format!("Input: {safe_preview}"),
        },
        private_mode,
    );
    let _ = app.emit_to("main", "sage:audit-changed", session_id);
    decision
}

pub async fn confirm(app: &AppHandle, name: &str, preview: &str) -> Result<(), String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let description = sage_policy::redact_secrets(preview);
    if description.chars().count() > 3000 {
        return Err("Request too long to review safely. Shorten it first.".into());
    }
    let detail = description;
    let message = format!("Allow {name} once?\n\n{detail}\n\nThis request expires in 60 seconds.");
    app.dialog()
        .message(message)
        .title("Sage · Confirm action")
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Allow once".into(),
            "Cancel".into(),
        ))
        .show(move |answer| {
            let _ = tx.send(answer);
        });
    if matches!(
        tokio::time::timeout(Duration::from_secs(60), rx).await,
        Ok(Ok(true))
    ) {
        Ok(())
    } else {
        Err("Declined or expired. No action taken.".into())
    }
}

/// Computer tools return a direct object while other Live tools wrap their result.
pub fn result_status(output: &Value) -> &'static str {
    if [output, &output["output"]]
        .iter()
        .any(|v| v.get("error").is_some_and(|e| !e.is_null()) || v["ok"] == false)
    {
        "blocked_or_failed"
    } else if output["verified"] == false || output["output"]["verified"] == false {
        "unverified"
    } else {
        "ok"
    }
}

pub async fn execute(
    app: &AppHandle,
    state: &Arc<AppState>,
    ctx: &Context,
    name: &str,
    args: &Value,
) -> (Value, String) {
    let start = Instant::now();
    let (mode, exec_mode) = {
        let p = state.policy.lock().unwrap();
        (crate::computer::permission(&p,name,args), p.execution_mode)
    };
    let target=crate::computer::Target::observe(ctx,name);
    let result = async {
        if mode == Mode::Disabled {
            return Err("Tool disabled.".into());
        }
        if ctx.private && name.contains("memor") {
            return Err("Memory unavailable in private chat.".into());
        }
        if mode == Mode::Ask {
            let mut preview = args.to_string();
            if target.is_some(){
                let (title,process)=sage_windows::get_active_window_summary();
                preview=format!("Foreground: {} ({})\n{}",title.unwrap_or_default(),process.unwrap_or_default(),preview);
            }
            if name == "respond_hermes_approval" {
                let runs = state
                    .store
                    .list_hermes_runs(None)
                    .map_err(|e| e.to_string())?;
                let request = runs
                    .iter()
                    .find(|r| r.local_request_id == args["id"].as_str().unwrap_or_default())
                    .and_then(|r| r.approval.as_ref())
                    .ok_or("Approval missing")?;
                preview = format!("Decision: {}\nRequest: {}", args["choice"], request);
            }
            confirm(app, name, &preview).await?;
        }
        if ctx.cancel.is_cancelled()
            || crate::computer::permission(&state.policy.lock().unwrap(),name,args) != mode
            || state.cua.lock().unwrap().emergency_stopped
        {
            return Err("Session stopped or permissions changed.".into());
        }
        if let Some(target)=target {
            return crate::computer::run(app,state,ctx,name,args,target,mode).await;
        }
        dispatch(app, state, ctx, name, args).await
    }
    .await;
    let (output, summary) = result.unwrap_or_else(|e: String| (json!({"error":e}), e));
    let decision_label = if exec_mode == sage_core::ToolExecutionMode::Turbo && mode == Mode::Automatic {
        "Turbo (auto)".to_string()
    } else {
        format!("{mode:?}")
    };
    let safe_args: String = if name.starts_with("cua_") { "[desktop input omitted]".into() } else { sage_policy::redact_secrets(&args.to_string())
        .chars()
        .take(220)
        .collect() };
    let safe_summary: String = sage_policy::redact_secrets(&summary)
        .chars()
        .take(200)
        .collect();
    state.record_audit(
        AuditEntry {
            id: sage_core::new_id("audit"),
            session_id: Some(ctx.session_id.clone()),
            timestamp: Utc::now(),
            source: "live".into(),
            action: name.into(),
            decision: decision_label,
            duration_ms: start.elapsed().as_millis() as u64,
            status: result_status(&output).into(),
            summary: format!("{safe_summary} | args: {safe_args}"),
        },
        ctx.private,
    );
    let _ = tauri::Emitter::emit_to(app, "main", "sage:audit-changed", &ctx.session_id);
    (output, summary)
}

fn task_result(r: sage_store::HermesRunRecord) -> Value {
    json!({"id":r.local_request_id,"status":r.status,"output":r.output_text.chars().take(8000).collect::<String>(),
        "approval":r.approval,"error":r.error_text})
}

async fn dispatch(
    app: &AppHandle,
    state: &Arc<AppState>,
    ctx: &Context,
    name: &str,
    args: &Value,
) -> Result<(Value, String), String> {
    let arg = |k: &str| args[k].as_str().unwrap_or_default().trim();
    let id = arg("id");
    let ws = &ctx.workspace;
    let output = match name {
        "get_active_window" => sage_tools::get_active_window(),
        "power_control" => {
            let action = arg("action");
            sage_tools::validate_power_action(action)?;
            json!(sage_windows::execute_power_action(action)?)
        }
        "inspect_screen" => {
            let all_monitors = arg("monitor").eq_ignore_ascii_case("all");
            let crop=args.get("crop").map(|v|serde_json::from_value(v.clone())).transpose().map_err(|_|"Use [x,y,width,height] for crop.")?;
            crate::vision::capture_and_send_once(state,all_monitors,crop,ctx).await?
        }
        "toggle_live_screen_vision" => {
            let enabled = args["enabled"] == true;
            if enabled {
                let all_monitors = arg("monitor").eq_ignore_ascii_case("all");
                crate::vision::start_native_screen_share(app, state, all_monitors).await?
            } else {
                crate::vision::stop_native_screen_share(state);
                {
                    let mut share = state.share.lock().unwrap();
                    let mut q = state.frame_queue.lock().unwrap();
                    share.stop("tool_stopped", &mut q);
                }
                crate::tray::refresh_tray_menu(app, state);
                let _ = tauri::Emitter::emit(app, "sage:state-changed", ());
                json!({"ok": true, "mode": "none", "note": "Live full-screen sharing stopped."})
            }
        }
        "recall_memories" => json!(state
            .store
            .recall_memories(ws, Some(arg("query")))
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|m| !ctx.excluded.contains(&m.id))
            .take(12)
            .collect::<Vec<_>>()),
        "save_memory" => {
            if arg("content").is_empty() {
                return Err("Empty memory".into());
            }
            let entry = MemoryEntry {
                id: sage_core::new_id("mem"),
                workspace: ws.clone(),
                category: arg("category").into(),
                content: arg("content").into(),
                pinned: args["pinned"] == true,
                created_at: Utc::now(),
                updated_at: Utc::now(),
            };
            state
                .store
                .save_memory(&entry, ctx.private)
                .map_err(|e| e.to_string())?;
            json!({"id":entry.id})
        }
        "pin_memory" | "delete_memory" => {
            if ctx.excluded.iter().any(|x| x == id)
                || !state
                    .store
                    .recall_memories(ws, None)
                    .map_err(|e| e.to_string())?
                    .iter()
                    .any(|m| m.id == id)
            {
                return Err("Memory unavailable.".into());
            }
            if name == "pin_memory" {
                state.store.pin_memory(ws, id, args["pinned"] == true)
            } else {
                state.store.delete_memory(id)
            }
            .map_err(|e| e.to_string())?;
            json!(true)
        }
        "delegate_to_hermes" => {
            task_result(integrations::delegate(app, state, arg("instruction")).await?)
        }
        "list_hermes_tasks" => integrations::list_tasks(state)?,
        "check_hermes_task"
        | "steer_hermes_task"
        | "stop_hermes_task"
        | "respond_hermes_approval" => {
            let (action, content) = match name {
                "steer_hermes_task" => ("steer", arg("input")),
                "stop_hermes_task" => ("stop", ""),
                "respond_hermes_approval" => ("respond_approval", arg("choice")),
                _ => ("check", ""),
            };
            task_result(
                integrations::manage(app, state, id, action, content, arg("request_id")).await?,
            )
        }
        "world_clock" | "top_processes" | "network_summary" | "unit_convert" | "format_json" => {
            sage_mcp::call_builtin_local_tool(name, args).map_err(|e| e.to_string())?
        }
        "web_search" => {
            let local_only = state.settings.lock().unwrap().providers.local_only;
            let limit = args["limit"].as_u64().unwrap_or(5).clamp(1, 10) as usize;
            sage_tools::web_search(arg("query"), limit, local_only)
                .await
                .map_err(|e| e.to_string())?
        }
        "fetch_webpage" => {
            let local_only = state.settings.lock().unwrap().providers.local_only;
            let max_chars = args["max_chars"].as_u64().unwrap_or(6000).clamp(500, 16000) as usize;
            sage_tools::fetch_webpage(arg("url"), max_chars, local_only)
                .await
                .map_err(|e| e.to_string())?
        }
        "get_weather" => {
            let local_only = state.settings.lock().unwrap().providers.local_only;
            sage_tools::get_weather(arg("city"), local_only)
                .await
                .map_err(|e| e.to_string())?
        }
        "wikipedia_summary" => {
            let local_only = state.settings.lock().unwrap().providers.local_only;
            sage_tools::wikipedia_summary(arg("topic"), local_only)
                .await
                .map_err(|e| e.to_string())?
        }
        "read_clipboard" => {
            let txt = sage_tools::read_clipboard_text().map_err(|e| e.to_string())?;
            json!({"content": txt.chars().take(6000).collect::<String>(), "length": txt.len()})
        }
        "write_clipboard" => {
            let txt = args["text"].as_str().unwrap_or_default();
            sage_tools::write_clipboard_text(txt).map_err(|e| e.to_string())?;
            json!({"ok": true, "copiedChars": txt.len()})
        }
        "list_directory" => {
            let folders = allowed_folders(state);
            let raw = arg("path");
            let path = if raw.is_empty() {
                std::path::PathBuf::from(folders.first().cloned().unwrap_or_default())
            } else {
                std::path::PathBuf::from(raw)
            };
            json!(sage_tools::list_directory(&path, &folders).map_err(|e| e.to_string())?)
        }
        "read_text_file" => {
            let folders = allowed_folders(state);
            let max_bytes = args["max_bytes"].as_u64().unwrap_or(16384).clamp(256, 65536) as usize;
            sage_tools::read_text_file(std::path::Path::new(arg("path")), &folders, max_bytes)
                .map_err(|e| e.to_string())?
        }
        "save_note" => {
            let notes_dir = resolved_notes_dir(state);
            let filename = {
                let f = arg("filename");
                if f.is_empty() {
                    "SageNotes.md"
                } else {
                    f
                }
            };
            sage_tools::save_note_append(
                &state.store,
                &sage_core::new_id("live_note"),
                &notes_dir,
                filename,
                arg("content"),
            )
            .map_err(|e| e.to_string())?
        }
        "take_screenshot" => {
            let dir = resolved_output_dir(state).join("Screenshots");
            let name = (!arg("filename").is_empty()).then(|| arg("filename"));
            sage_windows::capture_primary_screen_png(&dir, name)?
        }
        "generate_image" => {
            let local_only = state.settings.lock().unwrap().providers.local_only;
            let key = state
                .store
                .get_secret("GEMINI_API_KEY")
                .ok_or("Save a Gemini API key in Connections first.")?;
            let out_dir = resolved_output_dir(state);
            sage_tools::generate_image_gemini(&key, arg("prompt"), &out_dir, local_only)
                .await
                .map_err(|e| e.to_string())?
        }
        n if n.starts_with("mcp_") => {
            let tool = state
                .mcp_tools
                .lock()
                .unwrap()
                .values()
                .flatten()
                .find(|t| t.namespaced_name == n)
                .cloned()
                .ok_or("Tool not available. Test its server and reconnect.")?;
            let cfg = state
                .store
                .list_mcp_servers()
                .map_err(|e| e.to_string())?
                .into_iter()
                .find(|c| c.enabled && c.id == tool.server_id)
                .ok_or("Server disabled or removed.")?;
            let offline = state.settings.lock().unwrap().providers.local_only;
            sage_mcp::call_tool(
                &cfg,
                &integrations::credentials(state, &cfg),
                offline,
                &tool.name,
                args,
            )
            .await
            .map_err(|e| e.to_string())?
        }
        _ => return Ok(crate::live::execute_live_tool(app, state, name, args)),
    };
    Ok((
        json!({"output":output}),
        format!("Completed {}", name.replace('_', " ")),
    ))
}

pub fn resolved_notes_dir(state: &AppState) -> std::path::PathBuf {
    let raw = state.settings.lock().unwrap().notes_dir.clone();
    if raw.trim().is_empty() {
        sage_store::SageStore::default_notes_dir()
    } else {
        std::path::PathBuf::from(raw.trim())
    }
}

pub fn resolved_output_dir(state: &AppState) -> std::path::PathBuf {
    let raw = state.settings.lock().unwrap().output_dir.clone();
    if raw.trim().is_empty() {
        state.store.data_dir.join("Outputs")
    } else {
        std::path::PathBuf::from(raw.trim())
    }
}

pub fn allowed_folders(state: &AppState) -> Vec<String> {
    let mut folders = state.settings.lock().unwrap().approved_folders.clone();
    let notes = resolved_notes_dir(state);
    let outputs = resolved_output_dir(state);
    let _ = std::fs::create_dir_all(&notes);
    let _ = std::fs::create_dir_all(&outputs);
    folders.push(notes.to_string_lossy().to_string());
    folders.push(outputs.to_string_lossy().to_string());
    folders
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unverified_input_halts_direct_and_wrapped_results() {
        for val in [
            json!({"ok":true,"verified":false}),
            json!({"output":{"verified":false}}),
        ] {
            assert_eq!(result_status(&val), "unverified");
        }
        assert_eq!(
            result_status(&json!({"error":"changed"})),
            "blocked_or_failed"
        );
        assert_eq!(
            result_status(&json!({"output":{"ok":false}})),
            "blocked_or_failed"
        );
        assert_eq!(
            result_status(&json!({"output":{"error":"not ready"}})),
            "blocked_or_failed"
        );
        assert_eq!(result_status(&json!({"ok":true,"verified":true})), "ok");
    }

    #[test]
    fn gemini_preserves_property_names_and_normalizes_nested_types() {
        let mut schema = json!({"type":"object","properties":{"type":{"type":"array","items":{"type":"string","enum":["a"]}}}});
        gemini_types(&mut schema);
        assert_eq!(schema["type"], "OBJECT");
        let field = &schema["properties"]["type"];
        assert_eq!(field["type"], "ARRAY");
        assert_eq!(field["items"]["type"], "STRING");
        assert_eq!(field["items"]["enum"][0], "a");
    }

    #[test]
    fn local_commands_share_live_permissions_but_stop_is_always_available() {
        use sage_core::LocalIntent;
        assert_eq!(chat_action(&LocalIntent::StopAllControl), None);
        assert_eq!(
            chat_action(&LocalIntent::StopAllTimers),
            Some("stop_all_timers")
        );
        assert_eq!(
            chat_action(&LocalIntent::DateTime),
            Some("get_current_datetime")
        );
    }
}
