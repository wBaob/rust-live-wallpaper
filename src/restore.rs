//! Independent restoration attempts; a failed assignment must not prevent later ones.
#[derive(Debug, PartialEq, Eq)]
pub struct RestoreReport {
    pub started: usize,
    pub failed: usize,
    pub first_error: Option<String>,
}

/// Keep a playback error visible when another asynchronous start succeeds.
#[derive(Default)]
pub struct PlaybackStatus {
    warning: Option<String>,
}
impl PlaybackStatus {
    pub fn clear(&mut self) {
        self.warning = None;
    }
    pub fn warn(&mut self, message: String) {
        self.warning = Some(message);
    }
    pub fn running(&self, count: usize, settings_warning: Option<&str>) -> String {
        let mut message = format!("{count} player(s) running.");
        if let Some(warning) = &self.warning {
            message.push(' ');
            message.push_str(warning);
        }
        if let Some(warning) = settings_warning {
            message.push(' ');
            message.push_str(warning);
        }
        if self.warning.is_none() && settings_warning.is_none() {
            message.push_str(" Display not yet verified.");
        }
        message
    }
}
pub fn restore_each<T>(
    items: &[T],
    mut launch: impl FnMut(&T) -> Result<(), String>,
) -> RestoreReport {
    let mut report = RestoreReport {
        started: 0,
        failed: 0,
        first_error: None,
    };
    for item in items {
        match launch(item) {
            Ok(()) => report.started += 1,
            Err(e) => {
                report.failed += 1;
                if report.first_error.is_none() {
                    report.first_error = Some(e);
                }
            }
        }
    }
    report
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_later_success_does_not_hide_a_restore_failure() {
        let mut status = PlaybackStatus::default();
        status.warn("1 restore failed: media is missing.".into());
        assert_eq!(
            status.running(1, None),
            "1 player(s) running. 1 restore failed: media is missing."
        );
        assert_eq!(
            status.running(2, Some("Settings not saved.")),
            "2 player(s) running. 1 restore failed: media is missing. Settings not saved."
        );
        status.clear();
        assert_eq!(
            status.running(1, None),
            "1 player(s) running. Display not yet verified."
        );
    }
    #[test]
    fn attempts_every_item_and_preserves_first_error() {
        let mut visited = Vec::new();
        let report = restore_each(&[1, 2, 3, 4], |&n| {
            visited.push(n);
            if n % 2 == 0 {
                Err(format!("failed {n}"))
            } else {
                Ok(())
            }
        });
        assert_eq!(visited, [1, 2, 3, 4]);
        assert_eq!(
            report,
            RestoreReport {
                started: 2,
                failed: 2,
                first_error: Some("failed 2".into())
            }
        );
        let empty = restore_each::<u8>(&[], |_| unreachable!());
        assert_eq!(empty.started, 0);
        assert_eq!(empty.failed, 0);
    }
}
