//! Session-only wallpaper rotation timing.
use crate::settings;
use std::{
    hash::{BuildHasher, RandomState},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PausePolicy {
    pub battery: bool,
    pub maximized: bool,
}

/// Failed candidates are skipped until this rotation session is restarted.
#[derive(Default)]
pub struct FailedCandidates(Vec<PathBuf>);
impl FailedCandidates {
    pub fn record(&mut self, path: &Path) {
        if !self.contains(path) {
            self.0.push(path.to_path_buf());
        }
    }
    pub fn contains(&self, path: &Path) -> bool {
        self.0
            .iter()
            .any(|old| settings::same_library_entry(old, path))
    }
    pub fn retain_library(&mut self, library: &[PathBuf]) {
        self.0.retain(|failed| {
            library
                .iter()
                .any(|item| settings::same_library_entry(item, failed))
        });
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Use one randomized order for the session, while retaining original library indices.
pub fn next_shuffled_candidate(
    library: &[PathBuf],
    last_attempt: &Path,
    playing: Option<&Path>,
    order: &RandomState,
    available: impl FnMut(&Path) -> bool,
) -> Option<usize> {
    let mut indices: Vec<usize> = (0..library.len()).collect();
    indices.sort_unstable_by_key(|&index| (order.hash_one(&library[index]), index));
    let ordered: Vec<PathBuf> = indices
        .iter()
        .map(|&index| library[index].clone())
        .collect();
    next_candidate(&ordered, last_attempt, playing, available).map(|index| indices[index])
}
impl PausePolicy {
    /// A change must respect both the playing and the next player's pause rules.
    pub fn either(self, other: Self) -> Self {
        Self {
            battery: self.battery || other.battery,
            maximized: self.maximized || other.maximized,
        }
    }
}

/// Continue after the last attempted file without restarting the active wallpaper.
pub fn next_candidate(
    library: &[PathBuf],
    last_attempt: &Path,
    playing: Option<&Path>,
    mut available: impl FnMut(&Path) -> bool,
) -> Option<usize> {
    settings::next_library_index(library, Some(last_attempt), |candidate| {
        playing.is_none_or(|current| !settings::same_library_entry(candidate, current))
            && available(candidate)
    })
}

/// Only update a field which still names the wallpaper being replaced.
pub fn field_follows_playback(field: Option<&Path>, playing: Option<&Path>) -> bool {
    match (field, playing) {
        (Some(field), Some(playing)) => settings::same_library_entry(field, playing),
        _ => false,
    }
}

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
    fn failed_files_are_skipped_until_a_new_rotation_session() {
        let files = [r"C:\one.gif", r"C:\broken.gif", r"C:\two.gif"].map(PathBuf::from);
        let mut failed = FailedCandidates::default();
        failed.record(&files[1]);
        failed.record(Path::new(r"c:\BROKEN.gif"));
        assert_eq!(failed.0.len(), 1);
        assert_eq!(
            next_candidate(&files, &files[0], Some(&files[0]), |path| !failed
                .contains(path)),
            Some(2)
        );
        assert_eq!(
            next_candidate(&files, &files[2], Some(&files[2]), |path| !failed
                .contains(path)),
            Some(0)
        );
        assert_eq!(
            next_candidate(&files[..2], &files[1], Some(&files[0]), |path| !failed
                .contains(path)),
            None
        );
        let order = RandomState::new();
        assert_eq!(
            next_shuffled_candidate(&files, &files[0], Some(&files[0]), &order, |path| !failed
                .contains(path)),
            Some(2)
        );
        failed.retain_library(&[files[0].clone(), files[2].clone()]);
        assert!(failed.is_empty());
        assert_eq!(
            next_candidate(&files, &files[0], Some(&files[0]), |path| !failed
                .contains(path)),
            Some(1)
        );
        failed.record(&files[1]);
        assert!(!failed.is_empty());
        assert!(FailedCandidates::default().is_empty());
    }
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

    #[test]
    fn skips_a_failed_candidate_without_restarting_the_active_wallpaper() {
        let files = [r"C:\A.gif", r"C:\broken.gif", r"C:\C.gif"].map(PathBuf::from);
        assert_eq!(
            next_candidate(&files, &files[0], Some(&files[0]), |_| true),
            Some(1)
        );
        assert_eq!(
            next_candidate(&files, &files[1], Some(&files[0]), |_| true),
            Some(2)
        );
        assert_eq!(
            next_candidate(&files[..2], &files[1], Some(&files[0]), |_| true),
            None
        );
        assert_eq!(
            next_candidate(&files, &files[1], Some(&files[0]), |p| p != files[2]),
            None
        );
    }

    #[test]
    fn shuffled_order_is_stable_and_skips_playing_and_unavailable_entries() {
        let files = [r"C:\A.gif", r"C:\B.gif", r"C:\C.gif", r"C:\D.gif"].map(PathBuf::from);
        let order = RandomState::new();
        let mut cursor = files[0].clone();
        let mut seen = Vec::new();
        for _ in 0..3 {
            let index =
                next_shuffled_candidate(&files, &cursor, Some(&cursor), &order, |_| true).unwrap();
            assert_ne!(index, 0);
            assert!(!seen.contains(&index));
            seen.push(index);
            cursor = files[index].clone();
        }
        assert_eq!(
            next_shuffled_candidate(&files, &cursor, Some(&cursor), &order, |_| true),
            Some(0)
        );
        let first = next_shuffled_candidate(&files, &files[0], Some(&files[0]), &order, |_| true);
        assert_eq!(
            first,
            next_shuffled_candidate(&files, &files[0], Some(&files[0]), &order, |_| true)
        );
        assert_eq!(
            next_shuffled_candidate(&files, &files[0], Some(&files[0]), &order, |p| p
                == files[2]),
            Some(2)
        );
        assert_eq!(
            next_shuffled_candidate(&files, &files[0], Some(&files[0]), &order, |_| false),
            None
        );
    }

    #[test]
    fn updates_only_a_field_still_showing_the_playing_file() {
        let playing = Path::new(r"C:\A.gif");
        assert!(field_follows_playback(
            Some(Path::new(r"c:\a.GIF")),
            Some(playing)
        ));
        assert!(!field_follows_playback(
            Some(Path::new(r"C:\other.gif")),
            Some(playing)
        ));
        assert!(!field_follows_playback(None, Some(playing)));
        assert!(!field_follows_playback(Some(playing), None));
    }

    #[test]
    fn combines_pause_rules_for_playing_and_replacement_wallpapers() {
        for old_battery in [false, true] {
            for new_battery in [false, true] {
                for old_maximized in [false, true] {
                    for new_maximized in [false, true] {
                        let old = PausePolicy {
                            battery: old_battery,
                            maximized: old_maximized,
                        };
                        let new = PausePolicy {
                            battery: new_battery,
                            maximized: new_maximized,
                        };
                        let both = old.either(new);
                        assert_eq!(both.battery, old_battery || new_battery);
                        assert_eq!(both.maximized, old_maximized || new_maximized);
                        assert_eq!(both, new.either(old));
                    }
                }
            }
        }
    }

    #[test]
    fn current_player_pause_is_not_lost_when_next_player_disables_it() {
        use crate::fullscreen::{pause_for, Foreground, Rectangle};
        use crate::power::{battery_pause, PowerSource};
        let monitor = Rectangle {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let work_area = Rectangle {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        let foreground = Foreground::Window {
            bounds: work_area,
            monitor,
            maximized: true,
        };
        let playing = PausePolicy {
            battery: true,
            maximized: true,
        };
        let next = PausePolicy::default();
        let effective = playing.either(next);
        assert_eq!(pause_for(foreground, None, next.maximized), Some(false));
        assert_eq!(pause_for(foreground, None, effective.maximized), Some(true));
        assert_eq!(
            if effective.battery {
                battery_pause(PowerSource::Battery)
            } else {
                Some(false)
            },
            Some(true)
        );
        assert_eq!(
            if effective.battery {
                battery_pause(PowerSource::Unknown)
            } else {
                Some(false)
            },
            None
        );
    }
}
