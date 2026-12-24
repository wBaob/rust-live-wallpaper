//! One-byte readiness signal from a playback host.
use std::{
    io::{self, Read},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

pub struct Readiness(Receiver<bool>);
impl Readiness {
    pub fn start(mut input: impl Read + Send + 'static) -> io::Result<Self> {
        let (sender, receiver) = mpsc::channel();
        thread::Builder::new()
            .name("wallpaper-ready".into())
            .spawn(move || {
                let mut byte = [0];
                let ready = input.read_exact(&mut byte).is_ok() && byte == *b"R";
                let _ = sender.send(ready);
            })?;
        Ok(Self(receiver))
    }
    pub fn try_read(&self) -> Result<bool, TryRecvError> {
        self.0.try_recv()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Cursor, time::Duration};
    #[test]
    fn accepts_only_the_ready_marker() {
        for (bytes, expected) in [
            (b"R".to_vec(), true),
            (b"X".to_vec(), false),
            (vec![], false),
        ] {
            let signal = Readiness::start(Cursor::new(bytes)).unwrap();
            assert_eq!(
                signal.0.recv_timeout(Duration::from_secs(2)).unwrap(),
                expected
            );
        }
    }
}
