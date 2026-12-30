//! Bounded discovery of media files in a chosen folder.
use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

const MAX_ENTRIES: usize = 4096;
const MEDIA_EXTENSIONS: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "avi", "m4v", "png", "jpg", "jpeg", "gif", "webp", "bmp", "html",
    "htm",
];

pub fn is_html(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("html") || extension.eq_ignore_ascii_case("htm")
        })
}

#[derive(Clone, Copy)]
pub enum MoveDirection {
    Up,
    Down,
}

/// Move one selected entry without wrapping past the ends of the library.
pub fn move_entry<T>(entries: &mut [T], index: usize, direction: MoveDirection) -> Option<usize> {
    if index >= entries.len() {
        return None;
    }
    let destination = match direction {
        MoveDirection::Up => index.checked_sub(1)?,
        MoveDirection::Down => index.checked_add(1).filter(|&next| next < entries.len())?,
    };
    entries.swap(index, destination);
    Some(destination)
}

/// Share the folder import extensions with the native file picker.
pub fn file_dialog_filter() -> Vec<u16> {
    let patterns = MEDIA_EXTENSIONS
        .iter()
        .map(|extension| format!("*.{extension}"))
        .chain(std::iter::once("*.rlwp".to_string()))
        .collect::<Vec<_>>()
        .join(";");
    format!("Video, image, trusted HTML and project files\0{patterns}\0All files\0*.*\0\0")
        .encode_utf16()
        .collect()
}

/// Put the filename first while keeping the folder available to disambiguate it.
pub fn display_label(path: &Path) -> OsString {
    let Some(name) = path.file_name() else {
        return path.as_os_str().to_os_string();
    };
    let mut label = name.to_os_string();
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        label.push("  —  ");
        label.push(parent.as_os_str());
    }
    label
}

pub fn is_supported_media(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|extension| {
            MEDIA_EXTENSIONS
                .iter()
                .any(|candidate| extension.eq_ignore_ascii_case(candidate))
        })
}

/// Discover direct files, optionally descending into ordinary subdirectories.
/// Links and Windows reparse points are skipped during descent.
pub fn scan(folder: &Path, recursive: bool, cancelled: &AtomicBool) -> io::Result<Vec<PathBuf>> {
    scan_bounded(folder, recursive, MAX_ENTRIES, || {
        cancelled.load(Ordering::Relaxed)
    })
}

fn is_link_or_reparse(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn scan_bounded(
    folder: &Path,
    recursive: bool,
    limit: usize,
    cancelled: impl Fn() -> bool,
) -> io::Result<Vec<PathBuf>> {
    if !folder.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "folder path must be absolute",
        ));
    }
    let mut folders = vec![folder.to_path_buf()];
    let mut paths = Vec::new();
    let mut entries_seen = 0usize;
    while let Some(current) = folders.pop() {
        if cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "folder scan canceled",
            ));
        }
        let mut entries = fs::read_dir(current)?;
        loop {
            if cancelled() {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "folder scan canceled",
                ));
            }
            let Some(entry) = entries.next() else { break };
            if entries_seen >= limit {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("folder scan contains more than {limit} entries"),
                ));
            }
            entries_seen += 1;
            let entry = entry?;
            let metadata = fs::symlink_metadata(entry.path())?;
            if is_link_or_reparse(&metadata) {
                continue;
            }
            if metadata.is_file()
                && (is_supported_media(&entry.path()) || crate::project::is_project(&entry.path()))
            {
                paths.push(entry.path());
            } else if recursive && metadata.is_dir() {
                folders.push(entry.path());
            }
        }
    }
    if cancelled() {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "folder scan canceled",
        ));
    }
    paths.sort_unstable();
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn moving_entries_preserves_the_list_at_its_boundaries() {
        let mut entries = ["one", "two", "three"];
        assert_eq!(move_entry(&mut entries, 1, MoveDirection::Up), Some(0));
        assert_eq!(entries, ["two", "one", "three"]);
        assert_eq!(move_entry(&mut entries, 0, MoveDirection::Up), None);
        assert_eq!(move_entry(&mut entries, 0, MoveDirection::Down), Some(1));
        assert_eq!(entries, ["one", "two", "three"]);
        assert_eq!(move_entry(&mut entries, 2, MoveDirection::Down), None);
        assert_eq!(
            move_entry(&mut entries, usize::MAX, MoveDirection::Up),
            None
        );
        assert_eq!(entries, ["one", "two", "three"]);
    }

    #[test]
    fn file_picker_includes_all_folder_import_formats() {
        let filter = String::from_utf16(&file_dialog_filter()).unwrap();
        let parts: Vec<_> = filter.split('\0').collect();
        assert_eq!(parts[0], "Video, image, trusted HTML and project files");
        assert!(parts[1].split(';').any(|pattern| pattern == "*.rlwp"));
        for extension in MEDIA_EXTENSIONS {
            assert!(parts[1]
                .split(';')
                .any(|pattern| pattern == format!("*.{extension}")));
        }
        assert_eq!(&parts[2..], &["All files", "*.*", "", ""]);
    }

    #[test]
    fn labels_lead_with_filename_and_distinguish_folders() {
        let first = Path::new(r"C:\Wallpapers\City\night.mp4");
        let second = Path::new(r"D:\Videos\night.mp4");
        assert_eq!(
            display_label(first),
            OsString::from(r"night.mp4  —  C:\Wallpapers\City")
        );
        assert_eq!(
            display_label(second),
            OsString::from(r"night.mp4  —  D:\Videos")
        );
        assert_ne!(display_label(first), display_label(second));
        assert_eq!(
            display_label(Path::new(r"C:\Фото\дождь.gif")),
            OsString::from(r"дождь.gif  —  C:\Фото")
        );
        assert_eq!(display_label(Path::new(r"C:\")), OsString::from(r"C:\"));
    }

    #[cfg(windows)]
    #[test]
    fn labels_preserve_non_unicode_windows_names() {
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        let name =
            OsString::from_wide(&[0xd800, b'.' as u16, b'g' as u16, b'i' as u16, b'f' as u16]);
        let path = Path::new(r"C:\Wallpapers").join(&name);
        let label: Vec<u16> = display_label(&path).encode_wide().collect();
        let mut expected: Vec<u16> = name.encode_wide().collect();
        expected.extend("  —  C:\\Wallpapers".encode_utf16());
        assert_eq!(label, expected);
    }

    #[test]
    fn folder_scan_discovers_project_descriptors() {
        let folder = std::env::temp_dir().join(format!(
            "wallpaper-project-import-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&folder).unwrap();
        let project = folder.join("scene.RLWP");
        fs::write(&project, b"{}").unwrap();
        assert_eq!(
            scan(&folder, false, &AtomicBool::new(false)).unwrap(),
            vec![project]
        );
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn cancellation_discards_partial_results() {
        use std::cell::Cell;
        let folder = std::env::temp_dir().join(format!(
            "wallpaper-cancel-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&folder).unwrap();
        for index in 0..10 {
            fs::write(folder.join(format!("{index}.gif")), []).unwrap();
        }
        let calls = Cell::new(0);
        let result = scan_bounded(&folder, false, MAX_ENTRIES, || {
            calls.set(calls.get() + 1);
            calls.get() >= 5
        });
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert!(calls.get() >= 5);
        assert_eq!(
            scan(&folder, false, &AtomicBool::new(true))
                .unwrap_err()
                .kind(),
            io::ErrorKind::Interrupted
        );
        fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn recursive_scan_skips_directory_junctions() {
        use std::{os::windows::process::CommandExt, process::Command};
        let base = std::env::temp_dir().join(format!(
            "wallpaper-junction-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let root = base.join("root");
        let external = base.join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&external).unwrap();
        fs::write(external.join("hidden.gif"), []).unwrap();
        fs::write(root.join("visible.gif"), []).unwrap();
        let junction = root.join("junction");
        let status = Command::new("cmd.exe")
            .args(["/C", "mklink", "/J"])
            .arg(&junction)
            .arg(&external)
            .creation_flags(0x08000000)
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(
            scan(&root, true, &AtomicBool::new(false)).unwrap(),
            vec![root.join("visible.gif")]
        );
        fs::remove_dir(&junction).unwrap();
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn scans_supported_direct_files_without_descending() {
        let folder = std::env::temp_dir().join(format!(
            "wallpaper-import-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&folder).unwrap();
        let nested = folder.join("nested");
        fs::create_dir(&nested).unwrap();
        let a = folder.join("a.GIF");
        let b = folder.join("b.mp4");
        let html = folder.join("scene.HTM");
        let ignored = folder.join("ignored.txt");
        let inside = nested.join("inside.gif");
        for path in [&a, &b, &html, &ignored, &inside] {
            fs::write(path, []).unwrap();
        }
        assert!(is_html(&html));
        assert!(!is_html(&b));
        assert_eq!(
            scan(&folder, false, &AtomicBool::new(false)).unwrap(),
            vec![a.clone(), b.clone(), html.clone()]
        );
        assert_eq!(
            scan_bounded(&folder, false, 4, || false)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            scan_bounded(&folder, false, 5, || false).unwrap(),
            vec![a.clone(), b.clone(), html.clone()]
        );
        assert_eq!(
            scan(&folder, true, &AtomicBool::new(false)).unwrap(),
            vec![a.clone(), b.clone(), inside.clone(), html.clone()]
        );
        assert!(scan_bounded(&folder, true, 5, || false).is_err());
        assert_eq!(scan_bounded(&folder, true, 6, || false).unwrap().len(), 4);
        assert!(scan(Path::new("relative-folder"), false, &AtomicBool::new(false)).is_err());
        for path in [&a, &b, &html, &ignored, &inside] {
            fs::remove_file(path).unwrap();
        }
        fs::remove_dir(nested).unwrap();
        fs::remove_dir(folder).unwrap();
    }
}
