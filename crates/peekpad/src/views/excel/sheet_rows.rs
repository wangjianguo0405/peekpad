//! Excel-like row heights: `sheetFormatPr`/`row` honour `customHeight="1"`
//! only; other default/row heights are recalculated the way Excel does on
//! open — the sheet default from the Normal font's line height, and each row
//! from its cell fonts and wrapped text.
//!
//! Font line heights and wrap widths come from Windows GDI at 96 DPI, which is
//! what Excel's row-height numbers are derived from. Non-Windows builds fall
//! back to an approximation.

use std::collections::{HashMap, HashSet};

use peekpad_core::excel::{Book, CellStyle, SheetLayout};

use super::geometry::chars_to_px;
use super::model::{CELL_PAD_LEFT, CELL_PAD_RIGHT};
use super::style::mapped_family;
use super::text::breakable_chunks;

/// Excel's maximum row height: 409.5 pt = 546 px at 96 DPI.
const MAX_ROW_HEIGHT_PX: f64 = 409.5 * 4.0 / 3.0;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct FontKey {
    family: String,
    px: i32,
    bold: bool,
    italic: bool,
}

fn mapped_face(raw: Option<&str>) -> String {
    let raw = raw.map(str::trim).filter(|name| !name.is_empty()).unwrap_or("Calibri");
    mapped_family(Some(raw)).to_string()
}

fn normal_font_key(layout: &SheetLayout) -> FontKey {
    FontKey {
        family: mapped_face(layout.font_family.as_deref()),
        px: layout.font_size_px.round().max(1.0) as i32,
        bold: layout.font_bold,
        italic: false,
    }
}

fn style_font_key(layout: &SheetLayout, style: &CellStyle) -> FontKey {
    FontKey {
        family: mapped_face(style.family.as_deref().or(layout.font_family.as_deref())),
        px: style
            .size_px
            .unwrap_or(layout.font_size_px)
            .round()
            .max(1.0) as i32,
        bold: style.bold,
        italic: style.italic,
    }
}

/// Recomputes the sheet default row height and auto heights for rows without
/// `customHeight="1"`, replacing `layout.row_heights_px` with the effective
/// overrides. `book.layouts` must already hold the sheet's layout (as it does
/// after `Book::layout`) so wrapped cells read their displayed text.
pub(super) fn apply_excel_row_heights(
    book: &mut Book,
    sheet: &str,
    layout: &mut SheetLayout,
    mdw: f64,
) {
    let mut fonts = Fonts::new();
    let normal = normal_font_key(layout);
    let declared_default = layout.default_row_height_px;
    let measured_normal = fonts.line_height(&normal);
    // 字体度量与 Excel 相差 1px 左右时，优先保留 Excel 保存的缓存值（真实
    // Excel 文件里的 defaultRowHeight 就是 Excel 自己算出的结果）；差距很大
    // 说明文件是手写/被改坏的，按字体重算。
    let normal_height = if !layout.default_row_height_custom
        && declared_default > 0.0
        && (declared_default - measured_normal).abs() <= 2.0
    {
        declared_default
    } else {
        measured_normal
    };
    let excel_mdw = fonts
        .max_digit_width(&normal)
        .unwrap_or(mdw)
        .max(1.0);
    let default_height = if layout.default_row_height_custom && declared_default > 0.0 {
        declared_default
    } else {
        normal_height
    }
    .clamp(1.0, MAX_ROW_HEIGHT_PX);
    layout.default_row_height_px = default_height;

    let occupied = book.occupied_rows(sheet);
    let mut candidates: HashSet<u32> = occupied.iter().copied().collect();
    candidates.extend(layout.cell_runs.keys().copied());
    candidates.extend(layout.row_styles.keys().copied());
    candidates.extend(layout.row_heights_px.keys().copied());
    candidates.extend(layout.custom_row_heights.iter().copied());

    let mut effective: HashMap<u32, f64> = HashMap::new();
    for row in candidates {
        let declared = layout.row_heights_px.get(&row).copied();
        let height = if layout.custom_row_heights.contains(&row) {
            declared.unwrap_or(default_height)
        } else {
            let fits_content = occupied.contains(&row)
                || layout.cell_runs.contains_key(&row)
                || layout.row_styles.contains_key(&row);
            let mut auto = if fits_content {
                // Excel fits rows that hold cells to their content's font/line
                // height; the sheet's own (possibly custom) default height is
                // only what untouched rows keep.
                auto_row_height(book, sheet, layout, row, &mut fonts, excel_mdw, normal_height)
            } else {
                default_height
            };
            if let Some(cached) = declared {
                if (cached - auto).abs() <= 2.0 {
                    auto = cached;
                }
            }
            auto
        }
        .clamp(1.0, MAX_ROW_HEIGHT_PX);
        if (height - default_height).abs() > 0.005 {
            effective.insert(row, height);
        }
    }
    layout.row_heights_px = effective;
}

fn auto_row_height(
    book: &mut Book,
    sheet: &str,
    layout: &SheetLayout,
    row: u32,
    fonts: &mut Fonts,
    mdw: f64,
    default_height: f64,
) -> f64 {
    let mut best = default_height;
    if let Some(index) = layout.row_styles.get(&row) {
        if let Some(style) = layout.styles.get(*index as usize) {
            best = best.max(fonts.line_height(&style_font_key(layout, style)));
        }
    }
    let Some(runs) = layout.cell_runs.get(&row) else {
        return best;
    };
    for &[from, to, index] in runs {
        let Some(style) = layout.styles.get(index as usize) else {
            continue;
        };
        let key = style_font_key(layout, style);
        let line_height = fonts.line_height(&key);
        best = best.max(line_height);
        if !style.wrap || to < from {
            continue;
        }
        let count = to - from + 1;
        if count > 16_384 {
            continue;
        }
        let Ok(mut texts) = book.cells(sheet, row, from, 1, count) else {
            continue;
        };
        let Some(cells) = texts.first_mut() else {
            continue;
        };
        for (offset, cell) in cells.iter().enumerate() {
            let col = from + offset as u32;
            if merged_at(layout, row, col) {
                continue;
            }
            let lines = if cell.text.is_empty() || layout.hidden_cols.contains(&col) {
                1
            } else {
                let chars = layout
                    .col_widths_chars
                    .get(&col)
                    .copied()
                    .unwrap_or(layout.default_col_width_chars);
                let col_px = chars_to_px(chars, mdw);
                let wrap_width = (col_px - (CELL_PAD_LEFT + CELL_PAD_RIGHT)).max(1.0);
                fonts.wrapped_lines(&key, &cell.text, wrap_width)
            };
            best = best.max(lines as f64 * line_height);
        }
    }
    best
}

fn merged_at(layout: &SheetLayout, row: u32, col: u32) -> bool {
    layout.merges.iter().any(|merge| {
        row >= merge.row
            && row < merge.row.saturating_add(merge.rows)
            && col >= merge.col
            && col < merge.col.saturating_add(merge.cols)
    })
}

struct Fonts {
    metrics: HashMap<FontKey, f64>,
    widths: HashMap<(FontKey, String), f64>,
    #[cfg(windows)]
    gdi: Option<gdi::GdiFonts>,
}

impl Fonts {
    fn new() -> Self {
        Self {
            metrics: HashMap::new(),
            widths: HashMap::new(),
            #[cfg(windows)]
            gdi: gdi::GdiFonts::new(),
        }
    }

    fn line_height(&mut self, key: &FontKey) -> f64 {
        if let Some(height) = self.metrics.get(key) {
            return *height;
        }
        #[cfg(windows)]
        let measured = self
            .gdi
            .as_mut()
            .and_then(|gdi| gdi.line_height(key));
        #[cfg(not(windows))]
        let measured: Option<f64> = None;
        let height = measured.unwrap_or_else(|| {
            // Approximation when GDI is unavailable: Calibri-like line box.
            (key.px as f64 * 1.32).round().max(1.0) + 2.0
        });
        self.metrics.insert(key.clone(), height);
        height
    }

    fn max_digit_width(&mut self, key: &FontKey) -> Option<f64> {
        let mut widest = 0.0_f64;
        for digit in '0'..='9' {
            let width = self.text_width(key, &digit.to_string());
            widest = widest.max(width);
        }
        // Only a GDI measurement gives Excel's integer digit width; on the
        // fallback the caller's mdw is already a better answer.
        (widest > 0.0).then_some(widest.round())
    }

    fn text_width(&mut self, key: &FontKey, text: &str) -> f64 {
        let cache_key = (key.clone(), text.to_owned());
        if let Some(width) = self.widths.get(&cache_key) {
            return *width;
        }
        #[cfg(windows)]
        let measured = self
            .gdi
            .as_mut()
            .and_then(|gdi| gdi.text_width(key, text));
        #[cfg(not(windows))]
        let measured: Option<f64> = None;
        let width = measured.unwrap_or_else(|| {
            text.chars()
                .map(|ch| {
                    let code = ch as u32;
                    let wide = (0x3000..=0x30ff).contains(&code)
                        || (0x3400..=0x4dbf).contains(&code)
                        || (0x4e00..=0x9fff).contains(&code)
                        || (0xff00..=0xffef).contains(&code);
                    key.px as f64 * if wide { 1.0 } else { 0.55 }
                })
                .sum()
        });
        self.widths.insert(cache_key, width);
        width
    }

    fn wrapped_lines(&mut self, key: &FontKey, text: &str, max_width: f64) -> usize {
        if max_width <= 0.0 {
            return 1;
        }
        let mut total = 0usize;
        for segment in text.split('\n') {
            if segment.is_empty() {
                total += 1;
                continue;
            }
            let mut line = String::new();
            for chunk in breakable_chunks(segment) {
                let mut candidate = line.clone();
                candidate.push_str(chunk);
                if self.text_width(key, &candidate) <= max_width {
                    line = candidate;
                    continue;
                }
                if !line.is_empty() {
                    total += 1;
                    line.clear();
                }
                let mut rest = chunk;
                while !rest.is_empty() && self.text_width(key, rest) > max_width {
                    let boundaries: Vec<usize> = rest
                        .char_indices()
                        .map(|(index, ch)| index + ch.len_utf8())
                        .collect();
                    let mut take = boundaries[0];
                    for &boundary in &boundaries {
                        if self.text_width(key, &rest[..boundary]) <= max_width {
                            take = boundary;
                        } else {
                            break;
                        }
                    }
                    total += 1;
                    rest = &rest[take..];
                }
                line.push_str(rest);
            }
            total += 1;
        }
        total.max(1)
    }
}

#[cfg(windows)]
mod gdi {
    use super::FontKey;
    use std::collections::HashMap;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateFontW, DEFAULT_CHARSET, DEFAULT_QUALITY,
        DeleteDC, DeleteObject, GetTextExtentPoint32W, GetTextMetricsW, HDC, HFONT, HGDIOBJ,
        OUT_DEFAULT_PRECIS, SelectObject, TEXTMETRICW,
    };
    use windows::core::PCWSTR;

    pub(super) struct GdiFonts {
        hdc: HDC,
        fonts: HashMap<FontKey, HFONT>,
        current: Option<FontKey>,
        original: Option<HGDIOBJ>,
    }

    impl GdiFonts {
        pub(super) fn new() -> Option<Self> {
            let hdc = unsafe { CreateCompatibleDC(None) };
            if hdc.0.is_null() {
                return None;
            }
            Some(Self {
                hdc,
                fonts: HashMap::new(),
                current: None,
                original: None,
            })
        }

        fn select(&mut self, key: &FontKey) -> bool {
            if self.current.as_ref() == Some(key) {
                return true;
            }
            if !self.fonts.contains_key(key) {
                let face: Vec<u16> = key.family.encode_utf16().chain(std::iter::once(0)).collect();
                let font = unsafe {
                    CreateFontW(
                        -key.px,
                        0,
                        0,
                        0,
                        if key.bold { 700 } else { 400 },
                        key.italic as u32,
                        0,
                        0,
                        DEFAULT_CHARSET,
                        OUT_DEFAULT_PRECIS,
                        CLIP_DEFAULT_PRECIS,
                        DEFAULT_QUALITY,
                        0,
                        PCWSTR(face.as_ptr()),
                    )
                };
                if font.0.is_null() {
                    return false;
                }
                self.fonts.insert(key.clone(), font);
            }
            let Some(&font) = self.fonts.get(key) else {
                return false;
            };
            let old = unsafe { SelectObject(self.hdc, HGDIOBJ(font.0)) };
            if self.original.is_none() && !old.0.is_null() {
                self.original = Some(old);
            }
            self.current = Some(key.clone());
            true
        }

        pub(super) fn line_height(&mut self, key: &FontKey) -> Option<f64> {
            if !self.select(key) {
                return None;
            }
            let mut metrics = TEXTMETRICW::default();
            let ok = unsafe { GetTextMetricsW(self.hdc, &mut metrics).as_bool() };
            ok.then(|| {
                let base = (metrics.tmHeight + metrics.tmExternalLeading) as f64;
                // Excel's row-height grid at 96 DPI adds 2 px for body text and
                // one more pixel once the line box passes each of these sizes.
                let pad = 2.0
                    + if base >= 39.0 { 1.0 } else { 0.0 }
                    + if base >= 64.0 { 1.0 } else { 0.0 };
                (base + pad).max(1.0)
            })
        }

        pub(super) fn text_width(&mut self, key: &FontKey, text: &str) -> Option<f64> {
            if !self.select(key) {
                return None;
            }
            let utf16: Vec<u16> = text.encode_utf16().collect();
            let mut size = SIZE::default();
            let ok = unsafe { GetTextExtentPoint32W(self.hdc, &utf16, &mut size).as_bool() };
            ok.then_some(size.cx as f64)
        }
    }

    impl Drop for GdiFonts {
        fn drop(&mut self) {
            unsafe {
                if let Some(original) = self.original.take() {
                    SelectObject(self.hdc, original);
                }
                for (_, font) in self.fonts.drain() {
                    let _ = DeleteObject(HGDIOBJ(font.0));
                }
                let _ = DeleteDC(self.hdc);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calibri_line_heights_match_excel_defaults() {
        let cases: [(f64, f64); 9] = [
            (8.0, 15.0),
            (9.0, 16.0),
            (10.0, 17.0),
            (11.0, 20.0),
            (12.0, 21.0),
            (14.0, 25.0),
            (20.0, 35.0),
            (24.0, 42.0),
            (48.0, 82.0),
        ];
        for (pt, expected_px) in cases {
            let mut fonts = Fonts::new();
            let key = FontKey {
                family: "Calibri".to_owned(),
                px: (pt * 4.0 / 3.0).round() as i32,
                bold: false,
                italic: false,
            };
            let height = fonts.line_height(&key);
            #[cfg(windows)]
            assert!(
                (height - expected_px).abs() < 0.01,
                "Calibri {pt}pt: got {height}, expected {expected_px}"
            );
            #[cfg(not(windows))]
            let _ = (height, expected_px);
        }
    }

    #[test]
    fn wrapping_matches_excel_line_counts() {
        let mut fonts = Fonts::new();
        let key = FontKey {
            family: "Calibri".to_owned(),
            px: 15,
            bold: false,
            italic: false,
        };
        let long = "This is a long sentence that wraps over several lines in a narrow column";
        let short = "short text";
        #[cfg(windows)]
        {
            assert_eq!(fonts.wrapped_lines(&key, short, 58.0), 2);
            assert_eq!(fonts.wrapped_lines(&key, long, 58.0), 10);
            // Explicit breaks and long unbroken words.
            assert_eq!(fonts.wrapped_lines(&key, "a\nb", 58.0), 2);
            assert!(
                fonts.wrapped_lines(&key, "AAAAAAAAAAAAAAAAAAAAAAAAAAAA", 58.0) >= 2
            );
        }
        #[cfg(not(windows))]
        {
            let _ = (fonts, key, long, short);
        }
    }
}
