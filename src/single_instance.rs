//! A named session-local marker held for the lifetime of the control process.
use std::{
    io,
    os::windows::io::{FromRawHandle, OwnedHandle},
    ptr,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, SetLastError, ERROR_ALREADY_EXISTS},
    System::Threading::CreateMutexW,
};

pub struct Guard(#[allow(dead_code)] OwnedHandle);
impl Guard {
    pub fn acquire(name: &str) -> io::Result<Option<Self>> {
        if name.is_empty() || name.contains('\0') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid instance name",
            ));
        }
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        unsafe {
            SetLastError(0);
            let raw = CreateMutexW(ptr::null(), 0, wide.as_ptr());
            let error = GetLastError();
            if raw.is_null() {
                return Err(io::Error::from_raw_os_error(error as i32));
            }
            let handle = OwnedHandle::from_raw_handle(raw.cast());
            if error == ERROR_ALREADY_EXISTS {
                return Ok(None);
            }
            Ok(Some(Self(handle)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
        sync::atomic::{AtomicUsize, Ordering},
    };
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    fn name() -> String {
        format!(
            r"Local\RWL-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        )
    }
    #[test]
    fn marker_releases_when_last_handle_closes() {
        let name = name();
        let first = Guard::acquire(&name).unwrap().expect("first instance");
        assert!(Guard::acquire(&name).unwrap().is_none());
        drop(first);
        assert!(Guard::acquire(&name).unwrap().is_some());
        assert!(Guard::acquire("").is_err());
        assert!(Guard::acquire("bad\0name").is_err());
    }
    #[test]
    fn child_probe() {
        let Some(name) = std::env::var_os("RWL_MUTEX_TEST_NAME") else {
            return;
        };
        let mode = std::env::var("RWL_MUTEX_TEST_MODE").unwrap();
        match mode.as_str() {
            "observe" => {
                let found = Guard::acquire(&name.to_string_lossy()).unwrap().is_none();
                std::process::exit(if found { 93 } else { 94 });
            }
            "abrupt" => {
                let _guard = Guard::acquire(&name.to_string_lossy())
                    .unwrap()
                    .expect("child instance");
                // Exit without running destructors to simulate unexpected process termination.
                std::process::exit(92);
            }
            _ => panic!("unexpected helper mode"),
        }
    }
    fn run_child(name: &str, mode: &str) -> std::process::ExitStatus {
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "single_instance::tests::child_probe"])
            .env("RWL_MUTEX_TEST_NAME", name)
            .env("RWL_MUTEX_TEST_MODE", mode)
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
    }
    #[test]
    fn marker_is_seen_by_another_process() {
        let name = name();
        let _first = Guard::acquire(&name).unwrap().expect("first instance");
        assert_eq!(
            run_child(&name, "observe").code(),
            Some(93),
            "child could not observe marker"
        );
    }
    #[test]
    fn marker_is_released_after_abrupt_process_exit() {
        let name = name();
        assert_eq!(
            run_child(&name, "abrupt").code(),
            Some(92),
            "child did not hold marker"
        );
        assert!(Guard::acquire(&name).unwrap().is_some());
    }
}
