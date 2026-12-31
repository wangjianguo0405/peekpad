//! 用 GPUI 的 SVG 渲染器把动态生成的 SVG（形状的渐变/图案填充、旋转文字）光栅化并缓存，
//! 再作为图片贴回画布。GPUI 画布没有路径裁剪和旋转变换，光栅化是等价实现
//! SheetLens 中 SVG `<pattern>`/`<radialGradient>` 与 CSS/SVG 旋转文字的途径。

use std::cell::RefCell;
use std::collections::VecDeque;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use gpui::{
    App, Bounds, Corners, DevicePixels, Hsla, Pixels, RenderImage, Size, SvgSize, Window,
};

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

/// SVG 数字格式：最多 4 位小数并去掉末尾 0，避免坐标里出现长浮点尾巴。
pub(super) fn svg_num(value: f32) -> String {
    if !value.is_finite() {
        return "0".to_owned();
    }
    let mut text = format!("{value:.4}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    if text == "-0" || text.is_empty() {
        "0".to_owned()
    } else {
        text
    }
}

/// XML 文本/属性转义（形状文本、字体名等）。
pub(super) fn xml_escape(text: &str, attribute: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            '\'' if attribute => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// GPUI 颜色（Hsla）转 CSS `#RRGGBB` 与透明度。
pub(super) fn css_color(color: Hsla) -> (String, f32) {
    let h = (color.h.rem_euclid(1.0)) * 6.0;
    let s = color.s.clamp(0.0, 1.0);
    let l = color.l.clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let channel = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    (
        format!("#{:02X}{:02X}{:02X}", channel(r), channel(g), channel(b)),
        color.a.clamp(0.0, 1.0),
    )
}

/// 构造 SVG `font-family` 属性值：给定已映射到本机的字体族列表，补上 CJK 回退与 `sans-serif`。
pub(super) fn svg_font_family(faces: &[&str]) -> String {
    const FALLBACKS: &[&str] = &[
        "Yu Gothic UI",
        "Meiryo",
        "MS PGothic",
        "MS UI Gothic",
        "Microsoft YaHei UI",
        "Segoe UI",
    ];
    let mut names: Vec<String> = Vec::new();
    let mut push = |name: &str| {
        let name = name.trim().trim_matches('"').trim();
        if name.is_empty() {
            return;
        }
        if names.iter().any(|known| known.eq_ignore_ascii_case(name)) {
            return;
        }
        names.push(name.replace(['"', '\''], ""));
    };
    for face in faces {
        push(face);
    }
    for face in FALLBACKS {
        push(face);
    }
    let mut out: Vec<String> = names.iter().map(|name| format!("\"{name}\"")).collect();
    out.push("\"sans-serif\"".to_owned());
    out.join(", ")
}

fn rasterize(
    window: &Window,
    cx: &mut App,
    svg: &str,
    width: f32,
    height: f32,
    salt: Option<u64>,
) -> Option<Arc<RenderImage>> {
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let scale = window.scale_factor().max(0.25) * SUPERSAMPLE;
    let mut px_scale = scale;
    let max_dim = width.max(height) * px_scale;
    if max_dim > MAX_RASTER_DIM {
        px_scale *= MAX_RASTER_DIM / max_dim;
    }
    let area = width * height * px_scale * px_scale;
    if area > MAX_RASTER_AREA {
        px_scale *= (MAX_RASTER_AREA / area).sqrt();
    }
    let px_w = (width * px_scale).round().max(1.0) as i32;
    let px_h = (height * px_scale).round().max(1.0) as i32;

    let mut hasher = DefaultHasher::new();
    match salt {
        Some(salt) => {
            1u8.hash(&mut hasher);
            salt.hash(&mut hasher);
        }
        None => {
            0u8.hash(&mut hasher);
            svg.hash(&mut hasher);
        }
    }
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

    let renderer = cx.svg_renderer();
    let parsed = renderer.parse_svg(svg.as_bytes()).ok()?;
    let image = renderer
        .render_parsed(
            &parsed,
            SvgSize::ExactSize(Size::new(DevicePixels(px_w), DevicePixels(px_h))),
        )
        .ok()?;
    let size = image.size(0);
    let bytes = (size.width.0.max(0) as usize)
        .saturating_mul(size.height.0.max(0) as usize)
        .saturating_mul(4);
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let mut total: usize = cache.iter().map(|entry| entry.bytes).sum();
        while total + bytes > CACHE_LIMIT_BYTES {
            let Some(evicted) = cache.pop_back() else { break };
            total -= evicted.bytes;
        }
        if bytes <= CACHE_LIMIT_BYTES {
            cache.push_front(CacheEntry {
                key,
                bytes,
                image: image.clone(),
            });
        }
    });
    Some(image)
}

/// 把 SVG 按其逻辑包围盒光栅化后贴到 `bounds`；返回是否成功绘制。
pub(super) fn paint_svg_image(
    window: &mut Window,
    cx: &mut App,
    svg: &str,
    bounds: Bounds<Pixels>,
) -> bool {
    paint_svg_image_inner(window, cx, svg, bounds, None)
}

/// 同 [`paint_svg_image`]，但缓存键用调用方给的 `salt`（避免对包含大段
/// base64 图片数据的 SVG 反复做全量哈希）；`salt` 必须覆盖所有影响画面内容的输入。
pub(super) fn paint_svg_image_keyed(
    window: &mut Window,
    cx: &mut App,
    svg: &str,
    bounds: Bounds<Pixels>,
    salt: u64,
) -> bool {
    paint_svg_image_inner(window, cx, svg, bounds, Some(salt))
}

fn paint_svg_image_inner(
    window: &mut Window,
    cx: &mut App,
    svg: &str,
    bounds: Bounds<Pixels>,
    salt: Option<u64>,
) -> bool {
    let width = bounds.size.width.as_f32();
    let height = bounds.size.height.as_f32();
    let Some(image) = rasterize(window, cx, svg, width, height, salt) else {
        return false;
    };
    window
        .paint_image(bounds, bounds, Corners::default(), image, 0, false)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_num_trims_and_sanitises() {
        assert_eq!(svg_num(0.0), "0");
        assert_eq!(svg_num(-0.0), "0");
        assert_eq!(svg_num(12.5), "12.5");
        assert_eq!(svg_num(1.0 / 3.0), "0.3333");
        assert_eq!(svg_num(f32::NAN), "0");
    }

    #[test]
    fn colours_and_font_lists_are_css_ready() {
        let red: Hsla = gpui::rgb(0xff0000).into();
        assert_eq!(css_color(red), ("#FF0000".to_owned(), 1.0));
        let family = svg_font_family(&["Microsoft YaHei UI"]);
        assert!(family.starts_with("\"Microsoft YaHei UI\", \"Yu Gothic UI\""));
        assert!(family.ends_with("\"sans-serif\""));
        assert_eq!(xml_escape("a<&\"b", true), "a&lt;&amp;&quot;b");
        assert_eq!(xml_escape("a<&\"b", false), "a&lt;&amp;\"b");
    }
}
