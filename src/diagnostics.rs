//! Bounded, asynchronous capture of a playback host's error output.
use std::{
    collections::VecDeque,
    io::{self, Read},
    sync::mpsc::{self, Receiver, TryRecvError},
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc, Mutex,
    },
    thread,
};

const MAX_BYTES: usize = 8192;
const MAX_CHARS: usize = 220;

const WARNING_PREFIX: &[u8] = b"WALLPAPER_WARNING: ";

pub struct Capture(Receiver<String>, Arc<Mutex<Option<String>>>, Arc<AtomicU8>);

impl Capture {
    pub fn start(mut input: impl Read + Send + 'static) -> io::Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let warning = Arc::new(Mutex::new(None));
        let writer_warning = Arc::clone(&warning);
        let state = Arc::new(AtomicU8::new(0));
        let writer_state = Arc::clone(&state);
        thread::Builder::new()
            .name("wallpaper-errors".into())
            .spawn(move || {
                let mut tail = VecDeque::with_capacity(MAX_BYTES);
                let mut buffer = [0u8; 4096];
                let mut line = Vec::new();
                let mut line_truncated = false;
                loop {
                    match input.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(n) => {
                            for &byte in &buffer[..n] {
                                if byte == b'\n' {
                                    let protocol = !line_truncated
                                        && line.starts_with(crate::pause_report::PREFIX.as_bytes());
                                    if protocol {
                                        if let Some(value) = line
                                            .strip_prefix(crate::pause_report::PREFIX.as_bytes())
                                            .and_then(crate::pause_report::PauseState::parse)
                                        {
                                            writer_state.store(value.number(), Ordering::Relaxed);
                                        }
                                    } else {
                                        if !line_truncated {
                                            if let Some(message) = line.strip_prefix(WARNING_PREFIX)
                                            {
                                                let message = last_message(message);
                                                if !message.is_empty() {
                                                    *writer_warning.lock().unwrap_or_else(
                                                        |error| error.into_inner(),
                                                    ) = Some(message);
                                                }
                                            }
                                            for &item in &line {
                                                push_tail(&mut tail, item);
                                            }
                                        }
                                        push_tail(&mut tail, b'\n');
                                    }
                                    line.clear();
                                    line_truncated = false;
                                } else if line_truncated {
                                    push_tail(&mut tail, byte);
                                } else if line.len() < MAX_BYTES {
                                    line.push(byte);
                                } else {
                                    for item in line.drain(..) {
                                        push_tail(&mut tail, item);
                                    }
                                    push_tail(&mut tail, byte);
                                    line_truncated = true;
                                }
                            }
                        }
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                for byte in line {
                    push_tail(&mut tail, byte);
                }
                let bytes: Vec<u8> = tail.into_iter().collect();
                let _ = sender.send(last_message(&bytes));
            })?;
        Ok(Self(receiver, warning, state))
    }

    pub fn pause_state(&self) -> crate::pause_report::PauseState {
        crate::pause_report::PauseState::from_number(self.2.load(Ordering::Relaxed))
    }

    pub fn try_finish(&self) -> Result<String, TryRecvError> {
        self.0.try_recv()
    }

    pub fn try_warning(&self) -> Option<String> {
        self.1
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
    }
}

fn push_tail(tail: &mut VecDeque<u8>, byte: u8) {
    if tail.len() == MAX_BYTES {
        tail.pop_front();
    }
    tail.push_back(byte);
}

fn last_message(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text
        .lines()
        .rev()
        .filter(|line| !line.trim().is_empty() && !line.starts_with(crate::pause_report::PREFIX));
    let last = lines.next().unwrap_or("");
    let combined = if last.starts_with("Video experiment failed: mpv exited early:") {
        match lines.next() {
            Some(previous) => format!("{previous} — {last}"),
            None => last.to_string(),
        }
    } else {
        last.to_string()
    };
    combined
        .chars()
        .filter(|c| !c.is_control() || *c == '\t')
        .take(MAX_CHARS)
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Cursor, time::Duration};

    #[test]
    fn pause_reports_do_not_evict_errors_and_reject_invalid_values() {
        let mut data = b"decoder failed\nWALLPAPER_PAUSE_STATE: paused\n".to_vec();
        for _ in 0..1000 {
            data.extend_from_slice(b"WALLPAPER_PAUSE_STATE: active\n");
        }
        data.extend_from_slice(b"WALLPAPER_PAUSE_STATE: corrupted\n");
        let capture = Capture::start(Cursor::new(data)).unwrap();
        assert_eq!(
            capture.0.recv_timeout(Duration::from_secs(2)).unwrap(),
            "decoder failed"
        );
        assert_eq!(
            capture.pause_state(),
            crate::pause_report::PauseState::Active
        );
    }

    #[test]
    fn captures_the_last_message_and_sanitizes_control_characters() {
        let capture =
            Capture::start(Cursor::new(b"earlier\nfailed: bad\x1bfile\n\n".to_vec())).unwrap();
        let message = capture.0.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(message, "failed: badfile");
    }

    #[test]
    fn includes_the_player_reason_before_a_generic_host_exit() {
        assert_eq!(
            last_message(
                b"Cannot decode media\nVideo experiment failed: mpv exited early: exit code: 1\n"
            ),
            "Cannot decode media — Video experiment failed: mpv exited early: exit code: 1"
        );
    }

    #[test]
    fn captures_error_from_a_real_hidden_child() {
        use std::{
            os::windows::process::CommandExt,
            process::{Command, Stdio},
        };
        let mut child = Command::new("cmd.exe")
            .args(["/C", "echo actual host failure 1>&2 & exit /b 23"])
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let capture = Capture::start(child.stderr.take().unwrap()).unwrap();
        assert_eq!(child.wait().unwrap().code(), Some(23));
        assert_eq!(
            capture.0.recv_timeout(Duration::from_secs(5)).unwrap(),
            "actual host failure"
        );
    }

    #[test]
    fn drains_more_than_the_buffer_limit_and_keeps_the_end() {
        let mut data = vec![b'x'; MAX_BYTES * 3];
        data.extend_from_slice(b"\nlast error\n");
        let capture = Capture::start(Cursor::new(data)).unwrap();
        assert_eq!(
            capture.0.recv_timeout(Duration::from_secs(2)).unwrap(),
            "last error"
        );
        assert_eq!(last_message(&vec![b'a'; 1000]).chars().count(), MAX_CHARS);
    }

    #[test]
    fn reports_bounded_warning_before_stream_closes() {
        use std::sync::mpsc;
        struct Stream(mpsc::Receiver<Vec<u8>>);
        impl Read for Stream {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                match self.0.recv() {
                    Ok(bytes) => {
                        buffer[..bytes.len()].copy_from_slice(&bytes);
                        Ok(bytes.len())
                    }
                    Err(_) => Ok(0),
                }
            }
        }
        let (writer, reader) = mpsc::channel();
        let capture = Capture::start(Stream(reader)).unwrap();
        writer.send(b"WALLPAPER_WARN".to_vec()).unwrap();
        writer.send(b"ING: pause failed\x1b\n".to_vec()).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        let warning = loop {
            if let Some(warning) = capture.try_warning() {
                break warning;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "warning was not delivered"
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(warning, "pause failed");
        assert!(matches!(capture.try_finish(), Err(TryRecvError::Empty)));
        drop(writer);
        assert_eq!(
            capture.0.recv_timeout(Duration::from_secs(2)).unwrap(),
            "WALLPAPER_WARNING: pause failed"
        );
    }

    #[test]
    fn retains_the_latest_warning_when_several_arrive_before_polling() {
        let input = b"WALLPAPER_WARNING: first failure\nWALLPAPER_WARNING: latest failure\n";
        let capture = Capture::start(Cursor::new(input)).unwrap();
        capture.0.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(capture.try_warning().as_deref(), Some("latest failure"));
        assert_eq!(capture.try_warning(), None);
    }
}
