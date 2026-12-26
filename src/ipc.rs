//! Connected local pipe for mpv's inherited JSON IPC input.
#[path = "pipe_security.rs"]
mod pipe_security;
use std::{
    fs::File,
    io,
    os::windows::io::{AsRawHandle, FromRawHandle},
    ptr,
};
use windows_sys::Win32::{
    Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE},
    Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG},
    Storage::FileSystem::{
        CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
        PIPE_ACCESS_DUPLEX,
    },
    System::Pipes::{
        CreateNamedPipeW, PeekNamedPipe, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
    },
};

/// Creates a connected single-instance pipe. Only the child server end is passed to mpv.
pub fn connected_pair() -> io::Result<(File, File)> {
    let mut random = [0u8; 16];
    let status = unsafe {
        BCryptGenRandom(
            ptr::null_mut(),
            random.as_mut_ptr(),
            random.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status < 0 {
        return Err(io::Error::other(format!(
            "System random generator failed: {status:#x}"
        )));
    }
    let suffix: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let name: Vec<u16> = format!(r"\\.\pipe\rust-wallpaper-{suffix}")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let security = pipe_security::PipeSecurity::new()?;
    let attributes = security.attributes();
    unsafe {
        let server = CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            65536,
            65536,
            0,
            &attributes,
        );
        if server == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let server = File::from_raw_handle(server.cast());
        let client = CreateFileW(
            name.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            0,
            ptr::null(),
            OPEN_EXISTING,
            0,
            ptr::null_mut(),
        );
        if client == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok((server, File::from_raw_handle(client.cast())))
    }
}

/// Tracks acknowledged pause commands without blocking the window message loop.
pub struct PauseController {
    pipe: File,
    incoming: Vec<u8>,
    desired: Option<bool>,
    confirmed: Option<bool>,
    pending: Option<(u64, bool, std::time::Instant)>,
    desired_volume: Option<u8>,
    confirmed_volume: Option<u8>,
    pending_volume: Option<(u64, u8, std::time::Instant)>,
    next_id: u64,
    file_loaded: bool,
    check_video: bool,
    video_selected: Option<bool>,
    pending_video: Option<(u64, std::time::Instant)>,
}
impl PauseController {
    pub fn new(pipe: File) -> io::Result<Self> {
        Ok(Self {
            pipe,
            incoming: Vec::new(),
            desired: None,
            confirmed: None,
            pending: None,
            desired_volume: None,
            confirmed_volume: None,
            pending_volume: None,
            next_id: 1,
            file_loaded: false,
            check_video: false,
            video_selected: None,
            pending_video: None,
        })
    }
    #[allow(dead_code)]
    pub fn file_loaded(&self) -> bool {
        self.file_loaded
    }
    #[allow(dead_code)]
    pub fn require_video(&mut self) {
        self.check_video = true;
    }
    #[allow(dead_code)]
    pub fn video_selected(&self) -> Option<bool> {
        self.video_selected
    }
    pub fn set_target(&mut self, target: Option<bool>) {
        if let Some(value) = target {
            self.desired = Some(value);
        }
    }
    #[allow(dead_code)]
    pub fn set_volume(&mut self, volume: u8) {
        debug_assert!(volume <= 100);
        self.desired_volume = Some(volume);
    }
    /// Preserve in-flight requests but restart their response timeouts after a long interruption.
    #[allow(dead_code)] // The wallpaper host uses this; standalone probes do not.
    pub fn after_interruption(&mut self, now: std::time::Instant) {
        if let Some((_, _, sent)) = &mut self.pending {
            *sent = now;
        }
        if let Some((_, sent)) = &mut self.pending_video {
            *sent = now;
        }
        if let Some((_, _, sent)) = &mut self.pending_volume {
            *sent = now;
        }
    }
    #[allow(dead_code)] // Used by the standalone IPC diagnostic.
    pub fn confirmed(&self) -> Option<bool> {
        self.confirmed
    }
    #[allow(dead_code)]
    pub fn confirmed_volume(&self) -> Option<u8> {
        self.confirmed_volume
    }
    pub fn poll(&mut self) -> io::Result<()> {
        use std::io::{Read, Write};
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
            let mut buf = vec![0u8; (available as usize).min(8192)];
            let count = self.pipe.read(&mut buf)?;
            self.incoming.extend_from_slice(&buf[..count]);
            if self.incoming.len() > 1024 * 1024 {
                return Err(io::Error::other("mpv IPC response too large"));
            }
        }
        while let Some(end) = self.incoming.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.incoming.drain(..=end).collect();
            let value: serde_json::Value =
                serde_json::from_slice(&line).map_err(io::Error::other)?;
            if let Some(error) = media_error(&value) {
                return Err(io::Error::other(error));
            }
            match value["event"].as_str() {
                Some("file-loaded") => self.file_loaded = true,
                Some("start-file" | "end-file") => {
                    self.file_loaded = false;
                    self.video_selected = None;
                    self.pending_video = None;
                }
                _ => {}
            }
            if let Some((id, _)) = self.pending_video {
                if value["request_id"].as_u64() == Some(id) {
                    self.video_selected = Some(selected_video(&value)?);
                    self.pending_video = None;
                }
            }
            if let Some((id, desired, _)) = self.pending {
                if value["request_id"].as_u64() == Some(id) {
                    if value["error"] != "success" {
                        return Err(io::Error::other(format!(
                            "mpv rejected pause command: {value}"
                        )));
                    }
                    self.confirmed = Some(desired);
                    self.pending = None;
                }
            }
            if let Some((id, desired, _)) = self.pending_volume {
                if value["request_id"].as_u64() == Some(id) {
                    if value["error"] != "success" {
                        return Err(io::Error::other(format!(
                            "mpv rejected volume command: {value}"
                        )));
                    }
                    self.confirmed_volume = Some(desired);
                    self.pending_volume = None;
                }
            }
        }
        if self
            .pending_video
            .is_some_and(|(_, sent)| sent.elapsed() > std::time::Duration::from_secs(5))
        {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "mpv did not report the video track",
            ));
        }
        if self.check_video
            && self.file_loaded
            && self.video_selected.is_none()
            && self.pending_video.is_none()
        {
            let id = self.next_id;
            self.next_id = self.next_id.wrapping_add(1).max(1);
            writeln!(
                self.pipe,
                "{}",
                serde_json::json!({"command": ["get_property", "current-tracks/video/type"], "request_id": id})
            )?;
            self.pending_video = Some((id, std::time::Instant::now()));
        }
        if self
            .pending
            .is_some_and(|(_, _, sent)| sent.elapsed() > std::time::Duration::from_secs(5))
        {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "mpv did not acknowledge pause command",
            ));
        }
        if self
            .pending_volume
            .is_some_and(|(_, _, sent)| sent.elapsed() > std::time::Duration::from_secs(5))
        {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "mpv did not acknowledge volume command",
            ));
        }
        if let (None, Some(desired)) = (self.pending_volume, self.desired_volume) {
            if Some(desired) != self.confirmed_volume {
                let id = self.next_id;
                self.next_id = self.next_id.wrapping_add(1).max(1);
                writeln!(
                    self.pipe,
                    "{}",
                    serde_json::json!({"command": ["set_property", "volume", desired], "request_id": id})
                )?;
                self.pending_volume = Some((id, desired, std::time::Instant::now()));
            }
        }
        if let (None, Some(desired)) = (self.pending, self.desired) {
            if Some(desired) == self.confirmed {
                return Ok(());
            }
            let id = self.next_id;
            self.next_id = self.next_id.wrapping_add(1).max(1);
            writeln!(
                self.pipe,
                "{}",
                serde_json::json!({"command": ["set_property", "pause", desired], "request_id": id})
            )?;
            self.pending = Some((id, desired, std::time::Instant::now()));
        }
        Ok(())
    }
}

fn media_error(event: &serde_json::Value) -> Option<String> {
    if event["event"] != "end-file" || event["reason"] != "error" {
        return None;
    }
    let detail: String = event["file_error"]
        .as_str()
        .unwrap_or("unknown playback error")
        .chars()
        .take(200)
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    if detail.trim().is_empty() {
        Some("mpv could not play media: unknown playback error".into())
    } else {
        Some(format!("mpv could not play media: {detail}"))
    }
}

fn selected_video(response: &serde_json::Value) -> io::Result<bool> {
    match (response["error"].as_str(), response["data"].as_str()) {
        (Some("success"), Some("video")) => Ok(true),
        (Some("property unavailable"), _) => Ok(false),
        (Some("success"), Some(_)) => Ok(false),
        _ => Err(io::Error::other(
            "mpv could not report the selected video track",
        )),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn interruption_extends_pending_timeouts_without_losing_request_ids() {
        use super::*;
        use std::time::{Duration, Instant};
        let (_server, client) = connected_pair().unwrap();
        let mut controller = PauseController::new(client).unwrap();
        let old = Instant::now() - Duration::from_secs(6);
        controller.pending = Some((11, true, old));
        controller.pending_video = Some((12, old));
        controller.pending_volume = Some((13, 25, old));
        assert_eq!(
            controller.poll().unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
        let resumed = Instant::now();
        controller.after_interruption(resumed);
        assert_eq!(controller.pending, Some((11, true, resumed)));
        assert_eq!(controller.pending_video, Some((12, resumed)));
        assert_eq!(controller.pending_volume, Some((13, 25, resumed)));
        controller.poll().unwrap();
    }
    #[test]
    fn reports_only_playback_errors_and_sanitizes_details() {
        use super::media_error;
        assert_eq!(media_error(&serde_json::json!({"event":"end-file","reason":"error","file_error":"unrecognized file format"})).as_deref(), Some("mpv could not play media: unrecognized file format"));
        assert_eq!(
            media_error(&serde_json::json!({"event":"end-file","reason":"error"})).as_deref(),
            Some("mpv could not play media: unknown playback error")
        );
        assert_eq!(
            media_error(
                &serde_json::json!({"event":"end-file","reason":"error","file_error":"bad\nfile"})
            )
            .as_deref(),
            Some("mpv could not play media: bad file")
        );
        assert_eq!(
            media_error(&serde_json::json!({"event":"end-file","reason":"eof"})),
            None
        );
        assert_eq!(
            media_error(&serde_json::json!({"event":"file-loaded","reason":"error"})),
            None
        );
        let long = "x".repeat(250);
        assert_eq!(
            media_error(
                &serde_json::json!({"event":"end-file","reason":"error","file_error":long})
            )
            .unwrap()
            .chars()
            .count(),
            "mpv could not play media: ".len() + 200
        );
    }
    #[test]
    fn selected_video_requires_a_valid_response() {
        use super::selected_video;
        assert!(selected_video(&serde_json::json!({"error":"success","data":"video"})).unwrap());
        assert!(!selected_video(&serde_json::json!({"error":"property unavailable"})).unwrap());
        assert!(!selected_video(&serde_json::json!({"error":"success","data":"audio"})).unwrap());
        assert!(selected_video(&serde_json::json!({"error":"error"})).is_err());
        assert!(selected_video(&serde_json::json!({"error":"success","data":null})).is_err());
    }
    #[test]
    fn creates_distinct_connected_pipes() {
        let (_server, _client) = super::connected_pair().expect("first pipe");
        let (_other_server, _other_client) = super::connected_pair().expect("second pipe");
    }
}
