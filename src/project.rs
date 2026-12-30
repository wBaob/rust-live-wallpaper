//! Small versioned local wallpaper project descriptors.
use crate::library_import;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::ffi::OsStrExt,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};

const MAX_BYTES: u64 = 32768;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Descriptor {
    version: u64,
    title: String,
    source: String,
}

pub fn is_project(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("rlwp"))
}

/// Create a new descriptor alongside an existing media file without overwriting.
pub fn create_next_to(media: &Path) -> Result<PathBuf, String> {
    if !media.is_absolute() || !library_import::is_supported_media(media) || !media.is_file() {
        return Err("Choose an existing supported media file first.".into());
    }
    let folder = media.parent().ok_or("Media folder is unavailable.")?;
    let source = media
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Project source filename must be Unicode.")?;
    let title = media
        .file_stem()
        .and_then(|name| name.to_str())
        .ok_or("Project title must be Unicode.")?;
    if source.is_empty()
        || source.len() > 4096
        || source.contains(':')
        || title.trim().is_empty()
        || title.chars().count() > 120
        || title.chars().any(char::is_control)
    {
        return Err("Media filename cannot be used as a project title or source.".into());
    }
    let root = folder
        .canonicalize()
        .map_err(|e| format!("Could not open media folder: {e}"))?;
    let target = media
        .canonicalize()
        .map_err(|e| format!("Could not open media file: {e}"))?;
    if !target.starts_with(root) || !target.is_file() {
        return Err("Media file must resolve inside its folder.".into());
    }
    let mut filename = media
        .file_name()
        .ok_or("Media filename is unavailable.")?
        .to_os_string();
    filename.push(".rlwp");
    let destination = folder.join(filename);
    let json = serde_json::to_vec_pretty(
        &serde_json::json!({"version": 1, "title": title, "source": source}),
    )
    .map_err(|e| format!("Could not encode project: {e}"))?;
    if json.len() as u64 > MAX_BYTES {
        return Err("Project file would be too large.".into());
    }
    write_new(&destination, |output| output.write_all(&json)).map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            "A project with that name already exists; it was not changed.".to_string()
        } else {
            format!("Could not create project: {e}")
        }
    })?;
    Ok(destination)
}

struct TemporaryPath {
    path: PathBuf,
    cleanup: bool,
}
impl Drop for TemporaryPath {
    fn drop(&mut self) {
        if self.cleanup {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Finish a sibling temporary file before publishing it, without replacing a destination.
fn write_new(
    destination: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let folder = destination
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing project folder"))?;
    let mut temporary = None;
    for _ in 0..32 {
        let number = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = folder.join(format!(".rlwp-{}-{number}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => {
                temporary = Some((path, file));
                break;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    let (path, mut file) =
        temporary.ok_or_else(|| io::Error::other("could not reserve a temporary project file"))?;
    let mut temporary = TemporaryPath {
        path,
        cleanup: true,
    };
    let written = write(&mut file).and_then(|_| file.sync_all());
    drop(file);
    written?;
    let from: Vec<u16> = temporary
        .path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let to: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let moved = unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) };
    if moved == 0 {
        return Err(io::Error::last_os_error());
    }
    temporary.cleanup = false;
    Ok(())
}

fn read_descriptor(path: &Path) -> Result<Descriptor, String> {
    if !is_project(path) {
        return Err("Choose a .rlwp project file first.".into());
    }
    let mut data = Vec::new();
    File::open(path)
        .map_err(|e| format!("Could not open project: {e}"))?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut data)
        .map_err(|e| format!("Could not read project: {e}"))?;
    if data.len() as u64 > MAX_BYTES {
        return Err("Project file is too large.".into());
    }
    let descriptor: Descriptor =
        serde_json::from_slice(&data).map_err(|e| format!("Invalid project JSON: {e}"))?;
    if descriptor.version != 1 {
        return Err("Unsupported project version.".into());
    }
    if descriptor.title.contains('\0') || descriptor.source.contains('\0') {
        return Err("Project editor fields cannot contain null characters.".into());
    }
    Ok(descriptor)
}

fn validate_descriptor(descriptor: &Descriptor) -> Result<(), String> {
    if descriptor.version != 1 {
        return Err("Unsupported project version.".into());
    }
    let title = &descriptor.title;
    if title.trim().is_empty() || title.chars().count() > 120 || title.chars().any(char::is_control)
    {
        return Err("Project title must contain 1–120 printable characters.".into());
    }
    let source = &descriptor.source;
    if source.is_empty() || source.len() > 4096 || source.contains(':') || source.contains('\0') {
        return Err("Project source must be a relative media path.".into());
    }
    let relative = Path::new(source);
    if !relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
        || !library_import::is_supported_media(relative)
    {
        return Err("Project source must name a supported file inside the project folder.".into());
    }
    Ok(())
}

fn resolve_source(path: &Path, descriptor: &Descriptor) -> Result<PathBuf, String> {
    let folder = path.parent().ok_or("Project folder is unavailable.")?;
    let root = folder
        .canonicalize()
        .map_err(|e| format!("Could not open project folder: {e}"))?;
    let candidate = folder.join(&descriptor.source);
    let media = candidate
        .canonicalize()
        .map_err(|e| format!("Project source is unavailable: {e}"))?;
    if !media.starts_with(&root) || !media.is_file() {
        return Err("Project source must be a file inside the project folder.".into());
    }
    Ok(candidate)
}

/// Read editable fields even when the source is temporarily missing.
pub fn read_for_edit(path: &Path) -> Result<(String, String), String> {
    let descriptor = read_descriptor(path)?;
    Ok((descriptor.title, descriptor.source))
}

/// Save an edited copy next to the original; never replace an existing file.
pub fn save_edited_copy(path: &Path, title: &str, source: &str) -> Result<PathBuf, String> {
    if !is_project(path) || !path.is_absolute() {
        return Err("Choose a .rlwp project file first.".into());
    }
    let folder = path.parent().ok_or("Project folder is unavailable.")?;
    let stem = path.file_stem().ok_or("Project filename is unavailable.")?;
    let descriptor = Descriptor {
        version: 1,
        title: title.to_string(),
        source: source.to_string(),
    };
    validate_descriptor(&descriptor)?;
    resolve_source(path, &descriptor)?;
    let data = serde_json::to_vec_pretty(&descriptor)
        .map_err(|e| format!("Could not encode project: {e}"))?;
    if data.len() as u64 > MAX_BYTES {
        return Err("Project file would be too large.".into());
    }
    for number in 1..=256 {
        let mut name = stem.to_os_string();
        name.push(format!(".edited-{number}.rlwp"));
        let destination = folder.join(name);
        if destination.exists() {
            continue;
        }
        match write_new(&destination, |output| output.write_all(&data)) {
            Ok(()) => return Ok(destination),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("Could not save project copy: {error}")),
        }
    }
    Err("Could not find a free project copy name.".into())
}

/// Validate an edited descriptor and return its source and serialized form for export.
pub fn prepare_export(
    path: &Path,
    title: &str,
    source: &str,
) -> Result<(PathBuf, Vec<u8>), String> {
    if !is_project(path) || !path.is_absolute() {
        return Err("Choose a .rlwp project file first.".into());
    }
    let descriptor = Descriptor {
        version: 1,
        title: title.to_string(),
        source: source.to_string(),
    };
    validate_descriptor(&descriptor)?;
    let source_path = resolve_source(path, &descriptor)?;
    let data = serde_json::to_vec_pretty(&descriptor)
        .map_err(|e| format!("Could not encode project: {e}"))?;
    if data.len() as u64 > MAX_BYTES {
        return Err("Project file would be too large.".into());
    }
    Ok((source_path, data))
}

/// Resolve a project to its existing media file. Other inputs pass through unchanged.
/// This validates the current filesystem state, not future changes to it.
pub fn resolve(path: &Path) -> Result<PathBuf, String> {
    if !is_project(path) {
        return Ok(path.to_path_buf());
    }
    let descriptor = read_descriptor(path)?;
    validate_descriptor(&descriptor)?;
    resolve_source(path, &descriptor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    #[cfg(windows)]
    #[test]
    fn rejects_a_junction_outside_the_project_folder() {
        use std::{os::windows::process::CommandExt, process::Command};
        let root = std::env::temp_dir().join(format!(
            "wallpaper-project-junction-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let folder = root.join("project");
        let outside = root.join("outside");
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("scene.gif"), []).unwrap();
        let link = folder.join("linked");
        let status = Command::new("cmd.exe")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .creation_flags(0x08000000)
            .status()
            .unwrap();
        assert!(status.success());
        let manifest = folder.join("test.rlwp");
        fs::write(
            &manifest,
            r#"{"version":1,"title":"Test","source":"linked/scene.gif"}"#,
        )
        .unwrap();
        assert!(resolve(&manifest).is_err());
        fs::remove_dir(link).unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_write_never_publishes_partial_project() {
        let folder = std::env::temp_dir().join(format!(
            "wallpaper-create-failure-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&folder).unwrap();
        let destination = folder.join("project.rlwp");
        let result = write_new(&destination, |output| {
            output.write_all(b"partial")?;
            Err(io::Error::other("simulated write failure"))
        });
        assert!(result.is_err());
        assert!(!destination.exists());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn competing_creations_do_not_replace_a_project() {
        use std::sync::{Arc, Barrier};
        let folder = std::env::temp_dir().join(format!(
            "wallpaper-create-race-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&folder).unwrap();
        let media = folder.join("scene.gif");
        fs::write(&media, b"fixture").unwrap();
        let barrier = Arc::new(Barrier::new(3));
        let workers: Vec<_> = (0..2)
            .map(|_| {
                let barrier = Arc::clone(&barrier);
                let media = media.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    create_next_to(&media)
                })
            })
            .collect();
        barrier.wait();
        let results: Vec<_> = workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect();
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        let project = results.into_iter().find_map(Result::ok).unwrap();
        assert_eq!(resolve(&project).unwrap(), media);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn creates_a_project_without_overwriting_existing_files() {
        let folder = std::env::temp_dir().join(format!(
            "wallpaper-create-project-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&folder).unwrap();
        let media = folder.join("дождь.gif");
        fs::write(&media, b"original").unwrap();
        let project = create_next_to(&media).unwrap();
        assert_eq!(resolve(&project).unwrap(), media);
        let saved = fs::read(&project).unwrap();
        assert!(create_next_to(&media).is_err());
        assert_eq!(fs::read(&project).unwrap(), saved);
        assert_eq!(fs::read(&media).unwrap(), b"original");
        assert!(create_next_to(&project).is_err());
        assert!(create_next_to(&folder.join("missing.mp4")).is_err());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn editor_repairs_source_and_saves_distinct_copies() {
        let folder = std::env::temp_dir().join(format!(
            "wallpaper-edit-copy-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&folder).unwrap();
        let media = folder.join("repaired.gif");
        fs::write(&media, b"fixture").unwrap();
        let original = folder.join("broken.rlwp");
        let original_bytes = br#"{"version":1,"title":"Old","source":"../missing.gif"}"#;
        fs::write(&original, original_bytes).unwrap();
        assert_eq!(
            read_for_edit(&original).unwrap(),
            ("Old".into(), "../missing.gif".into())
        );
        assert!(resolve(&original).is_err());
        assert!(save_edited_copy(&original, "New", "../missing.gif").is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
        let first = save_edited_copy(&original, "New", "repaired.gif").unwrap();
        let first_data = fs::read(&first).unwrap();
        let second = save_edited_copy(&original, "Newer", "repaired.gif").unwrap();
        assert_ne!(first, second);
        assert_eq!(resolve(&first).unwrap(), media);
        assert_eq!(
            read_for_edit(&second).unwrap(),
            ("Newer".into(), "repaired.gif".into())
        );
        assert_eq!(fs::read(&first).unwrap(), first_data);
        assert_eq!(fs::read(&original).unwrap(), original_bytes);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn edited_project_is_reloaded_without_rewriting_it() {
        let folder = std::env::temp_dir().join(format!(
            "wallpaper-edit-project-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&folder).unwrap();
        let first = folder.join("first.gif");
        let second = folder.join("second.mp4");
        fs::write(&first, []).unwrap();
        fs::write(&second, []).unwrap();
        let project = create_next_to(&first).unwrap();
        assert_eq!(resolve(&project).unwrap(), first);
        let edited = br#"{"version":1,"title":"Updated","source":"second.mp4"}"#;
        fs::write(&project, edited).unwrap();
        assert_eq!(resolve(&project).unwrap(), second);
        assert_eq!(fs::read(&project).unwrap(), edited);
        let unsupported = br#"{"version":2,"title":"Updated","source":"second.mp4"}"#;
        fs::write(&project, unsupported).unwrap();
        assert!(resolve(&project).is_err());
        assert_eq!(fs::read(&project).unwrap(), unsupported);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn resolves_relative_media_and_rejects_invalid_projects() {
        let root = std::env::temp_dir().join(format!(
            "wallpaper-project-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(root.join("assets")).unwrap();
        let media = root.join("assets").join("scene.gif");
        fs::write(&media, []).unwrap();
        let project = root.join("scene.rlwp");
        fs::write(
            &project,
            r#"{"version":1,"title":"Rain","source":"assets/scene.gif"}"#,
        )
        .unwrap();
        assert_eq!(resolve(&project).unwrap(), media);
        assert_eq!(resolve(&media).unwrap(), media);
        for invalid in [
            r#"{"version":2,"title":"Rain","source":"assets/scene.gif"}"#,
            r#"{"version":1,"title":" ","source":"assets/scene.gif"}"#,
            r#"{"version":1,"title":"Rain","source":"../scene.gif"}"#,
            r#"{"version":1,"title":"Rain","source":"C:/scene.gif"}"#,
            r#"{"version":1,"title":"Rain","source":"assets/missing.gif"}"#,
            r#"{"version":1,"title":"Rain","source":"assets/scene.rlwp"}"#,
            r#"{"version":1,"title":"Rain","source":"assets/scene.gif","extra":true}"#,
            r#"{"version":1,"version":2,"title":"Rain","source":"assets/scene.gif"}"#,
            r#"{"version":1,"title":"Rain","source":"assets/scene.gif","source":"../outside.gif"}"#,
            r#"{"version":1,"title":"Rain","title":"Other","source":"assets/scene.gif"}"#,
        ] {
            fs::write(&project, invalid).unwrap();
            assert!(resolve(&project).is_err(), "accepted {invalid}");
        }
        fs::write(&project, vec![b' '; MAX_BYTES as usize + 1]).unwrap();
        assert!(resolve(&project).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
