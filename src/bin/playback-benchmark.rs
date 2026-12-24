//! Measure headless software playback and paused mpv process usage.
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../ipc.rs"]
mod ipc;
#[cfg(windows)]
#[path = "../job.rs"]
mod job;
#[cfg(windows)]
mod benchmark {
    use crate::{ipc, job::Job};
    use std::{
        io,
        os::windows::{io::AsRawHandle, process::CommandExt},
        path::PathBuf,
        process::{Child, Command, Stdio},
        thread,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::{
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
            Threading::GetProcessTimes,
        },
    };

    struct Player(Child);
    impl Drop for Player {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    struct Sample {
        cpu_100ns: u64,
        working_set: usize,
        private_bytes: usize,
    }
    fn ticks(time: FILETIME) -> u64 {
        (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
    }
    fn sample(child: &Child) -> io::Result<Sample> {
        let handle = child.as_raw_handle().cast();
        let (mut created, mut exited, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        if unsafe { GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut memory = PROCESS_MEMORY_COUNTERS_EX {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        if unsafe {
            GetProcessMemoryInfo(
                handle,
                (&mut memory as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                memory.cb,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Sample {
            cpu_100ns: ticks(kernel).saturating_add(ticks(user)),
            working_set: memory.WorkingSetSize,
            private_bytes: memory.PrivateUsage,
        })
    }
    fn wait_until(
        player: &mut Player,
        controller: &mut ipc::PauseController,
        ready: impl Fn(&ipc::PauseController) -> bool,
    ) -> io::Result<()> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            controller.poll()?;
            if ready(controller) {
                return Ok(());
            }
            if player.0.try_wait()?.is_some() {
                return Err(io::Error::other("mpv exited before it was ready"));
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "mpv did not become ready",
                ));
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
    fn cpu_percent(first: u64, last: u64, elapsed: Duration) -> io::Result<f64> {
        let delta = last
            .checked_sub(first)
            .ok_or_else(|| io::Error::other("process CPU time moved backwards"))?;
        if elapsed.is_zero() {
            return Err(io::Error::other("measurement duration was zero"));
        }
        Ok(delta as f64 * 1e-7 / elapsed.as_secs_f64() * 100.0)
    }
    fn measure(
        label: &str,
        player: &mut Player,
        controller: &mut ipc::PauseController,
        seconds: u64,
    ) -> io::Result<()> {
        let initial = sample(&player.0)?;
        let started = Instant::now();
        let mut max_working_set = initial.working_set;
        let mut max_private = initial.private_bytes;
        loop {
            thread::sleep(Duration::from_millis(200));
            controller.poll()?;
            if player.0.try_wait()?.is_some() {
                return Err(io::Error::other("mpv exited during measurement"));
            }
            let current = sample(&player.0)?;
            max_working_set = max_working_set.max(current.working_set);
            max_private = max_private.max(current.private_bytes);
            let elapsed = started.elapsed();
            if elapsed >= Duration::from_secs(seconds) {
                let cpu = cpu_percent(initial.cpu_100ns, current.cpu_100ns, elapsed)?;
                println!("{label}: CPU {cpu:.2}% of one core; sampled max working set {:.2} MiB; sampled max private commit {:.2} MiB; elapsed {:.2}s", max_working_set as f64 / 1048576.0, max_private as f64 / 1048576.0, elapsed.as_secs_f64());
                return Ok(());
            }
        }
    }
    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        let mut args = std::env::args_os().skip(1);
        let mpv = PathBuf::from(
            args.next()
                .ok_or("Usage: playback-benchmark <mpv.exe> <video> [seconds-per-phase]")?,
        );
        let video = PathBuf::from(
            args.next()
                .ok_or("Usage: playback-benchmark <mpv.exe> <video> [seconds-per-phase]")?,
        );
        let seconds = match args.next() {
            Some(value) => value.to_str().ok_or("Invalid duration")?.parse::<u64>()?,
            None => 5,
        };
        if !(2..=30).contains(&seconds) || args.next().is_some() {
            return Err("Duration must be 2 to 30 seconds, with no extra arguments".into());
        }
        if !mpv.is_file() || !video.is_file() {
            return Err("mpv and video must be existing files".into());
        }
        let job = Job::new()?;
        let (server, pipe) = ipc::connected_pair()?;
        let mut controller = ipc::PauseController::new(pipe)?;
        controller.require_video();
        let child = Command::new(mpv)
            .args([
                "--no-config",
                "--vo=null",
                "--audio=no",
                "--stop-screensaver=no",
                "--hwdec=no",
                "--loop-file=inf",
                "--image-display-duration=inf",
                "--input-ipc-client=fd://0",
                "--no-input-terminal",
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
        job.assign(&player.0)?;
        wait_until(&mut player, &mut controller, |c| {
            c.video_selected() == Some(true)
        })?;
        thread::sleep(Duration::from_secs(1));
        println!("Headless software decoding only; no desktop or GPU rendering is measured.");
        measure("playing", &mut player, &mut controller, seconds)?;
        controller.set_target(Some(true));
        wait_until(&mut player, &mut controller, |c| {
            c.confirmed() == Some(true)
        })?;
        thread::sleep(Duration::from_secs(1));
        measure("paused", &mut player, &mut controller, seconds)?;
        Ok(())
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn cpu_percentage_uses_one_core_and_rejects_invalid_samples() {
            assert_eq!(
                cpu_percent(0, 10_000_000, Duration::from_secs(1)).unwrap(),
                100.0
            );
            assert!(cpu_percent(1, 0, Duration::from_secs(1)).is_err());
            assert!(cpu_percent(0, 1, Duration::ZERO).is_err());
        }
    }
}
#[cfg(windows)]
fn main() {
    if let Err(error) = benchmark::run() {
        eprintln!("Playback benchmark failed: {error}");
        std::process::exit(1);
    }
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Windows required");
    std::process::exit(1);
}
