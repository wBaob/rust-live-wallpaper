# Rust Live Wallpaper

An early-stage Rust live wallpaper project for Windows. The current program is a read-only diagnostic, not a wallpaper application yet.

## Desktop diagnostic

Run `cargo run --release` on Windows to list Explorer desktop window classes and process IDs. It does not create, move, or attach windows. The output helps investigate compatibility; finding an icon view alone does not prove that animated wallpaper will work.

The diagnostic lists descendant windows flat, so indentation does not represent a full hierarchy. It does not print window titles or paths.

## Status

Video playback, desktop attachment, a user interface, multiple-monitor support, and performance measurements are not implemented. The Windows desktop layout varies between releases and must be validated on actual systems.
