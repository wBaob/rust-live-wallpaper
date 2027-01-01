//! Scroll positions for a control window whose content can exceed its viewport.
pub const CONTENT_WIDTH: i32 = 570;
pub const CONTENT_HEIGHT: i32 = 1435;

/// Keep space for the status field while leaving at least half of a small window for controls.
pub fn status_reserve(client_height: i32) -> i32 {
    (client_height.max(0) / 2).min(64)
}

pub fn viewport_height(client_height: i32) -> i32 {
    client_height.max(0) - status_reserve(client_height)
}

pub fn status_rect(client_width: i32, client_height: i32) -> Option<(i32, i32, i32, i32)> {
    let width = client_width.max(0);
    let height = client_height.max(0);
    let reserve = status_reserve(height);
    if width == 0 || reserve == 0 {
        return None;
    }
    let horizontal_padding = (width / 4).min(6);
    let vertical_padding = (reserve / 4).min(4);
    Some((
        horizontal_padding,
        height - reserve + vertical_padding,
        width - 2 * horizontal_padding,
        reserve - 2 * vertical_padding,
    ))
}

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

    #[test]
    fn status_reserves_space_and_stays_inside_small_windows() {
        assert_eq!(viewport_height(400), 336);
        assert_eq!(status_rect(500, 400), Some((6, 340, 488, 56)));
        assert_eq!(viewport_height(20), 10);
        assert_eq!(status_rect(10, 20), Some((2, 12, 6, 6)));
        assert_eq!(status_rect(0, 20), None);
        assert_eq!(status_rect(20, 0), None);
    }
}
