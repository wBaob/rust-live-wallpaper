//! Opt-in per-user Windows Run entry. The backend accepts a subkey for isolated tests.
use std::{io, os::windows::ffi::OsStrExt, path::Path, ptr};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    },
};
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "RustLiveWallpaper.Control";
const MAX_COMMAND_UNITS: usize = 260;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Disabled,
    Enabled,
    Conflict,
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}
fn command(path: &Path) -> io::Result<Vec<u16>> {
    let units: Vec<u16> = path.as_os_str().encode_wide().collect();
    if !path.is_absolute()
        || units.is_empty()
        || units.contains(&0)
        || units.contains(&(b'"' as u16))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid application path",
        ));
    }
    let mut result = vec![b'"' as u16];
    result.extend(units);
    result.extend("\" --background".encode_utf16());
    if result.len() > MAX_COMMAND_UNITS {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Startup command exceeds 260 UTF-16 units",
        ));
    }
    Ok(result)
}
fn same_command(left: &[u16], right: &[u16]) -> bool {
    left == right
}
fn winerr(code: u32) -> io::Error {
    io::Error::from_raw_os_error(code as i32)
}
struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}
struct Registry<'a> {
    path: &'a str,
    value: &'a str,
}
impl Registry<'_> {
    fn open(&self, write: bool, create: bool) -> io::Result<Option<Key>> {
        let mut handle = ptr::null_mut();
        let access = KEY_QUERY_VALUE | if write { KEY_SET_VALUE } else { 0 };
        let code = unsafe {
            if create {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    wide(self.path).as_ptr(),
                    0,
                    ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    access,
                    ptr::null(),
                    &mut handle,
                    ptr::null_mut(),
                )
            } else {
                RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    wide(self.path).as_ptr(),
                    0,
                    access,
                    &mut handle,
                )
            }
        };
        if code == ERROR_FILE_NOT_FOUND && !create {
            return Ok(None);
        }
        if code != ERROR_SUCCESS {
            return Err(winerr(code));
        }
        Ok(Some(Key(handle)))
    }
    fn inspect(&self, key: &Key, expected: &[u16]) -> io::Result<Status> {
        let name = wide(self.value);
        let mut kind = 0;
        let mut size = 0;
        let code = unsafe {
            RegQueryValueExW(
                key.0,
                name.as_ptr(),
                ptr::null(),
                &mut kind,
                ptr::null_mut(),
                &mut size,
            )
        };
        if code == ERROR_FILE_NOT_FOUND {
            return Ok(Status::Disabled);
        }
        if code != ERROR_SUCCESS {
            return Err(winerr(code));
        }
        if kind != REG_SZ || !(2..=8192).contains(&size) || size % 2 != 0 {
            return Ok(Status::Conflict);
        }
        let mut bytes = vec![0u8; size as usize];
        let code = unsafe {
            RegQueryValueExW(
                key.0,
                name.as_ptr(),
                ptr::null(),
                &mut kind,
                bytes.as_mut_ptr(),
                &mut size,
            )
        };
        if code != ERROR_SUCCESS {
            return Err(winerr(code));
        }
        if kind != REG_SZ || size as usize != bytes.len() {
            return Ok(Status::Conflict);
        }
        let mut units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        if units.pop() != Some(0) || units.contains(&0) {
            return Ok(Status::Conflict);
        }
        Ok(if same_command(&units, expected) {
            Status::Enabled
        } else {
            Status::Conflict
        })
    }
    fn status(&self, exe: &Path) -> io::Result<Status> {
        let expected = command(exe)?;
        match self.open(false, false)? {
            Some(key) => self.inspect(&key, &expected),
            None => Ok(Status::Disabled),
        }
    }
    fn set(&self, exe: &Path, enabled: bool) -> io::Result<()> {
        let expected = command(exe)?;
        let Some(key) = self.open(true, enabled)? else {
            return Ok(());
        };
        let current = self.inspect(&key, &expected)?;
        if current == Status::Conflict {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Startup entry belongs to another installation",
            ));
        }
        let name = wide(self.value);
        let code = if enabled && current == Status::Disabled {
            let mut terminated = expected;
            terminated.push(0);
            unsafe {
                RegSetValueExW(
                    key.0,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    terminated.as_ptr().cast(),
                    (terminated.len() * 2) as u32,
                )
            }
        } else if !enabled && current == Status::Enabled {
            unsafe { RegDeleteValueW(key.0, name.as_ptr()) }
        } else {
            ERROR_SUCCESS
        };
        if code != ERROR_SUCCESS && !(!enabled && code == ERROR_FILE_NOT_FOUND) {
            return Err(winerr(code));
        }
        Ok(())
    }
}
pub fn parse_background(
    args: impl IntoIterator<Item = std::ffi::OsString>,
) -> Result<bool, &'static str> {
    let mut args = args.into_iter();
    let background = match args.next() {
        None => false,
        Some(value) if value == "--background" => true,
        _ => return Err("Unknown launch option"),
    };
    if args.next().is_some() {
        return Err("Unknown launch option");
    }
    Ok(background)
}
pub fn status(exe: &Path) -> io::Result<Status> {
    Registry {
        path: RUN_KEY,
        value: VALUE_NAME,
    }
    .status(exe)
}
pub fn set(exe: &Path, enabled: bool) -> io::Result<()> {
    Registry {
        path: RUN_KEY,
        value: VALUE_NAME,
    }
    .set(exe, enabled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use windows_sys::Win32::System::Registry::{
        RegDeleteKeyW, REG_CREATED_NEW_KEY, REG_DWORD, REG_OPTION_VOLATILE,
    };
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    struct TestKey(String);
    impl TestKey {
        fn new() -> Self {
            let name = format!(
                r"Software\RustLiveWallpaper-Test-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            );
            let mut handle = ptr::null_mut();
            let mut disposition = 0;
            let code = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    wide(&name).as_ptr(),
                    0,
                    ptr::null(),
                    REG_OPTION_VOLATILE,
                    KEY_QUERY_VALUE | KEY_SET_VALUE,
                    ptr::null(),
                    &mut handle,
                    &mut disposition,
                )
            };
            assert_eq!(code, ERROR_SUCCESS);
            assert_eq!(disposition, REG_CREATED_NEW_KEY);
            unsafe {
                RegCloseKey(handle);
            }
            Self(name)
        }
    }
    impl Drop for TestKey {
        fn drop(&mut self) {
            let result = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide(&self.0).as_ptr()) };
            if !std::thread::panicking() {
                assert_eq!(result, ERROR_SUCCESS);
            }
        }
    }
    #[test]
    fn background_argument_is_explicit_and_unique() {
        assert_eq!(
            parse_background(Vec::<std::ffi::OsString>::new()),
            Ok(false)
        );
        assert_eq!(
            parse_background([std::ffi::OsString::from("--background")]),
            Ok(true)
        );
        assert!(parse_background([std::ffi::OsString::from("--other")]).is_err());
        assert!(parse_background([
            std::ffi::OsString::from("--background"),
            std::ffi::OsString::from("--background")
        ])
        .is_err());
    }
    #[test]
    fn command_is_quoted_and_rejects_long_or_invalid_paths() {
        let value = command(Path::new(r"C:\Program Files\Wallpaper\control.exe")).unwrap();
        assert_eq!(
            String::from_utf16(&value).unwrap(),
            r#""C:\Program Files\Wallpaper\control.exe" --background"#
        );
        assert!(command(Path::new("relative.exe")).is_err());
        assert!(command(Path::new(&format!(r"C:\{}\control.exe", "x".repeat(250)))).is_err());
        assert!(same_command(&value, &value));
    }
    #[test]
    fn isolated_registry_preserves_other_entries_and_conflicts() {
        let key = TestKey::new();
        let registry = Registry {
            path: &key.0,
            value: "test-entry",
        };
        let exe = Path::new(r"C:\Program Files\Wallpaper\control.exe");
        let missing_path = format!(r"{}\missing", key.0);
        let missing = Registry {
            path: &missing_path,
            value: "test-entry",
        };
        assert_eq!(missing.status(exe).unwrap(), Status::Disabled);
        missing.set(exe, false).unwrap();
        assert!(missing.open(false, false).unwrap().is_none());
        let other = Registry {
            path: &key.0,
            value: "other-entry",
        };
        let other_exe = Path::new(r"C:\Other\control.exe");
        assert_eq!(registry.status(exe).unwrap(), Status::Disabled);
        registry.set(exe, true).unwrap();
        assert_eq!(registry.status(exe).unwrap(), Status::Enabled);
        other.set(other_exe, true).unwrap();
        assert_eq!(registry.status(other_exe).unwrap(), Status::Conflict);
        assert_eq!(
            registry.set(other_exe, false).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(
            registry.set(other_exe, true).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        registry.set(exe, false).unwrap();
        assert_eq!(registry.status(exe).unwrap(), Status::Disabled);
        assert_eq!(other.status(other_exe).unwrap(), Status::Enabled);
        let raw = registry.open(true, false).unwrap().unwrap();
        let n = wide("test-entry");
        let data = 123u32.to_le_bytes();
        assert_eq!(
            unsafe { RegSetValueExW(raw.0, n.as_ptr(), 0, REG_DWORD, data.as_ptr(), 4) },
            ERROR_SUCCESS
        );
        assert_eq!(registry.status(exe).unwrap(), Status::Conflict);
        let unterminated = [b'x', 0];
        assert_eq!(
            unsafe { RegSetValueExW(raw.0, n.as_ptr(), 0, REG_SZ, unterminated.as_ptr(), 2) },
            ERROR_SUCCESS
        );
        assert_eq!(registry.status(exe).unwrap(), Status::Conflict);
        assert_eq!(
            registry.set(exe, true).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        drop(raw);
    }
}
