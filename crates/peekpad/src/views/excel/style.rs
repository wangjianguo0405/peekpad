use std::collections::HashMap;

use gpui::{Font, FontFallbacks, FontStyle, FontWeight, SharedString, TextRun, Window, px};
use peekpad_core::excel::{Cell, CellStyle, ColumnStyle, DataValidation, MergeRect, SheetLayout};

use super::model::{CellFormat, FALLBACK_FONT_PX, GridPaint, SheetMetrics};

// ── 字体映射 ────────────────────────────────────────────────────────────────

/// 把工作簿里的字体名映射到本机 Windows 可用字体。
pub fn mapped_family(raw: Option<&str>) -> SharedString {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return "Microsoft YaHei UI".into();
    };
    let lower = raw.to_lowercase().replace(' ', "");
    let mapped = if lower.contains("meiryoui") {
        "Meiryo UI"
    } else if lower.contains("meiryo") || raw.contains("メイリオ") {
        "Meiryo"
    } else if lower.contains("yugothicui") {
        "Yu Gothic UI"
    } else if lower.contains("yugothic") || raw.contains("游ゴシック") || raw.contains("ユーゴシック")
    {
        "Yu Gothic"
    } else if lower.contains("mspgothic") || raw.contains("ＭＳ Ｐゴシック") {
        "MS PGothic"
    } else if raw.contains("MS Pゴシック") {
        // SheetLens 的 CSS 栈里这种半角混写匹配不到系统字体，回退到 Yu Gothic UI
        "Yu Gothic UI"
    } else if lower.contains("msgothic") || raw.contains("ＭＳ ゴシック") {
        "MS Gothic"
    } else if raw.contains("MS ゴシック") {
        "Yu Gothic UI"
    } else if lower.contains("calibri") {
        "Calibri"
    } else if lower.contains("arial") {
        "Arial"
    } else if lower.contains("times") {
        "Times New Roman"
    } else if lower.contains("segoe") {
        "Segoe UI"
    } else if lower.contains("yahei") || raw.contains("雅黑") {
        "Microsoft YaHei UI"
    } else if lower.contains("consolas") {
        "Consolas"
    } else {
        raw
    };
    mapped.to_owned().into()
}

pub(super) fn font_with(family: SharedString, weight: FontWeight, style: FontStyle) -> Font {
    Font {
        family,
        weight,
        style,
        fallbacks: Some(FontFallbacks::from_fonts(vec![
            "Yu Gothic UI".into(),
            "Meiryo".into(),
            "MS PGothic".into(),
            "MS UI Gothic".into(),
            "Microsoft YaHei UI".into(),
            "Segoe UI".into(),
        ])),
        ..Default::default()
    }
}

pub(super) fn measure_digit_width(window: &Window, layout: &SheetLayout) -> f64 {
    let family = mapped_family(layout.font_family.as_deref());
    let family_name = family.to_string().to_lowercase().replace(' ', "");
    let size = font_size_px(layout.font_size_px) as f32;
    let font = font_with(family.clone(), FontWeight::NORMAL, FontStyle::Normal);
    let runs = [TextRun {
        len: 1,
        font,
        ..Default::default()
    }];
    let line = window
        .text_system()
        .shape_line("0".into(), px(size), &runs, None);
    let raw_width = line.width().as_f32() as f64;
    if raw_width >= 1.0 {
        // ＭＳ Ｐゴシック / ＭＳ ゴシック half-width digits are 0.5 em (7.33px at 11pt);
        // Excel's column widths use the next whole pixel (8px at 11pt), while GPUI's
        // shaped digit width rounds down to 7 and made every column ~12% too narrow.
        if family_name.contains("pgothic") || family_name == "msgothic" {
            return (size as f64 * 0.5).ceil().max(1.0);
        }
        let width = raw_width.round();
        if width >= 1.0 {
            return width;
        }
    }
    let name = layout.font_family.as_deref().unwrap_or("").to_lowercase();
    if name.contains("yugothic") || name.contains("游ゴシック") {
        8.0
    } else {
        7.0
    }
}

pub(super) fn font_size_px(size: f64) -> f64 {
    if size > 0.0 { size } else { FALLBACK_FONT_PX }
}

// ── 样式解析 ────────────────────────────────────────────────────────────────

pub fn style_at(m: &SheetMetrics, row: u32, col: u32) -> Option<&CellStyle> {
    let layout = &m.layout;
    if row >= layout.rows || col >= layout.cols {
        return None;
    }
    let index = style_of_row(&layout.cell_runs, row, col)
        .or_else(|| layout.row_styles.get(&row).copied())
        .or_else(|| style_of_column(&layout.col_styles, col))?;
    layout.styles.get(index as usize)
}

/// 把会话格式补丁叠在文件样式上（对应 SheetLens withFormat）。
pub fn apply_format(base: Option<&CellStyle>, patch: &CellFormat) -> CellStyle {
    let mut style = base.cloned().unwrap_or_default();
    if let Some(family) = &patch.family {
        style.family = Some(family.clone());
    }
    if let Some(size) = patch.size_px {
        style.size_px = Some(size);
    }
    if let Some(v) = patch.bold {
        style.bold = v;
    }
    if let Some(v) = patch.italic {
        style.italic = v;
    }
    if let Some(v) = patch.strike {
        style.strike = v;
    }
    if let Some(v) = patch.wrap {
        style.wrap = v;
    }
    if let Some(v) = patch.horizontal {
        style.horizontal = Some(v);
    }
    if let Some(v) = patch.vertical {
        style.vertical = Some(v);
    }
    if let Some(v) = patch.underline {
        style.underline = v;
    }
    if let Some(v) = &patch.color {
        style.color = v.clone();
    }
    style
}

/// 当前渲染快照里某格最终生效的样式（文件样式 + 会话格式补丁）。
pub(super) fn effective_style(g: &GridPaint, row: u32, col: u32) -> Option<CellStyle> {
    let base = style_at(&g.metrics, row, col);
    match g.formats.get(&(row, col)) {
        Some(patch) => Some(apply_format(base, patch)),
        None => base.cloned(),
    }
}

pub(super) fn style_of_row(runs: &HashMap<u32, Vec<[u32; 3]>>, row: u32, col: u32) -> Option<u32> {
    let row_runs = runs.get(&row)?;
    let mut lo = 0usize;
    let mut hi = row_runs.len() as isize - 1;
    while (lo as isize) <= hi {
        let mid = ((lo as isize + hi) / 2) as usize;
        let run = row_runs[mid];
        if col < run[0] {
            hi = mid as isize - 1;
        } else if col > run[1] {
            lo = mid + 1;
        } else {
            return Some(run[2]);
        }
    }
    None
}

pub(super) fn style_of_column(runs: &[ColumnStyle], col: u32) -> Option<u32> {
    runs.iter()
        .find(|run| col >= run.from && col <= run.to)
        .map(|run| run.style)
}

/// (row, col) 命中的数据验证规则（对应 SheetLens `validationAt`）。
pub(super) fn validation_at(m: &SheetMetrics, row: u32, col: u32) -> Option<&DataValidation> {
    m.layout.validations.iter().find(|rule| {
        rule.ranges.iter().any(|r| {
            row >= r.row && row < r.row + r.rows && col >= r.col && col < r.col + r.cols
        })
    })
}

pub(super) fn merge_at<'a>(g: &'a GridPaint, row: u32, col: u32) -> Option<&'a MergeRect> {
    g.merges.iter().find(|m| {
        row >= m.row && row < m.row + m.rows && col >= m.col && col < m.col + m.cols
    })
}

/// 整张表的合并区域查找：表头高亮和选区锚点可能在可视窗口之外，
/// 不能用只含可见范围的 `g.merges`（对应 SheetLens `mergeAround`）。
pub(super) fn merge_in_sheet<'a>(g: &'a GridPaint, row: u32, col: u32) -> Option<&'a MergeRect> {
    if let Some(m) = merge_at(g, row, col) {
        return Some(m);
    }
    g.metrics.layout.merges.iter().find(|m| {
        row >= m.row && row < m.row + m.rows && col >= m.col && col < m.col + m.cols
    })
}

pub(super) fn snapshot_cell<'a>(g: &'a GridPaint, row: u32, col: u32) -> Option<&'a Cell> {
    let (r0, c0) = g.cells_origin;
    let ri = row.checked_sub(r0)? as usize;
    let ci = col.checked_sub(c0)? as usize;
    g.cells.get(ri)?.get(ci)
}

pub(super) fn cell_text<'a>(g: &'a GridPaint, row: u32, col: u32) -> &'a str {
    snapshot_cell(g, row, col)
        .map(|cell| cell.text.as_str())
        .unwrap_or("")
}

pub(super) fn cell_kind(g: &GridPaint, row: u32, col: u32) -> &'static str {
    snapshot_cell(g, row, col)
        .map(|cell| cell.kind)
        .unwrap_or("empty")
}
