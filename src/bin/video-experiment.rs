#[cfg(windows)]
#[path = "../desktop_layout.rs"]
mod desktop_layout;
#[cfg(windows)]
#[path = "../desktop_order.rs"]
mod desktop_order;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../fit.rs"]
mod fit;
#[cfg(windows)]
#[path = "../fullscreen.rs"]
mod fullscreen;
#[cfg(windows)]
#[path = "../ipc.rs"]
mod ipc;
#[cfg(windows)]
#[path = "../job.rs"]
mod job;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../manual.rs"]
mod manual;
#[cfg(windows)]
#[path = "../monitors.rs"]
mod monitors;
#[cfg(windows)]
#[path = "../power.rs"]
mod power;
#[cfg(windows)]
#[path = "../process_cleanup.rs"]
mod process_cleanup;
#[cfg(windows)]
#[path = "../recovery.rs"]
mod recovery;
#[cfg(windows)]
#[path = "../session_lock.rs"]
mod session_lock;
#[cfg(windows)]
#[path = "../timing.rs"]
mod timing;
#[cfg(windows)]
#[path = "../volume.rs"]
mod volume;
// Bounded video embedding experiment; this is not the final wallpaper engine.
#[cfg(windows)]
mod experiment {
    use crate::{
        desktop_layout, desktop_order, fit::Fit, fullscreen, ipc, job::Job, manual, monitors,
        power, process_cleanup, recovery, session_lock, timing, volume,
    };
    use std::{
        env,
        path::PathBuf,
        process::{Child, Command, Stdio},
        ptr, thread,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::{HWND, RECT},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, DispatchMessageW, FindWindowExW, FindWindowW,
            GetClientRect, GetParent, GetShellWindow, GetWindow, GetWindowThreadProcessId,
            IsWindow, IsWindowVisible, PeekMessageW, SendMessageTimeoutW, SetWindowPos,
            TranslateMessage, GW_HWNDPREV, MSG, PM_REMOVE, SMTO_ABORTIFHUNG, SWP_NOACTIVATE,
            SWP_NOZORDER, SWP_SHOWWINDOW, WS_CHILD, WS_DISABLED, WS_EX_TRANSPARENT,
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
    struct Player(Child);
    impl Drop for Player {
        fn drop(&mut self) {
            process_cleanup::terminate(&mut self.0);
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
        prepare_raised_desktop: bool,
        seconds: Option<u64>,
        simulate_loss: bool,
        pause_fullscreen: bool,
        pause_maximized: bool,
        pause_on_battery: bool,
        fast_rendering: bool,
        audio_volume: u8,
        notify_ready: bool,
        manual: Option<bool>,
        fit: Fit,
        monitor: Option<String>,
    }
    fn parse_options(
        args: impl IntoIterator<Item = std::ffi::OsString>,
    ) -> Result<Options, String> {
        let mut result = Options {
            desktop: false,
            prepare_raised_desktop: false,
            seconds: Some(8),
            simulate_loss: false,
            pause_fullscreen: false,
            pause_maximized: false,
            pause_on_battery: false,
            fast_rendering: false,
            audio_volume: 0,
            notify_ready: false,
            manual: None,
            fit: Fit::default(),
            monitor: None,
        };
        let mut duration_set = false;
        let mut fit_set = false;
        let mut volume_set = false;
        let mut iter = args.into_iter();
        while let Some(arg) = iter.next() {
            if arg == "--desktop" && !result.desktop {
                result.desktop = true;
            } else if arg == "--prepare-raised-desktop" && !result.prepare_raised_desktop {
                result.prepare_raised_desktop = true;
            } else if arg == "--simulate-loss-once" && !result.simulate_loss {
                result.simulate_loss = true;
            } else if arg == "--pause-when-fullscreen" && !result.pause_fullscreen {
                result.pause_fullscreen = true;
            } else if arg == "--pause-when-maximized" && !result.pause_maximized {
                result.pause_maximized = true;
            } else if arg == "--pause-on-battery" && !result.pause_on_battery {
                result.pause_on_battery = true;
            } else if arg == "--fast-rendering" && !result.fast_rendering {
                result.fast_rendering = true;
            } else if arg == "--volume" && !volume_set {
                let value = iter.next().ok_or("--volume needs a value")?;
                result.audio_volume = value
                    .to_str()
                    .and_then(volume::parse)
                    .ok_or("Volume must be 0 to 100")?;
                volume_set = true;
            } else if arg == "--notify-ready" && !result.notify_ready {
                result.notify_ready = true;
            } else if arg == "--manual-control" && result.manual.is_none() {
                let value = iter
                    .next()
                    .ok_or("--manual-control needs running or paused")?;
                result.manual = Some(if value == "running" {
                    false
                } else if value == "paused" {
                    true
                } else {
                    return Err("Invalid manual state".into());
                });
            } else if arg == "--fit" && !fit_set {
                let value = iter.next().ok_or("--fit needs a value")?;
                result.fit = value
                    .to_str()
                    .and_then(Fit::parse)
                    .ok_or("Invalid fit mode")?;
                fit_set = true;
            } else if arg == "--monitor" && result.monitor.is_none() {
                let device = iter.next().ok_or("--monitor needs a device name")?;
                let name = device.into_string().map_err(|_| "Invalid monitor name")?;
                if name.is_empty() {
                    return Err("Monitor name cannot be empty".into());
                }
                result.monitor = Some(name);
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
        if result.desktop && result.monitor.is_some() {
            return Err("Use either --desktop or --monitor".into());
        }
        if result.pause_maximized && !result.pause_fullscreen {
            return Err("--pause-when-maximized requires --pause-when-fullscreen".into());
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
        let manual = options
            .manual
            .map(|initial| manual::Listener::start(std::io::stdin(), initial, options.audio_volume))
            .transpose()
            .map_err(|e| format!("Cannot start manual control: {e}"))?;
        let mut simulate_loss = options.simulate_loss;
        let mut retries = recovery::RetryBudget::default();
        let mut notified = false;
        loop {
            if deadline.is_some_and(|end| Instant::now() >= end) {
                return Err("Playback duration expired while waiting for the desktop".into());
            }
            match session(
                &mpv,
                &video,
                &options,
                deadline,
                &mut simulate_loss,
                &mut notified,
                manual.as_ref(),
            )? {
                SessionEnd::Finished => return Ok(()),
                SessionEnd::DesktopLost { stable } => {
                    let attempts = retries
                        .on_loss(stable)
                        .ok_or_else(desktop_layout::recovery_error)?;
                    eprintln!("Desktop unavailable; retrying ({attempts}/20)");
                    thread::sleep(Duration::from_millis(500));
                }
            }
        }
    }

    enum SessionEnd {
        Finished,
        DesktopLost { stable: bool },
    }
    struct Surface {
        parent: HWND,
        icons: HWND,
        icon_parent: HWND,
        legacy: bool,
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
            let worker =
                FindWindowExW(progman, ptr::null_mut(), worker_class.as_ptr(), ptr::null());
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

    unsafe fn desktop_surface(prepare: bool) -> Result<Option<Surface>, String> {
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
    fn current_placement(
        progman: HWND,
        options: &Options,
    ) -> Result<(monitors::Bounds, Option<fullscreen::Rectangle>), String> {
        if options.monitor.is_none() && !options.desktop {
            return Ok((
                monitors::Bounds {
                    x: 0,
                    y: 0,
                    width: 400,
                    height: 250,
                },
                None,
            ));
        }
        let mut client = RECT::default();
        if unsafe { GetClientRect(progman, &mut client) } == 0 {
            return Err(format!(
                "GetClientRect: {}",
                std::io::Error::last_os_error()
            ));
        }
        if let Some(name) = &options.monitor {
            let display = monitors::enumerate()
                .map_err(|e| format!("Monitor enumeration: {e}"))?
                .into_iter()
                .find(|m| m.name.eq_ignore_ascii_case(name))
                .ok_or_else(|| format!("Monitor not found: {name}"))?;
            let bounds = monitors::relative_to(progman, display.rect)
                .map_err(|e| format!("Monitor coordinates: {e}"))?;
            if !monitors::inside_parent(bounds, client) {
                return Err("Selected monitor is outside the desktop host bounds".into());
            }
            Ok((bounds, Some(fullscreen::Rectangle::from(display.rect))))
        } else {
            let width = client
                .right
                .checked_sub(client.left)
                .filter(|value| *value > 0)
                .ok_or("Desktop has an invalid width")?;
            let height = client
                .bottom
                .checked_sub(client.top)
                .filter(|value| *value > 0)
                .ok_or("Desktop has an invalid height")?;
            Ok((
                monitors::Bounds {
                    x: 0,
                    y: 0,
                    width,
                    height,
                },
                None,
            ))
        }
    }
    fn session(
        mpv: &std::path::Path,
        video: &std::path::Path,
        options: &Options,
        deadline: Option<Instant>,
        simulate_loss: &mut bool,
        notified: &mut bool,
        manual: Option<&manual::Listener>,
    ) -> Result<SessionEnd, String> {
        unsafe {
            let Some(surface) = desktop_surface(options.prepare_raised_desktop)? else {
                return Ok(SessionEnd::DesktopLost { stable: false });
            };
            let progman = surface.parent;
            let icons = surface.icons;
            let (mut placement, mut target_monitor) = match current_placement(progman, options) {
                Ok(value) => value,
                Err(_) if IsWindow(progman) == 0 || IsWindow(icons) == 0 => {
                    return Ok(SessionEnd::DesktopLost { stable: false });
                }
                Err(error) => return Err(error),
            };
            let monitors::Bounds {
                x,
                y,
                width,
                height,
            } = placement;
            let hwnd = CreateWindowExW(
                WS_EX_TRANSPARENT,
                wide("STATIC").as_ptr(),
                ptr::null(),
                WS_CHILD | WS_DISABLED | 0x4,
                x,
                y,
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
                if surface.legacy {
                    ptr::null_mut()
                } else {
                    icons
                },
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            ) == 0
            {
                let error = std::io::Error::last_os_error();
                if IsWindow(hwnd) == 0 || IsWindow(progman) == 0 || IsWindow(icons) == 0 {
                    return Ok(SessionEnd::DesktopLost { stable: false });
                }
                return Err(format!("SetWindowPos: {error}"));
            }
            let (ordered_host, ordered_icons) = if surface.legacy {
                (progman, surface.icon_parent)
            } else {
                (hwnd, icons)
            };
            let icons_above = desktop_order::is_above(ordered_host, ordered_icons, |window| {
                let previous = GetWindow(window, GW_HWNDPREV);
                (!previous.is_null()).then_some(previous)
            });
            if GetParent(hwnd) != progman || !icons_above {
                if IsWindow(hwnd) == 0 || IsWindow(progman) == 0 || IsWindow(icons) == 0 {
                    return Ok(SessionEnd::DesktopLost { stable: false });
                }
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
            let session_monitor = if options.pause_fullscreen {
                Some(
                    session_lock::SessionMonitor::new()
                        .map_err(|e| format!("Session monitoring unavailable: {e}"))?,
                )
            } else {
                None
            };
            let mut pause_controller = None;
            if options.pause_fullscreen
                || options.pause_on_battery
                || options.notify_ready
                || manual.is_some()
            {
                let (server, client) = ipc::connected_pair()
                    .map_err(|e| format!("Cannot create player control pipe: {e}"))?;
                pause_controller = Some(
                    ipc::PauseController::new(client)
                        .map_err(|e| format!("Cannot initialize player control: {e}"))?,
                );
                if options.notify_ready {
                    if let Some(controller) = pause_controller.as_mut() {
                        controller.require_video();
                    }
                }
                command
                    .arg("--input-ipc-client=fd://0")
                    .stdin(Stdio::from(server));
            } else {
                command.stdin(Stdio::null());
            }
            if manual.is_some_and(|state| state.paused()) {
                command.arg("--pause=yes");
            }
            if options.fast_rendering {
                command.arg("--profile=fast");
            }
            let child = command
                .stdout(Stdio::null())
                .args([
                    "--no-config",
                    "--no-osc",
                    "--no-input-default-bindings",
                    "--no-input-terminal",
                    "--stop-screensaver=no",
                    "--keepaspect-window=no",
                    "--loop-file=inf",
                    "--image-display-duration=inf",
                    "--hwdec=auto-safe",
                    "--force-window=yes",
                    "--really-quiet",
                ])
                .args(volume::mpv_args(
                    manual.map_or(options.audio_volume, manual::Listener::volume),
                ))
                .args(options.fit.mpv_args())
                .arg(format!("--wid={wid}"))
                .arg("--")
                .arg(video)
                .spawn()
                .map_err(|e| format!("Cannot start mpv: {e}"))?;
            let mut player = Player(child);
            job.assign(&player.0)?;
            let mut saw_child = false;
            let mut child_seen_at = None;
            let started = Instant::now();
            let mut last_foreground_check = None;
            let mut last_power_check = None;
            let mut last_display_check = Instant::now();
            let mut display_retry = monitors::DisplayRetry::default();
            let mut foreground_reason = if options.pause_fullscreen {
                None
            } else {
                Some(false)
            };
            let mut battery_reason = if options.pause_on_battery {
                None
            } else {
                Some(false)
            };
            if !options.notify_ready {
                println!("Video host size: {width}x{height}; press Ctrl+C to stop.");
            }
            let mut msg: MSG = std::mem::zeroed();
            let mut previous_tick = Instant::now();
            while deadline.is_none_or(|end| Instant::now() < end)
                && IsWindow(hwnd) != 0
                && IsWindow(progman) != 0
                && IsWindow(icons) != 0
                && IsWindow(surface.icon_parent) != 0
            {
                let now = Instant::now();
                if timing::interrupted(previous_tick, now) {
                    if let Some(controller) = pause_controller.as_mut() {
                        controller.after_interruption(now);
                    }
                    display_retry = monitors::DisplayRetry::default();
                    if saw_child {
                        child_seen_at = Some(started.elapsed());
                    }
                }
                previous_tick = now;
                while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if !saw_child
                    && !FindWindowExW(hwnd, ptr::null_mut(), ptr::null(), ptr::null()).is_null()
                {
                    saw_child = true;
                    child_seen_at = Some(started.elapsed());
                }
                if let Some(status) = player.0.try_wait().map_err(|e| format!("mpv wait: {e}"))? {
                    if IsWindow(hwnd) == 0 || IsWindow(progman) == 0 || IsWindow(icons) == 0 {
                        return Ok(SessionEnd::DesktopLost {
                            stable: recovery::stable(child_seen_at, started.elapsed()),
                        });
                    }
                    let detail = pause_controller
                        .as_mut()
                        .and_then(|controller| controller.poll().err());
                    return Err(match detail {
                        Some(error) => {
                            format!("mpv exited early: {status}; player control: {error}")
                        }
                        None => format!("mpv exited early: {status}"),
                    });
                }
                if (options.desktop || options.monitor.is_some())
                    && last_display_check.elapsed() >= Duration::from_secs(2)
                {
                    last_display_check = Instant::now();
                    match current_placement(progman, options) {
                        Ok((next, next_monitor)) => {
                            display_retry.observe(true, started.elapsed());
                            if next != placement {
                                if SetWindowPos(
                                    hwnd,
                                    ptr::null_mut(),
                                    next.x,
                                    next.y,
                                    next.width,
                                    next.height,
                                    SWP_NOACTIVATE | SWP_NOZORDER,
                                ) == 0
                                {
                                    let error = std::io::Error::last_os_error();
                                    if IsWindow(hwnd) == 0
                                        || IsWindow(progman) == 0
                                        || IsWindow(icons) == 0
                                    {
                                        return Ok(SessionEnd::DesktopLost {
                                            stable: recovery::stable(
                                                child_seen_at,
                                                started.elapsed(),
                                            ),
                                        });
                                    }
                                    return Err(format!("Could not resize wallpaper: {error}"));
                                }
                                placement = next;
                            }
                            target_monitor = next_monitor;
                        }
                        Err(error) => {
                            if display_retry.observe(false, started.elapsed()) {
                                return Err(format!("Display did not become available: {error}"));
                            }
                        }
                    }
                }
                if let Some(controller) = pause_controller.as_mut() {
                    if options.pause_fullscreen
                        && last_foreground_check.is_none_or(|last: Instant| {
                            last.elapsed() >= Duration::from_millis(500)
                        })
                    {
                        let foreground = fullscreen::pause_for(
                            fullscreen::observe(),
                            target_monitor,
                            options.pause_maximized,
                        );
                        let lock = session_monitor
                            .as_ref()
                            .map_or(session_lock::LockState::Unknown, |monitor| monitor.state());
                        foreground_reason = session_lock::pause_target(lock, foreground);
                        last_foreground_check = Some(Instant::now());
                    }
                    if options.pause_on_battery
                        && last_power_check
                            .is_none_or(|last: Instant| last.elapsed() >= Duration::from_secs(2))
                    {
                        battery_reason = power::battery_pause(power::observe());
                        last_power_check = Some(Instant::now());
                    }
                    let automatic = power::combine(foreground_reason, battery_reason);
                    let manual_pause = manual.is_some_and(|state| state.paused());
                    controller.set_target(power::combine(automatic, Some(manual_pause)));
                    if let Some(manual) = manual {
                        controller.set_volume(manual.volume());
                    }
                    if let Err(error) = controller.poll() {
                        if IsWindow(hwnd) == 0 || IsWindow(progman) == 0 || IsWindow(icons) == 0 {
                            return Ok(SessionEnd::DesktopLost {
                                stable: recovery::stable(child_seen_at, started.elapsed()),
                            });
                        }
                        return Err(format!("Player pause control failed: {error}"));
                    }
                    if options.notify_ready
                        && !*notified
                        && controller.video_selected() == Some(false)
                    {
                        return Err("Media has no selected video track".into());
                    }
                    if options.notify_ready
                        && !*notified
                        && saw_child
                        && controller.file_loaded()
                        && controller.video_selected() == Some(true)
                    {
                        use std::io::Write;
                        let mut stdout = std::io::stdout().lock();
                        stdout
                            .write_all(b"R")
                            .and_then(|_| stdout.flush())
                            .map_err(|e| format!("Could not report readiness: {e}"))?;
                        *notified = true;
                    }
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
                return Ok(SessionEnd::DesktopLost {
                    stable: !timing::interrupted(previous_tick, Instant::now())
                        && recovery::stable(child_seen_at, started.elapsed()),
                });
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
                    prepare_raised_desktop: false,
                    seconds: Some(8),
                    simulate_loss: false,
                    pause_fullscreen: false,
                    pause_maximized: false,
                    pause_on_battery: false,
                    fast_rendering: false,
                    audio_volume: 0,
                    notify_ready: false,
                    manual: None,
                    fit: Fit::default(),
                    monitor: None
                }
            );
            assert_eq!(
                parse_options(args(&["--desktop", "--seconds", "12"])).unwrap(),
                Options {
                    desktop: true,
                    prepare_raised_desktop: false,
                    seconds: Some(12),
                    simulate_loss: false,
                    pause_fullscreen: false,
                    pause_maximized: false,
                    pause_on_battery: false,
                    fast_rendering: false,
                    audio_volume: 0,
                    notify_ready: false,
                    manual: None,
                    fit: Fit::default(),
                    monitor: None
                }
            );
            assert_eq!(parse_options(args(&["--stay"])).unwrap().seconds, None);
            assert!(
                parse_options(args(&["--prepare-raised-desktop"]))
                    .unwrap()
                    .prepare_raised_desktop
            );
            assert_eq!(
                parse_options(args(&["--monitor", "DISPLAY"]))
                    .unwrap()
                    .monitor
                    .as_deref(),
                Some("DISPLAY")
            );
            assert!(
                parse_options(args(&["--pause-when-fullscreen"]))
                    .unwrap()
                    .pause_fullscreen
            );
            assert!(
                parse_options(args(&["--pause-when-fullscreen", "--pause-when-maximized"]))
                    .unwrap()
                    .pause_maximized
            );
            assert!(
                parse_options(args(&["--pause-on-battery"]))
                    .unwrap()
                    .pause_on_battery
            );
            assert!(
                parse_options(args(&["--fast-rendering"]))
                    .unwrap()
                    .fast_rendering
            );
            assert_eq!(
                parse_options(args(&["--volume", "25"]))
                    .unwrap()
                    .audio_volume,
                25
            );
            assert_eq!(
                parse_options(args(&["--manual-control", "paused"]))
                    .unwrap()
                    .manual,
                Some(true)
            );
            assert_eq!(
                parse_options(args(&["--fit", "fill"])).unwrap().fit,
                Fit::Fill
            );
            assert_eq!(
                parse_options(args(&["--fit", "stretch"])).unwrap().fit,
                Fit::Stretch
            );
            for values in [
                &["--seconds", "0"][..],
                &["--seconds", "86401"],
                &["--seconds"],
                &["--stay", "--seconds", "2"],
                &["--desktop", "--desktop"],
                &["--prepare-raised-desktop", "--prepare-raised-desktop"],
                &["--unknown"],
                &["--pause-on-battery", "--pause-on-battery"],
                &["--fast-rendering", "--fast-rendering"],
                &["--volume"],
                &["--volume", "101"],
                &["--volume", "0", "--volume", "1"],
                &["--pause-when-maximized"],
                &[
                    "--pause-when-fullscreen",
                    "--pause-when-maximized",
                    "--pause-when-maximized",
                ],
                &["--notify-ready", "--notify-ready"],
                &["--manual-control"],
                &["--manual-control", "bad"],
                &["--manual-control", "running", "--manual-control", "paused"],
                &["--fit", "bad"],
                &["--fit"],
                &["--fit", "fit", "--fit", "fill"],
                &["--monitor"],
                &["--monitor", "one", "--desktop"],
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
