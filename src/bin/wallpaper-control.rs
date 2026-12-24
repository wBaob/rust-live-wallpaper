#![cfg_attr(windows, windows_subsystem = "windows")]
// Early native control window for the experimental playback host.
#[cfg(windows)]
#[path = "../diagnostics.rs"]
mod diagnostics;
#[cfg(windows)]
#[path = "../job.rs"]
mod job;
#[cfg(windows)]
#[path = "../monitor_choice.rs"]
mod monitor_choice;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../monitors.rs"]
mod monitors;
#[cfg(windows)]
#[path = "../restore.rs"]
mod restore;
#[cfg(windows)]
#[path = "../sessions.rs"]
mod sessions;
#[cfg(windows)]
#[path = "../settings.rs"]
mod settings;
#[cfg(windows)]
mod ui {
    use crate::{
        diagnostics,
        job::Job,
        monitor_choice, monitors, restore,
        sessions::{Sessions, Target},
        settings,
    };
    use std::{
        cell::{Cell, RefCell},
        ffi::OsString,
        os::windows::{
            ffi::{OsStrExt, OsStringExt},
            process::CommandExt,
        },
        path::PathBuf,
        process::{Child, Command, ExitStatus, Stdio},
        ptr,
        sync::mpsc::TryRecvError,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Gdi::COLOR_WINDOW,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::Dialogs::{
                GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
                OFN_PATHMUSTEXIST, OPENFILENAMEW,
            },
            Controls::BST_CHECKED,
            Shell::{
                Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
                NOTIFYICONDATAW,
            },
            WindowsAndMessaging::*,
        },
    };
    const MPV_EDIT: usize = 101;
    const VIDEO_EDIT: usize = 102;
    const MPV_BROWSE: usize = 103;
    const VIDEO_BROWSE: usize = 104;
    const START: usize = 105;
    const STOP: usize = 106;
    const MONITOR: usize = 107;
    const STOP_ALL: usize = 108;
    const RESTORE: usize = 109;
    const BATTERY: usize = 110;
    const TRAY_MESSAGE: u32 = WM_APP + 10;
    const TRAY_OPEN: u32 = 201;
    const TRAY_STOP: u32 = 202;
    const TRAY_EXIT: u32 = 203;
    struct Player {
        child: Child,
        _job: Job,
        errors: Option<diagnostics::Capture>,
        exited: Option<(ExitStatus, Instant)>,
    }
    impl Drop for Player {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
    struct State {
        mpv: HWND,
        video: HWND,
        monitor: HWND,
        battery: HWND,
        choices: Vec<monitor_choice::Choice>,
        status: HWND,
        players: Sessions<Player>,
        reported_running: bool,
        settings_readable: bool,
        settings_warning: Option<String>,
        assignments: Vec<settings::Assignment>,
    }
    thread_local! {
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
        static TRAY_AVAILABLE: Cell<bool> = const { Cell::new(false) };
        static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
    unsafe fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: TRAY_MESSAGE,
            hIcon: LoadIconW(ptr::null_mut(), IDI_APPLICATION),
            ..Default::default()
        };
        let tip = wide("Rust Live Wallpaper");
        data.szTip[..tip.len()].copy_from_slice(&tip);
        data
    }
    unsafe fn add_tray(hwnd: HWND) -> bool {
        let data = tray_data(hwnd);
        !data.hIcon.is_null() && Shell_NotifyIconW(NIM_ADD, &data) != 0
    }
    unsafe fn show_controls(hwnd: HWND) {
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
    }
    unsafe fn tray_menu(hwnd: HWND) {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            show_controls(hwnd);
            return;
        }
        let added = AppendMenuW(
            menu,
            MF_STRING,
            TRAY_OPEN as usize,
            wide("Open controls").as_ptr(),
        ) != 0
            && AppendMenuW(
                menu,
                MF_STRING,
                TRAY_STOP as usize,
                wide("Stop all wallpapers").as_ptr(),
            ) != 0
            && AppendMenuW(menu, MF_STRING, TRAY_EXIT as usize, wide("Exit").as_ptr()) != 0;
        let mut point = POINT::default();
        if !added || GetCursorPos(&mut point) == 0 {
            DestroyMenu(menu);
            show_controls(hwnd);
            return;
        }
        SetForegroundWindow(hwnd);
        let selected = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            ptr::null(),
        ) as u32;
        DestroyMenu(menu);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        match selected {
            TRAY_OPEN => show_controls(hwnd),
            TRAY_STOP => STATE.with(|s| {
                if let Some(state) = s.borrow_mut().as_mut() {
                    stop_all(state);
                    set_text(state.status, "All wallpapers stopped.");
                }
            }),
            TRAY_EXIT => {
                DestroyWindow(hwnd);
            }
            _ => {}
        }
    }
    #[allow(clippy::too_many_arguments)] // Mirrors the native control geometry arguments.
    unsafe fn control(
        parent: HWND,
        class: &str,
        text: &str,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        id: usize,
    ) -> HWND {
        CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            x,
            y,
            w,
            h,
            parent,
            id as _,
            GetModuleHandleW(ptr::null()),
            ptr::null(),
        )
    }
    unsafe fn set_text(hwnd: HWND, text: &str) {
        SetWindowTextW(hwnd, wide(text).as_ptr());
    }
    unsafe fn text(hwnd: HWND) -> OsString {
        let len = GetWindowTextLengthW(hwnd).max(0) as usize;
        let mut buffer = vec![0u16; len + 1];
        let n = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32).max(0) as usize;
        OsString::from_wide(&buffer[..n])
    }
    unsafe fn choose_file(owner: HWND, target: HWND, exe: bool) {
        let mut buffer = vec![0u16; 32768];
        let filter: Vec<u16> = if exe { "Executables\0*.exe\0All files\0*.*\0\0" } else { "Video and image files\0*.mp4;*.mkv;*.webm;*.mov;*.avi;*.png;*.jpg;*.jpeg\0All files\0*.*\0\0" }.encode_utf16().collect();
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buffer.as_mut_ptr();
        ofn.nMaxFile = buffer.len() as u32;
        ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut ofn) != 0 {
            SetWindowTextW(target, buffer.as_ptr());
        }
    }
    fn selected_target(state: &State) -> Result<Target, String> {
        let index = unsafe { SendMessageW(state.monitor, CB_GETCURSEL, 0, 0) };
        let choice = usize::try_from(index)
            .ok()
            .and_then(|i| state.choices.get(i))
            .ok_or("Choose a monitor.")?;
        Ok(choice
            .device
            .as_ref()
            .map_or(Target::Desktop, |name| Target::Monitor(name.clone())))
    }
    fn stop_all(state: &mut State) {
        state.players.clear();
    }
    fn launch_target(
        state: &mut State,
        mpv: &std::path::Path,
        video: &std::path::Path,
        target: Target,
    ) -> Result<(), String> {
        if !mpv.is_file() {
            return Err("Choose a valid mpv executable.".into());
        }
        if !video.is_file() {
            return Err(format!("Media file is missing: {}", video.display()));
        }
        if let Target::Monitor(name) = &target {
            let connected =
                monitors::enumerate().map_err(|e| format!("Could not list monitors: {e}"))?;
            if !connected.iter().any(|m| m.name.eq_ignore_ascii_case(name)) {
                return Err(format!("Monitor is not connected: {name}"));
            }
        }
        let host = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("video-experiment.exe");
        if !host.is_file() {
            return Err("video-experiment.exe must be beside this application.".into());
        }
        let job = Job::new()?;
        let mut command = Command::new(host);
        command
            .arg(mpv)
            .arg(video)
            .args(["--stay", "--pause-when-fullscreen"]);
        if unsafe { SendMessageW(state.battery, BM_GETCHECK, 0, 0) } == BST_CHECKED as isize {
            command.arg("--pause-on-battery");
        }
        match &target {
            Target::Monitor(name) => {
                command.arg("--monitor").arg(name);
            }
            Target::Desktop => {
                command.arg("--desktop");
            }
        }
        let child = command
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Could not start player: {e}"))?;
        let mut player = Player {
            child,
            _job: job,
            errors: None,
            exited: None,
        };
        player._job.assign(&player.child)?;
        let stderr = player
            .child
            .stderr
            .take()
            .ok_or("Could not capture player errors.")?;
        player.errors = Some(
            diagnostics::Capture::start(stderr)
                .map_err(|e| format!("Could not capture player errors: {e}"))?,
        );
        state.players.insert(target, player);
        state.reported_running = false;
        Ok(())
    }
    fn start(state: &mut State) -> Result<Option<String>, String> {
        let mpv = PathBuf::from(unsafe { text(state.mpv) });
        let video = PathBuf::from(unsafe { text(state.video) });
        let target = selected_target(state)?;
        let monitor = match &target {
            Target::Desktop => None,
            Target::Monitor(name) => Some(name.clone()),
        };
        let mut assignments = state.assignments.clone();
        settings::update_assignment(&mut assignments, monitor.clone(), video.clone())
            .map_err(|e| format!("Could not update assignments: {e}"))?;
        launch_target(state, &mpv, &video, target)?;
        state.assignments = assignments;
        let warning = if state.settings_readable {
            settings::location()
                .and_then(|path| {
                    settings::save(
                        &path,
                        &settings::Settings {
                            mpv,
                            media: video,
                            monitor,
                            assignments: state.assignments.clone(),
                            pause_on_battery: unsafe {
                                SendMessageW(state.battery, BM_GETCHECK, 0, 0)
                            } == BST_CHECKED as isize,
                        },
                    )
                })
                .err()
                .map(|e| format!("Settings not saved: {e}"))
        } else {
            Some("Saved settings could not be read; original retained.".to_string())
        };
        state.settings_warning = warning.clone();
        Ok(warning.map(|message| format!("Starting; {message}")))
    }
    fn restore_saved(state: &mut State) -> String {
        if !state.settings_readable {
            return "Saved settings could not be read; nothing restored.".into();
        }
        let mpv = PathBuf::from(unsafe { text(state.mpv) });
        if !mpv.is_file() {
            return "Choose a valid mpv executable before restoring.".into();
        }
        let assignments = state.assignments.clone();
        if assignments.is_empty() {
            return "No saved wallpaper assignments.".into();
        }
        let report = restore::restore_each(&assignments, |assignment| {
            let target = assignment
                .monitor
                .as_ref()
                .map_or(Target::Desktop, |name| Target::Monitor(name.clone()));
            launch_target(state, &mpv, &assignment.media, target)
        });
        state.reported_running = true;
        match report.first_error {
            Some(error) => format!(
                "Started {} player(s); {} failed. {error}",
                report.started, report.failed
            ),
            None => format!(
                "Started {} player(s). Display not yet verified.",
                report.started
            ),
        }
    }
    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        let taskbar = TASKBAR_CREATED.with(Cell::get);
        if taskbar != 0 && msg == taskbar {
            let available = add_tray(hwnd);
            TRAY_AVAILABLE.with(|flag| flag.set(available));
            if !available {
                show_controls(hwnd);
                STATE.with(|s| {
                    if let Some(state) = s.borrow().as_ref() {
                        set_text(
                            state.status,
                            "Tray unavailable; closing exits the application.",
                        );
                    }
                });
            }
            return 0;
        }
        match msg {
            TRAY_MESSAGE => {
                match l as u32 {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => show_controls(hwnd),
                    WM_RBUTTONUP => tray_menu(hwnd),
                    _ => {}
                }
                0
            }
            WM_CLOSE => {
                if TRAY_AVAILABLE.with(Cell::get) {
                    ShowWindow(hwnd, SW_HIDE);
                } else {
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_CREATE => {
                control(hwnd, "STATIC", "mpv executable", 0, 18, 18, 430, 20, 0);
                let mpv = control(
                    hwnd,
                    "EDIT",
                    "",
                    WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                    18,
                    42,
                    430,
                    26,
                    MPV_EDIT,
                );
                control(
                    hwnd,
                    "BUTTON",
                    "Browse...",
                    WS_TABSTOP,
                    460,
                    40,
                    95,
                    30,
                    MPV_BROWSE,
                );
                control(hwnd, "STATIC", "Wallpaper file", 0, 18, 86, 430, 20, 0);
                let video = control(
                    hwnd,
                    "EDIT",
                    "",
                    WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                    18,
                    110,
                    430,
                    26,
                    VIDEO_EDIT,
                );
                control(
                    hwnd,
                    "BUTTON",
                    "Browse...",
                    WS_TABSTOP,
                    460,
                    108,
                    95,
                    30,
                    VIDEO_BROWSE,
                );
                control(hwnd, "STATIC", "Monitor", 0, 18, 155, 430, 20, 0);
                let monitor = control(
                    hwnd,
                    "COMBOBOX",
                    "",
                    WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                    18,
                    178,
                    430,
                    220,
                    MONITOR,
                );
                let battery = control(
                    hwnd,
                    "BUTTON",
                    "Pause on battery (next start)",
                    WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    18,
                    215,
                    300,
                    24,
                    BATTERY,
                );
                control(
                    hwnd,
                    "BUTTON",
                    "Start wallpaper",
                    WS_TABSTOP,
                    18,
                    250,
                    150,
                    34,
                    START,
                );
                control(
                    hwnd,
                    "BUTTON",
                    "Stop selected",
                    WS_TABSTOP,
                    180,
                    250,
                    135,
                    34,
                    STOP,
                );
                control(
                    hwnd, "BUTTON", "Stop all", WS_TABSTOP, 325, 250, 110, 34, STOP_ALL,
                );
                control(
                    hwnd,
                    "BUTTON",
                    "Restore saved",
                    WS_TABSTOP,
                    445,
                    250,
                    110,
                    34,
                    RESTORE,
                );
                let status = control(
                    hwnd,
                    "STATIC",
                    "Choose mpv and a wallpaper file to begin.",
                    0,
                    18,
                    304,
                    540,
                    50,
                    0,
                );
                if monitor.is_null() || battery.is_null() {
                    return -1;
                }
                let mut saved_monitor = None;
                let mut saved_assignments = Vec::new();
                let mut settings_readable = true;
                let mut settings_warning = None;
                match settings::location().and_then(|path| settings::load(&path)) {
                    Ok(Some(saved)) => {
                        let mpv_path: Vec<u16> =
                            saved.mpv.as_os_str().encode_wide().chain(Some(0)).collect();
                        let media_path: Vec<u16> = saved
                            .media
                            .as_os_str()
                            .encode_wide()
                            .chain(Some(0))
                            .collect();
                        SendMessageW(
                            battery,
                            BM_SETCHECK,
                            if saved.pause_on_battery {
                                BST_CHECKED as usize
                            } else {
                                0
                            },
                            0,
                        );
                        saved_monitor = saved.monitor;
                        saved_assignments = saved.assignments;
                        SetWindowTextW(mpv, mpv_path.as_ptr());
                        SetWindowTextW(video, media_path.as_ptr());
                    }
                    Ok(None) => {}
                    Err(e) => {
                        settings_readable = false;
                        let warning = format!("Could not load saved paths: {e}");
                        set_text(status, &warning);
                        settings_warning = Some(warning);
                    }
                }
                let devices = match monitors::enumerate() {
                    Ok(list) => list
                        .into_iter()
                        .map(|m| (m.name, m.primary))
                        .collect::<Vec<_>>(),
                    Err(e) => {
                        if settings_warning.is_none() {
                            set_text(status, &format!("Could not list monitors: {e}"));
                        }
                        Vec::new()
                    }
                };
                let (choices, selected) =
                    monitor_choice::choices(&devices, saved_monitor.as_deref());
                for choice in &choices {
                    if SendMessageW(
                        monitor,
                        CB_ADDSTRING,
                        0,
                        wide(&choice.label).as_ptr() as LPARAM,
                    ) < 0
                    {
                        return -1;
                    }
                }
                if SendMessageW(monitor, CB_SETCURSEL, selected, 0) < 0 {
                    return -1;
                }
                if !choices[selected].available {
                    set_text(
                        status,
                        "Saved monitor is unavailable. Reconnect it or choose another monitor.",
                    );
                }
                STATE.with(|s| {
                    *s.borrow_mut() = Some(State {
                        mpv,
                        video,
                        monitor,
                        battery,
                        choices,
                        status,
                        players: Sessions::default(),
                        reported_running: false,
                        settings_readable,
                        settings_warning,
                        assignments: saved_assignments,
                    })
                });
                SetTimer(hwnd, 1, 500, None);
                0
            }
            WM_COMMAND => {
                let id = w & 0xffff;
                if id == MONITOR && ((w >> 16) & 0xffff) == CBN_SELCHANGE as usize {
                    let saved = STATE.with(|s| {
                        let state = s.borrow();
                        let state = state.as_ref()?;
                        let target = match selected_target(state).ok()? {
                            Target::Desktop => None,
                            Target::Monitor(name) => Some(name),
                        };
                        let assignment = state
                            .assignments
                            .iter()
                            .find(|a| settings::same_target(&a.monitor, &target))?;
                        Some((state.video, assignment.media.clone()))
                    });
                    if let Some((video, path)) = saved {
                        let text: Vec<u16> =
                            path.as_os_str().encode_wide().chain(Some(0)).collect();
                        SetWindowTextW(video, text.as_ptr());
                    }
                    return 0;
                }
                match id {
                    MPV_BROWSE | VIDEO_BROWSE => {
                        let target = STATE.with(|s| {
                            s.borrow()
                                .as_ref()
                                .map(|v| if id == MPV_BROWSE { v.mpv } else { v.video })
                                .unwrap_or(ptr::null_mut())
                        });
                        if !target.is_null() {
                            choose_file(hwnd, target, id == MPV_BROWSE);
                        }
                    }
                    START => STATE.with(|s| {
                        if let Some(state) = s.borrow_mut().as_mut() {
                            let message = match start(state) {
                                Ok(None) => "Starting wallpaper...".to_string(),
                                Ok(Some(warning)) => warning,
                                Err(e) => e,
                            };
                            set_text(state.status, &message);
                        }
                    }),
                    STOP => STATE.with(|s| {
                        if let Some(state) = s.borrow_mut().as_mut() {
                            let message = match selected_target(state) {
                                Ok(target) if state.players.remove(&target) => {
                                    "Selected wallpaper stopped.".to_string()
                                }
                                Ok(_) => "No wallpaper is running for this selection.".to_string(),
                                Err(e) => e,
                            };
                            set_text(state.status, &message);
                        }
                    }),
                    RESTORE => STATE.with(|s| {
                        if let Some(state) = s.borrow_mut().as_mut() {
                            let message = restore_saved(state);
                            set_text(state.status, &message);
                        }
                    }),
                    STOP_ALL => STATE.with(|s| {
                        if let Some(state) = s.borrow_mut().as_mut() {
                            stop_all(state);
                            set_text(state.status, "All wallpapers stopped.");
                        }
                    }),
                    _ => {}
                }
                0
            }
            WM_TIMER => {
                STATE.with(|s| {
                    if let Some(state) = s.borrow_mut().as_mut() {
                        let mut failure = None;
                        state.players.retain_mut(|target, player| {
                            if player.exited.is_none() {
                                match player.child.try_wait() {
                                    Ok(Some(status)) => {
                                        player.exited = Some((status, Instant::now()))
                                    }
                                    Ok(None) => return true,
                                    Err(e) => {
                                        failure = Some(format!(
                                            "Could not check player for {target:?}: {e}"
                                        ));
                                        return true;
                                    }
                                }
                            }
                            let (status, exited_at) =
                                player.exited.as_ref().expect("exit recorded");
                            let detail =
                                match player.errors.as_ref().map(|capture| capture.try_finish()) {
                                    Some(Ok(message)) => message,
                                    Some(Err(TryRecvError::Empty))
                                        if exited_at.elapsed() < Duration::from_secs(2) =>
                                    {
                                        return true
                                    }
                                    _ => String::new(),
                                };
                            failure = Some(if detail.is_empty() {
                                format!("Player for {target:?} exited: {status}.")
                            } else {
                                format!("Player for {target:?} exited: {detail}")
                            });
                            false
                        });
                        if let Some(error) = failure {
                            set_text(state.status, &error);
                        } else if state.players.len() > 0 && !state.reported_running {
                            state.reported_running = true;
                            let message = match &state.settings_warning {
                                Some(warning) => {
                                    format!("{} player(s) running. {warning}", state.players.len())
                                }
                                None => format!(
                                    "{} player(s) running. Display not yet verified.",
                                    state.players.len()
                                ),
                            };
                            set_text(state.status, &message);
                        }
                    }
                });
                0
            }
            WM_DESTROY => {
                if TRAY_AVAILABLE.with(|flag| flag.replace(false)) {
                    let data = tray_data(hwnd);
                    Shell_NotifyIconW(NIM_DELETE, &data);
                }
                KillTimer(hwnd, 1);
                STATE.with(|s| {
                    if let Some(mut state) = s.borrow_mut().take() {
                        stop_all(&mut state);
                    }
                });
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
    pub fn run() -> Result<(), String> {
        unsafe {
            let instance = GetModuleHandleW(ptr::null());
            if instance.is_null() {
                return Err("Cannot access application module".into());
            }
            let taskbar_message = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            TASKBAR_CREATED.with(|message| message.set(taskbar_message));
            let name = wide("RustLiveWallpaperControl");
            let class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance,
                lpszClassName: name.as_ptr(),
                hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                hbrBackground: (COLOR_WINDOW as isize + 1) as _,
                ..std::mem::zeroed()
            };
            if RegisterClassW(&class) == 0 {
                return Err(format!(
                    "RegisterClassW: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let hwnd = CreateWindowExW(
                0,
                name.as_ptr(),
                wide("Rust Live Wallpaper — experimental").as_ptr(),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                590,
                415,
                ptr::null_mut(),
                ptr::null_mut(),
                instance,
                ptr::null(),
            );
            if hwnd.is_null() {
                return Err(format!(
                    "CreateWindowExW: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let tray = taskbar_message != 0 && add_tray(hwnd);
            TRAY_AVAILABLE.with(|flag| flag.set(tray));
            if !tray {
                STATE.with(|s| {
                    if let Some(state) = s.borrow().as_ref() {
                        set_text(
                            state.status,
                            "Tray unavailable; closing exits the application.",
                        );
                    }
                });
            }
            let mut msg: MSG = std::mem::zeroed();
            loop {
                let result = GetMessageW(&mut msg, ptr::null_mut(), 0, 0);
                if result == -1 {
                    return Err(format!("GetMessageW: {}", std::io::Error::last_os_error()));
                }
                if result == 0 {
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            Ok(())
        }
    }
}
fn main() {
    #[cfg(windows)]
    if let Err(e) = ui::run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
