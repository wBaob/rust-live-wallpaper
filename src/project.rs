//! Small versioned local wallpaper project descriptors.
use crate::{library_import, settings};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::{
    GetFinalPathNameByHandleW, MoveFileExW, MOVEFILE_WRITE_THROUGH,
};

const MAX_BYTES: u64 = 32768;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Descriptor {
    version: u64,
    title: String,
    source: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_assets"
    )]
    assets: Option<Vec<String>>,
}

fn deserialize_assets<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Vec<String>>, D::Error> {
    <Vec<String> as serde::Deserialize>::deserialize(deserializer).map(Some)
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

/// Resolve the file represented by an open handle, rather than reopening a checked path.
pub(crate) fn opened_file_path(file: &File) -> io::Result<PathBuf> {
    let mut buffer = vec![0u16; 32768];
    let length = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle().cast(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            0,
        )
    };
    if length == 0 {
        return Err(io::Error::last_os_error());
    }
    if length as usize >= buffer.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "asset path is too long",
        ));
    }
    Ok(PathBuf::from(std::ffi::OsString::from_wide(
        &buffer[..length as usize],
    )))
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
    match (descriptor.version, descriptor.assets.is_some()) {
        (1, false) | (2, true) => {}
        (1, true) | (2, false) => return Err("Project fields do not match its version.".into()),
        _ => return Err("Unsupported project version.".into()),
    }
    if descriptor.title.chars().any(char::is_control)
        || descriptor.source.chars().any(char::is_control)
        || descriptor.assets.as_ref().is_some_and(|items| {
            items.len() > 511 || items.iter().any(|item| item.chars().any(char::is_control))
        })
    {
        return Err(
            "Project editor fields contain unsupported characters or too many assets.".into(),
        );
    }
    Ok(descriptor)
}

pub fn relative_asset(value: &str) -> Result<PathBuf, String> {
    if value.is_empty()
        || value.len() > 4096
        || value.contains(':')
        || value.chars().any(char::is_control)
    {
        return Err("Asset paths must be relative file paths.".into());
    }
    let mut result = PathBuf::new();
    for component in Path::new(value).components() {
        match component {
            Component::Normal(part) => result.push(part),
            _ => return Err("Asset paths must stay inside the project folder.".into()),
        }
    }
    if result.as_os_str().is_empty() {
        return Err("Asset path is empty.".into());
    }
    Ok(result)
}

/// Add one existing file to the editor's asset list without writing the project.
pub fn append_selected_asset(
    project: &Path,
    selected: &Path,
    source: &str,
    assets: &str,
) -> Result<Option<String>, String> {
    if !is_project(project) || !project.is_absolute() || !selected.is_absolute() {
        return Err("Choose a project and an absolute file path first.".into());
    }
    if assets.len() > 65536 {
        return Err("Asset list is too large.".into());
    }
    let folder = project.parent().ok_or("Project folder is unavailable.")?;
    let root = folder
        .canonicalize()
        .map_err(|error| format!("Could not open project folder: {error}"))?;
    let file =
        File::open(selected).map_err(|error| format!("Could not open selected file: {error}"))?;
    let opened = opened_file_path(&file)
        .map_err(|error| format!("Could not verify selected file: {error}"))?;
    if !file.metadata().is_ok_and(|metadata| metadata.is_file()) {
        return Err("Choose an accessible regular file.".into());
    }
    let relative = opened
        .strip_prefix(&root)
        .map_err(|_| "Selected file must be inside the project folder.")?;
    let value = relative
        .to_str()
        .ok_or("Selected file path must be Unicode.")?;
    let relative = relative_asset(value)?;
    if settings::same_library_entry(&relative, Path::new("project.rlwp")) {
        return Err("This file conflicts with the exported project file.".into());
    }
    let matches_selected = |item: &Path| {
        settings::same_library_entry(item, &relative)
            || folder
                .join(item)
                .canonicalize()
                .is_ok_and(|resolved| settings::same_library_entry(&resolved, &opened))
    };
    if relative_asset(source)
        .ok()
        .is_some_and(|item| matches_selected(&item))
    {
        return Ok(None);
    }
    let mut count = 0usize;
    for line in assets.lines().filter(|line| !line.is_empty()) {
        let item = relative_asset(line)
            .map_err(|_| "Fix the existing asset paths before adding another file.")?;
        if matches_selected(&item) {
            return Ok(None);
        }
        count += 1;
    }
    if count >= 511 {
        return Err("A project may list at most 511 extra files.".into());
    }
    let mut result = assets.to_owned();
    if !result.is_empty() && !result.ends_with('\n') {
        result.push_str("\r\n");
    }
    result.push_str(value);
    if result.len() > 65536 {
        return Err("Asset list is too large.".into());
    }
    Ok(Some(result))
}

fn validate_descriptor(descriptor: &Descriptor) -> Result<(), String> {
    match (descriptor.version, descriptor.assets.is_some()) {
        (1, false) | (2, true) => {}
        (1, true) | (2, false) => return Err("Project fields do not match its version.".into()),
        _ => return Err("Unsupported project version.".into()),
    }
    let title = &descriptor.title;
    if title.trim().is_empty() || title.chars().count() > 120 || title.chars().any(char::is_control)
    {
        return Err("Project title must contain 1–120 printable characters.".into());
    }
    let source = relative_asset(&descriptor.source)
        .map_err(|_| "Project source must be a relative media path.")?;
    if !library_import::is_supported_media(&source) {
        return Err("Project source must name a supported file inside the project folder.".into());
    }
    let mut seen = vec![source];
    for value in descriptor.assets.as_deref().unwrap_or_default() {
        if seen.len() >= 512 {
            return Err("A project may list at most 511 extra files.".into());
        }
        let asset = relative_asset(value)?;
        if settings::same_library_entry(&asset, Path::new("project.rlwp")) {
            return Err("An asset conflicts with the exported project file.".into());
        }
        if seen
            .iter()
            .any(|old| settings::same_library_entry(old, &asset))
        {
            return Err("Project asset paths must not be duplicated.".into());
        }
        seen.push(asset);
    }
    Ok(())
}

fn descriptor_from_fields(title: &str, source: &str, assets: &str) -> Result<Descriptor, String> {
    if assets.len() > 65536 {
        return Err("Asset list is too large.".into());
    }
    let mut items = Vec::new();
    let mut seen =
        vec![relative_asset(source).map_err(|_| "Project source must be a relative media path.")?];
    for line in assets.lines() {
        if line.is_empty() {
            continue;
        }
        let asset = relative_asset(line)?;
        if seen
            .iter()
            .any(|old| settings::same_library_entry(old, &asset))
        {
            continue;
        }
        if seen.len() >= 512 {
            return Err("A project may list at most 511 extra files.".into());
        }
        seen.push(asset);
        items.push(line.to_string());
    }
    let descriptor = Descriptor {
        version: 2,
        title: title.to_string(),
        source: source.to_string(),
        assets: Some(items),
    };
    validate_descriptor(&descriptor)?;
    Ok(descriptor)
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

/// Resolve the editor's unsaved source without changing the project on disk.
pub fn resolve_editor_source(path: &Path, source: &str) -> Result<PathBuf, String> {
    if !is_project(path) || !path.is_absolute() {
        return Err("Load a project before previewing its edits.".into());
    }
    let descriptor = descriptor_from_fields("Preview", source, "")?;
    resolve_source(path, &descriptor)
}

/// Read editable fields even when the source is temporarily missing.
pub fn read_for_edit(path: &Path) -> Result<(String, String, String), String> {
    let descriptor = read_descriptor(path)?;
    Ok((
        descriptor.title,
        descriptor.source,
        descriptor.assets.unwrap_or_default().join("\r\n"),
    ))
}

/// Save an edited copy next to the original; never replace an existing file.
pub fn save_edited_copy(
    path: &Path,
    title: &str,
    source: &str,
    assets: &str,
) -> Result<PathBuf, String> {
    if !is_project(path) || !path.is_absolute() {
        return Err("Choose a .rlwp project file first.".into());
    }
    let folder = path.parent().ok_or("Project folder is unavailable.")?;
    let stem = path.file_stem().ok_or("Project filename is unavailable.")?;
    let descriptor = descriptor_from_fields(title, source, assets)?;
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
    assets: &str,
) -> Result<(Vec<u8>, Vec<PathBuf>), String> {
    if !is_project(path) || !path.is_absolute() {
        return Err("Choose a .rlwp project file first.".into());
    }
    let descriptor = descriptor_from_fields(title, source, assets)?;
    resolve_source(path, &descriptor)?;
    let data = serde_json::to_vec_pretty(&descriptor)
        .map_err(|e| format!("Could not encode project: {e}"))?;
    if data.len() as u64 > MAX_BYTES {
        return Err("Project file would be too large.".into());
    }
    let mut paths = vec![relative_asset(&descriptor.source)?];
    for asset in descriptor.assets.as_deref().unwrap_or_default() {
        paths.push(relative_asset(asset)?);
    }
    Ok((data, paths))
}

pub struct FileInspection {
    total: usize,
    problems: Vec<(PathBuf, &'static str)>,
}
impl FileInspection {
    pub fn has_problems(&self) -> bool {
        !self.problems.is_empty()
    }
    fn require_source(&self, source: &Path) -> Result<(), String> {
        if let Some((_, reason)) = self
            .problems
            .iter()
            .find(|(path, _)| settings::same_library_entry(path, source))
        {
            return Err(format!("Project source is unavailable: {reason}."));
        }
        Ok(())
    }
    pub fn summary(&self) -> String {
        if self.problems.is_empty() {
            return format!(
                "Opened {} project file(s); contents and playback were not checked.",
                self.total
            );
        }
        let details = self
            .problems
            .iter()
            .take(3)
            .map(|(path, reason)| {
                let label: String = path.display().to_string().chars().take(100).collect();
                format!("{label} ({reason})")
            })
            .collect::<Vec<_>>()
            .join(", ");
        let suffix = if self.problems.len() > 3 { ", ..." } else { "" };
        format!(
            "{} of {} project file(s) unavailable: {details}{suffix}.",
            self.problems.len(),
            self.total
        )
    }
}

/// Check the source and explicitly listed assets without reading their contents.
pub fn inspect_files(
    path: &Path,
    title: &str,
    source: &str,
    assets: &str,
    cancelled: &std::sync::atomic::AtomicBool,
) -> Result<FileInspection, String> {
    inspect_files_with(path, title, source, assets, || {
        cancelled.load(Ordering::Relaxed)
    })
}
fn inspect_files_with(
    path: &Path,
    title: &str,
    source: &str,
    assets: &str,
    cancelled: impl Fn() -> bool,
) -> Result<FileInspection, String> {
    if !is_project(path) || !path.is_absolute() {
        return Err("Choose a .rlwp project file first.".into());
    }
    let descriptor = descriptor_from_fields(title, source, assets)?;
    let folder = path.parent().ok_or("Project folder is unavailable.")?;
    if cancelled() {
        return Err("File check canceled.".into());
    }
    let root = folder
        .canonicalize()
        .map_err(|error| format!("Could not open project folder: {error}"))?;
    let mut paths = vec![relative_asset(&descriptor.source)?];
    for asset in descriptor.assets.as_deref().unwrap_or_default() {
        paths.push(relative_asset(asset)?);
    }
    let mut problems = Vec::new();
    for relative in &paths {
        if cancelled() {
            return Err("File check canceled.".into());
        }
        let candidate = folder.join(relative);
        let issue = match candidate.canonicalize() {
            Err(_) => Some("missing or inaccessible"),
            Ok(canonical) if !canonical.starts_with(&root) => Some("outside project folder"),
            Ok(_) => match File::open(&candidate) {
                Err(_) => Some("cannot open"),
                Ok(file) => match (opened_file_path(&file), file.metadata()) {
                    (Ok(opened), Ok(metadata))
                        if opened.starts_with(&root) && metadata.is_file() =>
                    {
                        None
                    }
                    (Ok(opened), _) if !opened.starts_with(&root) => Some("outside project folder"),
                    _ => Some("not an accessible regular file"),
                },
            },
        };
        if let Some(issue) = issue {
            problems.push((relative.clone(), issue));
        }
    }
    if cancelled() {
        return Err("File check canceled.".into());
    }
    Ok(FileInspection {
        total: paths.len(),
        problems,
    })
}

pub struct ImportCandidate {
    pub project: PathBuf,
    pub inspection: FileInspection,
    pub html: bool,
}

/// Inspect an exported folder without changing it or the library.
pub fn prepare_import(
    folder: &Path,
    cancelled: &std::sync::atomic::AtomicBool,
) -> Result<ImportCandidate, String> {
    if !folder.is_absolute() {
        return Err("Choose an absolute project folder.".into());
    }
    if cancelled.load(Ordering::Relaxed) {
        return Err("Project import canceled.".into());
    }
    let project = folder.join("project.rlwp");
    let descriptor = read_descriptor(&project)?;
    validate_descriptor(&descriptor)?;
    if cancelled.load(Ordering::Relaxed) {
        return Err("Project import canceled.".into());
    }
    let media = resolve_source(&project, &descriptor)?;
    let assets = descriptor
        .assets
        .as_deref()
        .unwrap_or_default()
        .join("\r\n");
    let inspection = inspect_files(
        &project,
        &descriptor.title,
        &descriptor.source,
        &assets,
        cancelled,
    )
    .map_err(|error| {
        if cancelled.load(Ordering::Relaxed) {
            "Project import canceled.".to_string()
        } else {
            error
        }
    })?;
    if cancelled.load(Ordering::Relaxed) {
        return Err("Project import canceled.".into());
    }
    inspection.require_source(&relative_asset(&descriptor.source)?)?;
    Ok(ImportCandidate {
        project,
        inspection,
        html: library_import::is_html(&media),
    })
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
    #[test]
    fn preview_resolves_unsaved_source_without_writing_project() {
        let folder = std::env::temp_dir().join(format!(
            "wallpaper-editor-preview-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&folder).unwrap();
        let manifest = folder.join("scene.rlwp");
        let original = br#"{"version":1,"title":"Scene","source":"old.gif"}"#;
        fs::write(&manifest, original).unwrap();
        fs::write(folder.join("new.gif"), b"preview source").unwrap();
        assert_eq!(
            resolve_editor_source(&manifest, "new.gif").unwrap(),
            folder.join("new.gif")
        );
        assert!(resolve_editor_source(&manifest, "../outside.gif").is_err());
        assert!(resolve_editor_source(&manifest, "missing.gif").is_err());
        assert!(resolve_editor_source(&manifest, "unsupported.txt").is_err());
        assert_eq!(fs::read(&manifest).unwrap(), original);
        assert_eq!(fs::read(folder.join("new.gif")).unwrap(), b"preview source");
        fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn selected_asset_stays_inside_project_and_preserves_existing_text() {
        use std::{os::windows::process::CommandExt, process::Command};
        let root = std::env::temp_dir().join(format!(
            "wallpaper-asset-picker-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let folder = root.join("project");
        fs::create_dir_all(folder.join("assets")).unwrap();
        let source = folder.join("scene.html");
        let asset = folder.join("assets").join("style.css");
        let outside = root.join("outside.css");
        let manifest = folder.join("scene.rlwp");
        fs::write(&source, b"source").unwrap();
        fs::write(&asset, b"asset").unwrap();
        fs::write(&outside, b"outside").unwrap();
        fs::write(&manifest, b"original descriptor").unwrap();
        let alias = folder.join("alias");
        let linked = Command::new("cmd.exe")
            .args(["/C", "mklink", "/J"])
            .arg(&alias)
            .arg(folder.join("assets"))
            .creation_flags(0x08000000)
            .status()
            .unwrap();
        assert!(linked.success());
        let added = append_selected_asset(&manifest, &asset, "scene.html", "first.css")
            .unwrap()
            .unwrap();
        assert_eq!(added, "first.css\r\nassets\\style.css");
        assert!(
            append_selected_asset(&manifest, &asset, "scene.html", &added)
                .unwrap()
                .is_none()
        );
        assert!(
            append_selected_asset(&manifest, &asset, "scene.html", "alias/style.css")
                .unwrap()
                .is_none()
        );
        assert!(append_selected_asset(&manifest, &source, "SCENE.HTML", "")
            .unwrap()
            .is_none());
        assert!(append_selected_asset(&manifest, &outside, "scene.html", "").is_err());
        assert!(append_selected_asset(&manifest, &asset, "scene.html", "../bad").is_err());
        let full_list = (0..511)
            .map(|index| format!("other-{index}.txt"))
            .collect::<Vec<_>>()
            .join("\r\n");
        assert!(append_selected_asset(&manifest, &asset, "scene.html", &full_list).is_err());
        let single = append_selected_asset(&manifest, &asset, "scene.html", "")
            .unwrap()
            .unwrap();
        let saved = save_edited_copy(&manifest, "Scene", "scene.html", &single).unwrap();
        assert_eq!(read_for_edit(&saved).unwrap().2, "assets\\style.css");
        let (_, paths) = prepare_export(&saved, "Scene", "scene.html", &single).unwrap();
        assert_eq!(
            paths,
            [
                PathBuf::from("scene.html"),
                PathBuf::from("assets\\style.css")
            ]
        );
        assert_eq!(fs::read(&manifest).unwrap(), b"original descriptor");
        assert_eq!(fs::read(&asset).unwrap(), b"asset");
        fs::remove_dir(alias).unwrap();
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn import_requires_source_but_allows_unavailable_extra_assets() {
        let source = Path::new("scene.html");
        let missing_extra = FileInspection {
            total: 2,
            problems: vec![(PathBuf::from("missing.css"), "cannot open")],
        };
        assert!(missing_extra.require_source(source).is_ok());
        let missing_source = FileInspection {
            total: 2,
            problems: vec![(PathBuf::from("SCENE.HTML"), "cannot open")],
        };
        assert!(missing_source.require_source(source).is_err());
    }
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
        assert!(resolve_editor_source(&manifest, "linked/scene.gif").is_err());
        assert!(
            append_selected_asset(&manifest, &link.join("scene.gif"), "scene.gif", "").is_err()
        );
        let report = inspect_files(
            &manifest,
            "Test",
            "linked/scene.gif",
            "",
            &std::sync::atomic::AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(report.problems.len(), 1);
        assert!(report.summary().contains("outside project folder"));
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
            ("Old".into(), "../missing.gif".into(), "".into())
        );
        assert!(resolve(&original).is_err());
        assert!(save_edited_copy(&original, "New", "../missing.gif", "").is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
        let first = save_edited_copy(&original, "New", "repaired.gif", "").unwrap();
        let first_data = fs::read(&first).unwrap();
        let second = save_edited_copy(&original, "Newer", "repaired.gif", "").unwrap();
        assert_ne!(first, second);
        assert_eq!(resolve(&first).unwrap(), media);
        assert_eq!(
            read_for_edit(&second).unwrap(),
            ("Newer".into(), "repaired.gif".into(), "".into())
        );
        assert_eq!(fs::read(&first).unwrap(), first_data);
        assert_eq!(fs::read(&original).unwrap(), original_bytes);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn file_inspection_reports_missing_files_without_writing() {
        let folder = std::env::temp_dir().join(format!(
            "wallpaper-check-project-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(folder.join("assets")).unwrap();
        let source = folder.join("scene.html");
        let css = folder.join("assets/style.css");
        let manifest = folder.join("scene.rlwp");
        fs::write(&source, b"source").unwrap();
        fs::write(&css, b"style").unwrap();
        fs::write(
            &manifest,
            br#"{"version":1,"title":"Scene","source":"scene.html"}"#,
        )
        .unwrap();
        let original = fs::read(&manifest).unwrap();
        let report = inspect_files(
            &manifest,
            "Scene",
            "scene.html",
            "assets/style.css\nmissing.js\nmissing.png",
            &std::sync::atomic::AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(report.total, 4);
        assert_eq!(report.problems.len(), 2);
        let summary = report.summary();
        assert!(summary.contains("2 of 4"));
        assert!(summary.contains("missing.js"));
        assert!(summary.contains("missing.png"));
        assert_eq!(fs::read(&manifest).unwrap(), original);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 3);
        let okay = inspect_files(
            &manifest,
            "Scene",
            "scene.html",
            "assets/style.css",
            &std::sync::atomic::AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(
            okay.summary(),
            "Opened 2 project file(s); contents and playback were not checked."
        );
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn file_inspection_can_be_canceled_without_writes() {
        use std::cell::Cell;
        let folder = std::env::temp_dir().join(format!(
            "wallpaper-check-cancel-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("scene.gif"), []).unwrap();
        fs::write(folder.join("extra.txt"), []).unwrap();
        let manifest = folder.join("scene.rlwp");
        fs::write(&manifest, b"not read by this check").unwrap();
        let calls = Cell::new(0);
        let result = inspect_files_with(&manifest, "Scene", "scene.gif", "extra.txt", || {
            calls.set(calls.get() + 1);
            calls.get() >= 3
        });
        assert!(matches!(result, Err(ref error) if error == "File check canceled."));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 3);
        assert_eq!(fs::read(&manifest).unwrap(), b"not read by this check");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn prepares_import_and_reports_missing_assets_without_modifying_files() {
        let folder = std::env::temp_dir().join(format!(
            "wallpaper-import-project-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&folder).unwrap();
        let source = folder.join("scene.html");
        let manifest = folder.join("project.rlwp");
        fs::write(&source, b"source").unwrap();
        let data =
            br#"{"version":2,"title":"Scene","source":"scene.html","assets":["missing.css"]}"#;
        fs::write(&manifest, data).unwrap();
        let prepared = prepare_import(&folder, &std::sync::atomic::AtomicBool::new(false)).unwrap();
        assert_eq!(prepared.project, manifest);
        assert!(prepared.html);
        assert!(prepared.inspection.has_problems());
        assert!(prepared.inspection.summary().contains("missing.css"));
        assert_eq!(fs::read(&manifest).unwrap(), data);
        assert_eq!(fs::read(&source).unwrap(), b"source");
        assert!(prepare_import(&folder, &std::sync::atomic::AtomicBool::new(true)).is_err());
        fs::remove_file(&source).unwrap();
        assert!(prepare_import(&folder, &std::sync::atomic::AtomicBool::new(false)).is_err());
        assert_eq!(fs::read(&manifest).unwrap(), data);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn project_versions_migrate_assets_without_changing_the_original() {
        let folder = std::env::temp_dir().join(format!(
            "wallpaper-project-assets-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(folder.join("assets")).unwrap();
        fs::write(folder.join("scene.html"), []).unwrap();
        fs::write(folder.join("assets/style.css"), []).unwrap();
        let original = folder.join("scene.rlwp");
        let old = br#"{"version":1,"title":"Scene","source":"scene.html"}"#;
        fs::write(&original, old).unwrap();
        assert_eq!(
            read_for_edit(&original).unwrap(),
            ("Scene".into(), "scene.html".into(), "".into())
        );
        let edited = save_edited_copy(
            &original,
            "Scene",
            "scene.html",
            "assets/style.css\nASSETS\\STYLE.CSS",
        )
        .unwrap();
        assert_eq!(
            read_for_edit(&edited).unwrap(),
            (
                "Scene".into(),
                "scene.html".into(),
                "assets/style.css".into()
            )
        );
        let saved: serde_json::Value = serde_json::from_slice(&fs::read(&edited).unwrap()).unwrap();
        assert_eq!(saved["version"], 2);
        assert_eq!(saved["assets"].as_array().unwrap().len(), 1);
        assert_eq!(fs::read(&original).unwrap(), old);
        for invalid in [
            r#"{"version":1,"title":"Scene","source":"scene.html","assets":[]}"#,
            r#"{"version":1,"title":"Scene","source":"scene.html","assets":null}"#,
            r#"{"version":2,"title":"Scene","source":"scene.html"}"#,
            r#"{"version":2,"title":"Scene","source":"scene.html","assets":null}"#,
            r#"{"version":2,"title":"Scene","source":"scene.html","assets":["assets/style.css","ASSETS\\STYLE.CSS"]}"#,
            r#"{"version":2,"title":"Scene","source":"scene.html","assets":["ok.txt\nprivate.txt"]}"#,
        ] {
            fs::write(&original, invalid).unwrap();
            assert!(resolve(&original).is_err(), "accepted {invalid}");
        }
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
