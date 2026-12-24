//! Headless mpv IPC check; does not manipulate desktop windows.
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../ipc.rs"]
mod ipc;
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };
    struct Player(std::process::Child);
    impl Drop for Player {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut args = std::env::args_os().skip(1);
    let mpv = args
        .next()
        .ok_or("Usage: ipc-probe <mpv.exe> [media-file [--exit-on-error]]")?;
    let media = args.next();
    let exit_on_error = match args.next() {
        None => false,
        Some(option) if option == "--exit-on-error" && media.is_some() => true,
        _ => return Err("Usage: ipc-probe <mpv.exe> [media-file [--exit-on-error]]".into()),
    };
    if args.next().is_some() {
        return Err("Usage: ipc-probe <mpv.exe> [media-file [--exit-on-error]]".into());
    }
    let (server, client) = ipc::connected_pair()?;
    let mut controller = ipc::PauseController::new(client)?;
    let mut command = Command::new(mpv);
    command
        .args([
            "--no-config",
            if exit_on_error {
                "--idle=no"
            } else {
                "--idle=yes"
            },
            "--vo=null",
            "--ao=null",
            "--input-ipc-client=fd://0",
            "--no-input-terminal",
            "--really-quiet",
        ])
        .creation_flags(0x08000000)
        .stdin(Stdio::from(server))
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let expect_media = media.is_some();
    if expect_media {
        controller.require_video();
    }
    if let Some(media) = media {
        command.arg("--").arg(media);
    }
    let child = command.spawn()?;
    let mut player = Player(child);
    if expect_media {
        let deadline = Instant::now() + Duration::from_secs(5);
        while controller.video_selected().is_none() {
            controller.poll()?;
            if player.0.try_wait()?.is_some() {
                return Err("mpv exited before loading media".into());
            }
            if Instant::now() >= deadline {
                return Err("Timed out waiting for media to load".into());
            }
            thread::sleep(Duration::from_millis(20));
        }
        if controller.video_selected() != Some(true) {
            return Err("Media has no selected video track".into());
        }
        println!("mpv reported a selected video track");
    }
    for value in [true, false, true, false] {
        controller.set_target(Some(value));
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            controller.poll()?;
            if controller.confirmed() == Some(value) {
                println!("mpv acknowledged pause={value}");
                break;
            }
            if player.0.try_wait()?.is_some() {
                return Err("mpv exited before acknowledgement".into());
            }
            if Instant::now() >= deadline {
                return Err("Timed out waiting for mpv".into());
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Windows required");
    std::process::exit(1);
}
