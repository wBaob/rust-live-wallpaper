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
#[derive(Debug, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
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
