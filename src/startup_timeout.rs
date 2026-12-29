//! Coordinated readiness deadlines for wallpaper hosts and the control window.
use std::time::Duration;

pub const WEB_HOST: Duration = Duration::from_secs(40);

pub fn control(web: bool) -> Duration {
    if web {
        WEB_HOST + Duration::from_secs(20)
    } else {
        Duration::from_secs(20)
    }
}

pub fn expired(web: bool, elapsed: Duration) -> bool {
    elapsed >= control(web)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_control_allows_extra_time_for_host_startup_and_error_reporting() {
        assert!(control(true) >= WEB_HOST + Duration::from_secs(10));
        assert_eq!(control(false), Duration::from_secs(20));
        assert!(expired(false, Duration::from_secs(25)));
        assert!(!expired(true, Duration::from_secs(25)));
        assert!(!expired(true, control(true) - Duration::from_millis(1)));
        assert!(expired(true, control(true)));
    }
}
