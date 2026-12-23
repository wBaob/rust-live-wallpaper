//! Local paths selected in the experimental control window.
use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::{
    MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
};
static COUNTER: AtomicU64 = AtomicU64::new(0);
const MAX_BYTES: u64 = 1024 * 1024;
#[derive(Debug, PartialEq, Eq)]
pub struct Settings {
    pub mpv: PathBuf,
    pub media: PathBuf,
    pub monitor: Option<String>,
}
pub fn location() -> io::Result<PathBuf> {
    let root = std::env::var_os("LOCALAPPDATA")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA is not set"))?;
    Ok(PathBuf::from(root)
        .join("RustLiveWallpaper")
        .join("settings.json"))
}
pub fn load(path: &Path) -> io::Result<Option<Settings>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut data = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut data)?;
    if data.len() as u64 > MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "settings file is too large",
        ));
    }
    let value: serde_json::Value =
        serde_json::from_slice(&data).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if value["version"] != 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported settings version",
        ));
    }
    let decode = |key: &str| -> io::Result<PathBuf> {
        let units: Vec<u16> = serde_json::from_value(value[key].clone())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        if units.contains(&0) || units.len() > 32767 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid path"));
        }
        Ok(PathBuf::from(OsString::from_wide(&units)))
    };
    let monitor = match &value["monitor"] {
        serde_json::Value::Null => None,
        serde_json::Value::String(name) if valid_monitor(name) => Some(name.clone()),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid monitor name",
            ))
        }
    };
    Ok(Some(Settings {
        mpv: decode("mpv")?,
        media: decode("media")?,
        monitor,
    }))
}
fn valid_monitor(name: &str) -> bool {
    !name.is_empty() && name.len() <= 128 && !name.contains('\0')
}
pub fn save(path: &Path, settings: &Settings) -> io::Result<()> {
    if settings
        .monitor
        .as_deref()
        .is_some_and(|name| !valid_monitor(name))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid monitor name",
        ));
    }
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "settings path has no parent")
    })?;
    let mpv: Vec<u16> = settings.mpv.as_os_str().encode_wide().collect();
    let media: Vec<u16> = settings.media.as_os_str().encode_wide().collect();
    if mpv.contains(&0) || media.contains(&0) || mpv.len() > 32767 || media.len() > 32767 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid path"));
    }
    let data = serde_json::to_vec(
        &serde_json::json!({"version":1, "mpv":mpv, "media":media, "monitor":settings.monitor}),
    )
    .map_err(io::Error::other)?;
    if data.len() as u64 > MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "settings too large",
        ));
    }
    fs::create_dir_all(parent)?;
    let mut temp_path = PathBuf::new();
    let mut temp_file = None;
    for _ in 0..16 {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".settings-{}-{n}.tmp", std::process::id()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => {
                temp_path = candidate;
                temp_file = Some(file);
                break;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    let mut file = temp_file.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::AlreadyExists,
            "cannot allocate temporary settings file",
        )
    })?;
    let result = (|| {
        file.write_all(&data)?;
        file.sync_all()?;
        drop(file);
        let from: Vec<u16> = temp_path.as_os_str().encode_wide().chain(Some(0)).collect();
        let to: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let ok = unsafe {
            MoveFileExW(
                from.as_ptr(),
                to.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_replace_and_reject_invalid_data() {
        let path = std::env::temp_dir().join(format!(
            "rust-wallpaper-test-{}-{}.json",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let a = Settings {
            mpv: PathBuf::from("C:\\媒体\\mpv.exe"),
            media: PathBuf::from("C:\\Обои\\夜.mp4"),
            monitor: None,
        };
        let b = Settings {
            mpv: a.mpv.clone(),
            media: PathBuf::from("D:\\other.mp4"),
            monitor: Some("DISPLAY2".into()),
        };
        assert!(load(&path).unwrap().is_none());
        save(&path, &a).unwrap();
        assert_eq!(load(&path).unwrap(), Some(a));
        save(&path, &b).unwrap();
        assert_eq!(load(&path).unwrap(), Some(b));
        let invalid = Settings {
            mpv: PathBuf::from(OsString::from_wide(&[65, 0, 66])),
            media: PathBuf::from("x"),
            monitor: None,
        };
        assert_eq!(
            save(&path, &invalid).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            load(&path).unwrap().unwrap().media,
            PathBuf::from("D:\\other.mp4")
        );
        fs::write(&path, br#"{"version":1,"mpv":[65],"media":[66]}"#).unwrap();
        assert_eq!(load(&path).unwrap().unwrap().monitor, None);
        fs::write(
            &path,
            br#"{"version":1,"mpv":[65],"media":[66],"monitor":42}"#,
        )
        .unwrap();
        assert_eq!(load(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        fs::write(&path, br#"{"version":99}"#).unwrap();
        assert_eq!(load(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        fs::write(&path, b"{broken").unwrap();
        assert_eq!(load(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        fs::write(&path, vec![b' '; (MAX_BYTES + 1) as usize]).unwrap();
        assert_eq!(load(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        fs::remove_file(path).unwrap();
    }
}
