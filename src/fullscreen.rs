//! Foreground full-screen detection, separated from playback control.
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONULL},
    UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic,
        IsWindowVisible,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foreground {
    Fullscreen,
    Other,
    Unknown,
}

fn covers_monitor(window: RECT, monitor: RECT) -> bool {
    let valid = |r: RECT| r.right > r.left && r.bottom > r.top;
    valid(window)
        && valid(monitor)
        && i64::from(window.left) <= i64::from(monitor.left) + 1
        && i64::from(window.top) <= i64::from(monitor.top) + 1
        && i64::from(window.right) >= i64::from(monitor.right) - 1
        && i64::from(window.bottom) >= i64::from(monitor.bottom) - 1
}

pub fn observe() -> Foreground {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return Foreground::Unknown;
        }
        if IsIconic(hwnd) != 0 || IsWindowVisible(hwnd) == 0 {
            return Foreground::Other;
        }
        let mut class = [0u16; 256];
        let count = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
        if count <= 0 {
            return Foreground::Unknown;
        }
        let name = String::from_utf16_lossy(&class[..count as usize]);
        if matches!(
            name.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "RustLiveWallpaperControl"
        ) {
            return Foreground::Other;
        }
        let mut pid = 0;
        if GetWindowThreadProcessId(hwnd, &mut pid) == 0 {
            return Foreground::Unknown;
        }
        if pid == std::process::id() {
            return Foreground::Other;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
        if monitor.is_null() {
            return Foreground::Unknown;
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect) == 0 || GetMonitorInfoW(monitor, &mut info) == 0 {
            return Foreground::Unknown;
        }
        if covers_monitor(rect, info.rcMonitor) {
            Foreground::Fullscreen
        } else {
            Foreground::Other
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(l: i32, t: i32, r: i32, b: i32) -> RECT {
        RECT {
            left: l,
            top: t,
            right: r,
            bottom: b,
        }
    }
    #[test]
    fn covers_full_monitor_but_not_work_area_or_invalid_bounds() {
        let monitor = rect(-1920, 0, 0, 1080);
        assert!(covers_monitor(monitor, monitor));
        assert!(covers_monitor(rect(-1919, 0, 0, 1080), monitor));
        assert!(covers_monitor(rect(-2000, -30, 0, 1120), monitor));
        assert!(!covers_monitor(rect(-1920, 0, 0, 1040), monitor));
        assert!(!covers_monitor(rect(0, 0, 0, 1080), monitor));
        assert!(!covers_monitor(monitor, rect(0, 0, 0, 0)));
    }
}
