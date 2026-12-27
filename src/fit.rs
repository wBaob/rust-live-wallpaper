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
/// Fit a display aspect ratio within a bounded preview window.
#[allow(dead_code)] // The control window uses this; the playback host does not.
pub fn preview_dimensions(width: u32, height: u32) -> Option<(u32, u32)> {
    if width == 0 || height == 0 {
        return None;
    }
    let (width, height) = (u64::from(width), u64::from(height));
    if width * 360 > height * 640 {
        Some((640, ((height * 640 + width / 2) / width).max(1) as u32))
    } else {
        Some((((width * 360 + height / 2) / height).max(1) as u32, 360))
    }
}
/// Calculate the preview size for the bounding rectangle of one or more displays.
#[allow(dead_code)] // The control window uses this; the playback host does not.
pub fn preview_display_bounds(rectangles: &[(i32, i32, i32, i32)]) -> Option<(u32, u32)> {
    let &(left, top, right, bottom) = rectangles.first()?;
    if rectangles.iter().any(|&(l, t, r, b)| r <= l || b <= t) {
        return None;
    }
    let (left, top, right, bottom) = rectangles.iter().skip(1).fold(
        (
            i64::from(left),
            i64::from(top),
            i64::from(right),
            i64::from(bottom),
        ),
        |(left, top, right, bottom), &(l, t, r, b)| {
            (
                left.min(i64::from(l)),
                top.min(i64::from(t)),
                right.max(i64::from(r)),
                bottom.max(i64::from(b)),
            )
        },
    );
    preview_dimensions(
        u32::try_from(right - left).ok()?,
        u32::try_from(bottom - top).ok()?,
    )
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
    #[test]
    fn preview_dimensions_preserve_aspect_within_bounds() {
        assert_eq!(preview_dimensions(1920, 1080), Some((640, 360)));
        assert_eq!(preview_dimensions(1024, 768), Some((480, 360)));
        assert_eq!(preview_dimensions(1080, 1920), Some((203, 360)));
        assert_eq!(preview_dimensions(u32::MAX, 1), Some((640, 1)));
        assert_eq!(preview_dimensions(1, u32::MAX), Some((1, 360)));
        assert_eq!(preview_dimensions(0, 1080), None);
        assert_eq!(preview_dimensions(1920, 0), None);
    }
    #[test]
    fn preview_display_bounds_handle_negative_coordinates_and_invalid_displays() {
        assert_eq!(
            preview_display_bounds(&[(-1920, 0, 0, 1080), (0, 0, 1920, 1080)]),
            Some((640, 180))
        );
        assert_eq!(
            preview_display_bounds(&[(0, -1080, 1920, 0), (0, 0, 1920, 1080)]),
            Some((320, 360))
        );
        assert_eq!(preview_display_bounds(&[]), None);
        assert_eq!(preview_display_bounds(&[(1, 1, 1, 20)]), None);
        assert_eq!(
            preview_display_bounds(&[(0, 0, 1920, 1080), (5, 5, 2, 9)]),
            None
        );
        assert_eq!(
            preview_display_bounds(&[(i32::MIN, 0, i32::MAX, 1)]),
            Some((640, 1))
        );
    }
}
