//! Request child termination without an unbounded wait on a UI or host thread.
use std::{os::windows::io::AsRawHandle, process::Child};
use windows_sys::Win32::{Foundation::WAIT_OBJECT_0, System::Threading::WaitForSingleObject};

const STOP_WAIT_MS: u32 = 50;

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
}
