use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use uuid::Uuid;

pub const DEFAULT_ACCENT: &str = "#58B994";
pub const DEFAULT_DICTATION_MODEL: &str = "gemini-transcribe-live-1";
pub const DEFAULT_TRANSLATION_MODEL: &str = "gemini-4-live-translate";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceState {
    #[default]
    Ready,
    Listening,
    Thinking,
    Running,
    NeedsApproval,
    Speaking,
    Disconnected,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlMode {
    #[default]
    Default,
    Observe,
    Guide,
    Execute,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderRoute {
    #[default]
    GeminiLive,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolExecutionMode {
    #[default]
    Normal,
    Turbo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolPermissionMode {
    #[serde(alias = "auto")]
    Automatic,
    #[serde(alias = "confirm")]
    Ask,
    Disabled,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    HighContrast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Pending,
    NeedsApproval,
    Running,
    Completed,
    Skipped,
    Failed,
    Cancelled,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    AllowOnce,
    AllowSession,
    Skip,
    Deny,
    Edit,
}

fn default_voice_toggle() -> String {
    "Ctrl+Alt+J".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShortcutBindings {
    pub voice_toggle: String,
    pub push_to_talk: String,
    pub screen_picker: String,
    pub emergency_stop: String,
    pub dictation: String,
    pub translate_dictation: String,
}

impl Default for ShortcutBindings {
    fn default() -> Self {
        Self {
            voice_toggle: default_voice_toggle(),
            push_to_talk: "Ctrl+Alt+V".to_string(),
            screen_picker: "Ctrl+Alt+G".to_string(),
            emergency_stop: "Ctrl+Alt+End".to_string(),
            dictation: "Ctrl+Alt+D".into(),
            translate_dictation: "Ctrl+Alt+T".into(),
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FloatingBarShape {
    #[default]
    Pill,
    Rounded,
    Squircle,
    Sharp,
    Notch,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FloatingBarSettings {
    pub shape: FloatingBarShape,
    pub corner_radius: u32,
    pub width_px: u32,
    pub height_px: u32,
    pub opacity: f32,
    pub blur: u32,
    pub show_labels: bool,
    pub show_feedback_pill: bool,
    pub feedback_max_width: u32,
    pub position: String, // "top_center" | "bottom_center" | "top_right"
    pub accent_tint: bool,
}

impl Default for FloatingBarSettings {
    fn default() -> Self {
        Self {
            shape: FloatingBarShape::Pill,
            corner_radius: 999,
            width_px: 196,
            height_px: 38,
            opacity: 0.86,
            blur: 24,
            show_labels: false,
            show_feedback_pill: true,
            feedback_max_width: 340,
            position: "top_center".to_string(),
            accent_tint: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceSettings {
    pub accent_color: String,
    pub theme_mode: ThemeMode,
    pub follow_windows_accent: bool,
    pub reduced_motion: bool,
    pub recent_colors: Vec<String>,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            accent_color: DEFAULT_ACCENT.to_string(),
            theme_mode: ThemeMode::Dark,
            follow_windows_accent: false,
            reduced_motion: false,
            recent_colors: vec![
                "#58B994".to_string(),
                "#3B82F6".to_string(),
                "#E07A5F".to_string(),
                "#A78BFA".to_string(),
                "#F2B84B".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VoiceSettings {
    pub dictation_model: String,
    pub translation_model: String,
    pub translate_to: String,
    pub dictation_languages: Vec<String>,
    pub vocabulary: Vec<String>,
    pub verbatim: bool,
    pub auto_insert: bool,
    pub copy_to_clipboard: bool,
    pub paste_multiline: bool,
    pub silence_ms: u32,
    pub speak_completions: bool,
    pub enabled: bool,
    pub wake_word_enabled: bool,
    pub wake_sensitivity: f32,
    pub noise_calibration: f32,
    pub echo_suppression: bool,
    pub language: String,
    pub voice_name: String,
    pub speech_speed: f32,
    pub chime_enabled: bool,
    pub input_device: Option<String>,
    pub muted: bool,
    pub recognition_mode: String, // "local" | "remote"
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            wake_word_enabled: false,
            dictation_model: DEFAULT_DICTATION_MODEL.into(),
            translation_model: DEFAULT_TRANSLATION_MODEL.into(),
            translate_to: String::new(),
            dictation_languages: vec![],
            vocabulary: vec![],
            verbatim: false,
            auto_insert: true,
            copy_to_clipboard: true,
            paste_multiline: true,
            silence_ms: 0,
            speak_completions: false,
            wake_sensitivity: 0.55,
            noise_calibration: 0.4,
            echo_suppression: true,
            language: "en-US".to_string(),
            voice_name: "Puck".to_string(),
            speech_speed: 1.0,
            chime_enabled: true,
            input_device: None,
            muted: false,
            recognition_mode: "local".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProviderSettings {
    pub active_route: ProviderRoute,
    pub local_only: bool,
    pub gemini_live_model: String,
    pub gemini_live_api_version: String, // "auto" | "v1beta" | "v1alpha"
    pub hermes_base_url: String,
    pub hermes_profile: String,
    pub hermes_model: Option<String>,
}

impl Default for ProviderSettings {
    fn default() -> Self {
        Self {
            active_route: ProviderRoute::GeminiLive,
            local_only: false,
            gemini_live_model: "gemini-4-live".to_string(),
            gemini_live_api_version: "auto".to_string(),
            hermes_base_url: String::new(),
            hermes_profile: "default".to_string(),
            hermes_model: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FocusSettings {
    pub strict_eye_care_enabled: bool,
    pub eye_care_interval_secs: u64,
    pub eye_care_break_secs: u64,
    pub eye_care_warning_secs: u64,
    pub eye_care_blank_screen: bool,
    pub eye_care_strict_mode: bool,
    pub eye_care_allow_media_pause: bool,
    pub pomodoro_focus_mins: u32,
    pub pomodoro_break_mins: u32,
    pub timer_pills_hidden: bool,
    pub health_alerts_enabled: bool,
    pub battery_low_pct: u8,
    pub battery_full_pct: u8,
    pub high_ram_pct: u8,
    pub high_cpu_pct: u8,
    pub high_temp_c: u8,
    pub quiet_hours_enabled: bool,
    pub quiet_hours_start: String, // "22:00"
    pub quiet_hours_end: String,   // "07:00"
    pub timer_chime_enabled: bool,
    pub spoken_alerts_enabled: bool,
}

impl Default for FocusSettings {
    fn default() -> Self {
        Self {
            strict_eye_care_enabled: false,
            eye_care_interval_secs: 20 * 60,
            eye_care_break_secs: 20,
            eye_care_warning_secs: 15,
            eye_care_blank_screen: true,
            eye_care_strict_mode: true,
            eye_care_allow_media_pause: true,
            pomodoro_focus_mins: 25,
            pomodoro_break_mins: 5,
            timer_pills_hidden: false,
            health_alerts_enabled: true,
            battery_low_pct: 20,
            battery_full_pct: 95,
            high_ram_pct: 90,
            high_cpu_pct: 92,
            high_temp_c: 88,
            quiet_hours_enabled: false,
            quiet_hours_start: "22:00".to_string(),
            quiet_hours_end: "07:00".to_string(),
            timer_chime_enabled: true,
            spoken_alerts_enabled: false,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum CursorSpeed { Instant, #[default] Adaptive, Guided }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub appearance: AppearanceSettings,
    pub shortcuts: ShortcutBindings,
    pub voice: VoiceSettings,
    pub providers: ProviderSettings,
    pub focus: FocusSettings,
    #[serde(default)]
    pub floating_bar: FloatingBarSettings,
    pub launch_at_sign_in: bool,
    pub notes_dir: String,
    pub output_dir: String,
    pub approved_folders: Vec<String>,
    pub site_aliases: BTreeMap<String, String>,
    #[serde(default)]
    pub tool_execution_mode: ToolExecutionMode,
    pub tool_permissions: BTreeMap<String, ToolPermissionMode>,
    #[serde(default = "default_memory_limit")]
    pub memory_limit: usize,
    pub audit_retention_days: u32,
    pub active_workspace: String,
    pub assistant_instructions: String,
    #[serde(default)]
    pub cursor_speed: CursorSpeed,
    pub cua_max_actions: u32,
    pub cua_max_duration_secs: u64,
    pub external_cua_endpoint: String,
}

fn default_memory_limit() -> usize {
    12
}

impl Default for AppSettings {
    fn default() -> Self {
        let mut site_aliases = BTreeMap::new();
        site_aliases.insert("github".to_string(), "https://github.com".to_string());
        site_aliases.insert("wikipedia".to_string(), "https://en.wikipedia.org".to_string());
        site_aliases.insert("docs".to_string(), "https://learn.microsoft.com/en-us/windows/".to_string());

        Self {
            appearance: AppearanceSettings::default(),
            shortcuts: ShortcutBindings::default(),
            voice: VoiceSettings::default(),
            providers: ProviderSettings::default(),
            focus: FocusSettings::default(),
            floating_bar: FloatingBarSettings::default(),
            launch_at_sign_in: false,
            notes_dir: String::new(),
            output_dir: String::new(),
            approved_folders: Vec::new(),
            site_aliases,
            tool_execution_mode: ToolExecutionMode::Normal,
            tool_permissions: BTreeMap::new(),
            memory_limit: default_memory_limit(),
            audit_retention_days: 30,
            active_workspace: "Default".to_string(),
            assistant_instructions: "Be concise, accurate, and explain what requires permission before acting.".to_string(),
            cursor_speed: CursorSpeed::Adaptive,
            cua_max_actions: 20,
            cua_max_duration_secs: 120,
            external_cua_endpoint: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyStatus {
    pub name: String,
    pub label: String,
    pub source: String, // "vault" | "env" | "missing"
    pub configured: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SageRequest {
    pub request_id: String,
    pub session_id: String,
    pub workspace: String,
    pub source: String, // "chat" | "voice" | "hotkey" | "tray" | "widget" | "mcp"
    pub intent: String,
    pub arguments: serde_json::Value,
    pub timestamp: DateTime<Utc>,
}

impl SageRequest {
    pub fn new(
        session_id: impl Into<String>,
        workspace: impl Into<String>,
        source: impl Into<String>,
        intent: impl Into<String>,
        arguments: serde_json::Value,
    ) -> Self {
        Self {
            request_id: Uuid::new_v4().to_string(),
            session_id: session_id.into(),
            workspace: workspace.into(),
            source: source.into(),
            intent: intent.into(),
            arguments,
            timestamp: Utc::now(),
        }
    }

    pub fn payload_hash(&self) -> String {
        let canonical = format!(
            "{}|{}|{}|{}",
            self.intent,
            self.workspace,
            self.source,
            serde_json::to_string(&self.arguments).unwrap_or_default()
        );
        sha256_hex(&canonical)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SageEvent {
    pub run_id: String,
    pub step_id: Option<String>,
    pub seq: u64,
    pub timestamp: DateTime<Utc>,
    pub status: StepStatus,
    pub message: String,
    pub data: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SageResult {
    pub request_id: String,
    pub ok: bool,
    pub outcome: String, // "success" | "blocked" | "changed_target" | "timed_out" | "unknown" | "cancelled"
    pub summary: String,
    pub evidence: Option<serde_json::Value>,
    pub retry_eligible: bool,
    pub undo_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRequest {
    pub id: String,
    pub run_id: String,
    pub step_id: String,
    pub tool_name: String,
    pub title: String,
    pub target: String,
    pub preview: String,
    pub destination: Option<String>,
    pub payload_hash: String,
    pub arguments: serde_json::Value,
    pub editable: bool,
    pub created_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub decision: Option<ApprovalDecision>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    pub session_id: String,
    pub role: String, // "user" | "assistant" | "system" | "tool"
    pub content: String,
    pub route: Option<String>,
    pub attachments: Vec<String>,
    pub included_context: Vec<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatSession {
    pub id: String,
    pub title: String,
    pub workspace: String,
    pub private_mode: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskStep {
    pub id: String,
    pub run_id: String,
    pub seq: u32,
    pub title: String,
    pub tool_name: String,
    pub status: StepStatus,
    pub detail: String,
    pub undo_token: Option<String>,
    pub approval_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRun {
    pub id: String,
    pub session_id: String,
    pub title: String,
    pub source: String, // "local" | "hermes" | "mcp"
    pub status: StepStatus,
    pub route_label: String,
    pub steps: Vec<TaskStep>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl TaskRun {
    pub fn resolve_approval(&mut self, id: &str, status: StepStatus, detail: &str) {
        if let Some(step) = self.steps.iter_mut().find(|s| s.approval_id.as_deref() == Some(id)) {
            step.approval_id = None;
            step.status = status;
            step.detail = detail.to_string();
            self.updated_at = Utc::now();
            self.status = if self.steps.iter().any(|s| s.status == StepStatus::NeedsApproval) {
                StepStatus::NeedsApproval
            } else {
                status
            };
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSnapshot {
    pub version: String,
    pub voice_state: VoiceState,
    pub control_mode: ControlMode,
    pub live_active: bool,
    pub live_model: Option<String>,
    pub live_api_version: Option<String>,
    pub sharing_active: bool,
    pub sharing_source: Option<String>,
    pub sharing_recipient: Option<String>,
    pub sharing_started_at: Option<DateTime<Utc>>,
    pub active_window_title: Option<String>,
    pub active_process_name: Option<String>,
    pub last_error: Option<String>,
    pub emergency_stopped: bool,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryEntry {
    pub id: String,
    pub workspace: String,
    pub category: String,
    pub content: String,
    pub pinned: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub id: String,
    #[serde(default)]
    pub session_id: Option<String>,
    pub timestamp: DateTime<Utc>,
    pub source: String,
    pub action: String,
    pub decision: String,
    pub duration_ms: u64,
    pub status: String,
    pub summary: String,
}

pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn new_id(prefix: &str) -> String {
    format!("{prefix}_{}", Uuid::new_v4().simple())
}
