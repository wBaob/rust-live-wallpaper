//! Presents the desktop and discovered monitor identities without silently changing a saved choice.
#[derive(Debug, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    pub device: Option<String>,
    pub available: bool,
}
pub fn choices(devices: &[(String, bool)], saved: Option<&str>) -> (Vec<Choice>, usize) {
    let mut result = vec![Choice {
        label: "Entire desktop".into(),
        device: None,
        available: true,
    }];
    for (name, primary) in devices {
        if result.iter().any(|c| {
            c.device
                .as_deref()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        }) {
            continue;
        }
        result.push(Choice {
            label: format!("{name}{}", if *primary { " (primary)" } else { "" }),
            device: Some(name.clone()),
            available: true,
        });
    }
    let selected = if let Some(name) = saved {
        match result.iter().position(|c| {
            c.device
                .as_deref()
                .is_some_and(|v| v.eq_ignore_ascii_case(name))
        }) {
            Some(index) => index,
            None => {
                result.push(Choice {
                    label: format!("Unavailable: {name}"),
                    device: Some(name.into()),
                    available: false,
                });
                result.len() - 1
            }
        }
    } else {
        0
    };
    (result, selected)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reconnecting_a_selected_monitor_restores_the_same_choice() {
        let (disconnected, index) = choices(&[("A".into(), true)], Some("B"));
        assert!(!disconnected[index].available);
        let selected = disconnected[index].device.as_deref();
        let (reconnected, index) = choices(&[("A".into(), true), ("b".into(), false)], selected);
        assert!(reconnected[index].available);
        assert_eq!(reconnected[index].device.as_deref(), Some("b"));
    }
    #[test]
    fn restores_known_and_preserves_unavailable_monitor() {
        let displays = vec![("DISPLAY1".into(), true), ("DISPLAY2".into(), false)];
        let (a, i) = choices(&displays, Some("display2"));
        assert_eq!(a[i].device.as_deref(), Some("DISPLAY2"));
        assert!(a[i].available);
        let (b, i) = choices(&displays, Some("DISPLAY9"));
        assert_eq!(b[i].device.as_deref(), Some("DISPLAY9"));
        assert!(!b[i].available);
        let (_, i) = choices(&displays, None);
        assert_eq!(i, 0);
    }
}
