//! PDF 视图：把当前页光栅化成位图（hayro），再用 GPUI 的 `img` 元素显示。

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, RenderImage, Window, div, img, prelude::*, px,
};
use image::{Frame, ImageBuffer, Rgba};
use peekpad_core::Document;
use peekpad_core::pdf::PdfDoc;

use crate::app::Peekpad;
use crate::i18n::{t, t_fmt};
use crate::theme;

pub const PDF_ZOOM_STEP: f32 = 0.1;
pub const MIN_PDF_ZOOM: f32 = 0.1;
pub const MAX_PDF_ZOOM: f32 = 4.0;

pub struct PdfState {
    pub page: usize,
    pub zoom: f32,
    /// (页码, 缩放百分比) → (位图, 显示宽, 显示高)
    pub cache: HashMap<(usize, u32), (Arc<RenderImage>, f32, f32)>,
    pub error: Option<String>,
}

impl Default for PdfState {
    fn default() -> Self {
        Self {
            page: 0,
            zoom: 1.0,
            cache: HashMap::new(),
            error: None,
        }
    }
}

impl PdfState {
    pub fn key(&self) -> (usize, u32) {
        (self.page, (self.zoom * 100.0).round() as u32)
    }

    /// 当前页还没渲染过就渲染并缓存。
    pub fn ensure_rendered(&mut self, doc: &PdfDoc) {
        let key = self.key();
        if self.cache.contains_key(&key) {
            return;
        }
        match doc.render_page(key.0, self.zoom) {
            Ok(rendered) => {
                match ImageBuffer::<Rgba<u8>, _>::from_raw(
                    rendered.width,
                    rendered.height,
                    rendered.rgba,
                ) {
                    Some(buffer) => {
                        let frame = Frame::new(buffer);
                        let image = Arc::new(RenderImage::new(vec![frame]));
                        if self.cache.len() > 16 {
                            self.cache.clear();
                        }
                        self.cache.insert(
                            key,
                            (image, rendered.width as f32, rendered.height as f32),
                        );
                        self.error = None;
                    }
                    None => self.error = Some(t("pdf.bitmapSizeMismatch")),
                }
            }
            Err(err) => self.error = Some(t_fmt("pdf.renderFailed", &[&err.to_string()])),
        }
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

pub fn render(app: &Peekpad, cx: &mut Context<Peekpad>) -> AnyElement {
    let Some(doc) = app.active_doc() else {
        return div().into_any_element();
    };
    let Document::Pdf(pdf) = &doc.doc else {
        return div().into_any_element();
    };
    let state = doc.pdf.as_ref();
    let page_count = pdf.page_count();
    let (page, zoom) = state.map(|s| (s.page, s.zoom)).unwrap_or((0, 1.0));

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
        .child(tool_button(
            "pdf-prev",
            "pdf.prevPage",
            page > 0,
            cx.listener(|this, _: &ClickEvent, _, cx| this.pdf_page_by(-1, cx)),
        ))
        .child(t_fmt("status.pageOfTotal", &[&(page + 1).to_string(), &page_count.max(1).to_string()]))
        .child(tool_button(
            "pdf-next",
            "pdf.nextPage",
            page + 1 < page_count,
            cx.listener(|this, _: &ClickEvent, _, cx| this.pdf_page_by(1, cx)),
        ))
        .child(sep())
        .child(tool_button(
            "pdf-zoom-out",
            "−",
            zoom > MIN_PDF_ZOOM + 0.001,
            cx.listener(|this, _: &ClickEvent, _, cx| this.pdf_zoom_by(-PDF_ZOOM_STEP, cx)),
        ))
        .child(
            div()
                .id("pdf-zoom-reset")
                .w(px(46.0))
                .flex()
                .justify_center()
                .text_color(theme::foreground())
                .hover(|style| style.underline())
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.pdf_zoom_reset(cx)))
                .child(format!("{}%", (zoom * 100.0).round() as i32)),
        )
        .child(tool_button(
            "pdf-zoom-in",
            "+",
            zoom < MAX_PDF_ZOOM - 0.001,
            cx.listener(|this, _: &ClickEvent, _, cx| this.pdf_zoom_by(PDF_ZOOM_STEP, cx)),
        ));

    let mut scroll = div()
        .id("pdf-scroll")
        .flex()
        .flex_col()
        .items_center()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .bg(theme::muted())
        .py(px(16.0))
        .gap(px(12.0));

    let rendered = state.and_then(|s| {
        s.cache
            .get(&s.key())
            .map(|(image, w, h)| (image.clone(), *w, *h))
    });
    if let Some((image, w, h)) = rendered {
        scroll = scroll.child(img(image).w(px(w)).h(px(h)));
    } else if let Some(err) = state.and_then(|s| s.error.clone()) {
        scroll = scroll.child(div().text_color(theme::destructive()).child(err));
    } else {
        scroll = scroll.child(t("pdf.rendering"));
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(bar)
        .child(scroll)
        .into_any_element()
}
