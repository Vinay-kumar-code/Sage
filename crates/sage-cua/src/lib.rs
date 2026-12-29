pub mod access;
pub mod takeover;
use chrono::{DateTime, Duration, Utc};
use sage_core::ControlMode;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum CuaAction {
    FindControl { query: String },
    Highlight { target_id: String, label: String },
    Invoke { target_id: String },
    Move { x: i32, y: i32 },
    Click {
        x: i32,
        y: i32,
        #[serde(default = "default_button")]
        button: String,
    },
    Scroll {
        delta_y: i32,
        #[serde(default)]
        x: Option<i32>,
        #[serde(default)]
        y: Option<i32>,
    },
    Drag { from_x: i32, from_y: i32, to_x: i32, to_y: i32 },
    TypeText { text: String },
    PressKeys { keys: Vec<String> },
    FocusWindow {
        query: String,
        #[serde(default)]
        hwnd: Option<isize>,
    },
    WaitFor { target_id: String, timeout_ms: u64 },
    ReadValue { target_id: String },
}

fn default_button() -> String {
    "left".to_string()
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
    pub mode: ControlMode,
    pub supported_actions: Vec<String>,
    pub target_app: Option<String>,
    pub active_window_title: Option<String>,
    pub active_process_name: Option<String>,
    pub last_self_test: Option<DateTime<Utc>>,
    pub last_self_test_ok: bool,
    pub last_self_test_message: String,
    pub external_endpoint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CuaCheckResult {
    pub allowed: bool,
    pub outcome: String, // "ok" | "blocked" | "changed_target" | "budget_exhausted"
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CuaExecutionResult {
    pub ok: bool,
    pub outcome: String,
    pub summary: String,
    pub foreground_window: Option<String>,
    pub foreground_process: Option<String>,
    pub cursor_x: i32,
    pub cursor_y: i32,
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
            mode: ControlMode::Default,
            grant: None,
            status: CuaDriverStatus {
                driver_kind: "windows_uia_sendinput".to_string(),
                connected: cfg!(windows),
                version: env!("CARGO_PKG_VERSION").to_string(),
                mode: ControlMode::Default,
                supported_actions: vec![
                    "find_control", "invoke", "wait_for", "browser_document", "cua_steps",
                    "highlight",
                    "move",
                    "click",
                    "scroll",
                    "drag",
                    "type_text",
                    "press_keys",
                    "focus_window",
                    "read_value",
                ]
                .into_iter()
                .map(String::from)
                .collect(),
                target_app: None,
                active_window_title: None,
                active_process_name: None,
                last_self_test: None,
                last_self_test_ok: true,
                last_self_test_message: if cfg!(windows) {
                    "Ready (Default unified mode: Observe, Guide, and Execute enabled).".to_string()
                } else {
                    "Non-Windows host: Win32 input driver is available on Windows 11 builds.".to_string()
                },
                external_endpoint: String::new(),
            },
            emergency_stopped: false,
        }
    }
}

impl CuaCoordinator {
    pub fn set_mode(&mut self, mode: ControlMode) {
        self.mode = mode;
        self.status.mode = mode;
        if mode == ControlMode::Observe || mode == ControlMode::Guide {
            self.grant = None;
            self.status.target_app = None;
        }
    }

    pub fn grant_execute(
        &mut self,
        process_name: String,
        window_title: String,
        max_actions: u32,
        max_duration_secs: u64,
    ) -> CuaGrant {
        self.emergency_stopped = false;
        self.mode = ControlMode::Execute;
        self.status.mode = ControlMode::Execute;
        let now = Utc::now();
        let grant = CuaGrant {
            id: sage_core::new_id("cua"),
            mode: ControlMode::Execute,
            allowed_process: process_name.clone(),
            allowed_window_title: window_title,
            max_actions: max_actions.max(1),
            actions_used: 0,
            created_at: now,
            expires_at: now + Duration::seconds(max_duration_secs.clamp(10, 86400) as i64),
            active: true,
        };
        self.status.target_app = Some(process_name);
        self.grant = Some(grant.clone());
        grant
    }

    pub fn clear_grant(&mut self) {
        self.grant = None;
        self.status.target_app = None;
        self.mode = ControlMode::Default;
        self.status.mode = ControlMode::Default;
    }

    pub fn refresh_foreground_status(&mut self) {
        let (title, proc_name) = sage_windows::get_active_window_summary();
        self.status.active_window_title = title;
        self.status.active_process_name = proc_name;
        self.status.mode = self.mode;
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

        let invalid = match action {
            CuaAction::Click { button, .. } => !matches!(
                button.trim().to_ascii_lowercase().as_str(),
                "left" | "right" | "middle" | "double" | "double_left"
            ),
            CuaAction::Scroll { x, y, delta_y } => x.is_some() != y.is_some() || *delta_y == 0,
            CuaAction::TypeText { text } => {
                text.is_empty() || text.len() > 4000 || text.chars().any(char::is_control)
            }
            CuaAction::PressKeys { keys } => !valid_key_chord(keys),
            _ => false,
        };
        if invalid {
            return CuaCheckResult { allowed: false, outcome:"blocked".into(),
                reason:"Invalid input. Use a supported button, paired coordinates, nonzero wheel delta, plain text or a separate key shortcut.".into() };
        }

        let is_mutating = matches!(
            action,
            CuaAction::Invoke { .. }
                | CuaAction::Move { .. }
                | CuaAction::Click { .. }
                | CuaAction::Scroll { .. }
                | CuaAction::Drag { .. }
                | CuaAction::TypeText { .. }
                | CuaAction::PressKeys { .. }
                | CuaAction::FocusWindow { .. }
        );

        // Observe, Guide, and Read actions ALWAYS work in Default mode.
        if !is_mutating {
            if matches!(action, CuaAction::Highlight { .. }) && self.mode == ControlMode::Observe {
                return CuaCheckResult {
                    allowed: false,
                    outcome: "blocked".to_string(),
                    reason: "Restricted Observe mode blocks overlays. Switch to Default mode.".to_string(),
                };
            }
            return CuaCheckResult {
                allowed: true,
                outcome: "ok".to_string(),
                reason: "Read-only / guidance action permitted.".to_string(),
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

        // In unified Default mode without an explicit app lock, all observe/guide/execute tools work out of the box.
        if self.mode == ControlMode::Default && self.grant.is_none() {
            return CuaCheckResult {
                allowed: true,
                outcome: "ok".to_string(),
                reason: "Permitted in Default unified mode.".to_string(),
            };
        }

        if self.mode == ControlMode::Observe || self.mode == ControlMode::Guide {
            return CuaCheckResult {
                allowed: false,
                outcome: "blocked".to_string(),
                reason: "Switch to Default mode to run input control actions.".to_string(),
            };
        }

        let Some(grant) = self.grant.as_mut() else {
            return CuaCheckResult {
                allowed: false,
                outcome: "blocked".to_string(),
                reason: "No active app-scoped CUA grant.".to_string(),
            };
        };

        if !grant.active || Utc::now() > grant.expires_at {
            grant.active = false;
            return CuaCheckResult {
                allowed: false,
                outcome: "budget_exhausted".to_string(),
                reason: "CUA grant expired. Clear lock or grant again.".to_string(),
            };
        }

        if grant.actions_used >= grant.max_actions {
            grant.active = false;
            return CuaCheckResult {
                allowed: false,
                outcome: "budget_exhausted".to_string(),
                reason: format!(
                    "Action budget exhausted ({} / {}). Clear lock or grant again.",
                    grant.actions_used, grant.max_actions
                ),
            };
        }

        if grant.allowed_process.trim().is_empty()
            || !grant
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
            reason: format!(
                "Action {}/{} permitted for {}.",
                grant.actions_used, grant.max_actions, grant.allowed_process
            ),
        }
    }

    pub fn execute_action(
        &mut self,
        action: &CuaAction,
        frame_age_ms: u64,
        is_sensitive_field: bool,
    ) -> CuaExecutionResult {
        self.execute_guarded(action,frame_age_ms,is_sensitive_field,&Motion{speed:CursorSpeed::Adaptive,active:&||true})
    }

    pub fn execute_guarded(&mut self, action:&CuaAction, frame_age_ms:u64, is_sensitive_field:bool, motion:&Motion<'_>)->CuaExecutionResult {
        let (fg_title, fg_proc) = sage_windows::get_active_window_summary();
        let fg_proc_str = fg_proc.clone().unwrap_or_default();
        self.status.active_window_title = fg_title.clone();
        self.status.active_process_name = fg_proc.clone();

        #[cfg(windows)]
        let is_sensitive_field = is_sensitive_field
            || (matches!(
                action,
                CuaAction::TypeText { .. } | CuaAction::PressKeys { .. }
            ) && (sage_windows::dictation_target().is_none()
                || access::password_focused().unwrap_or(true)));
        let check = self.validate_action(action, &fg_proc_str, frame_age_ms, is_sensitive_field);
        if !check.allowed {
            let metrics = sage_windows::get_screen_metrics();
            return CuaExecutionResult {
                ok: false,
                outcome: check.outcome,
                summary: check.reason,
                foreground_window: fg_title,
                foreground_process: fg_proc,
                cursor_x: metrics.cursor_x,
                cursor_y: metrics.cursor_y,
            };
        }

        let exec = motion.check().and_then(|_| match action {
            CuaAction::FindControl { query } => access::controls(access::foreground(),false,query)
                .map(|list|format!("Matched {} visible controls.",list.len())),
            CuaAction::ReadValue { target_id } => access::controls(access::foreground(),false,target_id)
                .and_then(|list|access::unique(&list,target_id,"")?.map(|c|format!("{} ({}) enabled: {}",c.name,c.role,c.enabled)).ok_or("No exact match.".into())),
            CuaAction::Highlight { label, .. } => Ok(format!("Highlight queued: {label}")),
            CuaAction::WaitFor { timeout_ms, target_id } => {
                let window=access::foreground();
                access::until(std::time::Duration::from_millis((*timeout_ms).min(5000)),motion.active,||{
                    let list=access::controls(window,false,target_id)?;
                    Ok(access::unique(&list,target_id,"")?.filter(|c|c.enabled).map(|_|"Target ready.".into()))
                })
            }
            CuaAction::FocusWindow { query, hwnd } => {
                sage_windows::focus_window_scoped(query, *hwnd, self.grant.as_ref().map(|g| g.allowed_process.as_str()))
                    .map(|w| format!("Focused '{}' ({}).", w.title, w.process_name))
            }
            CuaAction::Move { x, y } => win32_move_cursor(*x, *y, motion),
            CuaAction::Click { x, y, button } => win32_click(*x, *y, button, motion),
            CuaAction::Scroll { delta_y, x, y } => win32_scroll(*delta_y, *x, *y, motion),
            CuaAction::Drag { from_x, from_y, to_x, to_y } => {
                win32_drag(*from_x, *from_y, *to_x, *to_y, motion)
            }
            CuaAction::TypeText { text } => {
                #[cfg(windows)]
                let target = sage_windows::dictation_target().ok_or("Cannot verify focused text field.")?;
                for chunk in text.chars().collect::<Vec<_>>().chunks(64) {
                    #[cfg(windows)]
                    if !sage_windows::can_insert(target) || access::password_focused()? {
                        return Err("Focus changed or became sensitive. Check for partial input before continuing.".into());
                    }
                    motion.check()?;
                    win32_type_text(&chunk.iter().collect::<String>())?;
                }
                Ok(format!("Sent {} characters.",text.chars().count()))
            },
            CuaAction::PressKeys { keys } => win32_press_keys(keys),
            CuaAction::Invoke { target_id } => {
                access::perform(access::foreground(),false,&access::Step{action:access::Operation::Activate,name:target_id.clone(),role:String::new(),text:None,expect:None}, motion.active)
                    .map(|effect|format!("Control activation: {effect:?}"))
            }
        });

        let metrics = sage_windows::get_screen_metrics();
        let (after_title, after_proc) = sage_windows::get_active_window_summary();
        self.status.active_window_title = after_title.clone();
        self.status.active_process_name = after_proc.clone();

        match exec {
            Ok(summary) => CuaExecutionResult {
                ok: true,
                outcome: if matches!(action,CuaAction::Click{..}|CuaAction::Scroll{..}|CuaAction::Drag{..}|CuaAction::TypeText{..}|CuaAction::PressKeys{..}|CuaAction::Invoke{..}) {"dispatched"} else {"ok"}.into(),
                summary,
                foreground_window: after_title,
                foreground_process: after_proc,
                cursor_x: metrics.cursor_x,
                cursor_y: metrics.cursor_y,
            },
            Err(err) => CuaExecutionResult {
                ok: false,
                outcome: "error".to_string(),
                summary: err,
                foreground_window: after_title,
                foreground_process: after_proc,
                cursor_x: metrics.cursor_x,
                cursor_y: metrics.cursor_y,
            },
        }
    }

    pub fn emergency_stop(&mut self) {
        self.emergency_stopped = true;
        if let Some(grant) = self.grant.as_mut() {
            grant.active = false;
        }
        self.status.target_app = None;
    }

    pub fn resume(&mut self) {
        self.emergency_stopped = false;
        self.clear_grant();
    }

    pub fn disconnect(&mut self) {
        self.emergency_stop();
        self.status.connected = false;
    }

    pub fn run_self_test(&mut self) -> CuaDriverStatus {
        let metrics = sage_windows::get_screen_metrics();
        let (title, proc_name) = sage_windows::get_active_window_summary();
        self.status.active_window_title = title.clone();
        self.status.active_process_name = proc_name.clone();
        self.status.mode = self.mode;
        self.status.last_self_test = Some(Utc::now());

        #[cfg(windows)]
        {
            let win_count = sage_windows::list_open_windows().len();
            let ok = metrics.virtual_width > 0 && metrics.virtual_height > 0;
            self.status.connected = ok;
            self.status.last_self_test_ok = ok;
            self.status.last_self_test_message = if ok {
                format!(
                    "Windows UI Automation + SendInput · Virtual desktop {}x{} · Cursor ({}, {}) · {} open window(s) · Active: {}",
                    metrics.virtual_width,
                    metrics.virtual_height,
                    metrics.cursor_x,
                    metrics.cursor_y,
                    win_count,
                    title.as_deref().unwrap_or("none")
                )
            } else {
                "Could not read Windows desktop metrics.".to_string()
            };
        }

        #[cfg(not(windows))]
        {
            let _ = metrics;
            self.status.connected = false;
            self.status.last_self_test_ok = false;
            self.status.last_self_test_message =
                "Win32 CUA input control runs only on Windows 11 builds.".to_string();
        }

        self.status.clone()
    }
}

pub use sage_core::CursorSpeed;

pub struct Motion<'a> {
    pub speed: CursorSpeed,
    pub active: &'a dyn Fn()->bool,
}

impl Motion<'_> {
    pub fn check(&self) -> Result<(),String> {
        if (self.active)() { Ok(()) } else { Err("Input interrupted by user or a changed target.".into()) }
    }

    pub fn timing(&self,distance:f64)->(i32,u64){
        match self.speed {
            CursorSpeed::Instant => (1,0),
            CursorSpeed::Adaptive => ((distance / 165.0).ceil().clamp(1.0,8.0) as i32,5),
            CursorSpeed::Guided => ((distance / 80.0).ceil().clamp(4.0,20.0) as i32,12),
        }
    }
}

#[cfg(windows)]
fn normalize_virtual_coords(x: i32, y: i32) -> (i32, i32) {
    let m = sage_windows::get_screen_metrics();
    let nx = (((x - m.virtual_x) as f64) * 65535.0 / ((m.virtual_width - 1).max(1) as f64))
        .round()
        .clamp(0.0, 65535.0) as i32;
    let ny = (((y - m.virtual_y) as f64) * 65535.0 / ((m.virtual_height - 1).max(1) as f64))
        .round()
        .clamp(0.0, 65535.0) as i32;
    (nx, ny)
}

#[cfg(windows)]
fn send_inputs(inputs: &[windows_sys::Win32::UI::Input::KeyboardAndMouse::INPUT]) -> Result<(), String> {
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT};
    if inputs.is_empty() {
        return Ok(());
    }
    unsafe {
        let sent = SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
        if sent == 0 {
            let err = GetLastError();
            return Err(format!(
                "Windows blocked input (SendInput error {err}). Target window may be running as Administrator or on a secure desktop."
            ));
        }
        if sent != inputs.len() as u32 {
            return Err(format!("Only {sent}/{} input events were delivered.", inputs.len()));
        }
    }
    Ok(())
}

#[cfg(windows)]
fn mouse_event(dx: i32, dy: i32, mouse_data: u32, flags: u32) -> windows_sys::Win32::UI::Input::KeyboardAndMouse::INPUT {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_MOUSE, MOUSEINPUT};
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: mouse_data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

#[cfg(windows)]
fn key_event(vk: u16, scan: u16, flags: u32) -> windows_sys::Win32::UI::Input::KeyboardAndMouse::INPUT {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT};
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

#[cfg(windows)]
fn is_extended_vk(vk: u16) -> bool {
    matches!(
        vk,
        0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0xA3 | 0xA5 | 0x6F
    )
}

#[cfg(windows)]
fn vk_event(vk: u16, key_up: bool) -> windows_sys::Win32::UI::Input::KeyboardAndMouse::INPUT {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MapVirtualKeyW, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    };
    let scan = unsafe { MapVirtualKeyW(vk as u32, 0) as u16 };
    let mut flags = 0u32;
    if is_extended_vk(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if key_up {
        flags |= KEYEVENTF_KEYUP;
    }
    key_event(vk, scan, flags)
}

#[cfg(windows)]
fn win32_move_cursor(x: i32, y: i32, motion: &Motion<'_>) -> Result<String, String> {
    let [ox, oy, w, h] = sage_windows::screen_area(true);
    if x < ox
        || y < oy
        || x >= ox.saturating_add(w)
        || y >= oy.saturating_add(h)
        || sage_windows::window_at(x, y) == 0
    {
        return Err("Cursor target is outside the desktop.".into());
    }
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let mut cur = POINT { x, y };
    let has_cur = unsafe { GetCursorPos(&mut cur) != 0 };
    if has_cur {
        let dist = (x as f64 - cur.x as f64).hypot(y as f64 - cur.y as f64);
        if dist > 40.0 {
            let (steps,delay) = motion.timing(dist);
            for i in 1..steps {
                motion.check()?;
                let t = i as f64 / steps as f64;
                // Smooth ease-out cubic so cursor movement is clearly trackable like Skydive.
                let ease = 1.0 - (1.0 - t).powi(3);
                let ix = cur.x + ((x - cur.x) as f64 * ease).round() as i32;
                let iy = cur.y + ((y - cur.y) as f64 * ease).round() as i32;
                let (nx, ny) = normalize_virtual_coords(ix, iy);
                send_inputs(&[mouse_event(
                    nx,
                    ny,
                    0,
                    MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                )])?;
                std::thread::sleep(std::time::Duration::from_millis(delay));
            }
        }
    }
    motion.check()?;
    let (nx, ny) = normalize_virtual_coords(x, y);
    send_inputs(&[mouse_event(
        nx,
        ny,
        0,
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
    )])?;
    let mut actual = POINT { x:0, y:0 };
    if unsafe {GetCursorPos(&mut actual)} == 0 || actual.x.abs_diff(x)>1 || actual.y.abs_diff(y)>1 {
        return Err("Cursor moved or target outside the display.".into())
    }
    Ok(format!("Moved cursor to ({x}, {y})."))
}

#[cfg(not(windows))]
#[allow(unused_variables)]
fn win32_move_cursor(x: i32, y: i32, motion: &Motion<'_>) -> Result<String, String> {
    Ok(format!("Dry-run move cursor to ({x}, {y})."))
}

#[cfg(windows)]
fn win32_click(x: i32, y: i32, button: &str, motion: &Motion<'_>) -> Result<String, String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
        MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    };
    win32_move_cursor(x, y, motion)?;
    motion.check()?;
    let (down, up, double) = match button.trim().to_ascii_lowercase().as_str() {
        "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, false),
        "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, false),
        "double" | "double_left" => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, true),
        _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, false),
    };
    if double {
        send_inputs(&[
            mouse_event(0, 0, 0, down),
            mouse_event(0, 0, 0, up),
        ])?;
        std::thread::sleep(std::time::Duration::from_millis(55));
        motion.check()?;
        send_inputs(&[
            mouse_event(0, 0, 0, down),
            mouse_event(0, 0, 0, up),
        ])?;
    } else {
        send_inputs(&[mouse_event(0, 0, 0, down), mouse_event(0, 0, 0, up)])?;
    }
    Ok(format!("Clicked {button} at ({x}, {y})."))
}

#[cfg(not(windows))]
#[allow(unused_variables)]
fn win32_click(x: i32, y: i32, button: &str, motion: &Motion<'_>) -> Result<String, String> {
    Ok(format!("Dry-run click {button} at ({x}, {y})."))
}

#[cfg(windows)]
fn win32_scroll(delta_y: i32, x: Option<i32>, y: Option<i32>, motion: &Motion<'_>) -> Result<String, String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::MOUSEEVENTF_WHEEL;
    if let (Some(px), Some(py)) = (x, y) {
        win32_move_cursor(px, py, motion)?;
    }
    // Treat small integers (-20..=20) as mouse wheel notches (120 units per notch).
    let wheel = if delta_y.unsigned_abs() <= 20 {
        delta_y.saturating_mul(120)
    } else {
        delta_y
    };
    motion.check()?;
    send_inputs(&[mouse_event(0, 0, wheel as u32, MOUSEEVENTF_WHEEL)])?;
    Ok(format!("Scrolled wheel by {wheel} units."))
}

#[cfg(not(windows))]
#[allow(unused_variables)]
fn win32_scroll(delta_y: i32, x: Option<i32>, y: Option<i32>, motion: &Motion<'_>) -> Result<String, String> {
    Ok(format!("Dry-run scroll {delta_y} at ({x:?}, {y:?})."))
}

#[cfg(windows)]
fn win32_drag(from_x: i32, from_y: i32, to_x: i32, to_y: i32, motion: &Motion<'_>) -> Result<String, String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE,
        MOUSEEVENTF_VIRTUALDESK,
    };
    if sage_windows::window_at(to_x, to_y) == 0 {
        return Err("Drag destination is outside the display.".into());
    }
    win32_move_cursor(from_x, from_y, motion)?;
    motion.check()?;
    send_inputs(&[mouse_event(0, 0, 0, MOUSEEVENTF_LEFTDOWN)])?;
    let steps = match motion.speed {CursorSpeed::Guided=>18,CursorSpeed::Instant=>4,_=>10};
    let drag = (|| -> Result<(),String> {
    for i in 1..=steps {
        motion.check()?;
        let t = i as f64 / steps as f64;
        let ix = from_x + ((to_x - from_x) as f64 * t).round() as i32;
        let iy = from_y + ((to_y - from_y) as f64 * t).round() as i32;
        let (nx, ny) = normalize_virtual_coords(ix, iy);
        send_inputs(&[mouse_event(
            nx,
            ny,
            0,
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )])?;
        std::thread::sleep(std::time::Duration::from_millis(7));
    }
    Ok(())
    })();
    // Always release a held mouse button even after an interruption.
    send_inputs(&[mouse_event(0, 0, 0, MOUSEEVENTF_LEFTUP)])?;
    drag?;
    Ok(format!("Dragged from ({from_x}, {from_y}) to ({to_x}, {to_y})."))
}

#[cfg(not(windows))]
#[allow(unused_variables)]
fn win32_drag(from_x: i32, from_y: i32, to_x: i32, to_y: i32, motion: &Motion<'_>) -> Result<String, String> {
    Ok(format!("Dry-run drag from ({from_x}, {from_y}) to ({to_x}, {to_y})."))
}

#[cfg(windows)]
fn win32_type_text(text: &str) -> Result<String, String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_KEYUP, KEYEVENTF_UNICODE};
    if text.is_empty() {
        return Ok("Typed empty text (no-op).".to_string());
    }
    if text.len() > 4000 {
        return Err("Text exceeds 4000-byte safety limit per call.".to_string());
    }
    let mut events = Vec::with_capacity(text.len() * 2);
    for ch in text.chars() {
        match ch {
            '\n' => {
                events.push(key_event(0x0D, 0, 0));
                events.push(key_event(0x0D, 0, KEYEVENTF_KEYUP));
            }
            '\r' => {}
            '\t' => {
                events.push(key_event(0x09, 0, 0));
                events.push(key_event(0x09, 0, KEYEVENTF_KEYUP));
            }
            other => {
                let mut utf16 = [0u16; 2];
                for unit in other.encode_utf16(&mut utf16) {
                    events.push(key_event(0, *unit, KEYEVENTF_UNICODE));
                    events.push(key_event(0, *unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
                }
            }
        }
    }
    send_inputs(&events)?;
    Ok(format!("Typed {} character(s).", text.chars().count()))
}

#[cfg(not(windows))]
fn win32_type_text(text: &str) -> Result<String, String> {
    Ok(format!("Dry-run type {} character(s).", text.chars().count()))
}

fn valid_key_chord(keys: &[String]) -> bool {
    if !(1..=5).contains(&keys.len()) {
        return false;
    }
    let mut seen = Vec::new();
    for (i, name) in keys.iter().enumerate() {
        let Some(vk) = map_virtual_key(name) else {
            return false;
        };
        if seen.contains(&vk) || (i + 1 < keys.len() && !matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B)) {
            return false;
        }
        seen.push(vk);
    }
    true
}

fn map_virtual_key(name: &str) -> Option<u16> {
    let k = name.trim().to_ascii_lowercase();
    match k.as_str() {
        "ctrl" | "control" => Some(0x11),
        "alt" | "menu" => Some(0x12),
        "shift" => Some(0x10),
        "win" | "meta" | "super" | "windows" => Some(0x5B),
        "enter" | "return" => Some(0x0D),
        "tab" => Some(0x09),
        "esc" | "escape" => Some(0x1B),
        "space" | "spacebar" => Some(0x20),
        "backspace" | "bs" => Some(0x08),
        "delete" | "del" => Some(0x2E),
        "insert" | "ins" => Some(0x2D),
        "left" => Some(0x25),
        "up" => Some(0x26),
        "right" => Some(0x27),
        "down" => Some(0x28),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pageup" | "pgup" => Some(0x21),
        "pagedown" | "pgdn" => Some(0x22),
        "capslock" => Some(0x14),
        "printscreen" | "prtsc" => Some(0x2C),
        "f1" => Some(0x70),
        "f2" => Some(0x71),
        "f3" => Some(0x72),
        "f4" => Some(0x73),
        "f5" => Some(0x74),
        "f6" => Some(0x75),
        "f7" => Some(0x76),
        "f8" => Some(0x77),
        "f9" => Some(0x78),
        "f10" => Some(0x79),
        "f11" => Some(0x7A),
        "f12" => Some(0x7B),
        ";" => Some(0xBA),
        "=" | "+" => Some(0xBB),
        "," => Some(0xBC),
        "-" => Some(0xBD),
        "." => Some(0xBE),
        "/" => Some(0xBF),
        "`" => Some(0xC0),
        "[" => Some(0xDB),
        "\\" => Some(0xDC),
        "]" => Some(0xDD),
        "'" => Some(0xDE),
        s if s.len() == 1 => {
            let b = s.as_bytes()[0];
            if b.is_ascii_lowercase() {
                Some((b - 32) as u16) // VK_A..VK_Z == 0x41..0x5A
            } else if b.is_ascii_digit() {
                Some(b as u16) // VK_0..VK_9 == 0x30..0x39
            } else {
                None
            }
        }
        _ => None,
    }
}

#[cfg(windows)]
fn win32_press_keys(keys: &[String]) -> Result<String, String> {
    if keys.is_empty() {
        return Err("No keys supplied.".to_string());
    }
    let mut vks = Vec::with_capacity(keys.len());
    for k in keys {
        let vk = map_virtual_key(k).ok_or_else(|| format!("Unrecognized key name: '{k}'"))?;
        vks.push(vk);
    }
    let mut events = Vec::with_capacity(vks.len() * 2);
    for &vk in &vks {
        events.push(vk_event(vk, false));
    }
    for &vk in vks.iter().rev() {
        events.push(vk_event(vk, true));
    }
    send_inputs(&events)?;
    Ok(format!("Pressed keys: {}", keys.join("+")))
}

#[cfg(not(windows))]
fn win32_press_keys(keys: &[String]) -> Result<String, String> {
    for k in keys {
        if map_virtual_key(k).is_none() {
            return Err(format!("Unrecognized key name: '{k}'"));
        }
    }
    Ok(format!("Dry-run press keys: {}", keys.join("+")))
}

pub fn needs_clipboard_paste(text: &str, paste_multiline: bool) -> bool {
    paste_multiline && (text.chars().nth(240).is_some() || text.contains(['\n', '\r', '\t']))
}

/// Inserts dictated text into the original focused field.
/// Waits for global shortcut modifiers to release and clears accidental Alt menu activation
/// before sending Ctrl+V (with real hardware scan codes) or Unicode typing.
pub fn insert_dictation(
    target: sage_windows::DictationTarget,
    text: &str,
    copy_to_clipboard: bool,
    paste_multiline: bool,
) -> Result<String, String> {
    insert_dictation_if_active(target, text, copy_to_clipboard, paste_multiline, || true)
}

pub fn insert_dictation_if_active(
    target: sage_windows::DictationTarget,
    text: &str,
    copy_to_clipboard: bool,
    paste_multiline: bool,
    active: impl Fn() -> bool,
) -> Result<String, String> {
    if text.is_empty() {
        return Err("Transcript is empty.".into());
    }
    // Give the user time to release Ctrl+Alt+D / Ctrl+Alt+T before injecting paste/typing.
    if !sage_windows::wait_for_modifiers_released(1200) {
        return Err("A modifier key stayed held down. Copy the transcript from Sage.".into());
    }
    if !active() || !sage_windows::can_insert(target) {
        return Err("Focus changed before insertion. Copy the transcript from Sage.".into());
    }
    // If Alt accidentally opened the browser/app menu bar, dismiss menu mode first.
    if sage_windows::target_in_menu_mode(target) {
        let _ = win32_press_keys(&["esc".into()]);
        std::thread::sleep(std::time::Duration::from_millis(40));
    }

    if !active() || !sage_windows::can_insert(target) || sage_windows::target_in_menu_mode(target) {
        return Err("Focus or menu state changed. Copy the transcript from Sage.".into());
    }
    if needs_clipboard_paste(text, paste_multiline) {
        let mut cb = arboard::Clipboard::new()
            .map_err(|e| format!("Clipboard unavailable for paste: {e}"))?;
        let previous = if !copy_to_clipboard {
            cb.get_text().ok()
        } else {
            None
        };
        cb.set_text(text.to_string())
            .map_err(|e| format!("Could not write clipboard for paste: {e}"))?;
        let seq = sage_windows::clipboard_sequence_number();
        let verified = cb.get_text().ok().as_deref() == Some(text);
        if !verified || !sage_windows::can_insert(target) {
            if let Some(prev) = previous {
                if verified && sage_windows::clipboard_sequence_number() == seq {
                    let _ = cb.set_text(prev);
                }
            }
            return Err("Focus changed before paste. Text left safe without pressing Ctrl+V.".into());
        }
        drop(cb);
        std::thread::sleep(std::time::Duration::from_millis(35));
        let pressed = if active() && sage_windows::can_insert(target)
            && !sage_windows::target_in_menu_mode(target)
            && sage_windows::clipboard_sequence_number() == seq
        {
            win32_press_keys(&["ctrl".into(), "v".into()])
        } else {
            Err("Focus or clipboard changed before paste.".into())
        };
        if let Some(prev) = previous {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(650));
                if sage_windows::clipboard_sequence_number() == seq {
                    if let Ok(mut restore_cb) = arboard::Clipboard::new() {
                        let _ = restore_cb.set_text(prev);
                    }
                }
            });
        }
        return pressed.map(|_| format!("Pasted {} chars via clipboard.", text.chars().count()));
    }

    let literal = text.replace(['\n', '\r', '\t'], " ");
    let typed = win32_type_text(&literal)?;
    if copy_to_clipboard {
        if let Ok(mut cb) = arboard::Clipboard::new() {
            let _ = cb.set_text(text.to_string());
        }
    }
    Ok(typed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictation_routes_multiline_and_large_text_to_clipboard_paste() {
        assert!(!needs_clipboard_paste("hello world", true));
        assert!(needs_clipboard_paste("line 1\nline 2", true));
        assert!(needs_clipboard_paste("col1\tcol2", true));
        assert!(!needs_clipboard_paste("line 1\nline 2", false));
        assert!(needs_clipboard_paste(&"a".repeat(241), true));
        assert!(!needs_clipboard_paste(&"界".repeat(240), true));
        assert!(needs_clipboard_paste(&"a".repeat(4001), true));
    }

    #[test]
    fn default_mode_unifies_observe_guide_and_execute() {
        let mut cua = CuaCoordinator::default();
        assert_eq!(cua.mode, ControlMode::Default);
        let find = CuaAction::FindControl { query: "Notepad".into() };
        let hl = CuaAction::Highlight { target_id: "btn".into(), label: "Click".into() };
        let click = CuaAction::Click { x: 10, y: 10, button: "left".into() };
        assert!(cua.validate_action(&find, "notepad.exe", 0, false).allowed);
        assert!(cua.validate_action(&hl, "notepad.exe", 0, false).allowed);
        assert!(cua.validate_action(&click, "notepad.exe", 0, false).allowed);
        // Sensitive fields and emergency stop remain blocked.
        assert!(!cua.validate_action(&click, "notepad.exe", 0, true).allowed);
        cua.emergency_stop();
        assert!(!cua.validate_action(&click, "notepad.exe", 0, false).allowed);
    }

    #[test]
    fn rejects_focus_switch_stale_frame_and_budget_exhaustion_when_locked() {
        let mut cua = CuaCoordinator::default();
        cua.grant_execute("notepad.exe".into(), "Untitled".into(), 2, 120);
        let click = CuaAction::Click { x: 10, y: 10, button: "left".into() };
        assert!(cua.validate_action(&click, "notepad.exe", 100, false).allowed);
        assert!(!cua.validate_action(&click, "notepad.exe", 4000, false).allowed);
        assert!(!cua.validate_action(&click, "notepad.exe", 100, true).allowed);
        assert!(cua.validate_action(&click, "notepad.exe", 100, false).allowed);
        assert_eq!(cua.validate_action(&click, "notepad.exe", 100, false).outcome, "budget_exhausted");
        cua.grant_execute("notepad.exe".into(), "Untitled".into(), 5, 120);
        assert_eq!(cua.validate_action(&click, "teams.exe", 50, false).outcome, "changed_target");
    }

    #[test]
    fn takeover_speed_and_stale_default(){
        let motion=Motion{speed:CursorSpeed::Adaptive,active:&||false};
        assert!(motion.check().is_err());
        assert!(motion.timing(1000.).0>motion.timing(10.).0);
        let action=CuaAction::Click{x:12,y:42,button:"left".into()};
        assert!(!CuaCoordinator::default().validate_action(&action,"test",2501,false).allowed);
    }

    #[test]
    fn malformed_input_cannot_turn_into_a_left_click_or_a_submit() {
        let mut cua = CuaCoordinator::default();
        for action in [
            CuaAction::Click {
                x: 0,
                y: 0,
                button: "unknown".into(),
            },
            CuaAction::TypeText {
                text: "text\nsubmit".into(),
            },
            CuaAction::TypeText {
                text: "a\tb".into(),
            },
            CuaAction::Scroll {
                delta_y: 1,
                x: Some(3),
                y: None,
            },
            CuaAction::Scroll {
                delta_y: 0,
                x: None,
                y: None,
            },
            CuaAction::PressKeys { keys: vec![] },
            CuaAction::PressKeys {
                keys: vec!["tab".into(), "enter".into()],
            },
            CuaAction::PressKeys {
                keys: vec!["ctrl".into(), "control".into(), "s".into()],
            },
        ] {
            assert!(!cua.validate_action(&action, "chrome.exe", 0, false).allowed);
        }
        cua.grant_execute("".into(), "".into(), 5, u64::MAX);
        assert!(
            !cua.validate_action(&CuaAction::Move { x: 1, y: 1 }, "chrome.exe", 0, false)
                .allowed
        );
    }

    #[test]
    fn maps_common_keys() {
        assert!(valid_key_chord(&[
            "ctrl".into(),
            "shift".into(),
            "t".into()
        ]));
        assert_eq!(map_virtual_key("ctrl"), Some(0x11));
        assert_eq!(map_virtual_key("alt"), Some(0x12));
        assert_eq!(map_virtual_key("j"), Some(0x4A));
        assert_eq!(map_virtual_key("enter"), Some(0x0D));
        assert_eq!(map_virtual_key("unknown_key_xyz"), None);
    }
}
