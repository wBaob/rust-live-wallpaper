//! Create a simple two-image wallpaper project without changing the source files.
#[cfg(windows)]
mod scene {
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

    fn image_extension(path: &Path) -> Result<String, String> {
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
        let mut input =
            File::open(source).map_err(|error| format!("Could not open image: {error}"))?;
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
    }
}

#[cfg(windows)]
fn main() {
    use std::{env, path::PathBuf};
    let args: Vec<_> = env::args_os().collect();
    if args.len() != 5 {
        eprintln!(
            "Usage: layered-scene <new-folder> <base-image> <overlay-image> <opacity-0-to-100>"
        );
        std::process::exit(2);
    }
    let opacity = args[4].to_str().and_then(|value| value.parse::<u8>().ok());
    let absolute = |value: &std::ffi::OsStr| -> std::io::Result<PathBuf> {
        let path = PathBuf::from(value);
        if path.is_absolute() {
            Ok(path)
        } else {
            Ok(env::current_dir()?.join(path))
        }
    };
    let result = (|| -> Result<PathBuf, String> {
        scene::create(
            &absolute(&args[1]).map_err(|e| e.to_string())?,
            &absolute(&args[2]).map_err(|e| e.to_string())?,
            &absolute(&args[3]).map_err(|e| e.to_string())?,
            opacity.ok_or("Opacity must be an integer from 0 to 100.")?,
        )
    })();
    match result {
        Ok(path) => println!("Created {}", path.display()),
        Err(error) => {
            eprintln!("Could not create layered scene: {error}");
            std::process::exit(1);
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Layered scenes are currently supported on Windows only.");
}
