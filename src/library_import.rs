//! Bounded, non-recursive discovery of media files in a chosen folder.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const MAX_ENTRIES: usize = 4096;

fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|extension| {
            [
                "mp4", "mkv", "webm", "mov", "avi", "m4v", "png", "jpg", "jpeg", "gif", "webp",
                "bmp",
            ]
            .iter()
            .any(|candidate| extension.eq_ignore_ascii_case(candidate))
        })
}

pub fn scan(folder: &Path) -> io::Result<Vec<PathBuf>> {
    scan_bounded(folder, MAX_ENTRIES)
}

fn scan_bounded(folder: &Path, limit: usize) -> io::Result<Vec<PathBuf>> {
    if !folder.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "folder path must be absolute",
        ));
    }
    let mut paths = Vec::new();
    for (index, entry) in fs::read_dir(folder)?.enumerate() {
        if index >= limit {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("folder contains more than {limit} entries"),
            ));
        }
        let entry = entry?;
        if entry.file_type()?.is_file() && supported(&entry.path()) {
            paths.push(entry.path());
        }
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
        let ignored = folder.join("ignored.txt");
        let inside = nested.join("inside.gif");
        for path in [&a, &b, &ignored, &inside] {
            fs::write(path, []).unwrap();
        }
        assert_eq!(scan(&folder).unwrap(), vec![a.clone(), b.clone()]);
        assert_eq!(
            scan_bounded(&folder, 3).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            scan_bounded(&folder, 4).unwrap(),
            vec![a.clone(), b.clone()]
        );
        assert!(scan(Path::new("relative-folder")).is_err());
        for path in [&a, &b, &ignored, &inside] {
            fs::remove_file(path).unwrap();
        }
        fs::remove_dir(nested).unwrap();
        fs::remove_dir(folder).unwrap();
    }
}
