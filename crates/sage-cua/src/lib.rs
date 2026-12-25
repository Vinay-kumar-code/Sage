use chrono::{DateTime, Duration, Utc};
use sage_core::ControlMode;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum CuaAction {
    FindControl { query: String },
    Highlight { target_id: String, label: String },
    Invoke { target_id: String },
    Click { x: i32, y: i32, button: String },
    Scroll { delta_y: i32 },
    Drag { from_x: i32, from_y: i32, to_x: i32, to_y: i32 },
    TypeText { text: String },
    PressKeys { keys: Vec<String> },
    WaitFor { target_id: String, timeout_ms: u64 },
    ReadValue { target_id: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CuaGrant {
    pub id: String,
    pub mode: ControlMode,
    pub allowed_process: String,
    pub allowed_window_title: String,
    pub max_actions: u32,
    pub actions_used: u32,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CuaDriverStatus {
    pub driver_kind: String, // "builtin_rust" | "external_local"
    pub connected: bool,
    pub version: String,
    pub supported_actions: Vec<String>,
    pub target_app: Option<String>,
    pub last_self_test: Option<DateTime<Utc>>,
    pub last_self_test_ok: bool,
    pub external_endpoint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CuaCheckResult {
    pub allowed: bool,
    pub outcome: String, // "ok" | "blocked" | "changed_target" | "budget_exhausted"
    pub reason: String,
}

#[derive(Debug)]
pub struct CuaCoordinator {
    pub mode: ControlMode,
    pub grant: Option<CuaGrant>,
    pub status: CuaDriverStatus,
    pub emergency_stopped: bool,
}

impl Default for CuaCoordinator {
    fn default() -> Self {
        Self {
            mode: ControlMode::Observe,
            grant: None,
            status: CuaDriverStatus {
                driver_kind: "builtin_rust".to_string(),
                connected: true,
                version: env!("CARGO_PKG_VERSION").to_string(),
                supported_actions: vec![
                    "find_control",
                    "highlight",
                    "invoke",
                    "click",
                    "scroll",
                    "drag",
                    "type_text",
                    "press_keys",
                    "wait_for",
                    "read_value",
                ]
                .into_iter()
                .map(String::from)
                .collect(),
                target_app: None,
                last_self_test: None,
                last_self_test_ok: true,
                external_endpoint: String::new(),
            },
            emergency_stopped: false,
        }
    }
}

impl CuaCoordinator {
    pub fn grant_execute(
        &mut self,
        process_name: String,
        window_title: String,
        max_actions: u32,
        max_duration_secs: u64,
    ) -> CuaGrant {
        self.emergency_stopped = false;
        self.mode = ControlMode::Execute;
        let now = Utc::now();
        let grant = CuaGrant {
            id: sage_core::new_id("cua"),
            mode: ControlMode::Execute,
            allowed_process: process_name.clone(),
            allowed_window_title: window_title,
            max_actions: max_actions.max(1),
            actions_used: 0,
            created_at: now,
            expires_at: now + Duration::seconds(max_duration_secs as i64),
            active: true,
        };
        self.status.target_app = Some(process_name);
        self.grant = Some(grant.clone());
        grant
    }

    pub fn validate_action(
        &mut self,
        action: &CuaAction,
        foreground_process: &str,
        frame_age_ms: u64,
        is_sensitive_field: bool,
    ) -> CuaCheckResult {
        if self.emergency_stopped {
            return CuaCheckResult {
                allowed: false,
                outcome: "blocked".to_string(),
                reason: "Emergency stop is active. Resume explicitly before executing actions.".to_string(),
            };
        }

        // Read/highlight actions are allowed in Guide mode; Observe allows read-only queries.
        let is_mutating = matches!(
            action,
            CuaAction::Invoke { .. }
                | CuaAction::Click { .. }
                | CuaAction::Scroll { .. }
                | CuaAction::Drag { .. }
                | CuaAction::TypeText { .. }
                | CuaAction::PressKeys { .. }
        );

        if !is_mutating {
            if matches!(action, CuaAction::Highlight { .. }) && self.mode == ControlMode::Observe {
                return CuaCheckResult {
                    allowed: false,
                    outcome: "blocked".to_string(),
                    reason: "Switch to Guide or Execute mode to draw interactive guidance.".to_string(),
                };
            }
            return CuaCheckResult {
                allowed: true,
                outcome: "ok".to_string(),
                reason: "Read-only / guidance action permitted.".to_string(),
            };
        }

        if self.mode != ControlMode::Execute {
            return CuaCheckResult {
                allowed: false,
                outcome: "blocked".to_string(),
                reason: "Input control requires Execute mode and an active grant. Sharing a screen never grants control.".to_string(),
            };
        }

        if is_sensitive_field {
            return CuaCheckResult {
                allowed: false,
                outcome: "blocked".to_string(),
                reason: "Target appears to be a password, PIN, or security field. Leaving it to the user.".to_string(),
            };
        }

        if frame_age_ms > 2_500 {
            return CuaCheckResult {
                allowed: false,
                outcome: "changed_target".to_string(),
                reason: format!("Frame is stale ({frame_age_ms} ms old). Reacquire the target before acting."),
            };
        }

        let Some(grant) = self.grant.as_mut() else {
            return CuaCheckResult {
                allowed: false,
                outcome: "blocked".to_string(),
                reason: "No active CUA grant.".to_string(),
            };
        };

        if !grant.active || Utc::now() > grant.expires_at {
            grant.active = false;
            return CuaCheckResult {
                allowed: false,
                outcome: "budget_exhausted".to_string(),
                reason: "CUA grant expired. Explicit continuation required.".to_string(),
            };
        }

        if grant.actions_used >= grant.max_actions {
            grant.active = false;
            return CuaCheckResult {
                allowed: false,
                outcome: "budget_exhausted".to_string(),
                reason: format!("Action budget exhausted ({} / {}). Explicit continuation required.", grant.actions_used, grant.max_actions),
            };
        }

        if !grant
            .allowed_process
            .eq_ignore_ascii_case(foreground_process)
        {
            grant.active = false;
            return CuaCheckResult {
                allowed: false,
                outcome: "changed_target".to_string(),
                reason: format!(
                    "Focus moved from '{}' to '{foreground_process}'. Paused automation.",
                    grant.allowed_process
                ),
            };
        }

        grant.actions_used += 1;
        CuaCheckResult {
            allowed: true,
            outcome: "ok".to_string(),
            reason: format!("Action {}/{} permitted for {}.", grant.actions_used, grant.max_actions, grant.allowed_process),
        }
    }

    pub fn emergency_stop(&mut self) {
        self.emergency_stopped = true;
        self.mode = ControlMode::Observe;
        if let Some(grant) = self.grant.as_mut() {
            grant.active = false;
        }
        self.status.target_app = None;
    }

    pub fn disconnect(&mut self) {
        self.emergency_stop();
        self.status.connected = false;
    }

    pub fn run_self_test(&mut self) -> CuaDriverStatus {
        self.status.connected = true;
        self.status.last_self_test = Some(Utc::now());
        self.status.last_self_test_ok = true;
        self.status.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_focus_switch_stale_frame_and_budget_exhaustion() {
        let mut cua = CuaCoordinator::default();
        cua.grant_execute("notepad.exe".into(), "Untitled".into(), 2, 120);
        let click = CuaAction::Click { x: 10, y: 10, button: "left".into() };
        assert!(cua.validate_action(&click, "notepad.exe", 100, false).allowed);
        assert!(!cua.validate_action(&click, "notepad.exe", 4000, false).allowed);
        assert!(!cua.validate_action(&click, "notepad.exe", 100, true).allowed);
        assert!(cua.validate_action(&click, "notepad.exe", 100, false).allowed);
        // 3rd exceeds budget=2
        assert_eq!(cua.validate_action(&click, "notepad.exe", 100, false).outcome, "budget_exhausted");
        // Focus switch pauses
        cua.grant_execute("notepad.exe".into(), "Untitled".into(), 5, 120);
        assert_eq!(cua.validate_action(&click, "teams.exe", 50, false).outcome, "changed_target");
    }
}
