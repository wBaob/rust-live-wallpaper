//! Scroll positions for a control window whose content can exceed its viewport.
pub const CONTENT_WIDTH: i32 = 570;
pub const CONTENT_HEIGHT: i32 = 1100;

pub fn clamp(position: i32, content: i32, page: i32) -> i32 {
    position.clamp(0, content.saturating_sub(page.max(0)).max(0))
}

pub fn command(current: i32, content: i32, page: i32, code: i32, track: i32) -> i32 {
    let page = page.max(1);
    let next = match code {
        0 => current.saturating_sub(32),
        1 => current.saturating_add(32),
        2 => current.saturating_sub(page),
        3 => current.saturating_add(page),
        4 | 5 => track,
        6 => 0,
        7 => content,
        _ => current,
    };
    clamp(next, content, page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_commands_stay_within_the_visible_range() {
        assert_eq!(clamp(500, 640, 400), 240);
        assert_eq!(clamp(-20, 640, 400), 0);
        assert_eq!(clamp(20, 640, 700), 0);
        assert_eq!(command(0, 640, 400, 1, 0), 32);
        assert_eq!(command(32, 640, 400, 3, 0), 240);
        assert_eq!(command(240, 640, 400, 6, 0), 0);
        assert_eq!(command(0, 640, 400, 5, 120), 120);
        assert_eq!(command(120, 640, 400, 8, 0), 120);
    }
}
