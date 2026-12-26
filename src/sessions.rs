//! Tracks independent wallpaper processes and prevents overlapping desktop targets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Desktop,
    Monitor(String),
}
impl Target {
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Desktop, Self::Desktop) => true,
            (Self::Monitor(a), Self::Monitor(b)) => a.eq_ignore_ascii_case(b),
            _ => false,
        }
    }
    fn overlaps(&self, other: &Self) -> bool {
        matches!(self, Self::Desktop) || matches!(other, Self::Desktop) || self.same(other)
    }
}
pub struct Sessions<T> {
    entries: Vec<(Target, T)>,
}
impl<T> Default for Sessions<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}
impl<T> Sessions<T> {
    pub fn get(&self, target: &Target) -> Option<&T> {
        self.entries
            .iter()
            .find(|(existing, _)| existing.same(target))
            .map(|(_, value)| value)
    }
    pub fn contains(&self, target: &Target) -> bool {
        self.get(target).is_some()
    }
    pub fn has_conflict(&self, target: &Target) -> bool {
        self.entries
            .iter()
            .any(|(existing, _)| existing.overlaps(target))
    }
    pub fn remove_conflicts(&mut self, target: &Target) {
        self.entries.retain(|(old, _)| !old.overlaps(target));
    }
    pub fn insert(&mut self, target: Target, player: T) {
        self.remove_conflicts(&target);
        self.entries.push((target, player));
    }
    pub fn remove(&mut self, target: &Target) -> bool {
        let before = self.entries.len();
        self.entries.retain(|(old, _)| !old.same(target));
        before != self.entries.len()
    }
    pub fn extract_if(
        &mut self,
        mut predicate: impl FnMut(&Target, &mut T) -> bool,
    ) -> Vec<(Target, T)> {
        let mut extracted = Vec::new();
        for (target, mut value) in std::mem::take(&mut self.entries) {
            if predicate(&target, &mut value) {
                extracted.push((target, value));
            } else {
                self.entries.push((target, value));
            }
        }
        extracted
    }
    pub fn clear(&mut self) {
        self.entries.clear();
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn retain_mut(&mut self, mut f: impl FnMut(&Target, &mut T) -> bool) {
        self.entries
            .retain_mut(|(target, player)| f(target, player));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_monitors_and_desktop_exclusivity() {
        let mut s = Sessions::default();
        s.insert(Target::Monitor("DISPLAY1".into()), 1);
        s.insert(Target::Monitor("DISPLAY2".into()), 2);
        assert!(s.contains(&Target::Monitor("display1".into())));
        assert_eq!(s.get(&Target::Monitor("display1".into())), Some(&1));
        assert_eq!(s.get(&Target::Desktop), None);
        assert!(!s.contains(&Target::Desktop));
        assert!(s.has_conflict(&Target::Desktop));
        assert!(!s.has_conflict(&Target::Monitor("DISPLAY3".into())));
        assert_eq!(s.len(), 2);
        s.insert(Target::Monitor("display1".into()), 3);
        assert_eq!(s.len(), 2);
        assert!(s.remove(&Target::Monitor("DISPLAY1".into())));
        assert_eq!(s.len(), 1);
        s.insert(Target::Desktop, 4);
        assert_eq!(s.len(), 1);
        assert!(!s.remove(&Target::Monitor("DISPLAY2".into())));
        s.insert(Target::Monitor("DISPLAY2".into()), 5);
        assert_eq!(s.len(), 1);
        assert!(!s.remove(&Target::Desktop));
        assert!(s.remove(&Target::Monitor("display2".into())));
        assert_eq!(s.len(), 0);
    }
    #[test]
    fn replacement_preserves_active_session_until_candidate_is_ready() {
        let mut active = Sessions::default();
        let mut pending = Sessions::default();
        let target = Target::Monitor("DISPLAY1".into());
        active.insert(target.clone(), "old");
        pending.insert(target.clone(), ("bad", false));
        let failed = pending.extract_if(|_, candidate| !candidate.1);
        assert_eq!(failed.len(), 1);
        assert_eq!(active.entries[0].1, "old");
        pending.insert(target.clone(), ("new", true));
        assert_eq!(active.entries[0].1, "old");
        let ready = pending.extract_if(|_, candidate| candidate.1);
        for (target, (player, _)) in ready {
            active.insert(target, player);
        }
        assert_eq!(active.entries[0].1, "new");
        assert_eq!(pending.len(), 0);
    }
    #[test]
    fn pending_desktop_and_monitors_cancel_conflicting_candidates() {
        let mut pending = Sessions::default();
        pending.insert(Target::Monitor("A".into()), 1);
        pending.insert(Target::Monitor("B".into()), 2);
        pending.insert(Target::Desktop, 3);
        assert_eq!(pending.len(), 1);
        assert!(!pending.remove(&Target::Monitor("A".into())));
        assert!(pending.remove(&Target::Desktop));
        assert_eq!(pending.len(), 0);
    }
    #[test]
    fn drops_removed_sessions_and_can_prune_failed_ones() {
        use std::{cell::Cell, rc::Rc};
        struct Mark(Rc<Cell<u32>>);
        impl Drop for Mark {
            fn drop(&mut self) {
                self.0.set(self.0.get() + 1);
            }
        }
        let count = Rc::new(Cell::new(0));
        let mut s = Sessions::default();
        s.insert(Target::Monitor("A".into()), Mark(count.clone()));
        s.insert(Target::Monitor("B".into()), Mark(count.clone()));
        s.retain_mut(|target, _| *target != Target::Monitor("A".into()));
        assert_eq!(count.get(), 1);
        s.clear();
        assert_eq!(count.get(), 2);
    }
}
