//! An in-memory snapshot of the WebView, used only while playback is paused.
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Deserialize;
use std::{borrow::Cow, io::Cursor, ptr};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{CreateDIBSection, DeleteObject, BITMAPINFO, BI_RGB, DIB_RGB_COLORS, HBITMAP},
    UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, IsWindow, SendMessageW, SetLayeredWindowAttributes,
        SetWindowPos, IMAGE_BITMAP, LWA_ALPHA, STM_SETIMAGE, SWP_NOACTIVATE, SWP_NOZORDER,
        SWP_SHOWWINDOW, WS_CHILD, WS_DISABLED, WS_EX_LAYERED, WS_EX_TRANSPARENT,
    },
};

const MAX_CAPTURE_BYTES: usize = 128 * 1024 * 1024;
// Allow standard 8K UHD while retaining a strict bound on decoded memory.
const MAX_PIXELS: u64 = 7680 * 4320;

pub type Pixels = (u32, u32, Vec<u8>);

#[derive(Deserialize)]
struct CaptureResponse<'a> {
    #[serde(borrow)]
    data: Cow<'a, str>,
}

pub fn decode(json: &str) -> Result<Pixels, String> {
    if json.len() > MAX_CAPTURE_BYTES {
        return Err("Web snapshot is too large.".into());
    }
    let response: CaptureResponse<'_> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let bytes = STANDARD
        .decode(response.data.as_bytes())
        .map_err(|e| e.to_string())?;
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
        .map_err(|e| e.to_string())?;
    drop(bytes);
    let mut pixels = image.into_rgba8().into_raw();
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
    pub fn create(placement: Placement, frame: Pixels) -> Result<Self, String> {
        let (width, height, pixels) = frame;
        let pixel_count = u64::from(width) * u64::from(height);
        if pixel_count == 0 || pixel_count > MAX_PIXELS || pixel_count * 4 != pixels.len() as u64 {
            return Err("Invalid web snapshot pixels.".into());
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
        unsafe {
            ptr::copy_nonoverlapping(pixels.as_ptr(), destination.cast::<u8>(), pixels.len());
        }
        let class: Vec<u16> = "STATIC".encode_utf16().chain(Some(0)).collect();
        // SS_BITMAP | SS_REALSIZECONTROL scales the frame to the current viewport.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TRANSPARENT | if placement.layered { WS_EX_LAYERED } else { 0 },
                class.as_ptr(),
                ptr::null(),
                WS_CHILD | WS_DISABLED | 0x0e | 0x40,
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
        if placement.layered
            && unsafe { SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA) } == 0
        {
            return Err("Could not enable web snapshot composition.".into());
        }
        unsafe {
            SendMessageW(window, STM_SETIMAGE, IMAGE_BITMAP as usize, bitmap as isize);
        }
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
        Ok(snapshot)
    }

    pub fn window(&self) -> HWND {
        self.window
    }

    pub fn resize(&self, x: i32, y: i32, width: i32, height: i32) -> Result<(), String> {
        if unsafe {
            SetWindowPos(
                self.window,
                ptr::null_mut(),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
        } == 0
        {
            return Err(format!(
                "Could not resize web snapshot: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(())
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
        let encoded = STANDARD.encode(png.into_inner());
        let response = serde_json::json!({"data": encoded}).to_string();
        assert_eq!(decode(&response).unwrap(), (1, 1, vec![56, 34, 12, 0]));
        let escaped = format!(
            r#"{{"data":"\u{:04x}{}"}}"#,
            encoded.as_bytes()[0],
            &encoded[1..]
        );
        assert_eq!(decode(&escaped).unwrap(), (1, 1, vec![56, 34, 12, 0]));
        assert!(decode("{}").is_err());
        assert!(decode(r#"{"data":"not base64!"}"#).is_err());
    }

    #[test]
    fn capture_data_is_borrowed_without_copy_and_accepts_json_escapes() {
        let plain: CaptureResponse<'_> = serde_json::from_str(r#"{"data":"AA/BB"}"#).unwrap();
        assert!(matches!(plain.data, Cow::Borrowed("AA/BB")));
        let escaped: CaptureResponse<'_> = serde_json::from_str(r#"{"data":"AA\/BB"}"#).unwrap();
        assert_eq!(escaped.data.as_ref(), "AA/BB");
        assert!(matches!(escaped.data, Cow::Owned(_)));
    }

    #[test]
    fn decodes_rgb_png_without_an_alpha_channel() {
        let image = image::RgbImage::from_raw(2, 1, vec![21, 32, 43, 54, 65, 76]).unwrap();
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let response = serde_json::json!({"data": STANDARD.encode(png.into_inner())}).to_string();
        assert_eq!(
            decode(&response).unwrap(),
            (2, 1, vec![43, 32, 21, 0, 76, 65, 54, 0])
        );
    }

    #[test]
    fn rejects_larger_than_8k_snapshot_before_decoding_pixels() {
        let image = image::RgbaImage::from_raw(1, 1, vec![1, 2, 3, 255]).unwrap();
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let mut png = png.into_inner();
        // Valid IHDR for 8192 x 4320 RGBA, including the chunk CRC. The tiny
        // image data remains invalid for these dimensions and must not be read.
        png[16..33].copy_from_slice(&[
            0, 0, 0x20, 0, 0, 0, 0x10, 0xe0, 8, 6, 0, 0, 0, 0xcc, 0x8d, 0x74, 0x89,
        ]);
        let response = serde_json::json!({"data": STANDARD.encode(png)}).to_string();
        assert_eq!(
            decode(&response).unwrap_err(),
            "Web snapshot dimensions are too large."
        );
    }

    #[test]
    fn creates_8k_snapshot_bitmap_on_isolated_runner() {
        if std::env::var("GITHUB_ACTIONS").as_deref() != Ok("true")
            || std::env::var("RUNNER_ENVIRONMENT").as_deref() != Ok("github-hosted")
            || std::env::var("WALLPAPER_CI_SNAPSHOT_TESTS").as_deref() != Ok("1")
        {
            eprintln!("Skipping desktop bitmap test outside the isolated CI runner.");
            return;
        }
        use windows_sys::Win32::Graphics::Gdi::{
            CreateCompatibleDC, DeleteDC, GdiFlush, GetObjectW, GetPixel, SelectObject, DIBSECTION,
            HDC,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetParent, WS_OVERLAPPED};

        struct Parent(HWND);
        impl Drop for Parent {
            fn drop(&mut self) {
                unsafe { DestroyWindow(self.0) };
            }
        }
        struct MemoryDc(HDC);
        impl Drop for MemoryDc {
            fn drop(&mut self) {
                unsafe { DeleteDC(self.0) };
            }
        }
        let class: Vec<u16> = "STATIC".encode_utf16().chain(Some(0)).collect();
        let parent = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                ptr::null(),
                WS_OVERLAPPED,
                0,
                0,
                320,
                240,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        assert!(!parent.is_null(), "Could not create hidden test parent");
        let parent = Parent(parent);
        let width = 7680u32;
        let height = 4320u32;
        let len = width as usize * height as usize * 4;
        let markers: [(usize, [u8; 4]); 3] = [
            (0, [11, 22, 33, 0]),
            (((1234 * width as usize) + 5678) * 4, [44, 55, 66, 0]),
            (len - 4, [77, 88, 99, 0]),
        ];
        for layered in [false, true] {
            let mut pixels = vec![0u8; len];
            for (offset, marker) in markers {
                pixels[offset..offset + 4].copy_from_slice(&marker);
            }
            let snapshot = Snapshot::create(
                Placement {
                    parent: parent.0,
                    insert_after: ptr::null_mut(),
                    x: 0,
                    y: 0,
                    width: 320,
                    height: 240,
                    layered,
                },
                (width, height, pixels),
            )
            .expect("Could not create 8K snapshot bitmap");
            assert_eq!(unsafe { GetParent(snapshot.window()) }, parent.0);
            let mut info = DIBSECTION::default();
            let size = std::mem::size_of::<DIBSECTION>() as i32;
            let received = unsafe {
                GetObjectW(
                    snapshot.bitmap.cast(),
                    size,
                    (&mut info as *mut DIBSECTION).cast(),
                )
            };
            assert_eq!(received, size);
            assert_eq!(
                (
                    info.dsBm.bmWidth,
                    info.dsBm.bmHeight,
                    info.dsBm.bmWidthBytes,
                    info.dsBm.bmBitsPixel
                ),
                (7680, 4320, 7680 * 4, 32)
            );
            assert!(!info.dsBm.bmBits.is_null());
            let bitmap = unsafe { std::slice::from_raw_parts(info.dsBm.bmBits.cast::<u8>(), len) };
            for (offset, marker) in markers {
                assert_eq!(&bitmap[offset..offset + 4], &marker);
            }
            // GetObject may report a positive height for top-down DIBs.
            // Read GDI coordinates to verify the actual orientation.
            let dc = unsafe { CreateCompatibleDC(ptr::null_mut()) };
            assert!(!dc.is_null(), "Could not create memory DC");
            let dc = MemoryDc(dc);
            let previous = unsafe { SelectObject(dc.0, snapshot.bitmap.cast()) };
            assert!(!previous.is_null(), "Could not select snapshot bitmap");
            assert_ne!(unsafe { GdiFlush() }, 0);
            assert_eq!(unsafe { GetPixel(dc.0, 0, 0) }, 0x000b1621);
            assert_eq!(unsafe { GetPixel(dc.0, 5678, 1234) }, 0x002c3742);
            assert_eq!(unsafe { GetPixel(dc.0, 7679, 4319) }, 0x004d5863);
            assert!(!unsafe { SelectObject(dc.0, previous) }.is_null());
            drop(dc);
            let window = snapshot.window();
            drop(snapshot);
            assert_eq!(
                unsafe { IsWindow(window) },
                0,
                "Snapshot window was not destroyed"
            );
        }
    }
}
