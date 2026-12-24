//! Resolve user-entered paths before launching and saving them.
use std::{
    io,
    path::{Path, PathBuf},
};

pub fn absolute_input(path: &Path) -> io::Result<PathBuf> {
    std::path::absolute(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_are_resolved_before_saving() {
        let input = Path::new(r"examples\wallpaper.mp4");
        let resolved = absolute_input(input).unwrap();
        assert!(resolved.is_absolute());
        assert_eq!(resolved, std::env::current_dir().unwrap().join(input));
        assert_eq!(absolute_input(&resolved).unwrap(), resolved);
        assert!(absolute_input(Path::new("")).is_err());
    }

    #[test]
    fn saved_absolute_path_is_accessible_from_another_working_directory() {
        use crate::{
            fit::Fit,
            settings::{self, Assignment, Settings},
        };
        use std::{
            fs,
            process::Command,
            time::{SystemTime, UNIX_EPOCH},
        };
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "rust-wallpaper-path-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        let other = root.join("other");
        fs::create_dir(&other).unwrap();
        let media = root.join("wallpaper.mp4");
        fs::write(&media, b"fixture").unwrap();
        let resolved = absolute_input(&media).unwrap();
        let config = root.join("settings.json");
        settings::save(
            &config,
            &Settings {
                mpv: resolved.clone(),
                media: resolved.clone(),
                assignments: vec![Assignment {
                    monitor: None,
                    media: resolved,
                    fit: Fit::default(),
                }],
                ..Settings::default()
            },
        )
        .unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "paths::tests::child_loads_saved_path",
                "--nocapture",
            ])
            .env("RUST_WALLPAPER_TEST_SETTINGS", &config)
            .current_dir(&other)
            .status()
            .unwrap();
        assert!(status.success());
        fs::remove_file(config).unwrap();
        fs::remove_file(media).unwrap();
        fs::remove_dir(other).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn child_loads_saved_path() {
        let Some(config) = std::env::var_os("RUST_WALLPAPER_TEST_SETTINGS") else {
            return;
        };
        let saved = crate::settings::load(Path::new(&config)).unwrap().unwrap();
        assert!(saved.assignments[0].media.is_absolute());
        assert!(saved.assignments[0].media.is_file());
    }
}
