use crate::state::AppState;
use sage_hermes::{terminal, HermesClient};
use sage_store::{HermesRunRecord as Run, McpServerConfig};
use serde_json::{json, Value};
use std::{collections::BTreeMap, sync::Arc, time::Duration};
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

pub fn credentials(state: &AppState, cfg: &McpServerConfig) -> BTreeMap<String, String> {
    cfg.env_secret_refs
        .values()
        .chain(cfg.header_secret_refs.values())
        .filter_map(|k| state.store.get_secret(k).map(|v| (k.clone(), v)))
        .collect()
}

pub async fn discover(state: &AppState, cfg: &McpServerConfig) -> sage_mcp::McpServerStatus {
    let offline = state.settings.lock().unwrap().providers.local_only;
    let status = sage_mcp::probe_mcp_server(cfg, &credentials(state, cfg), offline).await;
    if cfg.transport != "builtin"
        && state
            .store
            .list_mcp_servers()
            .unwrap_or_default()
            .iter()
            .any(|s| s.enabled && json!(s) == json!(cfg))
    {
        state
            .mcp_tools
            .lock()
            .unwrap()
            .insert(cfg.id.clone(), status.tools.clone());
    }
    status
}

pub fn client(state: &AppState) -> Result<HermesClient, String> {
    let p = state.settings.lock().unwrap().providers.clone();
    if p.local_only {
        return Err("Hermes is disabled in offline mode.".into());
    }
    HermesClient::new(
        &p.hermes_base_url,
        state.store.get_secret("HERMES_API_KEY"),
        &p.hermes_profile,
    )
    .map_err(|e| e.to_string())
}

fn publish(app: &AppHandle, state: &AppState, run: &Run) -> Result<(), String> {
    #[cfg(windows)]
    if terminal(&run.status)
        && !state
            .store
            .list_hermes_runs(Some(&run.profile))
            .unwrap_or_default()
            .iter()
            .any(|prev| prev.local_request_id == run.local_request_id && terminal(&prev.status))
    {
        let _ = sage_windows::notify_hermes(run.status == "completed");
    }
    state
        .store
        .save_hermes_run(run)
        .map_err(|e| e.to_string())?;
    let _ = app.emit_to("main", "sage:hermes", run);
    Ok(())
}

pub async fn delegate(
    app: &AppHandle,
    state: &Arc<AppState>,
    instruction: &str,
) -> Result<Run, String> {
    let client = client(state)?;
    if instruction.trim().is_empty() {
        return Err("Enter a task first.".into());
    }
    let session = state
        .store
        .session_key(&format!("{}:{}", client.base_url, client.profile))
        .map_err(|e| e.to_string())?;
    let record = client.prepare_record(instruction.trim(), Some(&session));
    publish(app, state, &record)?;
    let model = state
        .settings
        .lock()
        .unwrap()
        .providers
        .hermes_model
        .clone();
    let record = client
        .submit_with_model(record, false, model.as_deref())
        .await
        .map_err(|e| e.to_string())?;
    publish(app, state, &record)?;
    monitor(app, state, client, record.clone());
    Ok(record)
}

fn monitor(app: &AppHandle, state: &Arc<AppState>, client: HermesClient, mut run: Run) {
    if terminal(&run.status) || (run.remote_run_id.is_none() && run.status != "chat_stream") {
        return;
    }
    let model = state
        .settings
        .lock()
        .unwrap()
        .providers
        .hermes_model
        .clone();
    let id = run.local_request_id.clone();
    let token = CancellationToken::new();
    {
        let mut monitors = state.hermes_monitors.lock().unwrap();
        if monitors.contains_key(&id) {
            return;
        }
        monitors.insert(id.clone(), token.clone());
    }
    let state = state.clone();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let stream = client.stream(&mut run, model.as_deref(), |r| {
            let _ = publish(&app, &state, r);
        });
        let result = tokio::select! {
            biased;
            _=token.cancelled()=>None,
            res=stream=>Some(res)
        };
        if let Some(Err(err)) = result {
            if run.remote_run_id.is_none() {
                run.status = "interrupted".into();
                run.error_text = Some(err.to_string());
            } else {
                let mut failures = 0;
                while !terminal(&run.status) && !token.is_cancelled() {
                    let next = tokio::select! {
                        _=token.cancelled()=>break,
                        res=client.poll_run(run.clone(),false)=>res
                    };
                    match next {
                        Ok(updated) => {
                            run = updated;
                            failures = 0;
                        }
                        Err(e) => {
                            failures += 1;
                            if failures >= 5 {
                                run.status = "unknown".into();
                                run.error_text = Some(e.to_string());
                                break;
                            }
                        }
                    }
                    let _ = publish(&app, &state, &run);
                    if terminal(&run.status) {
                        break;
                    }
                    tokio::select! {_=token.cancelled()=>break,_=tokio::time::sleep(Duration::from_secs(3))=>{}}
                }
            }
        }
        if !token.is_cancelled() {
            let _ = publish(&app, &state, &run);
        }
        state.hermes_monitors.lock().unwrap().remove(&id);
    });
}

pub async fn manage(
    app: &AppHandle,
    state: &Arc<AppState>,
    id: &str,
    action: &str,
    input: &str,
    approval_id: &str,
) -> Result<Run, String> {
    let client = client(state)?;
    let mut run = state
        .store
        .list_hermes_runs(Some(&client.profile))
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|r| {
            (r.local_request_id == id || r.remote_run_id.as_deref() == Some(id))
                && (r.endpoint.is_empty() || r.endpoint == client.base_url)
        })
        .ok_or("No matching Hermes task on this server.")?;
    match action {
        "check" if run.remote_run_id.is_none() => return Ok(run),
        "check" => {
            run = client
                .poll_run(run, false)
                .await
                .map_err(|e| e.to_string())?;
        }
        _ if terminal(&run.status) => return Err("This task has already ended.".into()),
        "steer" if !input.trim().is_empty() => {
            client
                .steer_run(&run, input, false)
                .await
                .map_err(|e| e.to_string())?;
            // The stream owns progression. Do not overwrite fresher output with an old snapshot.
            return Ok(run);
        }
        "stop" if run.remote_run_id.is_none() && run.status == "chat_stream" => {
            if let Some(token) = state.hermes_monitors.lock().unwrap().get(id) {
                token.cancel()
            }
            run.status = "interrupted".into();
            run.error_text = Some("Stopped receiving chat. The server may continue.".into());
        }
        "stop" => {
            run = client
                .stop_run(run, false)
                .await
                .map_err(|e| e.to_string())?
        }
        "respond_approval" => {
            let pending = run
                .approval
                .as_ref()
                .and_then(|v| v["request_id"].as_str())
                .ok_or("No pending approval.")?;
            if pending != approval_id || pending.is_empty() {
                return Err("Approval changed. Refresh the task.".into());
            }
            client
                .respond_approval(
                    run.remote_run_id.as_deref().ok_or("No remote run")?,
                    pending,
                    input,
                    false,
                )
                .await
                .map_err(|e| e.to_string())?;
            run.approval = None;
            run.status = "running".into();
        }
        _ => return Err("Invalid task control or empty instruction.".into()),
    }
    if terminal(&run.status) {
        if let Some(token) = state
            .hermes_monitors
            .lock()
            .unwrap()
            .get(&run.local_request_id)
        {
            token.cancel();
        }
    }
    run.updated_at = chrono::Utc::now();
    publish(app, state, &run)?;
    if run.remote_run_id.is_some() {
        monitor(app, state, client, run.clone());
    }
    Ok(run)
}

pub fn on_start(app: AppHandle, state: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        for server in state
            .store
            .list_mcp_servers()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| s.enabled && s.auto_connect && s.transport != "builtin")
        {
            let s = state.clone();
            tauri::async_runtime::spawn(async move {
                discover(&s, &server).await;
            });
        }
        if let Ok(c) = client(&state) {
            for mut run in state
                .store
                .list_hermes_runs(Some(&c.profile))
                .unwrap_or_default()
                .into_iter()
                .filter(|r| r.endpoint == c.base_url && !terminal(&r.status))
            {
                if run.remote_run_id.is_some() {
                    if let Ok(c) = client(&state) {
                        monitor(&app, &state, c, run);
                    }
                } else if run.status == "chat_stream" {
                    run.status = "interrupted".into();
                    let _ = publish(&app, &state, &run);
                }
            }
        }
    });
}

pub fn list_tasks(state: &AppState) -> Result<Value, String> {
    let client = client(state)?;
    let runs = state
        .store
        .list_hermes_runs(Some(&client.profile))
        .map_err(|e| e.to_string())?;
    Ok(json!(runs
        .into_iter()
        .filter(|r| r.endpoint == client.base_url)
        .take(20)
        .map(|r| json!({"id":r.local_request_id,"status":r.status,"task":r.instruction}))
        .collect::<Vec<_>>()))
}
