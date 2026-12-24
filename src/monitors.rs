//! Read-only monitor enumeration and coordinate conversion.
use std::{io, ptr};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT},
    Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, ScreenToClient, HDC, HMONITOR, MONITORINFO,
        MONITORINFOEXW,
    },
    UI::WindowsAndMessaging::MONITORINFOF_PRIMARY,
};
pub struct Monitor {
    pub name: String,
    pub rect: RECT,
    #[allow(dead_code)] // Used by monitor-probe.
    pub primary: bool,
}
#[derive(Default)]
struct Enumeration {
    monitors: Vec<Monitor>,
    failed: bool,
}
unsafe extern "system" fn callback(handle: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> i32 {
    let state = &mut *(data as *mut Enumeration);
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(
        handle,
        (&mut info as *mut MONITORINFOEXW).cast::<MONITORINFO>(),
    ) == 0
    {
        state.failed = true;
        return 0;
    }
    let len = info
        .szDevice
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(info.szDevice.len());
    state.monitors.push(Monitor {
        name: String::from_utf16_lossy(&info.szDevice[..len]),
        rect: info.monitorInfo.rcMonitor,
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
    });
    1
}
pub fn enumerate() -> io::Result<Vec<Monitor>> {
    let mut state = Enumeration::default();
    let ok = unsafe {
        EnumDisplayMonitors(
            ptr::null_mut(),
            ptr::null(),
            Some(callback),
            &mut state as *mut Enumeration as LPARAM,
        )
    };
    if ok == 0 || state.failed {
        return Err(io::Error::other("Could not enumerate display monitors"));
    }
    Ok(state.monitors)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}
#[derive(Default)]
pub struct DisplayRetry {
    unavailable_since: Option<std::time::Duration>,
}
impl DisplayRetry {
    pub fn observe(&mut self, available: bool, now: std::time::Duration) -> bool {
        if available {
            self.unavailable_since = None;
            return false;
        }
        let since = *self.unavailable_since.get_or_insert(now);
        now.saturating_sub(since) >= std::time::Duration::from_secs(10)
    }
}

pub fn inside_parent(bounds: Bounds, parent: RECT) -> bool {
    bounds.width > 0
        && bounds.height > 0
        && bounds.x >= parent.left
        && bounds.y >= parent.top
        && i64::from(bounds.x) + i64::from(bounds.width) <= i64::from(parent.right)
        && i64::from(bounds.y) + i64::from(bounds.height) <= i64::from(parent.bottom)
}

fn points_to_bounds(a: POINT, b: POINT) -> io::Result<Bounds> {
    let width =
        b.x.checked_sub(a.x)
            .filter(|v| *v > 0)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid monitor width"))?;
    let height =
        b.y.checked_sub(a.y)
            .filter(|v| *v > 0)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid monitor height"))?;
    Ok(Bounds {
        x: a.x,
        y: a.y,
        width,
        height,
    })
}
pub fn relative_to(parent: HWND, rect: RECT) -> io::Result<Bounds> {
    let mut a = POINT {
        x: rect.left,
        y: rect.top,
    };
    let mut b = POINT {
        x: rect.right,
        y: rect.bottom,
    };
    if unsafe { ScreenToClient(parent, &mut a) } == 0
        || unsafe { ScreenToClient(parent, &mut b) } == 0
    {
        return Err(io::Error::last_os_error());
    }
    points_to_bounds(a, b)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_retry_waits_for_stability_and_resets_after_recovery() {
        use std::time::Duration;
        let mut retry = DisplayRetry::default();
        assert!(!retry.observe(false, Duration::from_secs(2)));
        assert!(!retry.observe(false, Duration::from_secs(11)));
        assert!(!retry.observe(true, Duration::from_secs(12)));
        assert!(!retry.observe(false, Duration::from_secs(13)));
        assert!(!retry.observe(false, Duration::from_secs(22)));
        assert!(retry.observe(false, Duration::from_secs(23)));
        assert!(!retry.observe(true, Duration::from_secs(24)));
    }
    #[test]
    fn placement_rejects_disconnected_or_out_of_bounds_geometry() {
        let parent = RECT {
            left: 0,
            top: 0,
            right: 3840,
            bottom: 1080,
        };
        assert!(inside_parent(
            Bounds {
                x: 1920,
                y: 0,
                width: 1920,
                height: 1080
            },
            parent
        ));
        assert!(!inside_parent(
            Bounds {
                x: -1,
                y: 0,
                width: 1920,
                height: 1080
            },
            parent
        ));
        assert!(!inside_parent(
            Bounds {
                x: i32::MAX,
                y: 0,
                width: i32::MAX,
                height: 1
            },
            parent
        ));
        assert!(!inside_parent(
            Bounds {
                x: 0,
                y: 0,
                width: 0,
                height: 1080
            },
            parent
        ));
    }
    #[test]
    fn bounds_support_negative_origins_and_reject_invalid_dimensions() {
        assert_eq!(
            points_to_bounds(POINT { x: -1920, y: -100 }, POINT { x: 0, y: 980 }).unwrap(),
            Bounds {
                x: -1920,
                y: -100,
                width: 1920,
                height: 1080
            }
        );
        assert!(points_to_bounds(POINT { x: 0, y: 0 }, POINT { x: 0, y: 2 }).is_err());
        assert!(
            points_to_bounds(POINT { x: i32::MIN, y: 0 }, POINT { x: i32::MAX, y: 2 }).is_err()
        );
    }
}
