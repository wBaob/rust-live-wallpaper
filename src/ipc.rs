//! Connected local pipe for mpv's inherited JSON IPC input.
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
    unsafe {
        let server = CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            65536,
            65536,
            0,
            ptr::null(),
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
    next_id: u64,
    file_loaded: bool,
}
impl PauseController {
    pub fn new(pipe: File) -> io::Result<Self> {
        Ok(Self {
            pipe,
            incoming: Vec::new(),
            desired: None,
            confirmed: None,
            pending: None,
            next_id: 1,
            file_loaded: false,
        })
    }
    #[allow(dead_code)]
    pub fn file_loaded(&self) -> bool {
        self.file_loaded
    }
    pub fn set_target(&mut self, target: Option<bool>) {
        if let Some(value) = target {
            self.desired = Some(value);
        }
    }
    #[allow(dead_code)] // Used by the standalone IPC diagnostic.
    pub fn confirmed(&self) -> Option<bool> {
        self.confirmed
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
            match value["event"].as_str() {
                Some("file-loaded") => self.file_loaded = true,
                Some("start-file" | "end-file") => self.file_loaded = false,
                _ => {}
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

#[cfg(test)]
mod tests {
    #[test]
    fn creates_distinct_connected_pipes() {
        let (_server, _client) = super::connected_pair().expect("first pipe");
        let (_other_server, _other_client) = super::connected_pair().expect("second pipe");
    }
}
