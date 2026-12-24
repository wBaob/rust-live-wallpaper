//! Foreground full-screen detection, separated from playback control.
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONULL},
    UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic,
        IsWindowVisible, IsZoomed,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rectangle {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
impl From<RECT> for Rectangle {
    fn from(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foreground {
    Window {
        bounds: Rectangle,
        monitor: Rectangle,
        maximized: bool,
    },
    Other,
    Unknown,
}
fn valid(r: Rectangle) -> bool {
    r.right > r.left && r.bottom > r.top
}
fn covers_monitor(window: Rectangle, monitor: Rectangle) -> bool {
    valid(window)
        && valid(monitor)
        && i64::from(window.left) <= i64::from(monitor.left) + 1
        && i64::from(window.top) <= i64::from(monitor.top) + 1
        && i64::from(window.right) >= i64::from(monitor.right) - 1
        && i64::from(window.bottom) >= i64::from(monitor.bottom) - 1
}
/// An unknown foreground leaves the existing pause state unchanged.
pub fn pause_for(
    foreground: Foreground,
    target: Option<Rectangle>,
    pause_maximized: bool,
) -> Option<bool> {
    match foreground {
        Foreground::Window {
            bounds,
            monitor,
            maximized,
        } => {
            let destination = target.unwrap_or(monitor);
            if !valid(bounds) || !valid(destination) || !valid(monitor) {
                None
            } else {
                Some(
                    covers_monitor(bounds, destination)
                        || (pause_maximized && maximized && destination == monitor),
                )
            }
        }
        Foreground::Other => Some(false),
        Foreground::Unknown => None,
    }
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
        Foreground::Window {
            bounds: rect.into(),
            monitor: info.rcMonitor.into(),
            maximized: IsZoomed(hwnd) != 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(l: i32, t: i32, r: i32, b: i32) -> Rectangle {
        Rectangle {
            left: l,
            top: t,
            right: r,
            bottom: b,
        }
    }
    #[test]
    fn pause_tracks_target_monitor_and_spanning_windows() {
        let left = rect(-1920, 0, 0, 1080);
        let right = rect(0, 0, 1920, 1080);
        let foreground = Foreground::Window {
            bounds: left,
            monitor: left,
            maximized: false,
        };
        assert_eq!(pause_for(foreground, None, false), Some(true));
        assert_eq!(pause_for(foreground, Some(left), false), Some(true));
        assert_eq!(pause_for(foreground, Some(right), false), Some(false));
        let spanning = Foreground::Window {
            bounds: rect(-1920, 0, 1920, 1080),
            monitor: left,
            maximized: false,
        };
        assert_eq!(pause_for(spanning, Some(left), false), Some(true));
        assert_eq!(pause_for(spanning, Some(right), false), Some(true));
        assert_eq!(pause_for(Foreground::Other, Some(left), true), Some(false));
        assert_eq!(pause_for(Foreground::Unknown, Some(left), true), None);
        assert_eq!(pause_for(foreground, Some(rect(0, 0, 0, 0)), true), None);
    }
    #[test]
    fn maximized_window_only_pauses_its_monitor_when_enabled() {
        let left = rect(-1920, 0, 0, 1080);
        let right = rect(0, 0, 1920, 1080);
        let maximized = Foreground::Window {
            bounds: rect(-1920, 0, 0, 1040),
            monitor: left,
            maximized: true,
        };
        assert_eq!(pause_for(maximized, Some(left), false), Some(false));
        assert_eq!(pause_for(maximized, Some(left), true), Some(true));
        assert_eq!(pause_for(maximized, Some(right), true), Some(false));
        assert_eq!(pause_for(maximized, None, true), Some(true));
        let ordinary = Foreground::Window {
            bounds: rect(-1920, 0, 0, 1040),
            monitor: left,
            maximized: false,
        };
        assert_eq!(pause_for(ordinary, Some(left), true), Some(false));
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
