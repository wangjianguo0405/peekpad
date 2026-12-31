//! PDF 解析与光栅化（基于纯 Rust 的 hayro）。

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};

/// 一页的渲染结果：RGBA8、白底不透明、行优先。
pub struct RenderedPage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub struct PdfDoc {
    pdf: Pdf,
    interpreter: InterpreterSettings,
}

impl PdfDoc {
    pub fn load(bytes: Vec<u8>) -> Result<Self, String> {
        let pdf = Pdf::new(bytes).map_err(|err| err.to_string())?;
        Ok(Self {
            pdf,
            interpreter: InterpreterSettings::default(),
        })
    }

    pub fn page_count(&self) -> usize {
        self.pdf.pages().len()
    }

    /// 页面尺寸（1.0 缩放下的像素，已含旋转与裁剪）。
    pub fn page_size(&self, index: usize) -> Option<(f32, f32)> {
        let page = self.pdf.pages().get(index)?;
        Some(page.render_dimensions())
    }

    /// 以给定缩放把某页光栅化成位图。
    pub fn render_page(&self, index: usize, scale: f32) -> Result<RenderedPage, String> {
        let pages = self.pdf.pages();
        let page = pages
            .get(index)
            .ok_or_else(|| format!("页码超出范围：{}", index + 1))?;
        let cache = RenderCache::new();
        let render_settings = RenderSettings::default();
        let pixmap_settings = PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        };
        let pixmap = hayro::render(
            page,
            &cache,
            &self.interpreter,
            &render_settings,
            &pixmap_settings,
        );
        let width = pixmap.width() as u32;
        let height = pixmap.height() as u32;
        Ok(RenderedPage {
            width,
            height,
            rgba: pixmap.data_as_u8_slice().to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_pdf() -> Vec<u8> {
        let content = "BT /F1 24 Tf 20 40 Td (Hello PDF) Tj ET\n";
        let objects: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
            format!("<< /Length {} >>\nstream\n{}endstream", content.len(), content),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        ];
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(b"%PDF-1.4\n");
        let mut offsets = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", index + 1, object).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
        );
        for offset in offsets {
            out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        out
    }

    #[test]
    fn loads_and_renders_a_page() {
        let doc = PdfDoc::load(minimal_pdf()).expect("minimal pdf should load");
        assert_eq!(doc.page_count(), 1);
        let (width, height) = doc.page_size(0).expect("page size");
        assert_eq!((width, height), (200.0, 100.0));
        let page = doc.render_page(0, 1.0).expect("render page");
        assert_eq!((page.width, page.height), (200, 100));
        assert_eq!(page.rgba.len(), 200 * 100 * 4);
        assert!(
            page.rgba
                .chunks(4)
                .any(|px| px[0] < 200 || px[1] < 200 || px[2] < 200),
            "rendered page should contain ink"
        );
        // 放大 2 倍后尺寸翻倍
        let big = doc.render_page(0, 2.0).expect("render at 2x");
        assert_eq!((big.width, big.height), (400, 200));
        // 越界页码返回错误
        assert!(doc.render_page(1, 1.0).is_err());
    }

    #[test]
    fn rejects_garbage() {
        assert!(PdfDoc::load(b"not a pdf".to_vec()).is_err());
    }
}
