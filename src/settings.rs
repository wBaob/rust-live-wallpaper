//! Local paths selected in the experimental control window.
use crate::fit::Fit;
use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::Globalization::{CompareStringOrdinal, CSTR_EQUAL};
use windows_sys::Win32::Storage::FileSystem::{
    MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
};
static COUNTER: AtomicU64 = AtomicU64::new(0);
const MAX_BYTES: u64 = 1024 * 1024;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assignment {
    pub monitor: Option<String>,
    pub media: PathBuf,
    pub fit: Fit,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RotationPreference {
    pub monitor: Option<String>,
    pub seconds: u64,
    pub shuffle: bool,
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub mpv: PathBuf,
    pub media: PathBuf,
    pub monitor: Option<String>,
    pub assignments: Vec<Assignment>,
    pub library: Vec<PathBuf>,
    pub pause_on_battery: bool,
    pub pause_on_maximized: bool,
    pub fast_rendering: bool,
    pub audio_volume: u8,
    pub restore_on_launch: bool,
    pub rotation_on_launch: Option<RotationPreference>,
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
    if value["version"] != 1
        && value["version"] != 2
        && value["version"] != 3
        && value["version"] != 4
        && value["version"] != 5
    {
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
    let mpv = decode("mpv")?;
    let media = decode("media")?;
    let mut assignments = Vec::new();
    if value["version"] == 1 {
        if !media.as_os_str().is_empty() {
            assignments.push(Assignment {
                monitor: monitor.clone(),
                media: media.clone(),
                fit: Fit::default(),
            });
        }
    } else {
        let items = value["assignments"]
            .as_array()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing assignments"))?;
        if items.len() > 64 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "too many assignments",
            ));
        }
        for item in items {
            let target = match &item["monitor"] {
                serde_json::Value::Null => None,
                serde_json::Value::String(name) if valid_monitor(name) => Some(name.clone()),
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid assignment monitor",
                    ))
                }
            };
            let units: Vec<u16> = serde_json::from_value(item["media"].clone())
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            if units.is_empty() || units.len() > 32767 || units.contains(&0) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid assignment path",
                ));
            }
            if assignments
                .iter()
                .any(|a: &Assignment| overlaps(&a.monitor, &target))
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "overlapping assignments",
                ));
            }
            let fit = match item.get("fit") {
                None => Fit::default(),
                Some(serde_json::Value::String(value)) => Fit::parse(value).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "invalid fit mode")
                })?,
                Some(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid fit mode",
                    ))
                }
            };
            assignments.push(Assignment {
                monitor: target,
                media: PathBuf::from(OsString::from_wide(&units)),
                fit,
            });
        }
    }
    let mut library: Vec<PathBuf> = Vec::new();
    if (value["version"] == 3 || value["version"] == 4 || value["version"] == 5)
        && value.get("library").is_none()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "missing library",
        ));
    }
    if let Some(raw) = value.get("library") {
        let items = raw
            .as_array()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid library"))?;
        if items.len() > 256 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "library is too large",
            ));
        }
        for item in items {
            let units: Vec<u16> = serde_json::from_value(item.clone())
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            let entry = PathBuf::from(OsString::from_wide(&units));
            if !valid_library_entry(&entry)
                || library
                    .iter()
                    .any(|old| same_legacy_library_entry(old, &entry))
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid library entry",
                ));
            }
            library.push(entry);
        }
    }
    let pause_on_battery = match value.get("pause_on_battery") {
        None => false,
        Some(serde_json::Value::Bool(value)) => *value,
        Some(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid battery setting",
            ))
        }
    };
    let pause_on_maximized = match value.get("pause_on_maximized") {
        None => false,
        Some(serde_json::Value::Bool(value)) => *value,
        Some(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid maximized setting",
            ))
        }
    };
    let fast_rendering = match value.get("fast_rendering") {
        None => false,
        Some(serde_json::Value::Bool(value)) => *value,
        Some(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid rendering setting",
            ))
        }
    };
    let audio_volume = match value.get("audio_volume") {
        None => 0,
        Some(value) => value
            .as_u64()
            .filter(|level| *level <= 100)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid audio volume"))?
            as u8,
    };
    let restore_on_launch = match value.get("restore_on_launch") {
        None => false,
        Some(serde_json::Value::Bool(value)) => *value,
        Some(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid restore setting",
            ))
        }
    };
    let rotation_on_launch = match value.get("rotation_on_launch") {
        None if value["version"] != 5 => None,
        Some(serde_json::Value::Null) => None,
        Some(raw) if raw.is_object() => {
            let monitor = match raw.get("monitor") {
                Some(serde_json::Value::Null) => None,
                Some(serde_json::Value::String(name)) if valid_monitor(name) => Some(name.clone()),
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid rotation monitor",
                    ))
                }
            };
            let seconds = raw
                .get("seconds")
                .and_then(serde_json::Value::as_u64)
                .filter(|seconds| (5..=86400).contains(seconds))
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "invalid rotation interval")
                })?;
            let shuffle = raw
                .get("shuffle")
                .and_then(serde_json::Value::as_bool)
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "invalid rotation order")
                })?;
            Some(RotationPreference {
                monitor,
                seconds,
                shuffle,
            })
        }
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid rotation setting",
            ))
        }
    };
    Ok(Some(Settings {
        mpv,
        media,
        monitor,
        assignments,
        library,
        pause_on_battery,
        pause_on_maximized,
        fast_rendering,
        audio_volume,
        restore_on_launch,
        rotation_on_launch,
    }))
}
fn valid_library_entry(path: &Path) -> bool {
    let units: Vec<u16> = path.as_os_str().encode_wide().collect();
    path.is_absolute() && !units.is_empty() && units.len() <= 32767 && !units.contains(&0)
}
// Older versions allowed paths whose non-ASCII letters differ only in case.
// Retain their validation rule when reading and writing existing settings.
fn same_legacy_library_entry(a: &Path, b: &Path) -> bool {
    fn fold(c: u16) -> u16 {
        if (b'A' as u16..=b'Z' as u16).contains(&c) {
            c + 32
        } else {
            c
        }
    }
    a.as_os_str()
        .encode_wide()
        .map(fold)
        .eq(b.as_os_str().encode_wide().map(fold))
}
pub fn same_library_entry(a: &Path, b: &Path) -> bool {
    let a: Vec<u16> = a.as_os_str().encode_wide().collect();
    let b: Vec<u16> = b.as_os_str().encode_wide().collect();
    let (Ok(a_len), Ok(b_len)) = (i32::try_from(a.len()), i32::try_from(b.len())) else {
        return a == b;
    };
    if a.is_empty() || b.is_empty() {
        return a == b;
    }
    // Explicit lengths preserve Windows paths containing unpaired UTF-16 surrogates.
    let result = unsafe { CompareStringOrdinal(a.as_ptr(), a_len, b.as_ptr(), b_len, 1) };
    result == CSTR_EQUAL || (result == 0 && a == b)
}
pub fn add_to_library(library: &mut Vec<PathBuf>, path: PathBuf) -> io::Result<bool> {
    if !valid_library_entry(&path) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid library path",
        ));
    }
    if library.iter().any(|old| same_library_entry(old, &path)) {
        return Ok(false);
    }
    if library.len() >= 256 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "library is full",
        ));
    }
    library.push(path);
    Ok(true)
}
/// Find the next different available library entry, wrapping once.
pub fn next_library_index(
    library: &[PathBuf],
    current: Option<&Path>,
    mut available: impl FnMut(&Path) -> bool,
) -> Option<usize> {
    if library.is_empty() {
        return None;
    }
    let start = current
        .and_then(|path| {
            library
                .iter()
                .position(|entry| same_library_entry(entry, path))
        })
        .map_or(0, |index| (index + 1) % library.len());
    (0..library.len())
        .map(|offset| (start + offset) % library.len())
        .find(|&index| {
            current.is_none_or(|path| !same_library_entry(&library[index], path))
                && available(&library[index])
        })
}
/// Find the previous different available library entry, wrapping once.
pub fn previous_library_index(
    library: &[PathBuf],
    current: Option<&Path>,
    mut available: impl FnMut(&Path) -> bool,
) -> Option<usize> {
    if library.is_empty() {
        return None;
    }
    let start = current
        .and_then(|path| {
            library
                .iter()
                .position(|entry| same_library_entry(entry, path))
        })
        .map_or(library.len() - 1, |index| {
            if index == 0 {
                library.len() - 1
            } else {
                index - 1
            }
        });
    (0..library.len())
        .map(|offset| {
            if offset <= start {
                start - offset
            } else {
                library.len() - (offset - start)
            }
        })
        .find(|&index| {
            current.is_none_or(|path| !same_library_entry(&library[index], path))
                && available(&library[index])
        })
}
fn valid_monitor(name: &str) -> bool {
    !name.is_empty() && name.len() <= 128 && !name.contains('\0')
}
pub fn same_target(a: &Option<String>, b: &Option<String>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        _ => false,
    }
}
fn overlaps(a: &Option<String>, b: &Option<String>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        _ => true,
    }
}
pub fn update_assignment(
    assignments: &mut Vec<Assignment>,
    monitor: Option<String>,
    media: PathBuf,
    fit: Fit,
) -> io::Result<()> {
    let units: Vec<u16> = media.as_os_str().encode_wide().collect();
    if units.is_empty()
        || units.len() > 32767
        || units.contains(&0)
        || monitor.as_deref().is_some_and(|m| !valid_monitor(m))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid assignment",
        ));
    }
    if assignments
        .iter()
        .filter(|a| !overlaps(&a.monitor, &monitor))
        .count()
        >= 64
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "too many assignments",
        ));
    }
    assignments.retain(|a| !overlaps(&a.monitor, &monitor));
    assignments.push(Assignment {
        monitor,
        media,
        fit,
    });
    Ok(())
}
#[derive(Debug)]
pub enum PreferenceError {
    Read(io::Error),
    Save(io::Error),
}
impl std::fmt::Display for PreferenceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read(error) | Self::Save(error) => write!(f, "{error}"),
        }
    }
}
/// Refuse to replace settings that are no longer readable by this version.
pub fn save_if_readable(path: &Path, settings: &Settings) -> Result<(), PreferenceError> {
    load(path).map_err(PreferenceError::Read)?;
    save(path, settings).map_err(PreferenceError::Save)
}
pub fn set_restore_on_launch(path: &Path, enabled: bool) -> Result<(), PreferenceError> {
    let mut settings = load(path)
        .map_err(PreferenceError::Read)?
        .unwrap_or_default();
    settings.restore_on_launch = enabled;
    save(path, &settings).map_err(PreferenceError::Save)
}
pub fn set_fast_rendering(path: &Path, enabled: bool) -> Result<(), PreferenceError> {
    let mut settings = load(path)
        .map_err(PreferenceError::Read)?
        .unwrap_or_default();
    settings.fast_rendering = enabled;
    save(path, &settings).map_err(PreferenceError::Save)
}
pub fn set_audio_volume(path: &Path, volume: u8) -> Result<(), PreferenceError> {
    let mut settings = load(path)
        .map_err(PreferenceError::Read)?
        .unwrap_or_default();
    settings.audio_volume = volume;
    save(path, &settings).map_err(PreferenceError::Save)
}
pub fn set_rotation_on_launch(
    path: &Path,
    preference: Option<RotationPreference>,
) -> Result<(), PreferenceError> {
    let mut settings = load(path)
        .map_err(PreferenceError::Read)?
        .unwrap_or_default();
    settings.rotation_on_launch = preference;
    save(path, &settings).map_err(PreferenceError::Save)
}
#[derive(Clone, Copy, Debug)]
pub enum PausePreference {
    Battery,
    Maximized,
}
pub fn set_pause_preference(
    path: &Path,
    preference: PausePreference,
    enabled: bool,
) -> Result<(), PreferenceError> {
    let mut settings = load(path)
        .map_err(PreferenceError::Read)?
        .unwrap_or_default();
    match preference {
        PausePreference::Battery => settings.pause_on_battery = enabled,
        PausePreference::Maximized => settings.pause_on_maximized = enabled,
    }
    save(path, &settings).map_err(PreferenceError::Save)
}
pub fn set_library(path: &Path, library: Vec<PathBuf>) -> Result<(), PreferenceError> {
    let mut settings = load(path)
        .map_err(PreferenceError::Read)?
        .unwrap_or_default();
    settings.library = library;
    save(path, &settings).map_err(PreferenceError::Save)
}

/// Remove a saved assignment and its dependent auto-change preference.
pub fn forget_assignment(path: &Path, monitor: &Option<String>) -> Result<bool, PreferenceError> {
    let Some(mut settings) = load(path).map_err(PreferenceError::Read)? else {
        return Ok(false);
    };
    let before = settings.assignments.len();
    settings
        .assignments
        .retain(|item| !same_target(&item.monitor, monitor));
    let rotation_matches = settings
        .rotation_on_launch
        .as_ref()
        .is_some_and(|rotation| same_target(&rotation.monitor, monitor));
    if rotation_matches {
        settings.rotation_on_launch = None;
    }
    if before == settings.assignments.len() && !rotation_matches {
        return Ok(false);
    }
    save(path, &settings).map_err(PreferenceError::Save)?;
    Ok(true)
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
    if settings.assignments.len() > 64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "too many assignments",
        ));
    }
    let mut checked = Vec::new();
    for assignment in &settings.assignments {
        if checked
            .iter()
            .any(|a: &Assignment| overlaps(&a.monitor, &assignment.monitor))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "overlapping assignments",
            ));
        }
        update_assignment(
            &mut checked,
            assignment.monitor.clone(),
            assignment.media.clone(),
            assignment.fit,
        )?;
    }
    let mut library: Vec<PathBuf> = Vec::new();
    if settings.library.len() > 256 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "library is full",
        ));
    }
    for entry in &settings.library {
        if !valid_library_entry(entry) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid library path",
            ));
        }
        if library
            .iter()
            .any(|old| same_legacy_library_entry(old, entry))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "duplicate library entry",
            ));
        }
        library.push(entry.clone());
    }
    let library: Vec<Vec<u16>> = library
        .iter()
        .map(|entry| entry.as_os_str().encode_wide().collect())
        .collect();
    let items: Vec<_> = checked.iter().map(|a| serde_json::json!({"monitor": a.monitor, "media": a.media.as_os_str().encode_wide().collect::<Vec<u16>>(), "fit": a.fit.name() })).collect();
    if settings.audio_volume > 100 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid audio volume",
        ));
    }
    let rotation = match &settings.rotation_on_launch {
        Some(value)
            if (5..=86400).contains(&value.seconds)
                && value.monitor.as_deref().is_none_or(valid_monitor) =>
        {
            serde_json::json!({"monitor": value.monitor, "seconds": value.seconds, "shuffle": value.shuffle})
        }
        Some(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid rotation setting",
            ))
        }
        None => serde_json::Value::Null,
    };
    let data = serde_json::to_vec(&serde_json::json!({"version":5, "mpv":mpv, "media":media, "monitor":settings.monitor, "assignments":items, "library":library, "pause_on_battery":settings.pause_on_battery, "pause_on_maximized":settings.pause_on_maximized, "fast_rendering":settings.fast_rendering, "audio_volume":settings.audio_volume, "restore_on_launch":settings.restore_on_launch, "rotation_on_launch":rotation})).map_err(io::Error::other)?;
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
    fn forgetting_one_assignment_preserves_other_settings_and_refuses_corruption() {
        let path = std::env::temp_dir().join(format!(
            "rust-wallpaper-forget-{}-{}.json",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let first = Some("DISPLAY1".to_string());
        let second = Some("DISPLAY2".to_string());
        assert!(!forget_assignment(&path, &first).unwrap());
        let settings = Settings {
            assignments: vec![
                Assignment {
                    monitor: first.clone(),
                    media: PathBuf::from(r"C:\one.gif"),
                    fit: Fit::Fill,
                },
                Assignment {
                    monitor: second.clone(),
                    media: PathBuf::from(r"C:\two.gif"),
                    fit: Fit::Contain,
                },
            ],
            library: vec![PathBuf::from(r"C:\library.gif")],
            rotation_on_launch: Some(RotationPreference {
                monitor: first.clone(),
                seconds: 60,
                shuffle: true,
            }),
            restore_on_launch: true,
            audio_volume: 42,
            ..Settings::default()
        };
        save(&path, &settings).unwrap();
        assert!(forget_assignment(&path, &second).unwrap());
        let other = load(&path).unwrap().unwrap();
        assert_eq!(other.assignments, vec![settings.assignments[0].clone()]);
        assert_eq!(other.rotation_on_launch, settings.rotation_on_launch);
        save(&path, &settings).unwrap();
        assert!(forget_assignment(&path, &Some("display1".into())).unwrap());
        let result = load(&path).unwrap().unwrap();
        assert_eq!(result.assignments, vec![settings.assignments[1].clone()]);
        assert_eq!(result.library, settings.library);
        assert_eq!(result.audio_volume, 42);
        assert!(result.restore_on_launch);
        assert!(result.rotation_on_launch.is_none());
        assert!(!forget_assignment(&path, &first).unwrap());
        assert!(!forget_assignment(&path, &None).unwrap());
        {
            use std::os::windows::fs::OpenOptionsExt;
            let locked = OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(&path)
                .unwrap();
            assert!(matches!(
                forget_assignment(&path, &second),
                Err(PreferenceError::Save(_))
            ));
            drop(locked);
            assert_eq!(load(&path).unwrap(), Some(result));
        }
        fs::write(&path, b"{broken").unwrap();
        assert!(matches!(
            forget_assignment(&path, &second),
            Err(PreferenceError::Read(_))
        ));
        assert_eq!(fs::read(&path).unwrap(), b"{broken");
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn checked_save_preserves_unreadable_and_newer_settings() {
        let path = std::env::temp_dir().join(format!(
            "rust-wallpaper-checked-save-{}-{}.json",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let updated = Settings {
            restore_on_launch: true,
            ..Settings::default()
        };
        save_if_readable(&path, &updated).unwrap();
        assert_eq!(load(&path).unwrap(), Some(updated));
        for original in [br#"{broken"#.as_slice(), br#"{"version":99}"#.as_slice()] {
            fs::write(&path, original).unwrap();
            assert!(matches!(
                save_if_readable(&path, &Settings::default()),
                Err(PreferenceError::Read(_))
            ));
            assert_eq!(fs::read(&path).unwrap(), original);
        }
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn library_matches_unicode_case_and_preserves_old_entries() {
        let upper = PathBuf::from(r"C:\Обои\ДОЖДЬ.gif");
        let lower = PathBuf::from(r"c:\обои\дождь.GIF");
        let other = PathBuf::from(r"C:\Обои\снег.gif");
        assert!(same_library_entry(&upper, &lower));
        assert!(!same_library_entry(&upper, &other));
        let unusual = PathBuf::from(OsString::from_wide(&[
            b'C' as u16,
            b':' as u16,
            b'\\' as u16,
            0xd800,
        ]));
        assert!(same_library_entry(&unusual, &unusual));
        let mut library = vec![upper.clone(), other.clone()];
        assert!(!add_to_library(&mut library, lower.clone()).unwrap());
        assert_eq!(
            next_library_index(&library, Some(&lower), |_| true),
            Some(1)
        );

        // Existing files may have been saved with both spellings by older builds.
        // Loading and changing another preference must preserve both paths.
        let path = std::env::temp_dir().join(format!(
            "rust-wallpaper-unicode-library-{}-{}.json",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let saved = Settings {
            library: vec![upper, lower],
            ..Settings::default()
        };
        save(&path, &saved).unwrap();
        assert_eq!(load(&path).unwrap().unwrap().library, saved.library);
        set_restore_on_launch(&path, true).unwrap();
        let reloaded = load(&path).unwrap().unwrap();
        assert!(reloaded.restore_on_launch);
        assert_eq!(reloaded.library, saved.library);
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn next_library_entry_wraps_skips_missing_and_does_not_restart_the_current_file() {
        let library = [
            PathBuf::from(r"C:\one.gif"),
            PathBuf::from(r"C:\missing.gif"),
            PathBuf::from(r"C:\two.gif"),
        ];
        let available = |path: &Path| !path.ends_with("missing.gif");
        assert_eq!(next_library_index(&library, None, available), Some(0));
        assert_eq!(
            next_library_index(&library, Some(Path::new(r"c:\ONE.gif")), available),
            Some(2)
        );
        assert_eq!(
            next_library_index(&library, Some(&library[2]), available),
            Some(0)
        );
        assert_eq!(
            next_library_index(&library[..1], Some(&library[0]), available),
            None
        );
        assert_eq!(next_library_index(&[], None, available), None);
        assert_eq!(next_library_index(&library, None, |_| false), None);
    }
    #[test]
    fn previous_library_entry_wraps_skips_missing_and_keeps_current_out() {
        let library = [r"C:\one.gif", r"C:\missing.gif", r"C:\two.gif"].map(PathBuf::from);
        let available = |path: &Path| !path.ends_with("missing.gif");
        assert_eq!(previous_library_index(&library, None, available), Some(2));
        assert_eq!(
            previous_library_index(&library, Some(Path::new(r"C:\unknown.gif")), available),
            Some(2)
        );
        assert_eq!(
            previous_library_index(&library, Some(Path::new(r"c:\TWO.gif")), available),
            Some(0)
        );
        assert_eq!(
            previous_library_index(&library, Some(&library[0]), available),
            Some(2)
        );
        assert_eq!(
            previous_library_index(&library[..1], Some(&library[0]), available),
            None
        );
        assert_eq!(previous_library_index(&library, None, |_| false), None);
        assert_eq!(previous_library_index(&[], None, available), None);
    }
    #[test]
    fn library_updates_preserve_settings_and_refuse_invalid_or_corrupt_data() {
        let path = std::env::temp_dir().join(format!(
            "rust-wallpaper-library-{}-{}.json",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let mut saved = Settings {
            mpv: PathBuf::from(r"C:\mpv.exe"),
            restore_on_launch: true,
            ..Settings::default()
        };
        update_assignment(
            &mut saved.assignments,
            None,
            PathBuf::from(r"C:\wallpaper.mp4"),
            Fit::Fill,
        )
        .unwrap();
        save(&path, &saved).unwrap();
        let mut library = Vec::new();
        assert!(add_to_library(&mut library, PathBuf::from(r"C:\Wallpapers\one.mp4")).unwrap());
        assert!(!add_to_library(&mut library, PathBuf::from(r"c:\wallpapers\ONE.mp4")).unwrap());
        assert!(add_to_library(&mut library, PathBuf::from(r"C:\Wallpapers\夜.png")).unwrap());
        assert!(add_to_library(&mut library, PathBuf::from("relative.mp4")).is_err());
        set_library(&path, library.clone()).unwrap();
        saved.library = library.clone();
        assert_eq!(load(&path).unwrap(), Some(saved));
        set_restore_on_launch(&path, false).unwrap();
        assert_eq!(load(&path).unwrap().unwrap().library, library);
        library.remove(0);
        set_library(&path, library.clone()).unwrap();
        assert_eq!(load(&path).unwrap().unwrap().library, library);
        let before = fs::read(&path).unwrap();
        library.push(library[0].clone());
        assert!(matches!(
            set_library(&path, library),
            Err(PreferenceError::Save(_))
        ));
        assert_eq!(fs::read(&path).unwrap(), before);
        fs::write(
            &path,
            br#"{"version":3,"mpv":[],"media":[],"assignments":[]}"#,
        )
        .unwrap();
        assert_eq!(load(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        fs::write(
            &path,
            br#"{"version":2,"mpv":[],"media":[],"assignments":[]}"#,
        )
        .unwrap();
        assert!(load(&path).unwrap().unwrap().library.is_empty());
        fs::write(
            &path,
            br#"{"version":3,"mpv":[],"media":[],"assignments":[],"library":[]}"#,
        )
        .unwrap();
        assert!(!load(&path).unwrap().unwrap().pause_on_maximized);
        fs::write(
            &path,
            br#"{"version":4,"mpv":[],"media":[],"assignments":[],"library":[],"pause_on_maximized":null}"#,
        )
        .unwrap();
        assert_eq!(load(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        fs::write(
            &path,
            br#"{"version":4,"mpv":[],"media":[],"assignments":[],"library":[],"fast_rendering":null}"#,
        )
        .unwrap();
        assert_eq!(load(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        fs::write(
            &path,
            br#"{"version":4,"mpv":[],"media":[],"assignments":[],"library":[],"audio_volume":101}"#,
        )
        .unwrap();
        assert_eq!(load(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        fs::write(&path, b"{broken").unwrap();
        assert!(matches!(
            set_library(&path, Vec::new()),
            Err(PreferenceError::Read(_))
        ));
        assert_eq!(fs::read(&path).unwrap(), b"{broken");
        fs::remove_file(&path).unwrap();
    }
    #[test]
    fn library_limit_is_checked_without_removing_existing_entries() {
        let mut entries = Vec::new();
        for n in 0..256 {
            assert!(add_to_library(
                &mut entries,
                PathBuf::from(format!(r"C:\wallpapers\{n}.mp4"))
            )
            .unwrap());
        }
        assert!(add_to_library(&mut entries, PathBuf::from(r"C:\wallpapers\extra.mp4")).is_err());
        assert_eq!(entries.len(), 256);
    }
    #[test]
    fn restore_preference_preserves_assignments_and_rejects_corrupt_files() {
        let path = std::env::temp_dir().join(format!(
            "rust-wallpaper-preference-{}-{}.json",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        set_restore_on_launch(&path, true).unwrap();
        let mut saved = load(&path).unwrap().unwrap();
        assert!(saved.restore_on_launch);
        saved.mpv = PathBuf::from("mpv.exe");
        saved.media = PathBuf::from("clip.mp4");
        update_assignment(
            &mut saved.assignments,
            Some("DISPLAY1".into()),
            saved.media.clone(),
            Fit::Fill,
        )
        .unwrap();
        save(&path, &saved).unwrap();
        set_restore_on_launch(&path, false).unwrap();
        saved.restore_on_launch = false;
        assert_eq!(load(&path).unwrap(), Some(saved));
        fs::write(&path, b"{broken").unwrap();
        assert!(matches!(
            set_restore_on_launch(&path, true),
            Err(PreferenceError::Read(_))
        ));
        assert_eq!(fs::read(&path).unwrap(), b"{broken");
        fs::write(
            &path,
            br#"{"version":2,"mpv":[],"media":[],"assignments":[],"restore_on_launch":null}"#,
        )
        .unwrap();
        assert_eq!(load(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        fs::remove_file(&path).unwrap();
        let blocked_parent = path.with_extension("file");
        fs::write(&blocked_parent, b"sentinel").unwrap();
        assert!(matches!(
            set_restore_on_launch(&blocked_parent.join("settings.json"), true),
            Err(PreferenceError::Save(_))
        ));
        assert_eq!(fs::read(&blocked_parent).unwrap(), b"sentinel");
        fs::remove_file(blocked_parent).unwrap();
    }
    #[test]
    fn fast_rendering_preference_preserves_settings_and_rejects_corrupt_files() {
        let path = std::env::temp_dir().join(format!(
            "rust-wallpaper-fast-preference-{}-{}.json",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        set_fast_rendering(&path, true).unwrap();
        assert!(load(&path).unwrap().unwrap().fast_rendering);
        let mut original = Settings {
            mpv: PathBuf::from(r"C:\apps\mpv.exe"),
            media: PathBuf::from(r"C:\wallpapers\scene.mp4"),
            library: vec![PathBuf::from(r"C:\wallpapers\scene.mp4")],
            restore_on_launch: true,
            audio_volume: 27,
            ..Settings::default()
        };
        update_assignment(
            &mut original.assignments,
            None,
            original.media.clone(),
            Fit::Fill,
        )
        .unwrap();
        save(&path, &original).unwrap();
        set_fast_rendering(&path, true).unwrap();
        original.fast_rendering = true;
        assert_eq!(load(&path).unwrap(), Some(original));
        set_fast_rendering(&path, false).unwrap();
        assert!(!load(&path).unwrap().unwrap().fast_rendering);
        fs::write(&path, b"{broken").unwrap();
        assert!(matches!(
            set_fast_rendering(&path, true),
            Err(PreferenceError::Read(_))
        ));
        assert_eq!(fs::read(&path).unwrap(), b"{broken");
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn rotation_preference_round_trips_and_rejects_invalid_or_corrupt_settings() {
        let path = std::env::temp_dir().join(format!(
            "rust-wallpaper-rotation-{}-{}.json",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let mut initial = Settings {
            restore_on_launch: true,
            library: vec![PathBuf::from(r"C:\Wallpapers\one.gif")],
            ..Settings::default()
        };
        save(&path, &initial).unwrap();
        let preference = RotationPreference {
            monitor: Some("DISPLAY1".into()),
            seconds: 5,
            shuffle: true,
        };
        set_rotation_on_launch(&path, Some(preference.clone())).unwrap();
        initial.rotation_on_launch = Some(preference);
        assert_eq!(load(&path).unwrap().as_ref(), Some(&initial));
        let bad = RotationPreference {
            monitor: None,
            seconds: 4,
            shuffle: false,
        };
        assert!(matches!(
            set_rotation_on_launch(&path, Some(bad)),
            Err(PreferenceError::Save(_))
        ));
        assert_eq!(load(&path).unwrap().as_ref(), Some(&initial));
        set_rotation_on_launch(&path, None).unwrap();
        assert!(load(&path).unwrap().unwrap().rotation_on_launch.is_none());
        fs::write(
            &path,
            br#"{"version":4,"mpv":[],"media":[],"assignments":[],"library":[]}"#,
        )
        .unwrap();
        assert!(load(&path).unwrap().unwrap().rotation_on_launch.is_none());
        for bad in [
            br#"{"version":5,"mpv":[],"media":[],"assignments":[],"library":[]}"#.as_slice(),
            br#"{"version":5,"mpv":[],"media":[],"assignments":[],"library":[],"rotation_on_launch":{"monitor":null,"seconds":4,"shuffle":false}}"#,
            br#"{"version":5,"mpv":[],"media":[],"assignments":[],"library":[],"rotation_on_launch":{"monitor":"","seconds":5,"shuffle":false}}"#,
            br#"{"version":5,"mpv":[],"media":[],"assignments":[],"library":[],"rotation_on_launch":{"monitor":null,"seconds":5,"shuffle":null}}"#,
        ] {
            fs::write(&path, bad).unwrap();
            assert!(matches!(set_rotation_on_launch(&path, None), Err(PreferenceError::Read(_))));
            assert_eq!(fs::read(&path).unwrap(), bad);
        }
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn audio_preference_preserves_other_settings_and_rejects_invalid_data() {
        let path = std::env::temp_dir().join(format!(
            "rust-wallpaper-volume-preference-{}-{}.json",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let mut original = Settings {
            mpv: PathBuf::from(r"C:\apps\mpv.exe"),
            library: vec![PathBuf::from(r"C:\wallpapers\scene.mp4")],
            fast_rendering: true,
            ..Settings::default()
        };
        save(&path, &original).unwrap();
        set_audio_volume(&path, 25).unwrap();
        original.audio_volume = 25;
        assert_eq!(load(&path).unwrap().as_ref(), Some(&original));
        assert!(matches!(
            set_audio_volume(&path, 101),
            Err(PreferenceError::Save(_))
        ));
        assert_eq!(load(&path).unwrap(), Some(original));
        fs::write(&path, b"{broken").unwrap();
        assert!(matches!(
            set_audio_volume(&path, 0),
            Err(PreferenceError::Read(_))
        ));
        assert_eq!(fs::read(&path).unwrap(), b"{broken");
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn pause_preferences_preserve_other_settings_and_reject_corrupt_files() {
        let path = std::env::temp_dir().join(format!(
            "rust-wallpaper-pause-preference-{}-{}.json",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let mut original = Settings {
            mpv: PathBuf::from(r"C:\apps\mpv.exe"),
            media: PathBuf::from(r"C:\wallpapers\scene.mp4"),
            library: vec![PathBuf::from(r"C:\wallpapers\scene.mp4")],
            fast_rendering: true,
            audio_volume: 27,
            restore_on_launch: true,
            ..Settings::default()
        };
        update_assignment(
            &mut original.assignments,
            None,
            original.media.clone(),
            Fit::Fill,
        )
        .unwrap();
        save(&path, &original).unwrap();
        set_pause_preference(&path, PausePreference::Battery, true).unwrap();
        original.pause_on_battery = true;
        assert_eq!(load(&path).unwrap(), Some(original));
        set_pause_preference(&path, PausePreference::Maximized, true).unwrap();
        let settings = load(&path).unwrap().unwrap();
        assert!(
            settings.pause_on_battery && settings.pause_on_maximized && settings.fast_rendering
        );
        set_pause_preference(&path, PausePreference::Battery, false).unwrap();
        let settings = load(&path).unwrap().unwrap();
        assert!(
            !settings.pause_on_battery && settings.pause_on_maximized && settings.fast_rendering
        );
        fs::write(&path, b"{broken").unwrap();
        assert!(matches!(
            set_pause_preference(&path, PausePreference::Maximized, false),
            Err(PreferenceError::Read(_))
        ));
        assert_eq!(fs::read(&path).unwrap(), b"{broken");
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn assignment_updates_keep_monitors_independent_and_desktop_exclusive() {
        let mut a = Vec::new();
        update_assignment(
            &mut a,
            Some("DISPLAY1".into()),
            PathBuf::from("a.mp4"),
            Fit::Contain,
        )
        .unwrap();
        update_assignment(
            &mut a,
            Some("DISPLAY2".into()),
            PathBuf::from("b.mp4"),
            Fit::Contain,
        )
        .unwrap();
        assert_eq!(a.len(), 2);
        update_assignment(
            &mut a,
            Some("display1".into()),
            PathBuf::from("c.mp4"),
            Fit::Contain,
        )
        .unwrap();
        assert_eq!(a.len(), 2);
        assert_eq!(a.last().unwrap().media, PathBuf::from("c.mp4"));
        update_assignment(&mut a, None, PathBuf::from("desktop.mp4"), Fit::Contain).unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].monitor, None);
        update_assignment(
            &mut a,
            Some("DISPLAY2".into()),
            PathBuf::from("other.mp4"),
            Fit::Contain,
        )
        .unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].monitor.as_deref(), Some("DISPLAY2"));
    }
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
            assignments: Vec::new(),
            library: Vec::new(),
            pause_on_battery: false,
            pause_on_maximized: false,
            fast_rendering: false,
            audio_volume: 0,
            restore_on_launch: false,
            rotation_on_launch: None,
        };
        let b = Settings {
            mpv: a.mpv.clone(),
            media: PathBuf::from("D:\\other.mp4"),
            monitor: Some("DISPLAY2".into()),
            pause_on_battery: true,
            pause_on_maximized: true,
            fast_rendering: true,
            audio_volume: 25,
            restore_on_launch: true,
            rotation_on_launch: Some(RotationPreference {
                monitor: Some("DISPLAY2".into()),
                seconds: 900,
                shuffle: true,
            }),
            library: vec![PathBuf::from("C:\\Wallpapers\\夜.mp4")],
            assignments: vec![
                Assignment {
                    monitor: Some("DISPLAY1".into()),
                    fit: Fit::Fill,
                    media: PathBuf::from("C:\\Обои\\夜.mp4"),
                },
                Assignment {
                    monitor: Some("DISPLAY2".into()),
                    fit: Fit::Stretch,
                    media: PathBuf::from("D:\\other.mp4"),
                },
            ],
        };
        assert!(load(&path).unwrap().is_none());
        save(&path, &a).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&fs::read(&path).unwrap()).unwrap()
                ["version"],
            5
        );
        assert_eq!(load(&path).unwrap(), Some(a));
        save(&path, &b).unwrap();
        assert_eq!(load(&path).unwrap(), Some(b));
        let invalid = Settings {
            mpv: PathBuf::from(OsString::from_wide(&[65, 0, 66])),
            media: PathBuf::from("x"),
            monitor: None,
            assignments: Vec::new(),
            library: Vec::new(),
            pause_on_battery: false,
            pause_on_maximized: false,
            fast_rendering: false,
            audio_volume: 0,
            restore_on_launch: false,
            rotation_on_launch: None,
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
        assert_eq!(load(&path).unwrap().unwrap().assignments.len(), 1);
        assert!(!load(&path).unwrap().unwrap().pause_on_battery);
        assert!(!load(&path).unwrap().unwrap().pause_on_maximized);
        assert!(!load(&path).unwrap().unwrap().fast_rendering);
        assert_eq!(load(&path).unwrap().unwrap().audio_volume, 0);
        assert!(!load(&path).unwrap().unwrap().restore_on_launch);
        assert_eq!(
            load(&path).unwrap().unwrap().assignments[0].fit,
            Fit::Contain
        );
        fs::write(&path, br#"{"version":2,"mpv":[65],"media":[66],"assignments":[{"monitor":"A","media":[66]}]}"#).unwrap();
        assert!(!load(&path).unwrap().unwrap().restore_on_launch);
        assert_eq!(
            load(&path).unwrap().unwrap().assignments[0].fit,
            Fit::Contain
        );
        fs::write(&path, br#"{"version":2,"mpv":[65],"media":[66],"assignments":[{"monitor":"A","media":[66],"fit":"invalid"}]}"#).unwrap();
        assert_eq!(load(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        fs::write(
            &path,
            br#"{"version":1,"mpv":[65],"media":[66],"pause_on_battery":null}"#,
        )
        .unwrap();
        assert_eq!(load(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        fs::write(
            &path,
            br#"{"version":1,"mpv":[65],"media":[66],"monitor":42}"#,
        )
        .unwrap();
        assert_eq!(load(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        fs::write(&path, br#"{"version":2,"mpv":[65],"media":[66],"monitor":null,"assignments":[{"monitor":"A","media":[65]},{"monitor":"a","media":[66]}]}"#).unwrap();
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
