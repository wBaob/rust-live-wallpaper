#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../pause_report.rs"]
mod pause_report;
// Early native control window for the experimental playback host.
#[cfg(windows)]
#[path = "../diagnostics.rs"]
mod diagnostics;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../fit.rs"]
mod fit;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../fullscreen.rs"]
mod fullscreen;
#[cfg(windows)]
#[path = "../job.rs"]
mod job;
#[cfg(windows)]
#[path = "../layered_scene.rs"]
mod layered_scene;
#[cfg(windows)]
#[path = "../library_import.rs"]
mod library_import;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../manual.rs"]
mod manual;
#[cfg(windows)]
#[path = "../monitor_choice.rs"]
mod monitor_choice;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../monitors.rs"]
mod monitors;
#[cfg(windows)]
#[path = "../paths.rs"]
mod paths;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../power.rs"]
mod power;
#[cfg(windows)]
#[path = "../process_cleanup.rs"]
mod process_cleanup;
#[cfg(windows)]
#[path = "../project.rs"]
mod project;
#[cfg(windows)]
#[path = "../project_export.rs"]
mod project_export;
#[cfg(windows)]
#[path = "../ready.rs"]
mod ready;
#[cfg(windows)]
#[path = "../restore.rs"]
mod restore;
#[cfg(windows)]
#[path = "../rotation.rs"]
mod rotation;
#[cfg(windows)]
#[path = "../scroll.rs"]
mod scroll;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../session_lock.rs"]
mod session_lock;
#[cfg(windows)]
#[path = "../sessions.rs"]
mod sessions;
#[cfg(windows)]
#[path = "../settings.rs"]
mod settings;
#[cfg(windows)]
#[path = "../single_instance.rs"]
mod single_instance;
#[cfg(windows)]
#[path = "../startup.rs"]
mod startup;
#[cfg(windows)]
#[path = "../startup_timeout.rs"]
mod startup_timeout;
#[cfg(windows)]
#[path = "../timing.rs"]
mod timing;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../volume.rs"]
mod volume;
#[cfg(windows)]
#[path = "../web_profiles.rs"]
mod web_profiles;
#[cfg(windows)]
mod ui {
    use crate::{
        diagnostics,
        fit::Fit,
        fullscreen,
        job::Job,
        layered_scene, library_import, manual, monitor_choice, monitors, paths, power,
        process_cleanup, project, project_export, ready, restore, rotation, scroll, session_lock,
        sessions::{Sessions, Target},
        settings, single_instance, startup, timing, volume, web_profiles,
    };
    use std::{
        cell::{Cell, RefCell},
        collections::HashMap,
        ffi::OsString,
        os::windows::{
            ffi::{OsStrExt, OsStringExt},
            process::CommandExt,
        },
        path::PathBuf,
        process::{Child, Command, ExitStatus, Stdio},
        ptr,
        rc::{Rc, Weak},
        sync::{
            atomic::{AtomicBool, Ordering},
            mpsc::{self, Receiver, TryRecvError},
            Arc,
        },
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{InvalidateRect, MapWindowPoints, ScreenToClient, COLOR_WINDOW},
        System::{
            Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED},
            LibraryLoader::GetModuleHandleW,
        },
        UI::{
            Controls::Dialogs::{
                CommDlgExtendedError, GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST,
                OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
            },
            Controls::{SetScrollInfo, BST_CHECKED},
            Input::KeyboardAndMouse::{EnableWindow, GetFocus},
            Shell::{
                DragAcceptFiles, DragFinish, DragQueryFileW, SHBrowseForFolderW,
                SHGetPathFromIDListEx, Shell_NotifyIconW, BIF_EDITBOX, BIF_NEWDIALOGSTYLE,
                BIF_RETURNONLYFSDIRS, BROWSEINFOW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD,
                NIM_DELETE, NOTIFYICONDATAW,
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
    const FIT: usize = 111;
    const PAUSE_ALL: usize = 112;
    const AUTO_RESTORE: usize = 113;
    const START_WITH_WINDOWS: usize = 114;
    const LIBRARY: usize = 115;
    const LIBRARY_ADD: usize = 116;
    const LIBRARY_REMOVE: usize = 117;
    const MAXIMIZED: usize = 118;
    const FAST_RENDERING: usize = 119;
    const VOLUME: usize = 120;
    const NEXT_WALLPAPER: usize = 121;
    const ROTATE: usize = 122;
    const ROTATE_SECONDS: usize = 123;
    const IMPORT_FOLDER: usize = 124;
    const SHUFFLE_ROTATION: usize = 125;
    const APPLY_VOLUME: usize = 126;
    const RESTORE_ROTATION: usize = 127;
    const PREVIEW: usize = 128;
    const PREVIOUS_WALLPAPER: usize = 129;
    const STATUS: usize = 130;
    const LIBRARY_MOVE_UP: usize = 131;
    const LIBRARY_MOVE_DOWN: usize = 132;
    const FORGET_SAVED: usize = 133;
    const PAUSE_REPORT: usize = 134;
    const IMPORT_SUBFOLDERS: usize = 135;
    const CREATE_PROJECT: usize = 136;
    const EDITOR_LOAD: usize = 137;
    const EDITOR_TITLE: usize = 138;
    const EDITOR_SOURCE: usize = 139;
    const EDITOR_SAVE: usize = 140;
    const EDITOR_EXPORT: usize = 141;
    const EDITOR_ASSETS: usize = 142;
    const EDITOR_CHECK: usize = 143;
    const EDITOR_IMPORT: usize = 144;
    const EDITOR_ADD_ASSET: usize = 145;
    const EDITOR_PREVIEW: usize = 146;
    const LAYER_CREATE: usize = 147;
    const LAYER_OPACITY: usize = 148;
    const LAYER_LOAD: usize = 149;
    const LAYER_SAVE_COPY: usize = 150;
    const LAYER_REPLACE_BASE: usize = 151;
    const LAYER_REPLACE_OVERLAY: usize = 152;
    const LAYER_SWAP: usize = 153;
    const LAYER_EFFECT: usize = 154;
    const LAYER_SAVE_EFFECT: usize = 155;
    const LAYER_SAVE_SETTINGS: usize = 156;
    const LAYER_FIT: usize = 157;
    const LAYER_OVERLAY_FIT: usize = 158;
    const TRAY_MESSAGE: u32 = WM_APP + 10;
    const SHOW_CONTROLS: u32 = WM_APP + 11;
    const RESTORE_ON_OPEN: u32 = WM_APP + 12;
    const CLASS_NAME: &str = "RustLiveWallpaperControl";
    const INSTANCE_NAME: &str = r"Local\RustLiveWallpaper.Control.v1";
    const TRAY_OPEN: u32 = 201;
    const TRAY_STOP: u32 = 202;
    const TRAY_EXIT: u32 = 203;
    const TRAY_PAUSE: u32 = 204;
    enum EditorOutcome {
        LayerLoaded {
            field_snapshot: OsString,
            opacity_snapshot: OsString,
            effect_snapshot: isize,
            fit_snapshot: isize,
            overlay_fit_snapshot: isize,
            result: Result<(u8, layered_scene::Effect, layered_scene::Fits), String>,
        },
        PreviewSource {
            base: PathBuf,
            source_snapshot: OsString,
            preview_generation: u64,
            result: Result<PathBuf, String>,
        },
        AddedAsset {
            base: PathBuf,
            source_snapshot: OsString,
            assets_snapshot: OsString,
            result: Result<Option<String>, String>,
        },
        Imported {
            field_snapshot: OsString,
            cancelled: Arc<AtomicBool>,
            result: Result<project::ImportCandidate, String>,
        },
        Checked {
            result: Result<project::FileInspection, String>,
        },
        Exported {
            result: Result<PathBuf, String>,
        },
        Created {
            field_snapshot: OsString,
            result: Result<PathBuf, String>,
        },
        Loaded {
            path: PathBuf,
            result: Result<(String, String, String), String>,
        },
        Saved {
            field_snapshot: OsString,
            result: Result<PathBuf, String>,
        },
    }
    struct EditorTask {
        receiver: Receiver<EditorOutcome>,
        cancel_export: Option<Arc<AtomicBool>>,
        cancel_check: Option<Arc<AtomicBool>>,
        cancel_import: Option<Arc<AtomicBool>>,
    }
    struct FolderScan {
        receiver: Receiver<Result<Vec<PathBuf>, String>>,
        cancelled: Arc<AtomicBool>,
    }
    struct Player {
        child: Child,
        _job: Rc<Job>,
        web: bool,
        pause_policy: rotation::PausePolicy,
        errors: Option<diagnostics::Capture>,
        manual: Option<manual::Sender>,
        exited: Option<(ExitStatus, Instant)>,
    }
    #[derive(Default)]
    struct WebJobs(HashMap<PathBuf, Weak<Job>>);
    impl WebJobs {
        fn for_profile(&mut self, profile: &std::path::Path) -> Result<Rc<Job>, String> {
            self.0.retain(|_, job| job.strong_count() != 0);
            if let Some(job) = self.0.get(profile).and_then(Weak::upgrade) {
                return Ok(job);
            }
            let job = Rc::new(Job::new()?);
            self.0.insert(profile.to_path_buf(), Rc::downgrade(&job));
            Ok(job)
        }
    }
    struct Pending {
        player: Player,
        signal: ready::Readiness,
        started: Instant,
        result: Option<Result<(), String>>,
        save: Option<SaveRequest>,
    }
    struct SaveRequest {
        mpv: PathBuf,
        media: PathBuf,
        audio_volume: u8,
        volume_generation: u64,
        fit: Fit,
    }
    #[derive(Clone, Copy)]
    struct PlaybackOptions {
        battery: bool,
        maximized: bool,
        fast_rendering: bool,
        audio_volume: u8,
    }
    impl PlaybackOptions {
        fn pause_policy(self) -> rotation::PausePolicy {
            rotation::PausePolicy {
                battery: self.battery,
                maximized: self.maximized,
            }
        }
    }
    struct Rotation {
        target: Target,
        mpv: PathBuf,
        fit: Fit,
        options: PlaybackOptions,
        cursor: PathBuf,
        failed: rotation::FailedCandidates,
        shuffle_order: Option<std::hash::RandomState>,
        seconds: u64,
        schedule: rotation::Schedule,
        session: session_lock::SessionMonitor,
    }
    struct PendingRotationRestore {
        preference: settings::RotationPreference,
        field_snapshot: OsString,
    }
    fn poll_exit(player: &mut Player) -> Option<String> {
        if player.exited.is_none() {
            match player.child.try_wait() {
                Ok(Some(status)) => player.exited = Some((status, Instant::now())),
                Ok(None) => return None,
                Err(e) => return Some(format!("Could not check player: {e}")),
            }
        }
        let (status, exited_at) = player.exited.as_ref()?;
        let detail = match player.errors.as_ref().map(|capture| capture.try_finish()) {
            Some(Ok(message)) => message,
            Some(Err(TryRecvError::Empty)) if exited_at.elapsed() < Duration::from_secs(2) => {
                return None
            }
            _ => String::new(),
        };
        Some(if detail.is_empty() {
            format!("Player exited: {status}.")
        } else {
            format!("Player exited: {detail}")
        })
    }
    impl Drop for Player {
        fn drop(&mut self) {
            process_cleanup::terminate(&mut self.child);
        }
    }
    struct State {
        mpv: HWND,
        video: HWND,
        monitor: HWND,
        battery: HWND,
        battery_enabled: bool,
        maximized: HWND,
        maximized_enabled: bool,
        fast_rendering: HWND,
        fast_rendering_enabled: bool,
        volume: HWND,
        saved_volume: u8,
        volume_generation: u64,
        fit: HWND,
        pause_button: HWND,
        restore_checkbox: HWND,
        restore_on_launch: bool,
        startup_checkbox: HWND,
        startup_enabled: bool,
        library_control: HWND,
        library: Vec<PathBuf>,
        import_button: HWND,
        import_subfolders: HWND,
        folder_scan: Option<FolderScan>,
        rotate_checkbox: HWND,
        rotate_seconds: HWND,
        shuffle_rotation: HWND,
        restore_rotation: HWND,
        saved_rotation: Option<settings::RotationPreference>,
        pending_rotation_restore: Option<PendingRotationRestore>,
        rotation: Option<Rotation>,
        manually_paused: bool,
        choices: Vec<monitor_choice::Choice>,
        status: HWND,
        pause_report: HWND,
        last_pause_report: String,
        editor_title: HWND,
        editor_source: HWND,
        editor_origin: HWND,
        editor_load: HWND,
        editor_save: HWND,
        editor_create: HWND,
        editor_export: HWND,
        editor_assets: HWND,
        editor_check: HWND,
        editor_import: HWND,
        editor_add_asset: HWND,
        editor_preview: HWND,
        layer_create: HWND,
        layer_opacity: HWND,
        layer_load: HWND,
        layer_save_copy: HWND,
        layer_replace_base: HWND,
        layer_replace_overlay: HWND,
        layer_swap: HWND,
        layer_effect: HWND,
        layer_save_effect: HWND,
        layer_save_settings: HWND,
        layer_fit: HWND,
        layer_overlay_fit: HWND,
        editor_base: Option<PathBuf>,
        editor_task: Option<EditorTask>,
        editor_preview_pending: bool,
        players: Sessions<Player>,
        web_jobs: WebJobs,
        pending: Sessions<Pending>,
        preview_button: HWND,
        preview: Option<Player>,
        preview_generation: u64,
        last_timer: Instant,
        reported_running: bool,
        settings_readable: bool,
        settings_warning: Option<String>,
        playback_status: restore::PlaybackStatus,
        assignments: Vec<settings::Assignment>,
    }
    thread_local! {
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
        static TRAY_AVAILABLE: Cell<bool> = const { Cell::new(false) };
        static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
        static DISPLAY_REFRESH_PENDING: Cell<bool> = const { Cell::new(false) };
        static WHEEL_REMAINDER: Cell<i32> = const { Cell::new(0) };
    }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
    unsafe fn scroll_info(hwnd: HWND, bar: i32) -> SCROLLINFO {
        let mut info = SCROLLINFO {
            cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
            fMask: SIF_ALL,
            ..Default::default()
        };
        GetScrollInfo(hwnd, bar, &mut info);
        info
    }
    struct ScrollShift {
        parent: HWND,
        dx: i32,
        dy: i32,
    }
    unsafe extern "system" fn shift_child(hwnd: HWND, data: LPARAM) -> i32 {
        let shift = &*(data as *const ScrollShift);
        if GetParent(hwnd) != shift.parent || GetDlgCtrlID(hwnd) == STATUS as i32 {
            return 1;
        }
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect) != 0 {
            let mut origin = POINT {
                x: rect.left,
                y: rect.top,
            };
            MapWindowPoints(ptr::null_mut(), shift.parent, &mut origin, 1);
            SetWindowPos(
                hwnd,
                ptr::null_mut(),
                origin.x + shift.dx,
                origin.y + shift.dy,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        1
    }
    unsafe fn move_scroll(hwnd: HWND, bar: i32, previous: i32, next: i32) {
        let delta = previous - next;
        if delta != 0 {
            let shift = ScrollShift {
                parent: hwnd,
                dx: if bar == SB_HORZ { delta } else { 0 },
                dy: if bar == SB_VERT { delta } else { 0 },
            };
            EnumChildWindows(
                hwnd,
                Some(shift_child),
                (&shift as *const ScrollShift) as LPARAM,
            );
            InvalidateRect(hwnd, ptr::null(), 1);
        }
    }
    unsafe fn scroll_to(hwnd: HWND, bar: i32, target: i32) {
        let old = scroll_info(hwnd, bar);
        let info = SCROLLINFO {
            cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
            fMask: SIF_POS | SIF_DISABLENOSCROLL,
            nPos: target,
            ..Default::default()
        };
        let actual = SetScrollInfo(hwnd, bar, &info, 1);
        move_scroll(hwnd, bar, old.nPos, actual);
    }
    unsafe fn update_scrollbars(hwnd: HWND) {
        let mut client = RECT::default();
        if GetClientRect(hwnd, &mut client) == 0 {
            return;
        }
        for (bar, content, page) in [
            (SB_HORZ, scroll::CONTENT_WIDTH, client.right - client.left),
            (
                SB_VERT,
                scroll::CONTENT_HEIGHT,
                scroll::viewport_height(client.bottom - client.top),
            ),
        ] {
            let old = scroll_info(hwnd, bar).nPos;
            let info = SCROLLINFO {
                cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
                fMask: SIF_RANGE | SIF_PAGE | SIF_POS | SIF_DISABLENOSCROLL,
                nMin: 0,
                nMax: content - 1,
                nPage: page.max(0) as u32,
                nPos: scroll::clamp(old, content, page),
                ..Default::default()
            };
            let actual = SetScrollInfo(hwnd, bar, &info, 1);
            move_scroll(hwnd, bar, old, actual);
        }
    }
    unsafe fn dock_status(hwnd: HWND) {
        let status = GetDlgItem(hwnd, STATUS as i32);
        let mut client = RECT::default();
        if status.is_null() || GetClientRect(hwnd, &mut client) == 0 {
            return;
        }
        if let Some((x, y, width, height)) =
            scroll::status_rect(client.right - client.left, client.bottom - client.top)
        {
            SetWindowPos(status, HWND_TOP, x, y, width, height, SWP_NOACTIVATE);
        }
    }
    unsafe fn reveal_focused_control(hwnd: HWND) {
        let focus = GetFocus();
        if focus.is_null()
            || GetAncestor(focus, GA_ROOT) != hwnd
            || GetDlgCtrlID(focus) == STATUS as i32
        {
            return;
        }
        let mut rect = RECT::default();
        let mut client = RECT::default();
        if GetWindowRect(focus, &mut rect) == 0 || GetClientRect(hwnd, &mut client) == 0 {
            return;
        }
        let mut top_left = POINT {
            x: rect.left,
            y: rect.top,
        };
        let mut bottom_right = POINT {
            x: rect.right,
            y: rect.bottom,
        };
        if ScreenToClient(hwnd, &mut top_left) == 0 || ScreenToClient(hwnd, &mut bottom_right) == 0
        {
            return;
        }
        for (bar, start, end, limit) in [
            (SB_HORZ, top_left.x, bottom_right.x, client.right),
            (
                SB_VERT,
                top_left.y,
                bottom_right.y,
                scroll::viewport_height(client.bottom),
            ),
        ] {
            let offset = if start < 0 {
                start
            } else if end > limit {
                end - limit
            } else {
                0
            };
            if offset != 0 {
                let current = scroll_info(hwnd, bar).nPos;
                scroll_to(hwnd, bar, current.saturating_add(offset));
            }
        }
    }
    fn initial_window_bounds() -> (i32, i32, i32, i32) {
        let mut work = RECT::default();
        if unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0) }
            == 0
        {
            return (CW_USEDEFAULT, CW_USEDEFAULT, 615, 735);
        }
        let available_width = work.right.saturating_sub(work.left);
        let available_height = work.bottom.saturating_sub(work.top);
        if available_width <= 0 || available_height <= 0 {
            return (CW_USEDEFAULT, CW_USEDEFAULT, 615, 735);
        }
        let width = 615.min(available_width);
        let height = 735.min(available_height);
        (
            work.left + (available_width - width) / 2,
            work.top + (available_height - height) / 2,
            width,
            height,
        )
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
        let paused = STATE.with(|slot| {
            slot.try_borrow()
                .ok()
                .and_then(|state| state.as_ref().map(|state| state.manually_paused))
                .unwrap_or(false)
        });
        let added = AppendMenuW(
            menu,
            MF_STRING,
            TRAY_OPEN as usize,
            wide("Open controls").as_ptr(),
        ) != 0
            && AppendMenuW(
                menu,
                MF_STRING,
                TRAY_PAUSE as usize,
                wide(if paused { "Resume all" } else { "Pause all" }).as_ptr(),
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
            TRAY_PAUSE => STATE.with(|s| {
                if let Some(state) = s.borrow_mut().as_mut() {
                    let message = toggle_manual_pause(state);
                    set_text(state.status, &message);
                }
            }),
            TRAY_STOP => STATE.with(|s| {
                if let Some(state) = s.borrow_mut().as_mut() {
                    stop_all(state);
                    set_text(state.status, "Stop requested for all wallpapers.");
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
        let filter: Vec<u16> = if exe {
            "Executables\0*.exe\0All files\0*.*\0\0"
                .encode_utf16()
                .collect()
        } else {
            library_import::file_dialog_filter()
        };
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
    unsafe fn choose_project_asset(
        owner: HWND,
        project: &std::path::Path,
    ) -> Result<Option<PathBuf>, String> {
        let mut buffer = vec![0u16; 32768];
        let filter: Vec<u16> = "All files\0*.*\0\0".encode_utf16().collect();
        let initial: Vec<u16> = project
            .parent()
            .ok_or("Project folder is unavailable.")?
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrInitialDir = initial.as_ptr();
        ofn.lpstrFile = buffer.as_mut_ptr();
        ofn.nMaxFile = buffer.len() as u32;
        ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut ofn) == 0 {
            let error = CommDlgExtendedError();
            return if error == 0 {
                Ok(None)
            } else {
                Err(format!("Could not open the file picker (0x{error:08x})."))
            };
        }
        let end = buffer
            .iter()
            .position(|&unit| unit == 0)
            .ok_or("Selected file path is too long.")?;
        Ok(Some(PathBuf::from(OsString::from_wide(&buffer[..end]))))
    }
    unsafe fn choose_layer_image(owner: HWND, caption: &str) -> Result<Option<PathBuf>, String> {
        let mut buffer = vec![0u16; 32768];
        let filter: Vec<u16> = "Images\0*.png;*.jpg;*.jpeg;*.gif;*.webp;*.bmp\0All files\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title = wide(caption);
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrTitle = title.as_ptr();
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buffer.as_mut_ptr();
        ofn.nMaxFile = buffer.len() as u32;
        ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut ofn) == 0 {
            let error = CommDlgExtendedError();
            return if error == 0 {
                Ok(None)
            } else {
                Err(format!("Could not open the image picker (0x{error:08x})."))
            };
        }
        let end = buffer
            .iter()
            .position(|&unit| unit == 0)
            .ok_or("Selected image path is too long.")?;
        Ok(Some(PathBuf::from(OsString::from_wide(&buffer[..end]))))
    }
    fn choose_folder(owner: HWND) -> Result<Option<PathBuf>, String> {
        choose_folder_with_title(owner, "Choose a folder containing wallpapers")
    }
    fn choose_folder_with_title(owner: HWND, caption: &str) -> Result<Option<PathBuf>, String> {
        struct ComGuard;
        impl Drop for ComGuard {
            fn drop(&mut self) {
                unsafe { CoUninitialize() }
            }
        }
        let result = unsafe { CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) };
        if result < 0 {
            return Err(format!(
                "Could not open the folder picker (0x{:08x}).",
                result as u32
            ));
        }
        let _com = ComGuard;
        let title = wide(caption);
        let mut display_name = [0u16; 260];
        let info = BROWSEINFOW {
            hwndOwner: owner,
            pszDisplayName: display_name.as_mut_ptr(),
            lpszTitle: title.as_ptr(),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX,
            ..Default::default()
        };
        unsafe {
            let item = SHBrowseForFolderW(&info);
            if item.is_null() {
                return Ok(None);
            }
            let mut buffer = vec![0u16; 32768];
            let ok = SHGetPathFromIDListEx(item, buffer.as_mut_ptr(), buffer.len() as u32, 0);
            CoTaskMemFree(item.cast());
            if ok == 0 {
                return Err("Could not read the selected folder path.".into());
            }
            let length = buffer
                .iter()
                .position(|unit| *unit == 0)
                .ok_or("Folder path is too long.")?;
            Ok(Some(PathBuf::from(OsString::from_wide(&buffer[..length]))))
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
    fn refresh_monitors() -> Result<(), String> {
        let (combo, status, selected, was_available) = STATE.with(|slot| {
            let state = slot
                .try_borrow()
                .map_err(|_| "Controls are busy".to_string())?;
            let state = state.as_ref().ok_or("Controls are not ready")?;
            let index = unsafe { SendMessageW(state.monitor, CB_GETCURSEL, 0, 0) };
            let choice = usize::try_from(index)
                .ok()
                .and_then(|i| state.choices.get(i));
            let selected = choice.and_then(|choice| choice.device.clone());
            let was_available = choice.is_none_or(|choice| choice.available);
            Ok::<_, String>((state.monitor, state.status, selected, was_available))
        })?;
        let devices = monitors::enumerate()
            .map_err(|e| format!("Could not refresh monitors: {e}"))?
            .into_iter()
            .map(|monitor| (monitor.name, monitor.primary))
            .collect::<Vec<_>>();
        let (choices, selected_index) = monitor_choice::choices(&devices, selected.as_deref());
        unsafe {
            SendMessageW(combo, CB_RESETCONTENT, 0, 0);
            for choice in &choices {
                if SendMessageW(
                    combo,
                    CB_ADDSTRING,
                    0,
                    wide(&choice.label).as_ptr() as LPARAM,
                ) < 0
                {
                    return Err("Could not update monitor list.".into());
                }
            }
            if SendMessageW(combo, CB_SETCURSEL, selected_index, 0) < 0 {
                return Err("Could not select monitor.".into());
            }
        }
        let available = choices[selected_index].available;
        STATE.with(|slot| {
            let mut state = slot
                .try_borrow_mut()
                .map_err(|_| "Controls are busy".to_string())?;
            state.as_mut().ok_or("Controls are not ready")?.choices = choices;
            Ok::<_, String>(())
        })?;
        if !available {
            unsafe {
                set_text(
                    status,
                    "Selected monitor is unavailable. Reconnect it or choose another monitor.",
                );
            }
        } else if !was_available {
            unsafe {
                set_text(status, "Selected monitor is available.");
            }
        }
        Ok(())
    }
    fn toggle_manual_pause(state: &mut State) -> String {
        state.manually_paused = !state.manually_paused;
        if let Some(rotation) = state.rotation.as_mut() {
            rotation.schedule.postpone(Instant::now());
        }
        let desired = state.manually_paused;
        let mut failures = 0usize;
        state.players.retain_mut(|_, player| {
            if player
                .manual
                .as_ref()
                .is_none_or(|sender| sender.set(desired).is_err())
            {
                failures += 1;
            }
            true
        });
        state.pending.retain_mut(|_, pending| {
            if pending
                .player
                .manual
                .as_ref()
                .is_none_or(|sender| sender.set(desired).is_err())
            {
                failures += 1;
            }
            true
        });
        unsafe {
            set_text(
                state.pause_button,
                if desired { "Resume all" } else { "Pause all" },
            );
        }
        if failures > 0 {
            return format!("Manual control unavailable for {failures} player(s).");
        }
        if desired {
            "Pause requested for all wallpapers.".into()
        } else {
            "Resume requested. Automatic pauses may still apply.".into()
        }
    }
    fn disable_rotation(state: &mut State) {
        state.rotation = None;
        state.pending_rotation_restore = None;
        unsafe {
            SendMessageW(state.rotate_checkbox, BM_SETCHECK, 0, 0);
            EnableWindow(state.rotate_seconds, 1);
            EnableWindow(state.shuffle_rotation, 1);
        }
    }
    fn enable_rotation(state: &mut State, now: Instant) -> Result<(), String> {
        let interval_text = unsafe { text(state.rotate_seconds) };
        let interval = interval_text
            .to_str()
            .and_then(rotation::parse_interval)
            .ok_or("Auto-change interval must be 5 to 86400 seconds.")?;
        let target = selected_target(state)?;
        let shuffle = unsafe { SendMessageW(state.shuffle_rotation, BM_GETCHECK, 0, 0) }
            == BST_CHECKED as isize;
        enable_rotation_for(state, target, interval, shuffle, now)
    }
    fn enable_rotation_for(
        state: &mut State,
        target: Target,
        interval: Duration,
        shuffle: bool,
        now: Instant,
    ) -> Result<(), String> {
        if !state.players.contains(&target) || state.pending.has_conflict(&target) {
            return Err(
                "Start a wallpaper on the selected target before enabling auto-change.".into(),
            );
        }
        let monitor = match &target {
            Target::Desktop => None,
            Target::Monitor(name) => Some(name.clone()),
        };
        let assignment = state
            .assignments
            .iter()
            .find(|entry| settings::same_target(&entry.monitor, &monitor))
            .ok_or("The running wallpaper assignment is unavailable.")?;
        let cursor = assignment.media.clone();
        if settings::next_library_index(&state.library, Some(&cursor), |path| path.is_file())
            .is_none()
        {
            return Err("Add another available wallpaper to the library first.".into());
        }
        let mpv = mpv_path(state, false)?;
        if !mpv.is_file()
            && settings::next_library_index(&state.library, Some(&cursor), |path| {
                path.is_file()
                    && project::resolve(path).is_ok_and(|media| library_import::is_html(&media))
            })
            .is_none()
        {
            return Err("Choose a valid mpv executable or add another HTML wallpaper.".into());
        }
        let options = playback_options(state)?;
        let session = session_lock::SessionMonitor::new()
            .map_err(|error| format!("Session monitoring unavailable: {error}"))?;
        state.rotation = Some(Rotation {
            target,
            mpv,
            fit: assignment.fit,
            options,
            cursor,
            failed: rotation::FailedCandidates::default(),
            shuffle_order: shuffle.then(std::hash::RandomState::new),
            seconds: interval.as_secs(),
            schedule: rotation::Schedule::new(interval, now),
            session,
        });
        unsafe {
            EnableWindow(state.rotate_seconds, 0);
            EnableWindow(state.shuffle_rotation, 0);
        }
        Ok(())
    }
    fn remember_rotation(state: &mut State, enabled: bool) -> String {
        if !state.settings_readable {
            return "Settings are unavailable; auto-change preference was not changed.".into();
        }
        let preference = if enabled {
            let Some(rotation) = state.rotation.as_ref() else {
                return "Enable auto-change before saving it for launch.".into();
            };
            Some(settings::RotationPreference {
                monitor: match &rotation.target {
                    Target::Desktop => None,
                    Target::Monitor(name) => Some(name.clone()),
                },
                seconds: rotation.seconds,
                shuffle: rotation.shuffle_order.is_some(),
            })
        } else {
            None
        };
        let result = settings::location()
            .map_err(settings::PreferenceError::Read)
            .and_then(|path| settings::set_rotation_on_launch(&path, preference.clone()));
        if let Err(error) = result {
            if matches!(error, settings::PreferenceError::Read(_)) {
                state.settings_readable = false;
            }
            return format!("Could not save auto-change preference: {error}");
        }
        state.saved_rotation = preference;
        if !enabled {
            state.pending_rotation_restore = None;
        }
        if enabled {
            "Auto-change saved for launch; enable Restore on app launch to use it.".into()
        } else {
            "Auto-change will not be restored at launch.".into()
        }
    }
    fn rotation_target(preference: &settings::RotationPreference) -> Target {
        preference
            .monitor
            .as_ref()
            .map_or(Target::Desktop, |name| Target::Monitor(name.clone()))
    }
    fn resume_rotation_when_ready(state: &mut State, now: Instant) -> Option<String> {
        let pending = state.pending_rotation_restore.take()?;
        let preference = &pending.preference;
        let target = rotation_target(preference);
        if state.pending.contains(&target) {
            state.pending_rotation_restore = Some(pending);
            return None;
        }
        if !state.players.contains(&target) {
            return Some("Auto-change was not restored: the saved wallpaper did not start.".into());
        }
        let selected = state.choices.iter().position(|choice| {
            choice.available && settings::same_target(&choice.device, &preference.monitor)
        });
        let Some(index) = selected else {
            return Some("Auto-change was not restored: the saved monitor is unavailable.".into());
        };
        match enable_rotation_for(
            state,
            target,
            Duration::from_secs(preference.seconds),
            preference.shuffle,
            now,
        ) {
            Ok(()) => {
                unsafe {
                    SendMessageW(state.monitor, CB_SETCURSEL, index, 0);
                    set_text(state.rotate_seconds, &preference.seconds.to_string());
                    SendMessageW(
                        state.shuffle_rotation,
                        BM_SETCHECK,
                        if preference.shuffle {
                            BST_CHECKED as usize
                        } else {
                            0
                        },
                        0,
                    );
                    SendMessageW(state.rotate_checkbox, BM_SETCHECK, BST_CHECKED as usize, 0);
                    if text(state.video) == pending.field_snapshot {
                        if let Some(assignment) = state
                            .assignments
                            .iter()
                            .find(|a| settings::same_target(&a.monitor, &preference.monitor))
                        {
                            let path: Vec<u16> = assignment
                                .media
                                .as_os_str()
                                .encode_wide()
                                .chain(Some(0))
                                .collect();
                            SetWindowTextW(state.video, path.as_ptr());
                            SendMessageW(state.fit, CB_SETCURSEL, assignment.fit.index(), 0);
                        }
                    }
                }
                Some("Saved auto-change resumed for the selected target.".into())
            }
            Err(error) => Some(format!("Auto-change was not restored: {error}")),
        }
    }
    fn rotation_deferred(rotation: &Rotation, active: rotation::PausePolicy) -> bool {
        let target = match &rotation.target {
            Target::Desktop => None,
            Target::Monitor(name) => {
                let Ok(displays) = monitors::enumerate() else {
                    return true;
                };
                let Some(display) = displays
                    .into_iter()
                    .find(|display| display.name.eq_ignore_ascii_case(name))
                else {
                    return true;
                };
                Some(fullscreen::Rectangle::from(display.rect))
            }
        };
        let policy = active.either(rotation.options.pause_policy());
        let foreground = fullscreen::pause_for(fullscreen::observe(), target, policy.maximized);
        let foreground = session_lock::pause_target(rotation.session.state(), foreground);
        let battery = if policy.battery {
            power::battery_pause(power::observe())
        } else {
            Some(false)
        };
        power::combine(foreground, battery) != Some(false)
    }
    fn rotation_tick(state: &mut State, now: Instant, interrupted: bool) {
        let Some(mut rotation) = state.rotation.take() else {
            return;
        };
        let Some(active_policy) = state
            .players
            .get(&rotation.target)
            .map(|player| player.pause_policy)
        else {
            disable_rotation(state);
            unsafe {
                set_text(
                    state.status,
                    "Auto-change stopped: the selected wallpaper is no longer running.",
                );
            }
            return;
        };
        if interrupted || state.manually_paused || state.pending.has_conflict(&rotation.target) {
            rotation.schedule.postpone(now);
        } else if rotation.schedule.due(now) {
            rotation.schedule.postpone(now);
            rotation.failed.retain_library(&state.library);
            if rotation_deferred(&rotation, active_policy) {
                unsafe {
                    set_text(
                        state.status,
                        "Auto-change deferred while playback is paused or visibility is unknown.",
                    );
                }
            } else if let Some(index) = {
                let monitor = match &rotation.target {
                    Target::Desktop => None,
                    Target::Monitor(name) => Some(name.clone()),
                };
                let playing = state
                    .assignments
                    .iter()
                    .find(|assignment| settings::same_target(&assignment.monitor, &monitor))
                    .map(|assignment| assignment.media.as_path());
                if let Some(order) = rotation.shuffle_order.as_ref() {
                    rotation::next_shuffled_candidate(
                        &state.library,
                        &rotation.cursor,
                        playing,
                        order,
                        |path| !rotation.failed.contains(path) && path.is_file(),
                    )
                } else {
                    rotation::next_candidate(&state.library, &rotation.cursor, playing, |path| {
                        !rotation.failed.contains(path) && path.is_file()
                    })
                }
            } {
                let next = state.library[index].clone();
                rotation.cursor = next.clone();
                if project::is_project(&next) && project::resolve(&next).is_err() {
                    rotation.failed.record(&next);
                    unsafe {
                        set_text(
                            state.status,
                            "Auto-change skipped an unavailable or invalid project.",
                        );
                    }
                    state.rotation = Some(rotation);
                    return;
                }
                match launch_configured(
                    state,
                    &rotation.mpv,
                    &next,
                    rotation.target.clone(),
                    rotation.fit,
                    true,
                    rotation.options,
                ) {
                    Ok(()) => unsafe {
                        set_text(state.status, "Auto-change: starting the next wallpaper.");
                    },
                    Err(error) => {
                        if !next.is_file() {
                            rotation.failed.record(&next);
                            unsafe {
                                set_text(
                                    state.status,
                                    "Auto-change skipped a file that became unavailable.",
                                );
                            }
                            state.rotation = Some(rotation);
                            return;
                        }
                        disable_rotation(state);
                        unsafe {
                            set_text(state.status, &format!("Auto-change stopped: {error}"));
                        }
                        return;
                    }
                }
            } else {
                let failed = !rotation.failed.is_empty();
                disable_rotation(state);
                unsafe {
                    set_text(
                        state.status,
                        if failed {
                            "Auto-change stopped: no other available library file. Re-enable to retry failed files."
                        } else {
                            "Auto-change stopped: no other available library file."
                        },
                    );
                }
                return;
            }
        }
        state.rotation = Some(rotation);
    }
    fn stop_all(state: &mut State) {
        state.preview_generation = state.preview_generation.wrapping_add(1);
        disable_rotation(state);
        state.pending.clear();
        state.players.clear();
        state.preview = None;
        unsafe {
            set_text(state.preview_button, "Preview");
        }
        state.playback_status.clear();
    }
    fn toggle_preview(state: &mut State) -> String {
        state.preview_generation = state.preview_generation.wrapping_add(1);
        if state.preview.take().is_some() {
            unsafe {
                set_text(state.preview_button, "Preview");
            }
            return "Preview closed.".into();
        }
        match start_preview(state) {
            Ok((_, true)) => {
                "Trusted HTML preview requested; audio mute requested. Preview uses separate browser data."
                    .into()
            }
            Ok((true, false)) => {
                "Preview started without sound. Display ratio unavailable; using 16:9.".into()
            }
            Ok((false, false)) => "Preview started without sound. Playback is not yet verified.".into(),
            Err(error) => error,
        }
    }
    fn preview_geometry(target: &Target) -> Option<(u32, u32)> {
        let displays = monitors::enumerate().ok()?;
        let rects: Vec<_> = displays
            .iter()
            .filter(|display| match target {
                Target::Desktop => true,
                Target::Monitor(name) => display.name.eq_ignore_ascii_case(name),
            })
            .map(|display| {
                (
                    display.rect.left,
                    display.rect.top,
                    display.rect.right,
                    display.rect.bottom,
                )
            })
            .collect();
        crate::fit::preview_display_bounds(&rects)
    }
    fn mpv_path(state: &State, required: bool) -> Result<PathBuf, String> {
        let value = PathBuf::from(unsafe { text(state.mpv) });
        if value.as_os_str().is_empty() && !required {
            return Ok(PathBuf::new());
        }
        let path = paths::absolute_input(&value)
            .map_err(|e| format!("Could not resolve mpv path: {e}"))?;
        if required && !path.is_file() {
            return Err("Choose a valid mpv executable.".into());
        }
        Ok(path)
    }
    fn web_command(
        page: &std::path::Path,
        target: &Target,
        preview: bool,
    ) -> Result<(Command, PathBuf), String> {
        let host = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("web-experiment.exe");
        if !host.is_file() {
            return Err("HTML support requires web-experiment.exe and WebView2Loader.dll beside this application.".into());
        }
        let settings =
            settings::location().map_err(|e| format!("Could not locate web profiles: {e}"))?;
        let root = settings
            .parent()
            .ok_or("Could not locate web profiles.")?
            .join("WebProfiles");
        let monitor = match target {
            Target::Desktop => None,
            Target::Monitor(name) => Some(name.as_str()),
        };
        let profile = if preview {
            web_profiles::for_preview(&root, page, monitor)
        } else {
            web_profiles::for_assignment(&root, page, monitor)
        }
        .map_err(|e| format!("Could not prepare web profile: {e}"))?;
        let mut command = Command::new(host);
        command.arg(page).arg(&profile).arg("--stay");
        Ok((command, profile))
    }
    fn start_preview(state: &mut State) -> Result<(bool, bool), String> {
        let media = paths::absolute_input(&PathBuf::from(unsafe { text(state.video) }))
            .map_err(|e| format!("Could not resolve media path: {e}"))?;
        if !media.is_file() {
            return Err(format!("Media file is missing: {}", media.display()));
        }
        let media = project::resolve(&media)?;
        start_preview_media(state, &media)
    }
    fn start_preview_media(
        state: &mut State,
        media: &std::path::Path,
    ) -> Result<(bool, bool), String> {
        let web = library_import::is_html(media);
        let mpv = mpv_path(state, !web)?;
        let fit_index = unsafe { SendMessageW(state.fit, CB_GETCURSEL, 0, 0) };
        let fit = usize::try_from(fit_index)
            .ok()
            .and_then(Fit::from_index)
            .ok_or("Choose a scaling mode.")?;
        let target = selected_target(state).ok();
        let geometry = target.as_ref().and_then(preview_geometry);
        let (width, height) = geometry.unwrap_or((640, 360));
        let (mut command, job) = if web {
            let (command, profile) =
                web_command(media, target.as_ref().unwrap_or(&Target::Desktop), true)?;
            (command, state.web_jobs.for_profile(&profile)?)
        } else {
            (Command::new(mpv), Rc::new(Job::new()?))
        };
        if !web {
            command
                .args([
                    "--no-config",
                    "--no-terminal",
                    "--no-input-terminal",
                    "--audio=no",
                    "--loop-file=inf",
                    "--image-display-duration=inf",
                    "--force-window=yes",
                    "--title=Rust Live Wallpaper Preview",
                    "--keepaspect-window=no",
                    "--really-quiet",
                ])
                .args(fit.mpv_args())
                .arg(format!("--geometry={width}x{height}"))
                .arg("--")
                .arg(media);
        }
        let child = command
            .creation_flags(0x08000000)
            .stdin(if web { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Could not start preview: {e}"))?;
        let mut preview = Player {
            child,
            _job: job,
            web,
            pause_policy: rotation::PausePolicy::default(),
            errors: None,
            manual: None,
            exited: None,
        };
        preview._job.assign(&preview.child)?;
        if web {
            let input = preview
                .child
                .stdin
                .take()
                .ok_or("Could not control web preview.")?;
            preview.manual = Some(
                manual::Sender::start(input, false, 0)
                    .map_err(|e| format!("Could not control web preview: {e}"))?,
            );
        }
        let stderr = preview
            .child
            .stderr
            .take()
            .ok_or("Could not capture preview errors.")?;
        preview.errors = Some(
            diagnostics::Capture::start(stderr)
                .map_err(|e| format!("Could not capture preview errors: {e}"))?,
        );
        state.preview = Some(preview);
        unsafe {
            set_text(state.preview_button, "Close preview");
        }
        Ok((geometry.is_none(), web))
    }
    fn launch_target(
        state: &mut State,
        mpv: &std::path::Path,
        video: &std::path::Path,
        target: Target,
        fit: Fit,
        save: bool,
    ) -> Result<(), String> {
        let options = playback_options(state)?;
        launch_configured(state, mpv, video, target, fit, save, options)
    }
    fn playback_options(state: &State) -> Result<PlaybackOptions, String> {
        let volume_text = unsafe { text(state.volume) };
        let audio_volume = volume_text
            .to_str()
            .and_then(volume::parse)
            .ok_or("Audio volume must be a whole number from 0 to 100.")?;
        Ok(PlaybackOptions {
            battery: unsafe { SendMessageW(state.battery, BM_GETCHECK, 0, 0) }
                == BST_CHECKED as isize,
            maximized: unsafe { SendMessageW(state.maximized, BM_GETCHECK, 0, 0) }
                == BST_CHECKED as isize,
            fast_rendering: unsafe { SendMessageW(state.fast_rendering, BM_GETCHECK, 0, 0) }
                == BST_CHECKED as isize,
            audio_volume,
        })
    }
    fn launch_configured(
        state: &mut State,
        mpv: &std::path::Path,
        video: &std::path::Path,
        target: Target,
        fit: Fit,
        save: bool,
        options: PlaybackOptions,
    ) -> Result<(), String> {
        if !video.is_file() {
            return Err(format!("Media file is missing: {}", video.display()));
        }
        let media = project::resolve(video)?;
        let web = library_import::is_html(&media);
        if !web && !mpv.is_file() {
            return Err("Choose a valid mpv executable.".into());
        }
        let PlaybackOptions {
            battery,
            maximized,
            fast_rendering,
            audio_volume,
        } = options;
        if let Target::Monitor(name) = &target {
            let connected =
                monitors::enumerate().map_err(|e| format!("Could not list monitors: {e}"))?;
            if !connected.iter().any(|m| m.name.eq_ignore_ascii_case(name)) {
                return Err(format!("Monitor is not connected: {name}"));
            }
        }
        let (mut command, job) = if web {
            let (mut command, profile) = web_command(&media, &target, false)?;
            command.args(["--pause-when-fullscreen", "--notify-ready"]);
            (command, state.web_jobs.for_profile(&profile)?)
        } else {
            let host = std::env::current_exe()
                .map_err(|e| e.to_string())?
                .with_file_name("video-experiment.exe");
            if !host.is_file() {
                return Err("video-experiment.exe must be beside this application.".into());
            }
            let mut command = Command::new(host);
            command.arg(mpv).arg(&media).args([
                "--stay",
                "--pause-when-fullscreen",
                "--notify-ready",
                "--prepare-raised-desktop",
                "--fit",
                fit.name(),
                "--volume",
                &audio_volume.to_string(),
                "--manual-control",
                if state.manually_paused {
                    "paused"
                } else {
                    "running"
                },
            ]);
            (command, Rc::new(Job::new()?))
        };
        if battery {
            command.arg("--pause-on-battery");
        }
        if maximized {
            command.arg("--pause-when-maximized");
        }
        if fast_rendering && !web {
            command.arg("--fast-rendering");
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
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Could not start player: {e}"))?;
        let mut player = Player {
            child,
            _job: job,
            web,
            pause_policy: options.pause_policy(),
            errors: None,
            manual: None,
            exited: None,
        };
        player._job.assign(&player.child)?;
        let input = player
            .child
            .stdin
            .take()
            .ok_or("Could not open manual control.")?;
        player.manual = Some(
            manual::Sender::start(input, state.manually_paused, audio_volume)
                .map_err(|e| format!("Could not open manual control: {e}"))?,
        );
        let stderr = player
            .child
            .stderr
            .take()
            .ok_or("Could not capture player errors.")?;
        player.errors = Some(
            diagnostics::Capture::start(stderr)
                .map_err(|e| format!("Could not capture player errors: {e}"))?,
        );
        let stdout = player
            .child
            .stdout
            .take()
            .ok_or("Could not monitor player readiness.")?;
        let signal = ready::Readiness::start(stdout)
            .map_err(|e| format!("Could not monitor player readiness: {e}"))?;
        state.pending.insert(
            target,
            Pending {
                player,
                signal,
                started: Instant::now(),
                result: None,
                save: save.then(|| SaveRequest {
                    mpv: mpv.to_path_buf(),
                    media: video.to_path_buf(),
                    audio_volume,
                    volume_generation: state.volume_generation,
                    fit,
                }),
            },
        );
        Ok(())
    }
    fn start(state: &mut State) -> Result<Option<String>, String> {
        let video = paths::absolute_input(&PathBuf::from(unsafe { text(state.video) }))
            .map_err(|e| format!("Could not resolve media path: {e}"))?;
        start_file(state, video)
    }
    fn start_file(state: &mut State, video: PathBuf) -> Result<Option<String>, String> {
        let media = project::resolve(&video)?;
        let web = library_import::is_html(&media);
        let mpv = mpv_path(state, !web)?;
        let target = selected_target(state)?;
        let monitor = match &target {
            Target::Desktop => None,
            Target::Monitor(name) => Some(name.clone()),
        };
        let fit_index = unsafe { SendMessageW(state.fit, CB_GETCURSEL, 0, 0) };
        let fit = usize::try_from(fit_index)
            .ok()
            .and_then(Fit::from_index)
            .ok_or("Choose a scaling mode.")?;
        let mut assignments = state.assignments.clone();
        settings::update_assignment(&mut assignments, monitor, video.clone(), fit)
            .map_err(|e| format!("Could not update assignments: {e}"))?;
        launch_target(state, &mpv, &video, target, fit, true)?;
        Ok(
            web.then(|| {
                "Starting trusted HTML wallpaper; browser audio is requested muted.".into()
            }),
        )
    }
    fn start_adjacent(state: &mut State, previous: bool) -> Result<Option<String>, String> {
        let current = paths::absolute_input(&PathBuf::from(unsafe { text(state.video) })).ok();
        let index = if previous {
            settings::previous_library_index(&state.library, current.as_deref(), |path| {
                path.is_file()
            })
        } else {
            settings::next_library_index(&state.library, current.as_deref(), |path| path.is_file())
        }
        .ok_or("No other available wallpaper in the library.")?;
        let next = state.library[index].clone();
        let result = start_file(state, next.clone())?;
        let text: Vec<u16> = next.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            SetWindowTextW(state.video, text.as_ptr());
        }
        Ok(result)
    }
    fn save_ready(state: &mut State, target: &Target, request: SaveRequest) -> Option<String> {
        let monitor = match target {
            Target::Desktop => None,
            Target::Monitor(name) => Some(name.clone()),
        };
        let mut assignments = state.assignments.clone();
        if let Err(e) = settings::update_assignment(
            &mut assignments,
            monitor.clone(),
            request.media.clone(),
            request.fit,
        ) {
            return Some(format!("Settings not saved: {e}"));
        }
        state.assignments = assignments;
        if !state.settings_readable {
            return Some(
                state
                    .settings_warning
                    .clone()
                    .unwrap_or_else(|| "Saved settings are unavailable; original retained.".into()),
            );
        }
        let saved_volume = if request.volume_generation == state.volume_generation {
            request.audio_volume
        } else {
            state.saved_volume
        };
        let result = settings::location()
            .map_err(settings::PreferenceError::Read)
            .and_then(|path| {
                settings::save_if_readable(
                    &path,
                    &settings::Settings {
                        mpv: request.mpv,
                        media: request.media,
                        monitor,
                        assignments: state.assignments.clone(),
                        library: state.library.clone(),
                        pause_on_battery: state.battery_enabled,
                        pause_on_maximized: state.maximized_enabled,
                        fast_rendering: state.fast_rendering_enabled,
                        audio_volume: saved_volume,
                        restore_on_launch: state.restore_on_launch,
                        rotation_on_launch: state.saved_rotation.clone(),
                    },
                )
            });
        match result {
            Ok(()) => {
                state.saved_volume = saved_volume;
                None
            }
            Err(error) => {
                if matches!(error, settings::PreferenceError::Read(_)) {
                    state.settings_readable = false;
                }
                Some(format!("Settings not saved: {error}"))
            }
        }
    }
    fn forget_saved(state: &mut State) -> String {
        if !state.settings_readable {
            return "Settings are unavailable; saved wallpaper was not changed.".into();
        }
        let target = match selected_target(state) {
            Ok(target) => target,
            Err(error) => return error,
        };
        if state.pending.has_conflict(&target) {
            return "Wait for the pending wallpaper to start, or stop it, before forgetting."
                .into();
        }
        let monitor = match &target {
            Target::Desktop => None,
            Target::Monitor(name) => Some(name.clone()),
        };
        if state.rotation.as_ref().is_some_and(|rotation| {
            let rotating = match &rotation.target {
                Target::Desktop => None,
                Target::Monitor(name) => Some(name.clone()),
            };
            settings::same_target(&rotating, &monitor)
        }) {
            return "Stop auto-change for this target before forgetting its saved wallpaper."
                .into();
        }
        let result = settings::location()
            .map_err(settings::PreferenceError::Read)
            .and_then(|path| settings::forget_assignment(&path, &monitor));
        match result {
            Ok(saved_removed) => {
                let before = state.assignments.len();
                state
                    .assignments
                    .retain(|assignment| !settings::same_target(&assignment.monitor, &monitor));
                let memory_removed = before != state.assignments.len();
                if state
                    .saved_rotation
                    .as_ref()
                    .is_some_and(|rotation| settings::same_target(&rotation.monitor, &monitor))
                {
                    state.saved_rotation = None;
                    state.pending_rotation_restore = None;
                    unsafe {
                        SendMessageW(state.restore_rotation, BM_SETCHECK, 0, 0);
                    }
                }
                if saved_removed || memory_removed {
                    "Saved wallpaper forgotten; playback was not changed.".into()
                } else {
                    "No saved wallpaper for the selected target.".into()
                }
            }
            Err(error) => {
                if matches!(error, settings::PreferenceError::Read(_)) {
                    state.settings_readable = false;
                }
                format!("Could not forget saved wallpaper: {error}")
            }
        }
    }
    fn apply_volume(state: &mut State) -> String {
        let value = unsafe { text(state.volume) };
        let Some(volume) = value.to_str().and_then(volume::parse) else {
            return "Audio volume must be a whole number from 0 to 100.".into();
        };
        if !state.settings_readable {
            return "Settings are unavailable; audio volume was not changed.".into();
        }
        let result = settings::location()
            .map_err(settings::PreferenceError::Read)
            .and_then(|path| settings::set_audio_volume(&path, volume));
        if let Err(error) = result {
            if matches!(error, settings::PreferenceError::Read(_)) {
                state.settings_readable = false;
            }
            return format!("Could not save audio volume: {error}");
        }
        state.saved_volume = volume;
        state.volume_generation = state.volume_generation.wrapping_add(1);
        if let Some(rotation) = state.rotation.as_mut() {
            rotation.options.audio_volume = volume;
        }
        let mut failures = 0usize;
        let mut muted_web = 0usize;
        state.players.retain_mut(|_, player| {
            if player.web {
                muted_web += 1;
                return true;
            }
            if player
                .manual
                .as_ref()
                .is_none_or(|sender| sender.set_volume(volume).is_err())
            {
                failures += 1;
            }
            true
        });
        state.pending.retain_mut(|_, pending| {
            if pending.player.web {
                muted_web += 1;
                return true;
            }
            if pending
                .player
                .manual
                .as_ref()
                .is_none_or(|sender| sender.set_volume(volume).is_err())
            {
                failures += 1;
            }
            true
        });
        if failures == 0 && muted_web > 0 {
            "Audio volume saved and requested for media players. HTML requests muted audio.".into()
        } else if failures == 0 {
            "Audio volume saved and requested for all wallpapers.".into()
        } else {
            format!("Audio volume saved; control unavailable for {failures} player(s).")
        }
    }
    fn set_restore_preference(state: &mut State, enabled: bool) -> String {
        if !state.settings_readable {
            return "Settings are unavailable; the previous choice was retained.".into();
        }
        let path = match settings::location() {
            Ok(path) => path,
            Err(error) => return format!("Could not update settings: {error}"),
        };
        match settings::set_restore_on_launch(&path, enabled) {
            Ok(()) => {
                state.restore_on_launch = enabled;
                if !enabled {
                    state.pending_rotation_restore = None;
                }
                if state
                    .settings_warning
                    .as_deref()
                    .is_some_and(|warning| warning.starts_with("Could not update settings:"))
                {
                    state.settings_warning = None;
                }
                if enabled {
                    "Saved wallpapers will be restored when this app opens.".into()
                } else {
                    "Automatic restore on app launch is off.".into()
                }
            }
            Err(error) => {
                if matches!(error, settings::PreferenceError::Read(_)) {
                    state.settings_readable = false;
                }
                let warning = format!("Could not update settings: {error}");
                state.settings_warning = Some(warning.clone());
                warning
            }
        }
    }
    fn set_fast_rendering_preference(state: &mut State, enabled: bool) -> String {
        if !state.settings_readable {
            return "Settings are unavailable; the previous choice was retained.".into();
        }
        let path = match settings::location() {
            Ok(path) => path,
            Err(error) => return format!("Could not update settings: {error}"),
        };
        match settings::set_fast_rendering(&path, enabled) {
            Ok(()) => {
                state.fast_rendering_enabled = enabled;
                if let Some(rotation) = state.rotation.as_mut() {
                    rotation.options.fast_rendering = enabled;
                }
                if state
                    .settings_warning
                    .as_deref()
                    .is_some_and(|warning| warning.starts_with("Could not update settings:"))
                {
                    state.settings_warning = None;
                }
                if enabled {
                    "Fast rendering will apply to the next start or restore.".into()
                } else {
                    "Default rendering will apply to the next start or restore.".into()
                }
            }
            Err(error) => {
                if matches!(error, settings::PreferenceError::Read(_)) {
                    state.settings_readable = false;
                }
                let warning = format!("Could not update settings: {error}");
                state.settings_warning = Some(warning.clone());
                warning
            }
        }
    }
    fn set_pause_preference(
        state: &mut State,
        preference: settings::PausePreference,
        enabled: bool,
    ) -> String {
        if !state.settings_readable {
            return "Settings are unavailable; the previous choice was retained.".into();
        }
        let path = match settings::location() {
            Ok(path) => path,
            Err(error) => return format!("Could not update settings: {error}"),
        };
        match settings::set_pause_preference(&path, preference, enabled) {
            Ok(()) => {
                match preference {
                    settings::PausePreference::Battery => {
                        state.battery_enabled = enabled;
                        if let Some(rotation) = state.rotation.as_mut() {
                            rotation.options.battery = enabled;
                        }
                    }
                    settings::PausePreference::Maximized => {
                        state.maximized_enabled = enabled;
                        if let Some(rotation) = state.rotation.as_mut() {
                            rotation.options.maximized = enabled;
                        }
                    }
                }
                if state
                    .settings_warning
                    .as_deref()
                    .is_some_and(|warning| warning.starts_with("Could not update settings:"))
                {
                    state.settings_warning = None;
                }
                "Pause preference saved for the next start or automatic change.".into()
            }
            Err(error) => {
                if matches!(error, settings::PreferenceError::Read(_)) {
                    state.settings_readable = false;
                }
                let warning = format!("Could not update settings: {error}");
                state.settings_warning = Some(warning.clone());
                warning
            }
        }
    }
    fn set_windows_startup(state: &mut State, enabled: bool) -> String {
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(error) => return format!("Could not locate application: {error}"),
        };
        match startup::set(&exe, enabled) {
            Ok(()) => {
                state.startup_enabled = enabled;
                if enabled {
                    "App registered for sign-in. Enable restore on launch to start wallpapers."
                        .into()
                } else {
                    "Windows startup is off.".into()
                }
            }
            Err(error) => {
                if matches!(startup::status(&exe), Ok(startup::Status::Conflict)) {
                    unsafe {
                        EnableWindow(state.startup_checkbox, 0);
                    }
                }
                format!("Could not change Windows startup: {error}")
            }
        }
    }
    unsafe fn refresh_library(state: &State, selected: Option<usize>) -> Result<(), String> {
        SendMessageW(state.library_control, CB_RESETCONTENT, 0, 0);
        for entry in &state.library {
            let text: Vec<u16> = library_import::display_label(entry)
                .encode_wide()
                .chain(Some(0))
                .collect();
            if SendMessageW(
                state.library_control,
                CB_ADDSTRING,
                0,
                text.as_ptr() as LPARAM,
            ) < 0
            {
                return Err("Could not update wallpaper library.".into());
            }
        }
        if let Some(index) = selected {
            if SendMessageW(state.library_control, CB_SETCURSEL, index, 0) < 0 {
                return Err("Could not select library item.".into());
            }
        }
        Ok(())
    }
    fn set_editor_busy(state: &State, busy: bool) {
        unsafe {
            for control in [
                state.editor_title,
                state.editor_source,
                state.editor_load,
                state.editor_save,
                state.editor_create,
                state.editor_export,
                state.editor_assets,
                state.editor_check,
                state.editor_import,
                state.editor_add_asset,
                state.editor_preview,
                state.layer_create,
                state.layer_opacity,
                state.layer_load,
                state.layer_save_copy,
                state.layer_replace_base,
                state.layer_replace_overlay,
                state.layer_swap,
                state.layer_effect,
                state.layer_save_effect,
                state.layer_save_settings,
                state.layer_fit,
                state.layer_overlay_fit,
            ] {
                EnableWindow(control, if busy { 0 } else { 1 });
            }
        }
    }
    fn start_editor_create(state: &mut State) -> String {
        if state.editor_task.is_some() {
            return "A project operation is already running.".into();
        }
        let field_snapshot = unsafe { text(state.video) };
        let path = match paths::absolute_input(&PathBuf::from(&field_snapshot)) {
            Ok(path) => path,
            Err(error) => return format!("Could not resolve media path: {error}"),
        };
        let (sender, receiver) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("wallpaper-project-create".into())
            .spawn(move || {
                let result = project::create_next_to(&path);
                let _ = sender.send(EditorOutcome::Created {
                    field_snapshot,
                    result,
                });
            }) {
            Ok(_) => {
                state.editor_task = Some(EditorTask {
                    receiver,
                    cancel_export: None,
                    cancel_check: None,
                    cancel_import: None,
                });
                set_editor_busy(state, true);
                "Creating project...".into()
            }
            Err(error) => format!("Could not start project creation: {error}"),
        }
    }
    fn start_layered_create(
        state: &mut State,
        field_snapshot: OsString,
        overlay: PathBuf,
        parent: PathBuf,
        opacity: u8,
    ) -> String {
        if state.editor_task.is_some() {
            return "A project operation is already running.".into();
        }
        let base = match paths::absolute_input(&PathBuf::from(&field_snapshot)) {
            Ok(path) => path,
            Err(error) => return format!("Could not resolve base image path: {error}"),
        };
        let (sender, receiver) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("wallpaper-layered-create".into())
            .spawn(move || {
                let result = layered_scene::create_in_parent(&parent, &base, &overlay, opacity);
                let _ = sender.send(EditorOutcome::Created {
                    field_snapshot,
                    result,
                });
            }) {
            Ok(_) => {
                state.editor_task = Some(EditorTask {
                    receiver,
                    cancel_export: None,
                    cancel_check: None,
                    cancel_import: None,
                });
                set_editor_busy(state, true);
                "Creating layered project...".into()
            }
            Err(error) => format!("Could not start layered project creation: {error}"),
        }
    }
    fn layer_opacity(state: &State) -> Result<u8, &'static str> {
        let value = unsafe { text(state.layer_opacity) };
        value
            .to_str()
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|n| *n <= 100)
            .ok_or("Overlay opacity must be an integer from 0 to 100.")
    }
    fn start_layered_edit(state: &mut State, operation: usize) -> String {
        if state.editor_task.is_some() {
            return "A project operation is already running.".into();
        }
        let field_snapshot = unsafe { text(state.video) };
        let opacity_snapshot = unsafe { text(state.layer_opacity) };
        let effect_snapshot = unsafe { SendMessageW(state.layer_effect, CB_GETCURSEL, 0, 0) };
        let fit_snapshot = unsafe { SendMessageW(state.layer_fit, CB_GETCURSEL, 0, 0) };
        let overlay_fit_snapshot =
            unsafe { SendMessageW(state.layer_overlay_fit, CB_GETCURSEL, 0, 0) };
        let opacity = if operation == LAYER_SAVE_COPY || operation == LAYER_SAVE_SETTINGS {
            match layer_opacity(state) {
                Ok(value) => Some(value),
                Err(error) => return error.into(),
            }
        } else {
            None
        };
        let fit = if operation == LAYER_SAVE_SETTINGS {
            match (
                layered_scene::Fit::from_index(fit_snapshot),
                layered_scene::Fit::from_index(overlay_fit_snapshot),
            ) {
                (Some(base), Some(overlay)) => Some(layered_scene::Fits { base, overlay }),
                _ => return "Choose how both scene layers fit.".into(),
            }
        } else {
            None
        };
        let effect = if operation == LAYER_SAVE_EFFECT || operation == LAYER_SAVE_SETTINGS {
            match layered_scene::Effect::from_index(effect_snapshot) {
                Some(value) => Some(value),
                None => return "Choose a top-layer animation.".into(),
            }
        } else {
            None
        };
        let project = match paths::absolute_input(&PathBuf::from(&field_snapshot)) {
            Ok(path) => path,
            Err(error) => return format!("Could not resolve project path: {error}"),
        };
        let (sender, receiver) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("wallpaper-layered-edit".into())
            .spawn(move || {
                let result = if let (Some(opacity), Some(effect), Some(fit)) =
                    (opacity, effect, fit)
                {
                    EditorOutcome::Created {
                        field_snapshot,
                        result: layered_scene::copy_with_settings(&project, opacity, effect, fit),
                    }
                } else if let Some(opacity) = opacity {
                    EditorOutcome::Created {
                        field_snapshot,
                        result: layered_scene::copy_with_opacity(&project, opacity),
                    }
                } else if let Some(effect) = effect {
                    EditorOutcome::Created {
                        field_snapshot,
                        result: layered_scene::copy_with_effect(&project, effect),
                    }
                } else if operation == LAYER_SWAP {
                    EditorOutcome::Created {
                        field_snapshot,
                        result: layered_scene::copy_with_swapped_layers(&project),
                    }
                } else {
                    EditorOutcome::LayerLoaded {
                        field_snapshot,
                        opacity_snapshot,
                        effect_snapshot,
                        fit_snapshot,
                        overlay_fit_snapshot,
                        result: layered_scene::read_scene(&project)
                            .map(|scene| (scene.opacity, scene.effect, scene.fits)),
                    }
                };
                let _ = sender.send(result);
            }) {
            Ok(_) => {
                state.editor_task = Some(EditorTask {
                    receiver,
                    cancel_export: None,
                    cancel_check: None,
                    cancel_import: None,
                });
                set_editor_busy(state, true);
                if operation == LAYER_SAVE_SETTINGS {
                    "Saving scene copy with selected settings...".into()
                } else if operation == LAYER_SAVE_COPY {
                    "Saving layered scene copy...".into()
                } else if operation == LAYER_SAVE_EFFECT {
                    "Saving scene copy with selected animation...".into()
                } else if operation == LAYER_SWAP {
                    "Creating scene copy with swapped layers...".into()
                } else {
                    "Loading layered scene...".into()
                }
            }
            Err(error) => format!("Could not start layered scene operation: {error}"),
        }
    }
    fn start_layered_replacement(
        state: &mut State,
        field_snapshot: OsString,
        replacement: PathBuf,
        layer: layered_scene::Layer,
    ) -> String {
        if state.editor_task.is_some() {
            return "A project operation is already running.".into();
        }
        let project = match paths::absolute_input(&PathBuf::from(&field_snapshot)) {
            Ok(path) => path,
            Err(error) => return format!("Could not resolve project path: {error}"),
        };
        let (sender, receiver) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("wallpaper-layered-replace".into())
            .spawn(move || {
                let result = layered_scene::copy_with_replacement(&project, &replacement, layer);
                let _ = sender.send(EditorOutcome::Created {
                    field_snapshot,
                    result,
                });
            }) {
            Ok(_) => {
                state.editor_task = Some(EditorTask {
                    receiver,
                    cancel_export: None,
                    cancel_check: None,
                    cancel_import: None,
                });
                set_editor_busy(state, true);
                "Creating scene copy with replacement image...".into()
            }
            Err(error) => format!("Could not start layer replacement: {error}"),
        }
    }
    fn start_editor_load(state: &mut State) -> String {
        if state.editor_task.is_some() {
            return "A project operation is already running.".into();
        }
        let path = match paths::absolute_input(&PathBuf::from(unsafe { text(state.video) })) {
            Ok(path) => path,
            Err(error) => return format!("Could not resolve project path: {error}"),
        };
        let (sender, receiver) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("wallpaper-project-load".into())
            .spawn(move || {
                let result = project::read_for_edit(&path);
                let _ = sender.send(EditorOutcome::Loaded { path, result });
            }) {
            Ok(_) => {
                state.editor_task = Some(EditorTask {
                    receiver,
                    cancel_export: None,
                    cancel_check: None,
                    cancel_import: None,
                });
                set_editor_busy(state, true);
                "Loading project...".into()
            }
            Err(error) => format!("Could not start project load: {error}"),
        }
    }
    fn start_editor_save(state: &mut State) -> String {
        if state.editor_task.is_some() {
            return "A project operation is already running.".into();
        }
        let Some(base) = state.editor_base.clone() else {
            return "Load a project before saving a copy.".into();
        };
        let title = unsafe { text(state.editor_title) };
        let source = unsafe { text(state.editor_source) };
        let assets = unsafe { text(state.editor_assets) };
        let (Some(title), Some(source), Some(assets)) =
            (title.to_str(), source.to_str(), assets.to_str())
        else {
            return "Project title, source, and asset paths must be Unicode.".into();
        };
        let (title, source, assets) = (title.to_owned(), source.to_owned(), assets.to_owned());
        let field_snapshot = unsafe { text(state.video) };
        let (sender, receiver) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("wallpaper-project-save".into())
            .spawn(move || {
                let result = project::save_edited_copy(&base, &title, &source, &assets);
                let _ = sender.send(EditorOutcome::Saved {
                    field_snapshot,
                    result,
                });
            }) {
            Ok(_) => {
                state.editor_task = Some(EditorTask {
                    receiver,
                    cancel_export: None,
                    cancel_check: None,
                    cancel_import: None,
                });
                set_editor_busy(state, true);
                "Saving project copy...".into()
            }
            Err(error) => format!("Could not start project save: {error}"),
        }
    }
    fn start_editor_export(state: &mut State, parent: PathBuf) -> String {
        if state.editor_task.is_some() {
            return "A project operation is already running.".into();
        }
        let Some(base) = state.editor_base.clone() else {
            return "Load a project before exporting.".into();
        };
        let title = unsafe { text(state.editor_title) };
        let source = unsafe { text(state.editor_source) };
        let assets = unsafe { text(state.editor_assets) };
        let (Some(title), Some(source), Some(assets)) =
            (title.to_str(), source.to_str(), assets.to_str())
        else {
            return "Project title, source, and asset paths must be Unicode.".into();
        };
        let (title, source, assets) = (title.to_owned(), source.to_owned(), assets.to_owned());
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        let (sender, receiver) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("wallpaper-project-export".into())
            .spawn(move || {
                let result = project_export::export(
                    &base,
                    &title,
                    &source,
                    &assets,
                    &parent,
                    &worker_cancelled,
                );
                let _ = sender.send(EditorOutcome::Exported { result });
            }) {
            Ok(_) => {
                state.editor_task = Some(EditorTask {
                    receiver,
                    cancel_export: Some(cancelled),
                    cancel_check: None,
                    cancel_import: None,
                });
                set_editor_busy(state, true);
                unsafe {
                    set_text(state.editor_export, "Cancel export");
                    EnableWindow(state.editor_export, 1);
                }
                "Exporting project and listed assets...".into()
            }
            Err(error) => format!("Could not start project export: {error}"),
        }
    }
    fn start_editor_check(state: &mut State) -> String {
        if state.editor_task.is_some() {
            return "A project operation is already running.".into();
        }
        let Some(base) = state.editor_base.clone() else {
            return "Load a project before checking files.".into();
        };
        let title = unsafe { text(state.editor_title) };
        let source = unsafe { text(state.editor_source) };
        let assets = unsafe { text(state.editor_assets) };
        let (Some(title), Some(source), Some(assets)) =
            (title.to_str(), source.to_str(), assets.to_str())
        else {
            return "Project title, source, and asset paths must be Unicode.".into();
        };
        let (title, source, assets) = (title.to_owned(), source.to_owned(), assets.to_owned());
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        let (sender, receiver) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("wallpaper-project-check".into())
            .spawn(move || {
                let result =
                    project::inspect_files(&base, &title, &source, &assets, &worker_cancelled);
                let _ = sender.send(EditorOutcome::Checked { result });
            }) {
            Ok(_) => {
                state.editor_task = Some(EditorTask {
                    receiver,
                    cancel_export: None,
                    cancel_check: Some(cancelled),
                    cancel_import: None,
                });
                set_editor_busy(state, true);
                unsafe {
                    set_text(state.editor_check, "Cancel check");
                    EnableWindow(state.editor_check, 1);
                }
                "Checking project files...".into()
            }
            Err(error) => format!("Could not start file check: {error}"),
        }
    }
    fn start_editor_preview(state: &mut State) -> String {
        if state.editor_task.is_some() {
            return "A project operation is already running.".into();
        }
        if state.preview.is_some() {
            return "Close the current preview before previewing project edits.".into();
        }
        let Some(base) = state.editor_base.clone() else {
            return "Load a project before previewing its edits.".into();
        };
        let source_snapshot = unsafe { text(state.editor_source) };
        let Some(source) = source_snapshot.to_str().map(str::to_owned) else {
            return "Project source path must be Unicode.".into();
        };
        let preview_generation = state.preview_generation;
        let (sender, receiver) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("wallpaper-project-preview".into())
            .spawn(move || {
                let result = project::resolve_editor_source(&base, &source);
                let _ = sender.send(EditorOutcome::PreviewSource {
                    base,
                    source_snapshot,
                    preview_generation,
                    result,
                });
            }) {
            Ok(_) => {
                state.editor_task = Some(EditorTask {
                    receiver,
                    cancel_export: None,
                    cancel_check: None,
                    cancel_import: None,
                });
                state.editor_preview_pending = true;
                set_editor_busy(state, true);
                unsafe {
                    set_text(state.editor_preview, "Cancel preview");
                    EnableWindow(state.editor_preview, 1);
                }
                "Checking unsaved project source...".into()
            }
            Err(error) => format!("Could not check project source: {error}"),
        }
    }
    fn start_add_project_asset(state: &mut State, base: PathBuf, selected: PathBuf) -> String {
        if state.editor_task.is_some() {
            return "A project operation is already running.".into();
        }
        if state.editor_base.as_ref() != Some(&base) {
            return "Project editor changed; selected file was not added.".into();
        }
        let source_snapshot = unsafe { text(state.editor_source) };
        let assets_snapshot = unsafe { text(state.editor_assets) };
        let (Some(source), Some(assets)) = (source_snapshot.to_str(), assets_snapshot.to_str())
        else {
            return "Project source and asset paths must be Unicode.".into();
        };
        let source = source.to_owned();
        let assets = assets.to_owned();
        let (sender, receiver) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("wallpaper-project-asset".into())
            .spawn(move || {
                let result = project::append_selected_asset(&base, &selected, &source, &assets);
                let _ = sender.send(EditorOutcome::AddedAsset {
                    base,
                    source_snapshot,
                    assets_snapshot,
                    result,
                });
            }) {
            Ok(_) => {
                state.editor_task = Some(EditorTask {
                    receiver,
                    cancel_export: None,
                    cancel_check: None,
                    cancel_import: None,
                });
                set_editor_busy(state, true);
                "Checking selected project file...".into()
            }
            Err(error) => format!("Could not check selected file: {error}"),
        }
    }
    fn start_editor_import(state: &mut State, folder: PathBuf) -> String {
        if state.editor_task.is_some() {
            return "A project operation is already running.".into();
        }
        if !state.settings_readable {
            return "Settings are unavailable; library was not changed.".into();
        }
        let field_snapshot = unsafe { text(state.video) };
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        let result_cancelled = Arc::clone(&cancelled);
        let (sender, receiver) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("wallpaper-project-import".into())
            .spawn(move || {
                let result = project::prepare_import(&folder, &worker_cancelled);
                let _ = sender.send(EditorOutcome::Imported {
                    field_snapshot,
                    cancelled: result_cancelled,
                    result,
                });
            }) {
            Ok(_) => {
                state.editor_task = Some(EditorTask {
                    receiver,
                    cancel_export: None,
                    cancel_check: None,
                    cancel_import: Some(cancelled),
                });
                set_editor_busy(state, true);
                unsafe {
                    set_text(state.editor_import, "Cancel project import");
                    EnableWindow(state.editor_import, 1);
                }
                "Checking project folder before adding it to the library...".into()
            }
            Err(error) => format!("Could not start project import: {error}"),
        }
    }
    fn finish_project_import(
        state: &mut State,
        candidate: project::ImportCandidate,
        field_snapshot: OsString,
    ) -> String {
        if !state.settings_readable {
            return "Settings are unavailable; library was not changed.".into();
        }
        let mut next = state.library.clone();
        let added = match settings::add_to_library(&mut next, candidate.project.clone()) {
            Ok(added) => added,
            Err(error) => return format!("Could not add project to the library: {error}"),
        };
        if added {
            let result = settings::location()
                .map_err(settings::PreferenceError::Read)
                .and_then(|path| settings::set_library(&path, next.clone()));
            if let Err(error) = result {
                if matches!(error, settings::PreferenceError::Read(_)) {
                    state.settings_readable = false;
                }
                return format!("Could not save library: {error}");
            }
            state.library = next;
            if let Err(error) = unsafe { refresh_library(state, None) } {
                return format!("Project was added and saved, but the list could not be refreshed: {error} Restart the app to reload the library.");
            }
        }
        let action = if added {
            "Added project to library"
        } else {
            "Project already in library"
        };
        let selected = select_project_result(state, field_snapshot, &candidate.project, action);
        let details = if candidate.inspection.has_problems() {
            candidate.inspection.summary()
        } else {
            "Project files opened; contents and playback were not checked.".into()
        };
        let trust = if candidate.html {
            " Use only trusted HTML."
        } else {
            ""
        };
        format!("{selected} {details}{trust}")
    }
    fn finish_editor_task(
        state: &mut State,
        result: Result<EditorOutcome, TryRecvError>,
    ) -> String {
        state.editor_task = None;
        state.editor_preview_pending = false;
        unsafe {
            set_text(state.editor_export, "Export project...");
            set_text(state.editor_check, "Check files");
            set_text(state.editor_import, "Import project folder...");
            set_text(state.editor_preview, "Preview edits");
        }
        set_editor_busy(state, false);
        match result {
            Ok(EditorOutcome::LayerLoaded {
                field_snapshot,
                opacity_snapshot,
                effect_snapshot,
                fit_snapshot,
                overlay_fit_snapshot,
                result,
            }) => {
                if unsafe { text(state.video) } != field_snapshot
                    || unsafe { text(state.layer_opacity) } != opacity_snapshot
                    || unsafe { SendMessageW(state.layer_effect, CB_GETCURSEL, 0, 0) }
                        != effect_snapshot
                    || unsafe { SendMessageW(state.layer_fit, CB_GETCURSEL, 0, 0) } != fit_snapshot
                    || unsafe { SendMessageW(state.layer_overlay_fit, CB_GETCURSEL, 0, 0) }
                        != overlay_fit_snapshot
                {
                    return "Selection or layer settings changed; scene was not loaded.".into();
                }
                match result {
                    Ok((opacity, effect, fits)) => {
                        let effect_set = unsafe {
                            SendMessageW(state.layer_effect, CB_SETCURSEL, effect.index(), 0)
                        } >= 0;
                        let fit_set = effect_set
                            && unsafe {
                                SendMessageW(state.layer_fit, CB_SETCURSEL, fits.base.index(), 0)
                            } >= 0;
                        let overlay_fit_set = fit_set
                            && unsafe {
                                SendMessageW(
                                    state.layer_overlay_fit,
                                    CB_SETCURSEL,
                                    fits.overlay.index(),
                                    0,
                                )
                            } >= 0;
                        if overlay_fit_set
                            && unsafe {
                                SetWindowTextW(
                                    state.layer_opacity,
                                    wide(&opacity.to_string()).as_ptr(),
                                )
                            } != 0
                        {
                            "Layer settings loaded. Change settings, then save a copy.".into()
                        } else {
                            if overlay_fit_set && overlay_fit_snapshot >= 0 {
                                unsafe {
                                    SendMessageW(
                                        state.layer_overlay_fit,
                                        CB_SETCURSEL,
                                        overlay_fit_snapshot as usize,
                                        0,
                                    );
                                }
                            }
                            if fit_set && fit_snapshot >= 0 {
                                unsafe {
                                    SendMessageW(
                                        state.layer_fit,
                                        CB_SETCURSEL,
                                        fit_snapshot as usize,
                                        0,
                                    );
                                }
                            }
                            if effect_set && effect_snapshot >= 0 {
                                unsafe {
                                    SendMessageW(
                                        state.layer_effect,
                                        CB_SETCURSEL,
                                        effect_snapshot as usize,
                                        0,
                                    );
                                }
                            }
                            "Could not update the layer settings.".into()
                        }
                    }
                    Err(error) => error,
                }
            }
            Ok(EditorOutcome::PreviewSource {
                base,
                source_snapshot,
                preview_generation,
                result,
            }) => {
                if state.preview_generation != preview_generation {
                    return "Preview request canceled.".into();
                }
                if state.preview.is_some() {
                    return "A preview is already open; project edits were not previewed.".into();
                }
                if state.editor_base.as_ref() != Some(&base)
                    || unsafe { text(state.editor_source) } != source_snapshot
                {
                    return "Project source changed; preview was not started.".into();
                }
                match result.and_then(|media| start_preview_media(state, &media)) {
                    Ok((_, true)) => "Previewing trusted unsaved HTML; audio mute requested. Preview uses separate browser data.".into(),
                    Ok((true, false)) => "Previewing unsaved project source without sound. Display ratio unavailable; using 16:9.".into(),
                    Ok((false, false)) => "Previewing unsaved project source without sound. Playback is not yet verified.".into(),
                    Err(error) => error,
                }
            }
            Ok(EditorOutcome::AddedAsset {
                base,
                source_snapshot,
                assets_snapshot,
                result,
            }) => {
                if state.editor_base.as_ref() != Some(&base)
                    || unsafe { text(state.editor_source) } != source_snapshot
                    || unsafe { text(state.editor_assets) } != assets_snapshot
                {
                    return "Project editor changed; selected file was not added.".into();
                }
                match result {
                    Ok(Some(updated)) => {
                        if unsafe { SetWindowTextW(state.editor_assets, wide(&updated).as_ptr()) }
                            == 0
                        {
                            "Could not update the asset list.".into()
                        } else {
                            "Added file to the asset list. Save a copy to keep it.".into()
                        }
                    }
                    Ok(None) => "That file is already the source or is listed as an asset.".into(),
                    Err(error) => error,
                }
            }
            Ok(EditorOutcome::Loaded {
                path,
                result: Ok((title, source, assets)),
            }) => unsafe {
                if SetWindowTextW(state.editor_title, wide(&title).as_ptr()) != 0
                    && SetWindowTextW(state.editor_source, wide(&source).as_ptr()) != 0
                    && SetWindowTextW(state.editor_assets, wide(&assets).as_ptr()) != 0
                {
                    set_text(state.editor_origin, &format!("Editing: {}", path.display()));
                    state.editor_base = Some(path);
                    "Project loaded. Edit its title or source, then save a copy.".into()
                } else {
                    state.editor_base = None;
                    set_text(state.editor_origin, "No project loaded");
                    "Could not fill the project editor.".into()
                }
            },
            Ok(EditorOutcome::Loaded {
                result: Err(error), ..
            }) if state.editor_base.is_some() => {
                format!("{error} Previous project remains loaded in the editor.")
            }
            Ok(EditorOutcome::Loaded {
                result: Err(error), ..
            })
            | Ok(EditorOutcome::Saved {
                result: Err(error), ..
            })
            | Ok(EditorOutcome::Created {
                result: Err(error), ..
            }) => error,
            Ok(EditorOutcome::Imported { cancelled, .. }) if cancelled.load(Ordering::Relaxed) => {
                "Project import canceled; library was not changed.".into()
            }
            Ok(EditorOutcome::Imported {
                field_snapshot,
                result: Ok(candidate),
                ..
            }) => finish_project_import(state, candidate, field_snapshot),
            Ok(EditorOutcome::Imported {
                result: Err(error), ..
            }) => error,
            Ok(EditorOutcome::Checked { result: Ok(report) }) => report.summary(),
            Ok(EditorOutcome::Checked { result: Err(error) }) => error,
            Ok(EditorOutcome::Exported { result: Ok(path) }) => {
                format!("Exported project to {}.", path.display())
            }
            Ok(EditorOutcome::Exported { result: Err(error) }) => error,
            Ok(EditorOutcome::Saved {
                field_snapshot,
                result: Ok(path),
            }) => select_project_result(state, field_snapshot, &path, "Saved project copy"),
            Ok(EditorOutcome::Created {
                field_snapshot,
                result: Ok(path),
            }) => select_project_result(state, field_snapshot, &path, "Created project"),
            Err(_) => {
                "Project operation stopped unexpectedly; check for created or temporary files."
                    .into()
            }
        }
    }
    fn select_project_result(
        state: &State,
        field_snapshot: OsString,
        path: &std::path::Path,
        action: &str,
    ) -> String {
        unsafe {
            if text(state.video) != field_snapshot {
                format!("{action} {}; current selection was kept.", path.display())
            } else {
                let value: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
                if SetWindowTextW(state.video, value.as_ptr()) != 0 {
                    format!(
                        "{action} {}; selected for preview or playback.",
                        path.display()
                    )
                } else {
                    format!("{action} {}, but could not select it.", path.display())
                }
            }
        }
    }
    fn start_folder_scan(state: &mut State, folder: PathBuf) -> String {
        if !state.settings_readable {
            return "Settings are unavailable; library was not changed.".into();
        }
        if state.folder_scan.is_some() {
            return "A folder scan is already running.".into();
        }
        let recursive = unsafe {
            SendMessageW(state.import_subfolders, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
        };
        let (sender, receiver) = mpsc::sync_channel(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        match std::thread::Builder::new()
            .name("wallpaper-folder-scan".into())
            .spawn(move || {
                let result = library_import::scan(&folder, recursive, &worker_cancelled)
                    .map_err(|error| error.to_string());
                let _ = sender.send(result);
            }) {
            Ok(_) => {
                state.folder_scan = Some(FolderScan {
                    receiver,
                    cancelled,
                });
                unsafe {
                    set_text(state.import_button, "Cancel import");
                }
                "Scanning folder for wallpapers...".into()
            }
            Err(error) => format!("Could not start folder scan: {error}"),
        }
    }
    fn finish_folder_scan(
        state: &mut State,
        result: Result<Vec<PathBuf>, String>,
        cancelled: bool,
    ) -> String {
        unsafe {
            set_text(state.import_button, "Import folder");
            EnableWindow(state.import_button, 1);
        }
        if cancelled {
            return "Folder import canceled; library was not changed.".into();
        }
        if !state.settings_readable {
            return "Settings are unavailable; library was not changed.".into();
        }
        let paths = match result {
            Ok(paths) => paths,
            Err(error) => return format!("Folder import failed: {error}"),
        };
        let mut next = state.library.clone();
        let mut added = 0usize;
        let mut skipped = 0usize;
        for path in paths {
            match settings::add_to_library(&mut next, path) {
                Ok(true) => added += 1,
                Ok(false) | Err(_) => skipped += 1,
            }
        }
        if added == 0 {
            return format!(
                "No new supported files added; {skipped} duplicate or unavailable entries skipped."
            );
        }
        let path = match settings::location() {
            Ok(path) => path,
            Err(error) => return format!("Could not save library: {error}"),
        };
        if let Err(error) = settings::set_library(&path, next.clone()) {
            if matches!(error, settings::PreferenceError::Read(_)) {
                state.settings_readable = false;
            }
            return format!("Could not save library: {error}");
        }
        state.library = next;
        if let Err(error) = unsafe { refresh_library(state, None) } {
            return format!("Library changes were saved, but the list could not be refreshed: {error} Restart the app to reload the library.");
        }
        format!("Added {added} file(s); {skipped} duplicate or unavailable entries skipped.")
    }
    fn change_library(state: &mut State, add: bool) -> String {
        if !state.settings_readable {
            return "Settings are unavailable; library was not changed.".into();
        }
        let mut next = state.library.clone();
        let selected = if add {
            let path = match paths::absolute_input(&PathBuf::from(unsafe { text(state.video) })) {
                Ok(path) => path,
                Err(error) => return format!("Could not resolve media path: {error}"),
            };
            if !path.is_file() {
                return "Choose an existing wallpaper file first.".into();
            }
            match settings::add_to_library(&mut next, path) {
                Ok(true) => Some(next.len() - 1),
                Ok(false) => return "That file is already in the library.".into(),
                Err(error) => return format!("Could not add to library: {error}"),
            }
        } else {
            let index = unsafe { SendMessageW(state.library_control, CB_GETCURSEL, 0, 0) };
            let Ok(index) = usize::try_from(index) else {
                return "Choose a library item to remove.".into();
            };
            if index >= next.len() {
                return "Choose a library item to remove.".into();
            }
            next.remove(index);
            None
        };
        let path = match settings::location() {
            Ok(path) => path,
            Err(error) => return format!("Could not save library: {error}"),
        };
        if let Err(error) = settings::set_library(&path, next.clone()) {
            if matches!(error, settings::PreferenceError::Read(_)) {
                state.settings_readable = false;
            }
            return format!("Could not save library: {error}");
        }
        state.library = next;
        if let Err(error) = unsafe { refresh_library(state, selected) } {
            return format!("Library changes were saved, but the list could not be refreshed: {error} Restart the app to reload the library.");
        }
        if add {
            "Added to library.".into()
        } else {
            "Removed from library; the file was not deleted.".into()
        }
    }
    fn move_library_entry(state: &mut State, direction: library_import::MoveDirection) -> String {
        if !state.settings_readable {
            return "Settings are unavailable; library was not changed.".into();
        }
        let index = unsafe { SendMessageW(state.library_control, CB_GETCURSEL, 0, 0) };
        let Ok(index) = usize::try_from(index) else {
            return "Choose a library item to move.".into();
        };
        let mut next = state.library.clone();
        let Some(selected) = library_import::move_entry(&mut next, index, direction) else {
            return "The selected item cannot move in that direction.".into();
        };
        let path = match settings::location() {
            Ok(path) => path,
            Err(error) => return format!("Could not save library: {error}"),
        };
        if let Err(error) = settings::set_library(&path, next.clone()) {
            if matches!(error, settings::PreferenceError::Read(_)) {
                state.settings_readable = false;
            }
            return format!("Could not save library: {error}");
        }
        state.library = next;
        if let Err(error) = unsafe { refresh_library(state, Some(selected)) } {
            return format!("Library order was saved, but the list could not be refreshed: {error} Restart the app to reload the library.");
        }
        "Library order saved.".into()
    }
    fn restore_saved(state: &mut State) -> String {
        disable_rotation(state);
        state.playback_status.clear();
        if !state.settings_readable {
            let error = "Saved settings are unavailable; nothing restored.".to_string();
            state.playback_status.warn(error.clone());
            return error;
        }
        let assignments = state.assignments.clone();
        if assignments.is_empty() {
            return "No saved wallpaper assignments.".into();
        }
        let mpv = match mpv_path(state, false) {
            Ok(path) => path,
            Err(error) => {
                state.playback_status.warn(error.clone());
                return error;
            }
        };
        let report = restore::restore_each(&assignments, |assignment| {
            let target = assignment
                .monitor
                .as_ref()
                .map_or(Target::Desktop, |name| Target::Monitor(name.clone()));
            launch_target(
                state,
                &mpv,
                &assignment.media,
                target,
                assignment.fit,
                false,
            )
        });
        state.reported_running = true;
        match report.first_error {
            Some(error) => {
                let warning = format!("{} restore(s) failed. {error}", report.failed);
                state.playback_status.warn(warning.clone());
                format!("Starting {} player(s). {warning}", report.started)
            }
            None => format!(
                "Starting {} player(s). Display not yet verified.",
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
            WM_SIZE => {
                if w != SIZE_MINIMIZED as usize {
                    update_scrollbars(hwnd);
                    dock_status(hwnd);
                }
                0
            }
            WM_VSCROLL | WM_HSCROLL if l == 0 => {
                let bar = if msg == WM_VSCROLL { SB_VERT } else { SB_HORZ };
                let info = scroll_info(hwnd, bar);
                let content = if bar == SB_VERT {
                    scroll::CONTENT_HEIGHT
                } else {
                    scroll::CONTENT_WIDTH
                };
                let target = scroll::command(
                    info.nPos,
                    content,
                    info.nPage as i32,
                    (w & 0xffff) as i32,
                    info.nTrackPos,
                );
                scroll_to(hwnd, bar, target);
                0
            }
            WM_MOUSEWHEEL => {
                let delta = ((w >> 16) as u16 as i16) as i32;
                let steps = WHEEL_REMAINDER.with(|remainder| {
                    let total = remainder.get().saturating_add(delta);
                    remainder.set(total % WHEEL_DELTA as i32);
                    total / WHEEL_DELTA as i32
                });
                if steps != 0 {
                    let info = scroll_info(hwnd, SB_VERT);
                    scroll_to(
                        hwnd,
                        SB_VERT,
                        info.nPos.saturating_sub(steps.saturating_mul(96)),
                    );
                }
                0
            }
            SHOW_CONTROLS => {
                show_controls(hwnd);
                0
            }
            RESTORE_ON_OPEN => {
                STATE.with(|slot| {
                    if let Some(state) = slot.borrow_mut().as_mut() {
                        if state.restore_on_launch {
                            let mut message = restore_saved(state);
                            if let Some(preference) = state.saved_rotation.clone() {
                                if state.pending.contains(&rotation_target(&preference)) {
                                    state.pending_rotation_restore = Some(PendingRotationRestore {
                                        preference,
                                        field_snapshot: text(state.video),
                                    });
                                } else {
                                    message.push_str(
                                        " Auto-change could not be restored for its saved target.",
                                    );
                                }
                            }
                            set_text(state.status, &message);
                        }
                    }
                });
                0
            }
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
            WM_DROPFILES => {
                let drop = w as *mut std::ffi::c_void;
                let count = DragQueryFileW(drop, u32::MAX, ptr::null_mut(), 0);
                let path = if count == 1 {
                    let length = DragQueryFileW(drop, 0, ptr::null_mut(), 0);
                    if (1..=32767).contains(&length) {
                        let mut buffer = vec![0u16; length as usize + 1];
                        let copied = DragQueryFileW(drop, 0, buffer.as_mut_ptr(), length + 1);
                        (copied == length).then_some(buffer)
                    } else {
                        None
                    }
                } else {
                    None
                };
                DragFinish(drop);
                STATE.with(|slot| {
                    if let Some(state) = slot.borrow().as_ref() {
                        let message = if count != 1 {
                            "Drop one file or folder at a time."
                        } else if let Some(path) = path {
                            if SetWindowTextW(state.video, path.as_ptr()) != 0 {
                                "Path selected. Start the wallpaper or import the folder."
                            } else {
                                "Could not set the dropped path."
                            }
                        } else {
                            "Could not read the dropped path."
                        };
                        set_text(state.status, message);
                    }
                });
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
                control(
                    hwnd,
                    "STATIC",
                    "Wallpaper file (or drop a path here)",
                    0,
                    18,
                    86,
                    430,
                    20,
                    0,
                );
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
                let create_project_button = control(
                    hwnd,
                    "BUTTON",
                    "Create project",
                    WS_TABSTOP,
                    460,
                    176,
                    95,
                    30,
                    CREATE_PROJECT,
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
                let maximized = control(
                    hwnd,
                    "BUTTON",
                    "Pause on maximized (next start)",
                    WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    320,
                    215,
                    235,
                    24,
                    MAXIMIZED,
                );
                control(
                    hwnd,
                    "STATIC",
                    "Video scaling (next start)",
                    0,
                    18,
                    250,
                    430,
                    20,
                    0,
                );
                let fit = control(
                    hwnd,
                    "COMBOBOX",
                    "",
                    WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                    18,
                    273,
                    430,
                    160,
                    FIT,
                );
                let preview_button = control(
                    hwnd, "BUTTON", "Preview", WS_TABSTOP, 460, 271, 95, 30, PREVIEW,
                );
                control(
                    hwnd,
                    "BUTTON",
                    "Start wallpaper",
                    WS_TABSTOP,
                    18,
                    320,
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
                    320,
                    135,
                    34,
                    STOP,
                );
                control(
                    hwnd, "BUTTON", "Stop all", WS_TABSTOP, 325, 320, 110, 34, STOP_ALL,
                );
                control(
                    hwnd,
                    "BUTTON",
                    "Restore saved",
                    WS_TABSTOP,
                    445,
                    320,
                    110,
                    34,
                    RESTORE,
                );
                let pause_button = control(
                    hwnd,
                    "BUTTON",
                    "Pause all",
                    WS_TABSTOP,
                    18,
                    365,
                    150,
                    34,
                    PAUSE_ALL,
                );
                let restore_checkbox = control(
                    hwnd,
                    "BUTTON",
                    "Restore on app launch",
                    WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    180,
                    370,
                    195,
                    24,
                    AUTO_RESTORE,
                );
                let previous_wallpaper = control(
                    hwnd,
                    "BUTTON",
                    "Previous",
                    WS_TABSTOP,
                    380,
                    365,
                    82,
                    34,
                    PREVIOUS_WALLPAPER,
                );
                let next_wallpaper = control(
                    hwnd,
                    "BUTTON",
                    "Next",
                    WS_TABSTOP,
                    470,
                    365,
                    85,
                    34,
                    NEXT_WALLPAPER,
                );
                let startup_checkbox = control(
                    hwnd,
                    "BUTTON",
                    "Start app with Windows (current user)",
                    WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    18,
                    407,
                    430,
                    24,
                    START_WITH_WINDOWS,
                );
                control(hwnd, "STATIC", "Wallpaper library", 0, 18, 441, 430, 20, 0);
                let library_control = control(
                    hwnd,
                    "COMBOBOX",
                    "",
                    WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                    18,
                    464,
                    255,
                    220,
                    LIBRARY,
                );
                let library_add = control(
                    hwnd,
                    "BUTTON",
                    "Add file",
                    WS_TABSTOP,
                    282,
                    462,
                    80,
                    30,
                    LIBRARY_ADD,
                );
                let import_button = control(
                    hwnd,
                    "BUTTON",
                    "Import folder",
                    WS_TABSTOP,
                    368,
                    462,
                    100,
                    30,
                    IMPORT_FOLDER,
                );
                let library_remove = control(
                    hwnd,
                    "BUTTON",
                    "Remove",
                    WS_TABSTOP,
                    474,
                    462,
                    81,
                    30,
                    LIBRARY_REMOVE,
                );
                let move_up = control(
                    hwnd,
                    "BUTTON",
                    "Move up",
                    WS_TABSTOP,
                    18,
                    500,
                    100,
                    30,
                    LIBRARY_MOVE_UP,
                );
                let move_down = control(
                    hwnd,
                    "BUTTON",
                    "Move down",
                    WS_TABSTOP,
                    126,
                    500,
                    100,
                    30,
                    LIBRARY_MOVE_DOWN,
                );
                let import_subfolders = control(
                    hwnd,
                    "BUTTON",
                    "Include subfolders when importing",
                    WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    240,
                    500,
                    300,
                    30,
                    IMPORT_SUBFOLDERS,
                );
                let fast_rendering = control(
                    hwnd,
                    "BUTTON",
                    "Video fast rendering (next start; may reduce quality)",
                    WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    18,
                    545,
                    500,
                    24,
                    FAST_RENDERING,
                );
                control(
                    hwnd,
                    "STATIC",
                    "Video volume (0–100); HTML mute requested",
                    0,
                    18,
                    580,
                    320,
                    20,
                    0,
                );
                let volume = control(
                    hwnd,
                    "EDIT",
                    "0",
                    WS_BORDER | WS_TABSTOP | ES_NUMBER as u32,
                    350,
                    576,
                    75,
                    26,
                    VOLUME,
                );
                let apply_volume = control(
                    hwnd,
                    "BUTTON",
                    "Apply to all",
                    WS_TABSTOP,
                    435,
                    574,
                    120,
                    30,
                    APPLY_VOLUME,
                );
                let rotate_checkbox = control(
                    hwnd,
                    "BUTTON",
                    "Auto-change selected (seconds; this session)",
                    WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    18,
                    615,
                    430,
                    24,
                    ROTATE,
                );
                let rotate_seconds = control(
                    hwnd,
                    "EDIT",
                    "900",
                    WS_BORDER | WS_TABSTOP | ES_NUMBER as u32,
                    460,
                    611,
                    95,
                    26,
                    ROTATE_SECONDS,
                );
                let shuffle_rotation = control(
                    hwnd,
                    "BUTTON",
                    "Shuffle auto-change order (this session)",
                    WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    18,
                    650,
                    430,
                    24,
                    SHUFFLE_ROTATION,
                );
                let restore_rotation = control(
                    hwnd,
                    "BUTTON",
                    "Resume auto-change on app launch",
                    WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    18,
                    685,
                    430,
                    24,
                    RESTORE_ROTATION,
                );
                let forget_saved_button = control(
                    hwnd,
                    "BUTTON",
                    "Forget saved for selected target",
                    WS_TABSTOP,
                    18,
                    720,
                    300,
                    30,
                    FORGET_SAVED,
                );
                let pause_report = control(
                    hwnd,
                    "STATIC",
                    "Last reports (may lag):\n0 paused, 0 active, 0 waiting",
                    0,
                    330,
                    720,
                    228,
                    34,
                    PAUSE_REPORT,
                );
                let status = control(
                    hwnd,
                    "EDIT",
                    "Choose mpv and a wallpaper file to begin.",
                    WS_BORDER
                        | WS_TABSTOP
                        | WS_VSCROLL
                        | (ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY) as u32,
                    18,
                    760,
                    540,
                    50,
                    STATUS,
                );
                control(
                    hwnd,
                    "STATIC",
                    "Project editor (saves a new copy)",
                    0,
                    18,
                    820,
                    420,
                    20,
                    0,
                );
                let editor_load = control(
                    hwnd,
                    "BUTTON",
                    "Load selected project",
                    WS_TABSTOP,
                    18,
                    842,
                    180,
                    30,
                    EDITOR_LOAD,
                );
                let editor_origin =
                    control(hwnd, "STATIC", "No project loaded", 0, 210, 848, 345, 20, 0);
                control(hwnd, "STATIC", "Title", 0, 18, 883, 85, 20, 0);
                let editor_title = control(
                    hwnd,
                    "EDIT",
                    "",
                    WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                    110,
                    879,
                    445,
                    26,
                    EDITOR_TITLE,
                );
                control(hwnd, "STATIC", "Source path", 0, 18, 919, 85, 20, 0);
                let editor_source = control(
                    hwnd,
                    "EDIT",
                    "",
                    WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                    110,
                    915,
                    445,
                    26,
                    EDITOR_SOURCE,
                );
                control(
                    hwnd,
                    "STATIC",
                    "Source plus these extra files only (relative paths, one per line)",
                    0,
                    18,
                    950,
                    540,
                    20,
                    0,
                );
                let editor_assets = control(
                    hwnd,
                    "EDIT",
                    "",
                    WS_BORDER
                        | WS_TABSTOP
                        | WS_VSCROLL
                        | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32,
                    18,
                    973,
                    540,
                    72,
                    EDITOR_ASSETS,
                );
                let editor_save = control(
                    hwnd,
                    "BUTTON",
                    "Save edited copy",
                    WS_TABSTOP,
                    18,
                    1054,
                    180,
                    30,
                    EDITOR_SAVE,
                );
                let editor_export = control(
                    hwnd,
                    "BUTTON",
                    "Export project...",
                    WS_TABSTOP,
                    210,
                    1054,
                    180,
                    30,
                    EDITOR_EXPORT,
                );
                let editor_check = control(
                    hwnd,
                    "BUTTON",
                    "Check files",
                    WS_TABSTOP,
                    400,
                    1054,
                    155,
                    30,
                    EDITOR_CHECK,
                );
                let editor_import = control(
                    hwnd,
                    "BUTTON",
                    "Import project folder...",
                    WS_TABSTOP,
                    18,
                    1095,
                    220,
                    30,
                    EDITOR_IMPORT,
                );
                let editor_add_asset = control(
                    hwnd,
                    "BUTTON",
                    "Add file...",
                    WS_TABSTOP,
                    250,
                    1095,
                    150,
                    30,
                    EDITOR_ADD_ASSET,
                );
                let editor_preview = control(
                    hwnd,
                    "BUTTON",
                    "Preview edits",
                    WS_TABSTOP,
                    410,
                    1095,
                    145,
                    30,
                    EDITOR_PREVIEW,
                );
                control(
                    hwnd,
                    "STATIC",
                    "Layered scene: use the selected wallpaper image as the base",
                    0,
                    18,
                    1141,
                    540,
                    20,
                    0,
                );
                control(
                    hwnd,
                    "STATIC",
                    "Overlay opacity (0–100)",
                    0,
                    18,
                    1177,
                    190,
                    20,
                    0,
                );
                let layer_opacity = control(
                    hwnd,
                    "EDIT",
                    "50",
                    WS_BORDER | WS_TABSTOP | ES_NUMBER as u32,
                    215,
                    1172,
                    60,
                    26,
                    LAYER_OPACITY,
                );
                let layer_create = control(
                    hwnd,
                    "BUTTON",
                    "Create layered scene...",
                    WS_TABSTOP,
                    288,
                    1170,
                    267,
                    30,
                    LAYER_CREATE,
                );
                control(
                    hwnd,
                    "STATIC",
                    "For the selected layered project",
                    0,
                    18,
                    1212,
                    540,
                    20,
                    0,
                );
                let layer_load = control(
                    hwnd,
                    "BUTTON",
                    "Load layer settings",
                    WS_TABSTOP,
                    18,
                    1235,
                    190,
                    30,
                    LAYER_LOAD,
                );
                let layer_save_copy = control(
                    hwnd,
                    "BUTTON",
                    "Save opacity copy",
                    WS_TABSTOP,
                    220,
                    1235,
                    250,
                    30,
                    LAYER_SAVE_COPY,
                );
                let layer_replace_base = control(
                    hwnd,
                    "BUTTON",
                    "Replace base in copy...",
                    WS_TABSTOP,
                    18,
                    1277,
                    250,
                    30,
                    LAYER_REPLACE_BASE,
                );
                let layer_replace_overlay = control(
                    hwnd,
                    "BUTTON",
                    "Replace overlay in copy...",
                    WS_TABSTOP,
                    280,
                    1277,
                    275,
                    30,
                    LAYER_REPLACE_OVERLAY,
                );
                let layer_swap = control(
                    hwnd,
                    "BUTTON",
                    "Swap layers in copy",
                    WS_TABSTOP,
                    18,
                    1318,
                    250,
                    30,
                    LAYER_SWAP,
                );
                control(
                    hwnd,
                    "STATIC",
                    "Opacity stays on top layer",
                    0,
                    280,
                    1324,
                    275,
                    20,
                    0,
                );
                control(hwnd, "STATIC", "Top animation", 0, 18, 1366, 105, 20, 0);
                let layer_effect = control(
                    hwnd,
                    "COMBOBOX",
                    "",
                    WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                    126,
                    1360,
                    190,
                    160,
                    LAYER_EFFECT,
                );
                let layer_save_effect = control(
                    hwnd,
                    "BUTTON",
                    "Save animation copy",
                    WS_TABSTOP,
                    326,
                    1358,
                    229,
                    30,
                    LAYER_SAVE_EFFECT,
                );
                control(hwnd, "STATIC", "Base image fit", 0, 18, 1406, 105, 20, 0);
                let layer_fit = control(
                    hwnd,
                    "COMBOBOX",
                    "",
                    WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                    126,
                    1400,
                    190,
                    150,
                    LAYER_FIT,
                );
                control(hwnd, "STATIC", "Top image fit", 0, 18, 1446, 105, 20, 0);
                let layer_overlay_fit = control(
                    hwnd,
                    "COMBOBOX",
                    "",
                    WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                    126,
                    1440,
                    190,
                    150,
                    LAYER_OVERLAY_FIT,
                );
                let layer_save_settings = control(
                    hwnd,
                    "BUTTON",
                    "Save layer settings copy",
                    WS_TABSTOP,
                    18,
                    1480,
                    300,
                    30,
                    LAYER_SAVE_SETTINGS,
                );
                if monitor.is_null()
                    || battery.is_null()
                    || maximized.is_null()
                    || fast_rendering.is_null()
                    || volume.is_null()
                    || apply_volume.is_null()
                    || rotate_checkbox.is_null()
                    || rotate_seconds.is_null()
                    || shuffle_rotation.is_null()
                    || restore_rotation.is_null()
                    || forget_saved_button.is_null()
                    || pause_report.is_null()
                    || fit.is_null()
                    || preview_button.is_null()
                    || pause_button.is_null()
                    || restore_checkbox.is_null()
                    || previous_wallpaper.is_null()
                    || next_wallpaper.is_null()
                    || startup_checkbox.is_null()
                    || mpv.is_null()
                    || video.is_null()
                    || status.is_null()
                    || library_control.is_null()
                    || import_button.is_null()
                    || import_subfolders.is_null()
                    || create_project_button.is_null()
                    || editor_load.is_null()
                    || editor_origin.is_null()
                    || editor_title.is_null()
                    || editor_source.is_null()
                    || editor_save.is_null()
                    || editor_export.is_null()
                    || editor_assets.is_null()
                    || editor_check.is_null()
                    || editor_import.is_null()
                    || editor_add_asset.is_null()
                    || editor_preview.is_null()
                    || layer_opacity.is_null()
                    || layer_create.is_null()
                    || layer_load.is_null()
                    || layer_save_copy.is_null()
                    || layer_replace_base.is_null()
                    || layer_replace_overlay.is_null()
                    || layer_swap.is_null()
                    || layer_effect.is_null()
                    || layer_save_effect.is_null()
                    || layer_save_settings.is_null()
                    || layer_fit.is_null()
                    || layer_overlay_fit.is_null()
                    || library_add.is_null()
                    || library_remove.is_null()
                    || move_up.is_null()
                    || move_down.is_null()
                {
                    return -1;
                }
                for label in [
                    "Still",
                    "Fade pulse (4 seconds)",
                    "Fade pulse (2 seconds)",
                    "Fade pulse (8 seconds)",
                ] {
                    if SendMessageW(
                        layer_effect,
                        CB_ADDSTRING,
                        0,
                        wide(label).as_ptr() as LPARAM,
                    ) < 0
                    {
                        return -1;
                    }
                }
                if SendMessageW(layer_effect, CB_SETCURSEL, 0, 0) < 0 {
                    return -1;
                }
                for label in ["Fill (crop edges)", "Fit (whole images)", "Stretch"] {
                    if SendMessageW(layer_fit, CB_ADDSTRING, 0, wide(label).as_ptr() as LPARAM) < 0
                        || SendMessageW(
                            layer_overlay_fit,
                            CB_ADDSTRING,
                            0,
                            wide(label).as_ptr() as LPARAM,
                        ) < 0
                    {
                        return -1;
                    }
                }
                if SendMessageW(layer_fit, CB_SETCURSEL, 0, 0) < 0 {
                    return -1;
                }
                if SendMessageW(layer_overlay_fit, CB_SETCURSEL, 0, 0) < 0 {
                    return -1;
                }
                for label in ["Fit (whole video)", "Fill (crop edges)", "Stretch"] {
                    if SendMessageW(fit, CB_ADDSTRING, 0, wide(label).as_ptr() as LPARAM) < 0 {
                        return -1;
                    }
                }
                let (startup_enabled, startup_warning) = match std::env::current_exe()
                    .map_err(|error| error.to_string())
                    .and_then(|exe| startup::status(&exe).map_err(|error| error.to_string()))
                {
                    Ok(startup::Status::Enabled) => (true, None),
                    Ok(startup::Status::Disabled) => (false, None),
                    Ok(startup::Status::Conflict) => {
                        set_text(startup_checkbox, "Start with Windows (entry in use)");
                        EnableWindow(startup_checkbox, 0);
                        (
                            false,
                            Some(
                                "Windows startup entry belongs to another installation."
                                    .to_string(),
                            ),
                        )
                    }
                    Err(error) => {
                        set_text(startup_checkbox, "Start with Windows (unavailable)");
                        EnableWindow(startup_checkbox, 0);
                        (
                            false,
                            Some(format!("Could not read Windows startup: {error}")),
                        )
                    }
                };
                SendMessageW(
                    startup_checkbox,
                    BM_SETCHECK,
                    if startup_enabled {
                        BST_CHECKED as usize
                    } else {
                        0
                    },
                    0,
                );
                let mut restore_on_launch = false;
                let mut fast_rendering_enabled = false;
                let mut battery_enabled = false;
                let mut maximized_enabled = false;
                let mut saved_volume = 0;
                let mut saved_rotation = None;
                let mut saved_monitor = None;
                let mut saved_assignments = Vec::new();
                let mut saved_library = Vec::new();
                let mut settings_readable = true;
                let mut settings_warning = None;
                match settings::location().and_then(|path| settings::load(&path)) {
                    Ok(Some(saved)) => {
                        fast_rendering_enabled = saved.fast_rendering;
                        battery_enabled = saved.pause_on_battery;
                        maximized_enabled = saved.pause_on_maximized;
                        saved_volume = saved.audio_volume;
                        saved_rotation = saved.rotation_on_launch.clone();
                        SendMessageW(
                            restore_rotation,
                            BM_SETCHECK,
                            if saved_rotation.is_some() {
                                BST_CHECKED as usize
                            } else {
                                0
                            },
                            0,
                        );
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
                        SendMessageW(
                            maximized,
                            BM_SETCHECK,
                            if saved.pause_on_maximized {
                                BST_CHECKED as usize
                            } else {
                                0
                            },
                            0,
                        );
                        SendMessageW(
                            fast_rendering,
                            BM_SETCHECK,
                            if saved.fast_rendering {
                                BST_CHECKED as usize
                            } else {
                                0
                            },
                            0,
                        );
                        set_text(volume, &saved.audio_volume.to_string());
                        restore_on_launch = saved.restore_on_launch;
                        SendMessageW(
                            restore_checkbox,
                            BM_SETCHECK,
                            if restore_on_launch {
                                BST_CHECKED as usize
                            } else {
                                0
                            },
                            0,
                        );
                        saved_monitor = saved.monitor;
                        saved_assignments = saved.assignments;
                        saved_library = saved.library;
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
                if settings_warning.is_none() {
                    if let Some(warning) = startup_warning {
                        set_text(status, &warning);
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
                let initial_fit = saved_assignments
                    .iter()
                    .find(|assignment| {
                        settings::same_target(&assignment.monitor, &choices[selected].device)
                    })
                    .map_or(Fit::default(), |assignment| assignment.fit);
                if SendMessageW(fit, CB_SETCURSEL, initial_fit.index(), 0) < 0 {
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
                        battery_enabled,
                        maximized,
                        maximized_enabled,
                        fast_rendering,
                        fast_rendering_enabled,
                        volume,
                        saved_volume,
                        volume_generation: 0,
                        fit,
                        pause_button,
                        restore_checkbox,
                        restore_on_launch,
                        startup_checkbox,
                        startup_enabled,
                        library_control,
                        library: saved_library,
                        import_button,
                        import_subfolders,
                        folder_scan: None,
                        rotate_checkbox,
                        rotate_seconds,
                        shuffle_rotation,
                        restore_rotation,
                        saved_rotation,
                        pending_rotation_restore: None,
                        rotation: None,
                        manually_paused: false,
                        choices,
                        status,
                        pause_report,
                        last_pause_report: "Last reports (may lag):\n0 paused, 0 active, 0 waiting"
                            .into(),
                        editor_title,
                        editor_source,
                        editor_origin,
                        editor_load,
                        editor_save,
                        editor_create: create_project_button,
                        editor_export,
                        editor_assets,
                        editor_check,
                        editor_import,
                        editor_add_asset,
                        editor_preview,
                        layer_create,
                        layer_opacity,
                        layer_load,
                        layer_save_copy,
                        layer_replace_base,
                        layer_replace_overlay,
                        layer_swap,
                        layer_effect,
                        layer_save_effect,
                        layer_save_settings,
                        layer_fit,
                        layer_overlay_fit,
                        editor_base: None,
                        editor_task: None,
                        editor_preview_pending: false,
                        players: Sessions::default(),
                        web_jobs: WebJobs::default(),
                        pending: Sessions::default(),
                        preview_button,
                        preview: None,
                        preview_generation: 0,
                        last_timer: Instant::now(),
                        reported_running: false,
                        settings_readable,
                        settings_warning,
                        playback_status: restore::PlaybackStatus::default(),
                        assignments: saved_assignments,
                    })
                });
                STATE.with(|slot| {
                    if let Some(state) = slot.borrow().as_ref() {
                        if let Err(error) = refresh_library(state, None) {
                            set_text(status, &error);
                        }
                    }
                });
                DragAcceptFiles(hwnd, 1);
                update_scrollbars(hwnd);
                dock_status(hwnd);
                SetTimer(hwnd, 1, 500, None);
                if restore_on_launch && PostMessageW(hwnd, RESTORE_ON_OPEN, 0, 0) == 0 {
                    set_text(
                        status,
                        "Could not start automatic restore. Use Restore saved.",
                    );
                }
                0
            }
            WM_COMMAND => {
                let id = w & 0xffff;
                if id == LIBRARY && ((w >> 16) & 0xffff) == CBN_SELCHANGE as usize {
                    let chosen = STATE.with(|slot| {
                        let state = slot.borrow();
                        let state = state.as_ref()?;
                        let index = usize::try_from(SendMessageW(
                            state.library_control,
                            CB_GETCURSEL,
                            0,
                            0,
                        ))
                        .ok()?;
                        Some((state.video, state.library.get(index)?.clone()))
                    });
                    if let Some((video, path)) = chosen {
                        let text: Vec<u16> =
                            path.as_os_str().encode_wide().chain(Some(0)).collect();
                        SetWindowTextW(video, text.as_ptr());
                    }
                    return 0;
                }
                if id == MONITOR && ((w >> 16) & 0xffff) == CBN_SELCHANGE as usize {
                    STATE.with(|s| {
                        if let Some(state) = s.borrow_mut().as_mut() {
                            if state.rotation.is_some() || state.pending_rotation_restore.is_some()
                            {
                                disable_rotation(state);
                                set_text(
                                    state.status,
                                    "Auto-change stopped after selecting another target.",
                                );
                            }
                        }
                    });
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
                        Some((
                            state.video,
                            state.fit,
                            assignment.media.clone(),
                            assignment.fit,
                        ))
                    });
                    if let Some((video, fit, path, scaling)) = saved {
                        let text: Vec<u16> =
                            path.as_os_str().encode_wide().chain(Some(0)).collect();
                        SetWindowTextW(video, text.as_ptr());
                        SendMessageW(fit, CB_SETCURSEL, scaling.index(), 0);
                    }
                    return 0;
                }
                match id {
                    EDITOR_LOAD | EDITOR_SAVE if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        STATE.with(|slot| {
                            if let Some(state) = slot.borrow_mut().as_mut() {
                                let message = if id == EDITOR_LOAD {
                                    start_editor_load(state)
                                } else {
                                    start_editor_save(state)
                                };
                                set_text(state.status, &message);
                            }
                        });
                    }
                    EDITOR_PREVIEW if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        STATE.with(|slot| {
                            if let Some(state) = slot.borrow_mut().as_mut() {
                                let message = if state.editor_preview_pending {
                                    state.preview_generation =
                                        state.preview_generation.wrapping_add(1);
                                    EnableWindow(state.editor_preview, 0);
                                    "Canceling preview; waiting for filesystem access to finish."
                                        .into()
                                } else {
                                    start_editor_preview(state)
                                };
                                set_text(state.status, &message);
                            }
                        });
                    }
                    EDITOR_ADD_ASSET if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        let base = STATE.with(|slot| {
                            let state = slot.borrow();
                            let state = state.as_ref()?;
                            let message = if state.editor_task.is_some() {
                                Some("A project operation is already running.")
                            } else if state.editor_base.is_none() {
                                Some("Load a project before adding files.")
                            } else {
                                None
                            };
                            if let Some(message) = message {
                                set_text(state.status, message);
                                None
                            } else {
                                state.editor_base.clone()
                            }
                        });
                        if let Some(base) = base {
                            STATE.with(|slot| {
                                if let Some(state) = slot.borrow().as_ref() {
                                    set_text(state.status, "Choose a project file to add.");
                                }
                            });
                            match choose_project_asset(hwnd, &base) {
                                Ok(Some(selected)) => STATE.with(|slot| {
                                    if let Some(state) = slot.borrow_mut().as_mut() {
                                        let message =
                                            start_add_project_asset(state, base, selected);
                                        set_text(state.status, &message);
                                    }
                                }),
                                Ok(None) => STATE.with(|slot| {
                                    if let Some(state) = slot.borrow().as_ref() {
                                        set_text(state.status, "No project file was selected.");
                                    }
                                }),
                                Err(error) => STATE.with(|slot| {
                                    if let Some(state) = slot.borrow().as_ref() {
                                        set_text(state.status, &error);
                                    }
                                }),
                            }
                        }
                    }
                    EDITOR_IMPORT if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        let (cancelled, busy, readable) = STATE.with(|slot| {
                            let state = slot.borrow();
                            let Some(state) = state.as_ref() else { return (false, false, false); };
                            if let Some(task) = state.editor_task.as_ref() {
                                if let Some(cancel) = task.cancel_import.as_ref() {
                                    cancel.store(true, Ordering::Relaxed);
                                    EnableWindow(state.editor_import, 0);
                                    set_text(state.status, "Canceling project import; waiting for filesystem access to finish.");
                                    return (true, true, state.settings_readable);
                                }
                                return (false, true, state.settings_readable);
                            }
                            (false, false, state.settings_readable)
                        });
                        if cancelled {
                            return 0;
                        }
                        if busy || !readable {
                            STATE.with(|slot| {
                                if let Some(state) = slot.borrow().as_ref() {
                                    set_text(
                                        state.status,
                                        if busy {
                                            "A project operation is already running."
                                        } else {
                                            "Settings are unavailable; library was not changed."
                                        },
                                    );
                                }
                            });
                            return 0;
                        }
                        STATE.with(|slot| {
                            if let Some(state) = slot.borrow().as_ref() {
                                set_text(state.status, "Choose a project folder to import.");
                            }
                        });
                        match choose_folder(hwnd) {
                            Ok(Some(folder)) => STATE.with(|slot| {
                                if let Some(state) = slot.borrow_mut().as_mut() {
                                    let message = start_editor_import(state, folder);
                                    set_text(state.status, &message);
                                }
                            }),
                            Ok(None) => STATE.with(|slot| {
                                if let Some(state) = slot.borrow().as_ref() {
                                    set_text(
                                        state.status,
                                        "Project import canceled; no folder selected.",
                                    );
                                }
                            }),
                            Err(error) => STATE.with(|slot| {
                                if let Some(state) = slot.borrow().as_ref() {
                                    set_text(state.status, &error);
                                }
                            }),
                        }
                    }
                    EDITOR_CHECK if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        STATE.with(|slot| {
                            if let Some(state) = slot.borrow_mut().as_mut() {
                                let message = if let Some(cancel) = state
                                    .editor_task
                                    .as_ref()
                                    .and_then(|task| task.cancel_check.as_ref())
                                {
                                    cancel.store(true, Ordering::Relaxed);
                                    EnableWindow(state.editor_check, 0);
                                    "Canceling file check; waiting for filesystem access to finish."
                                        .to_string()
                                } else {
                                    start_editor_check(state)
                                };
                                set_text(state.status, &message);
                            }
                        });
                    }
                    EDITOR_EXPORT if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        let (cancelled, busy, loaded) = STATE.with(|slot| {
                            let state = slot.borrow();
                            let Some(state) = state.as_ref() else { return (false, false, false); };
                            if let Some(task) = state.editor_task.as_ref() {
                                if let Some(cancel) = task.cancel_export.as_ref() {
                                    cancel.store(true, Ordering::Relaxed);
                                    EnableWindow(state.editor_export, 0);
                                    set_text(state.status, "Canceling export; waiting for filesystem access to finish.");
                                    return (true, true, true);
                                }
                                return (false, true, state.editor_base.is_some());
                            }
                            (false, false, state.editor_base.is_some())
                        });
                        if cancelled {
                            return 0;
                        }
                        if busy || !loaded {
                            STATE.with(|slot| {
                                if let Some(state) = slot.borrow().as_ref() {
                                    set_text(
                                        state.status,
                                        if busy {
                                            "A project operation is already running."
                                        } else {
                                            "Load a project before exporting."
                                        },
                                    );
                                }
                            });
                            return 0;
                        }
                        match choose_folder(hwnd) {
                            Ok(Some(parent)) => STATE.with(|slot| {
                                if let Some(state) = slot.borrow_mut().as_mut() {
                                    let message = start_editor_export(state, parent);
                                    set_text(state.status, &message);
                                }
                            }),
                            Ok(None) => {}
                            Err(error) => STATE.with(|slot| {
                                if let Some(state) = slot.borrow().as_ref() {
                                    set_text(state.status, &error);
                                }
                            }),
                        }
                    }
                    LAYER_CREATE if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        let request = STATE.with(|slot| {
                            let slot = slot.borrow();
                            let state = slot.as_ref().ok_or("Control window is unavailable.")?;
                            if state.editor_task.is_some() {
                                return Err("A project operation is already running.");
                            }
                            let base = text(state.video);
                            if layered_scene::image_extension(&PathBuf::from(&base)).is_err() {
                                return Err(
                                    "Select a PNG, JPEG, GIF, WebP, or BMP base image first.",
                                );
                            }
                            let opacity = layer_opacity(state)?;
                            Ok((base, opacity))
                        });
                        let (base, opacity) = match request {
                            Ok(request) => request,
                            Err(message) => {
                                STATE.with(|slot| {
                                    if let Some(state) = slot.borrow().as_ref() {
                                        set_text(state.status, message);
                                    }
                                });
                                return 0;
                            }
                        };
                        STATE.with(|slot| {
                            if let Some(state) = slot.borrow().as_ref() {
                                set_text(state.status, "Choose an overlay image.");
                            }
                        });
                        let overlay = match choose_layer_image(hwnd, "Choose the overlay image") {
                            Ok(Some(path)) => path,
                            Ok(None) => {
                                STATE.with(|slot| {
                                    if let Some(state) = slot.borrow().as_ref() {
                                        set_text(
                                            state.status,
                                            "Layered scene creation canceled; no overlay selected.",
                                        );
                                    }
                                });
                                return 0;
                            }
                            Err(error) => {
                                STATE.with(|slot| {
                                    if let Some(state) = slot.borrow().as_ref() {
                                        set_text(state.status, &error);
                                    }
                                });
                                return 0;
                            }
                        };
                        STATE.with(|slot| {
                            if let Some(state) = slot.borrow().as_ref() {
                                set_text(state.status, "Choose a parent folder for the new scene.");
                            }
                        });
                        match choose_folder_with_title(
                            hwnd,
                            "Choose a parent folder for the new scene",
                        ) {
                            Ok(Some(parent)) => STATE.with(|slot| {
                                if let Some(state) = slot.borrow_mut().as_mut() {
                                    let message =
                                        start_layered_create(state, base, overlay, parent, opacity);
                                    set_text(state.status, &message);
                                }
                            }),
                            Ok(None) => STATE.with(|slot| {
                                if let Some(state) = slot.borrow().as_ref() {
                                    set_text(
                                        state.status,
                                        "Layered scene creation canceled; no folder selected.",
                                    );
                                }
                            }),
                            Err(error) => STATE.with(|slot| {
                                if let Some(state) = slot.borrow().as_ref() {
                                    set_text(state.status, &error);
                                }
                            }),
                        }
                    }
                    LAYER_REPLACE_BASE | LAYER_REPLACE_OVERLAY
                        if ((w >> 16) & 0xffff) == BN_CLICKED as usize =>
                    {
                        let request = STATE.with(|slot| {
                            let slot = slot.borrow();
                            let state = slot.as_ref().ok_or("Control window is unavailable.")?;
                            if state.editor_task.is_some() {
                                return Err("A project operation is already running.");
                            }
                            let field = text(state.video);
                            if !project::is_project(&PathBuf::from(&field)) {
                                return Err("Select a layered .rlwp project first.");
                            }
                            Ok(field)
                        });
                        let field_snapshot = match request {
                            Ok(field) => field,
                            Err(message) => {
                                STATE.with(|slot| {
                                    if let Some(state) = slot.borrow().as_ref() {
                                        set_text(state.status, message);
                                    }
                                });
                                return 0;
                            }
                        };
                        let (layer, caption) = if id == LAYER_REPLACE_BASE {
                            (
                                layered_scene::Layer::Base,
                                "Choose a replacement base image",
                            )
                        } else {
                            (
                                layered_scene::Layer::Overlay,
                                "Choose a replacement overlay image",
                            )
                        };
                        STATE.with(|slot| {
                            if let Some(state) = slot.borrow().as_ref() {
                                set_text(state.status, caption);
                            }
                        });
                        match choose_layer_image(hwnd, caption) {
                            Ok(Some(replacement)) => STATE.with(|slot| {
                                if let Some(state) = slot.borrow_mut().as_mut() {
                                    let message = start_layered_replacement(
                                        state,
                                        field_snapshot,
                                        replacement,
                                        layer,
                                    );
                                    set_text(state.status, &message);
                                }
                            }),
                            Ok(None) => STATE.with(|slot| {
                                if let Some(state) = slot.borrow().as_ref() {
                                    set_text(
                                        state.status,
                                        "Layer replacement canceled; no image selected.",
                                    );
                                }
                            }),
                            Err(error) => STATE.with(|slot| {
                                if let Some(state) = slot.borrow().as_ref() {
                                    set_text(state.status, &error);
                                }
                            }),
                        }
                    }
                    LAYER_LOAD | LAYER_SAVE_COPY | LAYER_SAVE_EFFECT | LAYER_SAVE_SETTINGS
                    | LAYER_SWAP
                        if ((w >> 16) & 0xffff) == BN_CLICKED as usize =>
                    {
                        STATE.with(|slot| {
                            if let Some(state) = slot.borrow_mut().as_mut() {
                                let message = start_layered_edit(state, id);
                                set_text(state.status, &message);
                            }
                        });
                    }
                    CREATE_PROJECT if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        STATE.with(|slot| {
                            if let Some(state) = slot.borrow_mut().as_mut() {
                                let message = start_editor_create(state);
                                set_text(state.status, &message);
                            }
                        });
                    }
                    IMPORT_FOLDER if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        let canceled = STATE.with(|slot| {
                            if let Some(state) = slot.borrow().as_ref() {
                                if let Some(scan) = state.folder_scan.as_ref() {
                                    scan.cancelled.store(true, Ordering::Relaxed);
                                    EnableWindow(state.import_button, 0);
                                    set_text(
                                        state.status,
                                        "Canceling import; waiting for folder access to finish.",
                                    );
                                    return true;
                                }
                            }
                            false
                        });
                        if canceled {
                            return 0;
                        }
                        let entered = STATE.with(|slot| {
                            slot.borrow().as_ref().and_then(|state| {
                                paths::absolute_input(&PathBuf::from(text(state.video))).ok()
                            })
                        });
                        let selected = if entered.as_ref().is_some_and(|path| path.is_dir()) {
                            Ok(entered)
                        } else {
                            choose_folder(hwnd)
                        };
                        match selected {
                            Ok(Some(folder)) => STATE.with(|slot| {
                                if let Some(state) = slot.borrow_mut().as_mut() {
                                    let message = start_folder_scan(state, folder);
                                    set_text(state.status, &message);
                                }
                            }),
                            Ok(None) => {}
                            Err(error) => STATE.with(|slot| {
                                if let Some(state) = slot.borrow().as_ref() {
                                    set_text(state.status, &error);
                                }
                            }),
                        }
                    }
                    ROTATE if ((w >> 16) & 0xffff) == BN_CLICKED as usize => STATE.with(|s| {
                        if let Some(state) = s.borrow_mut().as_mut() {
                            let enabled = SendMessageW(state.rotate_checkbox, BM_GETCHECK, 0, 0)
                                == BST_CHECKED as isize;
                            let message = if enabled {
                                match enable_rotation(state, Instant::now()) {
                                    Ok(()) if state.saved_rotation.is_some() => {
                                        remember_rotation(state, true)
                                    }
                                    Ok(()) => "Auto-change enabled for this target and session."
                                        .to_string(),
                                    Err(error) => {
                                        disable_rotation(state);
                                        error
                                    }
                                }
                            } else {
                                disable_rotation(state);
                                "Auto-change is off.".to_string()
                            };
                            set_text(state.status, &message);
                        }
                    }),
                    LIBRARY_ADD | LIBRARY_REMOVE if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        STATE.with(|slot| {
                            if let Some(state) = slot.borrow_mut().as_mut() {
                                let message = change_library(state, id == LIBRARY_ADD);
                                set_text(state.status, &message);
                            }
                        });
                    }
                    LIBRARY_MOVE_UP | LIBRARY_MOVE_DOWN
                        if ((w >> 16) & 0xffff) == BN_CLICKED as usize =>
                    {
                        STATE.with(|slot| {
                            if let Some(state) = slot.borrow_mut().as_mut() {
                                let direction = if id == LIBRARY_MOVE_UP {
                                    library_import::MoveDirection::Up
                                } else {
                                    library_import::MoveDirection::Down
                                };
                                let message = move_library_entry(state, direction);
                                set_text(state.status, &message);
                            }
                        });
                    }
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
                    START_WITH_WINDOWS if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        STATE.with(|slot| {
                            if let Some(state) = slot.borrow_mut().as_mut() {
                                let enabled =
                                    SendMessageW(state.startup_checkbox, BM_GETCHECK, 0, 0)
                                        == BST_CHECKED as isize;
                                let message = set_windows_startup(state, enabled);
                                SendMessageW(
                                    state.startup_checkbox,
                                    BM_SETCHECK,
                                    if state.startup_enabled {
                                        BST_CHECKED as usize
                                    } else {
                                        0
                                    },
                                    0,
                                );
                                set_text(state.status, &message);
                            }
                        });
                    }
                    AUTO_RESTORE if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        STATE.with(|s| {
                            if let Some(state) = s.borrow_mut().as_mut() {
                                let enabled =
                                    SendMessageW(state.restore_checkbox, BM_GETCHECK, 0, 0)
                                        == BST_CHECKED as isize;
                                let message = set_restore_preference(state, enabled);
                                SendMessageW(
                                    state.restore_checkbox,
                                    BM_SETCHECK,
                                    if state.restore_on_launch {
                                        BST_CHECKED as usize
                                    } else {
                                        0
                                    },
                                    0,
                                );
                                set_text(state.status, &message);
                            }
                        })
                    }
                    FAST_RENDERING if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        STATE.with(|slot| {
                            if let Some(state) = slot.borrow_mut().as_mut() {
                                let enabled = SendMessageW(state.fast_rendering, BM_GETCHECK, 0, 0)
                                    == BST_CHECKED as isize;
                                let message = set_fast_rendering_preference(state, enabled);
                                SendMessageW(
                                    state.fast_rendering,
                                    BM_SETCHECK,
                                    if state.fast_rendering_enabled {
                                        BST_CHECKED as usize
                                    } else {
                                        0
                                    },
                                    0,
                                );
                                set_text(state.status, &message);
                            }
                        });
                    }
                    RESTORE_ROTATION if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        STATE.with(|slot| {
                            if let Some(state) = slot.borrow_mut().as_mut() {
                                let enabled =
                                    SendMessageW(state.restore_rotation, BM_GETCHECK, 0, 0)
                                        == BST_CHECKED as isize;
                                let message = remember_rotation(state, enabled);
                                SendMessageW(
                                    state.restore_rotation,
                                    BM_SETCHECK,
                                    if state.saved_rotation.is_some() {
                                        BST_CHECKED as usize
                                    } else {
                                        0
                                    },
                                    0,
                                );
                                set_text(state.status, &message);
                            }
                        });
                    }
                    BATTERY | MAXIMIZED if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        STATE.with(|slot| {
                            if let Some(state) = slot.borrow_mut().as_mut() {
                                let (control, preference) = if id == BATTERY {
                                    (state.battery, settings::PausePreference::Battery)
                                } else {
                                    (state.maximized, settings::PausePreference::Maximized)
                                };
                                let enabled = SendMessageW(control, BM_GETCHECK, 0, 0)
                                    == BST_CHECKED as isize;
                                let mut message = set_pause_preference(state, preference, enabled);
                                let retained = match preference {
                                    settings::PausePreference::Battery => state.battery_enabled,
                                    settings::PausePreference::Maximized => state.maximized_enabled,
                                };
                                SendMessageW(
                                    control,
                                    BM_SETCHECK,
                                    if retained { BST_CHECKED as usize } else { 0 },
                                    0,
                                );
                                if state.players.len() > 0 {
                                    let settings_warning = state
                                        .settings_warning
                                        .as_deref()
                                        .filter(|warning| *warning != message);
                                    let running = state
                                        .playback_status
                                        .running(state.players.len(), settings_warning);
                                    message.push(' ');
                                    message.push_str(&running);
                                }
                                set_text(state.status, &message);
                            }
                        });
                    }
                    PAUSE_ALL => STATE.with(|s| {
                        if let Some(state) = s.borrow_mut().as_mut() {
                            let message = toggle_manual_pause(state);
                            set_text(state.status, &message);
                        }
                    }),
                    APPLY_VOLUME if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        STATE.with(|s| {
                            if let Some(state) = s.borrow_mut().as_mut() {
                                let message = apply_volume(state);
                                set_text(state.status, &message);
                            }
                        });
                    }
                    PREVIEW if ((w >> 16) & 0xffff) == BN_CLICKED as usize => {
                        STATE.with(|slot| {
                            if let Some(state) = slot.borrow_mut().as_mut() {
                                let message = toggle_preview(state);
                                set_text(state.status, &message);
                            }
                        });
                    }
                    START | NEXT_WALLPAPER | PREVIOUS_WALLPAPER => STATE.with(|s| {
                        if let Some(state) = s.borrow_mut().as_mut() {
                            disable_rotation(state);
                            state.playback_status.clear();
                            let message = match if id == NEXT_WALLPAPER || id == PREVIOUS_WALLPAPER
                            {
                                start_adjacent(state, id == PREVIOUS_WALLPAPER)
                            } else {
                                start(state)
                            } {
                                Ok(None) => "Starting wallpaper...".to_string(),
                                Ok(Some(warning)) => warning,
                                Err(e) => {
                                    state.playback_status.warn(e.clone());
                                    e
                                }
                            };
                            set_text(state.status, &message);
                        }
                    }),
                    STOP => STATE.with(|s| {
                        if let Some(state) = s.borrow_mut().as_mut() {
                            disable_rotation(state);
                            state.playback_status.clear();
                            let message = match selected_target(state) {
                                Ok(target) => {
                                    let stopped_pending = state.pending.remove(&target);
                                    let stopped_player = state.players.remove(&target);
                                    if stopped_pending || stopped_player {
                                        "Stop requested for the selected wallpaper.".to_string()
                                    } else {
                                        "No wallpaper is running for this selection.".to_string()
                                    }
                                }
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
                    FORGET_SAVED => STATE.with(|s| {
                        if let Some(state) = s.borrow_mut().as_mut() {
                            let message = forget_saved(state);
                            set_text(state.status, &message);
                        }
                    }),
                    STOP_ALL => STATE.with(|s| {
                        if let Some(state) = s.borrow_mut().as_mut() {
                            stop_all(state);
                            set_text(state.status, "Stop requested for all wallpapers.");
                        }
                    }),
                    _ => {}
                }
                0
            }
            WM_DISPLAYCHANGE => {
                DISPLAY_REFRESH_PENDING.with(|pending| pending.set(true));
                STATE.with(|s| {
                    if let Ok(mut slot) = s.try_borrow_mut() {
                        if let Some(state) = slot.as_mut() {
                            if state.rotation.is_some() || state.pending_rotation_restore.is_some()
                            {
                                disable_rotation(state);
                                set_text(
                                    state.status,
                                    "Auto-change stopped after a display change.",
                                );
                            }
                        }
                    }
                });
                0
            }
            WM_TIMER => {
                if DISPLAY_REFRESH_PENDING.with(Cell::get) {
                    match refresh_monitors() {
                        Ok(()) => DISPLAY_REFRESH_PENDING.with(|pending| pending.set(false)),
                        Err(error) => STATE.with(|slot| {
                            if let Ok(state) = slot.try_borrow() {
                                if let Some(state) = state.as_ref() {
                                    set_text(state.status, &error);
                                }
                            }
                        }),
                    }
                }
                STATE.with(|s| {
                    if let Some(state) = s.borrow_mut().as_mut() {
                        let now = Instant::now();
                        let scan = state.folder_scan.as_ref().map(|scan| {
                            (scan.receiver.try_recv(), scan.cancelled.load(Ordering::Relaxed))
                        });
                        match scan {
                            Some((Ok(result), cancelled)) => {
                                state.folder_scan = None;
                                let message = finish_folder_scan(state, result, cancelled);
                                set_text(state.status, &message);
                            }
                            Some((Err(TryRecvError::Disconnected), cancelled)) => {
                                state.folder_scan = None;
                                let message = finish_folder_scan(
                                    state, Err("Folder scan stopped unexpectedly.".into()), cancelled,
                                );
                                set_text(state.status, &message);
                            }
                            _ => {}
                        }
                        let editor_result = state.editor_task.as_ref().map(|task| task.receiver.try_recv());
                        if let Some(result) = editor_result {
                            if !matches!(result, Err(TryRecvError::Empty)) {
                                let message = finish_editor_task(state, result);
                                set_text(state.status, &message);
                            }
                        }
                        let interrupted = timing::interrupted(state.last_timer, now);
                        if interrupted {
                            state.pending.retain_mut(|_, pending| {
                                pending.started = now;
                                true
                            });
                        }
                        state.last_timer = now;
                        let mut failure = None;
                        let completed = state.pending.extract_if(|_, pending| {
                            if let Some(error) = poll_exit(&mut pending.player) {
                                pending.result = Some(Err(error));
                                return true;
                            }
                            if pending.player.exited.is_some() {
                                return false;
                            }
                            let result = match pending.signal.try_read() {
                                Ok(true) => Some(Ok(())),
                                Ok(false) | Err(TryRecvError::Disconnected) => {
                                    Some(Err("Player closed before reporting readiness.".into()))
                                }
                                Err(TryRecvError::Empty)
                                    if crate::startup_timeout::expired(
                                        pending.player.web,
                                        pending.started.elapsed(),
                                    ) =>
                                {
                                    Some(Err(format!(
                                        "Player did not become ready within {} seconds.",
                                        crate::startup_timeout::control(pending.player.web)
                                            .as_secs()
                                    )))
                                }
                                Err(TryRecvError::Empty) => None,
                            };
                            pending.result = result;
                            pending.result.is_some()
                        });
                        for (target, mut pending) in completed {
                            match pending.result.take().expect("completion recorded") {
                                Ok(()) => {
                                    let field_update =
                                        state.rotation.as_ref().and_then(|rotation| {
                                            let request = pending.save.as_ref()?;
                                            if rotation.target != target
                                                || !settings::same_library_entry(
                                                    &rotation.cursor,
                                                    &request.media,
                                                )
                                            {
                                                return None;
                                            }
                                            let monitor = match &target {
                                                Target::Desktop => None,
                                                Target::Monitor(name) => Some(name.clone()),
                                            };
                                            let playing = state
                                                .assignments
                                                .iter()
                                                .find(|assignment| {
                                                    settings::same_target(
                                                        &assignment.monitor,
                                                        &monitor,
                                                    )
                                                })
                                                .map(|assignment| assignment.media.as_path());
                                            let field = paths::absolute_input(&PathBuf::from(
                                                text(state.video),
                                            ))
                                            .ok();
                                            rotation::field_follows_playback(
                                                field.as_deref(),
                                                playing,
                                            )
                                            .then(|| request.media.clone())
                                        });
                                    if let Some(request) = pending.save.take() {
                                        state.settings_warning =
                                            save_ready(state, &target, request);
                                    }
                                    state.players.insert(target, pending.player);
                                    if let Some(media) = field_update {
                                        let value: Vec<u16> = media
                                            .as_os_str()
                                            .encode_wide()
                                            .chain(Some(0))
                                            .collect();
                                        SetWindowTextW(state.video, value.as_ptr());
                                    }
                                    state.reported_running = false;
                                }
                                Err(error) => {
                                    if let (Some(rotation), Some(request)) =
                                        (state.rotation.as_mut(), pending.save.as_ref())
                                    {
                                        if rotation.target == target
                                            && settings::same_library_entry(
                                                &rotation.cursor,
                                                &request.media,
                                            )
                                        {
                                            rotation.failed.record(&request.media);
                                        }
                                    }
                                    failure = Some(format!("Player for {target:?}: {error}"))
                                }
                            }
                        }
                        state.players.retain_mut(|target, player| {
                            if let Some(error) = poll_exit(player) {
                                failure = Some(format!("Player for {target:?}: {error}"));
                                false
                            } else {
                                true
                            }
                        });
                        let mut paused_count = 0;
                        let mut active_count = 0;
                        let mut waiting_count = state.pending.len();
                        state.players.retain_mut(|_, player| {
                            match player.errors.as_ref().map(|capture| capture.pause_state()).unwrap_or(crate::pause_report::PauseState::Unknown) {
                                crate::pause_report::PauseState::Paused => paused_count += 1,
                                crate::pause_report::PauseState::Active => active_count += 1,
                                crate::pause_report::PauseState::Unknown => waiting_count += 1,
                            }
                            true
                        });
                        let report = format!("Last reports (may lag):\n{paused_count} paused, {active_count} active, {waiting_count} waiting");
                        if state.last_pause_report != report {
                            set_text(state.pause_report, &report);
                            state.last_pause_report = report;
                        }
                        let mut warning = None;
                        if failure.is_none() {
                            state.players.retain_mut(|target, player| {
                                if warning.is_none() {
                                    warning = player.errors.as_ref().and_then(|capture| {
                                        capture.try_warning().map(|message| {
                                            format!("Player for {target:?}: {message}")
                                        })
                                    });
                                }
                                true
                            });
                        }
                        let preview_message =
                            state.preview.as_mut().and_then(poll_exit).map(|error| {
                                let clean = state
                                    .preview
                                    .as_ref()
                                    .and_then(|preview| preview.exited.as_ref())
                                    .is_some_and(|(status, _)| status.success());
                                state.preview = None;
                                set_text(state.preview_button, "Preview");
                                if clean {
                                    "Preview closed.".to_string()
                                } else {
                                    format!("Preview ended: {error}")
                                }
                            });
                        let resumed_rotation = resume_rotation_when_ready(state, now);
                        if let Some(error) = failure {
                            state.playback_status.warn(error.clone());
                            set_text(state.status, &error);
                        } else if let Some(message) = warning {
                            state.playback_status.warn(message.clone());
                            set_text(state.status, &message);
                        } else if let Some(message) = resumed_rotation {
                            if message.starts_with("Auto-change was not restored:") {
                                state.playback_status.warn(message.clone());
                            }
                            set_text(state.status, &message);
                        } else if let Some(message) = preview_message {
                            set_text(state.status, &message);
                        } else if state.players.len() > 0 && !state.reported_running {
                            state.reported_running = true;
                            let message = state
                                .playback_status
                                .running(state.players.len(), state.settings_warning.as_deref());
                            set_text(state.status, &message);
                        }
                        rotation_tick(state, now, interrupted);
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
    pub fn report_error(error: &str) {
        unsafe {
            MessageBoxW(
                ptr::null_mut(),
                wide(error).as_ptr(),
                wide("Rust Live Wallpaper").as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    pub fn run() -> Result<(), String> {
        let background =
            startup::parse_background(std::env::args_os().skip(1)).map_err(str::to_string)?;
        let guard = single_instance::Guard::acquire(INSTANCE_NAME)
            .map_err(|e| format!("Could not check for another instance: {e}"))?;
        let Some(_guard) = guard else {
            if background {
                return Ok(());
            }
            unsafe {
                let mut existing = ptr::null_mut();
                for _ in 0..10 {
                    existing = FindWindowW(wide(CLASS_NAME).as_ptr(), ptr::null());
                    if !existing.is_null() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                let delivered = if existing.is_null() {
                    false
                } else {
                    let mut process_id = 0u32;
                    GetWindowThreadProcessId(existing, &mut process_id);
                    if process_id != 0 {
                        AllowSetForegroundWindow(process_id);
                    }
                    PostMessageW(existing, SHOW_CONTROLS, 0, 0) != 0
                };
                if !delivered {
                    MessageBoxW(ptr::null_mut(), wide("Rust Live Wallpaper is already running. Open it from the notification area.").as_ptr(),
                        wide("Rust Live Wallpaper").as_ptr(), MB_OK | MB_ICONINFORMATION);
                }
            }
            return Ok(());
        };
        unsafe {
            let instance = GetModuleHandleW(ptr::null());
            if instance.is_null() {
                return Err("Cannot access application module".into());
            }
            let taskbar_message = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            TASKBAR_CREATED.with(|message| message.set(taskbar_message));
            let name = wide(CLASS_NAME);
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
            let (x, y, width, height) = initial_window_bounds();
            let hwnd = CreateWindowExW(
                0,
                name.as_ptr(),
                wide("Rust Live Wallpaper — experimental").as_ptr(),
                WS_OVERLAPPED
                    | WS_CAPTION
                    | WS_SYSMENU
                    | WS_MINIMIZEBOX
                    | WS_MAXIMIZEBOX
                    | WS_THICKFRAME
                    | WS_VSCROLL
                    | WS_HSCROLL
                    | if background { 0 } else { WS_VISIBLE },
                x,
                y,
                width,
                height,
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
                if background {
                    ShowWindow(hwnd, SW_SHOW);
                }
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
                if IsDialogMessageW(hwnd, &msg) == 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                } else if msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN {
                    reveal_focused_control(hwnd);
                }
            }
            Ok(())
        }
    }
    #[cfg(test)]
    mod drop_tests {
        use super::*;
        use windows_sys::Win32::System::Memory::{
            GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
        };

        #[test]
        fn web_hosts_share_a_job_only_while_their_profile_is_in_use() {
            let mut jobs = WebJobs::default();
            let first = jobs
                .for_profile(std::path::Path::new(r"C:\profile-one"))
                .unwrap();
            let second = jobs
                .for_profile(std::path::Path::new(r"C:\profile-one"))
                .unwrap();
            let other = jobs
                .for_profile(std::path::Path::new(r"C:\profile-two"))
                .unwrap();
            assert!(Rc::ptr_eq(&first, &second));
            assert!(!Rc::ptr_eq(&first, &other));
            let retired = Rc::downgrade(&first);
            drop(first);
            assert!(retired.upgrade().is_some());
            drop(second);
            assert!(retired.upgrade().is_none());
            let replacement = jobs
                .for_profile(std::path::Path::new(r"C:\profile-one"))
                .unwrap();
            assert!(!Rc::ptr_eq(&replacement, &other));
            assert_eq!(jobs.0.len(), 2);
        }

        unsafe fn send_drop(hwnd: HWND, paths: &[&str]) {
            let mut names: Vec<u16> = Vec::new();
            for path in paths {
                names.extend(path.encode_utf16());
                names.push(0);
            }
            names.push(0);
            let size = 20 + names.len() * 2;
            let memory = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, size);
            assert!(!memory.is_null());
            let data = GlobalLock(memory).cast::<u8>();
            assert!(!data.is_null());
            ptr::write_unaligned(data.cast::<u32>(), 20);
            ptr::write_unaligned(data.add(16).cast::<u32>(), 1);
            ptr::copy_nonoverlapping(names.as_ptr().cast::<u8>(), data.add(20), names.len() * 2);
            GlobalUnlock(memory);
            SendMessageW(hwnd, WM_DROPFILES, memory as usize, 0);
        }

        #[test]
        fn drop_message_selects_one_path_without_changing_library() {
            if std::env::var("GITHUB_ACTIONS").as_deref() != Ok("true")
                || std::env::var("RUNNER_ENVIRONMENT").as_deref() != Ok("github-hosted")
                || std::env::var("RUST_WALLPAPER_CI_DROP_TEST").as_deref() != Ok("1")
            {
                return;
            }
            unsafe {
                let instance = GetModuleHandleW(ptr::null());
                assert!(!instance.is_null());
                let class_name = wide("RustWallpaperDropTest");
                let class = WNDCLASSW {
                    lpfnWndProc: Some(wndproc),
                    hInstance: instance,
                    lpszClassName: class_name.as_ptr(),
                    ..std::mem::zeroed()
                };
                assert_ne!(RegisterClassW(&class), 0);
                let hwnd = CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    wide("Drop test").as_ptr(),
                    WS_OVERLAPPED,
                    0,
                    0,
                    615,
                    735,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    instance,
                    ptr::null(),
                );
                assert!(!hwnd.is_null());
                assert_ne!(
                    GetWindowLongW(hwnd, GWL_EXSTYLE) & WS_EX_ACCEPTFILES as i32,
                    0
                );
                let unicode = r"C:\Wallpapers\сцена.gif";
                send_drop(hwnd, &[unicode]);
                STATE.with(|slot| {
                    let state = slot.borrow();
                    let state = state.as_ref().unwrap();
                    assert_eq!(text(state.video), OsString::from(unicode));
                    assert!(state.library.is_empty());
                    assert_eq!(state.players.len(), 0);
                });
                send_drop(hwnd, &[r"C:\first.gif", r"C:\second.gif"]);
                STATE.with(|slot| {
                    let state = slot.borrow();
                    let state = state.as_ref().unwrap();
                    assert_eq!(text(state.video), OsString::from(unicode));
                    assert_eq!(
                        text(state.status),
                        OsString::from("Drop one file or folder at a time.")
                    );
                });
                let folder = r"C:\Wallpapers";
                send_drop(hwnd, &[folder]);
                STATE.with(|slot| {
                    let state = slot.borrow();
                    let state = state.as_ref().unwrap();
                    assert_eq!(text(state.video), OsString::from(folder));
                    assert!(state.library.is_empty());
                    assert_eq!(state.players.len(), 0);
                });
                // Model a completed worker result still waiting for the UI timer.
                // Cancel through the real command handler before delivering it.
                STATE.with(|slot| {
                    let mut state = slot.borrow_mut();
                    let state = state.as_mut().unwrap();
                    let base = PathBuf::from(r"C:\fixture\project.json");
                    let source_snapshot = OsString::from("scene.mp4");
                    set_text(state.editor_source, "scene.mp4");
                    state.editor_base = Some(base.clone());
                    let (sender, receiver) = mpsc::sync_channel(1);
                    sender
                        .send(EditorOutcome::PreviewSource {
                            base,
                            source_snapshot,
                            preview_generation: state.preview_generation,
                            result: Ok(PathBuf::from(r"C:\fixture\scene.mp4")),
                        })
                        .unwrap();
                    state.editor_task = Some(EditorTask {
                        receiver,
                        cancel_export: None,
                        cancel_check: None,
                        cancel_import: None,
                    });
                    state.editor_preview_pending = true;
                    set_text(state.editor_preview, "Cancel preview");
                });
                SendMessageW(hwnd, WM_COMMAND, EDITOR_PREVIEW, 0);
                STATE.with(|slot| {
                    let mut state = slot.borrow_mut();
                    let state = state.as_mut().unwrap();
                    let result = state.editor_task.as_ref().unwrap().receiver.try_recv();
                    assert_eq!(
                        finish_editor_task(state, result),
                        "Preview request canceled."
                    );
                    assert!(state.preview.is_none());
                    assert_eq!(state.players.len(), 0);
                    assert_eq!(text(state.editor_preview), OsString::from("Preview edits"));
                });
                println!("Queued preview cancellation check: commandHandled=true; resultIgnored=true; noPlayerStarted=true");

                // A fast import can finish before the UI processes its result.
                let fixture = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
                    .join("queued-import-fixture");
                std::fs::create_dir_all(&fixture).unwrap();
                std::fs::write(fixture.join("scene.mp4"), b"test media").unwrap();
                std::fs::write(
                    fixture.join("project.rlwp"),
                    br#"{"version":1,"title":"Fixture","source":"scene.mp4"}"#,
                )
                .unwrap();
                let settings_path = settings::location().unwrap();
                settings::save(&settings_path, &settings::Settings::default()).unwrap();
                let settings_before = std::fs::read(&settings_path).unwrap();
                let cancelled = Arc::new(AtomicBool::new(false));
                let candidate = project::prepare_import(&fixture, &cancelled).unwrap();
                STATE.with(|slot| {
                    let mut state = slot.borrow_mut();
                    let state = state.as_mut().unwrap();
                    assert!(state.settings_readable);
                    let (sender, receiver) = mpsc::sync_channel(1);
                    sender
                        .send(EditorOutcome::Imported {
                            field_snapshot: text(state.video),
                            cancelled: Arc::clone(&cancelled),
                            result: Ok(candidate),
                        })
                        .unwrap();
                    state.editor_task = Some(EditorTask {
                        receiver,
                        cancel_export: None,
                        cancel_check: None,
                        cancel_import: Some(Arc::clone(&cancelled)),
                    });
                    set_text(state.editor_import, "Cancel project import");
                });
                SendMessageW(hwnd, WM_COMMAND, EDITOR_IMPORT, 0);
                assert!(cancelled.load(Ordering::Relaxed));
                STATE.with(|slot| {
                    let mut state = slot.borrow_mut();
                    let state = state.as_mut().unwrap();
                    let result = state.editor_task.as_ref().unwrap().receiver.try_recv();
                    assert_eq!(
                        finish_editor_task(state, result),
                        "Project import canceled; library was not changed."
                    );
                    assert!(state.library.is_empty());
                    assert_eq!(text(state.video), OsString::from(folder));
                    assert_eq!(
                        text(state.editor_import),
                        OsString::from("Import project folder...")
                    );
                });
                assert_eq!(std::fs::read(settings_path).unwrap(), settings_before);
                std::fs::remove_dir_all(fixture).unwrap();
                println!("Queued project import cancellation check: commandHandled=true; libraryUnchanged=true; selectionUnchanged=true; settingsUnchanged=true");
                STATE.with(|slot| {
                    let mut state = slot.borrow_mut();
                    let state = state.as_mut().unwrap();
                    let field_snapshot = text(state.video);
                    let opacity_snapshot = text(state.layer_opacity);
                    set_text(state.video, r"C:\different-project.rlwp");
                    assert_eq!(
                        finish_editor_task(
                            state,
                            Ok(EditorOutcome::LayerLoaded {
                                field_snapshot,
                                opacity_snapshot: opacity_snapshot.clone(),
                                effect_snapshot: SendMessageW(
                                    state.layer_effect,
                                    CB_GETCURSEL,
                                    0,
                                    0
                                ),
                                fit_snapshot: SendMessageW(state.layer_fit, CB_GETCURSEL, 0, 0),
                                overlay_fit_snapshot: SendMessageW(
                                    state.layer_overlay_fit,
                                    CB_GETCURSEL,
                                    0,
                                    0
                                ),
                                result: Ok((
                                    73,
                                    layered_scene::Effect::Still,
                                    layered_scene::Fits {
                                        base: layered_scene::Fit::Cover,
                                        overlay: layered_scene::Fit::Cover
                                    }
                                )),
                            })
                        ),
                        "Selection or layer settings changed; scene was not loaded."
                    );
                    assert_eq!(text(state.layer_opacity), opacity_snapshot);
                    let field_snapshot = text(state.video);
                    let fit_snapshot = SendMessageW(state.layer_fit, CB_GETCURSEL, 0, 0);
                    assert!(SendMessageW(state.layer_fit, CB_SETCURSEL, 1, 0) >= 0);
                    assert_eq!(
                        finish_editor_task(
                            state,
                            Ok(EditorOutcome::LayerLoaded {
                                field_snapshot,
                                opacity_snapshot: opacity_snapshot.clone(),
                                effect_snapshot: SendMessageW(
                                    state.layer_effect,
                                    CB_GETCURSEL,
                                    0,
                                    0
                                ),
                                fit_snapshot,
                                overlay_fit_snapshot: SendMessageW(
                                    state.layer_overlay_fit,
                                    CB_GETCURSEL,
                                    0,
                                    0
                                ),
                                result: Ok((
                                    73,
                                    layered_scene::Effect::Still,
                                    layered_scene::Fits {
                                        base: layered_scene::Fit::Cover,
                                        overlay: layered_scene::Fit::Cover
                                    }
                                )),
                            })
                        ),
                        "Selection or layer settings changed; scene was not loaded."
                    );
                    assert_eq!(SendMessageW(state.layer_fit, CB_GETCURSEL, 0, 0), 1);
                    let overlay_fit_snapshot =
                        SendMessageW(state.layer_overlay_fit, CB_GETCURSEL, 0, 0);
                    assert!(SendMessageW(state.layer_overlay_fit, CB_SETCURSEL, 2, 0) >= 0);
                    assert_eq!(
                        finish_editor_task(
                            state,
                            Ok(EditorOutcome::LayerLoaded {
                                field_snapshot: text(state.video),
                                opacity_snapshot: opacity_snapshot.clone(),
                                effect_snapshot: SendMessageW(
                                    state.layer_effect,
                                    CB_GETCURSEL,
                                    0,
                                    0
                                ),
                                fit_snapshot: SendMessageW(state.layer_fit, CB_GETCURSEL, 0, 0),
                                overlay_fit_snapshot,
                                result: Ok((
                                    73,
                                    layered_scene::Effect::Still,
                                    layered_scene::Fits {
                                        base: layered_scene::Fit::Cover,
                                        overlay: layered_scene::Fit::Cover
                                    }
                                )),
                            })
                        ),
                        "Selection or layer settings changed; scene was not loaded."
                    );
                    assert_eq!(SendMessageW(state.layer_overlay_fit, CB_GETCURSEL, 0, 0), 2);
                });
                println!(
                    "Stale layered scene load check: selectionChanged=true; opacityUnchanged=true"
                );
                assert_ne!(DestroyWindow(hwnd), 0);
                assert_ne!(UnregisterClassW(class_name.as_ptr(), instance), 0);
                println!("Drop message check: unicodePath=true; multipleRejected=true; folderPath=true; libraryUnchanged=true; noPlayerStarted=true");
            }
        }
    }
}
fn main() {
    #[cfg(windows)]
    if let Err(e) = ui::run() {
        eprintln!("{e}");
        ui::report_error(&e);
        std::process::exit(1);
    }
}
