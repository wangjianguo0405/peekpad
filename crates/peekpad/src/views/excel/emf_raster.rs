//! EMF / WMF 图元文件光栅化：用 Windows GDI 把字节还原成图元文件句柄，再交给 GDI+
//! 画进 32 位位图（保留透明背景与 EMF+ 记录），结果按内容缓存为 GPUI `RenderImage`。

use std::cell::RefCell;
use std::collections::VecDeque;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use gpui::RenderImage;

const CACHE_LIMIT_BYTES: usize = 32 * 1024 * 1024;
const MAX_RASTER_DIM: f32 = 4096.0;
const MAX_RASTER_AREA: f32 = 4_000_000.0;
const SUPERSAMPLE: f32 = 2.0;

struct CacheEntry {
    key: u64,
    bytes: usize,
    image: Arc<RenderImage>,
}

thread_local! {
    static CACHE: RefCell<VecDeque<CacheEntry>> = const { RefCell::new(VecDeque::new()) };
}

pub(super) fn is_metafile_mime(mime: &str) -> bool {
    matches!(mime, "image/x-emf" | "image/x-wmf")
}

/// 计算图元文件光栅化后的像素尺寸（逻辑尺寸 × 窗口缩放 × 2 倍超采样，带上限）。
pub(super) fn raster_size(logical_w: f32, logical_h: f32, window_scale: f32) -> (u32, u32) {
    let mut px_scale = window_scale.max(0.25) * SUPERSAMPLE;
    let max_dim = logical_w.max(logical_h) * px_scale;
    if max_dim > MAX_RASTER_DIM {
        px_scale *= MAX_RASTER_DIM / max_dim;
    }
    let area = logical_w * logical_h * px_scale * px_scale;
    if area > MAX_RASTER_AREA {
        px_scale *= (MAX_RASTER_AREA / area).sqrt();
    }
    (
        (logical_w * px_scale).round().max(1.0) as u32,
        (logical_h * px_scale).round().max(1.0) as u32,
    )
}

/// 按目标像素尺寸把 EMF/WMF 光栅化成 RGBA（直通 alpha，行优先）字节。
pub(super) fn render_rgba(
    bytes: &[u8],
    mime: &str,
    width: u32,
    height: u32,
) -> Option<Vec<u8>> {
    let mut pixels = render_metafile(bytes, mime, width, height)?;
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Some(pixels)
}

/// 把 EMF/WMF 光栅化成适用于 GPUI `paint_image` 的图片（返回宽高由逻辑尺寸与
/// 窗口缩放决定，2 倍超采样，大图按上限降采样），按字节内容与像素尺寸缓存。
pub(super) fn metafile_image(
    bytes: &[u8],
    mime: &str,
    logical_w: f32,
    logical_h: f32,
    window_scale: f32,
) -> Option<Arc<RenderImage>> {
    if bytes.is_empty() || logical_w <= 0.0 || logical_h <= 0.0 || !is_metafile_mime(mime) {
        return None;
    }
    let (px_w, px_h) = raster_size(logical_w, logical_h, window_scale);

    let mut hasher = DefaultHasher::new();
    mime.hash(&mut hasher);
    bytes.hash(&mut hasher);
    px_w.hash(&mut hasher);
    px_h.hash(&mut hasher);
    let key = hasher.finish();

    let cached = CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let pos = cache.iter().position(|entry| entry.key == key)?;
        let entry = cache.remove(pos)?;
        let image = entry.image.clone();
        cache.push_front(entry);
        Some(image)
    });
    if let Some(image) = cached {
        return Some(image);
    }

    let pixels = render_metafile(bytes, mime, px_w, px_h)?;
    let buffer = image::RgbaImage::from_raw(px_w, px_h, pixels)?;
    let image = Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]));
    let bytes_len = (px_w as usize)
        .saturating_mul(px_h as usize)
        .saturating_mul(4);
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let mut total: usize = cache.iter().map(|entry| entry.bytes).sum();
        while total + bytes_len > CACHE_LIMIT_BYTES {
            let Some(evicted) = cache.pop_back() else {
                break;
            };
            total -= evicted.bytes;
        }
        if bytes_len <= CACHE_LIMIT_BYTES {
            cache.push_front(CacheEntry {
                key,
                bytes: bytes_len,
                image: image.clone(),
            });
        }
    });
    Some(image)
}

/// 去掉 placeable WMF 的 22 字节 Aldus 头，返回标准 WMF 字节。
fn wmf_body(bytes: &[u8]) -> Option<&[u8]> {
    if bytes.len() >= 22 && bytes[0..4] == [0xD7, 0xCD, 0xC6, 0x9A] {
        let rest = &bytes[22..];
        return (rest.len() >= 18).then_some(rest);
    }
    if bytes.len() >= 18
        && matches!(u16::from_le_bytes([bytes[0], bytes[1]]), 1 | 2)
        && u16::from_le_bytes([bytes[2], bytes[3]]) == 9
        && matches!(
            u16::from_le_bytes([bytes[4], bytes[5]]),
            0x0100 | 0x0300 | 0x0400
        )
    {
        return Some(bytes);
    }
    None
}

#[cfg(windows)]
fn render_metafile(bytes: &[u8], mime: &str, width: u32, height: u32) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Gdi::{
        DeleteEnhMetaFile, DeleteMetaFile, SetEnhMetaFileBits, SetMetaFileBitsEx,
    };
    use windows::Win32::Graphics::GdiPlus::{
        BitmapData, GdiplusStartup, GdiplusStartupInput, GdiplusStartupOutput, GdipBitmapLockBits,
        GdipBitmapUnlockBits, GdipCreateBitmapFromScan0, GdipCreateMetafileFromEmf,
        GdipCreateMetafileFromWmf, GdipDeleteGraphics, GdipDisposeImage, GdipDrawImageRect,
        GdipGetImageGraphicsContext, GdipGraphicsClear, GdipSetCompositingQuality,
        GdipSetInterpolationMode, GdipSetPixelOffsetMode, GdipSetSmoothingMode, Rect,
        CompositingQuality, GpBitmap, GpGraphics, GpImage, GpMetafile, ImageLockMode,
        InterpolationMode, PixelOffsetMode, SmoothingMode, Status,
    };

    const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;

    fn ensure_gdiplus() -> bool {
        static READY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *READY.get_or_init(|| unsafe {
            let input = GdiplusStartupInput {
                GdiplusVersion: 1,
                ..Default::default()
            };
            let mut token = 0usize;
            let mut output = GdiplusStartupOutput::default();
            GdiplusStartup(&mut token, &input, &mut output) == Status(0)
        })
    }

    if !ensure_gdiplus() {
        return None;
    }
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return None;
    }

    unsafe {
        let mut metafile: *mut GpMetafile = std::ptr::null_mut();
        let created = if mime == "image/x-emf" {
            let hemf = SetEnhMetaFileBits(bytes);
            if hemf.0.is_null() {
                return None;
            }
            let status = GdipCreateMetafileFromEmf(hemf, true, &mut metafile);
            if status != Status(0) || metafile.is_null() {
                let _ = DeleteEnhMetaFile(Some(hemf));
                return None;
            }
            status
        } else if mime == "image/x-wmf" {
            let body = wmf_body(bytes)?;
            let hmf = SetMetaFileBitsEx(body);
            if hmf.0.is_null() {
                return None;
            }
            let status = GdipCreateMetafileFromWmf(hmf, true, std::ptr::null(), &mut metafile);
            if status != Status(0) || metafile.is_null() {
                let _ = DeleteMetaFile(hmf);
                return None;
            }
            status
        } else {
            return None;
        };
        if created != Status(0) || metafile.is_null() {
            return None;
        }

        let mut bitmap: *mut GpBitmap = std::ptr::null_mut();
        let bitmap_status = GdipCreateBitmapFromScan0(
            width as i32,
            height as i32,
            0,
            PIXEL_FORMAT_32BPP_ARGB,
            None,
            &mut bitmap,
        );
        if bitmap_status != Status(0) || bitmap.is_null() {
            let _ = GdipDisposeImage(metafile as *mut GpImage);
            return None;
        }

        let mut graphics: *mut GpGraphics = std::ptr::null_mut();
        let graphics_status =
            GdipGetImageGraphicsContext(bitmap as *mut GpImage, &mut graphics);
        if graphics_status != Status(0) || graphics.is_null() {
            let _ = GdipDisposeImage(bitmap as *mut GpImage);
            let _ = GdipDisposeImage(metafile as *mut GpImage);
            return None;
        }

        let _ = GdipSetSmoothingMode(graphics, SmoothingMode(4)); // AntiAlias
        let _ = GdipSetInterpolationMode(graphics, InterpolationMode(7)); // HighQualityBicubic
        let _ = GdipSetPixelOffsetMode(graphics, PixelOffsetMode(2)); // Half
        let _ = GdipSetCompositingQuality(graphics, CompositingQuality(2)); // HighQuality
        let _ = GdipGraphicsClear(graphics, 0x0000_0000);
        let _ = GdipDrawImageRect(
            graphics,
            metafile as *mut GpImage,
            0.0,
            0.0,
            width as f32,
            height as f32,
        );
        let _ = GdipDeleteGraphics(graphics);

        let mut data = BitmapData::default();
        let rect = Rect {
            X: 0,
            Y: 0,
            Width: width as i32,
            Height: height as i32,
        };
        let lock_status = GdipBitmapLockBits(
            bitmap,
            &rect,
            ImageLockMode(1).0 as u32, // Read
            PIXEL_FORMAT_32BPP_ARGB,
            &mut data,
        );
        let mut pixels = Vec::new();
        if lock_status == Status(0) && !data.Scan0.is_null() {
            let row_bytes = width as usize * 4;
            let stride = data.Stride as isize;
            pixels.resize(row_bytes * height as usize, 0);
            for y in 0..height as usize {
                let src = (data.Scan0 as *const u8).offset(y as isize * stride);
                std::ptr::copy_nonoverlapping(
                    src,
                    pixels.as_mut_ptr().add(y * row_bytes),
                    row_bytes,
                );
            }
            let _ = GdipBitmapUnlockBits(bitmap, &mut data);
        } else {
            pixels.clear();
        }
        let _ = GdipDisposeImage(bitmap as *mut GpImage);
        let _ = GdipDisposeImage(metafile as *mut GpImage);
        if pixels.is_empty() {
            None
        } else {
            Some(pixels)
        }
    }
}

#[cfg(not(windows))]
fn render_metafile(_bytes: &[u8], _mime: &str, _width: u32, _height: u32) -> Option<Vec<u8>> {
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{COLORREF, RECT};
    use windows::Win32::Graphics::Gdi::{
        CloseEnhMetaFile, CloseMetaFile, CreateEnhMetaFileW, CreateMetaFileW, CreateSolidBrush,
        DeleteObject, DeleteEnhMetaFile, DeleteMetaFile, Ellipse, GetEnhMetaFileBits,
        GetMetaFileBitsEx, Rectangle, SelectObject, HBRUSH, HDC, HGDIOBJ,
    };
    use windows::core::PCWSTR;

    fn red_brush() -> HBRUSH {
        unsafe { CreateSolidBrush(COLORREF(0x0000_00FF)) }
    }

    fn make_emf() -> Vec<u8> {
        unsafe {
            let frame = RECT {
                left: 0,
                top: 0,
                right: 2646,
                bottom: 1323,
            };
            let hdc = CreateEnhMetaFileW(None, PCWSTR::null(), Some(&frame), PCWSTR::null());
            assert!(!hdc.0.is_null());
            let brush = red_brush();
            let old = SelectObject(hdc, HGDIOBJ(brush.0));
            let _ = Rectangle(hdc, 0, 0, 100, 50);
            SelectObject(hdc, old);
            let _ = DeleteObject(HGDIOBJ(brush.0));
            let hemf = CloseEnhMetaFile(hdc);
            let size = GetEnhMetaFileBits(hemf, None) as usize;
            let mut bytes = vec![0u8; size];
            let got = GetEnhMetaFileBits(hemf, Some(&mut bytes)) as usize;
            bytes.truncate(got);
            let _ = DeleteEnhMetaFile(Some(hemf));
            bytes
        }
    }

    fn make_wmf() -> Vec<u8> {
        unsafe {
            let hdc: HDC = CreateMetaFileW(PCWSTR::null());
            assert!(!hdc.0.is_null());
            let brush = red_brush();
            let old = SelectObject(hdc, HGDIOBJ(brush.0));
            let _ = Rectangle(hdc, 0, 0, 100, 50);
            SelectObject(hdc, old);
            let _ = DeleteObject(HGDIOBJ(brush.0));
            let hmf = CloseMetaFile(hdc);
            let size = GetMetaFileBitsEx(hmf, 0, None) as usize;
            let mut bytes = vec![0u8; size];
            let got =
                GetMetaFileBitsEx(hmf, size as u32, Some(bytes.as_mut_ptr().cast())) as usize;
            bytes.truncate(got);
            let _ = DeleteMetaFile(hmf);
            bytes
        }
    }

    fn centre_pixel(pixels: &[u8], w: u32, h: u32) -> [u8; 4] {
        let at = ((h / 2) * w + (w / 2)) as usize * 4;
        [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
    }

    #[test]
    fn rasterizes_emf_and_wmf_to_bgra_pixels() {
        let emf = make_emf();
        let pixels = render_metafile(&emf, "image/x-emf", 40, 20).expect("emf pixels");
        assert_eq!(pixels.len(), 40 * 20 * 4);
        let centre = centre_pixel(&pixels, 40, 20);
        assert_eq!(centre, [0, 0, 255, 255], "BGRA red");

        let wmf = make_wmf();
        let pixels = render_metafile(&wmf, "image/x-wmf", 40, 20).expect("wmf pixels");
        let centre = centre_pixel(&pixels, 40, 20);
        assert_eq!(centre, [0, 0, 255, 255], "BGRA red");
    }

    #[test]
    fn strips_the_placeable_wmf_header() {
        let mut placeable = vec![0u8; 22];
        placeable[0..4].copy_from_slice(&[0xD7, 0xCD, 0xC6, 0x9A]);
        placeable.extend_from_slice(&make_wmf());
        let pixels = render_metafile(&placeable, "image/x-wmf", 40, 20).expect("placeable wmf");
        assert_eq!(centre_pixel(&pixels, 40, 20), [0, 0, 255, 255]);
    }

    #[test]
    fn emf_with_matching_frame_draws_the_whole_picture() {
        let emf = unsafe {
            // 240×120 px at 96 DPI = 6350×3175 hundredths of a millimetre.
            let frame = RECT {
                left: 0,
                top: 0,
                right: 6350,
                bottom: 3175,
            };
            let hdc = CreateEnhMetaFileW(None, PCWSTR::null(), Some(&frame), PCWSTR::null());
            let bg = CreateSolidBrush(COLORREF(0x00F2_F2F2));
            let red = CreateSolidBrush(COLORREF(0x0000_00CC));
            let blue = CreateSolidBrush(COLORREF(0x00CC_6600));
            let old = SelectObject(hdc, HGDIOBJ(bg.0));
            let _ = Rectangle(hdc, 0, 0, 240, 120);
            SelectObject(hdc, HGDIOBJ(red.0));
            let _ = Rectangle(hdc, 16, 16, 104, 104);
            SelectObject(hdc, HGDIOBJ(blue.0));
            let _ = Ellipse(hdc, 128, 16, 216, 104);
            SelectObject(hdc, old);
            for brush in [bg, red, blue] {
                let _ = DeleteObject(HGDIOBJ(brush.0));
            }
            let hemf = CloseEnhMetaFile(hdc);
            let size = GetEnhMetaFileBits(hemf, None) as usize;
            let mut bytes = vec![0u8; size];
            let got = GetEnhMetaFileBits(hemf, Some(&mut bytes)) as usize;
            bytes.truncate(got);
            let _ = DeleteEnhMetaFile(Some(hemf));
            bytes
        };
        let pixels = render_metafile(&emf, "image/x-emf", 240, 120).expect("emf pixels");
        let at = |x: usize, y: usize| -> [u8; 4] {
            let index = (y * 240 + x) * 4;
            [
                pixels[index],
                pixels[index + 1],
                pixels[index + 2],
                pixels[index + 3],
            ]
        };
        let bg = at(2, 2);
        assert!(bg[0] > 230 && bg[1] > 230 && bg[2] > 230 && bg[3] == 255, "bg {bg:?}");
        let red = at(30, 30);
        assert!(red[2] > 180 && red[0] < 40 && red[3] == 255, "red {red:?}");
        let blue = at(172, 60);
        assert!(
            blue[0] > 170 && blue[1] > 80 && blue[1] < 130 && blue[2] < 40 && blue[3] == 255,
            "blue {blue:?}"
        );
    }

    #[test]
    fn metafile_image_caches_and_rejects_bad_bytes() {
        let emf = make_emf();
        let first = metafile_image(&emf, "image/x-emf", 40.0, 20.0, 1.0).expect("image");
        let second = metafile_image(&emf, "image/x-emf", 40.0, 20.0, 1.0).expect("cached");
        assert_eq!(first.id, second.id, "same bytes/size share the cached image");
        assert!(metafile_image(b"not a metafile", "image/x-emf", 40.0, 20.0, 1.0).is_none());
    }
}
