//! 图片视图：由 GPUI 的 `img` 元素按路径解码（PNG/JPEG/GIF/WebP/BMP/ICO/TIFF/AVIF/SVG）。

use gpui::{AnyElement, App, ClickEvent, Context, Div, Window, div, img, prelude::*, px};
use peekpad_core::Document;

use crate::app::Peekpad;
use crate::i18n::{t, t_fmt};
use crate::theme;

pub const IMAGE_ZOOM_STEP: f32 = 0.1;
pub const MIN_IMAGE_ZOOM: f32 = 0.1;
pub const MAX_IMAGE_ZOOM: f32 = 8.0;
/// 状态栏、文件标签与工具栏占掉的高度估计（用于“适合窗口”）。
const CHROME_HEIGHT: f32 = 40.0 + 24.0 + 34.0 + 32.0;

pub struct ImageState {
    /// `None` 表示适合窗口；`Some(scale)` 是显式倍率（1.0 = 100%）。
    pub zoom: Option<f32>,
}

impl Default for ImageState {
    fn default() -> Self {
        Self { zoom: None }
    }
}

impl ImageState {
    pub fn effective_zoom(&self, natural: Option<(u32, u32)>, viewport: (f32, f32)) -> f32 {
        if let Some(zoom) = self.zoom {
            return zoom;
        }
        let Some((w, h)) = natural else {
            return 1.0;
        };
        if w == 0 || h == 0 {
            return 1.0;
        }
        let avail_w = (viewport.0 - 48.0).max(64.0);
        let avail_h = (viewport.1 - CHROME_HEIGHT - 48.0).max(64.0);
        let scale = (avail_w / w as f32).min(avail_h / h as f32).min(1.0);
        scale.clamp(MIN_IMAGE_ZOOM, MAX_IMAGE_ZOOM)
    }

    /// 从“适合窗口”切到显式倍率时的起点。
    pub fn current_scale(&self, natural: Option<(u32, u32)>, viewport: (f32, f32)) -> f32 {
        self.effective_zoom(natural, viewport)
    }
}

fn sep() -> Div {
    div()
        .w(px(1.0))
        .h(px(14.0))
        .flex_shrink_0()
        .bg(theme::border())
}

fn tool_button(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let mut button = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(24.0))
        .px(px(8.0))
        .rounded(px(4.0))
        .text_size(theme::ui_px(12.0))
        .whitespace_nowrap()
        .child(t(label));
    button = if enabled {
        button
            .text_color(theme::foreground())
            .hover(|style| style.bg(theme::accent()))
            .on_click(listener)
    } else {
        button.text_color(theme::muted_foreground()).opacity(0.45)
    };
    button.into_any_element()
}

/// SVG 没有可读的位图尺寸：从文件头里找 width/height 数值，找不到就按 512。
fn svg_size(path: &std::path::Path) -> (u32, u32) {
    use std::io::Read;
    let mut head = [0u8; 1024];
    let Ok(mut file) = std::fs::File::open(path) else {
        return (512, 512);
    };
    let n = file.read(&mut head).unwrap_or(0);
    let text = String::from_utf8_lossy(&head[..n]);
    let attr = |name: &str| -> Option<u32> {
        let idx = text.find(&format!("{name}=\""))?;
        let rest = &text[idx + name.len() + 2..];
        let end = rest.find('"')?;
        rest[..end].trim().trim_end_matches("px").parse::<f32>().ok().map(|v| v as u32)
    };
    match (attr("width"), attr("height")) {
        (Some(w), Some(h)) if w > 0 && h > 0 => (w, h),
        _ => (512, 512),
    }
}

pub fn render(app: &Peekpad, window: &mut Window, cx: &mut Context<Peekpad>) -> AnyElement {
    let Some(doc) = app.active_doc() else {
        return div().into_any_element();
    };
    let Document::Image(image) = &doc.doc else {
        return div().into_any_element();
    };
    let state = doc.image.as_ref();
    let viewport = window.viewport_size();
    let viewport = (viewport.width.as_f32(), viewport.height.as_f32());

    let is_svg = image
        .path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("svg"))
        .unwrap_or(false);
    let natural = match (image.width, image.height) {
        (Some(w), Some(h)) => Some((w, h)),
        _ => {
            if is_svg {
                Some(svg_size(&image.path))
            } else {
                None
            }
        }
    };

    let zoom = state
        .map(|s| s.effective_zoom(natural, viewport))
        .unwrap_or(1.0);
    let fit = state.map(|s| s.zoom.is_none()).unwrap_or(true);
    let pct = (zoom * 100.0).round() as i32;

    let info = match natural {
        Some((w, h)) => t_fmt("status.pixels", &[&w.to_string(), &h.to_string()]),
        None => t("image.readSizeFailed"),
    };

    let bar = div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap(px(8.0))
        .h(px(34.0))
        .px(px(12.0))
        .border_b_1()
        .border_color(theme::border())
        .bg(theme::muted())
        .text_size(theme::ui_px(12.0))
        .child(div().text_color(theme::muted_foreground()).child(info))
        .child(sep())
        .child(tool_button(
            "image-fit",
            "image.fitWindow",
            !fit,
            cx.listener(|this, _: &ClickEvent, _, cx| this.image_fit(cx)),
        ))
        .child(tool_button(
            "image-zoom-out",
            "−",
            zoom > MIN_IMAGE_ZOOM + 0.001,
            cx.listener(|this, _: &ClickEvent, window, cx| {
                this.image_zoom_by(-IMAGE_ZOOM_STEP, window, cx)
            }),
        ))
        .child(
            div()
                .id("image-zoom-100")
                .w(px(46.0))
                .flex()
                .justify_center()
                .text_color(theme::foreground())
                .hover(|style| style.underline())
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.image_zoom_to(1.0, window, cx)
                }))
                .child(format!("{pct}%")),
        )
        .child(tool_button(
            "image-zoom-in",
            "+",
            zoom < MAX_IMAGE_ZOOM - 0.001,
            cx.listener(|this, _: &ClickEvent, window, cx| {
                this.image_zoom_by(IMAGE_ZOOM_STEP, window, cx)
            }),
        ));

    let mut body = div()
        .id("image-scroll")
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .bg(theme::muted())
        .py(px(16.0));

    match natural {
        Some((w, h)) => {
            let dw = (w as f32 * zoom).max(1.0);
            let dh = (h as f32 * zoom).max(1.0);
            body = body.child(
                img(image.path.clone())
                    .w(px(dw))
                    .h(px(dh)),
            );
        }
        None => {
            body = body.child(
                div()
                    .text_color(theme::muted_foreground())
                    .child(t("image.previewFailed")),
            );
        }
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(bar)
        .child(body)
        .into_any_element()
}
