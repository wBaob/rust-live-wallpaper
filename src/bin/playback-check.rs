//! Headless end-to-end check of mpv playback position while paused and resumed.
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../ipc.rs"]
mod ipc;
#[cfg(windows)]
mod test {
    use crate::ipc;
    use std::{
        fs::File,
        io::{self, Read, Write},
        os::windows::{io::AsRawHandle, process::CommandExt},
        process::{Child, Command, Stdio},
        thread,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;
    struct Player(Child);
    impl Drop for Player {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    struct Client {
        pipe: File,
        buffer: Vec<u8>,
        id: u64,
    }
    impl Client {
        fn request(&mut self, command: serde_json::Value) -> io::Result<serde_json::Value> {
            self.id += 1;
            writeln!(
                self.pipe,
                "{}",
                serde_json::json!({"command":command,"request_id":self.id})
            )?;
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let mut available = 0u32;
                let ok = unsafe {
                    PeekNamedPipe(
                        self.pipe.as_raw_handle().cast(),
                        std::ptr::null_mut(),
                        0,
                        std::ptr::null_mut(),
                        &mut available,
                        std::ptr::null_mut(),
                    )
                };
                if ok == 0 {
                    return Err(io::Error::last_os_error());
                }
                if available > 0 {
                    let mut buf = vec![0; (available as usize).min(8192)];
                    let n = self.pipe.read(&mut buf)?;
                    self.buffer.extend_from_slice(&buf[..n]);
                    if self.buffer.len() > 1024 * 1024 {
                        return Err(io::Error::other("response too large"));
                    }
                }
                while let Some(end) = self.buffer.iter().position(|&b| b == b'\n') {
                    let line = self.buffer.drain(..=end).collect::<Vec<_>>();
                    let response: serde_json::Value =
                        serde_json::from_slice(&line).map_err(io::Error::other)?;
                    if response["request_id"].as_u64() == Some(self.id) {
                        return Ok(response);
                    }
                }
                if Instant::now() >= deadline {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "mpv response timeout",
                    ));
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
        fn position(&mut self) -> io::Result<Option<f64>> {
            let r = self.request(serde_json::json!(["get_property", "playback-time"]))?;
            if r["error"] == "success" {
                Ok(r["data"].as_f64())
            } else {
                Ok(None)
            }
        }
    }
    fn set_pause(controller: &mut ipc::PauseController, target: bool) -> io::Result<()> {
        controller.set_target(Some(target));
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            controller.poll()?;
            if controller.confirmed() == Some(target) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "pause acknowledgement timeout",
                ));
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        let mut args = std::env::args_os().skip(1);
        let exe = args
            .next()
            .ok_or("Usage: playback-check <mpv.exe> <video>")?;
        let video = args
            .next()
            .ok_or("Usage: playback-check <mpv.exe> <video>")?;
        if args.next().is_some() {
            return Err("Too many arguments".into());
        }
        let (server, pipe) = ipc::connected_pair()?;
        let child = Command::new(exe)
            .args([
                "--no-config",
                "--vo=null",
                "--ao=null",
                "--input-ipc-client=fd://0",
                "--no-input-terminal",
                "--loop-file=inf",
                "--really-quiet",
            ])
            .arg("--")
            .arg(video)
            .creation_flags(0x08000000)
            .stdin(Stdio::from(server))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut player = Player(child);
        let mut controller = ipc::PauseController::new(pipe.try_clone()?)?;
        let mut client = Client {
            pipe,
            buffer: Vec::new(),
            id: 0,
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if client.position()?.is_some() {
                break;
            }
            if player.0.try_wait()?.is_some() {
                return Err("mpv exited before media was ready".into());
            }
            if Instant::now() >= deadline {
                return Err("media did not load".into());
            }
            thread::sleep(Duration::from_millis(50));
        }
        set_pause(&mut controller, true)?;
        let initial = client.position()?.ok_or("missing initial position")?;
        thread::sleep(Duration::from_millis(700));
        let paused = client.position()?.ok_or("missing paused position")?;
        set_pause(&mut controller, false)?;
        thread::sleep(Duration::from_millis(700));
        let resumed = client.position()?.ok_or("missing resumed position")?;
        let pause_delta = (paused - initial).abs();
        let resume_delta = resumed - paused;
        println!(
            "paused position delta: {pause_delta:.3}s; resumed position delta: {resume_delta:.3}s"
        );
        if pause_delta > 0.15 {
            return Err("position advanced while paused".into());
        }
        if resume_delta < 0.25 {
            return Err("position did not advance after resume".into());
        }
        Ok(())
    }
}
#[cfg(windows)]
fn main() {
    if let Err(e) = test::run() {
        eprintln!("Playback check failed: {e}");
        std::process::exit(1);
    }
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Windows required");
    std::process::exit(1);
}
