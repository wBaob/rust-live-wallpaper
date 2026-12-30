//! Small versioned local wallpaper project descriptors.
use crate::library_import;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};

const MAX_BYTES: u64 = 32768;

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
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&destination)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                "A project with that name already exists; it was not changed.".to_string()
            } else {
                format!("Could not create project: {e}")
            }
        })?;
    output
        .write_all(&json)
        .and_then(|_| output.sync_all())
        .map_err(|e| {
            format!(
                "Could not finish writing project: {e}. The new project file may be incomplete."
            )
        })?;
    Ok(destination)
}

/// Resolve a project to its existing media file. Other inputs pass through unchanged.
/// This validates the current filesystem state, not future changes to it.
pub fn resolve(path: &Path) -> Result<PathBuf, String> {
    if !is_project(path) {
        return Ok(path.to_path_buf());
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
    let value: serde_json::Value =
        serde_json::from_slice(&data).map_err(|e| format!("Invalid project JSON: {e}"))?;
    let object = value.as_object().ok_or("Project must be a JSON object.")?;
    if object
        .keys()
        .any(|key| !matches!(key.as_str(), "version" | "title" | "source"))
    {
        return Err("Project contains an unsupported field.".into());
    }
    if object.get("version").and_then(|v| v.as_u64()) != Some(1) {
        return Err("Unsupported project version.".into());
    }
    let title = object
        .get("title")
        .and_then(|v| v.as_str())
        .ok_or("Project title is required.")?;
    if title.trim().is_empty() || title.chars().count() > 120 || title.chars().any(char::is_control)
    {
        return Err("Project title must contain 1–120 printable characters.".into());
    }
    let source = object
        .get("source")
        .and_then(|v| v.as_str())
        .ok_or("Project source is required.")?;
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
    let folder = path.parent().ok_or("Project folder is unavailable.")?;
    let root = folder
        .canonicalize()
        .map_err(|e| format!("Could not open project folder: {e}"))?;
    let candidate = folder.join(relative);
    let media = candidate
        .canonicalize()
        .map_err(|e| format!("Project source is unavailable: {e}"))?;
    if !media.starts_with(&root) || !media.is_file() {
        return Err("Project source must be a file inside the project folder.".into());
    }
    Ok(candidate)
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
        ] {
            fs::write(&project, invalid).unwrap();
            assert!(resolve(&project).is_err(), "accepted {invalid}");
        }
        fs::write(&project, vec![b' '; MAX_BYTES as usize + 1]).unwrap();
        assert!(resolve(&project).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
