//! A short-lived experiment for the modern Progman desktop layout.
#[cfg(windows)]
mod experiment {
    use std::{
        ptr, thread,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, FindWindowExW, FindWindowW, GetParent,
        GetWindow, IsWindow, IsWindowVisible, PeekMessageW, SetWindowPos, TranslateMessage,
        GW_HWNDPREV, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_SHOWWINDOW, WS_CHILD, WS_DISABLED,
        WS_EX_TRANSPARENT,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn run() -> Result<(), String> {
        // Do not send undocumented Explorer messages or attempt older desktop layouts.
        unsafe {
            let progman = FindWindowW(wide("Progman").as_ptr(), ptr::null());
            if progman.is_null() {
                return Err("Progman not found".into());
            }
            let icons = FindWindowExW(
                progman,
                ptr::null_mut(),
                wide("SHELLDLL_DefView").as_ptr(),
                ptr::null(),
            );
            if icons.is_null() {
                return Err(
                    "Unsupported layout: icon view is not a direct child of Progman".into(),
                );
            }
            // Start hidden to avoid flashing above the icons. 0x4 is SS_BLACKRECT.
            let window = CreateWindowExW(
                WS_EX_TRANSPARENT,
                wide("STATIC").as_ptr(),
                ptr::null(),
                WS_CHILD | WS_DISABLED | 0x4,
                0,
                0,
                400,
                250,
                progman,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            );
            if window.is_null() {
                return Err(format!(
                    "CreateWindowExW: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let positioned = SetWindowPos(
                window,
                icons,
                0,
                0,
                400,
                250,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            if positioned == 0 {
                let err = std::io::Error::last_os_error();
                DestroyWindow(window);
                return Err(format!("SetWindowPos: {err}"));
            }
            let adjacent = GetWindow(window, GW_HWNDPREV) == icons;
            let parent_ok = GetParent(window) == progman;
            let visible = IsWindowVisible(window) != 0;
            println!("parent=Progman: {parent_ok}, directly below icon view: {adjacent}, visible style: {visible}");
            // Keep pumping messages while the test is visible. The window is always removed.
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut msg: MSG = std::mem::zeroed();
            while Instant::now() < deadline && IsWindow(window) != 0 {
                while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                thread::sleep(Duration::from_millis(10));
            }
            if IsWindow(window) != 0 && DestroyWindow(window) == 0 {
                return Err(format!(
                    "DestroyWindow: {}",
                    std::io::Error::last_os_error()
                ));
            }
            if !parent_ok || !adjacent || !visible {
                return Err("Desktop window checks failed".into());
            }
            println!("Experiment window removed. Visual appearance and icon interaction require manual validation.");
            Ok(())
        }
    }
}
fn main() {
    #[cfg(windows)]
    if let Err(error) = experiment::run() {
        eprintln!("Experiment failed: {error}");
        std::process::exit(1);
    }
    #[cfg(not(windows))]
    {
        eprintln!("This experiment requires Windows.");
        std::process::exit(1);
    }
}
