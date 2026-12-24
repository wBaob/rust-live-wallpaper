//! Limit consecutive desktop recovery attempts without exhausting a running session.
use std::time::Duration;
pub const STABLE_TIME: Duration = Duration::from_secs(10);
const MAX_RETRIES: u8 = 20;

pub fn stable(child_seen_at: Option<Duration>, elapsed: Duration) -> bool {
    child_seen_at
        .and_then(|seen| elapsed.checked_sub(seen))
        .is_some_and(|running| running >= STABLE_TIME)
}

#[derive(Default)]
pub struct RetryBudget {
    consecutive: u8,
}
impl RetryBudget {
    pub fn on_loss(&mut self, stable: bool) -> Option<u8> {
        if stable {
            self.consecutive = 0;
        }
        if self.consecutive == MAX_RETRIES {
            return None;
        }
        self.consecutive += 1;
        Some(self.consecutive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stability_is_measured_after_the_child_is_seen() {
        assert!(!stable(None, Duration::from_secs(30)));
        assert!(!stable(
            Some(Duration::from_secs(9)),
            Duration::from_secs(10)
        ));
        assert!(stable(
            Some(Duration::from_secs(9)),
            Duration::from_secs(19)
        ));
        assert!(!stable(
            Some(Duration::from_secs(10)),
            Duration::from_secs(9)
        ));
    }
    #[test]
    fn limits_consecutive_failures_and_resets_after_stable_playback() {
        let mut budget = RetryBudget::default();
        for expected in 1..=20 {
            assert_eq!(budget.on_loss(false), Some(expected));
        }
        assert_eq!(budget.on_loss(false), None);
        assert_eq!(budget.on_loss(true), Some(1));
        for _ in 0..30 {
            assert_eq!(budget.on_loss(true), Some(1));
        }
        assert_eq!(budget.on_loss(false), Some(2));
    }
}
