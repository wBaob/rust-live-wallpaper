#![cfg_attr(windows, windows_subsystem = "windows")]
// Early native control window for the experimental playback host.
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
#[path = "../sessions.rs"]
mod sessions;
#[cfg(windows)]
#[path = "../settings.rs"]
mod settings;
#[cfg(windows)]
mod ui {
    use crate::{
        job::Job,
        monitor_choice, monitors,
        sessions::{Sessions, Target},
        settings,
    };
    use std::{
        cell::RefCell,
        ffi::OsString,
        os::windows::{
            ffi::{OsStrExt, OsStringExt},
            process::CommandExt,
        },
        path::PathBuf,
        process::{Child, Command, Stdio},
        ptr,
    };
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::COLOR_WINDOW,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::Dialogs::{
                GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
                OFN_PATHMUSTEXIST, OPENFILENAMEW,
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
    struct Player {
        child: Child,
        _job: Job,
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
        choices: Vec<monitor_choice::Choice>,
        status: HWND,
        players: Sessions<Player>,
        reported_running: bool,
        settings_readable: bool,
        settings_warning: Option<String>,
        assignments: Vec<settings::Assignment>,
    }
    thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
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
    fn start(state: &mut State) -> Result<Option<String>, String> {
        let mpv = PathBuf::from(unsafe { text(state.mpv) });
        let video = PathBuf::from(unsafe { text(state.video) });
        if !mpv.is_file() {
            return Err("Choose a valid mpv executable.".into());
        }
        if !video.is_file() {
            return Err("Choose an existing video or image file.".into());
        }
        let target = selected_target(state)?;
        let monitor = match &target {
            Target::Desktop => None,
            Target::Monitor(name) => Some(name.clone()),
        };
        if let Some(name) = monitor.as_deref() {
            let connected =
                monitors::enumerate().map_err(|e| format!("Could not list monitors: {e}"))?;
            if !connected.iter().any(|m| m.name.eq_ignore_ascii_case(name)) {
                return Err("The selected monitor is no longer connected.".into());
            }
        }
        let mut assignments = state.assignments.clone();
        settings::update_assignment(&mut assignments, monitor.clone(), video.clone())
            .map_err(|e| format!("Could not update assignments: {e}"))?;
        let host = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("video-experiment.exe");
        if !host.is_file() {
            return Err("video-experiment.exe must be beside this application.".into());
        }
        let job = Job::new()?;
        let mut command = Command::new(host);
        command
            .arg(&mpv)
            .arg(&video)
            .args(["--stay", "--pause-when-fullscreen"]);
        if let Some(name) = &monitor {
            command.arg("--monitor").arg(name);
        } else {
            command.arg("--desktop");
        }
        let child = command
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Could not start player: {e}"))?;
        let player = Player { child, _job: job };
        player._job.assign(&player.child)?;
        state.players.insert(target, player);
        state.assignments = assignments;
        state.reported_running = false;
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
    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match msg {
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
                control(
                    hwnd,
                    "BUTTON",
                    "Start wallpaper",
                    WS_TABSTOP,
                    18,
                    225,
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
                    225,
                    135,
                    34,
                    STOP,
                );
                control(
                    hwnd, "BUTTON", "Stop all", WS_TABSTOP, 325, 225, 110, 34, STOP_ALL,
                );
                let status = control(
                    hwnd,
                    "STATIC",
                    "Choose mpv and a wallpaper file to begin.",
                    0,
                    18,
                    279,
                    540,
                    50,
                    0,
                );
                if monitor.is_null() {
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
                        state
                            .players
                            .retain_mut(|target, player| match player.child.try_wait() {
                                Ok(Some(status)) => {
                                    failure =
                                        Some(format!("Player for {target:?} exited: {status}."));
                                    false
                                }
                                Ok(None) => true,
                                Err(e) => {
                                    failure =
                                        Some(format!("Could not check player for {target:?}: {e}"));
                                    true
                                }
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
                390,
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
