//! Detect long gaps in a normally frequent event loop.
use std::time::{Duration, Instant};

const INTERRUPTION: Duration = Duration::from_secs(3);

pub fn interrupted(previous: Instant, now: Instant) -> bool {
    now.checked_duration_since(previous)
        .is_some_and(|elapsed| elapsed >= INTERRUPTION)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_normal_ticks_from_long_interruptions() {
        let start = Instant::now();
        assert!(!interrupted(start, start + Duration::from_millis(500)));
        assert!(!interrupted(start, start + Duration::from_millis(2999)));
        assert!(interrupted(start, start + Duration::from_secs(3)));
        assert!(interrupted(start, start + Duration::from_secs(300)));
        assert!(!interrupted(start + Duration::from_secs(1), start));
    }
}
