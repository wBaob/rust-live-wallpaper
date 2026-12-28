//! Discover supported shell-owned desktop surfaces for wallpaper hosts.
use crate::desktop_order;
use std::{ptr, thread, time::Duration};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        FindWindowExW, FindWindowW, GetShellWindow, GetWindow, GetWindowThreadProcessId, IsWindow,
        IsWindowVisible, SendMessageTimeoutW, GW_HWNDPREV, SMTO_ABORTIFHUNG,
    },
};

pub struct Surface {
    pub parent: HWND,
    pub icons: HWND,
    pub icon_parent: HWND,
    pub legacy: bool,
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

unsafe fn window_pid(window: HWND) -> u32 {
    let mut pid = 0;
    if !window.is_null() {
        GetWindowThreadProcessId(window, &mut pid);
    }
    pid
}

// Only accept the two shell-owned arrangements whose icon order we can verify.
unsafe fn observe_surface(progman: HWND, shell_pid: u32, prepared: bool) -> Option<Surface> {
    if shell_pid == 0 || window_pid(progman) != shell_pid {
        return None;
    }
    let icons_class = wide("SHELLDLL_DefView");
    let worker_class = wide("WorkerW");
    let icons = FindWindowExW(progman, ptr::null_mut(), icons_class.as_ptr(), ptr::null());
    if !icons.is_null() && window_pid(icons) == shell_pid {
        let worker = FindWindowExW(progman, ptr::null_mut(), worker_class.as_ptr(), ptr::null());
        if !prepared || window_pid(worker) == shell_pid {
            return Some(Surface {
                parent: progman,
                icons,
                icon_parent: progman,
                legacy: false,
            });
        }
    }
    let mut previous = ptr::null_mut();
    for _ in 0..256 {
        let icon_parent = FindWindowExW(
            ptr::null_mut(),
            previous,
            worker_class.as_ptr(),
            ptr::null(),
        );
        if icon_parent.is_null() || icon_parent == previous {
            break;
        }
        let icons = FindWindowExW(
            icon_parent,
            ptr::null_mut(),
            icons_class.as_ptr(),
            ptr::null(),
        );
        if window_pid(icon_parent) == shell_pid
            && window_pid(icons) == shell_pid
            && IsWindowVisible(icon_parent) != 0
        {
            let background = FindWindowExW(
                ptr::null_mut(),
                icon_parent,
                worker_class.as_ptr(),
                ptr::null(),
            );
            if !background.is_null()
                && window_pid(background) == shell_pid
                && IsWindowVisible(background) != 0
                && FindWindowExW(
                    background,
                    ptr::null_mut(),
                    icons_class.as_ptr(),
                    ptr::null(),
                )
                .is_null()
                && desktop_order::is_above(background, icon_parent, |window| {
                    let previous = GetWindow(window, GW_HWNDPREV);
                    (!previous.is_null()).then_some(previous)
                })
            {
                return Some(Surface {
                    parent: background,
                    icons,
                    icon_parent,
                    legacy: true,
                });
            }
        }
        previous = icon_parent;
    }
    None
}

/// Find a supported Explorer surface, optionally asking Explorer to prepare one.
pub unsafe fn locate(prepare: bool) -> Result<Option<Surface>, String> {
    let progman = FindWindowW(wide("Progman").as_ptr(), ptr::null());
    let shell_pid = window_pid(GetShellWindow());
    if progman.is_null() || shell_pid == 0 {
        return Ok(None);
    }
    if window_pid(progman) != shell_pid {
        return Err("Desktop windows do not belong to the shell process".into());
    }
    if let Some(surface) = observe_surface(progman, shell_pid, prepare) {
        return Ok(Some(surface));
    }
    if !prepare {
        return Ok(None);
    }
    for (wparam, lparam) in [(13, 1), (0, 0), (13, 0), (13, 1)] {
        let mut result = 0usize;
        if SendMessageTimeoutW(
            progman,
            0x052c,
            wparam,
            lparam,
            SMTO_ABORTIFHUNG,
            1000,
            &mut result,
        ) == 0
        {
            return if IsWindow(progman) == 0 {
                Ok(None)
            } else {
                Err("Explorer did not respond to the experimental desktop request".into())
            };
        }
        thread::sleep(Duration::from_millis(100));
        if let Some(surface) = observe_surface(progman, shell_pid, true) {
            return Ok(Some(surface));
        }
    }
    Ok(None)
}
