//! Read-only classification for reporting an unsupported Explorer layout.
use std::ptr;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        FindWindowExW, FindWindowW, GetShellWindow, GetWindowThreadProcessId,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    Progman,
    WorkerW,
    Unknown,
}

#[derive(Clone, Copy)]
struct Candidate {
    owner: u32,
    icons: Option<u32>,
}

fn classify(shell_pid: u32, progman: Option<Candidate>, workers: &[Candidate]) -> Layout {
    if shell_pid == 0 {
        return Layout::Unknown;
    }
    let belongs_to_shell =
        |candidate: &Candidate| candidate.owner == shell_pid && candidate.icons == Some(shell_pid);
    if progman.as_ref().is_some_and(belongs_to_shell) {
        Layout::Progman
    } else if workers.iter().any(belongs_to_shell) {
        Layout::WorkerW
    } else {
        Layout::Unknown
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

unsafe fn pid(window: HWND) -> u32 {
    let mut pid = 0;
    if !window.is_null() {
        GetWindowThreadProcessId(window, &mut pid);
    }
    pid
}

unsafe fn candidate(window: HWND, icon_class: &[u16]) -> Option<Candidate> {
    if window.is_null() {
        return None;
    }
    let icons = FindWindowExW(window, ptr::null_mut(), icon_class.as_ptr(), ptr::null());
    let icon_pid = pid(icons);
    Some(Candidate {
        owner: pid(window),
        icons: (icon_pid != 0).then_some(icon_pid),
    })
}

/// Inspect existing windows only; this does not create, move, or message them.
fn observe() -> Layout {
    unsafe {
        let shell_pid = pid(GetShellWindow());
        let icon_class = wide("SHELLDLL_DefView");
        let progman = candidate(
            FindWindowW(wide("Progman").as_ptr(), ptr::null()),
            &icon_class,
        );
        let worker_class = wide("WorkerW");
        let mut workers = Vec::new();
        let mut previous = ptr::null_mut();
        for _ in 0..256 {
            let window = FindWindowExW(
                ptr::null_mut(),
                previous,
                worker_class.as_ptr(),
                ptr::null(),
            );
            if window.is_null() || window == previous {
                break;
            }
            if let Some(found) = candidate(window, &icon_class) {
                workers.push(found);
            }
            previous = window;
        }
        classify(shell_pid, progman, &workers)
    }
}

pub fn recovery_error() -> &'static str {
    match observe() {
        Layout::WorkerW => "Unsupported desktop layout: the shell icon view is under WorkerW; this build requires Progman.",
        Layout::Progman | Layout::Unknown => "Desktop did not recover after 20 attempts.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_only_shell_owned_direct_icon_views() {
        let good = Candidate {
            owner: 10,
            icons: Some(10),
        };
        let other_process = Candidate {
            owner: 11,
            icons: Some(11),
        };
        let foreign_icon = Candidate {
            owner: 10,
            icons: Some(11),
        };
        assert_eq!(classify(10, Some(good), &[good]), Layout::Progman);
        assert_eq!(classify(10, None, &[other_process, good]), Layout::WorkerW);
        assert_eq!(
            classify(10, None, &[other_process, foreign_icon]),
            Layout::Unknown
        );
        assert_eq!(classify(0, Some(good), &[good]), Layout::Unknown);
        assert_eq!(classify(10, None, &[]), Layout::Unknown);
    }
}
