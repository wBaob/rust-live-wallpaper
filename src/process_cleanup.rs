//! Request child termination without an unbounded wait on a UI or host thread.
use std::{
    io,
    os::windows::io::{AsRawHandle, BorrowedHandle},
    process::Child,
    thread,
};
use windows_sys::Win32::{
    Foundation::WAIT_OBJECT_0,
    System::Threading::{TerminateProcess, WaitForSingleObject},
};

const STOP_WAIT_MS: u32 = 50;
const GRACE_WAIT_MS: u32 = 2000;

fn wait_for_exit(child: &Child, milliseconds: u32) -> bool {
    unsafe { WaitForSingleObject(child.as_raw_handle().cast(), milliseconds) == WAIT_OBJECT_0 }
}

pub fn terminate(child: &mut Child) {
    let _ = child.kill();
    if wait_for_exit(child, STOP_WAIT_MS) {
        let _ = child.try_wait();
    }
    // The caller also owns a kill-on-close Job. If this wait times out,
    // closing the Job requests termination of the remaining process tree.
}

/// Let a child exit after a quit request without blocking the caller. The
/// keepalive holds its job open until exit or forced termination.
pub fn terminate_after_grace<T: Send + 'static>(child: &Child, keepalive: T) -> io::Result<()> {
    let handle =
        unsafe { BorrowedHandle::borrow_raw(child.as_raw_handle()) }.try_clone_to_owned()?;
    thread::Builder::new()
        .name("wallpaper-exit-reaper".into())
        .spawn(move || {
            let raw = handle.as_raw_handle().cast();
            if unsafe { WaitForSingleObject(raw, GRACE_WAIT_MS) } != WAIT_OBJECT_0 {
                unsafe {
                    TerminateProcess(raw, 1);
                    WaitForSingleObject(raw, STOP_WAIT_MS);
                }
            }
            drop(keepalive);
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    #[test]
    fn waiting_is_bounded_and_termination_closes_a_blocked_child() {
        let job = crate::job::Job::new().unwrap();
        let mut child = Command::new("cmd.exe")
            .args(["/D", "/C", "set /p wallpaper_test_input="])
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        job.assign(&child).unwrap();
        let started = Instant::now();
        assert!(!wait_for_exit(&child, 25));
        assert!(started.elapsed() < Duration::from_secs(2));
        terminate(&mut child);
        assert!(wait_for_exit(&child, 5000));
        assert!(child.try_wait().unwrap().is_some());
    }

    #[test]
    fn deferred_cleanup_does_not_block_and_terminates_an_unresponsive_child() {
        let job = crate::job::Job::new().unwrap();
        let mut child = Command::new("cmd.exe")
            .args(["/D", "/C", "set /p wallpaper_test_input="])
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        job.assign(&child).unwrap();
        let started = Instant::now();
        terminate_after_grace(&child, job).unwrap();
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(!wait_for_exit(&child, 25));
        assert!(wait_for_exit(&child, 5000));
        assert!(child.try_wait().unwrap().is_some());
    }

    #[test]
    fn deferred_cleanup_allows_a_cooperative_child_to_exit() {
        use std::io::Write;
        let job = crate::job::Job::new().unwrap();
        let mut child = Command::new("cmd.exe")
            .args(["/D", "/C", "set /p wallpaper_test_input="])
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        job.assign(&child).unwrap();
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(b"done\r\n")
            .unwrap();
        terminate_after_grace(&child, job).unwrap();
        assert!(wait_for_exit(&child, 5000));
        assert!(child.try_wait().unwrap().unwrap().success());
    }
}
