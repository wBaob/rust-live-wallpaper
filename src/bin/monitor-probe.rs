#[cfg(windows)]
#[allow(dead_code)]
#[path = "../monitors.rs"]
mod monitors;
#[cfg(windows)]
fn main() {
    match monitors::enumerate() {
        Ok(list) => {
            for m in list {
                println!(
                    "{}: ({}, {}) to ({}, {}), primary={}",
                    m.name, m.rect.left, m.rect.top, m.rect.right, m.rect.bottom, m.primary
                );
            }
        }
        Err(e) => {
            eprintln!("Monitor enumeration failed: {e}");
            std::process::exit(1);
        }
    }
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Windows required");
    std::process::exit(1);
}
