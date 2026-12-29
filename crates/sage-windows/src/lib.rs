use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[cfg(windows)]
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use sysinfo::{Components, Disks, Networks, System};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingSupport {
    Direct,
    Guided,
    AdminRequired,
    ManagedByPolicy,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowsSettingEntry {
    pub id: String,
    pub category: String,
    pub label: String,
    pub description: String,
    pub support: SettingSupport,
    pub settings_uri: String,
    pub current_value: Option<String>,
    pub rollback_value: Option<String>,
    pub min_build: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsCoverageReport {
    pub catalog_version: String,
    pub total_entries: usize,
    pub direct_count: usize,
    pub guided_count: usize,
    pub admin_required_count: usize,
    pub managed_count: usize,
    pub unavailable_count: usize,
    pub direct_ratio_pct: f32,
    pub target_pct: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub path: String,
    pub source: String, // "shortcut" | "alias" | "builtin"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppLaunchResult {
    pub status: String, // "found" | "launched" | "chooser_required" | "not_found" | "blocked"
    pub message: String,
    pub matches: Vec<AppEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatusSnapshot {
    pub sampled_at: String,
    pub cpu_usage_pct: f32,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub ram_usage_pct: f32,
    pub disk_used_gb: f64,
    pub disk_total_gb: f64,
    pub battery_pct: Option<u8>,
    pub battery_charging: Option<bool>,
    pub battery_note: String,
    pub temp_c: Option<f32>,
    pub active_interfaces: Vec<String>,
    pub os_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    pub hwnd: isize,
    pub title: String,
    pub process_name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub is_foreground: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenMetrics {
    pub virtual_x: i32,
    pub virtual_y: i32,
    pub virtual_width: i32,
    pub virtual_height: i32,
    pub primary_width: i32,
    pub primary_height: i32,
    pub cursor_x: i32,
    pub cursor_y: i32,
}

pub fn build_settings_catalog() -> Vec<WindowsSettingEntry> {
    let e = |id: &str, cat: &str, label: &str, desc: &str, support: SettingSupport, uri: &str, cur: Option<&str>| {
        WindowsSettingEntry {
            id: id.to_string(),
            category: cat.to_string(),
            label: label.to_string(),
            description: desc.to_string(),
            support,
            settings_uri: uri.to_string(),
            current_value: cur.map(String::from),
            rollback_value: None,
            min_build: 22000,
        }
    };
    vec![
        // Audio & Media
        e("audio.output_volume", "Audio and media", "Output volume", "Adjust master speaker volume level (0–100%).", SettingSupport::Direct, "ms-settings:sound", None),
        e("audio.output_mute", "Audio and media", "Mute output", "Toggle system audio mute.", SettingSupport::Direct, "ms-settings:sound", None),
        e("audio.default_output", "Audio and media", "Default playback device", "Inspect or switch default output device.", SettingSupport::Guided, "ms-settings:sound", None),
        e("audio.input_level", "Audio and media", "Microphone level", "Guide or adjust selected input gain.", SettingSupport::Direct, "ms-settings:sound-defaultinputproperties", None),
        e("audio.volume_mixer", "Audio and media", "Per-app volume mixer", "Open Windows volume mixer.", SettingSupport::Guided, "ms-settings:apps-volume", None),
        // Display
        e("display.brightness", "Display", "Brightness", "Adjust internal panel brightness where supported.", SettingSupport::Direct, "ms-settings:display", None),
        e("display.resolution_scale", "Display", "Resolution & scale", "Change display scale and resolution with rollback.", SettingSupport::Guided, "ms-settings:display", None),
        e("display.night_light", "Display", "Night light", "Reduce blue light in evening hours.", SettingSupport::Guided, "ms-settings:nightlight", None),
        // Personalization
        e("personalization.theme_mode", "Personalization", "Windows light/dark mode", "Read or toggle Windows app theme mode independently of Sage accent.", SettingSupport::Direct, "ms-settings:personalization-colors", None),
        e("personalization.accent", "Personalization", "Windows accent color", "Inspect OS accent color for optional matching.", SettingSupport::Direct, "ms-settings:colors", None),
        e("personalization.wallpaper", "Personalization", "Wallpaper", "Open Windows background settings.", SettingSupport::Guided, "ms-settings:personalization-background", None),
        e("personalization.taskbar", "Personalization", "Taskbar preferences", "Configure taskbar alignment and auto-hide.", SettingSupport::Guided, "ms-settings:taskbar", None),
        // Connectivity
        e("net.wifi", "Connectivity", "Wi-Fi", "Open Wi-Fi and known networks.", SettingSupport::Guided, "ms-settings:network-wifi", None),
        e("net.bluetooth", "Connectivity", "Bluetooth & pairing", "Open Bluetooth devices and pairing.", SettingSupport::Guided, "ms-settings:bluetooth", None),
        e("net.airplane", "Connectivity", "Airplane mode", "Open Airplane mode switch.", SettingSupport::Guided, "ms-settings:network-airplanemode", None),
        e("net.vpn", "Connectivity", "VPN settings", "Manage configured VPN profiles.", SettingSupport::Guided, "ms-settings:network-vpn", None),
        // Power and focus
        e("power.mode", "Power and focus", "Power mode & battery", "Open power mode, sleep, and screen timeouts.", SettingSupport::Guided, "ms-settings:powersleep", None),
        e("power.battery_saver", "Power and focus", "Battery saver", "Manage Windows energy saver thresholds.", SettingSupport::Guided, "ms-settings:batterysaver", None),
        e("focus.dnd", "Power and focus", "Do not disturb", "Configure Windows notification quiet rules.", SettingSupport::Guided, "ms-settings:notifications", None),
        // Input & accessibility
        e("input.mouse", "Input and accessibility", "Mouse speed", "Open pointer speed settings.", SettingSupport::Direct, "ms-settings:mousetouchpad", None),
        e("input.keyboard", "Input and accessibility", "Keyboard layouts", "Manage typing languages and layouts.", SettingSupport::Guided, "ms-settings:regionlanguage", None),
        e("a11y.contrast", "Input and accessibility", "Contrast themes", "Open Windows high-contrast themes.", SettingSupport::Guided, "ms-settings:easeofaccess-highcontrast", None),
        e("a11y.text_size", "Input and accessibility", "Text size", "Adjust OS text scaling.", SettingSupport::Guided, "ms-settings:easeofaccess-display", None),
        e("a11y.captions", "Input and accessibility", "Live captions", "Open Windows captions and magnifier.", SettingSupport::Guided, "ms-settings:easeofaccess-closedcaptioning", None),
        // Apps & system
        e("apps.startup", "Applications and system", "Startup apps", "Review apps launched at sign-in.", SettingSupport::Guided, "ms-settings:startupapps", None),
        e("apps.defaults", "Applications and system", "Default apps", "Choose default browser and file handlers.", SettingSupport::Guided, "ms-settings:defaultapps", None),
        e("sys.storage", "Applications and system", "Storage", "Inspect disk usage and temporary files.", SettingSupport::Guided, "ms-settings:storagesense", None),
        e("sys.update", "Applications and system", "Windows Update", "Check Windows Update status (admin may be needed).", SettingSupport::AdminRequired, "ms-settings:windowsupdate", None),
        e("sys.datetime", "Applications and system", "Date, time & language", "Configure time zone and regional settings.", SettingSupport::Guided, "ms-settings:dateandtime", None),
        // Privacy & devices
        e("privacy.mic", "Privacy and devices", "Microphone permissions", "Guide user to protected OS consent toggles.", SettingSupport::Guided, "ms-settings:privacy-microphone", None),
        e("privacy.camera", "Privacy and devices", "Camera permissions", "Guide user to protected camera consent toggles.", SettingSupport::Guided, "ms-settings:privacy-webcam", None),
        e("privacy.location", "Privacy and devices", "Location permissions", "Guide user to location consent toggles.", SettingSupport::Guided, "ms-settings:privacy-location", None),
    ]
}

pub fn coverage_report(catalog: &[WindowsSettingEntry]) -> SettingsCoverageReport {
    let total = catalog.len();
    let count = |s: SettingSupport| catalog.iter().filter(|e| e.support == s).count();
    let direct = count(SettingSupport::Direct);
    let guided = count(SettingSupport::Guided);
    let admin = count(SettingSupport::AdminRequired);
    let managed = count(SettingSupport::ManagedByPolicy);
    let unavailable = count(SettingSupport::Unavailable);
    let pct = if total == 0 {
        0.0
    } else {
        ((direct as f32) / (total as f32)) * 1000.0
    }
    .round()
        / 10.0;
    SettingsCoverageReport {
        catalog_version: "2026.1".to_string(),
        total_entries: total,
        direct_count: direct,
        guided_count: guided,
        admin_required_count: admin,
        managed_count: managed,
        unavailable_count: unavailable,
        direct_ratio_pct: pct,
        target_pct: 80.0,
    }
}

/// Discovers installed Start Menu shortcuts on Windows plus saved user aliases.
pub fn discover_apps(aliases: &BTreeMap<String, String>) -> Vec<AppEntry> {
    let mut entries = Vec::new();
    for (alias, path) in aliases {
        entries.push(AppEntry {
            id: format!("alias:{alias}"),
            name: alias.clone(),
            path: path.clone(),
            source: "alias".to_string(),
        });
    }

    #[cfg(windows)]
    {
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Ok(program_data) = std::env::var("ProgramData") {
            dirs.push(Path::new(&program_data).join("Microsoft\\Windows\\Start Menu\\Programs"));
        }
        if let Ok(app_data) = std::env::var("APPDATA") {
            dirs.push(Path::new(&app_data).join("Microsoft\\Windows\\Start Menu\\Programs"));
        }
        for root in dirs {
            collect_lnk_recursive(&root, 0, &mut entries);
        }
    }

    entries.sort_by_cached_key(|entry| entry.name.to_lowercase());
    entries.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name) && a.path == b.path);
    entries
}

#[cfg(windows)]
fn collect_lnk_recursive(dir: &Path, depth: usize, out: &mut Vec<AppEntry>) {
    if depth > 4 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_lnk_recursive(&p, depth + 1, out);
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("lnk"))
            .unwrap_or(false)
        {
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                if !stem.to_lowercase().contains("uninstall") {
                    out.push(AppEntry {
                        id: format!("lnk:{}", p.to_string_lossy()),
                        name: stem.to_string(),
                        path: p.to_string_lossy().to_string(),
                        source: "shortcut".to_string(),
                    });
                }
            }
        }
    }
}

pub fn resolve_app_launch(query: &str, catalog: &[AppEntry]) -> AppLaunchResult {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return AppLaunchResult {
            status: "not_found".to_string(),
            message: "No application name supplied.".to_string(),
            matches: vec![],
        };
    }
    let exact: Vec<AppEntry> = catalog
        .iter()
        .filter(|a| a.name.to_lowercase() == q)
        .cloned()
        .collect();
    if exact.len() == 1 {
        return AppLaunchResult {
            status: "found".to_string(),
            message: format!("Matched {}", exact[0].name),
            matches: exact,
        };
    }
    if exact.len() > 1 {
        return AppLaunchResult {
            status: "chooser_required".to_string(),
            message: format!("Multiple entries matched '{query}'. Choose one."),
            matches: exact,
        };
    }
    // An executable name is still resolved against the trusted catalog, never launched as a path.
    if let Some(stem) = q.strip_suffix(".exe").or_else(|| q.strip_suffix(".lnk")) {
        let apps: Vec<_> = catalog
            .iter()
            .filter(|entry| {
                entry.name.to_lowercase() == stem
                    || entry
                        .path
                        .rsplit(['/', '\\'])
                        .next()
                        .is_some_and(|file| file.eq_ignore_ascii_case(&q))
            })
            .cloned()
            .collect();
        return match apps.len() {
            0 => AppLaunchResult {
                status: "not_found".into(),
                message: format!("No app matched '{query}'."),
                matches: apps,
            },
            1 => AppLaunchResult {
                status: "found".into(),
                message: format!("Matched {}", apps[0].name),
                matches: apps,
            },
            _ => AppLaunchResult {
                status: "chooser_required".into(),
                message: format!("Multiple entries matched '{query}'. Choose one."),
                matches: apps,
            },
        };
    }
    let partial: Vec<AppEntry> = catalog
        .iter()
        .filter(|a| a.name.to_lowercase().contains(&q))
        .take(10)
        .cloned()
        .collect();
    if partial.len() == 1 {
        return AppLaunchResult {
            status: "found".to_string(),
            message: format!("Matched {}", partial[0].name),
            matches: partial,
        };
    }
    if partial.len() > 1 {
        return AppLaunchResult {
            status: "chooser_required".to_string(),
            message: format!("{} apps matched '{query}'. Pick which one to open.", partial.len()),
            matches: partial,
        };
    }
    AppLaunchResult {
        status: "not_found".to_string(),
        message: format!("Could not find '{query}'. Add an alias or pick its executable path."),
        matches: vec![],
    }
}

pub fn open_path_or_uri(target: &str) -> Result<String, String> {
    #[cfg(windows)]
    {
        use std::process::Command;
        // Safe shell-free invocation via rundll32 url.dll,FileProtocolHandler for https/ms-settings/local file
        let status = Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", target])
            .spawn()
            .map_err(|e| format!("Failed to launch target: {e}"))?;
        let _ = status.id();
        Ok(format!("Requested Windows to open '{target}'."))
    }
    #[cfg(not(windows))]
    {
        Ok(format!("Dry-run open on non-Windows host: '{target}'"))
    }
}

pub fn execute_power_action(action: &str) -> Result<String, String> {
    match action {
        "lock" => {
            #[cfg(windows)]
            unsafe {
                let ok = windows_sys::Win32::System::Shutdown::LockWorkStation();
                if ok == 0 {
                    return Err("Windows LockWorkStation failed.".to_string());
                }
                Ok("Workstation locked.".to_string())
            }
            #[cfg(not(windows))]
            {
                Err("Power control requires Windows.".into())
            }
        }
        "sleep" => {
            #[cfg(windows)]
            unsafe {
                let ok = windows_sys::Win32::System::Power::SetSuspendState(0, 0, 0);
                if ok == 0 {
                    return Err("Windows SetSuspendState failed.".to_string());
                }
                Ok("Sleep requested.".to_string())
            }
            #[cfg(not(windows))]
            {
                Err("Power control requires Windows.".into())
            }
        }
        "restart" | "shutdown" => {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let flag = if action == "restart" { "/r" } else { "/s" };
                let system =
                    std::env::var_os("SystemRoot").ok_or("Windows directory unavailable.")?;
                // No forced termination of applications with unsaved documents.
                let result = std::process::Command::new(
                    PathBuf::from(system).join("System32").join("shutdown.exe"),
                )
                .args([flag, "/t", "0"])
                .creation_flags(0x08000000)
                .status()
                .map_err(|e| e.to_string())?;
                if !result.success() {
                    return Err(format!("Windows rejected {action} ({result})."));
                }
                Ok(format!("Windows accepted {action}."))
            }
            #[cfg(not(windows))]
            {
                Err("Power control requires Windows.".into())
            }
        }
        other => Err(format!("Unsupported power action: {other}")),
    }
}

fn shared_system() -> &'static Mutex<System> {
    static SYS: OnceLock<Mutex<System>> = OnceLock::new();
    SYS.get_or_init(|| {
        let mut sys = System::new_all();
        sys.refresh_cpu_usage();
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        sys.refresh_cpu_usage();
        Mutex::new(sys)
    })
}

// Widgets only need CPU and memory. Avoid enumerating disks, network interfaces
// and sensors for every meter update.
pub fn sample_load() -> (f32, f64, f64, f32) {
    let mut sys = shared_system().lock().unwrap_or_else(|e| e.into_inner());
    sys.refresh_cpu_usage();
    sys.refresh_memory();
    let cpu = sys.global_cpu_usage();
    let ram_total = sys.total_memory() as f64 / 1_073_741_824.0;
    let ram_used = sys.used_memory() as f64 / 1_073_741_824.0;
    let ram_pct = if ram_total > 0.0 {
        ((ram_used / ram_total) * 100.0) as f32
    } else {
        0.0
    };
    (cpu, ram_used, ram_total, ram_pct)
}

pub fn sample_system_status() -> SystemStatusSnapshot {
    let (cpu, ram_used, ram_total, ram_pct) = sample_load();
    let disks = Disks::new_with_refreshed_list();
    let mut disk_total = 0.0f64;
    let mut disk_avail = 0.0f64;
    for d in disks.list() {
        disk_total += d.total_space() as f64 / 1_073_741_824.0;
        disk_avail += d.available_space() as f64 / 1_073_741_824.0;
    }

    let networks = Networks::new_with_refreshed_list();
    let active_interfaces: Vec<String> = networks
        .list()
        .keys()
        .take(12)
        .cloned()
        .collect();

    let (battery_pct, battery_charging, battery_note) = read_battery();

    let temp_c = {
        let components = Components::new_with_refreshed_list();
        components
            .iter()
            .filter_map(|c| c.temperature())
            .filter(|t| t.is_finite() && *t > 0.0 && *t < 130.0)
            .reduce(f32::max)
            .map(|t| (t * 10.0).round() / 10.0)
    };

    SystemStatusSnapshot {
        sampled_at: Utc::now().to_rfc3339(),
        cpu_usage_pct: (cpu * 10.0).round() / 10.0,
        ram_used_gb: (ram_used * 100.0).round() / 100.0,
        ram_total_gb: (ram_total * 100.0).round() / 100.0,
        ram_usage_pct: (ram_pct * 10.0).round() / 10.0,
        disk_used_gb: ((disk_total - disk_avail).max(0.0) * 10.0).round() / 10.0,
        disk_total_gb: (disk_total * 10.0).round() / 10.0,
        battery_pct,
        battery_charging,
        battery_note,
        temp_c,
        active_interfaces,
        os_name: System::long_os_version().unwrap_or_else(|| std::env::consts::OS.to_string()),
    }
}

pub fn list_top_processes(limit: usize) -> Vec<serde_json::Value> {
    let mut sys = System::new_all();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let mut list: Vec<_> = sys
        .processes()
        .values()
        .map(|p| {
            (
                p.memory(),
                serde_json::json!({
                    "pid": p.pid().as_u32(),
                    "name": p.name().to_string_lossy(),
                    "memoryMb": ((p.memory() as f64 / 1_048_576.0) * 10.0).round() / 10.0,
                    "cpuPct": (p.cpu_usage() * 10.0).round() / 10.0,
                }),
            )
        })
        .collect();
    list.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    list.into_iter().take(limit.clamp(1, 50)).map(|(_, v)| v).collect()
}

pub fn list_network_summary() -> serde_json::Value {
    let networks = Networks::new_with_refreshed_list();
    let interfaces: Vec<_> = networks
        .list()
        .iter()
        .map(|(name, data)| {
            serde_json::json!({
                "name": name,
                "receivedBytes": data.total_received(),
                "transmittedBytes": data.total_transmitted(),
            })
        })
        .collect();
    serde_json::json!({
        "host": System::host_name().unwrap_or_else(|| "unknown".into()),
        "onlineInterfaces": interfaces.len(),
        "interfaces": interfaces,
    })
}

pub fn media_control_action(action: &str, _value: Option<u8>) -> Result<String, String> {
    match action {
        "volume_up" | "volume_down" | "mute" | "play_pause" | "next" | "previous" => {
            #[cfg(windows)]
            {
                let vk: u16 = match action {
                    "volume_up" => 0xAF,   // VK_VOLUME_UP
                    "volume_down" => 0xAE, // VK_VOLUME_DOWN
                    "mute" => 0xAD,        // VK_VOLUME_MUTE
                    "play_pause" => 0xB3,  // VK_MEDIA_PLAY_PAUSE
                    "next" => 0xB0,        // VK_MEDIA_NEXT_TRACK
                    "previous" => 0xB1,    // VK_MEDIA_PREV_TRACK
                    _ => return Err("Unknown media action".into()),
                };
                unsafe {
                    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
                        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
                    };
                    let inputs = [
                        INPUT {
                            r#type: INPUT_KEYBOARD,
                            Anonymous: INPUT_0 {
                                ki: KEYBDINPUT {
                                    wVk: vk,
                                    wScan: 0,
                                    dwFlags: 0,
                                    time: 0,
                                    dwExtraInfo: 0,
                                },
                            },
                        },
                        INPUT {
                            r#type: INPUT_KEYBOARD,
                            Anonymous: INPUT_0 {
                                ki: KEYBDINPUT {
                                    wVk: vk,
                                    wScan: 0,
                                    dwFlags: KEYEVENTF_KEYUP,
                                    time: 0,
                                    dwExtraInfo: 0,
                                },
                            },
                        },
                    ];
                    let sent = SendInput(2, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
                    if sent != 2 {
                        return Err("SendInput did not dispatch both media key events.".into());
                    }
                }
                Ok(format!("Media key sent: {action}"))
            }
            #[cfg(not(windows))]
            {
                Ok(format!("Simulated media control: {action}"))
            }
        }
        other => Err(format!("Unsupported media action: {other}")),
    }
}

#[cfg(windows)]
fn read_battery() -> (Option<u8>, Option<bool>, String) {
    unsafe {
        use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut status: SYSTEM_POWER_STATUS = std::mem::zeroed();
        if GetSystemPowerStatus(&mut status) == 0 {
            return (None, None, "Battery sensor unavailable.".into());
        }
        if status.BatteryLifePercent == 255 {
            return (None, None, "No battery present (desktop AC power).".into());
        }
        let charging = status.ACLineStatus == 1;
        (Some(status.BatteryLifePercent), Some(charging), "OK".into())
    }
}

#[cfg(not(windows))]
fn read_battery() -> (Option<u8>, Option<bool>, String) {
    (None, None, "Battery sensor unavailable on this platform.".into())
}

#[cfg(windows)]
unsafe fn process_name_for_hwnd(hwnd: windows_sys::Win32::Foundation::HWND) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == 0 {
        return None;
    }
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if handle.is_null() {
        return None;
    }
    let mut buf = [0u16; 1024];
    let mut size = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
    CloseHandle(handle);
    if ok == 0 || size == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..size as usize]);
    let file = Path::new(&full)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or(full);
    Some(file)
}

pub fn get_active_window_summary() -> (Option<String>, Option<String>) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW};
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return (None, None);
        }
        let mut buf = [0u16; 512];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        let title = if len > 0 {
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        } else {
            None
        };
        let proc_name = process_name_for_hwnd(hwnd);
        (title, proc_name)
    }
    #[cfg(not(windows))]
    {
        (None, None)
    }
}

pub fn get_screen_metrics() -> ScreenMetrics {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetCursorPos, GetSystemMetrics, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN,
            SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
        };
        let mut pt = POINT { x: 0, y: 0 };
        let _ = GetCursorPos(&mut pt);
        let primary_w = GetSystemMetrics(SM_CXSCREEN).max(1);
        let primary_h = GetSystemMetrics(SM_CYSCREEN).max(1);
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(primary_w);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(primary_h);
        ScreenMetrics {
            virtual_x: vx,
            virtual_y: vy,
            virtual_width: vw,
            virtual_height: vh,
            primary_width: primary_w,
            primary_height: primary_h,
            cursor_x: pt.x,
            cursor_y: pt.y,
        }
    }
    #[cfg(not(windows))]
    {
        ScreenMetrics {
            virtual_x: 0,
            virtual_y: 0,
            virtual_width: 1920,
            virtual_height: 1080,
            primary_width: 1920,
            primary_height: 1080,
            cursor_x: 0,
            cursor_y: 0,
        }
    }
}

pub fn list_open_windows() -> Vec<WindowInfo> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GetForegroundWindow, GetWindowRect, GetWindowTextW, IsWindowVisible,
        };

        struct Ctx {
            fg: HWND,
            out: Vec<WindowInfo>,
        }

        unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let ctx = &mut *(lparam as *mut Ctx);
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut buf = [0u16; 512];
            let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if len <= 0 {
                return 1;
            }
            let title = String::from_utf16_lossy(&buf[..len as usize]);
            if title.trim().is_empty() {
                return 1;
            }
            let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return 1;
            }
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            if w < 60 || h < 30 {
                return 1;
            }
            let proc_name = process_name_for_hwnd(hwnd).unwrap_or_default();
            // Hide Sage's own floating chrome windows from CUA target lists.
            if matches!(
                title.as_str(),
                "Sage Guide" | "Sage AI" | "Sage Dictation" | "Sage Translate" | "Sage Alert"
            ) {
                return 1;
            }
            ctx.out.push(WindowInfo {
                hwnd: hwnd as isize,
                title,
                process_name: proc_name,
                x: rect.left,
                y: rect.top,
                width: w,
                height: h,
                is_foreground: hwnd == ctx.fg,
            });
            1
        }

        let mut ctx = Ctx {
            fg: GetForegroundWindow(),
            out: Vec::new(),
        };
        EnumWindows(Some(cb), (&mut ctx as *mut Ctx) as LPARAM);
        ctx.out.truncate(80);
        ctx.out
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

fn resolve_window(
    windows: Vec<WindowInfo>,
    query: &str,
    hwnd: Option<isize>,
) -> Result<WindowInfo, String> {
    let q = query.trim().to_lowercase();
    let mut best = None;
    let mut rank = 0;
    let mut tied = false;
    for w in windows {
        let title = w.title.to_lowercase();
        let process = w.process_name.to_lowercase();
        let score = if let Some(h) = hwnd {
            if h != w.hwnd {
                continue;
            }
            4
        } else if q.is_empty() {
            break;
        } else if title.trim() == q {
            3
        } else if process == q || process.strip_suffix(".exe") == Some(q.as_str()) {
            2
        } else if title.contains(&q) || process.contains(&q) {
            1
        } else {
            continue;
        };
        if score > rank {
            rank = score;
            best = Some(w);
            tied = false;
        } else if score == rank {
            tied = true;
        }
    }
    if tied {
        return Err("More than one window matches. Use a unique window title.".into());
    }
    best.ok_or_else(|| format!("No visible window matched '{query}'."))
}

pub fn focus_window_by_query(query: &str, hwnd_opt: Option<isize>) -> Result<WindowInfo, String> {
    focus_window_scoped(query, hwnd_opt, None)
}

pub fn focus_window_scoped(
    query: &str,
    hwnd_opt: Option<isize>,
    allowed: Option<&str>,
) -> Result<WindowInfo, String> {
    let win = resolve_window(list_open_windows(), query, hwnd_opt)?;
    if allowed.is_some_and(|p| p.is_empty() || !p.eq_ignore_ascii_case(&win.process_name)) {
        return Err("That window is outside the current app lock.".into());
    }

    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsIconic,
            SetForegroundWindow, ShowWindow, SW_RESTORE,
        };
        unsafe {
            let hwnd = win.hwnd as HWND;
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            let fg = GetForegroundWindow();
            let fg_tid = if !fg.is_null() {
                GetWindowThreadProcessId(fg, std::ptr::null_mut())
            } else {
                0
            };
            let target_tid = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
            let my_tid = GetCurrentThreadId();
            let attach_fg =
                fg_tid != 0 && fg_tid != my_tid && AttachThreadInput(my_tid, fg_tid, 1) != 0;
            let attach_target = target_tid != 0
                && target_tid != my_tid
                && target_tid != fg_tid
                && AttachThreadInput(my_tid, target_tid, 1) != 0;
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            if attach_target {
                AttachThreadInput(my_tid, target_tid, 0);
            }
            if attach_fg {
                AttachThreadInput(my_tid, fg_tid, 0);
            }
            if GetForegroundWindow() != hwnd {
                return Err(format!(
                    "Windows refused focus switch to '{}' ({}). Click the window once or check permissions.",
                    win.title, win.process_name
                ));
            }
        }
        Ok(WindowInfo {
            is_foreground: true,
            ..win
        })
    }

    #[cfg(not(windows))]
    {
        let _ = win;
        Err("Window focusing is only supported on Windows.".to_string())
    }
}

/// Reject input on another window (including a popup covering the original point).
pub fn window_at(x: i32, y: i32) -> isize {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::{
            Foundation::POINT,
            UI::WindowsAndMessaging::{GetAncestor, WindowFromPoint, GA_ROOT},
        };
        GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) as isize
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y);
        0
    }
}

/// Capture identity, never control text. Do not switch back to an old window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DictationTarget {
    window: isize,
    process: u32,
    thread: u32,
    focus: isize,
    caret: isize,
}

#[cfg(windows)]
pub fn dictation_target() -> Option<DictationTarget> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let window = GetForegroundWindow();
        let mut process = 0;
        let thread = GetWindowThreadProcessId(window, &mut process);
        if thread == 0 || process == std::process::id() {
            return None;
        }
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of_val(&info) as u32;
        if GetGUIThreadInfo(thread, &mut info) == 0 || info.hwndFocus.is_null() {
            return None;
        }
        let mut name = [0u16; 128];
        let len = GetClassNameW(info.hwndFocus, name.as_mut_ptr(), 128);
        let class = String::from_utf16_lossy(&name[..len.max(0) as usize]).to_ascii_lowercase();
        if class.contains("password")
            || (class.contains("edit") && GetWindowLongW(info.hwndFocus, GWL_STYLE) & 0x20 != 0)
        {
            return None;
        }
        Some(DictationTarget {
            window: window as isize,
            process,
            thread,
            focus: info.hwndFocus as isize,
            caret: info.hwndCaret as isize,
        })
    }
}
#[cfg(not(windows))]
pub fn dictation_target() -> Option<DictationTarget> {
    None
}

/// Sends an unassigned virtual key (0xE8, standard AutoHotkey menu mask key) so releasing Alt
/// after a global `Ctrl+Alt+*` shortcut never focuses a browser's or app's menu bar.
pub fn mask_alt_menu_key() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        };
        const VK_MENU_MASK: u16 = 0xE8;
        let events = [
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_MENU_MASK,
                        wScan: 0,
                        dwFlags: 0,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_MENU_MASK,
                        wScan: 0,
                        dwFlags: KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            },
        ];
        let _ = SendInput(2, events.as_ptr(), std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn any_modifier_held() -> bool {
    #[cfg(windows)]
    {
        // Generic + left/right modifier virtual keys.
        [0x10, 0x11, 0x12, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0x5B, 0x5C]
            .into_iter()
            .any(|key| unsafe {
                windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(key) < 0
            })
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Polls until all physical modifier keys (Ctrl, Alt, Shift, Win) are released, up to `max_ms`.
pub fn wait_for_modifiers_released(max_ms: u64) -> bool {
    #[cfg(windows)]
    {
        let start = std::time::Instant::now();
        let limit = std::time::Duration::from_millis(max_ms);
        while any_modifier_held() {
            if start.elapsed() >= limit {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // Small settle window so target app finishes processing modifier key-ups.
        std::thread::sleep(std::time::Duration::from_millis(25));
        true
    }
    #[cfg(not(windows))]
    {
        let _ = max_ms;
        true
    }
}

/// Returns true if the target window thread currently has a menu bar or popup menu active.
pub fn target_in_menu_mode(target: DictationTarget) -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetGUIThreadInfo, GUITHREADINFO};
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of_val(&info) as u32;
        if GetGUIThreadInfo(target.thread, &mut info) == 0 {
            return false;
        }
        // GUI_INMENUMODE (0x04) | GUI_POPUPMENUMODE (0x10) | GUI_SYSTEMMENUMODE (0x08)
        (info.flags & 0x1C) != 0
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        false
    }
}

pub fn can_insert(target: DictationTarget) -> bool {
    if any_modifier_held() {
        return false;
    }
    dictation_target() == Some(target)
}

/// Marks a floating bar or overlay window as `WS_EX_NOACTIVATE` on Windows so showing or
/// interacting with it never steals focus from the active browser/editor text box.
pub fn set_window_noactivate(hwnd: isize) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE,
        };
        let handle = hwnd as HWND;
        let style = GetWindowLongPtrW(handle, GWL_EXSTYLE);
        let next = style | (WS_EX_NOACTIVATE as isize);
        if next != style {
            SetWindowLongPtrW(handle, GWL_EXSTYLE, next);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
    }
}

pub fn active_window() -> Option<WindowInfo> {
    list_open_windows()
        .into_iter()
        .find(|window| window.is_foreground)
}

pub fn clipboard_sequence_number() -> u32 {
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber()
    }
    #[cfg(not(windows))]
    {
        0
    }
}

#[cfg(any(windows, test))]
fn sanitize_screenshot_stem(raw: Option<&str>) -> String {
    let fallback = format!("screenshot_{}", chrono::Local::now().format("%Y%m%d_%H%M%S"));
    let Some(name) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return fallback;
    };
    let stem = std::path::Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let cleaned: String = stem
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(64)
        .collect();
    if cleaned.is_empty() {
        fallback
    } else {
        cleaned
    }
}

#[cfg(windows)]
fn capture_region_bgra(x: i32, y: i32, w: i32, h: i32) -> Result<(u32, u32, Vec<u8>), String> {
    capture_scaled(x,y,w,h,w,h)
}

#[cfg(windows)]
fn capture_scaled(x:i32,y:i32,src_w:i32,src_h:i32,w:i32,h:i32)->Result<(u32,u32,Vec<u8>),String>{
    use std::ptr::null_mut;
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        SRCCOPY,
    };

    let w = w.max(1);
    let h = h.max(1);
    unsafe {
        let screen_dc = GetDC(null_mut());
        if screen_dc.is_null() {
            return Err("Could not acquire screen device context.".into());
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_null() {
            ReleaseDC(null_mut(), screen_dc);
            return Err("Could not create memory device context.".into());
        }
        let bmp = CreateCompatibleBitmap(screen_dc, w, h);
        if bmp.is_null() {
            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);
            return Err("Could not create screenshot bitmap.".into());
        }
        let old = SelectObject(mem_dc, bmp);
        let ok=if w==src_w && h==src_h {
            BitBlt(mem_dc, 0, 0, w, h, screen_dc, x, y, SRCCOPY)
        } else {
            windows_sys::Win32::Graphics::Gdi::StretchBlt(mem_dc,0,0,w,h,screen_dc,x,y,src_w,src_h,SRCCOPY)
        };
        SelectObject(mem_dc,old);
        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h; // Top-down rows.
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let copied = if ok != 0 {
            GetDIBits(
                mem_dc,
                bmp,
                0,
                h as u32,
                buf.as_mut_ptr() as *mut _,
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };
        DeleteObject(bmp);
        DeleteDC(mem_dc);
        ReleaseDC(null_mut(), screen_dc);
        if ok == 0 || copied == 0 {
            return Err("Windows screen capture failed (display may be locked).".into());
        }
        Ok((w as u32, h as u32, buf))
    }
}

#[cfg(any(windows, test))]
fn downscale_bgra_to_rgb(bgra: &[u8], src_w: u32, src_h: u32, max_width: u32) -> (u32, u32, Vec<u8>) {
    let sw = src_w.max(1);
    let sh = src_h.max(1);
    let (dst_w, dst_h) = if max_width > 0 && sw > max_width {
        let dh = ((sh as f64) * (max_width as f64 / sw as f64)).round().max(1.0) as u32;
        (max_width, dh)
    } else {
        (sw, sh)
    };
    let mut rgb = Vec::with_capacity((dst_w as usize) * (dst_h as usize) * 3);
    if dst_w == sw && dst_h == sh {
        #[allow(clippy::chunks_exact_to_as_chunks)]
        for px in bgra.chunks_exact(4) {
            rgb.push(px[2]);
            rgb.push(px[1]);
            rgb.push(px[0]);
        }
        return (dst_w, dst_h, rgb);
    }
    for dy in 0..dst_h {
        let sy = ((dy as u64 * sh as u64) / dst_h as u64).min(sh as u64 - 1) as usize;
        for dx in 0..dst_w {
            let sx = ((dx as u64 * sw as u64) / dst_w as u64).min(sw as u64 - 1) as usize;
            let idx = (sy * sw as usize + sx) * 4;
            rgb.push(bgra[idx + 2]);
            rgb.push(bgra[idx + 1]);
            rgb.push(bgra[idx]);
        }
    }
    (dst_w, dst_h, rgb)
}

/// A local thumbnail signature only. No JPEG allocation or upload on idle polls.
pub fn preview_signature(area:[i32;4])->Result<u64,String>{
    #[cfg(windows)] {
        use std::hash::{DefaultHasher,Hasher};
        let [x,y,w,h]=area;
        let (_,_,pixels)=capture_scaled(x,y,w,h,256,144)?;
        let mut hash=DefaultHasher::new();
        hash.write(&pixels);
        Ok(hash.finish())
    }
    #[cfg(not(windows))] {let _=area;Err("Windows only".into())}
}

pub fn screen_area(all:bool)->[i32;4] {
    let m=get_screen_metrics();
    if all {[m.virtual_x,m.virtual_y,m.virtual_width,m.virtual_height]}
    else {[0,0,m.primary_width,m.primary_height]}
}

/// Downsample and encode one bounded source rectangle. The area is retained for input mapping.
pub fn capture_area(area:[i32;4],max_width:u32,quality:u8)->Result<(Vec<u8>,u32,u32),String>{
    #[cfg(windows)] {
        let [x,y,w,h]=area;
        if w<=0 || h<=0 || i64::from(w)*i64::from(h)>64_000_000 {return Err("Invalid or oversized screen area.".into())}
        let (sw,sh,bgra)=capture_region_bgra(x,y,w,h)?;
        let (dw,dh,rgb)=downscale_bgra_to_rgb(&bgra,sw,sh,max_width);
        let mut out=Vec::with_capacity(64*1024);
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out,quality.clamp(30,95))
            .encode(&rgb,dw,dh,image::ExtendedColorType::Rgb8).map_err(|e|e.to_string())?;
        Ok((out,dw,dh))
    }
    #[cfg(not(windows))] {let _=(area,max_width,quality); Err("Windows only".into())}
}

pub fn capture_primary_screen_png(
    out_dir: &std::path::Path,
    filename: Option<&str>,
) -> Result<serde_json::Value, String> {
    #[cfg(windows)]
    {
        use std::fs::{self, File};
        use std::io::BufWriter;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN,
        };

        fs::create_dir_all(out_dir).map_err(|e| format!("Could not create screenshot folder: {e}"))?;
        let out_path = out_dir.join(format!("{}.png", sanitize_screenshot_stem(filename)));

        let (w, h) = unsafe {
            (
                GetSystemMetrics(SM_CXSCREEN).max(1),
                GetSystemMetrics(SM_CYSCREEN).max(1),
            )
        };
        let (width, height, mut pixels) = capture_region_bgra(0, 0, w, h)?;
        for i in (0..pixels.len()).step_by(4) {
            pixels.swap(i, i + 2); // BGRA -> RGBA
            pixels[i + 3] = 255;
        }
        let file = File::create(&out_path).map_err(|e| format!("Could not write PNG: {e}"))?;
        let mut encoder = png::Encoder::new(BufWriter::new(file), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG header error: {e}"))?;
        writer
            .write_image_data(&pixels)
            .map_err(|e| format!("PNG write error: {e}"))?;
        Ok(serde_json::json!({
            "path": out_path.to_string_lossy(),
            "width": width,
            "height": height,
        }))
    }
    #[cfg(not(windows))]
    {
        let _ = (out_dir, filename);
        Err("Screen capture to PNG requires Windows.".into())
    }
}

#[cfg(windows)]
fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Sends a native Windows toast notification using safe XML escaping.
#[cfg(windows)]
pub fn notify_message(title: &str, body: &str) -> windows::core::Result<()> {
    use windows::{
        core::HSTRING,
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{ToastNotification, ToastNotificationManager},
    };
    let safe_title = xml_escape(title);
    let safe_body = xml_escape(body);
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>{safe_title}</text><text>{safe_body}</text></binding></visual><audio silent="true"/></toast>"#
    )))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from("dev.sage.desktop"))?
        .Show(&ToastNotification::CreateToastNotification(&doc)?)
}

#[cfg(not(windows))]
pub fn notify_message(_title: &str, _body: &str) -> Result<(), String> {
    Ok(())
}

/// Use a fixed message so the toast cannot leak task content or credentials.
#[cfg(windows)]
pub fn notify_hermes(completed: bool) -> windows::core::Result<()> {
    let text = if completed {
        "Hermes finished a task."
    } else {
        "A Hermes task ended. Check Tasks for details."
    };
    notify_message("Sage", text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_prefers_an_exact_title_and_never_guesses_between_windows() {
        let w = |hwnd, title: &str| WindowInfo {
            hwnd,
            title: title.to_string(),
            process_name: "chrome.exe".into(),
            x: 0,
            y: 0,
            width: 800,
            height: 600,
            is_foreground: false,
        };
        let windows = vec![w(1, "Budget archive"), w(2, "Budget")];
        assert!(resolve_window(windows.clone(), "Chrome", None).is_err());
        assert!(resolve_window(windows.clone(), "bud", None).is_err());
        assert_eq!(
            resolve_window(windows.clone(), "budget", None)
                .unwrap()
                .hwnd,
            2
        );
        assert_eq!(
            resolve_window(windows.clone(), "", Some(1)).unwrap().hwnd,
            1
        );
        assert!(resolve_window(windows, "Budget", Some(3)).is_err());
    }

    #[test]
    fn duplicate_apps_require_chooser() {
        let apps = vec![
            AppEntry {
                id: "1".into(),
                name: "Notes".into(),
                path: "C:\\a\\Notes.lnk".into(),
                source: "shortcut".into(),
            },
            AppEntry {
                id: "2".into(),
                name: "Notes".into(),
                path: "C:\\b\\Notes.lnk".into(),
                source: "shortcut".into(),
            },
        ];
        assert_eq!(
            resolve_app_launch("notes.exe", &apps).status,
            "chooser_required"
        );
        assert_eq!(resolve_app_launch("NOTES.EXE", &apps[..1]).status, "found");
        assert_eq!(resolve_app_launch("note.exe", &apps).status, "not_found");
        let res = resolve_app_launch("notes", &apps);
        assert_eq!(res.status, "chooser_required");
        assert_eq!(res.matches.len(), 2);
    }

    #[test]
    fn settings_catalog_reports_honest_counts() {
        let cat = build_settings_catalog();
        let rep = coverage_report(&cat);
        assert_eq!(rep.total_entries, cat.len());
        assert_eq!(
            rep.direct_count + rep.guided_count + rep.admin_required_count + rep.managed_count + rep.unavailable_count,
            rep.total_entries
        );
    }

    #[test]
    fn screenshot_name_sanitizes_traversal_and_symbols() {
        assert_eq!(sanitize_screenshot_stem(Some("../evil:name!.png")), "evilname");
        assert!(sanitize_screenshot_stem(None).starts_with("screenshot_"));
        assert!(sanitize_screenshot_stem(Some("   ")).starts_with("screenshot_"));
    }

    #[test]
    fn downscale_converts_bgra_to_rgb_and_preserves_aspect() {
        let mut bgra = Vec::with_capacity(4 * 2 * 4);
        for _ in 0..8 {
            bgra.extend_from_slice(&[10, 20, 30, 255]); // B, G, R, A
        }
        let (w, h, rgb) = downscale_bgra_to_rgb(&bgra, 4, 2, 2);
        assert_eq!((w, h), (2, 1));
        assert_eq!(rgb.len(), 6);
        assert_eq!(&rgb[0..3], &[30, 20, 10]); // R, G, B
    }
}
