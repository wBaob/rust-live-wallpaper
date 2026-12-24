//! Bounded, asynchronous manual pause control over an inherited byte stream.
use std::{
    io::{self, Read, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender, TrySendError},
        Arc,
    },
    thread,
};

pub struct Listener(Arc<AtomicBool>);
impl Listener {
    pub fn start(mut input: impl Read + Send + 'static, initial: bool) -> io::Result<Self> {
        let state = Arc::new(AtomicBool::new(initial));
        let worker = state.clone();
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
                                    _ => {}
                                }
                            }
                        }
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
            })?;
        Ok(Self(state))
    }
    pub fn paused(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

pub struct Sender {
    desired: Arc<AtomicBool>,
    notify: SyncSender<()>,
}
impl Sender {
    pub fn start(mut output: impl Write + Send + 'static, initial: bool) -> io::Result<Self> {
        let desired = Arc::new(AtomicBool::new(initial));
        let worker = desired.clone();
        let (notify, events) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("wallpaper-manual-output".into())
            .spawn(move || {
                while events.recv().is_ok() {
                    let message = if worker.load(Ordering::Acquire) {
                        b"P"
                    } else {
                        b"R"
                    };
                    if output
                        .write_all(message)
                        .and_then(|_| output.flush())
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        let sender = Self { desired, notify };
        sender.set(initial)?;
        Ok(sender)
    }
    pub fn set(&self, paused: bool) -> io::Result<()> {
        self.desired.store(paused, Ordering::Release);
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
    fn commands_cross_pipe_and_converge_to_latest_value() {
        let (read, write) = io::pipe().unwrap();
        let listener = Listener::start(read, false).unwrap();
        let sender = Sender::start(write, false).unwrap();
        sender.set(true).unwrap();
        wait(&listener, true);
        for n in 0..1000 {
            sender.set(n % 2 == 0).unwrap();
        }
        sender.set(false).unwrap();
        wait(&listener, false);
        sender.set(true).unwrap();
        wait(&listener, true);
    }
}
