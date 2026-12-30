//! Persistent, collision-checked WebView2 profiles for local wallpaper assignments.
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
};

const MAX_IDENTITY_BYTES: u64 = 256 * 1024;
const MAX_COLLISIONS: u32 = 128;

fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    })
}

fn allocate(root: &Path, identity: &[u8], hash: u64) -> io::Result<PathBuf> {
    fs::create_dir_all(root)?;
    for index in 0..MAX_COLLISIONS {
        let path = root.join(format!("{hash:016x}-{index}"));
        let marker = path.join("wallpaper-identity.json");
        match fs::create_dir(&path) {
            Ok(()) => {
                let mut file = match OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&marker)
                {
                    Ok(file) => file,
                    Err(error) => {
                        let _ = fs::remove_dir(&path);
                        return Err(error);
                    }
                };
                if let Err(error) = file.write_all(identity) {
                    drop(file);
                    let _ = fs::remove_file(&marker);
                    let _ = fs::remove_dir(&path);
                    return Err(error);
                }
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let metadata = fs::symlink_metadata(&path)?;
                if !metadata.file_type().is_dir() || metadata.file_type().is_symlink() {
                    continue;
                }
                let marker_metadata = match fs::symlink_metadata(&marker) {
                    Ok(value) if value.file_type().is_file() && !value.file_type().is_symlink() => {
                        value
                    }
                    _ => continue,
                };
                if marker_metadata.len() > MAX_IDENTITY_BYTES {
                    continue;
                }
                let mut stored = Vec::new();
                if let Ok(file) = fs::File::open(&marker) {
                    if file
                        .take(MAX_IDENTITY_BYTES + 1)
                        .read_to_end(&mut stored)
                        .is_ok()
                        && stored.len() as u64 <= MAX_IDENTITY_BYTES
                        && stored == identity
                    {
                        return Ok(path);
                    }
                }
            }
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "Could not allocate a unique web profile",
    ))
}

pub fn for_assignment(root: &Path, page: &Path, monitor: Option<&str>) -> io::Result<PathBuf> {
    for_purpose(root, page, monitor, false)
}

pub fn for_preview(root: &Path, page: &Path, monitor: Option<&str>) -> io::Result<PathBuf> {
    for_purpose(root, page, monitor, true)
}

fn for_purpose(
    root: &Path,
    page: &Path,
    monitor: Option<&str>,
    preview: bool,
) -> io::Result<PathBuf> {
    let page = fs::canonicalize(page)?;
    let path: Vec<u16> = page.as_os_str().encode_wide().collect();
    let target = monitor.map(str::to_ascii_uppercase);
    let identity = if preview {
        serde_json::json!({"version": 1, "page": path, "monitor": target, "preview": true})
    } else {
        // Keep the existing assignment identity unchanged for persistent data.
        serde_json::json!({"version": 1, "page": path, "monitor": target})
    };
    let identity = serde_json::to_vec(&identity).map_err(io::Error::other)?;
    if identity.len() as u64 > MAX_IDENTITY_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Web profile identity is too large",
        ));
    }
    allocate(root, &identity, fingerprint(&identity))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn profiles_are_stable_and_hash_collisions_are_not_shared() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "wallpaper-web-profiles-{}-{unique}",
            std::process::id()
        ));
        let page = root.join("scene.html");
        fs::create_dir_all(&root).unwrap();
        fs::write(&page, "test").unwrap();
        let profiles = root.join("profiles");
        let first = for_assignment(&profiles, &page, Some("display1")).unwrap();
        assert_eq!(
            first,
            for_assignment(&profiles, &page, Some("DISPLAY1")).unwrap()
        );
        assert_ne!(first, for_assignment(&profiles, &page, None).unwrap());
        let preview = for_preview(&profiles, &page, Some("display1")).unwrap();
        assert_ne!(first, preview);
        assert_eq!(
            preview,
            for_preview(&profiles, &page, Some("DISPLAY1")).unwrap()
        );
        let collision_a = allocate(&profiles, b"first", 42).unwrap();
        let collision_b = allocate(&profiles, b"second", 42).unwrap();
        assert_ne!(collision_a, collision_b);
        assert_eq!(collision_a, allocate(&profiles, b"first", 42).unwrap());
        fs::remove_dir_all(root).unwrap();
    }
}
