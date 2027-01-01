//! Experimental WebView2 preview for a local HTML file and its sibling assets.
#[cfg(windows)]
#[path = "../desktop_order.rs"]
mod desktop_order;
#[cfg(windows)]
#[path = "../desktop_surface.rs"]
mod desktop_surface;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../fullscreen.rs"]
mod fullscreen;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../monitors.rs"]
mod monitors;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../pause_report.rs"]
mod pause_report;
#[cfg(windows)]
#[path = "../power.rs"]
mod power;
#[cfg(windows)]
#[path = "../recovery.rs"]
mod recovery;
#[cfg(windows)]
#[path = "../session_lock.rs"]
mod session_lock;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../startup_timeout.rs"]
mod startup_timeout;
#[cfg(windows)]
#[path = "../timing.rs"]
mod timing;
#[cfg(windows)]
#[path = "../web_snapshot.rs"]
mod web_snapshot;
#[cfg(windows)]
mod preview {
    use crate::{
        desktop_order, desktop_surface, fullscreen, monitors, power, recovery, session_lock,
        startup_timeout, timing, web_snapshot,
    };
    use std::{
        cell::{Cell, RefCell},
        env, fs,
        io::{self, Read, Write},
        path::{Path, PathBuf},
        ptr,
        rc::Rc,
        sync::{
            atomic::{AtomicU8, Ordering},
            Arc,
        },
        thread,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::{HWND, RECT, WAIT_FAILED},
        System::{
            Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
            LibraryLoader::GetModuleHandleW,
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, DispatchMessageW, GetClientRect, GetParent, GetWindow,
            IsWindow, MsgWaitForMultipleObjectsEx, PeekMessageW, SetWindowPos, TranslateMessage,
            CW_USEDEFAULT, GW_HWNDPREV, MSG, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, WM_QUIT,
            WS_CHILD, WS_DISABLED, WS_EX_TRANSPARENT, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        },
    };
    use windows_webview::{
        EnvironmentOptions, HostResourceAccessKind, PermissionState, WebViewHost,
    };

    const ORIGIN: &str = "https://wallpaper.invalid/";
    const STARTUP_TIMEOUT: Duration = startup_timeout::WEB_HOST;
    type CaptureResult = Rc<RefCell<Option<(u64, Result<String, String>)>>>;
    #[cfg(feature = "ci-test-hooks")]
    type DelayedCapture = Rc<RefCell<Option<(Instant, u64, Result<String, String>)>>>;
    type DecodeTask = (
        std::sync::mpsc::Receiver<Result<web_snapshot::Pixels, String>>,
        Instant,
        u64,
    );

    fn snapshot_failure(
        reason: String,
        announced: bool,
        failed_for_current_pause: &mut bool,
    ) -> Result<(), String> {
        if !announced {
            return Err(format!("Could not pause web wallpaper: {reason}"));
        }
        *failed_for_current_pause = true;
        eprintln!("WALLPAPER_WARNING: Could not pause web wallpaper; playback continues: {reason}");
        Ok(())
    }

    fn defer_desktop_visibility(desktop: bool, notify_ready: bool, announced: bool) -> bool {
        desktop && notify_ready && !announced
    }

    fn refresh_web_timers(
        now: Instant,
        ready: bool,
        startup_deadline: &mut Instant,
        pause_requested_at: &mut Option<Instant>,
        capture_requested_at: &mut Option<Instant>,
        decode_started_at: Option<&mut Instant>,
    ) {
        if !ready {
            *startup_deadline = now + STARTUP_TIMEOUT;
        }
        for started in [pause_requested_at, capture_requested_at] {
            if started.is_some() {
                *started = Some(now);
            }
        }
        if let Some(started) = decode_started_at {
            *started = now;
        }
    }

    fn refresh_stability(
        ready_at: &mut Option<Duration>,
        observed_until: Duration,
        resumed_at: Duration,
    ) {
        if ready_at.is_some() && !recovery::stable(*ready_at, observed_until) {
            *ready_at = Some(resumed_at);
        }
    }

    fn encode_segment(value: &str) -> String {
        let mut result = String::new();
        for byte in value.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
                result.push(char::from(byte));
            } else {
                use std::fmt::Write;
                let _ = write!(result, "%{byte:02X}");
            }
        }
        result
    }

    fn ordinary_component(component: &str, drive: bool) -> bool {
        let name = component
            .split('.')
            .next()
            .unwrap_or("")
            .to_ascii_uppercase();
        let reserved = matches!(
            name.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || ["COM", "LPT"].iter().any(|prefix| {
            name.strip_prefix(prefix).is_some_and(|suffix| {
                matches!(
                    suffix,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        });
        component != "."
            && component != ".."
            && !component.ends_with([' ', '.'])
            && !component
                .chars()
                .any(|c| c.is_control() || matches!(c, '/' | '*' | '?' | '"' | '<' | '>' | '|'))
            && (drive || !component.contains(':'))
            && !reserved
    }

    // WebView2 folder mapping does not reliably resolve Windows verbatim paths.
    // Only remove the prefix when ordinary Win32 parsing preserves every component.
    fn webview_folder(value: &str) -> Result<String, String> {
        let Some(rest) = value.strip_prefix(r"\\?\") else {
            return Ok(value.to_owned());
        };
        let bytes = rest.as_bytes();
        let ordinary = if bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && bytes[2] == b'\\'
        {
            rest.to_owned()
        } else if rest
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("UNC\\"))
        {
            let mut parts = rest[4..].split('\\');
            if parts.next().is_none_or(str::is_empty) || parts.next().is_none_or(str::is_empty) {
                return Err("This HTML folder path is not supported by WebView2 mapping.".into());
            }
            format!(r"\\{}", &rest[4..])
        } else {
            return Err("This HTML folder path is not supported by WebView2 mapping.".into());
        };
        let components: Vec<_> = ordinary.split('\\').collect();
        for (index, component) in components.iter().enumerate() {
            if component.is_empty() {
                if index != components.len() - 1 && !(ordinary.starts_with(r"\\") && index < 2) {
                    return Err("This HTML folder needs a Windows verbatim path that WebView2 cannot safely map.".into());
                }
                continue;
            }
            let drive = index == 0
                && component.len() == 2
                && component.as_bytes()[0].is_ascii_alphabetic()
                && component.as_bytes()[1] == b':';
            if !ordinary_component(component, drive) {
                return Err("This HTML folder needs a Windows verbatim path that WebView2 cannot safely map.".into());
            }
        }
        Ok(ordinary)
    }

    fn local_page(path: &Path) -> Result<(String, String), String> {
        let path =
            std::path::absolute(path).map_err(|e| format!("Cannot resolve HTML path: {e}"))?;
        if !path.is_file()
            || !path
                .extension()
                .and_then(|value| value.to_str())
                .is_some_and(|value| {
                    value.eq_ignore_ascii_case("html") || value.eq_ignore_ascii_case("htm")
                })
        {
            return Err("Choose an existing .html or .htm file.".into());
        }
        let parent = path
            .parent()
            .and_then(Path::to_str)
            .ok_or("HTML folder must have a Unicode path.")?;
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .ok_or("HTML filename must be Unicode.")?;
        if parent.starts_with(r"\\?\") && !ordinary_component(name, false) {
            return Err(
                "This HTML filename needs a Windows verbatim path that WebView2 cannot safely map."
                    .into(),
            );
        }
        Ok((
            webview_folder(parent)?,
            format!("{ORIGIN}{}", encode_segment(name)),
        ))
    }

    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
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
    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(Some(0)).collect()
    }
    fn error(value: impl std::fmt::Display) -> String {
        value.to_string()
    }

    #[derive(Debug, PartialEq, Eq)]
    struct Options {
        seconds: Option<u64>,
        desktop: bool,
        monitor: Option<String>,
        notify_ready: bool,
        pause_fullscreen: bool,
        pause_maximized: bool,
        pause_battery: bool,
    }

    fn options(args: impl IntoIterator<Item = std::ffi::OsString>) -> Result<Options, String> {
        let mut seconds = None;
        let mut desktop = false;
        let mut stay = false;
        let mut monitor = None;
        let mut notify_ready = false;
        let mut pause_fullscreen = false;
        let mut pause_maximized = false;
        let mut pause_battery = false;
        let mut args = args.into_iter();
        while let Some(value) = args.next() {
            if value == "--desktop" && !desktop {
                desktop = true;
            } else if value == "--stay" && !stay {
                stay = true;
            } else if value == "--notify-ready" && !notify_ready {
                notify_ready = true;
            } else if value == "--pause-when-fullscreen" && !pause_fullscreen {
                pause_fullscreen = true;
            } else if value == "--pause-when-maximized" && !pause_maximized {
                pause_maximized = true;
            } else if value == "--pause-on-battery" && !pause_battery {
                pause_battery = true;
            } else if value == "--monitor" && monitor.is_none() {
                let name = args.next().ok_or("Missing monitor name.")?;
                let name = name
                    .into_string()
                    .map_err(|_| "Monitor name must be Unicode.")?;
                if name.is_empty() || name.starts_with("--") {
                    return Err("Invalid monitor name.".into());
                }
                monitor = Some(name);
            } else if seconds.is_none() {
                seconds = Some(
                    value
                        .to_str()
                        .ok_or("Invalid duration")?
                        .parse::<u64>()
                        .map_err(|_| "Invalid duration")?,
                );
            } else {
                return Err("Unexpected or repeated option.".into());
            }
        }
        if stay && seconds.is_some() {
            return Err("Use a duration or --stay, not both.".into());
        }
        if pause_maximized && !pause_fullscreen {
            return Err("Maximized-window pause requires fullscreen monitoring.".into());
        }
        if (pause_fullscreen || pause_battery) && !(desktop || monitor.is_some()) {
            return Err("Automatic pause is available only in desktop mode.".into());
        }
        let seconds = if stay {
            None
        } else {
            Some(seconds.unwrap_or(15))
        };
        if seconds.is_some_and(|seconds| !(1..=60).contains(&seconds)) {
            return Err("Duration must be 1–60 seconds.".into());
        }
        Ok(Options {
            seconds,
            desktop: desktop || monitor.is_some(),
            monitor,
            notify_ready,
            pause_fullscreen,
            pause_maximized,
            pause_battery,
        })
    }

    pub fn run() -> Result<(), String> {
        let mut args = env::args_os().skip(1);
        let page = PathBuf::from(args.next().ok_or(
            "Usage: web-experiment <page.html> <profile-directory> [seconds|--stay] [--desktop|--monitor name] [--notify-ready] [--pause-when-fullscreen] [--pause-when-maximized] [--pause-on-battery]",
        )?);
        let profile = PathBuf::from(args.next().ok_or(
            "Usage: web-experiment <page.html> <profile-directory> [seconds|--stay] [--desktop|--monitor name] [--notify-ready] [--pause-when-fullscreen] [--pause-when-maximized] [--pause-on-battery]",
        )?);
        let options = options(args)?;
        let seconds = options.seconds;
        // 0 = running, 1 = paused, 2 = stop. The input worker never touches COM.
        let control = Arc::new(AtomicU8::new(0));
        if seconds.is_none() {
            let input_control = Arc::clone(&control);
            thread::Builder::new()
                .name("web-stop-input".into())
                .spawn(move || {
                    let mut input = io::stdin();
                    let mut buffer = [0; 128];
                    loop {
                        match input.read(&mut buffer) {
                            Ok(0) => break,
                            Ok(n) => {
                                for byte in &buffer[..n] {
                                    match byte {
                                        b'P' => input_control.store(1, Ordering::Release),
                                        b'R' => input_control.store(0, Ordering::Release),
                                        b'Q' => {
                                            input_control.store(2, Ordering::Release);
                                            return;
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                            Err(_) => break,
                        }
                    }
                    input_control.store(2, Ordering::Release);
                })
                .map_err(error)?;
        }
        let (folder, url) = local_page(&page)?;
        let profile = std::path::absolute(profile).map_err(error)?;
        fs::create_dir_all(&profile).map_err(error)?;
        let profile = profile
            .to_str()
            .ok_or("Profile folder must have a Unicode path.")?
            .to_string();
        let result = unsafe { CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) };
        if result < 0 {
            return Err(format!("Cannot initialize COM: 0x{:08x}", result as u32));
        }
        let _com = Com;
        let mut budget = recovery::RetryBudget::default();
        let mut announced = false;
        let mut end = None;
        loop {
            if control.load(Ordering::Acquire) == 2
                || end.is_some_and(|deadline| Instant::now() >= deadline)
            {
                return Ok(());
            }
            match session(
                &options,
                &control,
                &folder,
                &url,
                &profile,
                &mut announced,
                &mut end,
            )? {
                SessionEnd::Finished => return Ok(()),
                SessionEnd::DesktopLost { stable } => {
                    if budget.on_loss(stable).is_none() {
                        return Err("Desktop did not recover after 20 attempts.".into());
                    }
                    // Bound the wait so parent shutdown and timed sessions remain responsive.
                    for _ in 0..10 {
                        if control.load(Ordering::Acquire) == 2
                            || end.is_some_and(|deadline| Instant::now() >= deadline)
                        {
                            return Ok(());
                        }
                        thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        }
    }

    enum SessionEnd {
        Finished,
        DesktopLost { stable: bool },
    }

    fn surface_lost(surface: &desktop_surface::Surface) -> bool {
        unsafe { IsWindow(surface.parent) == 0 || IsWindow(surface.icons) == 0 }
    }

    fn current_placement(
        surface: Option<&desktop_surface::Surface>,
        monitor: &Option<String>,
    ) -> Result<(monitors::Bounds, Option<fullscreen::Rectangle>), String> {
        let mut desktop_bounds = RECT::default();
        if let Some(surface) = surface {
            if unsafe { GetClientRect(surface.parent, &mut desktop_bounds) } == 0
                || desktop_bounds.right <= 0
                || desktop_bounds.bottom <= 0
            {
                return Err("Desktop dimensions are unavailable.".into());
            }
        }
        let mut target_monitor = None;
        let placement = if let (Some(surface), Some(name)) = (surface, monitor) {
            let display = monitors::enumerate()
                .map_err(error)?
                .into_iter()
                .find(|item| item.name.eq_ignore_ascii_case(name))
                .ok_or_else(|| format!("Monitor not found: {name}"))?;
            target_monitor = Some(fullscreen::Rectangle::from(display.rect));
            let bounds = monitors::relative_to(surface.parent, display.rect).map_err(error)?;
            if !monitors::inside_parent(bounds, desktop_bounds) {
                return Err("Selected monitor is outside the desktop host bounds.".into());
            }
            bounds
        } else {
            monitors::Bounds {
                x: 0,
                y: 0,
                width: desktop_bounds.right,
                height: desktop_bounds.bottom,
            }
        };
        Ok((placement, target_monitor))
    }

    fn session(
        options: &Options,
        control: &AtomicU8,
        folder: &str,
        url: &str,
        profile: &str,
        announced: &mut bool,
        end: &mut Option<Instant>,
    ) -> Result<SessionEnd, String> {
        let desktop = options.desktop;
        let monitor = &options.monitor;
        let pause_fullscreen = options.pause_fullscreen;
        let pause_maximized = options.pause_maximized;
        let pause_battery = options.pause_battery;
        let seconds = options.seconds;
        let notify_ready = options.notify_ready;
        let mut defer_initial_show = defer_desktop_visibility(desktop, notify_ready, *announced);
        let surface = if desktop {
            let Some(surface) = (unsafe { desktop_surface::locate(true)? }) else {
                return Ok(SessionEnd::DesktopLost { stable: false });
            };
            Some(surface)
        } else {
            None
        };
        let (mut placement, mut target_monitor) = match current_placement(surface.as_ref(), monitor)
        {
            Ok(value) => value,
            Err(_) if surface.as_ref().is_some_and(surface_lost) => {
                return Ok(SessionEnd::DesktopLost { stable: false });
            }
            Err(error) => return Err(error),
        };
        let window = unsafe {
            CreateWindowExW(
                if desktop { WS_EX_TRANSPARENT } else { 0 },
                wide("STATIC").as_ptr(),
                wide("Rust wallpaper web experiment").as_ptr(),
                if desktop {
                    WS_CHILD | WS_DISABLED
                } else {
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE
                },
                if desktop { placement.x } else { CW_USEDEFAULT },
                if desktop { placement.y } else { CW_USEDEFAULT },
                if desktop { placement.width } else { 800 },
                if desktop { placement.height } else { 600 },
                surface
                    .as_ref()
                    .map_or(ptr::null_mut(), |value| value.parent),
                ptr::null_mut(),
                GetModuleHandleW(ptr::null()),
                ptr::null(),
            )
        };
        if window.is_null() {
            if surface.as_ref().is_some_and(surface_lost) {
                return Ok(SessionEnd::DesktopLost { stable: false });
            }
            return Err(format!(
                "Cannot create preview window: {}",
                io::Error::last_os_error()
            ));
        }
        let _window = Window(window);
        let session_monitor = if pause_fullscreen {
            Some(
                session_lock::SessionMonitor::new()
                    .map_err(|e| format!("Session monitoring unavailable: {e}"))?,
            )
        } else {
            None
        };
        if let Some(surface) = &surface {
            let insert_after = if surface.legacy {
                ptr::null_mut()
            } else {
                surface.icons
            };
            if unsafe {
                SetWindowPos(
                    window,
                    insert_after,
                    placement.x,
                    placement.y,
                    placement.width,
                    placement.height,
                    SWP_NOACTIVATE
                        | if defer_initial_show {
                            0
                        } else {
                            SWP_SHOWWINDOW
                        },
                )
            } == 0
            {
                if surface_lost(surface) {
                    return Ok(SessionEnd::DesktopLost { stable: false });
                }
                return Err(format!(
                    "Cannot position web wallpaper: {}",
                    io::Error::last_os_error()
                ));
            }
            let (host, icons) = if surface.legacy {
                (surface.parent, surface.icon_parent)
            } else {
                (window, surface.icons)
            };
            let ordered = desktop_order::is_above(host, icons, |item| {
                let previous = unsafe { GetWindow(item, GW_HWNDPREV) };
                (!previous.is_null()).then_some(previous)
            });
            if unsafe { GetParent(window) } != surface.parent || !ordered {
                if surface_lost(surface) {
                    return Ok(SessionEnd::DesktopLost { stable: false });
                }
                return Err("Web wallpaper is not below the desktop icon view.".into());
            }
        }
        let host: Rc<RefCell<Option<WebViewHost>>> = Rc::new(RefCell::new(None));
        let ready = Rc::new(Cell::new(false));
        let failure: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let result_host = Rc::clone(&host);
        let result_ready = Rc::clone(&ready);
        let result_failure = Rc::clone(&failure);
        let initial_controller_hidden = defer_initial_show;
        let folder = folder.to_owned();
        let url = url.to_owned();
        let creation = WebViewHost::builder()
            .environment_options(
                EnvironmentOptions::new()
                    .user_data_folder(profile)
                    .additional_browser_arguments("--mute-audio"),
            )
            .create_for_hwnd(window, move |result| {
                let setup = || -> Result<WebViewHost, String> {
                    let host = result.map_err(|e| format!("Could not create WebView2: {e}"))?;
                    let web = host.webview();
                    let settings = web
                        .settings()
                        .map_err(|e| format!("Could not read WebView2 settings: {e}"))?;
                    settings
                        .set_web_message_enabled(false)
                        .map_err(|e| format!("Could not configure web messages: {e}"))?;
                    settings
                        .set_host_objects_allowed(false)
                        .map_err(|e| format!("Could not configure host objects: {e}"))?;
                    settings
                        .set_default_script_dialogs_enabled(false)
                        .map_err(|e| format!("Could not configure script dialogs: {e}"))?;
                    settings
                        .set_dev_tools_enabled(false)
                        .map_err(|e| format!("Could not configure developer tools: {e}"))?;
                    settings
                        .set_default_context_menus_enabled(false)
                        .map_err(|e| format!("Could not configure context menus: {e}"))?;
                    web.set_virtual_host_name_to_folder_mapping(
                        "wallpaper.invalid",
                        &folder,
                        HostResourceAccessKind::Deny,
                    )
                    .map_err(|e| format!("Could not map the local web folder: {e}"))?;
                    let denied = Rc::clone(&result_failure);
                    host.retain(
                        web.on_navigation_starting(move |event| {
                            if !event.uri().starts_with(ORIGIN) && event.set_cancel(true).is_err() {
                                *denied.borrow_mut() =
                                    Some("Could not cancel external navigation.".into());
                            }
                        })
                        .map_err(|e| format!("Could not monitor navigation starts: {e}"))?,
                    );
                    let loaded = Rc::clone(&result_ready);
                    let navigation_failure = Rc::clone(&result_failure);
                    host.retain(
                        web.on_navigation_completed(move |event| {
                            if event.is_success() {
                                loaded.set(true);
                            } else {
                                *navigation_failure.borrow_mut() =
                                    Some("HTML navigation failed.".into());
                            }
                        })
                        .map_err(|e| format!("Could not monitor navigation completion: {e}"))?,
                    );
                    let popup_failure = Rc::clone(&result_failure);
                    host.retain(
                        web.on_new_window_requested(move |event| {
                            if event.set_handled(true).is_err() {
                                *popup_failure.borrow_mut() =
                                    Some("Could not block a new window.".into());
                            }
                        })
                        .map_err(|e| format!("Could not monitor new windows: {e}"))?,
                    );
                    let permission_failure = Rc::clone(&result_failure);
                    host.retain(
                        web.on_permission_requested(move |event| {
                            if event.set_state(PermissionState::Deny).is_err() {
                                *permission_failure.borrow_mut() =
                                    Some("Could not deny a permission request.".into());
                            }
                        })
                        .map_err(|e| format!("Could not monitor permission requests: {e}"))?,
                    );
                    let download_failure = Rc::clone(&result_failure);
                    host.retain(
                        web.on_download_starting(move |event| {
                            if event.set_cancel(true).is_err() {
                                *download_failure.borrow_mut() =
                                    Some("Could not cancel a download.".into());
                            }
                        })
                        .map_err(|e| format!("Could not monitor downloads: {e}"))?,
                    );
                    host.controller()
                        .set_bounds(0, 0, 784, 561)
                        .map_err(|e| format!("Could not size the WebView2 controller: {e}"))?;
                    if initial_controller_hidden {
                        host.controller()
                            .set_visible(false)
                            .map_err(|e| format!("Could not hide the WebView2 controller: {e}"))?;
                    }
                    web.navigate(&url)
                        .map_err(|e| format!("Could not start HTML navigation: {e}"))?;
                    Ok(host)
                };
                match setup() {
                    Ok(host) => *result_host.borrow_mut() = Some(host),
                    Err(e) => *result_failure.borrow_mut() = Some(e),
                }
            });
        if let Err(error_value) = creation {
            if surface.as_ref().is_some_and(surface_lost)
                || (desktop && unsafe { IsWindow(window) } == 0)
            {
                return Ok(SessionEnd::DesktopLost { stable: false });
            }
            return Err(format!(
                "Could not start WebView2 initialization: {error_value}"
            ));
        }
        let mut startup_deadline = Instant::now() + STARTUP_TIMEOUT;
        let session_started = Instant::now();
        let mut ready_at: Option<Duration> = None;
        let mut last_bounds = None;
        let mut pause_reporter = crate::pause_report::Reporter::default();
        let applied_pause = Rc::new(Cell::new(false));
        let pause_in_flight = Rc::new(Cell::new(false));
        let mut pause_requested_at: Option<Instant> = None;
        let mut controller_hidden = false;
        let capture_in_flight = Rc::new(Cell::new(false));
        let capture_result: CaptureResult = Rc::new(RefCell::new(None));
        #[cfg(feature = "ci-test-hooks")]
        let delayed_capture: DelayedCapture = Rc::new(RefCell::new(None));
        #[cfg(feature = "ci-test-hooks")]
        let mut delay_injected = false;
        let mut capture_requested_at: Option<Instant> = None;
        let mut capture_timed_out = false;
        let mut decoding: Option<DecodeTask> = None;
        let mut snapshot: Option<web_snapshot::Snapshot> = None;
        let mut last_display_check = Instant::now();
        let mut previous_tick = Instant::now();
        let mut display_retry = monitors::DisplayRetry::default();
        let mut last_foreground_check: Option<Instant> = None;
        let mut last_power_check: Option<Instant> = None;
        let mut foreground_reason = if pause_fullscreen { None } else { Some(false) };
        let mut battery_reason = if pause_battery { None } else { Some(false) };
        let mut desired_pause = false;
        let mut snapshot_failed = false;
        let mut pause_epoch = 0u64;
        let mut previous_pause = false;
        loop {
            if control.load(Ordering::Acquire) == 2 {
                break;
            }
            let mut message = MSG::default();
            while unsafe { PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
                if message.message == WM_QUIT {
                    *end = Some(Instant::now());
                    break;
                }
                unsafe {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            #[cfg(feature = "ci-test-hooks")]
            if delayed_capture
                .borrow()
                .as_ref()
                .is_some_and(|(when, _, _)| Instant::now() >= *when)
            {
                let (_, epoch, result) = delayed_capture
                    .borrow_mut()
                    .take()
                    .expect("delayed capture exists");
                *capture_result.borrow_mut() = Some((epoch, result));
                capture_in_flight.set(false);
            }
            if ready.get() && ready_at.is_none() {
                ready_at = Some(session_started.elapsed());
            }
            let now = Instant::now();
            if timing::interrupted(previous_tick, now) {
                display_retry = monitors::DisplayRetry::default();
                refresh_stability(
                    &mut ready_at,
                    previous_tick.saturating_duration_since(session_started),
                    session_started.elapsed(),
                );
                refresh_web_timers(
                    now,
                    ready.get(),
                    &mut startup_deadline,
                    &mut pause_requested_at,
                    &mut capture_requested_at,
                    decoding.as_mut().map(|(_, started, _)| started),
                );
            }
            previous_tick = now;
            if desktop
                && (unsafe { IsWindow(window) } == 0 || surface.as_ref().is_some_and(surface_lost))
            {
                return Ok(SessionEnd::DesktopLost {
                    stable: recovery::stable(ready_at, session_started.elapsed()),
                });
            }
            if let Some(error) = failure.borrow_mut().take() {
                return Err(error);
            }
            if desktop && last_display_check.elapsed() >= Duration::from_secs(2) {
                last_display_check = now;
                match current_placement(surface.as_ref(), monitor) {
                    Ok((next, next_monitor)) => {
                        display_retry.observe(true, session_started.elapsed());
                        if next != placement {
                            if unsafe {
                                SetWindowPos(
                                    window,
                                    ptr::null_mut(),
                                    next.x,
                                    next.y,
                                    next.width,
                                    next.height,
                                    SWP_NOACTIVATE | SWP_NOZORDER,
                                )
                            } == 0
                            {
                                if surface.as_ref().is_some_and(surface_lost)
                                    || unsafe { IsWindow(window) } == 0
                                {
                                    return Ok(SessionEnd::DesktopLost {
                                        stable: recovery::stable(
                                            ready_at,
                                            session_started.elapsed(),
                                        ),
                                    });
                                }
                                return Err(format!(
                                    "Cannot resize web wallpaper: {}",
                                    io::Error::last_os_error()
                                ));
                            }
                            if let Some(frame) = snapshot.as_ref() {
                                let layered = surface.as_ref().is_some_and(|item| !item.legacy);
                                let (x, y) = if layered { (next.x, next.y) } else { (0, 0) };
                                if let Err(error) = frame.resize(x, y, next.width, next.height) {
                                    if surface.as_ref().is_some_and(surface_lost)
                                        || unsafe { IsWindow(window) } == 0
                                    {
                                        return Ok(SessionEnd::DesktopLost {
                                            stable: recovery::stable(
                                                ready_at,
                                                session_started.elapsed(),
                                            ),
                                        });
                                    }
                                    return Err(error);
                                }
                            }
                            placement = next;
                        }
                        target_monitor = next_monitor;
                    }
                    Err(error) => {
                        if display_retry.observe(false, session_started.elapsed()) {
                            return Err(format!("Display did not become available: {error}"));
                        }
                    }
                }
            }
            if !pause_in_flight.get() {
                pause_requested_at = None;
            } else if pause_requested_at
                .is_some_and(|when| when.elapsed() >= Duration::from_secs(10))
            {
                return Err("Web playback state change timed out.".into());
            }
            if !capture_in_flight.get() {
                capture_requested_at = None;
            } else if capture_requested_at
                .is_some_and(|when| when.elapsed() >= Duration::from_secs(10))
            {
                capture_requested_at = None;
                capture_timed_out = true;
            }
            if unsafe { IsWindow(window) } == 0 {
                break;
            }
            if defer_initial_show && ready.get() {
                if unsafe {
                    SetWindowPos(
                        window,
                        ptr::null_mut(),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_SHOWWINDOW,
                    )
                } == 0
                {
                    if surface.as_ref().is_some_and(surface_lost)
                        || unsafe { IsWindow(window) } == 0
                    {
                        return Ok(SessionEnd::DesktopLost {
                            stable: recovery::stable(ready_at, session_started.elapsed()),
                        });
                    }
                    return Err(format!(
                        "Cannot show web wallpaper: {}",
                        io::Error::last_os_error()
                    ));
                }
                let host = host.borrow();
                host.as_ref()
                    .ok_or("WebView2 reported readiness before its host was available.")?
                    .controller()
                    .set_visible(true)
                    .map_err(|e| format!("Could not show the WebView2 controller: {e}"))?;
                defer_initial_show = false;
            }
            if let Some(host) = host.borrow().as_ref() {
                if controller_hidden && !pause_in_flight.get() && !applied_pause.get() {
                    host.controller().set_visible(true).map_err(error)?;
                    controller_hidden = false;
                    snapshot.take();
                }
                let mut bounds = RECT::default();
                if unsafe { GetClientRect(window, &mut bounds) } != 0
                    && bounds.right > 0
                    && bounds.bottom > 0
                    && last_bounds != Some((bounds.right, bounds.bottom))
                {
                    host.controller()
                        .set_bounds(0, 0, bounds.right, bounds.bottom)
                        .map_err(error)?;
                    last_bounds = Some((bounds.right, bounds.bottom));
                }
                if pause_fullscreen
                    && last_foreground_check
                        .is_none_or(|last| last.elapsed() >= Duration::from_millis(500))
                {
                    let foreground = fullscreen::pause_for(
                        fullscreen::observe(),
                        target_monitor,
                        pause_maximized,
                    );
                    let lock = session_monitor
                        .as_ref()
                        .map_or(session_lock::LockState::Unknown, |monitor| monitor.state());
                    foreground_reason = session_lock::pause_target(lock, foreground);
                    last_foreground_check = Some(Instant::now());
                }
                if pause_battery
                    && last_power_check.is_none_or(|last| last.elapsed() >= Duration::from_secs(2))
                {
                    battery_reason = power::battery_pause(power::observe());
                    last_power_check = Some(Instant::now());
                }
                let automatic = power::combine(foreground_reason, battery_reason);
                let manual_pause = control.load(Ordering::Acquire) == 1;
                if let Some(target) = power::combine(automatic, Some(manual_pause)) {
                    desired_pause = target;
                }
                let paused = desired_pause;
                if paused != previous_pause {
                    pause_epoch = pause_epoch.wrapping_add(1);
                    previous_pause = paused;
                }
                if !paused {
                    snapshot_failed = false;
                }
                if paused && capture_timed_out && capture_in_flight.get() && !snapshot_failed {
                    snapshot_failure(
                        "Web snapshot timed out; waiting for WebView2. Restart the wallpaper if it does not recover.".into(),
                        *announced,
                        &mut snapshot_failed,
                    )?;
                }
                if let Some((epoch, result)) = capture_result.borrow_mut().take() {
                    let timed_out = std::mem::replace(&mut capture_timed_out, false);
                    if paused && epoch == pause_epoch && !timed_out {
                        match result {
                            Ok(image) => {
                                // This hook is absent from distributed builds. It lets the
                                // isolated runner exercise the actual decoder error path.
                                #[cfg(feature = "ci-test-hooks")]
                                let image = if env::var_os("GITHUB_ACTIONS").as_deref()
                                    == Some(std::ffi::OsStr::new("true"))
                                    && env::var_os("RUNNER_ENVIRONMENT").as_deref()
                                        == Some(std::ffi::OsStr::new("github-hosted"))
                                    && env::var_os("WALLPAPER_TEST_BAD_SNAPSHOT").as_deref()
                                        == Some(std::ffi::OsStr::new("1"))
                                {
                                    r#"{"data":"!"}"#.to_owned()
                                } else {
                                    image
                                };
                                let (sender, receiver) = std::sync::mpsc::sync_channel(1);
                                match thread::Builder::new()
                                    .name("web-snapshot-decode".into())
                                    .spawn(move || {
                                        let _ = sender.send(web_snapshot::decode(&image));
                                    }) {
                                    Ok(_) => decoding = Some((receiver, Instant::now(), epoch)),
                                    Err(reason) => snapshot_failure(
                                        error(reason),
                                        *announced,
                                        &mut snapshot_failed,
                                    )?,
                                }
                            }
                            Err(reason) => {
                                snapshot_failure(reason, *announced, &mut snapshot_failed)?
                            }
                        }
                    }
                }
                let decoded = if let Some((receiver, started, epoch)) = decoding.as_ref() {
                    match receiver.try_recv() {
                        Ok(result) => Some((*epoch, result)),
                        Err(std::sync::mpsc::TryRecvError::Empty)
                            if started.elapsed() < Duration::from_secs(10) =>
                        {
                            None
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            Some((*epoch, Err("Web snapshot decoding timed out.".into())))
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => Some((
                            *epoch,
                            Err("Web snapshot decoding stopped unexpectedly.".into()),
                        )),
                    }
                } else {
                    None
                };
                if let Some((epoch, result)) = decoded {
                    decoding = None;
                    if paused && epoch == pause_epoch {
                        let image = match result {
                            Ok(image) => Some(image),
                            Err(reason) => {
                                snapshot_failure(reason, *announced, &mut snapshot_failed)?;
                                None
                            }
                        };
                        if let Some(image) = image {
                            let position = if let Some(surface) =
                                surface.as_ref().filter(|surface| !surface.legacy)
                            {
                                web_snapshot::Placement {
                                    parent: surface.parent,
                                    insert_after: surface.icons,
                                    x: placement.x,
                                    y: placement.y,
                                    width: placement.width,
                                    height: placement.height,
                                    layered: true,
                                }
                            } else {
                                web_snapshot::Placement {
                                    parent: window,
                                    insert_after: ptr::null_mut(),
                                    x: 0,
                                    y: 0,
                                    width: bounds.right,
                                    height: bounds.bottom,
                                    layered: false,
                                }
                            };
                            let frame = web_snapshot::Snapshot::create(position, image);
                            match frame {
                                Ok(frame) => {
                                    if let Some(surface) =
                                        surface.as_ref().filter(|surface| !surface.legacy)
                                    {
                                        let (host, icons) = (frame.window(), surface.icons);
                                        let ordered =
                                            desktop_order::is_above(host, icons, |item| {
                                                let previous =
                                                    unsafe { GetWindow(item, GW_HWNDPREV) };
                                                (!previous.is_null()).then_some(previous)
                                            });
                                        if unsafe { GetParent(frame.window()) } != surface.parent
                                            || !ordered
                                        {
                                            return Err(
                                                "Web snapshot is not below the desktop icon view."
                                                    .into(),
                                            );
                                        }
                                    }
                                    snapshot = Some(frame);
                                }
                                Err(reason) => {
                                    snapshot_failure(reason, *announced, &mut snapshot_failed)?
                                }
                            }
                        }
                    }
                }
                if ready.get()
                    && paused
                    && !applied_pause.get()
                    && snapshot.is_none()
                    && !snapshot_failed
                    && !capture_in_flight.get()
                    && !pause_in_flight.get()
                    && decoding.is_none()
                {
                    let result = Rc::clone(&capture_result);
                    let pending = Rc::clone(&capture_in_flight);
                    let epoch = pause_epoch;
                    #[cfg(feature = "ci-test-hooks")]
                    let suppress_result = env::var_os("GITHUB_ACTIONS").as_deref()
                        == Some(std::ffi::OsStr::new("true"))
                        && env::var_os("RUNNER_ENVIRONMENT").as_deref()
                            == Some(std::ffi::OsStr::new("github-hosted"))
                        && env::var_os("WALLPAPER_TEST_BAD_SNAPSHOT").as_deref()
                            == Some(std::ffi::OsStr::new("timeout"));
                    #[cfg(feature = "ci-test-hooks")]
                    let delay_result = !delay_injected
                        && env::var_os("GITHUB_ACTIONS").as_deref()
                            == Some(std::ffi::OsStr::new("true"))
                        && env::var_os("RUNNER_ENVIRONMENT").as_deref()
                            == Some(std::ffi::OsStr::new("github-hosted"))
                        && env::var_os("WALLPAPER_TEST_BAD_SNAPSHOT").as_deref()
                            == Some(std::ffi::OsStr::new("late"));
                    #[cfg(feature = "ci-test-hooks")]
                    let delayed = Rc::clone(&delayed_capture);
                    #[cfg(feature = "ci-test-hooks")]
                    {
                        delay_injected |= delay_result;
                    }
                    capture_in_flight.set(true);
                    capture_requested_at = Some(Instant::now());
                    if let Err(reason) = host.webview().call_dev_tools_protocol_method(
                        "Page.captureScreenshot",
                        r#"{"format":"png","fromSurface":true}"#,
                        move |outcome| {
                            #[cfg(feature = "ci-test-hooks")]
                            if suppress_result {
                                return;
                            }
                            #[cfg(feature = "ci-test-hooks")]
                            if delay_result {
                                *delayed.borrow_mut() = Some((
                                    Instant::now() + Duration::from_secs(15),
                                    epoch,
                                    outcome.map_err(error),
                                ));
                                return;
                            }
                            *result.borrow_mut() = Some((epoch, outcome.map_err(error)));
                            pending.set(false);
                        },
                    ) {
                        capture_in_flight.set(false);
                        snapshot_failure(error(reason), *announced, &mut snapshot_failed)?;
                    }
                }
                if ready.get()
                    && !pause_in_flight.get()
                    && paused != applied_pause.get()
                    && (!paused || snapshot.is_some())
                {
                    if paused {
                        host.controller().set_visible(false).map_err(error)?;
                        controller_hidden = true;
                    }
                    let applied = Rc::clone(&applied_pause);
                    let pending = Rc::clone(&pause_in_flight);
                    let failed = Rc::clone(&failure);
                    pause_in_flight.set(true);
                    pause_requested_at = Some(Instant::now());
                    host.webview()
                        .call_dev_tools_protocol_method(
                            "Page.setWebLifecycleState",
                            if paused {
                                r#"{"state":"frozen"}"#
                            } else {
                                r#"{"state":"active"}"#
                            },
                            move |result| {
                                pending.set(false);
                                match result {
                                    Ok(_) => applied.set(paused),
                                    Err(e) => {
                                        *failed.borrow_mut() = Some(format!(
                                            "Could not change web playback state: {e}"
                                        ))
                                    }
                                }
                            },
                        )
                        .map_err(error)?;
                }
            }
            if notify_ready {
                let state = if !ready.get()
                    || pause_in_flight.get()
                    || defer_initial_show
                    || (controller_hidden && !applied_pause.get())
                {
                    crate::pause_report::PauseState::Unknown
                } else if applied_pause.get() {
                    crate::pause_report::PauseState::Paused
                } else {
                    crate::pause_report::PauseState::Active
                };
                pause_reporter.report(state, Instant::now());
            }
            if ready.get() && !*announced {
                if notify_ready {
                    io::stdout().write_all(b"R").map_err(error)?;
                } else {
                    println!(
                        "HTML navigation completed; {} running.",
                        if desktop { "desktop host" } else { "preview" }
                    );
                }
                io::stdout().flush().map_err(error)?;
                *announced = true;
                *end = seconds.map(|seconds| Instant::now() + Duration::from_secs(seconds));
            }
            if end.is_some_and(|deadline| Instant::now() >= deadline) {
                break;
            }
            if !ready.get() && Instant::now() >= startup_deadline {
                return Err(format!(
                    "WebView2 did not become ready within {} seconds.",
                    STARTUP_TIMEOUT.as_secs()
                ));
            }
            if unsafe {
                MsgWaitForMultipleObjectsEx(0, ptr::null(), 100, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
            } == WAIT_FAILED
            {
                return Err(format!(
                    "Cannot wait for window messages: {}",
                    io::Error::last_os_error()
                ));
            }
        }
        drop(host.borrow_mut().take());
        Ok(SessionEnd::Finished)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn snapshot_failure_keeps_started_playback_and_blocks_repeat_attempts() {
            let mut failed = false;
            snapshot_failure("snapshot too large".into(), true, &mut failed).unwrap();
            assert!(failed);
        }

        #[test]
        fn snapshot_failure_before_readiness_remains_a_startup_failure() {
            let mut failed = false;
            let result = snapshot_failure("capture failed".into(), false, &mut failed);
            assert_eq!(
                result.unwrap_err(),
                "Could not pause web wallpaper: capture failed"
            );
            assert!(!failed);
        }

        #[test]
        fn only_new_controlled_desktop_sessions_wait_to_be_shown() {
            assert!(defer_desktop_visibility(true, true, false));
            assert!(!defer_desktop_visibility(true, true, true));
            assert!(!defer_desktop_visibility(true, false, false));
            assert!(!defer_desktop_visibility(false, true, false));
        }

        #[test]
        fn interrupted_web_operations_get_a_fresh_timeout() {
            let start = Instant::now();
            let resumed = start + Duration::from_secs(30);
            let mut startup = start + STARTUP_TIMEOUT;
            let mut pause = Some(start);
            let mut capture = None;
            let mut decode = start;
            refresh_web_timers(
                resumed,
                false,
                &mut startup,
                &mut pause,
                &mut capture,
                Some(&mut decode),
            );
            assert_eq!(startup, resumed + STARTUP_TIMEOUT);
            assert_eq!(pause, Some(resumed));
            assert_eq!(capture, None);
            assert_eq!(decode, resumed);

            let later = resumed + Duration::from_secs(3);
            refresh_web_timers(later, true, &mut startup, &mut pause, &mut capture, None);
            assert_eq!(startup, resumed + STARTUP_TIMEOUT);
            assert_eq!(pause, Some(later));
            assert_eq!(capture, None);
        }

        #[test]
        fn interruption_does_not_make_a_session_stable() {
            let mut ready_at = Some(Duration::from_secs(1));
            let resumed = Duration::from_secs(31);
            assert!(recovery::stable(ready_at, resumed));
            refresh_stability(&mut ready_at, Duration::from_secs(2), resumed);
            assert!(!recovery::stable(ready_at, resumed));
            assert!(recovery::stable(ready_at, resumed + recovery::STABLE_TIME));

            let mut already_stable = Some(Duration::from_secs(1));
            refresh_stability(&mut already_stable, Duration::from_secs(11), resumed);
            assert_eq!(already_stable, Some(Duration::from_secs(1)));
            assert!(recovery::stable(already_stable, resumed));

            let mut not_ready = None;
            refresh_stability(&mut not_ready, Duration::from_secs(2), resumed);
            assert_eq!(not_ready, None);
        }

        #[test]
        fn executable_declares_compatibility_for_layered_children() {
            use windows_sys::Win32::System::LibraryLoader::{
                EnumResourceNamesW, FindResourceW, LoadResource, LockResource, SizeofResource,
            };
            unsafe extern "system" fn count_manifest(
                _: windows_sys::Win32::Foundation::HMODULE,
                _: *const u16,
                name: *const u16,
                parameter: isize,
            ) -> i32 {
                if name as usize == 1 {
                    *(parameter as *mut usize) += 1;
                }
                1
            }
            let module = unsafe { GetModuleHandleW(ptr::null()) };
            assert!(!module.is_null());
            let mut count = 0usize;
            assert_ne!(
                unsafe {
                    EnumResourceNamesW(
                        module,
                        ptr::with_exposed_provenance(24),
                        Some(count_manifest),
                        (&mut count as *mut usize) as isize,
                    )
                },
                0,
                "could not enumerate manifest resources"
            );
            assert_eq!(count, 1, "expected exactly one application manifest");
            let resource = unsafe {
                FindResourceW(
                    module,
                    ptr::with_exposed_provenance(1),
                    ptr::with_exposed_provenance(24),
                )
            };
            assert!(!resource.is_null(), "manifest resource is missing");
            let size = unsafe { SizeofResource(module, resource) } as usize;
            let loaded = unsafe { LoadResource(module, resource) };
            assert!(!loaded.is_null() && size > 0);
            let data = unsafe { LockResource(loaded) };
            assert!(!data.is_null());
            let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), size) };
            let text = if bytes.starts_with(&[0xff, 0xfe]) {
                let words: Vec<u16> = bytes[2..]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                    .collect();
                String::from_utf16_lossy(&words)
            } else {
                String::from_utf8_lossy(bytes).into_owned()
            };
            assert!(text
                .to_ascii_lowercase()
                .contains("4a2f28e3-53b9-4441-ba9c-d69d4a4a6e38"));
            assert!(text.contains("longPathAware"));
            assert!(text.contains("asInvoker"));
        }
        #[test]
        fn page_name_is_encoded_as_one_url_segment() {
            assert_eq!(encode_segment("scene #1.html"), "scene%20%231.html");
            assert_eq!(
                encode_segment("дождь.html"),
                "%D0%B4%D0%BE%D0%B6%D0%B4%D1%8C.html"
            );
            assert_eq!(encode_segment("x/y?z"), "x%2Fy%3Fz");
        }
        #[test]
        fn webview_folder_converts_only_safe_verbatim_paths() {
            assert_eq!(
                webview_folder(r"C:\scenes\rain").unwrap(),
                r"C:\scenes\rain"
            );
            assert_eq!(
                webview_folder(r"\\?\C:\scenes\rain").unwrap(),
                r"C:\scenes\rain"
            );
            assert_eq!(
                webview_folder(r"\\?\UNC\server\share\scene").unwrap(),
                r"\\server\share\scene"
            );
            for path in [
                r"\\?\C:\scene.",
                r"\\?\C:\scene ",
                r"\\?\C:\CON\scene",
                r"\\?\C:\a\..\b",
                r"\\?\C:\a\\b",
                r"\\?\UNC\server",
                r"\\?\Volume{123}\scene",
            ] {
                assert!(webview_folder(path).is_err(), "{path}");
            }
            assert!(ordinary_component("scene #1.html", false));
            assert!(!ordinary_component("CON.html", false));
            assert!(!ordinary_component("scene.html ", false));
        }
        #[test]
        fn canonical_html_path_uses_an_ordinary_mapping_folder() {
            let unique = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = std::env::temp_dir().join(format!(
                "wallpaper-web-path-{}-{unique}",
                std::process::id()
            ));
            std::fs::create_dir(&root).unwrap();
            let page = root.join("scene #1.html");
            std::fs::write(&page, b"<!doctype html>").unwrap();
            let canonical = page.canonicalize().unwrap();
            let (folder, url) = local_page(&canonical).unwrap();
            assert!(!folder.starts_with(r"\\?\"));
            assert_eq!(
                PathBuf::from(folder).canonicalize().unwrap(),
                root.canonicalize().unwrap()
            );
            assert_eq!(url, "https://wallpaper.invalid/scene%20%231.html");
            std::fs::remove_file(page).unwrap();
            std::fs::remove_dir(root).unwrap();
        }
        #[test]
        fn desktop_mode_and_duration_are_explicit_and_bounded() {
            let args = |values: &[&str]| {
                values
                    .iter()
                    .map(std::ffi::OsString::from)
                    .collect::<Vec<_>>()
            };
            let expected = |seconds, desktop, monitor| Options {
                seconds,
                desktop,
                monitor,
                notify_ready: false,
                pause_fullscreen: false,
                pause_maximized: false,
                pause_battery: false,
            };
            assert_eq!(options(args(&[])).unwrap(), expected(Some(15), false, None));
            assert_eq!(
                options(args(&["12", "--desktop"])).unwrap(),
                expected(Some(12), true, None)
            );
            assert_eq!(
                options(args(&["--desktop", "2"])).unwrap(),
                expected(Some(2), true, None)
            );
            assert_eq!(
                options(args(&["--stay", "--desktop"])).unwrap(),
                expected(None, true, None)
            );
            assert_eq!(
                options(args(&["--monitor", "DISPLAY1", "--stay"])).unwrap(),
                expected(None, true, Some("DISPLAY1".into()))
            );
            assert!(options(args(&["--stay", "12"])).is_err());
            assert!(options(args(&["--desktop", "--desktop"])).is_err());
            assert!(options(args(&["--monitor"])).is_err());
            assert!(options(args(&["--monitor", "--stay"])).is_err());
            assert!(options(args(&["--monitor", "DISPLAY1", "--monitor", "DISPLAY2"])).is_err());
            assert!(options(args(&["61"])).is_err());
            let notified = options(args(&["--stay", "--notify-ready"])).unwrap();
            assert!(notified.notify_ready);
            assert!(options(args(&["--notify-ready", "--notify-ready"])).is_err());
            let automatic = options(args(&[
                "--desktop",
                "--pause-when-fullscreen",
                "--pause-when-maximized",
                "--pause-on-battery",
            ]))
            .unwrap();
            assert!(
                automatic.pause_fullscreen && automatic.pause_maximized && automatic.pause_battery
            );
            assert!(options(args(&["--desktop", "--pause-when-maximized"])).is_err());
            assert!(options(args(&["--pause-on-battery"])).is_err());
        }
    }
}

#[cfg(windows)]
fn main() {
    if let Err(error) = preview::run() {
        eprintln!("Web experiment failed: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows required.");
    std::process::exit(1);
}
