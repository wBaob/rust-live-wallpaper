//! Export an explicit set of local project files into a new directory.
use crate::{project, settings};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};

const MAX_FILES: usize = 512;
const MAX_BYTES: u64 = 8 * 1024 * 1024 * 1024;
static COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy)]
struct Limits {
    files: usize,
    bytes: u64,
}

struct Stage {
    root: PathBuf,
    files: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
    published: bool,
}
impl Stage {
    fn create(parent: &Path) -> io::Result<Self> {
        for _ in 0..32 {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let root = parent.join(format!(".rlwp-export-{}-{n}.tmp", std::process::id()));
            match fs::create_dir(&root) {
                Ok(()) => {
                    return Ok(Self {
                        root,
                        files: Vec::new(),
                        dirs: Vec::new(),
                        published: false,
                    })
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other(
            "could not reserve a temporary export folder",
        ))
    }
    fn destination(&mut self, relative: &Path) -> io::Result<PathBuf> {
        let mut directory = self.root.clone();
        if let Some(parent) = relative.parent() {
            for component in parent.components() {
                let Component::Normal(part) = component else {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "invalid export path",
                    ));
                };
                directory.push(part);
                match fs::create_dir(&directory) {
                    Ok(()) => self.dirs.push(directory.clone()),
                    Err(error)
                        if error.kind() == io::ErrorKind::AlreadyExists
                            && fs::symlink_metadata(&directory)?.file_type().is_dir() => {}
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(self.root.join(relative))
    }
    fn cleanup(&mut self) -> bool {
        if self.published {
            return true;
        }
        for path in self.files.iter().rev() {
            let _ = fs::remove_file(path);
        }
        for path in self.dirs.iter().rev() {
            let _ = fs::remove_dir(path);
        }
        let _ = fs::remove_dir(&self.root);
        !self.root.exists()
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = self.cleanup();
    }
}

/// Export the source and only the explicitly listed additional files.
pub fn export(
    base: &Path,
    title: &str,
    source: &str,
    assets: &str,
    parent: &Path,
    cancelled: &AtomicBool,
) -> Result<PathBuf, String> {
    export_bounded(
        base,
        title,
        source,
        assets,
        parent,
        Limits {
            files: MAX_FILES,
            bytes: MAX_BYTES,
        },
        || cancelled.load(Ordering::Relaxed),
    )
}

fn export_bounded(
    base: &Path,
    title: &str,
    source: &str,
    assets: &str,
    parent: &Path,
    limits: Limits,
    cancelled: impl Fn() -> bool,
) -> Result<PathBuf, String> {
    if cancelled() {
        return Err("Export canceled.".into());
    }
    let (descriptor, paths) = project::prepare_export(base, title, source, assets)?;
    let project_folder = base.parent().ok_or("Project folder is unavailable.")?;
    let project_root = project_folder
        .canonicalize()
        .map_err(|e| format!("Could not open project folder: {e}"))?;
    if !parent.is_absolute() {
        return Err("Choose an absolute export folder.".into());
    }
    let resolved_parent = parent
        .canonicalize()
        .map_err(|e| format!("Could not open export folder: {e}"))?;
    if !resolved_parent.is_dir() {
        return Err("Choose an existing export folder.".into());
    }
    let output_parent = parent.to_path_buf();
    if paths.len() > limits.files {
        return Err(format!("Export is limited to {} files.", limits.files));
    }
    let mut inputs = Vec::with_capacity(paths.len());
    let mut expected = 0u64;
    for relative in paths {
        if cancelled() {
            return Err("Export canceled.".into());
        }
        if relative.components().next().is_some_and(|component| {
            settings::same_library_entry(
                Path::new(component.as_os_str()),
                Path::new("project.rlwp"),
            )
        }) {
            return Err("An asset conflicts with the exported project file.".into());
        }
        let input = project_folder.join(&relative);
        let canonical = input
            .canonicalize()
            .map_err(|e| format!("Asset {} is unavailable: {e}", relative.display()))?;
        if !canonical.starts_with(&project_root) {
            return Err(format!(
                "Asset {} must be a file inside the project folder.",
                relative.display()
            ));
        }
        let file = File::open(&input)
            .map_err(|e| format!("Could not open asset {}: {e}", relative.display()))?;
        let opened = project::opened_file_path(&file)
            .map_err(|e| format!("Could not verify asset {}: {e}", relative.display()))?;
        let metadata = file
            .metadata()
            .map_err(|e| format!("Could not inspect asset {}: {e}", relative.display()))?;
        if !opened.starts_with(&project_root) || !metadata.is_file() {
            return Err(format!(
                "Asset {} must be a file inside the project folder.",
                relative.display()
            ));
        }
        expected = expected
            .checked_add(metadata.len())
            .ok_or("Export is too large.")?;
        if expected > limits.bytes {
            return Err(format!("Export exceeds the {} byte limit.", limits.bytes));
        }
        inputs.push((relative, file, metadata.len(), metadata.last_write_time()));
    }
    let mut stage =
        Stage::create(&output_parent).map_err(|e| format!("Could not prepare export: {e}"))?;
    let outcome = (|| -> Result<PathBuf, String> {
        let mut total = 0u64;
        let mut buffer = [0u8; 65536];
        for (relative, mut input, expected_size, expected_write_time) in inputs {
            if cancelled() {
                return Err("Export canceled.".into());
            }
            let destination = stage
                .destination(&relative)
                .map_err(|e| format!("Could not create export folder: {e}"))?;
            let mut output = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&destination)
                .map_err(|e| format!("Could not create exported file: {e}"))?;
            stage.files.push(destination);
            let mut copied = 0u64;
            loop {
                if cancelled() {
                    return Err("Export canceled.".into());
                }
                let read = input
                    .read(&mut buffer)
                    .map_err(|e| format!("Could not read asset: {e}"))?;
                if read == 0 {
                    break;
                }
                copied = copied
                    .checked_add(read as u64)
                    .ok_or("Export is too large.")?;
                total = total
                    .checked_add(read as u64)
                    .ok_or("Export is too large.")?;
                if total > limits.bytes {
                    return Err(format!("Export exceeds the {} byte limit.", limits.bytes));
                }
                output
                    .write_all(&buffer[..read])
                    .map_err(|e| format!("Could not write exported file: {e}"))?;
            }
            let after = input
                .metadata()
                .map_err(|e| format!("Could not recheck asset {}: {e}", relative.display()))?;
            if copied != expected_size
                || after.len() != expected_size
                || after.last_write_time() != expected_write_time
            {
                return Err(format!(
                    "Asset {} changed during export; try again.",
                    relative.display()
                ));
            }
            output
                .sync_all()
                .map_err(|e| format!("Could not finish exported file: {e}"))?;
        }
        if cancelled() {
            return Err("Export canceled.".into());
        }
        let manifest = stage.root.join("project.rlwp");
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&manifest)
            .map_err(|e| format!("Could not create exported project: {e}"))?;
        stage.files.push(manifest);
        output
            .write_all(&descriptor)
            .and_then(|_| output.sync_all())
            .map_err(|e| format!("Could not finish exported project: {e}"))?;
        drop(output);
        if cancelled() {
            return Err("Export canceled.".into());
        }
        let stem = base.file_stem().ok_or("Project filename is unavailable.")?;
        for number in 1..=256 {
            let mut name = stem.to_os_string();
            name.push(format!(".export-{number}"));
            let destination = output_parent.join(name);
            if destination.exists() {
                continue;
            }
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
            if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } != 0 {
                stage.published = true;
                return Ok(destination);
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::AlreadyExists && !destination.exists() {
                return Err(format!("Could not publish export: {error}"));
            }
        }
        Err("Could not find a free export folder name.".into())
    })();
    match outcome {
        Ok(path) => Ok(path),
        Err(error) => {
            let cleaned = stage.cleanup();
            if cleaned {
                Err(error)
            } else {
                Err(format!(
                    "{error} Temporary files may remain in {}.",
                    stage.root.display()
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn fixture() -> (PathBuf, PathBuf, PathBuf) {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let base =
            std::env::temp_dir().join(format!("wallpaper-export-test-{}-{n}", std::process::id()));
        let project_dir = base.join("original");
        let output = base.join("output");
        fs::create_dir_all(project_dir.join("assets")).unwrap();
        fs::create_dir(&output).unwrap();
        fs::write(
            project_dir.join("scene.html"),
            b"<link rel=stylesheet href=assets/style.css>",
        )
        .unwrap();
        fs::write(project_dir.join("assets/style.css"), b"body { color: red }").unwrap();
        fs::write(project_dir.join("secret.txt"), b"do not copy").unwrap();
        let project = project_dir.join("scene.rlwp");
        fs::write(
            &project,
            br#"{"version":1,"title":"Scene","source":"scene.html"}"#,
        )
        .unwrap();
        (base, project, output)
    }

    #[test]
    fn exports_only_explicit_files_and_keeps_existing_exports() {
        let (base, project, output) = fixture();
        let first = export(
            &project,
            "Scene",
            "scene.html",
            "assets/style.css\nASSETS\\STYLE.CSS",
            &output,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(
            fs::read(first.join("scene.html")).unwrap(),
            b"<link rel=stylesheet href=assets/style.css>"
        );
        assert_eq!(
            fs::read(first.join("assets/style.css")).unwrap(),
            b"body { color: red }"
        );
        assert!(!first.join("secret.txt").exists());
        assert_eq!(
            project::resolve(&first.join("project.rlwp")).unwrap(),
            first.join("scene.html")
        );
        let imported = project::prepare_import(&first, &AtomicBool::new(false)).unwrap();
        assert_eq!(imported.project, first.join("project.rlwp"));
        assert!(imported.html);
        assert!(!imported.inspection.has_problems());
        let second = export(
            &project,
            "Other",
            "scene.html",
            "",
            &output,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_ne!(first, second);
        assert!(first.join("assets/style.css").exists());
        assert!(!second.join("assets/style.css").exists());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn exported_asset_list_can_be_reloaded_and_exported_again() {
        let (base, project, output) = fixture();
        let first = export(
            &project,
            "Scene",
            "scene.html",
            "assets/style.css",
            &output,
            &AtomicBool::new(false),
        )
        .unwrap();
        let exported_project = first.join("project.rlwp");
        let (title, source, assets) = project::read_for_edit(&exported_project).unwrap();
        assert_eq!(assets, "assets/style.css");
        fs::remove_dir_all(project.parent().unwrap()).unwrap();
        let second = export(
            &exported_project,
            &title,
            &source,
            &assets,
            &output,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(
            fs::read(second.join("assets/style.css")).unwrap(),
            b"body { color: red }"
        );
        assert_eq!(
            project::resolve(&second.join("project.rlwp")).unwrap(),
            second.join("scene.html")
        );
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn missing_extra_asset_allows_opening_but_blocks_export() {
        let (base, project, output) = fixture();
        let edited =
            project::save_edited_copy(&project, "Scene", "scene.html", "assets/missing.css")
                .unwrap();
        assert_eq!(
            project::resolve(&edited).unwrap(),
            project.parent().unwrap().join("scene.html")
        );
        let (title, source, assets) = project::read_for_edit(&edited).unwrap();
        let result = export(
            &edited,
            &title,
            &source,
            &assets,
            &output,
            &AtomicBool::new(false),
        );
        assert!(result.unwrap_err().contains("unavailable"));
        assert_eq!(fs::read_dir(&output).unwrap().count(), 0);
        assert!(edited.is_file());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn rejects_invalid_paths_limits_and_reserved_name_without_creating_output() {
        let (base, project, output) = fixture();
        let small = Limits {
            files: 2,
            bytes: 10,
        };
        for assets in [
            "../secret.txt",
            "C:/secret.txt",
            "project.rlwp",
            "assets/missing.css",
        ] {
            assert!(export(
                &project,
                "Scene",
                "scene.html",
                assets,
                &output,
                &AtomicBool::new(false)
            )
            .is_err());
        }
        assert!(
            export_bounded(&project, "Scene", "scene.html", "", &output, small, || {
                false
            })
            .is_err()
        );
        assert!(export_bounded(
            &project,
            "Scene",
            "scene.html",
            "assets/style.css",
            &output,
            Limits {
                files: 1,
                bytes: 1000
            },
            || false
        )
        .is_err());
        assert_eq!(fs::read_dir(&output).unwrap().count(), 0);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn rejects_a_folder_that_would_conflict_with_the_exported_descriptor() {
        let (base, project, output) = fixture();
        let reserved = project.parent().unwrap().join("project.rlwp");
        fs::create_dir(&reserved).unwrap();
        fs::write(reserved.join("scene.html"), b"scene").unwrap();
        fs::write(reserved.join("style.css"), b"style").unwrap();
        for (source, assets) in [
            ("project.rlwp/scene.html", ""),
            ("scene.html", "PROJECT.RLWP/style.css"),
        ] {
            let error = export(
                &project,
                "Scene",
                source,
                assets,
                &output,
                &AtomicBool::new(false),
            )
            .unwrap_err();
            assert!(error.contains("conflicts with the exported project file"));
            assert_eq!(fs::read_dir(&output).unwrap().count(), 0);
        }
        assert_eq!(fs::read(reserved.join("scene.html")).unwrap(), b"scene");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn cancellation_after_copy_begins_leaves_no_export_or_partial_folder() {
        let (base, project, output) = fixture();
        let checks = Cell::new(0);
        let error = export_bounded(
            &project,
            "Scene",
            "scene.html",
            "assets/style.css",
            &output,
            Limits {
                files: 10,
                bytes: 1000,
            },
            || {
                checks.set(checks.get() + 1);
                checks.get() >= 7
            },
        )
        .unwrap_err();
        assert!(error.contains("canceled"));
        assert!(checks.get() >= 7);
        assert_eq!(fs::read_dir(&output).unwrap().count(), 0);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn exports_at_the_file_count_limit() {
        let (base, project, output) = fixture();
        let folder = project.parent().unwrap();
        let mut assets = String::new();
        for index in 0..(MAX_FILES - 1) {
            let name = format!("asset-{index:03}.txt");
            fs::write(folder.join(&name), b"x").unwrap();
            assets.push_str(&name);
            assets.push('\n');
        }
        let started = std::time::Instant::now();
        let result = export(
            &project,
            "Scene",
            "scene.html",
            &assets,
            &output,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(fs::read_dir(&result).unwrap().count(), MAX_FILES + 1);
        println!(
            "Synthetic export of {MAX_FILES} small files completed in {:?}",
            started.elapsed()
        );
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn simultaneous_exports_do_not_replace_each_other() {
        use std::sync::{Arc, Barrier};
        let (base, project, output) = fixture();
        let barrier = Arc::new(Barrier::new(3));
        let workers: Vec<_> = (0..2)
            .map(|_| {
                let barrier = Arc::clone(&barrier);
                let project = project.clone();
                let output = output.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    export(
                        &project,
                        "Scene",
                        "scene.html",
                        "",
                        &output,
                        &AtomicBool::new(false),
                    )
                })
            })
            .collect();
        barrier.wait();
        let paths: Vec<_> = workers
            .into_iter()
            .map(|worker| worker.join().unwrap().unwrap())
            .collect();
        assert_ne!(paths[0], paths[1]);
        assert!(paths.iter().all(|path| path.join("project.rlwp").is_file()));
        assert_eq!(fs::read_dir(&output).unwrap().count(), 2);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn streaming_limit_still_applies_if_an_input_grows_after_inspection() {
        let (base, project, output) = fixture();
        let source = project.parent().unwrap().join("scene.html");
        let checks = Cell::new(0);
        let result = export_bounded(
            &project,
            "Scene",
            "scene.html",
            "",
            &output,
            Limits {
                files: 10,
                bytes: 50,
            },
            || {
                checks.set(checks.get() + 1);
                if checks.get() == 4 {
                    fs::write(&source, vec![b'x'; 100]).unwrap();
                }
                false
            },
        );
        assert!(result.unwrap_err().contains("limit"));
        assert_eq!(fs::read_dir(&output).unwrap().count(), 0);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn changing_a_junction_after_validation_does_not_change_the_open_file() {
        use std::{os::windows::process::CommandExt, process::Command};
        let (base, project, output) = fixture();
        let inside = project.parent().unwrap().join("inside");
        let outside = base.join("outside");
        fs::create_dir(&inside).unwrap();
        fs::create_dir(&outside).unwrap();
        fs::write(inside.join("asset.txt"), b"inside").unwrap();
        fs::write(outside.join("asset.txt"), b"private outside").unwrap();
        let link = project.parent().unwrap().join("linked");
        let make_link = |target: &Path| {
            Command::new("cmd.exe")
                .args(["/C", "mklink", "/J"])
                .arg(&link)
                .arg(target)
                .creation_flags(0x08000000)
                .status()
                .unwrap()
                .success()
        };
        assert!(make_link(&inside));
        let checks = Cell::new(0);
        let exported = export_bounded(
            &project,
            "Scene",
            "scene.html",
            "linked/asset.txt",
            &output,
            Limits {
                files: 10,
                bytes: 1000,
            },
            || {
                checks.set(checks.get() + 1);
                if checks.get() == 4 {
                    fs::remove_dir(&link).unwrap();
                    assert!(make_link(&outside));
                }
                false
            },
        )
        .unwrap();
        assert_eq!(
            fs::read(exported.join("linked/asset.txt")).unwrap(),
            b"inside"
        );
        fs::remove_dir(link).unwrap();
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn changed_input_is_not_published_even_below_the_size_limit() {
        let (base, project, output) = fixture();
        let source = project.parent().unwrap().join("scene.html");
        let checks = Cell::new(0);
        let result = export_bounded(
            &project,
            "Scene",
            "scene.html",
            "",
            &output,
            Limits {
                files: 10,
                bytes: 1000,
            },
            || {
                checks.set(checks.get() + 1);
                if checks.get() == 4 {
                    fs::write(&source, b"changed content").unwrap();
                }
                false
            },
        );
        assert!(result.unwrap_err().contains("changed during export"));
        assert_eq!(fs::read_dir(&output).unwrap().count(), 0);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn same_length_input_with_changed_timestamp_is_not_published() {
        use std::time::{Duration, SystemTime};
        let (base, project, output) = fixture();
        let source = project.parent().unwrap().join("scene.html");
        let size = fs::metadata(&source).unwrap().len() as usize;
        let checks = Cell::new(0);
        let result = export_bounded(
            &project,
            "Scene",
            "scene.html",
            "",
            &output,
            Limits {
                files: 10,
                bytes: 1000,
            },
            || {
                checks.set(checks.get() + 1);
                if checks.get() == 4 {
                    fs::write(&source, vec![b'x'; size]).unwrap();
                    let file = OpenOptions::new().write(true).open(&source).unwrap();
                    file.set_times(
                        fs::FileTimes::new()
                            .set_modified(SystemTime::now() + Duration::from_secs(60)),
                    )
                    .unwrap();
                }
                false
            },
        );
        assert!(result.unwrap_err().contains("changed during export"));
        assert_eq!(fs::read_dir(&output).unwrap().count(), 0);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn modification_between_copy_blocks_does_not_publish_partial_export() {
        use std::time::{Duration, SystemTime};
        let (base, project, output) = fixture();
        let source = project.parent().unwrap().join("scene.html");
        fs::write(&source, vec![b'a'; 131072]).unwrap();
        let checks = Cell::new(0);
        let result = export_bounded(
            &project,
            "Scene",
            "scene.html",
            "",
            &output,
            Limits {
                files: 10,
                bytes: 1024 * 1024,
            },
            || {
                checks.set(checks.get() + 1);
                if checks.get() == 5 {
                    fs::write(&source, vec![b'b'; 131072]).unwrap();
                    let file = OpenOptions::new().write(true).open(&source).unwrap();
                    file.set_times(
                        fs::FileTimes::new()
                            .set_modified(SystemTime::now() + Duration::from_secs(60)),
                    )
                    .unwrap();
                }
                false
            },
        );
        assert!(result.unwrap_err().contains("changed during export"));
        assert_eq!(fs::read_dir(&output).unwrap().count(), 0);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn rejects_junction_to_file_outside_project() {
        use std::{os::windows::process::CommandExt, process::Command};
        let (base, project, output) = fixture();
        let outside = base.join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("private.css"), b"private").unwrap();
        let link = project.parent().unwrap().join("linked");
        let status = Command::new("cmd.exe")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .creation_flags(0x08000000)
            .status()
            .unwrap();
        assert!(status.success());
        assert!(export(
            &project,
            "Scene",
            "scene.html",
            "linked/private.css",
            &output,
            &AtomicBool::new(false)
        )
        .is_err());
        assert_eq!(fs::read_dir(&output).unwrap().count(), 0);
        fs::remove_dir(link).unwrap();
        fs::remove_dir_all(base).unwrap();
    }
}
