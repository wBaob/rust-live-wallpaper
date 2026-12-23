#[cfg(windows)]
#[path = "../fullscreen.rs"]
mod fullscreen;
fn main() {
    #[cfg(windows)]
    println!("{:?}", fullscreen::observe());
    #[cfg(not(windows))]
    {
        eprintln!("Windows required");
        std::process::exit(1);
    }
}
