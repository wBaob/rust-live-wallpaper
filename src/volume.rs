//! Wallpaper audio level, with silence as the default.
pub fn parse(value: &str) -> Option<u8> {
    value.parse::<u8>().ok().filter(|volume| *volume <= 100)
}

pub fn mpv_args(volume: u8) -> Vec<String> {
    if volume == 0 {
        vec!["--audio=no".into()]
    } else {
        vec!["--volume-max=100".into(), format!("--volume={volume}")]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_level_is_bounded_and_muted_by_default() {
        assert_eq!(parse("0"), Some(0));
        assert_eq!(parse("100"), Some(100));
        assert_eq!(parse("101"), None);
        assert_eq!(parse("-1"), None);
        assert_eq!(parse(""), None);
        assert_eq!(mpv_args(0), ["--audio=no"]);
        assert_eq!(mpv_args(25), ["--volume-max=100", "--volume=25"]);
    }
}
