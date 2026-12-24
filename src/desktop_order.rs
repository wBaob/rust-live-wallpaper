//! Check that the desktop icon view precedes the host in the sibling order.

const MAX_SIBLINGS: usize = 4096;

pub fn is_above<T: Copy + Eq>(host: T, icon: T, mut previous: impl FnMut(T) -> Option<T>) -> bool {
    let mut current = host;
    for _ in 0..MAX_SIBLINGS {
        let Some(next) = previous(current) else {
            return false;
        };
        if next == icon {
            return true;
        }
        if next == current || next == host {
            return false;
        }
        current = next;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_concurrent_hosts_below_the_icon_view() {
        // Z-order from top to bottom: icons, second host, first host.
        let previous = |id| match id {
            3 => Some(2),
            2 => Some(1),
            _ => None,
        };
        assert!(is_above(3, 1, previous));
        assert!(is_above(2, 1, previous));
        assert!(!is_above(1, 3, previous));
        assert!(!is_above(3, 4, previous));
    }

    #[test]
    fn stops_on_broken_or_cyclic_order() {
        assert!(!is_above(3, 1, |_| None));
        assert!(!is_above(3, 1, Some));
        assert!(!is_above(3, 1, |id| Some(if id == 3 { 4 } else { 3 })));
        assert!(!is_above(3, 1, |id| Some(if id == 3 {
            4
        } else if id == 4 {
            5
        } else {
            4
        })));
    }
}
