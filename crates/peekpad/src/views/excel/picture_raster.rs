//! 旋转/翻转图片用的 PNG data URI 转换缓存：标准位图由 `image` 解码，SVG 由 GPUI 的
//! SVG 渲染器光栅化，EMF/WMF 由 GDI/GDI+ 光栅化，统一编码成 PNG 嵌入合成 SVG。

use std::cell::RefCell;
use std::collections::VecDeque;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use gpui::{App, SvgSize};
use image::ImageDecoder as _;
use peekpad_core::excel::MediaImage;

use super::emf_raster;

const CACHE_LIMIT_BYTES: usize = 32 * 1024 * 1024;

struct CacheEntry {
    key: u64,
    bytes: usize,
    uri: Arc<String>,
}

thread_local! {
    static CACHE: RefCell<VecDeque<CacheEntry>> = const { RefCell::new(VecDeque::new()) };
}

/// 返回图片的 `data:image/png;base64,...`；同一图片（含 EMF/WMF 的目标像素尺寸）
/// 只转换并缓存一次。
pub(super) fn data_uri(
    cx: &App,
    image: &MediaImage,
    target_px: Option<(u32, u32)>,
) -> Option<Arc<String>> {
    let mut hasher = DefaultHasher::new();
    image.id.hash(&mut hasher);
    target_px.hash(&mut hasher);
    let key = hasher.finish();

    let cached = CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let pos = cache.iter().position(|entry| entry.key == key)?;
        let entry = cache.remove(pos)?;
        let uri = entry.uri.clone();
        cache.push_front(entry);
        Some(uri)
    });
    if let Some(uri) = cached {
        return Some(uri);
    }

    let png = if emf_raster::is_metafile_mime(image.mime) {
        let (width, height) = target_px?;
        let rgba = emf_raster::render_rgba(image.bytes.as_slice(), image.mime, width, height)?;
        encode_png_rgba(width, height, rgba)?
    } else if image.mime == "image/svg+xml" {
        svg_png(cx, image.bytes.as_slice())?
    } else {
        let cursor = std::io::Cursor::new(image.bytes.as_slice());
        let reader = image::ImageReader::new(cursor).with_guessed_format().ok()?;
        let mut decoder = reader.into_decoder().ok()?;
        let orientation = decoder.orientation().ok()?;
        let mut dynamic = image::DynamicImage::from_decoder(decoder).ok()?;
        dynamic.apply_orientation(orientation);
        let rgba = dynamic.to_rgba8();
        let (width, height) = rgba.dimensions();
        encode_png_rgba(width, height, rgba.into_raw())?
    };
    let uri = Arc::new(format!(
        "data:image/png;base64,{}",
        peekpad_core::excel::base64(&png)
    ));
    let bytes_len = uri.len();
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
                uri: uri.clone(),
            });
        }
    });
    Some(uri)
}

fn encode_png_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Option<Vec<u8>> {
    let buffer = image::RgbaImage::from_raw(width, height, rgba)?;
    let mut cursor = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(buffer)
        .write_to(&mut cursor, image::ImageFormat::Png)
        .ok()?;
    Some(cursor.into_inner())
}

fn svg_png(cx: &App, bytes: &[u8]) -> Option<Vec<u8>> {
    let renderer = cx.svg_renderer();
    let parsed = renderer.parse_svg(bytes).ok()?;
    let rendered = renderer.render_parsed(&parsed, SvgSize::ScaleFactor(1.0)).ok()?;
    let size = rendered.size(0);
    let width = size.width.0.max(0) as u32;
    let height = size.height.0.max(0) as u32;
    if width == 0 || height == 0 {
        return None;
    }
    let mut rgba = rendered.as_bytes(0)?.to_vec();
    // GPUI 的 RenderImage 是直通 alpha 的 BGRA；PNG 需要 RGBA。
    for pixel in rgba.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    encode_png_rgba(width, height, rgba)
}
