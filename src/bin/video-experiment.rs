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
        Foundation::{CloseHandle, HANDLE, HWND, RECT},
        System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, DispatchMessageW, FindWindowExW, FindWindowW,
            GetClientRect, GetParent, GetWindow, IsWindow, PeekMessageW, SetWindowPos,
            TranslateMessage, GW_HWNDPREV, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
            WS_CHILD, WS_DISABLED, WS_EX_TRANSPARENT,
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

    #[derive(Debug, PartialEq)]
    struct Options {
        desktop: bool,
        seconds: Option<u64>,
        simulate_loss: bool,
    }
    fn parse_options(
        args: impl IntoIterator<Item = std::ffi::OsString>,
    ) -> Result<Options, String> {
        let mut result = Options {
            desktop: false,
            seconds: Some(8),
            simulate_loss: false,
        };
        let mut duration_set = false;
        let mut iter = args.into_iter();
        while let Some(arg) = iter.next() {
            if arg == "--desktop" && !result.desktop {
                result.desktop = true;
            } else if arg == "--simulate-loss-once" && !result.simulate_loss {
                result.simulate_loss = true;
            } else if arg == "--stay" && !duration_set {
                result.seconds = None;
                duration_set = true;
            } else if arg == "--seconds" && !duration_set {
                let value = iter.next().ok_or("--seconds needs a value")?;
                let value = value
                    .to_str()
                    .ok_or("Invalid duration")?
                    .parse::<u64>()
                    .map_err(|_| "Invalid duration")?;
                if !(1..=86400).contains(&value) {
                    return Err("Duration must be 1 to 86400 seconds".into());
                }
                result.seconds = Some(value);
                duration_set = true;
            } else {
                return Err(format!(
                    "Unknown or repeated option: {}",
                    arg.to_string_lossy()
                ));
            }
        }
        Ok(result)
    }

    pub fn run() -> Result<(), String> {
        let mut args = env::args_os().skip(1);
        let mpv = file_arg(args.next(), "mpv executable")?;
        let video = file_arg(args.next(), "video file")?;
        let options = parse_options(args)?;
        let deadline = options
            .seconds
            .map(|seconds| Instant::now() + Duration::from_secs(seconds));
        let mut simulate_loss = options.simulate_loss;
        let mut attempts = 0;
        loop {
            if deadline.is_some_and(|end| Instant::now() >= end) {
                return Err("Playback duration expired while waiting for the desktop".into());
            }
            match session(&mpv, &video, &options, deadline, &mut simulate_loss)? {
                SessionEnd::Finished => return Ok(()),
                SessionEnd::DesktopLost => {
                    attempts += 1;
                    if attempts > 20 {
                        return Err("Desktop did not recover after 20 attempts".into());
                    }
                    eprintln!("Desktop unavailable; retrying ({attempts}/20)");
                    thread::sleep(Duration::from_millis(500));
                }
            }
        }
    }

    enum SessionEnd {
        Finished,
        DesktopLost,
    }
    fn session(
        mpv: &std::path::Path,
        video: &std::path::Path,
        options: &Options,
        deadline: Option<Instant>,
        simulate_loss: &mut bool,
    ) -> Result<SessionEnd, String> {
        unsafe {
            let progman = FindWindowW(wide("Progman").as_ptr(), ptr::null());
            if progman.is_null() {
                return Ok(SessionEnd::DesktopLost);
            }
            let icons = FindWindowExW(
                progman,
                ptr::null_mut(),
                wide("SHELLDLL_DefView").as_ptr(),
                ptr::null(),
            );
            if icons.is_null() {
                return Ok(SessionEnd::DesktopLost);
            }
            let (width, height) = if options.desktop {
                let mut rect = RECT::default();
                if GetClientRect(progman, &mut rect) == 0 {
                    return Err(format!(
                        "GetClientRect: {}",
                        std::io::Error::last_os_error()
                    ));
                }
                let w = rect.right - rect.left;
                let h = rect.bottom - rect.top;
                if w <= 0 || h <= 0 {
                    return Err("Desktop has an invalid size".into());
                }
                (w, h)
            } else {
                (400, 250)
            };
            let hwnd = CreateWindowExW(
                WS_EX_TRANSPARENT,
                wide("STATIC").as_ptr(),
                ptr::null(),
                WS_CHILD | WS_DISABLED | 0x4,
                0,
                0,
                width,
                height,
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
            if SetWindowPos(
                hwnd,
                icons,
                0,
                0,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            ) == 0
            {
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
            let started = Instant::now();
            println!("Video host size: {width}x{height}; press Ctrl+C to stop.");
            let mut msg: MSG = std::mem::zeroed();
            while deadline.is_none_or(|end| Instant::now() < end)
                && IsWindow(hwnd) != 0
                && IsWindow(progman) != 0
                && IsWindow(icons) != 0
            {
                while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if !FindWindowExW(hwnd, ptr::null_mut(), ptr::null(), ptr::null()).is_null() {
                    saw_child = true;
                }
                if let Some(status) = player.0.try_wait().map_err(|e| format!("mpv wait: {e}"))? {
                    if IsWindow(hwnd) == 0 || IsWindow(progman) == 0 || IsWindow(icons) == 0 {
                        return Ok(SessionEnd::DesktopLost);
                    }
                    return Err(format!("mpv exited early: {status}"));
                }
                if *simulate_loss && started.elapsed() >= Duration::from_secs(1) {
                    *simulate_loss = false;
                    if DestroyWindow(hwnd) == 0 {
                        return Err("Could not simulate window loss".into());
                    }
                    eprintln!("Simulated host window loss");
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
            if IsWindow(hwnd) == 0 || IsWindow(progman) == 0 || IsWindow(icons) == 0 {
                return Ok(SessionEnd::DesktopLost);
            }
            if !saw_child {
                return Err("mpv did not create an embedded window".into());
            }
            drop(player);
            drop(window);
            println!("mpv stayed running and created a child window; the player process and host window were cleaned up. Visual playback remains unverified.");
            Ok(SessionEnd::Finished)
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        use std::os::windows::process::CommandExt;

        #[test]
        fn options_validate_duration_and_duplicates() {
            let args = |values: &[&str]| {
                values
                    .iter()
                    .map(std::ffi::OsString::from)
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                parse_options(args(&[])).unwrap(),
                Options {
                    desktop: false,
                    seconds: Some(8),
                    simulate_loss: false
                }
            );
            assert_eq!(
                parse_options(args(&["--desktop", "--seconds", "12"])).unwrap(),
                Options {
                    desktop: true,
                    seconds: Some(12),
                    simulate_loss: false
                }
            );
            assert_eq!(parse_options(args(&["--stay"])).unwrap().seconds, None);
            for values in [
                &["--seconds", "0"][..],
                &["--seconds", "86401"],
                &["--seconds"],
                &["--stay", "--seconds", "2"],
                &["--desktop", "--desktop"],
                &["--unknown"],
            ] {
                assert!(parse_options(args(values)).is_err());
            }
        }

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
