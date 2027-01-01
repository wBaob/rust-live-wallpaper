use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};

const MAX_IMAGE_BYTES: u64 = 256 * 1024 * 1024;
static COUNTER: AtomicU64 = AtomicU64::new(0);

struct Stage {
    root: PathBuf,
    files: Vec<PathBuf>,
    published: bool,
}

impl Drop for Stage {
    fn drop(&mut self) {
        if !self.published {
            for file in &self.files {
                let _ = fs::remove_file(file);
            }
            let _ = fs::remove_dir(&self.root);
        }
    }
}

impl Stage {
    fn create(parent: &Path) -> io::Result<Self> {
        for _ in 0..32 {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let root = parent.join(format!(".rlwp-scene-{}-{n}.tmp", std::process::id()));
            match fs::create_dir(&root) {
                Ok(()) => {
                    return Ok(Self {
                        root,
                        files: Vec::new(),
                        published: false,
                    })
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other(
            "could not reserve a temporary scene folder",
        ))
    }

    fn create_file(&mut self, name: &str) -> io::Result<File> {
        let path = self.root.join(name);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        self.files.push(path);
        Ok(file)
    }

    fn write(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let mut file = self.create_file(name)?;
        file.write_all(bytes)?;
        file.sync_all()
    }
}

pub fn image_extension(path: &Path) -> Result<String, String> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .ok_or("Image needs a supported filename extension.")?
        .to_ascii_lowercase();
    if !matches!(
        extension.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp"
    ) {
        return Err("Images must use PNG, JPEG, GIF, WebP, or BMP filenames.".into());
    }
    Ok(extension)
}

fn copy_image(stage: &mut Stage, source: &Path, name: &str) -> Result<(), String> {
    let mut input = File::open(source).map_err(|error| format!("Could not open image: {error}"))?;
    let before = input
        .metadata()
        .map_err(|error| format!("Could not inspect image: {error}"))?;
    if !before.is_file() || before.len() > MAX_IMAGE_BYTES {
        return Err("Each image must be a regular file no larger than 256 MiB.".into());
    }
    let mut output = stage
        .create_file(name)
        .map_err(|error| format!("Could not create scene image: {error}"))?;
    let copied = io::copy(&mut (&mut input).take(MAX_IMAGE_BYTES + 1), &mut output)
        .map_err(|error| format!("Could not copy image: {error}"))?;
    let after = input
        .metadata()
        .map_err(|error| format!("Could not recheck image: {error}"))?;
    if copied != before.len()
        || after.len() != before.len()
        || after.modified().ok() != before.modified().ok()
    {
        return Err("An image changed while it was being copied; try again.".into());
    }
    output
        .sync_all()
        .map_err(|error| format!("Could not finish scene image: {error}"))
}

pub fn create(
    destination: &Path,
    base: &Path,
    overlay: &Path,
    opacity: u8,
) -> Result<PathBuf, String> {
    if opacity > 100 {
        return Err("Overlay opacity must be between 0 and 100.".into());
    }
    if !destination.is_absolute() || !base.is_absolute() || !overlay.is_absolute() {
        return Err("Scene and image paths must be absolute.".into());
    }
    let parent = destination
        .parent()
        .ok_or("Scene destination needs a parent folder.")?;
    let parent = parent
        .canonicalize()
        .map_err(|error| format!("Could not open destination folder: {error}"))?;
    let name = destination
        .file_name()
        .ok_or("Scene destination needs a folder name.")?;
    let destination = parent.join(name);
    let base_name = format!("base.{}", image_extension(base)?);
    let overlay_name = format!("overlay.{}", image_extension(overlay)?);
    let mut stage =
        Stage::create(&parent).map_err(|error| format!("Could not prepare scene: {error}"))?;
    copy_image(&mut stage, base, &base_name)?;
    copy_image(&mut stage, overlay, &overlay_name)?;
    let html = format!("<!doctype html>\n<html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><style>html,body{{margin:0;width:100%;height:100%;overflow:hidden;background:#000}}img{{position:absolute;top:0;left:0;width:100%;height:100%;object-fit:cover}}.overlay{{opacity:{opacity}%}}</style></head><body><img src=\"{base_name}\" alt=\"\"><img class=\"overlay\" src=\"{overlay_name}\" alt=\"\"></body></html>\n");
    stage
        .write("scene.html", html.as_bytes())
        .map_err(|error| format!("Could not write scene: {error}"))?;
    let descriptor = serde_json::to_vec_pretty(&serde_json::json!({"version":2,"title":"Layered scene","source":"scene.html","assets":[base_name,overlay_name]}))
        .map_err(|error| format!("Could not encode project: {error}"))?;
    stage
        .write("project.rlwp", &descriptor)
        .map_err(|error| format!("Could not write project: {error}"))?;
    let from: Vec<u16> = stage
        .root
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let to: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
        return Err(format!(
            "Could not publish scene; destination must not already exist: {}",
            io::Error::last_os_error()
        ));
    }
    stage.published = true;
    Ok(destination.join("project.rlwp"))
}

/// Create a numbered scene in an existing parent without replacing another folder.
pub fn create_in_parent(
    parent: &Path,
    base: &Path,
    overlay: &Path,
    opacity: u8,
) -> Result<PathBuf, String> {
    if !parent.is_absolute() {
        return Err("Choose an absolute destination folder.".into());
    }
    for number in 1..=256 {
        let destination = parent.join(format!("Layered scene {number}"));
        match destination.try_exists() {
            Ok(true) => continue,
            Ok(false) => return create(&destination, base, overlay, opacity),
            Err(error) => return Err(format!("Could not check destination: {error}")),
        }
    }
    Err("Could not find a free layered scene folder name.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> PathBuf {
        let number = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "layered-scene-test-{}-{number}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        root
    }

    #[test]
    fn creates_a_portable_project_without_touching_inputs() {
        let root = fixture();
        let base = root.join("base input.PNG");
        let overlay = root.join("overlay input.gif");
        fs::write(&base, b"base bytes").unwrap();
        fs::write(&overlay, b"overlay bytes").unwrap();
        let project = create(&root.join("new scene"), &base, &overlay, 42).unwrap();
        let folder = project.parent().unwrap();
        let descriptor: serde_json::Value =
            serde_json::from_slice(&fs::read(&project).unwrap()).unwrap();
        assert_eq!(
            descriptor,
            serde_json::json!({"version":2,"title":"Layered scene","source":"scene.html","assets":["base.png","overlay.gif"]})
        );
        let html = fs::read_to_string(folder.join("scene.html")).unwrap();
        assert!(html.contains("opacity:42%"));
        assert!(html.contains("src=\"base.png\""));
        assert!(html.contains("src=\"overlay.gif\""));
        assert_eq!(fs::read(folder.join("base.png")).unwrap(), b"base bytes");
        assert_eq!(
            fs::read(folder.join("overlay.gif")).unwrap(),
            b"overlay bytes"
        );
        assert_eq!(fs::read(&base).unwrap(), b"base bytes");
        assert_eq!(fs::read(&overlay).unwrap(), b"overlay bytes");
        assert!(create(&root.join("new scene"), &base, &overlay, 10).is_err());
        assert_eq!(
            fs::read(&project).unwrap(),
            serde_json::to_vec_pretty(&descriptor).unwrap()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_bad_inputs_without_leaving_a_scene() {
        let root = fixture();
        let base = root.join("base.png");
        let missing = root.join("missing.png");
        fs::write(&base, b"base").unwrap();
        let output = root.join("scene");
        assert!(create(&output, &base, &missing, 50).is_err());
        assert!(create(&output, &base, &base, 101).is_err());
        assert!(create(&output, &base, &root.join("bad.html"), 50).is_err());
        assert!(!output.exists());
        let names: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn numbered_scene_keeps_existing_folder_and_uses_next_name() {
        let root = fixture();
        let base = root.join("base.png");
        let overlay = root.join("overlay.png");
        fs::write(&base, b"base").unwrap();
        fs::write(&overlay, b"overlay").unwrap();
        let existing = root.join("Layered scene 1");
        fs::create_dir(&existing).unwrap();
        fs::write(existing.join("keep.txt"), b"keep").unwrap();
        let created = create_in_parent(&root, &base, &overlay, 50).unwrap();
        assert_eq!(
            created,
            root.join("Layered scene 2")
                .canonicalize()
                .unwrap()
                .join("project.rlwp")
        );
        assert_eq!(fs::read(existing.join("keep.txt")).unwrap(), b"keep");
        fs::remove_dir_all(root).unwrap();
    }
}
