//! Session-only wallpaper rotation timing.
use std::time::{Duration, Instant};

pub fn parse_interval(value: &str) -> Option<Duration> {
    value
        .parse::<u64>()
        .ok()
        .filter(|seconds| (5..=86_400).contains(seconds))
        .map(Duration::from_secs)
}

pub struct Schedule {
    interval: Duration,
    next: Instant,
}
impl Schedule {
    pub fn new(interval: Duration, now: Instant) -> Self {
        Self {
            interval,
            next: now + interval,
        }
    }
    pub fn due(&self, now: Instant) -> bool {
        now >= self.next
    }
    pub fn postpone(&mut self, now: Instant) {
        self.next = now + self.interval;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interval_is_bounded_and_postponement_avoids_catch_up() {
        assert!(parse_interval("4").is_none());
        assert!(parse_interval("86401").is_none());
        assert!(parse_interval("x").is_none());
        assert_eq!(parse_interval("5"), Some(Duration::from_secs(5)));
        let now = Instant::now();
        let mut schedule = Schedule::new(Duration::from_secs(5), now);
        assert!(!schedule.due(now + Duration::from_secs(4)));
        assert!(schedule.due(now + Duration::from_secs(5)));
        schedule.postpone(now + Duration::from_secs(50));
        assert!(!schedule.due(now + Duration::from_secs(54)));
        assert!(schedule.due(now + Duration::from_secs(55)));
    }
}
