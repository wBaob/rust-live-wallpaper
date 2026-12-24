#[cfg(windows)]
#[path = "../fullscreen.rs"]
mod fullscreen;
fn main() {
    #[cfg(windows)]
    println!(
        "{:?}",
        fullscreen::pause_for(fullscreen::observe(), None, false)
    );
    #[cfg(not(windows))]
    {
        eprintln!("Windows required");
        std::process::exit(1);
    }
}
