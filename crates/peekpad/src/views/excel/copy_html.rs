//! 复制选区的 HTML 富格式（对应 SheetLens lib/ui/copyHtml.ts）：
//! Excel 可识别的 `<table>`，带合并 colspan/rowspan、字体/填充/对齐/边框样式与富文本 run，
//! 跳过隐藏行/列。

use std::collections::HashSet;

use peekpad_core::excel::{
    Book, BorderEdge, CellStyle, MergeRect, RichRun, SheetLayout,
};

use super::geometry::selection_rect;
use super::model::ExcelState;
use super::style::{apply_format, style_at};

fn escapes(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn points(px: f64) -> f64 {
    (px * 75.0).round() / 100.0
}

fn border_css(edge: &BorderEdge) -> String {
    let style = match edge.line {
        "double" => "double",
        "dotted" => "dotted",
        "dashed" | "dashDot" | "dashDotDot" | "slantDashDot" | "mediumDashed"
        | "mediumDashDot" | "mediumDashDotDot" => "dashed",
        _ => "solid",
    };
    let width = points(edge.width as f64).max(0.5);
    format!(
        "{}pt {} {}",
        width,
        style,
        edge.color.as_deref().unwrap_or("#000000")
    )
}

fn cell_css(
    style: Option<&CellStyle>,
    default_family: Option<&str>,
    default_size_px: f64,
    multiline: bool,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    let family = style
        .and_then(|s| s.family.as_deref())
        .or(default_family)
        .unwrap_or("Arial")
        .replace('\'', "");
    parts.push(format!("font-family:'{family}', monospace"));
    let size_px = style
        .and_then(|s| s.size_px)
        .filter(|s| *s > 0.0)
        .unwrap_or(default_size_px);
    parts.push(format!("font-size:{}pt", points(size_px)));
    parts.push(format!(
        "font-weight:{}",
        if style.is_some_and(|s| s.bold) { 700 } else { 400 }
    ));
    if style.is_some_and(|s| s.italic) {
        parts.push("font-style:italic".into());
    }
    let mut decoration = Vec::new();
    if style.is_some_and(|s| s.underline.is_some()) {
        decoration.push("underline");
    }
    if style.is_some_and(|s| s.strike) {
        decoration.push("line-through");
    }
    if !decoration.is_empty() {
        parts.push(format!("text-decoration:{}", decoration.join(" ")));
    }
    if let Some(color) = style.and_then(|s| s.color.as_deref()) {
        parts.push(format!("color:{color}"));
    }
    if let Some(bg) = style.and_then(|s| {
        s.fill
            .as_deref()
            .or_else(|| s.pattern.as_ref().map(|p| p.bg.as_str()))
    }) {
        parts.push(format!("background-color:{bg}"));
    }
    match style.and_then(|s| s.horizontal) {
        Some("left") => parts.push("text-align:left".into()),
        Some("right") => parts.push("text-align:right".into()),
        Some("center") | Some("centerContinuous") => parts.push("text-align:center".into()),
        Some("justify") | Some("distributed") => parts.push("text-align:justify".into()),
        _ => {}
    }
    parts.push(format!(
        "vertical-align:{}",
        style.and_then(|s| s.vertical).unwrap_or("bottom")
    ));
    parts.push(
        if style.is_some_and(|s| s.wrap) || multiline {
            "white-space:normal".into()
        } else {
            "white-space:nowrap".into()
        },
    );
    if let Some(border) = style.and_then(|s| s.border.as_ref()) {
        for (side, edge) in [
            ("top", &border.top),
            ("right", &border.right),
            ("bottom", &border.bottom),
            ("left", &border.left),
        ] {
            if let Some(edge) = edge {
                parts.push(format!("border-{side}:{}", border_css(edge)));
            }
        }
    }
    parts.join(";")
}

fn run_css(
    run: &RichRun,
    style: Option<&CellStyle>,
    default_family: Option<&str>,
    default_size_px: f64,
) -> String {
    let Some(font) = run.font.as_ref() else {
        return run
            .color
            .as_deref()
            .map(|c| format!("color:{c}"))
            .unwrap_or_default();
    };
    let mut parts: Vec<String> = Vec::new();
    let family = font
        .family
        .as_deref()
        .or_else(|| style.and_then(|s| s.family.as_deref()))
        .or(default_family)
        .unwrap_or("Arial")
        .replace('\'', "");
    parts.push(format!("font-family:'{family}', monospace"));
    let size_px = font
        .size_px
        .filter(|s| *s > 0.0)
        .or_else(|| style.and_then(|s| s.size_px))
        .unwrap_or(default_size_px);
    parts.push(format!("font-size:{}pt", points(size_px)));
    parts.push(format!(
        "font-weight:{}",
        if font.bold == Some(true) { 700 } else { 400 }
    ));
    parts.push(format!(
        "font-style:{}",
        if font.italic == Some(true) {
            "italic"
        } else {
            "normal"
        }
    ));
    let mut decoration = Vec::new();
    if font.underline.is_some_and(|u| u != "none") {
        decoration.push("underline");
    }
    if font.strike == Some(true) {
        decoration.push("line-through");
    }
    if !decoration.is_empty() {
        parts.push(format!("text-decoration:{}", decoration.join(" ")));
    }
    parts.push(format!(
        "color:{}",
        run.color.as_deref().unwrap_or("#000000")
    ));
    parts.join(";")
}

fn runs_html(
    text: &str,
    runs: Option<&[RichRun]>,
    style: Option<&CellStyle>,
    default_family: Option<&str>,
    default_size_px: f64,
) -> String {
    let Some(pieces) = runs.filter(|r| !r.is_empty()) else {
        let body = escapes(text).replace('\n', "<br style='mso-data-placement:same-cell'>");
        return match style.and_then(|s| s.vert_align) {
            Some("superscript") => format!("<sup>{body}</sup>"),
            Some("subscript") => format!("<sub>{body}</sub>"),
            _ => body,
        };
    };
    pieces
        .iter()
        .map(|run| {
            let mut piece = escapes(&run.text).replace('\n', "<br style='mso-data-placement:same-cell'>");
            let vert = run
                .font
                .as_ref()
                .and_then(|f| f.vert_align)
                .or_else(|| style.and_then(|s| s.vert_align));
            match vert {
                Some("superscript") => piece = format!("<sup>{piece}</sup>"),
                Some("subscript") => piece = format!("<sub>{piece}</sub>"),
                _ => {}
            }
            let css = run_css(run, style, default_family, default_size_px);
            if css.is_empty() {
                piece
            } else {
                format!("<span style=\"{css}\">{piece}</span>")
            }
        })
        .collect::<Vec<_>>()
        .join("")
}

/// 把选区导出为 Excel 粘贴可识别格式的 HTML 表格。
pub fn selection_html(book: &mut Book, state: &ExcelState) -> Option<String> {
    let m = state.metrics.clone()?;
    let (r0, c0, r1, c1) = selection_rect(&state.selection, &m);
    let rows: Vec<u32> = (r0..=r1)
        .filter(|r| !m.hidden_rows.contains(r))
        .collect();
    let cols: Vec<u32> = (c0..=c1)
        .filter(|c| !m.hidden_cols.contains(c))
        .collect();
    if rows.is_empty() || cols.is_empty() {
        return Some("<table border=0 cellpadding=0 cellspacing=0 style=\"border-collapse:collapse\"></table>".into());
    }
    let count = rows.len() as u64 * cols.len() as u64;
    if count > 200_000 {
        return None;
    }
    let row_span = rows.last().unwrap() - rows[0] + 1;
    let col_span = cols.last().unwrap() - cols[0] + 1;
    let cells = book
        .cells(&m.sheet, rows[0], cols[0], row_span, col_span)
        .unwrap_or_default();
    let layout: &SheetLayout = &m.layout;
    let row_set: HashSet<u32> = rows.iter().copied().collect();
    let col_set: HashSet<u32> = cols.iter().copied().collect();
    let merge_at = |r: u32, c: u32| -> Option<&MergeRect> {
        layout
            .merges
            .iter()
            .find(|mr| r >= mr.row && r < mr.row + mr.rows && c >= mr.col && c < mr.col + mr.cols)
    };
    let fits = |merge: &MergeRect| -> bool {
        for i in 0..merge.rows {
            if !row_set.contains(&(merge.row + i)) {
                return false;
            }
        }
        for i in 0..merge.cols {
            if !col_set.contains(&(merge.col + i)) {
                return false;
            }
        }
        true
    };
    let mut covered: HashSet<(u32, u32)> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    let default_family = layout.font_family.as_deref();
    let default_size_px = if layout.font_size_px > 0.0 {
        layout.font_size_px
    } else {
        12.0
    };
    for &r in &rows {
        out.push("<tr>".into());
        for &c in &cols {
            if covered.contains(&(r, c)) {
                continue;
            }
            let mut span = String::new();
            if let Some(merge) = merge_at(r, c) {
                if merge.row == r && merge.col == c && fits(merge) {
                    if merge.cols > 1 {
                        span.push_str(&format!(" colspan={}", merge.cols));
                    }
                    if merge.rows > 1 {
                        span.push_str(&format!(" rowspan={}", merge.rows));
                    }
                    for rr in merge.row..merge.row + merge.rows {
                        for cc in merge.col..merge.col + merge.cols {
                            if rr != r || cc != c {
                                covered.insert((rr, cc));
                            }
                        }
                    }
                }
            }
            let text = cells
                .get((r - rows[0]) as usize)
                .and_then(|row| row.get((c - cols[0]) as usize))
                .filter(|cell| cell.kind != "empty")
                .map(|cell| cell.text.clone())
                .unwrap_or_default();
            let runs = layout
                .rich_cells
                .iter()
                .find(|rc| rc.row == r && rc.col == c)
                .map(|rc| rc.runs.as_slice());
            let base_style = style_at(&m, r, c);
            let style_owned = match state
                .formats
                .get(&m.sheet)
                .and_then(|map| map.get(&(r, c)))
            {
                Some(patch) => Some(apply_format(base_style, patch)),
                None => base_style.cloned(),
            };
            let multiline = text.contains('\n');
            let content = runs_html(
                &text,
                runs,
                style_owned.as_ref(),
                default_family,
                default_size_px,
            );
            let css = cell_css(
                style_owned.as_ref(),
                default_family,
                default_size_px,
                multiline,
            );
            out.push(format!("<td{span} style=\"{css}\">{content}</td>"));
        }
        out.push("</tr>".into());
    }
    Some(format!(
        "<table border=0 cellpadding=0 cellspacing=0 style=\"border-collapse:collapse\">{}</table>",
        out.join("")
    ))
}

