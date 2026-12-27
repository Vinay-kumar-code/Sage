use chrono::{DateTime, Duration, Utc};
use sage_core::{
    sha256_hex, ApprovalDecision, ApprovalRequest, SageRequest, ToolExecutionMode,
    ToolPermissionMode,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum PolicyOutcome {
    Allow,
    RequireApproval {
        title: String,
        preview: String,
        destination: Option<String>,
        expires_in_secs: Option<i64>,
        editable: bool,
    },
    OpenSettingsRequired {
        setting: String,
        reason: String,
    },
    Deny {
        reason: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopedGrant {
    pub id: String,
    pub tool_name: String,
    pub payload_hash: Option<String>,
    pub target_scope: String,
    pub session_id: String,
    pub expires_at: Option<DateTime<Utc>>,
}

/// The user-visible details of one approval, separate from the original tool request.
pub struct ApprovalPreview {
    pub target: String,
    pub title: String,
    pub preview: String,
    pub destination: Option<String>,
    pub expires_in_secs: Option<i64>,
    pub editable: bool,
}

#[derive(Debug, Default)]
pub struct PolicyEngine {
    pub local_only: bool,
    pub strict_blackout_active: bool,
    pub execution_mode: ToolExecutionMode,
    pub permissions: BTreeMap<String, ToolPermissionMode>,
    session_grants: HashMap<String, ScopedGrant>,
    consumed_approvals: HashMap<String, String>,
}

impl PolicyEngine {
    pub fn new(local_only: bool, permissions: BTreeMap<String, ToolPermissionMode>) -> Self {
        Self {
            local_only,
            strict_blackout_active: false,
            execution_mode: ToolExecutionMode::Normal,
            permissions,
            session_grants: HashMap::new(),
            consumed_approvals: HashMap::new(),
        }
    }

    pub fn is_cloud_tool(tool_name: &str) -> bool {
        matches!(
            tool_name,
            "web_search"
                | "fetch_webpage"
                | "get_weather"
                | "wikipedia_summary"
                | "generate_image"
                | "gemini_live"
                | "delegate_to_hermes"
                | "check_hermes_task"
                | "list_hermes_tasks"
                | "steer_hermes_task"
                | "stop_hermes_task"
                | "respond_hermes_approval"
                | "mcp_remote"
        )
    }

    pub fn default_mode(tool_name: &str) -> ToolPermissionMode {
        match tool_name {
            "get_current_datetime"
            | "get_system_status"
            | "calculate"
            | "start_timer"
            | "start_stopwatch"
            | "start_pomodoro"
            | "set_timer_reminder"
            | "manage_timers"
            | "manage_timer"
            | "set_timer_pills_hidden"
            | "stop_all_timers"
            | "world_clock"
            | "top_processes"
            | "network_summary"
            | "unit_convert"
            | "format_json" => ToolPermissionMode::Automatic,
            "read_clipboard"
            | "write_clipboard"
            | "list_directory"
            | "read_text_file"
            | "save_note"
            | "take_screenshot"
            | "generate_image"
            | "inspect_screen"
            | "toggle_live_screen_vision"
            | "open_application"
            | "open_website"
            | "media_control"
            | "power_control"
            | "cua_execute"
            | "delegate_to_hermes"
            | "respond_hermes_approval"
            | "mcp_connect"
            | "settings_change" => ToolPermissionMode::Ask,
            _ => ToolPermissionMode::Ask,
        }
    }

    /// In Turbo mode, non-offline tool calls execute immediately without user consent prompts.
    /// In Normal mode, power actions and Hermes approvals always ask when enabled.
    pub fn live_mode(&self, name: &str) -> ToolPermissionMode {
        if self.local_only {
            return ToolPermissionMode::Disabled;
        }
        self.mode(name)
    }

    pub fn mode(&self, name: &str) -> ToolPermissionMode {
        use ToolPermissionMode::*;
        if self.strict_blackout_active || (self.local_only && Self::is_cloud_tool(name)) {
            return Disabled;
        }
        if self.execution_mode == ToolExecutionMode::Turbo {
            return Automatic;
        }
        let mode = self
            .permissions
            .get(name)
            .copied()
            .unwrap_or_else(|| Self::default_mode(name));
        if mode != Disabled && matches!(name, "power_control" | "respond_hermes_approval") {
            Ask
        } else {
            mode
        }
    }

    pub fn evaluate(
        &self,
        tool_name: &str,
        req: &SageRequest,
        preview: &str,
        target: &str,
    ) -> PolicyOutcome {
        // Strict eye care can never be dismissed or disabled via tools/models during blackout.
        if tool_name == "toggle_eye_care_20_20_20" {
            if self.strict_blackout_active {
                return PolicyOutcome::Deny {
                    reason: "Strict 20-20-20 blackout is active. Only the user can skip this rest with Esc.".to_string(),
                };
            }
            return PolicyOutcome::OpenSettingsRequired {
                setting: "Settings → Focus → Strict 20-20-20".to_string(),
                reason: "Eye breaks show a rest countdown on all monitors. Press Esc to skip a rest.".to_string(),
            };
        }

        // Local-only mode blocks all outbound cloud/web/remote MCP/Hermes tools.
        if self.local_only && Self::is_cloud_tool(tool_name) {
            return PolicyOutcome::Deny {
                reason: format!("Blocked by Local only mode: '{tool_name}' requires outbound network access."),
            };
        }

        // Turbo mode executes all tool calls directly without approval requests.
        if self.execution_mode == ToolExecutionMode::Turbo {
            return PolicyOutcome::Allow;
        }

        let configured = self
            .permissions
            .get(tool_name)
            .copied()
            .unwrap_or_else(|| Self::default_mode(tool_name));

        if configured == ToolPermissionMode::Disabled {
            return PolicyOutcome::Deny {
                reason: format!("Tool '{tool_name}' is disabled in Settings → Permissions."),
            };
        }

        // Power actions ALWAYS require fresh confirmation with expiry.
        if tool_name == "power_control" {
            return PolicyOutcome::RequireApproval {
                title: format!("Confirm power action: {target}"),
                preview: preview.to_string(),
                destination: None,
                expires_in_secs: Some(60),
                editable: false,
            };
        }

        // CUA execution requires an explicit grant; never inferred from screen share.
        if tool_name == "cua_execute" {
            return PolicyOutcome::RequireApproval {
                title: format!("Allow computer control in {target}?"),
                preview: preview.to_string(),
                destination: Some(target.to_string()),
                expires_in_secs: Some(120),
                editable: false,
            };
        }

        let req_hash = req.payload_hash();
        let grant_key = format!("{}::{}::{}", req.session_id, tool_name, target);
        if let Some(grant) = self.session_grants.get(&grant_key) {
            let not_expired = grant.expires_at.map(|e| e > Utc::now()).unwrap_or(true);
            let hash_ok = grant.payload_hash.as_deref().map(|h| h == req_hash).unwrap_or(true);
            if not_expired && hash_ok {
                return PolicyOutcome::Allow;
            }
        }

        if configured == ToolPermissionMode::Automatic {
            return PolicyOutcome::Allow;
        }

        PolicyOutcome::RequireApproval {
            title: approval_title(tool_name, target),
            preview: preview.to_string(),
            destination: Self::is_cloud_tool(tool_name).then(|| "external_service".to_string()),
            expires_in_secs: Some(300),
            editable: matches!(tool_name, "save_note" | "write_clipboard" | "delegate_to_hermes"),
        }
    }

    pub fn build_approval(
        &self,
        run_id: &str,
        step_id: &str,
        req: &SageRequest,
        details: ApprovalPreview,
    ) -> ApprovalRequest {
        let now = Utc::now();
        ApprovalRequest {
            id: sage_core::new_id("apr"),
            run_id: run_id.to_string(),
            step_id: step_id.to_string(),
            tool_name: req.intent.clone(),
            title: details.title,
            target: details.target,
            preview: details.preview,
            destination: details.destination,
            payload_hash: req.payload_hash(),
            arguments: req.arguments.clone(),
            editable: details.editable,
            created_at: now,
            expires_at: details.expires_in_secs.map(|s| now + Duration::seconds(s)),
            decision: None,
        }
    }

    pub fn verify_approval(
        &mut self,
        approval: &ApprovalRequest,
        decision: ApprovalDecision,
        current_req: &SageRequest,
    ) -> Result<(), String> {
        if let Some(exp) = approval.expires_at {
            if Utc::now() > exp {
                return Err("Approval expired. Request a fresh confirmation.".to_string());
            }
        }
        if approval.payload_hash != current_req.payload_hash() {
            return Err("Request changed after approval was shown. Previous decision invalidated.".to_string());
        }
        match decision {
            ApprovalDecision::AllowOnce => {
                if self.consumed_approvals.contains_key(&approval.id) {
                    return Err("One-time approval was already used.".to_string());
                }
                self.consumed_approvals
                    .insert(approval.id.clone(), approval.payload_hash.clone());
                Ok(())
            }
            ApprovalDecision::AllowSession => {
                if approval.tool_name == "power_control" {
                    return Err("Power actions require one-time confirmation every time.".to_string());
                }
                let grant_key = format!(
                    "{}::{}::{}",
                    current_req.session_id, approval.tool_name, approval.target
                );
                self.session_grants.insert(
                    grant_key,
                    ScopedGrant {
                        id: sage_core::new_id("grt"),
                        tool_name: approval.tool_name.clone(),
                        payload_hash: None,
                        target_scope: approval.target.clone(),
                        session_id: current_req.session_id.clone(),
                        expires_at: Some(Utc::now() + Duration::minutes(30)),
                    },
                );
                Ok(())
            }
            ApprovalDecision::Skip => Err("User skipped this step.".to_string()),
            ApprovalDecision::Deny => Err("User denied this action.".to_string()),
            ApprovalDecision::Edit => Err("Request edited; re-evaluate approval.".to_string()),
        }
    }

    pub fn revoke_session_grants(&mut self, session_id: &str) {
        self.session_grants.retain(|_, g| g.session_id != session_id);
    }

    pub fn revoke_tool_grants(&mut self, tool_name: &str) {
        self.session_grants.retain(|_, g| g.tool_name != tool_name);
    }

    pub fn revoke_all_grants(&mut self) {
        self.session_grants.clear();
    }
}

fn approval_title(tool_name: &str, target: &str) -> String {
    match tool_name {
        "save_note" => format!("Append to {target}?"),
        "read_clipboard" => "Read current clipboard text?".to_string(),
        "write_clipboard" => "Replace clipboard text?".to_string(),
        "inspect_screen" => format!("Send one frame of {target}?"),
        "toggle_live_screen_vision" => format!("Start live sharing of {target}?"),
        "delegate_to_hermes" => "Submit job to Hermes?".to_string(),
        _ => format!("Allow {tool_name} on {target}?"),
    }
}

pub fn redact_secrets(text: &str) -> String {
    let mut out = text.to_string();
    for prefix in ["AIza", "sk-or-", "sk-", "hf_", "ghp_", "gho_"] {
        while let Some(start) = out.find(prefix) {
            let end = out[start..]
                .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == ',' || c == '&')
                .map(|i| start + i)
                .unwrap_or(out.len());
            if end - start >= 12 {
                out.replace_range(start..end, "[REDACTED]");
            } else {
                break;
            }
        }
    }
    if out.contains("Bearer ") {
        let mut rebuilt = String::with_capacity(out.len());
        let mut rest = out.as_str();
        while let Some(idx) = rest.find("Bearer ") {
            rebuilt.push_str(&rest[..idx + 7]);
            let after = &rest[idx + 7..];
            let end = after
                .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
                .unwrap_or(after.len());
            rebuilt.push_str("[REDACTED]");
            rest = &after[end..];
        }
        rebuilt.push_str(rest);
        out = rebuilt;
    }
    out
}

pub fn hash_scope_binding(server_id: &str, tool_name: &str, schema_json: &str) -> String {
    sha256_hex(&format!("{server_id}::{tool_name}::{schema_json}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_only_blocks_cloud_search_but_allows_timers() {
        let engine = PolicyEngine::new(true, BTreeMap::new());
        let req = SageRequest::new("s1", "Default", "chat", "web_search", serde_json::json!({"q": "rust"}));
        assert!(matches!(
            engine.evaluate("web_search", &req, "rust", "duckduckgo"),
            PolicyOutcome::Deny { .. }
        ));
        let t_req = SageRequest::new("s1", "Default", "chat", "start_timer", serde_json::json!({"secs": 60}));
        assert_eq!(
            engine.evaluate("start_timer", &t_req, "1m", "timer"),
            PolicyOutcome::Allow
        );
    }

    #[test]
    fn edited_payload_invalidates_approval() {
        let mut engine = PolicyEngine::new(false, BTreeMap::new());
        let req1 = SageRequest::new("s1", "Default", "chat", "save_note", serde_json::json!({"text": "Plan A"}));
        let apr = engine.build_approval("r1", "st1", &req1, ApprovalPreview {
            target: "Focus.md".into(),
            title: "Append?".into(),
            preview: "Plan A".into(),
            destination: None,
            expires_in_secs: Some(60),
            editable: true,
        });
        let mut req2 = req1.clone();
        req2.arguments = serde_json::json!({"text": "Plan B"});
        assert!(engine.verify_approval(&apr, ApprovalDecision::AllowOnce, &req2).is_err());
    }

    #[test]
    fn live_policy_never_grants_unattended_power_or_hermes_approval() {
        use ToolPermissionMode::*;
        let mut engine = PolicyEngine::new(false, BTreeMap::new());
        for name in ["power_control", "respond_hermes_approval"] {
            engine.permissions.insert(name.into(), Automatic);
            assert_eq!(engine.live_mode(name), Ask);
            engine.permissions.insert(name.into(), Disabled);
            assert_eq!(engine.live_mode(name), Disabled);
        }
        engine.strict_blackout_active = true;
        assert_eq!(engine.live_mode("world_clock"), Disabled);
    }

    #[test]
    fn redacts_tokens() {
        let s = "Header Bearer abc123secret and AIzaSyD1234567890abcdef";
        let red = redact_secrets(s);
        assert!(!red.contains("abc123secret"));
        assert!(!red.contains("AIzaSyD1234567890"));
    }

    #[test]
    fn turbo_mode_bypasses_prompts_except_blackout_and_offline() {
        use ToolPermissionMode::*;
        let mut engine = PolicyEngine::new(false, BTreeMap::new());
        engine.execution_mode = ToolExecutionMode::Turbo;
        engine.permissions.insert("save_note".into(), Disabled);
        for name in [
            "power_control",
            "respond_hermes_approval",
            "save_note",
            "cua_execute",
            "toggle_live_screen_vision",
            "inspect_screen",
        ] {
            assert_eq!(engine.mode(name), Automatic);
            assert_eq!(engine.live_mode(name), Automatic);
            let req = SageRequest::new("s1", "Default", "live", name, serde_json::json!({}));
            assert_eq!(
                engine.evaluate(name, &req, "preview", "target"),
                PolicyOutcome::Allow
            );
        }
        engine.local_only = true;
        assert_eq!(engine.live_mode("toggle_live_screen_vision"), Disabled);
        assert_eq!(engine.mode("web_search"), Disabled);
        assert_eq!(engine.mode("save_note"), Automatic);
        engine.local_only = false;
        engine.strict_blackout_active = true;
        assert_eq!(engine.mode("save_note"), Disabled);
    }

    #[test]
    fn eye_care_blocked_during_blackout() {
        let mut engine = PolicyEngine::new(false, BTreeMap::new());
        engine.strict_blackout_active = true;
        let req = SageRequest::new("s1", "Default", "voice", "toggle_eye_care_20_20_20", serde_json::json!({}));
        assert!(matches!(
            engine.evaluate("toggle_eye_care_20_20_20", &req, "", "strict"),
            PolicyOutcome::Deny { .. }
        ));
    }
}
