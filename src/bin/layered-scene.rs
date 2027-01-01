//! Create a simple two-image wallpaper project without changing the source files.
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../layered_scene.rs"]
mod scene;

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
