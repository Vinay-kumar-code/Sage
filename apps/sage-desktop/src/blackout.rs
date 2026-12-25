use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Coordinates native per-monitor opaque `#000000` topmost blackout windows for strict
/// 20-20-20 eye breaks, independent of the WebView UI, network, or model.
pub struct BlackoutCoordinator {
    active_flag: Option<Arc<AtomicBool>>,
}

impl Default for BlackoutCoordinator {
    fn default() -> Self {
        Self { active_flag: None }
    }
}

impl BlackoutCoordinator {
    pub fn is_active(&self) -> bool {
        self.active_flag.is_some()
    }

    /// Launches native blackout windows across every attached monitor.
    /// Includes an independent bounded watchdog ceiling (`break_secs + 15s`) so a stalled
    /// coordinator can never trap the user indefinitely.
    pub fn engage(&mut self, break_secs: u64) -> bool {
        if self.active_flag.is_some() {
            return true;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.active_flag = Some(Arc::clone(&stop));
        let max_duration = Duration::from_secs(break_secs.saturating_add(15).max(30));

        #[cfg(windows)]
        {
            let flag = Arc::clone(&stop);
            std::thread::Builder::new()
                .name("sage-blackout".to_string())
                .spawn(move || {
                    win32_blackout_loop(flag, max_duration);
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
fn win32_blackout_loop(stop_flag: Arc<AtomicBool>, max_duration: Duration) {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateSolidBrush, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW,
        RegisterClassW, SetForegroundWindow, SetWindowPos, ShowCursor, TranslateMessage,
        HWND_TOPMOST, MSG, PM_REMOVE, SWP_SHOWWINDOW, WM_CLOSE, WM_KEYDOWN, WNDCLASSW,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
    };

    unsafe extern "system" fn blackout_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            // Strict mode: ignore ordinary close requests and key presses (including Escape).
            WM_CLOSE | WM_KEYDOWN => 0,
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

    unsafe {
        let hinst = GetModuleHandleW(null());
        let class_name: Vec<u16> = "SageStrictBlackoutClass\0".encode_utf16().collect();
        let black_brush = CreateSolidBrush(0x0000_0000);

        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(blackout_wnd_proc);
        wc.hInstance = hinst;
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

        // Hide cursor during uninterrupted strict blackout.
        ShowCursor(0);
        let started = Instant::now();
        let mut msg: MSG = std::mem::zeroed();

        while !stop_flag.load(Ordering::SeqCst) && started.elapsed() < max_duration {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            for &hwnd in &hwnds {
                SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0040);
            }
            std::thread::sleep(Duration::from_millis(80));
        }

        ShowCursor(1);
        for hwnd in hwnds {
            DestroyWindow(hwnd);
        }
    }
}
