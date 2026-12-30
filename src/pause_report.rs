//! Internal, best-effort playback state reports.
use std::{
    io::Write,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseState {
    Unknown,
    Active,
    Paused,
}

pub const PREFIX: &str = "WALLPAPER_PAUSE_STATE: ";
impl PauseState {
    pub fn parse(value: &[u8]) -> Option<Self> {
        match value.strip_suffix(b"\r").unwrap_or(value) {
            b"unknown" => Some(Self::Unknown),
            b"active" => Some(Self::Active),
            b"paused" => Some(Self::Paused),
            _ => None,
        }
    }
    pub fn number(self) -> u8 {
        match self {
            Self::Unknown => 0,
            Self::Active => 1,
            Self::Paused => 2,
        }
    }
    pub fn from_number(value: u8) -> Self {
        match value {
            1 => Self::Active,
            2 => Self::Paused,
            _ => Self::Unknown,
        }
    }
    fn wire(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Active => "active",
            Self::Paused => "paused",
        }
    }
}
#[derive(Default)]
pub struct Reporter {
    last: Option<(PauseState, Instant)>,
}
impl Reporter {
    pub fn report(&mut self, state: PauseState, now: Instant) {
        if self.last.is_none_or(|(previous, at)| {
            previous != state || now.saturating_duration_since(at) >= Duration::from_secs(2)
        }) {
            let _ = writeln!(std::io::stderr().lock(), "{}{}", PREFIX, state.wire());
            self.last = Some((state, now));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_wire_states() {
        assert_eq!(PauseState::parse(b"paused\r"), Some(PauseState::Paused));
        assert_eq!(PauseState::parse(b"active"), Some(PauseState::Active));
        assert_eq!(PauseState::parse(b"paused extra"), None);
        assert_eq!(PauseState::from_number(255), PauseState::Unknown);
    }
}
