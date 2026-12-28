//! An in-memory snapshot of the WebView, used only while playback is paused.
use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::{io::Cursor, ptr};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{CreateDIBSection, DeleteObject, BITMAPINFO, BI_RGB, DIB_RGB_COLORS, HBITMAP},
    UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, IsWindow, SendMessageW, SetLayeredWindowAttributes,
        SetWindowPos, IMAGE_BITMAP, LWA_ALPHA, STM_SETIMAGE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
        WS_CHILD, WS_DISABLED, WS_EX_LAYERED, WS_EX_TRANSPARENT,
    },
};

const MAX_CAPTURE_BYTES: usize = 128 * 1024 * 1024;
const MAX_PIXELS: u64 = 32_000_000;

fn trace(message: &str) {
    if std::env::var_os("WALLPAPER_WEB_TRACE").is_some() {
        eprintln!("Snapshot: {message}");
    }
}

fn decode(json: &str) -> Result<(u32, u32, Vec<u8>), String> {
    if json.len() > MAX_CAPTURE_BYTES {
        return Err("Web snapshot is too large.".into());
    }
    let response: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let data = response
        .get("data")
        .and_then(|value| value.as_str())
        .ok_or("Web snapshot is missing image data.")?;
    let bytes = STANDARD.decode(data).map_err(|e| e.to_string())?;
    let dimensions = image::ImageReader::with_format(Cursor::new(&bytes), image::ImageFormat::Png)
        .into_dimensions()
        .map_err(|e| e.to_string())?;
    if dimensions.0 == 0
        || dimensions.1 == 0
        || u64::from(dimensions.0) * u64::from(dimensions.1) > MAX_PIXELS
    {
        return Err("Web snapshot dimensions are too large.".into());
    }
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    let mut pixels = image.into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 0;
    }
    Ok((dimensions.0, dimensions.1, pixels))
}

pub struct Snapshot {
    window: HWND,
    bitmap: HBITMAP,
}

pub struct Placement {
    pub parent: HWND,
    pub insert_after: HWND,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub layered: bool,
}

impl Snapshot {
    pub fn create(placement: Placement, json: &str) -> Result<Self, String> {
        let (width, height, pixels) = decode(json)?;
        if std::env::var_os("WALLPAPER_WEB_TRACE").is_some() {
            let center = ((height as usize / 2) * width as usize + (width as usize / 2)) * 4;
            eprintln!(
                "Snapshot dimensions: {width}x{height}; center RGB: {},{},{}",
                pixels[center + 2],
                pixels[center + 1],
                pixels[center]
            );
        }
        let width = i32::try_from(width).map_err(|_| "Invalid snapshot width.")?;
        let height = i32::try_from(height).map_err(|_| "Invalid snapshot height.")?;
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of_val(&info.bmiHeader) as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut destination = ptr::null_mut();
        let bitmap = unsafe {
            CreateDIBSection(
                ptr::null_mut(),
                &info,
                DIB_RGB_COLORS,
                &mut destination,
                ptr::null_mut(),
                0,
            )
        };
        if bitmap.is_null() || destination.is_null() {
            if !bitmap.is_null() {
                unsafe { DeleteObject(bitmap.cast()) };
            }
            return Err("Could not create web snapshot bitmap.".into());
        }
        trace("bitmap created");
        unsafe {
            ptr::copy_nonoverlapping(pixels.as_ptr(), destination.cast::<u8>(), pixels.len());
        }
        let class: Vec<u16> = "STATIC".encode_utf16().chain(Some(0)).collect();
        // SS_BITMAP. Layered desktop windows also use SS_REALSIZECONTROL.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TRANSPARENT | if placement.layered { WS_EX_LAYERED } else { 0 },
                class.as_ptr(),
                ptr::null(),
                WS_CHILD | WS_DISABLED | 0x0e | if placement.layered { 0x40 } else { 0 },
                placement.x,
                placement.y,
                placement.width,
                placement.height,
                placement.parent,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        if window.is_null() {
            let error = std::io::Error::last_os_error();
            unsafe {
                DeleteObject(bitmap.cast());
            }
            return Err(format!("Could not create web snapshot window: {error}"));
        }
        let snapshot = Self { window, bitmap };
        trace("window created");
        if placement.layered
            && unsafe { SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA) } == 0
        {
            return Err("Could not enable web snapshot composition.".into());
        }
        trace("composition prepared");
        unsafe {
            SendMessageW(window, STM_SETIMAGE, IMAGE_BITMAP as usize, bitmap as isize);
        }
        trace("bitmap assigned");
        if unsafe {
            SetWindowPos(
                window,
                placement.insert_after,
                placement.x,
                placement.y,
                placement.width,
                placement.height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        } == 0
        {
            return Err("Could not display web snapshot.".into());
        }
        trace("window shown");
        Ok(snapshot)
    }

    pub fn window(&self) -> HWND {
        self.window
    }
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(self.window) != 0 {
                DestroyWindow(self.window);
            }
            DeleteObject(self.bitmap.cast());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_capture_to_top_down_bgr_bitmap_bytes() {
        let image = image::RgbaImage::from_raw(1, 1, vec![12, 34, 56, 255]).unwrap();
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let response = serde_json::json!({"data": STANDARD.encode(png.into_inner())}).to_string();
        assert_eq!(decode(&response).unwrap(), (1, 1, vec![56, 34, 12, 0]));
        assert!(decode("{}").is_err());
        assert!(decode(r#"{"data":"not base64!"}"#).is_err());
    }
}
