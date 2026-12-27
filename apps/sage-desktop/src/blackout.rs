use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
#[cfg(windows)]
use std::time::Instant;

#[cfg(windows)]
static MEDIA_PASSTHROUGH: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlackoutOptions {
    pub break_secs: u64,
    pub blank_screen: bool,
    pub strict_mode: bool,
    pub allow_media_pause: bool,
}

impl Default for BlackoutOptions {
    fn default() -> Self {
        Self {
            break_secs: 20,
            blank_screen: true,
            strict_mode: true,
            allow_media_pause: true,
        }
    }
}

#[allow(dead_code)]
fn is_media_vk(vk: usize) -> bool {
    matches!(vk, 0xAD..=0xB3)
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MediaButtons {
    play_pause: (i32, i32, i32, i32),
    mute: (i32, i32, i32, i32),
}

#[allow(dead_code)]
fn media_buttons(client_w: i32, client_h: i32) -> MediaButtons {
    let btn_h = 34;
    let pp_w = 136;
    let mute_w = 82;
    let gap = 10;
    let total_w = pp_w + gap + mute_w;
    let start_x = ((client_w - total_w) / 2).max(12);
    let top = (client_h - btn_h - 32).max(12);
    MediaButtons {
        play_pause: (start_x, top, start_x + pp_w, top + btn_h),
        mute: (start_x + pp_w + gap, top, start_x + total_w, top + btn_h),
    }
}

#[allow(dead_code)]
fn hit_media_button(client_w: i32, client_h: i32, x: i32, y: i32) -> Option<&'static str> {
    let b = media_buttons(client_w, client_h);
    let inside = |(l, t, r, bot): (i32, i32, i32, i32)| x >= l && x <= r && y >= t && y <= bot;
    if inside(b.play_pause) {
        Some("play_pause")
    } else if inside(b.mute) {
        Some("mute")
    } else {
        None
    }
}

/// Coordinates native per-monitor opaque `#000000` topmost blackout windows for
/// 20-20-20 eye breaks, independent of the WebView UI, network, or model.
#[derive(Default)]
pub struct BlackoutCoordinator {
    active_flag: Option<Arc<AtomicBool>>,
    skip: Arc<AtomicBool>,
    coverage_failed: Arc<AtomicBool>,
}

impl BlackoutCoordinator {
    pub fn skip_requested(&self) -> bool {
        self.skip.swap(false, Ordering::SeqCst)
    }

    pub fn coverage_failed(&self) -> bool {
        self.coverage_failed.swap(false, Ordering::SeqCst)
    }

    /// Launches native blackout windows across every attached monitor.
    /// Includes an independent bounded watchdog ceiling (`break_secs + 15s`) so a stalled
    /// coordinator can never trap the user indefinitely.
    pub fn engage(&mut self, opts: BlackoutOptions) -> bool {
        if self.active_flag.is_some() {
            return true;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.active_flag = Some(Arc::clone(&stop));
        self.skip = Arc::default();
        self.coverage_failed = Arc::default();
        let max_duration = Duration::from_secs(opts.break_secs.saturating_add(15).max(30));

        #[cfg(windows)]
        {
            let flag = Arc::clone(&stop);
            let skip = Arc::clone(&self.skip);
            let coverage_failed = Arc::clone(&self.coverage_failed);
            std::thread::Builder::new()
                .name("sage-blackout".to_string())
                .spawn(move || {
                    win32_blackout_loop(flag, max_duration, opts, skip, coverage_failed);
                })
                .is_ok()
        }

        #[cfg(not(windows))]
        {
            let _ = max_duration;
            true
        }
    }

    pub fn release(&mut self) {
        if let Some(flag) = self.active_flag.take() {
            flag.store(true, Ordering::SeqCst);
        }
    }
}

impl Drop for BlackoutCoordinator {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(windows)]
fn win32_blackout_loop(
    stop_flag: Arc<AtomicBool>,
    max_duration: Duration,
    opts: BlackoutOptions,
    skip: Arc<AtomicBool>,
    coverage_failed: Arc<AtomicBool>,
) {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, EnumDisplayMonitors,
        FillRect, GetDC, GetMonitorInfoW, GetStockObject, ReleaseDC, RoundRect, SelectObject,
        SetBkColor, SetBkMode, SetTextColor, BLACK_BRUSH, DT_CENTER, DT_SINGLELINE, DT_VCENTER,
        HDC, HMONITOR, MONITORINFO, PS_SOLID, TRANSPARENT,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
        LoadCursorW, PeekMessageW, RegisterClassW, SetForegroundWindow, SetWindowPos, ShowCursor,
        TranslateMessage, HWND_TOPMOST, IDC_ARROW, MSG, PM_REMOVE, SWP_SHOWWINDOW, WM_CLOSE,
        WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_SYSCOMMAND, WM_SYSKEYDOWN, WNDCLASSW,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
    };

    const WM_APPCOMMAND: u32 = 0x0319;
    const VK_ESCAPE: usize = 0x1B;
    const VK_SPACE: usize = 0x20;
    const SC_CLOSE_CMD: usize = 0xF060;

    unsafe extern "system" fn blackout_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            // Never close the blackout window from OS close requests or Alt+F4.
            WM_CLOSE => 0,
            WM_SYSCOMMAND if (wparam & 0xFFF0) == SC_CLOSE_CMD => 0,
            // Pass hardware media/volume keys through only when allowed in 20-20-20 settings.
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                if MEDIA_PASSTHROUGH.load(Ordering::SeqCst) && is_media_vk(wparam) {
                    DefWindowProcW(hwnd, msg, wparam, lparam)
                } else {
                    0
                }
            }
            WM_APPCOMMAND => {
                if MEDIA_PASSTHROUGH.load(Ordering::SeqCst) {
                    DefWindowProcW(hwnd, msg, wparam, lparam)
                } else {
                    0
                }
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe extern "system" fn enum_proc(
        hmon: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let out = &mut *(data as *mut Vec<RECT>);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut info) != 0 {
            out.push(info.rcMonitor);
        }
        1
    }

    MEDIA_PASSTHROUGH.store(opts.allow_media_pause, Ordering::SeqCst);

    unsafe {
        let hinst = GetModuleHandleW(null());
        let class_name: Vec<u16> = "SageStrictBlackoutClass\0".encode_utf16().collect();
        let black_brush = GetStockObject(BLACK_BRUSH);

        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(blackout_wnd_proc);
        wc.hInstance = hinst;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hbrBackground = black_brush;
        wc.lpszClassName = class_name.as_ptr();
        let _ = RegisterClassW(&wc);

        let mut monitors: Vec<RECT> = Vec::new();
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(enum_proc),
            (&mut monitors as *mut Vec<RECT>) as LPARAM,
        );

        let mut hwnds: Vec<HWND> = Vec::new();
        let title: Vec<u16> = "\0".encode_utf16().collect();
        for rect in &monitors {
            let w = (rect.right - rect.left).max(1);
            let h = (rect.bottom - rect.top).max(1);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP | WS_VISIBLE,
                rect.left,
                rect.top,
                w,
                h,
                null_mut(),
                null_mut(),
                hinst,
                null(),
            );
            if !hwnd.is_null() {
                SetWindowPos(hwnd, HWND_TOPMOST, rect.left, rect.top, w, h, SWP_SHOWWINDOW);
                let _ = SetForegroundWindow(hwnd);
                hwnds.push(hwnd);
            }
        }

        if hwnds.is_empty() || hwnds.len() != monitors.len() {
            coverage_failed.store(true, Ordering::SeqCst);
            MEDIA_PASSTHROUGH.store(false, Ordering::SeqCst);
            for hwnd in hwnds {
                DestroyWindow(hwnd);
            }
            return;
        }

        let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        let caption_font = CreateFontW(-24, 0, 0, 0, 500, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
        let btn_font = CreateFontW(-13, 0, 0, 0, 500, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
        let hint_font = CreateFontW(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
        let btn_brush = CreateSolidBrush(0x00181818);
        let btn_pen = CreatePen(PS_SOLID, 1, 0x00404040);
        let btn_active_pen = CreatePen(PS_SOLID, 1, 0x0094B958);
        let pp_label: Vec<u16> = "Pause / Play".encode_utf16().collect();
        let mute_label: Vec<u16> = "Mute".encode_utf16().collect();
        let media_hint: Vec<u16> = "Space or media keys pause video · break cannot be stopped"
            .encode_utf16()
            .collect();
        let media_hint_flex: Vec<u16> = "Space or media keys pause video · Esc to skip"
            .encode_utf16()
            .collect();

        // Hide cursor initially so pure blank mode stays calm and distraction-free.
        ShowCursor(0);
        let mut cursor_visible = false;
        let mut last_mouse_at: Option<Instant> = None;
        let mut last_feedback: Option<(&'static str, Instant)> = None;
        let mut last_draw_key: Option<(u64, bool, Option<&'static str>)> = None;
        let started = Instant::now();
        let mut msg: MSG = std::mem::zeroed();

        while !stop_flag.load(Ordering::SeqCst) && started.elapsed() < max_duration {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                let fresh_key = (msg.lParam & (1 << 30)) == 0;
                match msg.message {
                    WM_KEYDOWN if fresh_key && msg.wParam == VK_ESCAPE => {
                        if !opts.strict_mode {
                            skip.store(true, Ordering::SeqCst);
                        }
                    }
                    WM_KEYDOWN if fresh_key && opts.allow_media_pause && msg.wParam == VK_SPACE => {
                        let _ = sage_windows::media_control_action("play_pause", None);
                        last_feedback = Some(("play_pause", Instant::now()));
                    }
                    WM_MOUSEMOVE if opts.allow_media_pause => {
                        last_mouse_at = Some(Instant::now());
                    }
                    WM_LBUTTONDOWN if opts.allow_media_pause => {
                        let controls_now = !opts.blank_screen
                            || last_mouse_at
                                .is_some_and(|t| t.elapsed() < Duration::from_secs(4));
                        if controls_now {
                            let mut rect: RECT = std::mem::zeroed();
                            GetClientRect(msg.hwnd, &mut rect);
                            let x = (msg.lParam & 0xFFFF) as i16 as i32;
                            let y = ((msg.lParam >> 16) & 0xFFFF) as i16 as i32;
                            if let Some(action) =
                                hit_media_button(rect.right - rect.left, rect.bottom - rect.top, x, y)
                            {
                                last_mouse_at = Some(Instant::now());
                                let _ = sage_windows::media_control_action(action, None);
                                last_feedback = Some((action, Instant::now()));
                            }
                        }
                    }
                    _ => {}
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let controls_visible = opts.allow_media_pause
                && (!opts.blank_screen
                    || last_mouse_at.is_some_and(|t| t.elapsed() < Duration::from_secs(4)));
            if controls_visible != cursor_visible {
                ShowCursor(if controls_visible { 1 } else { 0 });
                cursor_visible = controls_visible;
            }

            let active_feedback = last_feedback.and_then(|(act, at)| {
                if at.elapsed() < Duration::from_millis(650) {
                    Some(act)
                } else {
                    None
                }
            });
            if active_feedback.is_none() {
                last_feedback = None;
            }

            let remaining = opts.break_secs.saturating_sub(started.elapsed().as_secs());
            let draw_key = (remaining, controls_visible, active_feedback);
            if last_draw_key != Some(draw_key) {
                let label: Vec<u16> = sage_overlay::rest_caption(remaining, opts.strict_mode)
                    .encode_utf16()
                    .collect();
                for &hwnd in &hwnds {
                    let dc = GetDC(hwnd);
                    if dc.is_null() {
                        continue;
                    }
                    let mut rect: RECT = std::mem::zeroed();
                    GetClientRect(hwnd, &mut rect);
                    FillRect(dc, &rect, black_brush);

                    if !opts.blank_screen {
                        let old_font = SelectObject(dc, caption_font);
                        SetBkColor(dc, 0);
                        SetTextColor(dc, 0x00C5EAC8);
                        DrawTextW(
                            dc,
                            label.as_ptr(),
                            label.len() as i32,
                            &mut rect,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );
                        SelectObject(dc, old_font);
                    }

                    if controls_visible {
                        let layout = media_buttons(rect.right - rect.left, rect.bottom - rect.top);
                        let old_brush = SelectObject(dc, btn_brush);
                        let old_font = SelectObject(dc, btn_font);
                        SetBkMode(dc, TRANSPARENT as i32);

                        let pp_pen = if active_feedback == Some("play_pause") {
                            btn_active_pen
                        } else {
                            btn_pen
                        };
                        let old_pen = SelectObject(dc, pp_pen);
                        let (l, t, r, b) = layout.play_pause;
                        RoundRect(dc, l, t, r, b, 16, 16);
                        let mut pp_rect = RECT {
                            left: l,
                            top: t,
                            right: r,
                            bottom: b,
                        };
                        SetTextColor(
                            dc,
                            if active_feedback == Some("play_pause") {
                                0x00D8F3E0
                            } else {
                                0x00A0A0A0
                            },
                        );
                        DrawTextW(
                            dc,
                            pp_label.as_ptr(),
                            pp_label.len() as i32,
                            &mut pp_rect,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );

                        let m_pen = if active_feedback == Some("mute") {
                            btn_active_pen
                        } else {
                            btn_pen
                        };
                        SelectObject(dc, m_pen);
                        let (ml, mt, mr, mb) = layout.mute;
                        RoundRect(dc, ml, mt, mr, mb, 16, 16);
                        let mut m_rect = RECT {
                            left: ml,
                            top: mt,
                            right: mr,
                            bottom: mb,
                        };
                        SetTextColor(
                            dc,
                            if active_feedback == Some("mute") {
                                0x00D8F3E0
                            } else {
                                0x00A0A0A0
                            },
                        );
                        DrawTextW(
                            dc,
                            mute_label.as_ptr(),
                            mute_label.len() as i32,
                            &mut m_rect,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );

                        if !opts.blank_screen {
                            SelectObject(dc, hint_font);
                            SetTextColor(dc, 0x00666666);
                            let mut h_rect = RECT {
                                left: 0,
                                top: b + 6,
                                right: rect.right,
                                bottom: (rect.bottom).max(b + 24),
                            };
                            let hint = if opts.strict_mode {
                                &media_hint
                            } else {
                                &media_hint_flex
                            };
                            DrawTextW(
                                dc,
                                hint.as_ptr(),
                                hint.len() as i32,
                                &mut h_rect,
                                DT_CENTER | DT_SINGLELINE,
                            );
                        }

                        SelectObject(dc, old_pen);
                        SelectObject(dc, old_font);
                        SelectObject(dc, old_brush);
                    }

                    ReleaseDC(hwnd, dc);
                }
                last_draw_key = Some(draw_key);
            }

            for &hwnd in &hwnds {
                SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0040);
            }
            std::thread::sleep(Duration::from_millis(80));
        }

        MEDIA_PASSTHROUGH.store(false, Ordering::SeqCst);
        DeleteObject(btn_active_pen);
        DeleteObject(btn_pen);
        DeleteObject(btn_brush);
        DeleteObject(hint_font);
        DeleteObject(btn_font);
        DeleteObject(caption_font);
        if !cursor_visible {
            ShowCursor(1);
        }
        for hwnd in hwnds {
            DestroyWindow(hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_vk_matches_volume_and_transport_keys_only() {
        assert!(is_media_vk(0xAD)); // VK_VOLUME_MUTE
        assert!(is_media_vk(0xAE)); // VK_VOLUME_DOWN
        assert!(is_media_vk(0xAF)); // VK_VOLUME_UP
        assert!(is_media_vk(0xB0)); // VK_MEDIA_NEXT_TRACK
        assert!(is_media_vk(0xB1)); // VK_MEDIA_PREV_TRACK
        assert!(is_media_vk(0xB2)); // VK_MEDIA_STOP
        assert!(is_media_vk(0xB3)); // VK_MEDIA_PLAY_PAUSE
        assert!(!is_media_vk(0x1B)); // VK_ESCAPE
        assert!(!is_media_vk(0x73)); // VK_F4
        assert!(!is_media_vk(0x20)); // VK_SPACE handled separately
    }

    #[test]
    fn media_button_hit_test_targets_bottom_center_pills() {
        let layout = media_buttons(1920, 1080);
        let pp_cx = (layout.play_pause.0 + layout.play_pause.2) / 2;
        let pp_cy = (layout.play_pause.1 + layout.play_pause.3) / 2;
        let m_cx = (layout.mute.0 + layout.mute.2) / 2;
        let m_cy = (layout.mute.1 + layout.mute.3) / 2;
        assert_eq!(hit_media_button(1920, 1080, pp_cx, pp_cy), Some("play_pause"));
        assert_eq!(hit_media_button(1920, 1080, m_cx, m_cy), Some("mute"));
        assert_eq!(hit_media_button(1920, 1080, 100, 100), None);
    }
}
