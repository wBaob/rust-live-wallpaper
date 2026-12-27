//! Headless end-to-end check of mpv playback position while paused and resumed.
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../ipc.rs"]
mod ipc;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../manual.rs"]
mod manual;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../power.rs"]
mod power;
#[cfg(windows)]
mod test {
    use crate::{ipc, manual, power};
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
    fn apply_manual(
        sender: &manual::Sender,
        listener: &manual::Listener,
        controller: &mut ipc::PauseController,
        requested: bool,
        automatic: Option<bool>,
        expected: bool,
    ) -> io::Result<()> {
        sender.set(requested)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if listener.paused() == requested {
                controller.set_target(power::combine(automatic, Some(listener.paused())));
                controller.poll()?;
                if controller.confirmed() == Some(expected) {
                    return Ok(());
                }
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "manual pause acknowledgement timeout",
                ));
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
    pub fn manual_helper() -> io::Result<()> {
        let listener = manual::Listener::start(io::stdin(), false, 0)?;
        let deadline = Instant::now() + Duration::from_secs(10);
        for expected in [true, false] {
            while listener.paused() != expected {
                if Instant::now() >= deadline {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "manual helper timed out",
                    ));
                }
                thread::sleep(Duration::from_millis(5));
            }
            let mut output = io::stdout().lock();
            output.write_all(if expected { b"P" } else { b"R" })?;
            output.flush()?;
        }
        for expected in [25, 0] {
            while listener.volume() != expected {
                if Instant::now() >= deadline {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "volume helper timed out",
                    ));
                }
                thread::sleep(Duration::from_millis(5));
            }
            let mut output = io::stdout().lock();
            output.write_all(&[128 + expected])?;
            output.flush()?;
        }
        Ok(())
    }
    fn verify_process_transport() -> Result<(), Box<dyn std::error::Error>> {
        let child = Command::new(std::env::current_exe()?)
            .arg("--manual-transport-helper")
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut process = Player(child);
        let input = process.0.stdin.take().ok_or("missing helper input")?;
        let mut output = process.0.stdout.take().ok_or("missing helper output")?;
        let sender = manual::Sender::start(input, false, 0)?;
        let (send, receive) = std::sync::mpsc::channel();
        thread::spawn(move || {
            for _ in 0..4 {
                let mut byte = [0u8];
                if output.read_exact(&mut byte).is_err() || send.send(byte[0]).is_err() {
                    break;
                }
            }
        });
        sender.set(true)?;
        if receive.recv_timeout(Duration::from_secs(5))? != b'P' {
            return Err("manual pause transport failed".into());
        }
        sender.set(false)?;
        if receive.recv_timeout(Duration::from_secs(5))? != b'R' {
            return Err("manual resume transport failed".into());
        }
        for expected in [25, 0] {
            sender.set_volume(expected)?;
            if receive.recv_timeout(Duration::from_secs(5))? != 128 + expected {
                return Err("volume transport failed".into());
            }
        }
        Ok(())
    }
    pub fn fps_probe() -> Result<(), Box<dyn std::error::Error>> {
        if std::env::var("GITHUB_ACTIONS").as_deref() != Ok("true")
            || std::env::var("RUNNER_ENVIRONMENT").as_deref() != Ok("github-hosted")
        {
            return Err("FPS experiment requires an isolated GitHub-hosted runner".into());
        }
        let mut args = std::env::args_os().skip(2);
        let exe = args.next().ok_or("missing mpv path")?;
        let video = args.next().ok_or("missing video path")?;
        let slow_video = args.next().ok_or("missing low-frame-rate video path")?;
        if args.next().is_some() {
            return Err("unexpected argument".into());
        }
        fps_probe_file(&exe, &video, "10fps")?;
        fps_probe_file(&exe, &slow_video, "2fps")?;
        Ok(())
    }
    fn fps_probe_file(
        exe: &std::ffi::OsStr,
        video: &std::ffi::OsStr,
        source: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        for filtered in [false, true] {
            let (server, pipe) = ipc::connected_pair()?;
            let mut command = Command::new(exe);
            command.args([
                "--no-config",
                "--vo=null",
                "--audio=no",
                "--hwdec=no",
                "--loop-file=inf",
                "--input-ipc-client=fd://0",
                "--no-input-terminal",
                "--really-quiet",
            ]);
            if filtered {
                // Permit the first frame after timestamps move backwards at a loop boundary.
                // This is an experiment, not a production frame limiter.
                command.arg("--vf=lavfi=[select='isnan(prev_selected_t)+lt(t,prev_selected_t)+gte(t-prev_selected_t,0.199)']");
            }
            let child = command
                .arg("--")
                .arg(video)
                .creation_flags(0x08000000)
                .stdin(Stdio::from(server))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            let mut player = Player(child);
            let mut client = Client {
                pipe,
                buffer: Vec::new(),
                id: 0,
            };
            let deadline = Instant::now() + Duration::from_secs(7);
            let mut previous = None;
            let mut loops = 0;
            let mut last_loop = None;
            let mut loop_intervals = Vec::new();
            let mut samples = Vec::new();
            while Instant::now() < deadline {
                if player.0.try_wait()?.is_some() {
                    return Err(format!("mpv exited in filtered={filtered} experiment").into());
                }
                if let Some(position) = client.position()? {
                    if previous.is_some_and(|last| position + 0.5 < last) {
                        loops += 1;
                        let now = Instant::now();
                        if let Some(last) = last_loop {
                            loop_intervals.push(now.duration_since(last).as_secs_f64());
                        }
                        last_loop = Some(now);
                    }
                    previous = Some(position);
                    let response =
                        client.request(serde_json::json!(["get_property", "estimated-vf-fps"]))?;
                    if let Some(fps) = response["data"]
                        .as_f64()
                        .filter(|v| v.is_finite() && *v > 0.0)
                    {
                        samples.push(fps);
                    }
                }
                thread::sleep(Duration::from_millis(137));
            }
            samples.sort_by(f64::total_cmp);
            let median = samples.get(samples.len() / 2).copied();
            loop_intervals.sort_by(f64::total_cmp);
            let median_loop = loop_intervals.get(loop_intervals.len() / 2).copied();
            println!("FPS experiment: source={source}; filtered={filtered}; samples={}; median={median:?}; observedLoops={loops}; medianLoopSeconds={median_loop:?}", samples.len());
        }
        Ok(())
    }
    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        let mut args = std::env::args_os().skip(1);
        let exe = args
            .next()
            .ok_or("Usage: playback-check <mpv.exe> <video> [audio-file]")?;
        let video = args
            .next()
            .ok_or("Usage: playback-check <mpv.exe> <video> [audio-file]")?;
        let audio = args.next();
        if args.next().is_some() {
            return Err("Too many arguments".into());
        }
        verify_process_transport()?;
        let (server, pipe) = ipc::connected_pair()?;
        let mut command = Command::new(exe);
        command.args([
            "--no-config",
            "--pause=yes",
            "--vo=null",
            "--ao=null",
            "--volume=0",
            "--input-ipc-client=fd://0",
            "--no-input-terminal",
            "--loop-file=inf",
            "--image-display-duration=inf",
            "--really-quiet",
        ]);
        if let Some(path) = &audio {
            let mut argument = std::ffi::OsString::from("--audio-file=");
            argument.push(path);
            command.arg(argument);
        }
        let child = command
            .arg("--")
            .arg(video)
            .creation_flags(0x08000000)
            .stdin(Stdio::from(server))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut player = Player(child);
        let mut controller = ipc::PauseController::new(pipe.try_clone()?)?;
        let (manual_read, manual_write) = io::pipe()?;
        let listener = manual::Listener::start(manual_read, true, 0)?;
        let sender = manual::Sender::start(manual_write, true, 0)?;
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
        if audio.is_some() {
            let track = client.request(serde_json::json!([
                "get_property",
                "current-tracks/audio/type"
            ]))?;
            if track["error"] != "success" || track["data"] != "audio" {
                return Err("mpv did not select the supplied audio track".into());
            }
        }
        for requested in [25, 0, 100, 0] {
            sender.set_volume(requested)?;
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                if listener.volume() == requested {
                    controller.set_volume(listener.volume());
                    controller.poll()?;
                    if controller.confirmed_volume() == Some(requested) {
                        break;
                    }
                }
                if Instant::now() >= deadline {
                    return Err("volume acknowledgement timeout".into());
                }
                thread::sleep(Duration::from_millis(10));
            }
            let actual = client.request(serde_json::json!(["get_property", "volume"]))?;
            if actual["error"] != "success" || actual["data"].as_f64() != Some(f64::from(requested))
            {
                return Err("mpv volume did not match the requested value".into());
            }
        }
        println!("volume control: 25, 0, 100, 0 acknowledged and read back (null audio output)");
        apply_manual(&sender, &listener, &mut controller, true, Some(false), true)?;
        let initial = client.position()?.ok_or("missing initial position")?;
        thread::sleep(Duration::from_millis(700));
        let paused = client.position()?.ok_or("missing paused position")?;
        apply_manual(&sender, &listener, &mut controller, false, Some(true), true)?;
        thread::sleep(Duration::from_millis(300));
        let automatic_pause = client
            .position()?
            .ok_or("missing automatic-pause position")?;
        if (automatic_pause - paused).abs() > 0.005 {
            return Err("manual resume overrode automatic pause".into());
        }
        apply_manual(&sender, &listener, &mut controller, false, None, true)?;
        apply_manual(
            &sender,
            &listener,
            &mut controller,
            false,
            Some(false),
            false,
        )?;
        let resume_deadline = Instant::now() + Duration::from_secs(5);
        let resumed = loop {
            // Avoid sampling at a fixed multiple of common frame durations.
            thread::sleep(Duration::from_millis(137));
            let position = client.position()?.ok_or("missing resumed position")?;
            if (position - paused).abs() >= 0.005 || Instant::now() >= resume_deadline {
                break position;
            }
        };
        if audio.is_some() {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let output = client.request(serde_json::json!([
                    "get_property",
                    "audio-out-params/samplerate"
                ]))?;
                if output["error"] == "success"
                    && output["data"].as_u64().is_some_and(|rate| rate > 0)
                {
                    break;
                }
                if Instant::now() >= deadline {
                    return Err("mpv did not initialize the null audio output".into());
                }
                thread::sleep(Duration::from_millis(50));
            }
            for requested in [25, 0] {
                sender.set_volume(requested)?;
                let deadline = Instant::now() + Duration::from_secs(5);
                loop {
                    if listener.volume() == requested {
                        controller.set_volume(requested);
                        controller.poll()?;
                        if controller.confirmed_volume() == Some(requested) {
                            break;
                        }
                    }
                    if Instant::now() >= deadline {
                        return Err("active audio volume acknowledgement timeout".into());
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                let actual = client.request(serde_json::json!(["get_property", "volume"]))?;
                if actual["error"] != "success"
                    || actual["data"].as_f64() != Some(f64::from(requested))
                {
                    return Err("active audio volume did not match the requested value".into());
                }
            }
            println!(
                "audio track selected, null output initialized, active volume changed 25 to 0"
            );
        }
        let pause_delta = (paused - initial).abs();
        let resume_delta = (resumed - paused).abs();
        println!(
            "paused position delta: {pause_delta:.3}s; automatic-pause delta: {:.3}s; resumed position change: {resume_delta:.3}s", (automatic_pause - paused).abs()
        );
        if pause_delta > 0.005 {
            return Err("position advanced while paused".into());
        }
        if resume_delta < 0.005 {
            return Err("position did not advance after resume".into());
        }
        Ok(())
    }
}
#[cfg(windows)]
fn main() {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|value| value == "--fps-experiment")
    {
        if let Err(error) = test::fps_probe() {
            eprintln!("FPS experiment inconclusive: {error}");
            std::process::exit(1);
        }
        return;
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|value| value == "--manual-transport-helper")
    {
        if test::manual_helper().is_err() {
            std::process::exit(1);
        }
        return;
    }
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
