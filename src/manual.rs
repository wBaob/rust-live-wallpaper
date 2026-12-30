//! Bounded, asynchronous pause and volume control over an inherited byte stream.
use std::{
    io::{self, Read, Write},
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc::{self, SyncSender, TrySendError},
        Arc,
    },
    thread,
};

pub struct Listener {
    paused: Arc<AtomicBool>,
    volume: Arc<AtomicU8>,
}
impl Listener {
    pub fn start(
        mut input: impl Read + Send + 'static,
        initial: bool,
        volume: u8,
    ) -> io::Result<Self> {
        if volume > 100 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid audio volume",
            ));
        }
        let state = Arc::new(AtomicBool::new(initial));
        let worker = state.clone();
        let level = Arc::new(AtomicU8::new(volume));
        let worker_level = level.clone();
        thread::Builder::new()
            .name("wallpaper-manual-input".into())
            .spawn(move || {
                let mut buffer = [0u8; 128];
                loop {
                    match input.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(n) => {
                            for byte in &buffer[..n] {
                                match byte {
                                    b'P' => worker.store(true, Ordering::Release),
                                    b'R' => worker.store(false, Ordering::Release),
                                    128..=228 => worker_level.store(byte - 128, Ordering::Release),
                                    _ => {}
                                }
                            }
                        }
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
            })?;
        Ok(Self {
            paused: state,
            volume: level,
        })
    }
    pub fn paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }
    pub fn volume(&self) -> u8 {
        self.volume.load(Ordering::Acquire)
    }
}

pub struct Sender {
    desired: Arc<AtomicBool>,
    volume: Arc<AtomicU8>,
    quitting: Arc<AtomicBool>,
    notify: SyncSender<()>,
}
impl Sender {
    pub fn start(
        mut output: impl Write + Send + 'static,
        initial: bool,
        volume: u8,
    ) -> io::Result<Self> {
        if volume > 100 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid audio volume",
            ));
        }
        let desired = Arc::new(AtomicBool::new(initial));
        let worker = desired.clone();
        let level = Arc::new(AtomicU8::new(volume));
        let worker_level = level.clone();
        let quitting = Arc::new(AtomicBool::new(false));
        let worker_quitting = quitting.clone();
        let (notify, events) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("wallpaper-manual-output".into())
            .spawn(move || {
                while events.recv().is_ok() {
                    if worker_quitting.load(Ordering::Acquire) {
                        let _ = output.write_all(b"Q").and_then(|_| output.flush());
                        break;
                    }
                    let message = [
                        if worker.load(Ordering::Acquire) {
                            b'P'
                        } else {
                            b'R'
                        },
                        128 + worker_level.load(Ordering::Acquire),
                    ];
                    if output
                        .write_all(&message)
                        .and_then(|_| output.flush())
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        let sender = Self {
            desired,
            volume: level,
            quitting,
            notify,
        };
        sender.set(initial)?;
        Ok(sender)
    }
    pub fn set(&self, paused: bool) -> io::Result<()> {
        self.desired.store(paused, Ordering::Release);
        self.wake()
    }
    pub fn set_volume(&self, volume: u8) -> io::Result<()> {
        if volume > 100 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid audio volume",
            ));
        }
        self.volume.store(volume, Ordering::Release);
        self.wake()
    }
    pub fn quit(&self) -> io::Result<()> {
        self.quitting.store(true, Ordering::Release);
        self.wake()
    }
    fn wake(&self) -> io::Result<()> {
        match self.notify.try_send(()) {
            Ok(()) | Err(TrySendError::Full(())) => Ok(()),
            Err(TrySendError::Disconnected(())) => Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "manual control is unavailable",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    fn wait(state: &Listener, expected: bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while state.paused() != expected {
            assert!(Instant::now() < deadline, "manual command timed out");
            thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    fn quit_reaches_the_pipe_and_closes_the_writer() {
        let (mut read, write) = io::pipe().unwrap();
        let sender = Sender::start(write, false, 0).unwrap();
        sender.quit().unwrap();
        drop(sender);
        let (done, received) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            read.read_to_end(&mut bytes).unwrap();
            done.send(bytes).unwrap();
        });
        let bytes = received.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(bytes.last(), Some(&b'Q'));
    }
    #[test]
    fn commands_cross_pipe_and_converge_to_latest_value() {
        let (read, write) = io::pipe().unwrap();
        let listener = Listener::start(read, false, 0).unwrap();
        let sender = Sender::start(write, false, 0).unwrap();
        sender.set(true).unwrap();
        wait(&listener, true);
        sender.set_volume(25).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while listener.volume() != 25 {
            assert!(Instant::now() < deadline, "volume command timed out");
            thread::sleep(Duration::from_millis(5));
        }
        assert!(sender.set_volume(101).is_err());
        for n in 0..1000 {
            sender.set(n % 2 == 0).unwrap();
        }
        sender.set(false).unwrap();
        wait(&listener, false);
        sender.set(true).unwrap();
        wait(&listener, true);
    }
}
