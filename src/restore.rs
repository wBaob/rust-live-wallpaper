//! Independent restoration attempts; a failed assignment must not prevent later ones.
#[derive(Debug, PartialEq, Eq)]
pub struct RestoreReport {
    pub started: usize,
    pub failed: usize,
    pub first_error: Option<String>,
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
