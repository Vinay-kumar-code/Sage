//! Temporary physical mouse and keyboard takeover. Only a cancellation bit crosses the hook boundary.
#[cfg(windows)]
mod platform {
    use std::sync::atomic::{AtomicU64, Ordering};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    static INPUT: AtomicU64 = AtomicU64::new(0);
    unsafe extern "system" fn mouse(code: i32, w: usize, l: isize) -> isize {
        if code >= 0 && l != 0 && (*(l as *const MSLLHOOKSTRUCT)).flags & LLMHF_INJECTED == 0 {
            INPUT.fetch_add(1, Ordering::Release);
        }
        CallNextHookEx(std::ptr::null_mut(), code, w, l)
    }
    // Only inspect the injection flag. Never read, record or forward a key value.
    unsafe extern "system" fn keyboard(code: i32, w: usize, l: isize) -> isize {
        if code >= 0
            && l != 0
            && matches!(w as u32, WM_KEYDOWN | WM_SYSKEYDOWN)
            && (*(l as *const KBDLLHOOKSTRUCT)).flags & LLKHF_INJECTED == 0
        {
            INPUT.fetch_add(1, Ordering::Release);
        }
        CallNextHookEx(std::ptr::null_mut(), code, w, l)
    }
    pub struct Watch {
        thread: u32,
        start: u64,
    }
    impl Watch {
        pub fn begin() -> Result<Self, String> {
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            std::thread::Builder::new()
                .name("sage-yield".into())
                .spawn(move || unsafe {
                    let mut msg = std::mem::zeroed();
                    PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
                    let hook = SetWindowsHookExW(
                        WH_MOUSE_LL,
                        Some(mouse),
                        windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(
                            std::ptr::null(),
                        ),
                        0,
                    );
                    if hook.is_null() {
                        return;
                    }
                    let keyboard_hook = SetWindowsHookExW(
                        WH_KEYBOARD_LL,
                        Some(keyboard),
                        windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(
                            std::ptr::null(),
                        ),
                        0,
                    );
                    if keyboard_hook.is_null() {
                        UnhookWindowsHookEx(hook);
                        return;
                    }
                    if tx
                        .send(windows_sys::Win32::System::Threading::GetCurrentThreadId())
                        .is_ok()
                    {
                        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {}
                    }
                    UnhookWindowsHookEx(keyboard_hook);
                    UnhookWindowsHookEx(hook);
                })
                .map_err(|e| e.to_string())?;
            let thread = rx.recv().map_err(|_| "Cannot enable input takeover.")?;
            Ok(Self {
                thread,
                start: INPUT.load(Ordering::Acquire),
            })
        }
        pub fn active(&self) -> bool {
            INPUT.load(Ordering::Acquire) == self.start
        }
    }
    impl Drop for Watch {
        fn drop(&mut self) {
            unsafe {
                PostThreadMessageW(self.thread, WM_QUIT, 0, 0);
            }
        }
    }
}
#[cfg(not(windows))]
mod platform {
    pub struct Watch;
    impl Watch {
        pub fn begin() -> Result<Self, String> {
            Ok(Self)
        }
        pub fn active(&self) -> bool {
            true
        }
    }
}
pub use platform::Watch;
