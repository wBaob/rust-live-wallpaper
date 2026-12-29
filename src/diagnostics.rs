//! Bounded, asynchronous capture of a playback host's error output.
use std::{
    collections::VecDeque,
    io::{self, Read},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

const MAX_BYTES: usize = 8192;
const MAX_CHARS: usize = 220;

const WARNING_PREFIX: &[u8] = b"WALLPAPER_WARNING: ";

pub struct Capture(Receiver<String>, Receiver<String>);

impl Capture {
    pub fn start(mut input: impl Read + Send + 'static) -> io::Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let (warning_sender, warning_receiver) = mpsc::sync_channel(1);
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
                                if tail.len() == MAX_BYTES {
                                    tail.pop_front();
                                }
                                tail.push_back(byte);
                                if byte == b'\n' {
                                    if !line_truncated {
                                        if let Some(message) = line.strip_prefix(WARNING_PREFIX) {
                                            let message = last_message(message);
                                            if !message.is_empty() {
                                                let _ = warning_sender.try_send(message);
                                            }
                                        }
                                    }
                                    line.clear();
                                    line_truncated = false;
                                } else if line.len() < MAX_BYTES {
                                    line.push(byte);
                                } else {
                                    line_truncated = true;
                                }
                            }
                        }
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                let bytes: Vec<u8> = tail.into_iter().collect();
                let _ = sender.send(last_message(&bytes));
            })?;
        Ok(Self(receiver, warning_receiver))
    }

    pub fn try_finish(&self) -> Result<String, TryRecvError> {
        self.0.try_recv()
    }

    pub fn try_warning(&self) -> Result<String, TryRecvError> {
        self.1.try_recv()
    }
}

fn last_message(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text.lines().rev().filter(|line| !line.trim().is_empty());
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
        assert_eq!(
            capture.1.recv_timeout(Duration::from_secs(2)).unwrap(),
            "pause failed"
        );
        assert!(matches!(capture.try_finish(), Err(TryRecvError::Empty)));
        drop(writer);
        assert_eq!(
            capture.0.recv_timeout(Duration::from_secs(2)).unwrap(),
            "WALLPAPER_WARNING: pause failed"
        );
    }
}
