//! Session lock notifications and conservative pause policy.
use std::{cell::Cell, ffi::c_void, io, ptr, sync::OnceLock};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::{
        LibraryLoader::GetModuleHandleW,
        RemoteDesktop::{
            WTSFreeMemory, WTSQuerySessionInformationW, WTSRegisterSessionNotification,
            WTSSessionInfoEx, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
            WTSINFOEXW, WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK,
            WTS_SESSIONSTATE_UNLOCK,
        },
    },
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, HWND_MESSAGE,
        WM_WTSSESSION_CHANGE, WNDCLASSW, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
    },
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockState {
    Locked,
    Unlocked,
    Unknown,
}
thread_local! { static STATE: Cell<LockState> = const { Cell::new(LockState::Unknown) }; }
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_WTSSESSION_CHANGE {
        match w as u32 {
            WTS_SESSION_LOCK => STATE.with(|s| s.set(LockState::Locked)),
            WTS_SESSION_UNLOCK => STATE.with(|s| s.set(LockState::Unlocked)),
            _ => {}
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, w, l)
}
fn query_initial() -> LockState {
    unsafe {
        let mut buffer: *mut u16 = ptr::null_mut();
        let mut size = 0;
        if WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut buffer,
            &mut size,
        ) == 0
        {
            return LockState::Unknown;
        }
        if buffer.is_null() {
            return LockState::Unknown;
        }
        let state = if size as usize >= std::mem::size_of::<WTSINFOEXW>() {
            let info = &*buffer.cast::<WTSINFOEXW>();
            if info.Level == 1 {
                match info.Data.WTSInfoExLevel1.SessionFlags as u32 {
                    WTS_SESSIONSTATE_LOCK => LockState::Locked,
                    WTS_SESSIONSTATE_UNLOCK => LockState::Unlocked,
                    _ => LockState::Unknown,
                }
            } else {
                LockState::Unknown
            }
        } else {
            LockState::Unknown
        };
        WTSFreeMemory(buffer.cast::<c_void>());
        state
    }
}
static REGISTERED: OnceLock<Result<(), String>> = OnceLock::new();
const CLASS: &str = "RustWallpaperSessionMonitor";
pub struct SessionMonitor {
    hwnd: HWND,
}
impl SessionMonitor {
    pub fn new() -> Result<Self, String> {
        let registration = REGISTERED.get_or_init(|| unsafe {
            let instance = GetModuleHandleW(ptr::null());
            if instance.is_null() {
                return Err(format!("GetModuleHandleW: {}", io::Error::last_os_error()));
            }
            let name = wide(CLASS);
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: name.as_ptr(),
                ..std::mem::zeroed()
            };
            if RegisterClassW(&class) == 0 {
                Err(format!("RegisterClassW: {}", io::Error::last_os_error()))
            } else {
                Ok(())
            }
        });
        registration.clone()?;
        unsafe {
            let instance = GetModuleHandleW(ptr::null());
            let hwnd = CreateWindowExW(
                0,
                wide(CLASS).as_ptr(),
                ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                instance,
                ptr::null(),
            );
            if hwnd.is_null() {
                return Err(format!("CreateWindowExW: {}", io::Error::last_os_error()));
            }
            if WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) == 0 {
                let err = io::Error::last_os_error();
                DestroyWindow(hwnd);
                return Err(format!("WTSRegisterSessionNotification: {err}"));
            }
            STATE.with(|s| s.set(query_initial()));
            Ok(Self { hwnd })
        }
    }
    pub fn state(&self) -> LockState {
        STATE.with(Cell::get)
    }
}
impl Drop for SessionMonitor {
    fn drop(&mut self) {
        unsafe {
            WTSUnRegisterSessionNotification(self.hwnd);
            DestroyWindow(self.hwnd);
        }
    }
}
/// A lock overrides fullscreen; otherwise preserve an unknown foreground state.
pub fn pause_target(lock: LockState, foreground: Option<bool>) -> Option<bool> {
    if lock == LockState::Locked {
        Some(true)
    } else {
        foreground
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lock_and_unlock_messages_update_state() {
        STATE.with(|s| s.set(LockState::Unknown));
        unsafe {
            window_proc(
                std::ptr::null_mut(),
                WM_WTSSESSION_CHANGE,
                WTS_SESSION_LOCK as usize,
                0,
            );
        }
        assert_eq!(STATE.with(Cell::get), LockState::Locked);
        unsafe {
            window_proc(std::ptr::null_mut(), WM_WTSSESSION_CHANGE, 999, 0);
        }
        assert_eq!(STATE.with(Cell::get), LockState::Locked);
        unsafe {
            window_proc(
                std::ptr::null_mut(),
                WM_WTSSESSION_CHANGE,
                WTS_SESSION_UNLOCK as usize,
                0,
            );
        }
        assert_eq!(STATE.with(Cell::get), LockState::Unlocked);
    }
    #[test]
    fn lock_overrides_fullscreen_and_unknown_foreground_is_preserved() {
        assert_eq!(pause_target(LockState::Locked, Some(false)), Some(true));
        assert_eq!(pause_target(LockState::Locked, None), Some(true));
        assert_eq!(pause_target(LockState::Unlocked, Some(true)), Some(true));
        assert_eq!(pause_target(LockState::Unlocked, Some(false)), Some(false));
        assert_eq!(pause_target(LockState::Unlocked, None), None);
        assert_eq!(pause_target(LockState::Unknown, None), None);
    }
}
