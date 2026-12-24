use std::path::{Path, PathBuf};

use crate::error::AppError;

/// Generates a medium-sized PNG thumbnail for a video file in `thumbnails_dir`.
/// Returns `Ok(Some(path))` if a video frame thumbnail was extracted, or `Ok(None)` if unavailable.
pub fn generate_thumbnail(
    video_path: &Path,
    thumbnails_dir: &Path,
) -> Result<Option<PathBuf>, AppError> {
    if !video_path.exists() {
        return Ok(None);
    }

    std::fs::create_dir_all(thumbnails_dir)?;
    let hash = fnv1a_64(video_path.to_string_lossy().as_bytes());
    let output_path = thumbnails_dir.join(format!("{hash:016x}.png"));

    if output_path.exists() {
        return Ok(Some(output_path));
    }

    #[cfg(windows)]
    {
        use std::fs::File;
        use std::io::BufWriter;
        use image::ImageEncoder;
        use image::codecs::png::{CompressionType, FilterType, PngEncoder};

        match extract_windows_thumbnail(video_path, 360, 204) {
            Some(img) => {
                let file = File::create(&output_path)?;
                let writer = BufWriter::new(file);
                let encoder = PngEncoder::new_with_quality(
                    writer,
                    CompressionType::Fast,
                    FilterType::Sub,
                );
                encoder.write_image(
                    img.as_raw(),
                    img.width(),
                    img.height(),
                    image::ExtendedColorType::Rgba8,
                )?;
                Ok(Some(output_path))
            }
            None => Ok(None),
        }
    }

    #[cfg(not(windows))]
    {
        let _ = (video_path, output_path);
        Ok(None)
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

#[cfg(windows)]
fn extract_windows_thumbnail(path: &Path, width: i32, height: i32) -> Option<image::RgbaImage> {
    use std::ffi::c_void;
    use std::iter::once;
    use std::os::windows::ffi::OsStrExt;

    use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, SIZE};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS,
        DeleteDC, DeleteObject, GetDIBits, GetObjectW, HBITMAP, HDC, HGDIOBJ,
    };
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
        SIIGBF_THUMBNAILONLY,
    };
    use windows::core::PCWSTR;

    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: `self.0` is true only when `CoInitializeEx` succeeded on this thread.
                unsafe { CoUninitialize() };
            }
        }
    }

    struct BitmapGuard(HBITMAP);
    impl Drop for BitmapGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: `self.0` is a valid HBITMAP owned by this function.
                unsafe {
                    let _ = DeleteObject(HGDIOBJ(self.0.0));
                }
            }
        }
    }

    struct DcGuard(HDC);
    impl Drop for DcGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: `self.0` is a memory DC created by `CreateCompatibleDC`.
                unsafe {
                    let _ = DeleteDC(self.0);
                }
            }
        }
    }

    // SAFETY: Initializing COM apartment on the current worker thread.
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let should_uninit = hr.is_ok();
    if hr.is_err() && hr != RPC_E_CHANGED_MODE {
        return None;
    }
    let _com = ComGuard(should_uninit);

    let wide_path: Vec<u16> = path.as_os_str().encode_wide().chain(once(0)).collect();

    // SAFETY: `wide_path` is null-terminated UTF-16 and valid for the duration of the call.
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide_path.as_ptr()), None) }.ok()?;

    // SAFETY: `factory` is a valid COM interface pointer; `GetImage` returns an owned HBITMAP.
    let hbitmap = unsafe {
        factory.GetImage(
            SIZE {
                cx: width,
                cy: height,
            },
            SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK,
        )
    }
    .ok()?;
    let _bmp = BitmapGuard(hbitmap);

    let mut bmp_info = BITMAP::default();
    let struct_size = i32::try_from(std::mem::size_of::<BITMAP>()).ok()?;
    // SAFETY: `hbitmap` is valid and `bmp_info` is properly sized and aligned.
    let copied = unsafe {
        GetObjectW(
            HGDIOBJ(hbitmap.0),
            struct_size,
            Some((&raw mut bmp_info).cast::<c_void>()),
        )
    };
    if copied == 0 || bmp_info.bmWidth <= 0 || bmp_info.bmHeight <= 0 {
        return None;
    }

    let w = u32::try_from(bmp_info.bmWidth).ok()?;
    let h = u32::try_from(bmp_info.bmHeight).ok()?;
    let buf_len = usize::try_from(w)
        .ok()?
        .checked_mul(usize::try_from(h).ok()?)?
        .checked_mul(4)?;
    let mut pixels = vec![0u8; buf_len];

    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: u32::try_from(std::mem::size_of::<BITMAPINFOHEADER>()).ok()?,
            biWidth: bmp_info.bmWidth,
            biHeight: -bmp_info.bmHeight,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    // SAFETY: `CreateCompatibleDC(None)` creates a memory DC compatible with the screen.
    let hdc = unsafe { CreateCompatibleDC(None) };
    if hdc.is_invalid() {
        return None;
    }
    let _dc = DcGuard(hdc);

    // SAFETY: `pixels` has exact capacity `w * h * 4` bytes matching `bi`.
    let scan_lines = unsafe {
        GetDIBits(
            hdc,
            hbitmap,
            0,
            h,
            Some(pixels.as_mut_ptr().cast::<c_void>()),
            &raw mut bi,
            DIB_RGB_COLORS,
        )
    };
    if scan_lines == 0 {
        return None;
    }

    // Windows DIBs are BGRA; convert to RGBA and ensure opaque alpha if Windows left it zeroed.
    let (chunks, _) = pixels.as_chunks_mut::<4>();
    let mut has_nonzero_alpha = false;
    for chunk in chunks {
        chunk.swap(0, 2);
        if chunk[3] != 0 {
            has_nonzero_alpha = true;
        }
    }
    if !has_nonzero_alpha {
        let (chunks, _) = pixels.as_chunks_mut::<4>();
        for chunk in chunks {
            chunk[3] = 255;
        }
    }

    image::RgbaImage::from_raw(w, h, pixels)
}
