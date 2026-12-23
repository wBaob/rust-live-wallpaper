#[cfg(windows)]
#[allow(dead_code)]
#[path = "../session_lock.rs"]
mod session_lock;
#[cfg(windows)]
fn main() {
    match session_lock::SessionMonitor::new() {
        Ok(monitor) => println!("Initial session state: {:?}", monitor.state()),
        Err(e) => {
            eprintln!("Session probe failed: {e}");
            std::process::exit(1);
        }
    }
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Windows required");
    std::process::exit(1);
}
