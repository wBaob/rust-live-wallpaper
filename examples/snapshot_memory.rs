//! Headless comparison of the old and current HTML snapshot decoders.
//!
//! Run `generate <path>` (4K) or `generate-8k <path>`, then `current <path>`
//! as a separate process. `verify-8k <path>` checks every pixel of the 8K
//! synthetic fixture. `old <path>` retains the previous 32-million-pixel limit.
//! An optional third argument writes decoded bytes for comparison.
//! The generated PNG is synthetic; peak working set is process-wide.
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../src/web_snapshot.rs"]
mod web_snapshot;

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use std::{env, fs, io::Cursor, time::Instant};
    use windows_sys::Win32::System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
        Threading::GetCurrentProcess,
    };

    let mut args = env::args_os().skip(1);
    let mode = args
        .next()
        .ok_or("Expected generate, generate-8k, old, current, or verify-8k")?;
    let path = args.next().ok_or("Expected fixture path")?;
    let output = args.next();
    if args.next().is_some() {
        return Err("Too many arguments".into());
    }
    if mode == "generate" || mode == "generate-8k" {
        if output.is_some() {
            return Err("Generate accepts only a fixture path".into());
        }
        let (width, height) = if mode == "generate-8k" {
            (7680u32, 4320u32)
        } else {
            (3840u32, 2160u32)
        };
        let mut state = 0x4a71_b2c3u32;
        let mut raw = vec![0u8; width as usize * height as usize * 4];
        for (index, pixel) in raw.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if mode == "generate-8k" {
                let x = index as u32 % width;
                let y = index as u32 / width;
                pixel[..3].copy_from_slice(&[(x / 32) as u8, (y / 32) as u8, ((x + y) / 64) as u8]);
            } else {
                for channel in &mut pixel[..3] {
                    state ^= state << 13;
                    state ^= state >> 17;
                    state ^= state << 5;
                    *channel = state as u8;
                }
            }
            pixel[3] = 255;
        }
        let image = image::RgbaImage::from_raw(width, height, raw).ok_or("Invalid image")?;
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image).write_to(&mut png, image::ImageFormat::Png)?;
        let response = serde_json::json!({"data": STANDARD.encode(png.into_inner())});
        serde_json::to_writer(fs::File::create_new(path)?, &response)?;
        println!("Generated synthetic {width}x{height} snapshot response.");
        return Ok(());
    }

    let json = fs::read_to_string(path)?;
    let started = Instant::now();
    let pixels = if mode == "current" || mode == "verify-8k" {
        let (width, height, pixels) = web_snapshot::decode(&json)?;
        if mode == "verify-8k" && (width, height) != (7680, 4320) {
            return Err("Unexpected 8K dimensions".into());
        }
        pixels
    } else if mode == "old" {
        let response: serde_json::Value = serde_json::from_str(&json)?;
        let data = response
            .get("data")
            .and_then(|value| value.as_str())
            .ok_or("Missing data")?;
        let bytes = STANDARD.decode(data)?;
        let dimensions =
            image::ImageReader::with_format(Cursor::new(&bytes), image::ImageFormat::Png)
                .into_dimensions()?;
        if dimensions.0 == 0
            || dimensions.1 == 0
            || u64::from(dimensions.0) * u64::from(dimensions.1) > 32_000_000
        {
            return Err("Invalid dimensions".into());
        }
        let image =
            image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)?.to_rgba8();
        let mut pixels = image.into_raw();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 0;
        }
        pixels
    } else {
        return Err("Expected generate, generate-8k, old, current, or verify-8k".into());
    };
    let elapsed = started.elapsed();
    if mode == "verify-8k" {
        for (index, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
            let x = index as u32 % 7680;
            let y = index as u32 / 7680;
            let expected = [((x + y) / 64) as u8, (y / 32) as u8, (x / 32) as u8, 0];
            if *pixel != expected {
                return Err(format!("Unexpected decoded pixel at ({x}, {y})").into());
            }
        }
        println!("All synthetic 8K pixels matched.");
    }
    let checksum = pixels
        .iter()
        .fold(0u64, |sum, byte| sum.wrapping_add(u64::from(*byte)));
    let mut memory = PROCESS_MEMORY_COUNTERS_EX {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    if unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&mut memory as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
            memory.cb,
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error().into());
    }
    println!(
        "mode={}; seconds={:.3}; peak_working_set_mib={:.2}; peak_commit_mib={:.2}; checksum={}",
        mode.to_string_lossy(),
        elapsed.as_secs_f64(),
        memory.PeakWorkingSetSize as f64 / 1_048_576.0,
        memory.PeakPagefileUsage as f64 / 1_048_576.0,
        checksum
    );
    if let Some(path) = output {
        use std::io::Write;
        fs::File::create_new(path)?.write_all(&pixels)?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("This benchmark requires Windows.");
}
