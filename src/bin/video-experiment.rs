//! Bounded video embedding experiment; this is not the final wallpaper engine.
#[cfg(windows)]
mod experiment {
    use std::{
        env,
        os::windows::io::AsRawHandle,
        path::PathBuf,
        process::{Child, Command, Stdio},
        ptr, thread,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, HWND},
        System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, DispatchMessageW, FindWindowExW, FindWindowW,
            GetParent, GetWindow, IsWindow, PeekMessageW, SetWindowPos, TranslateMessage,
            GW_HWNDPREV, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_SHOWWINDOW, WS_CHILD, WS_DISABLED,
            WS_EX_TRANSPARENT,
        },
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
    struct Window(HWND);
    impl Drop for Window {
        fn drop(&mut self) {
            unsafe {
                if IsWindow(self.0) != 0 {
                    DestroyWindow(self.0);
                }
            }
        }
    }
    // Windows closes this non-inheritable handle even if our process is terminated.
    struct Job(HANDLE);
    impl Job {
        fn new() -> Result<Self, String> {
            unsafe {
                let handle = CreateJobObjectW(ptr::null(), ptr::null());
                if handle.is_null() {
                    return Err(format!(
                        "CreateJobObjectW: {}",
                        std::io::Error::last_os_error()
                    ));
                }
                let job = Self(handle);
                let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    std::mem::size_of_val(&limits) as u32,
                ) == 0
                {
                    return Err(format!(
                        "SetInformationJobObject: {}",
                        std::io::Error::last_os_error()
                    ));
                }
                Ok(job)
            }
        }
        fn assign(&self, child: &Child) -> Result<(), String> {
            let ok = unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle().cast()) };
            if ok == 0 {
                return Err(format!(
                    "AssignProcessToJobObject: {}",
                    std::io::Error::last_os_error()
                ));
            }
            Ok(())
        }
    }
    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    struct Player(Child);
    impl Drop for Player {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn file_arg(value: Option<std::ffi::OsString>, label: &str) -> Result<PathBuf, String> {
        let path = PathBuf::from(value.ok_or_else(|| format!("Missing {label}"))?);
        let path = path.canonicalize().map_err(|e| format!("{label}: {e}"))?;
        if !path.is_file() {
            return Err(format!("{label} must be a file"));
        }
        Ok(path)
    }

    pub fn run() -> Result<(), String> {
        let mut args = env::args_os().skip(1);
        let mpv = file_arg(args.next(), "mpv executable")?;
        let video = file_arg(args.next(), "video file")?;
        if args.next().is_some() {
            return Err("Usage: video-experiment <mpv.exe> <video-file>".into());
        }
        unsafe {
            let progman = FindWindowW(wide("Progman").as_ptr(), ptr::null());
            if progman.is_null() {
                return Err("Progman not found".into());
            }
            let icons = FindWindowExW(
                progman,
                ptr::null_mut(),
                wide("SHELLDLL_DefView").as_ptr(),
                ptr::null(),
            );
            if icons.is_null() {
                return Err("Unsupported Explorer layout".into());
            }
            let hwnd = CreateWindowExW(
                WS_EX_TRANSPARENT,
                wide("STATIC").as_ptr(),
                ptr::null(),
                WS_CHILD | WS_DISABLED | 0x4,
                0,
                0,
                400,
                250,
                progman,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            );
            if hwnd.is_null() {
                return Err(format!(
                    "CreateWindowExW: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let window = Window(hwnd);
            if SetWindowPos(hwnd, icons, 0, 0, 400, 250, SWP_NOACTIVATE | SWP_SHOWWINDOW) == 0 {
                return Err(format!("SetWindowPos: {}", std::io::Error::last_os_error()));
            }
            if GetParent(hwnd) != progman || GetWindow(hwnd, GW_HWNDPREV) != icons {
                return Err("Unexpected desktop window order".into());
            }
            let wid = hwnd as usize as u32;
            let job = Job::new()?;
            let mut command = Command::new(mpv);
            if let Some(log) = env::var_os("WALLPAPER_MPV_LOG") {
                let mut option = std::ffi::OsString::from("--log-file=");
                option.push(log);
                command.arg(option);
            }
            let child = command
                .args([
                    "--no-config",
                    "--no-osc",
                    "--no-input-default-bindings",
                    "--no-input-terminal",
                    "--audio=no",
                    "--loop-file=inf",
                    "--hwdec=auto-safe",
                    "--force-window=yes",
                    "--really-quiet",
                ])
                .arg(format!("--wid={wid}"))
                .arg("--")
                .arg(video)
                .stdin(Stdio::null())
                .spawn()
                .map_err(|e| format!("Cannot start mpv: {e}"))?;
            let mut player = Player(child);
            job.assign(&player.0)?;
            let mut saw_child = false;
            let deadline = Instant::now() + Duration::from_secs(8);
            let mut msg: MSG = std::mem::zeroed();
            while Instant::now() < deadline && IsWindow(hwnd) != 0 {
                while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if !FindWindowExW(hwnd, ptr::null_mut(), ptr::null(), ptr::null()).is_null() {
                    saw_child = true;
                }
                if let Some(status) = player.0.try_wait().map_err(|e| format!("mpv wait: {e}"))? {
                    return Err(format!("mpv exited early: {status}"));
                }
                thread::sleep(Duration::from_millis(20));
            }
            if IsWindow(hwnd) == 0 {
                return Err("Desktop host window disappeared".into());
            }
            if !saw_child {
                return Err("mpv did not create an embedded window".into());
            }
            drop(player);
            drop(window);
            println!("mpv stayed running and created a child window; the player process and host window were cleaned up. Visual playback remains unverified.");
            Ok(())
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        use std::os::windows::process::CommandExt;

        #[test]
        fn closing_job_terminates_assigned_child() {
            let job = Job::new().expect("create job");
            let child = Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "Start-Sleep -Seconds 30",
                ])
                .creation_flags(0x08000000) // CREATE_NO_WINDOW
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("spawn child");
            let mut player = Player(child);
            job.assign(&player.0).expect("assign child to job");
            assert!(player.0.try_wait().expect("check child").is_none());
            drop(job);
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                if player.0.try_wait().expect("wait for child").is_some() {
                    break;
                }
                assert!(Instant::now() < deadline, "child survived closing the job");
                thread::sleep(Duration::from_millis(20));
            }
        }
    }
}
fn main() {
    #[cfg(windows)]
    if let Err(error) = experiment::run() {
        eprintln!("Video experiment failed: {error}");
        std::process::exit(1);
    }
    #[cfg(not(windows))]
    {
        eprintln!("This experiment requires Windows.");
        std::process::exit(1);
    }
}
