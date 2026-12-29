use crate::blackout::BlackoutCoordinator;
use crate::live::{LiveOutgoing, LiveSessionHandle};
use sage_audio::AudioPipelineStatus;
use sage_core::{AppSettings, ControlMode, RuntimeSnapshot, VoiceState};
use sage_cua::CuaCoordinator;
use sage_focus::FocusScheduler;
use sage_overlay::OverlayStore;
use sage_policy::PolicyEngine;
use sage_store::SageStore;
use sage_vision::{NewestFrameQueue, ShareSessionState};
use sage_widgets::WidgetHistory;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

pub struct PendingNote {
    pub request: sage_core::ApprovalRequest,
    pub run: sage_core::TaskRun,
    pub private: bool,
}

impl PendingNote {
    pub fn finish(mut self, store: &SageStore, status: sage_core::StepStatus, detail: &str) -> Result<(), String> {
        if self.private {
            return Ok(());
        }
        self.run.resolve_approval(&self.request.id, status, detail);
        store.save_task_run(&self.run).map_err(|e| e.to_string())
    }
}

pub struct AppState {
    pub store: Arc<SageStore>,
    pub settings: Mutex<AppSettings>,
    pub focus: Mutex<FocusScheduler>,
    pub policy: Mutex<PolicyEngine>,
    pub cua: Mutex<CuaCoordinator>,
    pub overlay: Mutex<OverlayStore>,
    pub share: Mutex<ShareSessionState>,
    pub frame_queue: Mutex<NewestFrameQueue>,
    pub audio: Mutex<AudioPipelineStatus>,
    pub widget_history: Mutex<WidgetHistory>,
    pub blackout: Mutex<BlackoutCoordinator>,
    pub live: Mutex<Option<LiveSessionHandle>>,
    pub connecting: Mutex<Option<CancellationToken>>,
    pub native_share_cancel: Mutex<Option<Arc<CancellationToken>>>,
    pub dictation: Mutex<Option<crate::dictation::Session>>,
    pub recording_number: std::sync::atomic::AtomicU64,
    pub dictation_status: Mutex<sage_overlay::DictationStatus>,
    pub active_toasts: Mutex<Vec<sage_overlay::SystemToast>>,
    pub hermes_monitors: Mutex<HashMap<String, CancellationToken>>,
    pub mcp_tools: Mutex<HashMap<String, Vec<sage_mcp::McpToolInfo>>>,
    pub frame_filter: Mutex<sage_vision::FrameFilter>,
    pub pending_approvals: Mutex<HashMap<String, PendingNote>>,
    pub pending_power_tokens: Mutex<HashMap<String, (String, chrono::DateTime<chrono::Utc>)>>,
    pub private_messages: Mutex<HashMap<String, Vec<sage_core::ChatMessage>>>,
    pub private_audit: Mutex<HashMap<String, Vec<sage_core::AuditEntry>>>,
    pub active_session_id: Mutex<String>,
    pub voice_state: Mutex<VoiceState>,
    pub last_error: Mutex<Option<String>>,
    pub cancel_token: Mutex<CancellationToken>,
    pub theme_version: Mutex<u32>,
    pub shortcut_status: Mutex<HashMap<String, String>>,
    pub windows_hidden_for_blackout: Mutex<Vec<String>>,
}

impl AppState {
    pub fn load() -> anyhow::Result<Self> {
        let store = Arc::new(SageStore::open_default()?);
        let settings = store.load_settings()?;
        store.cancel_orphaned_approvals()?;
        let mut focus = FocusScheduler::new();
        focus.eye_care.interval_secs = settings.focus.eye_care_interval_secs;
        focus.eye_care.break_secs = settings.focus.eye_care_break_secs;
        focus.eye_care.warning_secs = settings.focus.eye_care_warning_secs;
        focus.eye_care.blank_screen = settings.focus.eye_care_blank_screen;
        focus.eye_care.strict_mode = settings.focus.eye_care_strict_mode;
        focus.eye_care.allow_media_pause = settings.focus.eye_care_allow_media_pause;
        focus.pills_hidden = settings.focus.timer_pills_hidden;
        let _ = focus.set_eye_care_enabled(settings.focus.strict_eye_care_enabled);

        let mut policy = PolicyEngine::new(
            settings.providers.local_only,
            settings.tool_permissions.clone(),
        );
        policy.execution_mode = settings.tool_execution_mode;
        let audio = AudioPipelineStatus {
            muted: settings.voice.muted,
            wake_enabled: settings.voice.wake_word_enabled,
            selected_input: settings.voice.input_device.clone(),
            ..AudioPipelineStatus::default()
        };

        Ok(Self {
            store,
            settings: Mutex::new(settings),
            focus: Mutex::new(focus),
            policy: Mutex::new(policy),
            cua: Mutex::new(CuaCoordinator::default()),
            overlay: Mutex::new(OverlayStore::new()),
            share: Mutex::new(ShareSessionState::default()),
            frame_queue: Mutex::new(NewestFrameQueue::default()),
            audio: Mutex::new(audio),
            widget_history: Mutex::new(WidgetHistory::default()),
            blackout: Mutex::new(BlackoutCoordinator::default()),
            live: Mutex::new(None),
            connecting: Mutex::new(None),
            native_share_cancel: Mutex::new(None),
            dictation: Mutex::default(),
            recording_number: Default::default(),
            dictation_status: Mutex::default(),
            active_toasts: Mutex::default(),
            hermes_monitors: Mutex::default(),
            mcp_tools: Mutex::default(),
            frame_filter: Mutex::default(),
            pending_approvals: Mutex::new(HashMap::new()),
            pending_power_tokens: Mutex::new(HashMap::new()),
            private_messages: Mutex::new(HashMap::new()),
            private_audit: Mutex::new(HashMap::new()),
            active_session_id: Mutex::new("sess_default".to_string()),
            voice_state: Mutex::new(VoiceState::Ready),
            last_error: Mutex::new(None),
            cancel_token: Mutex::new(CancellationToken::new()),
            theme_version: Mutex::new(1),
            shortcut_status: Mutex::new(HashMap::new()),
            windows_hidden_for_blackout: Mutex::new(Vec::new()),
        })
    }

    pub fn runtime_snapshot(&self) -> RuntimeSnapshot {
        let share = self.share.lock().expect("share lock").clone();
        let cua = self.cua.lock().expect("cua lock");
        let live_guard = self.live.lock().expect("live lock").clone();
        let voice_state = *self.voice_state.lock().expect("voice lock");
        let last_error = self.last_error.lock().expect("err lock").clone();
        let (active_window_title, active_process_name) =
            sage_windows::get_active_window_summary();

        RuntimeSnapshot {
            version: env!("CARGO_PKG_VERSION").to_string(),
            voice_state,
            control_mode: cua.mode,
            live_active: live_guard.is_some(),
            live_model: live_guard.as_ref().map(|h| h.model.clone()),
            live_api_version: live_guard.as_ref().map(|h| h.api_version.clone()),
            sharing_active: share.active,
            sharing_source: share.source.as_ref().map(|s| s.title.clone()),
            sharing_recipient: share.recipient_model.clone(),
            sharing_started_at: share.started_at,
            active_window_title,
            active_process_name,
            last_error,
            emergency_stopped: cua.emergency_stopped,
            platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        }
    }

    pub fn record_audit(&self, entry: sage_core::AuditEntry, private_mode: bool) {
        if private_mode {
            if let Some(sid) = entry.session_id.clone() {
                let mut map = self.private_audit.lock().unwrap();
                let list = map.entry(sid).or_default();
                list.insert(0, entry);
                list.truncate(200);
            }
            return;
        }
        let _ = self.store.append_audit(&entry);
    }

    pub fn discard_approvals(&self, discard: impl Fn(&PendingNote) -> bool) {
        let cancelled: Vec<_> = {
            let mut pending = self.pending_approvals.lock().unwrap();
            let ids: Vec<_> = pending.iter().filter(|(_, p)| discard(p)).map(|(id, _)| id.clone()).collect();
            ids.iter().filter_map(|id| pending.remove(id)).collect()
        };
        for item in cancelled {
            let _ = item.finish(&self.store, sage_core::StepStatus::Cancelled, "Approval cancelled.");
        }
    }

    pub fn cancel_dictation(&self) {
        if let Some(session) = self.dictation.lock().unwrap().as_ref() {
            session.cancel.cancel();
        }
    }

    pub fn emergency_stop_all(&self, app: &tauri::AppHandle) -> String {
        if let Some(start) = self.connecting.lock().unwrap().take() {
            start.cancel();
        }
        // Cancel pending async token and replace with a fresh token for later work.
        {
            let mut tok = self.cancel_token.lock().expect("cancel lock");
            tok.cancel();
            *tok = CancellationToken::new();
        }
        self.cancel_dictation();
        crate::vision::stop_native_screen_share(self);
        self.pending_power_tokens.lock().unwrap().clear();
        self.discard_approvals(|_| true);
        // Stop any active Gemini Live session immediately.
        if let Some(handle) = self.live.lock().expect("live lock").take() {
            handle.cancel.cancel();
            let _ = handle.tx.try_send(LiveOutgoing::Stop);
        }
        self.cua.lock().expect("cua lock").emergency_stop();
        {
            let mut share = self.share.lock().expect("share lock");
            let mut q = self.frame_queue.lock().expect("queue lock");
            share.stop("emergency_stop", &mut q);
        }
        self.audio.lock().expect("audio lock").stop_speech();
        self.overlay
            .lock()
            .expect("overlay lock")
            .apply(sage_overlay::AnnotationOp::Clear { monitor_id: None });
        use tauri::Emitter;
        let _ = app.emit_to("main", "sage:annotations", Vec::<sage_overlay::Annotation>::new());
        let _ = app.emit_to("main", "sage:live-event", crate::live::LiveEventPayload::Closed {
            reason: "Stopped by user.".into(),
        });
        crate::overlay::close_overlay_window(app);
        for mode in ["ai", "dictation", "translate"] {
            crate::pills::close_compact_bar(app, mode);
        }
        self.policy.lock().expect("policy lock").revoke_all_grants();
        *self.voice_state.lock().expect("voice lock") = VoiceState::Ready;
        let _ = self.store.append_audit(&sage_core::AuditEntry {
            id: sage_core::new_id("aud"),
            session_id: Some(self.active_session_id.lock().unwrap().clone()),
            timestamp: chrono::Utc::now(),
            source: "emergency_stop".to_string(),
            action: "stop_all".to_string(),
            decision: "user".to_string(),
            duration_ms: 0,
            status: "ok".to_string(),
            summary: "Stopped Gemini Live, automation, screen sharing, overlays, and queued speech. Strict eye breaks remain active if scheduled.".to_string(),
        });
        "Emergency stop completed. Gemini Live, automation, sharing, overlays, and speech stopped.".to_string()
    }

    pub fn is_eye_care_blackout(&self) -> bool {
        self.focus.lock().expect("focus lock").eye_care.phase == sage_focus::EyeCarePhase::Blackout
    }

    pub fn set_control_mode(&self, mode: ControlMode) {
        self.cua.lock().expect("cua lock").set_mode(mode);
    }
}
