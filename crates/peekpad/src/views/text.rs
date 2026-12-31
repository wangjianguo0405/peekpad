//! 纯文本 / 二进制兜底视图与 Markdown 阅读视图（Markdown 使用 gpui-component TextView）。

use std::path::{Path, PathBuf};

use gpui::{AnyElement, ImageSource, SharedUri, div, prelude::*, px};
use peekpad_core::markdown::MarkdownDoc;
use peekpad_core::text::TextDoc;
use peekpad_core::HtmlDoc;
use crate::i18n::t_fmt;
use crate::theme;

const MAX_TEXT_LINES: usize = 5000;

/// 二进制兜底视图：文件信息 + 前 64KB 的十六进制 / ASCII 预览。
pub fn render_binary(doc: &peekpad_core::BinaryDoc) -> AnyElement {
    let preview_len = doc.preview.len();
    let mut col = div()
        .id("binary-view")
        .size_full()
        .overflow_y_scroll()
        .bg(theme::background())
        .px(px(16.0))
        .py(px(12.0))
        .text_size(theme::ui_px(12.0))
        .text_color(theme::foreground());
    col = col.child(
        div()
            .mb(px(8.0))
            .font_family("Segoe UI")
            .text_color(theme::muted_foreground())
            .child(t_fmt(
                "views.binaryFallback",
                &[&doc.total_len.to_string(), &preview_len.to_string()],
            )),
    );
    let mut lines = div().flex().flex_col().font_family("Consolas");
    for (index, chunk) in doc.preview.chunks(16).enumerate() {
        let offset = index * 16;
        let hex: String = chunk
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<Vec<_>>()
            .join(" ");
        let ascii: String = chunk
            .iter()
            .map(|&byte| {
                if (0x20..=0x7E).contains(&byte) {
                    byte as char
                } else {
                    '.'
                }
            })
            .collect();
        lines = lines.child(
            div()
                .whitespace_nowrap()
                .child(format!("{offset:08X}  {hex:<47}  {ascii}")),
        );
    }
    col.child(lines).into_any_element()
}

pub fn render_text(doc: &TextDoc) -> AnyElement {
    let count = doc.line_count().min(MAX_TEXT_LINES);
    let mut col = div()
        .id("text-view")
        .size_full()
        .overflow_y_scroll()
        .bg(theme::background())
        .px(px(16.0))
        .py(px(12.0))
        .font_family("Consolas")
        .text_size(theme::ui_px(13.0))
        .text_color(theme::foreground());
    for i in 0..count {
        let line = doc.line(i).unwrap_or("");
        let shown = if line.is_empty() {
            " ".to_owned()
        } else {
            line.to_owned()
        };
        col = col.child(div().whitespace_nowrap().child(shown));
    }
    col.into_any_element()
}

/// 文档内图片的解析：带协议/绝对路径/data URL 的保持原样；相对路径按文档所在目录解析成本地文件，
/// 文件不存在时退回原值（由 GPUI 显示加载失败）。
fn resolve_image_source(base_dir: Option<&Path>, uri: &SharedUri) -> ImageSource {
    let raw = uri.to_string();
    let has_scheme = raw.contains("://") || raw.starts_with("data:") || raw.starts_with("mailto:");
    let path = Path::new(raw.as_str());
    if !has_scheme && path.is_relative() {
        if let Some(base) = base_dir {
            let candidate = base.join(&raw);
            if candidate.exists() {
                return ImageSource::from(candidate);
            }
        }
    }
    ImageSource::from(uri.clone())
}

fn image_resolver(base_dir: Option<&Path>) -> impl Fn(&SharedUri) -> ImageSource + Send + Sync + 'static {
    let base: Option<PathBuf> = base_dir.map(Path::to_path_buf);
    move |uri: &SharedUri| resolve_image_source(base.as_deref(), uri)
}

/// Markdown 阅读视图：gpui-component TextView（表格、行内样式、代码高亮、任务列表、选中复制）。
pub fn render_markdown(doc: &MarkdownDoc, base_dir: Option<&Path>) -> AnyElement {
    gpui_component::text::TextView::markdown("md-view", doc.source.clone())
        .image_source(image_resolver(base_dir))
        .size_full()
        .bg(theme::background())
        .px(px(40.0))
        .py(px(28.0))
        .scrollable(true)
        .selectable(true)
        .into_any_element()
}

/// HTML 阅读视图：同样交给 gpui-component 的 TextView::html 渲染。
pub fn render_html(doc: &HtmlDoc, base_dir: Option<&Path>) -> AnyElement {
    gpui_component::text::TextView::html("html-view", doc.source.clone())
        .image_source(image_resolver(base_dir))
        .size_full()
        .bg(theme::background())
        .px(px(40.0))
        .py(px(28.0))
        .scrollable(true)
        .selectable(true)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_source_resolves_relative_paths_against_document_dir() {
        let dir = std::env::temp_dir().join(format!("peekpad-img-resolve-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pic = dir.join("linked-pic.png");
        std::fs::write(&pic, b"png").unwrap();

        let src = resolve_image_source(Some(&dir), &SharedUri::from("linked-pic.png"));
        match src {
            ImageSource::Resource(gpui::Resource::Path(path)) => assert_eq!(path.as_ref(), pic.as_path()),
            _ => panic!("relative image should resolve to a path"),
        }
        let remote = resolve_image_source(Some(&dir), &SharedUri::from("https://example.com/a.png"));
        match remote {
            ImageSource::Resource(gpui::Resource::Uri(uri)) => {
                assert_eq!(uri.to_string(), "https://example.com/a.png")
            }
            _ => panic!("remote image stays a URI"),
        }
        let missing = resolve_image_source(Some(&dir), &SharedUri::from("missing.png"));
        match missing {
            ImageSource::Resource(gpui::Resource::Uri(uri)) => {
                assert_eq!(uri.to_string(), "missing.png")
            }
            _ => panic!("missing relative image falls back to URI"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
