//! Scaling choices shared by the control window and playback host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    #[default]
    Contain,
    Fill,
    Stretch,
}
impl Fit {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "fit" => Some(Self::Contain),
            "fill" => Some(Self::Fill),
            "stretch" => Some(Self::Stretch),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Contain => "fit",
            Self::Fill => "fill",
            Self::Stretch => "stretch",
        }
    }
    pub fn index(self) -> usize {
        match self {
            Self::Contain => 0,
            Self::Fill => 1,
            Self::Stretch => 2,
        }
    }
    pub fn from_index(index: usize) -> Option<Self> {
        [Self::Contain, Self::Fill, Self::Stretch]
            .get(index)
            .copied()
    }
    pub fn mpv_args(self) -> [&'static str; 2] {
        match self {
            Self::Contain => ["--keepaspect=yes", "--panscan=0"],
            Self::Fill => ["--keepaspect=yes", "--panscan=1"],
            Self::Stretch => ["--keepaspect=no", "--panscan=0"],
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scaling_choices_round_trip_and_map_to_player_options() {
        for value in [Fit::Contain, Fit::Fill, Fit::Stretch] {
            assert_eq!(Fit::parse(value.name()), Some(value));
            assert_eq!(Fit::from_index(value.index()), Some(value));
        }
        assert_eq!(Fit::Fill.mpv_args(), ["--keepaspect=yes", "--panscan=1"]);
        assert_eq!(Fit::Stretch.mpv_args(), ["--keepaspect=no", "--panscan=0"]);
        assert_eq!(Fit::parse("unknown"), None);
        assert_eq!(Fit::from_index(3), None);
    }
}
