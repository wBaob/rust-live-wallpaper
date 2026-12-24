use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Debug, PartialEq, Eq)]
pub enum PowerSource {
    Battery,
    Ac,
    Unknown,
}

fn classify(ac_line_status: u8) -> PowerSource {
    match ac_line_status {
        0 => PowerSource::Battery,
        1 => PowerSource::Ac,
        _ => PowerSource::Unknown,
    }
}

pub fn observe() -> PowerSource {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
        PowerSource::Unknown
    } else {
        classify(status.ACLineStatus)
    }
}

pub fn battery_pause(source: PowerSource) -> Option<bool> {
    match source {
        PowerSource::Battery => Some(true),
        PowerSource::Ac => Some(false),
        PowerSource::Unknown => None,
    }
}

pub fn combine(first: Option<bool>, second: Option<bool>) -> Option<bool> {
    match (first, second) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (Some(false), Some(false)) => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn power_status_maps_unknown_conservatively() {
        assert_eq!(battery_pause(classify(0)), Some(true));
        assert_eq!(battery_pause(classify(1)), Some(false));
        assert_eq!(battery_pause(classify(255)), None);
        assert_eq!(battery_pause(classify(2)), None);
    }
    #[test]
    fn any_known_pause_wins_and_unknown_does_not_resume() {
        for a in [None, Some(false), Some(true)] {
            for b in [None, Some(false), Some(true)] {
                let expected = if a == Some(true) || b == Some(true) {
                    Some(true)
                } else if a == Some(false) && b == Some(false) {
                    Some(false)
                } else {
                    None
                };
                assert_eq!(combine(a, b), expected);
            }
        }
    }
}
