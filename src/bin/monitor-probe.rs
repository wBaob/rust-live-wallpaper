#[cfg(windows)]
#[allow(dead_code)]
#[path = "../monitors.rs"]
mod monitors;
#[cfg(windows)]
fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args == ["--benchmark"] {
        const SAMPLES: u32 = 1000;
        let mut total = std::time::Duration::ZERO;
        let mut maximum = std::time::Duration::ZERO;
        for _ in 0..SAMPLES {
            let start = std::time::Instant::now();
            if let Err(error) = monitors::enumerate() {
                eprintln!("Monitor enumeration failed: {error}");
                std::process::exit(1);
            }
            let elapsed = start.elapsed();
            total += elapsed;
            maximum = maximum.max(elapsed);
        }
        println!(
            "1000 enumerations: mean {:.3} ms, max {:.3} ms",
            total.as_secs_f64() * 1000.0 / f64::from(SAMPLES),
            maximum.as_secs_f64() * 1000.0
        );
        return;
    }
    if !args.is_empty() {
        eprintln!("Usage: monitor-probe [--benchmark]");
        std::process::exit(1);
    }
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
