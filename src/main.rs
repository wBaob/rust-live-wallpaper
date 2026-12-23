//! Read-only diagnostic for Explorer desktop window topology.
#[cfg(windows)]
mod windows {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, EnumWindows, GetClassNameW, GetWindowThreadProcessId,
    };

    struct Window {
        class: String,
        pid: u32,
        depth: u8,
    }

    unsafe extern "system" fn child(hwnd: HWND, param: LPARAM) -> i32 {
        // EnumChildWindows visits all descendants; this is a flat list, not a tree.
        let windows = &mut *(param as *mut Vec<Window>);
        windows.push(read(hwnd, 1));
        1
    }

    unsafe fn read(hwnd: HWND, depth: u8) -> Window {
        let mut name = [0u16; 256];
        let len = GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32);
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        Window {
            class: String::from_utf16_lossy(&name[..len.max(0) as usize]),
            pid,
            depth,
        }
    }

    unsafe extern "system" fn top(hwnd: HWND, param: LPARAM) -> i32 {
        let windows = &mut *(param as *mut Vec<Window>);
        let root = read(hwnd, 0);
        if root.class == "Progman" || root.class == "WorkerW" {
            windows.push(root);
            EnumChildWindows(hwnd, Some(child), param);
        }
        1
    }

    pub fn run() -> Result<(), String> {
        let mut windows: Vec<Window> = Vec::new();
        let result = unsafe {
            EnumWindows(
                Some(top),
                (&mut windows as *mut Vec<Window>).cast::<c_void>() as LPARAM,
            )
        };
        if result == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        println!("Explorer desktop window classes (descendants shown flat):");
        for w in &windows {
            println!(
                "{}{} [pid={}]",
                if w.depth == 0 { "" } else { "  " },
                w.class,
                w.pid
            );
        }
        if !windows.iter().any(|w| w.class == "SHELLDLL_DefView") {
            return Err(
                "Desktop icon view not found; no attachment strategy can be selected.".into(),
            );
        }
        println!("Desktop icon view found. This probe does not attach or modify windows.");
        Ok(())
    }
}

fn main() {
    #[cfg(windows)]
    if let Err(error) = windows::run() {
        eprintln!("Desktop probe failed: {error}");
        std::process::exit(1);
    }
    #[cfg(not(windows))]
    {
        eprintln!("This diagnostic requires Windows.");
        std::process::exit(1);
    }
}
