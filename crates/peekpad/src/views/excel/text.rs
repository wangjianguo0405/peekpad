use gpui::{
    App, Bounds, ContentMask, Font, FontStyle, FontWeight, Hsla, TextAlign, TextRun, Window, point,
    px, rgb, size,
};
use peekpad_core::excel::{CellStyle, IconCell, RichRun, SheetLayout};

use crate::theme;

use super::decor::{fill_rect, paint_cond_icon};
use super::model::{
    CELL_PAD_LEFT, CELL_PAD_RIGHT, GridPaint, LINE_HEIGHT, TextColorRun, ViewMode,
};
use super::style::{
    cell_kind, cell_text, effective_style, font_size_px, font_with, mapped_family, merge_at,
};
use super::svg_raster::{css_color, paint_svg_image, svg_font_family, svg_num, xml_escape};


/// RTL 基方向的隐形标记（U+200F）：GPUI 的排版器与 usvg 都不接受基方向参数，
/// 在文字开头加上这个强 RTL 字符即可让 bidi 算法把整段按从右到左排（同 SheetLens 的
/// `ctx.direction = rtl` / `<div dir="rtl">`）。零宽，不影响对齐与宽度。
pub(super) const RTL_MARK: &str = "\u{200F}";

/// 把单元格的按字符颜色限制切成分段 `TextRun`，未覆盖处使用基础色。
/// `offset` 是文字开头附加的前缀字节数（RTL 标记），颜色范围相对原文偏移。
fn color_runs(
    text: &str,
    font: &Font,
    base: Hsla,
    colors: Option<&[TextColorRun]>,
    offset: usize,
) -> Vec<TextRun> {
    let Some(colors) = colors.filter(|runs| !runs.is_empty()) else {
        return vec![TextRun {
            len: text.len(),
            font: font.clone(),
            color: base,
            ..Default::default()
        }];
    };
    let mut cuts = vec![0usize, text.len()];
    for run in colors {
        cuts.push((run.start + offset).min(text.len()));
        cuts.push((run.end + offset).min(text.len()));
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut out: Vec<TextRun> = Vec::new();
    for pair in cuts.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        if start >= end || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
            continue;
        }
        let mut color = base;
        for run in colors {
            if run.start + offset <= start && run.end + offset >= end {
                color = run
                    .color
                    .as_deref()
                    .and_then(theme::parse_hex)
                    .map(Into::into)
                    .unwrap_or(base);
            }
        }
        let len = end - start;
        if let Some(last) = out.last_mut() {
            if last.color == color && last.font == *font {
                last.len += len;
                continue;
            }
        }
        out.push(TextRun {
            len,
            font: font.clone(),
            color,
            ..Default::default()
        });
    }
    if out.is_empty() {
        vec![TextRun {
            len: text.len(),
            font: font.clone(),
            color: base,
            ..Default::default()
        }]
    } else {
        out
    }
}

/// 下划线/删除线的度量（相对字号的比例），对应 SheetLens `Decoration` 表。
#[derive(Clone, Copy)]
struct Decoration {
    underline: f32,
    underline_thickness: f32,
    double: [f32; 2],
    double_thickness: f32,
    strike: f32,
    strike_thickness: f32,
}

fn decoration_for(family: Option<&str>) -> Decoration {
    let name: String = family
        .unwrap_or("")
        .chars()
        .map(|ch| match ch {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(ch as u32 - 0xFEE0).unwrap_or(ch),
            _ => ch,
        })
        .filter(|ch| !ch.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    if name.contains("meiryo") {
        Decoration {
            underline: 0.1,
            underline_thickness: 0.05,
            double: [0.028, 0.15],
            double_thickness: 0.06,
            strike: 0.372,
            strike_thickness: 0.053,
        }
    } else if name.contains("mspgothic") || name.contains("mspゴシック") {
        Decoration {
            underline: 0.1033,
            underline_thickness: 0.035,
            double: [0.018, 0.1],
            double_thickness: 0.04,
            strike: 0.2583,
            strike_thickness: 0.05,
        }
    } else if name.contains("yugothic") || name.contains("游ゴシック") {
        Decoration {
            underline: 0.1,
            underline_thickness: 0.05,
            double: [0.1, 0.2],
            double_thickness: 0.05,
            strike: 0.4183,
            strike_thickness: 0.0467,
        }
    } else if name.contains("calibri") {
        Decoration {
            underline: 0.1133,
            underline_thickness: 0.065,
            double: [0.0367, 0.1917],
            double_thickness: 0.0767,
            strike: 0.2499,
            strike_thickness: 0.065,
        }
    } else {
        Decoration {
            underline: 0.104,
            underline_thickness: 0.05,
            double: [0.03, 0.15],
            double_thickness: 0.055,
            strike: 0.324,
            strike_thickness: 0.054,
        }
    }
}

/// GPUI 与 SheetLens 相同方式摆放行盒：基线 = 顶 + (行高 - ascent - descent) / 2 + ascent。
fn baseline_y(shaped: &gpui::ShapedLine, top: f32, line_h: f32) -> f32 {
    let ascent = shaped.ascent.as_f32();
    let descent = shaped.descent.as_f32();
    top + (line_h - ascent - descent) / 2.0 + ascent
}

/// 字体空格宽度（像素）：用 "a a" 与 "aa" 的排版宽度差实测，失败退回 0.226em。
fn space_advance_px(window: &Window, font: &Font, size_px: f32, color: Hsla) -> f32 {
    let measure = |text: &str| {
        let runs = [TextRun {
            len: text.len(),
            font: font.clone(),
            color,
            ..Default::default()
        }];
        window
            .text_system()
            .shape_line(text.to_owned().into(), px(size_px), &runs, None)
            .width()
            .as_f32()
    };
    let diff = measure("a a") - measure("aa");
    if diff > 0.0 { diff } else { size_px * 0.226 }
}

#[allow(clippy::too_many_arguments)]
fn paint_decoration(
    window: &mut Window,
    family: Option<&str>,
    left: f32,
    width: f32,
    baseline: f32,
    size_px: f32,
    color: Hsla,
    underline: Option<&str>,
    strike: bool,
    underline_accounting: bool,
    full: Option<(f32, f32)>,
) {
    let underline = underline.unwrap_or("");
    if underline != "single" && underline != "double" && !strike {
        return;
    }
    let deco = decoration_for(family);
    if strike {
        let thickness = (deco.strike_thickness * size_px).max(1.0);
        let y = baseline - deco.strike * size_px - thickness / 2.0;
        fill_rect(window, left, y, width, thickness, color);
    }
    if underline != "single" && underline != "double" {
        return;
    }
    let accounting = underline_accounting && full.is_some();
    let (rule_left, rule_width, drop) = if accounting {
        let (full_left, full_width) = full.unwrap_or((left, width));
        let inset = 0.15 * size_px + 1.0;
        (full_left + inset, (full_width - inset * 2.0).max(0.0), 0.0375 * size_px)
    } else {
        (left, width, 0.0)
    };
    if underline == "single" {
        let thickness = (deco.underline_thickness * size_px).max(1.0);
        fill_rect(
            window,
            rule_left,
            baseline + deco.underline * size_px + drop,
            rule_width,
            thickness,
            color,
        );
    } else {
        let thickness = (deco.double_thickness * size_px).max(1.0);
        fill_rect(
            window,
            rule_left,
            baseline + deco.double[0] * size_px + drop,
            rule_width,
            thickness,
            color,
        );
        fill_rect(
            window,
            rule_left,
            baseline + deco.double[1] * size_px + drop,
            rule_width,
            thickness,
            color,
        );
    }
}

/// 溢出框（对应 SheetLens `valueBox`）：不换行、不缩放、非数字/日期的文字可以向空邻居
/// 延伸——左对齐向右、右对齐向左、居中向两侧；合并区域和有值的格子会挡住延伸。
/// 返回相对单元格左边的偏移、框宽，以及居中时绘图中心相对加宽框中心的偏移（屏幕像素）。
fn spill_box(
    horizontal: &str,
    col: u32,
    w: f32,
    needed: f32,
    cols: u32,
    col_width: impl Fn(u32) -> f32,
    blocked: impl Fn(u32) -> bool,
) -> (f32, f32, f32) {
    match horizontal {
        "center" => {
            let over = (needed - w) / 2.0;
            let mut room_left = 0.0;
            let mut next = col;
            while room_left < over && next > 0 {
                next -= 1;
                if blocked(next) {
                    break;
                }
                room_left += col_width(next);
            }
            let left = room_left.min(over);
            let mut room_right = 0.0;
            let mut next = col + 1;
            while room_right < over && next < cols {
                if blocked(next) {
                    break;
                }
                room_right += col_width(next);
                next += 1;
            }
            let right = room_right.min(over);
            (-left, w + left + right, (left - right) / 2.0)
        }
        "right" => {
            let mut reached = w;
            let mut next = col;
            while reached < needed && next > 0 {
                next -= 1;
                if blocked(next) {
                    break;
                }
                reached += col_width(next);
            }
            let width = reached.min(needed);
            (-(width - w), width, 0.0)
        }
        _ => {
            let mut reached = w;
            let mut next = col + 1;
            while reached < needed && next < cols {
                if blocked(next) {
                    break;
                }
                reached += col_width(next);
                next += 1;
            }
            (0.0, reached.min(needed), 0.0)
        }
    }
}

/// 单元格只读文字层（CellEditor）的几何与排版结果，坐标相对网格单元区域左上角。
pub struct CellEditorLayout {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    /// 文字内容盒（相对字段左上角）的左边与顶部偏移。
    pub text_left: f32,
    pub text_top: f32,
    pub text_width: f32,
    pub line_height: f32,
    pub font: Font,
    pub font_size: f32,
    pub color: Hsla,
    pub align: TextAlign,
    pub wrap: bool,
    pub background: Hsla,
    /// `readingOrder="2"`：文字层同样按 RTL 基方向排版（不改物理对齐）。
    pub rtl: bool,
}

/// 只读文字层定位/样式：与 `paint_cell_text` 共用溢出框、字体、内边距和对齐规则，
/// 双击进入编辑时文字不跳动，绿框覆盖整段溢出的文字。
#[allow(clippy::too_many_arguments)]
pub fn cell_editor_layout(
    window: &Window,
    g: &GridPaint,
    row: u32,
    col: u32,
    kind: &str,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> CellEditorLayout {
    let m = &g.metrics;
    let z = g.zoom as f32;
    let style_owned = effective_style(g, row, col);
    let style = style_owned.as_ref();
    let mut size_px = style
        .and_then(|s| s.size_px)
        .filter(|s| *s > 0.0)
        .map(font_size_px)
        .unwrap_or_else(|| font_size_px(m.layout.font_size_px)) as f32
        * z;
    let raw_family = style
        .and_then(|s| s.family.as_deref())
        .or(m.layout.font_family.as_deref());
    let family = mapped_family(raw_family);
    let bold = style.map(|s| s.bold).unwrap_or(false);
    let italic = style.map(|s| s.italic).unwrap_or(false);
    let weight = if bold {
        FontWeight::BOLD
    } else {
        FontWeight::NORMAL
    };
    let font_style = if italic {
        FontStyle::Italic
    } else {
        FontStyle::Normal
    };
    let mut font = font_with(family.clone(), weight, font_style);
    let color: Hsla = match style
        .and_then(|s| s.color.as_deref())
        .and_then(theme::parse_hex)
    {
        Some(color) => color.into(),
        None if kind == "error" => theme::destructive().into(),
        None => theme::foreground().into(),
    };
    let horizontal = style.and_then(|s| s.horizontal).unwrap_or(match kind {
        "number" | "date" => "right",
        "bool" => "center",
        _ => "left",
    });
    let vertical = style.and_then(|s| s.vertical).unwrap_or("bottom");
    let mut line_h = size_px * LINE_HEIGHT as f32;
    let indent = style.map(|s| s.indent).unwrap_or(0);
    let indent_px = if indent > 0 {
        (indent as f32 * 3.0 * space_advance_px(window, &font, size_px, color)).round()
    } else {
        0.0
    };
    let mut pad_left = CELL_PAD_LEFT as f32 * z
        + if horizontal == "left" || horizontal == "justify" || horizontal == "distributed" {
            indent_px
        } else {
            0.0
        };
    let is_filter_header = g.auto_filter.as_ref().is_some_and(|filter| {
        row == filter.row && col >= filter.col && col < filter.col + filter.cols
    });
    let pad_right = if is_filter_header {
        18.0 * z
    } else {
        CELL_PAD_RIGHT as f32 * z + if horizontal == "right" { indent_px } else { 0.0 }
    };
    if g.icons.contains_key(&(row, col)) {
        pad_left += 16.0 * z;
    }
    let inner_w = w - pad_left - pad_right;
    let wrap = style.map(|s| s.wrap).unwrap_or(false);
    let shrink = style.map(|s| s.shrink).unwrap_or(false);
    let rtl = style.and_then(|s| s.reading_order) == Some(2);
    let flat_text;
    let content = if wrap {
        text
    } else if text.contains('\n') {
        flat_text = text.replace('\n', "");
        flat_text.as_str()
    } else {
        text
    };
    let measure = |font: &Font, size_px: f32, value: &str| -> f32 {
        let shaped_value: String = if rtl && !value.is_empty() {
            format!("{RTL_MARK}{value}")
        } else {
            value.to_owned()
        };
        let runs = [TextRun {
            len: shaped_value.len(),
            font: font.clone(),
            color,
            ..Default::default()
        }];
        window
            .text_system()
            .shape_line(shaped_value.into(), px(size_px), &runs, None)
            .width()
            .as_f32()
    };
    if !wrap && shrink && inner_w > 0.0 {
        for _ in 0..3 {
            let measured = measure(&font, size_px, content);
            if measured <= inner_w || measured <= 0.0 {
                break;
            }
            size_px = (size_px * inner_w / measured).max(1.0);
            font = font_with(family.clone(), weight, font_style);
            line_h = size_px * LINE_HEIGHT as f32;
        }
    }
    let text_w = measure(&font, size_px, content);
    let allow_spill = merge_at(g, row, col).is_none()
        && !shrink
        && matches!(horizontal, "left" | "center" | "right")
        && kind != "number"
        && kind != "date";
    let (offset_x, box_w, shift) = if allow_spill && text_w > inner_w + 0.01 {
        let needed = text_w + pad_left + pad_right;
        spill_box(
            horizontal,
            col,
            w,
            needed,
            m.cols(),
            |c| m.col_w(c) as f32 * z,
            |c| merge_at(g, row, c).is_some() || !cell_text(g, row, c).is_empty(),
        )
    } else {
        (0.0, w, 0.0)
    };
    let box_x = x + offset_x;
    let (text_left, text_width) = match horizontal {
        "center" | "centerContinuous" => (pad_left + shift, box_w - pad_left - pad_right),
        "right" => (pad_left + (x - box_x), w - pad_left - pad_right),
        _ => (pad_left + (x - box_x), box_w - pad_left - pad_right),
    };
    let block_lines = if wrap {
        wrap_shaped(window, text, size_px, &font, color, inner_w.max(0.0), rtl)
            .len()
            .max(1)
    } else {
        1
    };
    let block_h = block_lines as f32 * line_h;
    let room = h - block_h;
    let pad_top = match vertical {
        "top" => 1.0,
        "middle" => (room / 2.0).max(0.0),
        _ => (room - 1.0).max(0.0),
    };
    let background: Hsla = if let Some(color) = g
        .marks
        .get(&(row, col))
        .and_then(|hex| theme::parse_hex(hex))
    {
        color.into()
    } else if g.view_mode == ViewMode::PageBreak
        && m.layout.print_area.as_ref().is_some_and(|area| {
            row < area.row
                || row >= area.row + area.rows
                || col < area.col
                || col >= area.col + area.cols
        })
    {
        rgb(super::paint::OUTSIDE_PRINT).into()
    } else if let Some(color) = style
        .and_then(|s| s.fill.as_deref())
        .and_then(theme::parse_hex)
    {
        color.into()
    } else {
        theme::background().into()
    };
    let align = match horizontal {
        "center" | "centerContinuous" => TextAlign::Center,
        "right" => TextAlign::Right,
        _ => TextAlign::Left,
    };
    CellEditorLayout {
        left: box_x,
        top: y,
        width: box_w + 1.0,
        height: h + 1.0,
        text_left,
        text_top: pad_top,
        text_width: text_width.max(0.0),
        line_height: line_h,
        font,
        font_size: size_px,
        color,
        align,
        wrap,
        background,
        rtl,
    }
}

/// 旋转/竖排文字与格边的最小内缩（SheetLens `TURN_INSET`，随缩放放大）。
const TURN_INSET: f32 = 2.0;

/// 竖排文字每个字符在格内的落点（相对单元格左上角），对应 SheetLens `paintTurnedText`
/// 的 stacked 分支：整列在格内按 valign 放置，每个字符按 horizontal（默认居中）对齐。
#[allow(clippy::too_many_arguments)]
fn stacked_origin(
    index: usize,
    count: usize,
    pitch: f32,
    box_w: f32,
    box_h: f32,
    inset: f32,
    horizontal: Option<&str>,
    vertical: &str,
    char_w: f32,
) -> (f32, f32) {
    let total = count as f32 * pitch;
    let top = match vertical {
        "top" => inset,
        "middle" => (box_h - total) / 2.0,
        _ => box_h - total,
    };
    let tx = match horizontal {
        Some("left") => inset,
        Some("right") => box_w - inset - char_w,
        _ => box_w / 2.0 - char_w / 2.0,
    };
    (tx, top + index as f32 * pitch)
}

/// 旋转文字每行的绘制原点与 SVG 旋转角度（相对单元格左上角）。角度按 SheetLens
/// 的测量规则：四分之一转贴边/居中定位，其它角度按行块中心放在格中心。
#[allow(clippy::too_many_arguments)]
fn turned_line_placement(
    index: usize,
    pitch: f32,
    length: f32,
    box_w: f32,
    box_h: f32,
    inset: f32,
    angle: i16,
    horizontal: Option<&str>,
    vertical: &str,
    ascent: f32,
    descent: f32,
) -> (f32, f32, f32) {
    let ccw = angle > 0;
    let degree = -(angle as f32);
    let rad = degree.to_radians();
    let baseline = if horizontal == Some("center") {
        box_w / 2.0 + (ascent - descent) / 2.0
    } else if ccw {
        box_w - inset - descent
    } else {
        inset + descent
    };
    let (x, y) = if angle.abs() == 90 {
        let x = if ccw {
            baseline - index as f32 * pitch
        } else {
            baseline + index as f32 * pitch
        };
        let y = match vertical {
            "top" => {
                if ccw {
                    inset + length
                } else {
                    inset
                }
            }
            "middle" => {
                if ccw {
                    box_h / 2.0 + length / 2.0
                } else {
                    box_h / 2.0 - length / 2.0
                }
            }
            _ => {
                if ccw {
                    box_h - inset
                } else {
                    box_h - inset - length
                }
            }
        };
        (x, y)
    } else {
        let cos = rad.cos();
        let sin = rad.sin();
        let across = (descent - ascent) / 2.0;
        (
            box_w / 2.0 - (length / 2.0) * cos + across * sin,
            box_h / 2.0 - (length / 2.0) * sin - across * cos,
        )
    };
    (x, y, degree)
}

fn single_line_width(
    window: &Window,
    text: &str,
    size_px: f32,
    font: &Font,
    color: Hsla,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let runs = [TextRun {
        len: text.len(),
        font: font.clone(),
        color,
        ..Default::default()
    }];
    window
        .text_system()
        .shape_line(text.to_owned().into(), px(size_px), &runs, None)
        .width()
        .as_f32()
}

#[allow(clippy::too_many_arguments)]
fn paint_turned_text(
    window: &mut Window,
    cx: &mut App,
    style: Option<&CellStyle>,
    font: &Font,
    size_px: f32,
    color: Hsla,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    z: f32,
    text: &str,
    rotation: i16,
    stacked: bool,
    rtl: bool,
) {
    let content = text.replace('\n', "");
    if content.is_empty() || w <= 0.0 || h <= 0.0 {
        return;
    }
    let metrics_runs = [TextRun {
        len: 2,
        font: font.clone(),
        color,
        ..Default::default()
    }];
    let metrics_line = window
        .text_system()
        .shape_line("Mg".into(), px(size_px), &metrics_runs, None);
    let (ascent, descent) = {
        let ascent = metrics_line.ascent.as_f32();
        let descent = metrics_line.descent.as_f32();
        if ascent > 0.0 {
            (ascent, descent.max(0.0))
        } else {
            (size_px * 0.8, size_px * 0.2)
        }
    };
    let pitch = (ascent + descent).max(1.0);
    let inset = TURN_INSET * z;
    let horizontal = style.and_then(|s| s.horizontal);
    let vertical = style.and_then(|s| s.vertical).unwrap_or("bottom");
    if stacked {
        let chars: Vec<char> = content.chars().collect();
        let mask = ContentMask {
            bounds: Bounds {
                origin: point(px(x), px(y)),
                size: size(px(w), px(h)),
            },
        };
        window.with_content_mask(Some(mask), |window| {
            for (index, ch) in chars.iter().enumerate() {
                let ch_text = ch.to_string();
                let runs = [TextRun {
                    len: ch_text.len(),
                    font: font.clone(),
                    color,
                    ..Default::default()
                }];
                let line = window.text_system().shape_line(
                    ch_text.into(),
                    px(size_px),
                    &runs,
                    None,
                );
                let char_w = line.width().as_f32();
                let (tx, ty) = stacked_origin(
                    index,
                    chars.len(),
                    pitch,
                    w,
                    h,
                    inset,
                    horizontal,
                    vertical,
                    char_w,
                );
                let _ = line.paint(
                    point(px(x + tx), px(y + ty)),
                    px(pitch),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
        });
        return;
    }
    let wrap = style.map(|s| s.wrap).unwrap_or(false);
    let max_len = (h - inset * 2.0).max(0.0);
    let lines: Vec<(String, f32)> = if wrap {
        wrap_shaped(window, &content, size_px, font, color, max_len, rtl)
            .into_iter()
            .map(|wrapped| {
                let line = if rtl {
                    format!("{RTL_MARK}{}", wrapped.text)
                } else {
                    wrapped.text
                };
                (line, wrapped.line.width().as_f32())
            })
            .collect()
    } else {
        let line = if rtl {
            format!("{RTL_MARK}{content}")
        } else {
            content
        };
        let width = single_line_width(window, &line, size_px, font, color);
        vec![(line, width)]
    };
    let (fill_hex, fill_alpha) = css_color(color);
    let family_name = font.family.to_string();
    let family = svg_font_family(&[family_name.as_str()]);
    let weight = if style.map(|s| s.bold).unwrap_or(false) {
        "600"
    } else {
        "normal"
    };
    let font_style = if style.map(|s| s.italic).unwrap_or(false) {
        "italic"
    } else {
        "normal"
    };
    let Some(svg) = turned_text_svg(
        w,
        h,
        size_px,
        fill_hex,
        fill_alpha,
        &family,
        weight,
        font_style,
        &lines,
        rotation,
        horizontal,
        vertical,
        inset,
        pitch,
        ascent,
        descent,
    ) else {
        return;
    };
    let bounds = Bounds {
        origin: point(px(x), px(y)),
        size: size(px(w), px(h)),
    };
    paint_svg_image(window, cx, &svg, bounds);
}

#[allow(clippy::too_many_arguments)]
fn turned_text_svg(
    w: f32,
    h: f32,
    size_px: f32,
    fill_hex: String,
    fill_alpha: f32,
    family: &str,
    weight: &str,
    font_style: &str,
    lines: &[(String, f32)],
    rotation: i16,
    horizontal: Option<&str>,
    vertical: &str,
    inset: f32,
    pitch: f32,
    ascent: f32,
    descent: f32,
) -> Option<String> {
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">"#,
        svg_num(w),
        svg_num(h),
        svg_num(w),
        svg_num(h)
    );
    let mut painted = false;
    for (index, (line, length)) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let (lx, ly, degree) = turned_line_placement(
            index,
            pitch,
            *length,
            w,
            h,
            inset,
            rotation,
            horizontal,
            vertical,
            ascent,
            descent,
        );
        painted = true;
        svg.push_str(&format!(
            r#"<g transform="translate({} {}) rotate({})"><text xml:space="preserve" x="0" y="0" font-family="{}" font-size="{}" font-weight="{}" font-style="{}" fill="{}" fill-opacity="{}" text-anchor="start">{}</text></g>"#,
            svg_num(lx),
            svg_num(ly),
            svg_num(degree),
            xml_escape(family, true),
            svg_num(size_px),
            weight,
            font_style,
            xml_escape(&fill_hex, true),
            svg_num(fill_alpha),
            xml_escape(line, false)
        ));
    }
    if !painted {
        return None;
    }
    svg.push_str("</svg>");
    Some(svg)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_cell_text(
    window: &mut Window,
    cx: &mut App,
    g: &GridPaint,
    row: u32,
    col: u32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    z: f32,
    icon: Option<&IconCell>,
    in_run: bool,
) {
    let text = cell_text(g, row, col);
    let text_color_runs = g.text_colors.get(&(row, col)).map(Vec::as_slice);
    let has_icon = icon.is_some();
    if text.is_empty() && !has_icon {
        return;
    }
    let m = &g.metrics;
    let layout = &m.layout;
    let style_owned = effective_style(g, row, col);
    let style = style_owned.as_ref();
    let mut size_px = style
        .and_then(|s| s.size_px)
        .filter(|s| *s > 0.0)
        .map(font_size_px)
        .unwrap_or_else(|| font_size_px(layout.font_size_px)) as f32
        * z;
    let raw_family = style
        .and_then(|s| s.family.as_deref())
        .or(layout.font_family.as_deref());
    let family = mapped_family(raw_family);
    let bold = style.map(|s| s.bold).unwrap_or(false);
    let italic = style.map(|s| s.italic).unwrap_or(false);
    let weight = if bold {
        FontWeight::BOLD
    } else {
        FontWeight::NORMAL
    };
    let font_style = if italic {
        FontStyle::Italic
    } else {
        FontStyle::Normal
    };
    let mut font = font_with(family.clone(), weight, font_style);
    let kind = cell_kind(g, row, col);
    let color: Hsla = match style
        .and_then(|s| s.color.as_deref())
        .and_then(theme::parse_hex)
    {
        Some(color) => color.into(),
        None if kind == "error" => theme::destructive().into(),
        None => theme::foreground().into(),
    };
    let horizontal = style.and_then(|s| s.horizontal).unwrap_or(match kind {
        "number" | "date" => "right",
        "bool" => "center",
        _ => "left",
    });
    let vertical = style.and_then(|s| s.vertical).unwrap_or("bottom");
    let underline = style.and_then(|s| s.underline);
    let strike = style.map(|s| s.strike).unwrap_or(false);
    let accounting = style.map(|s| s.underline_accounting).unwrap_or(false);
    let mut line_h = size_px * LINE_HEIGHT as f32;
    let indent = style.map(|s| s.indent).unwrap_or(0);
    // 一级缩进 = 3 个字体空格宽（SheetLens indentPadding：按实际字体量空格）
    let indent_px = if indent > 0 {
        (indent as f32 * 3.0 * space_advance_px(window, &font, size_px, color)).round()
    } else {
        0.0
    };
    let mut pad_left = CELL_PAD_LEFT as f32 * z
        + if horizontal == "left" || horizontal == "justify" || horizontal == "distributed" {
            indent_px
        } else {
            0.0
        };
    let is_filter_header = g.auto_filter.as_ref().is_some_and(|filter| {
        row == filter.row
            && col >= filter.col
            && col < filter.col + filter.cols
    });
    let pad_right = if is_filter_header {
        // 筛选表头右侧给下拉按钮留白（SheetLens FILTER_HEADER_PAD_RIGHT = 18）
        18.0 * z
    } else {
        CELL_PAD_RIGHT as f32 * z + if horizontal == "right" { indent_px } else { 0.0 }
    };
    let mut text_left = x + pad_left;
    // 原始可用宽度（可能 <= 0：缩进/图标超出窄列）。不钳到 1px：
    // SheetLens 在 available <= 0 时直接不画文字，钳成 1px 会在格左缘漏出一点字头。
    let mut inner_w = w - pad_left - pad_right;

    // 图标集：14px 矢量图标居中画在格左，文本向右让出 ICON_INSET(16px)，同 SheetLens。
    if let Some(icon) = icon {
        let icon_px = 14.0 * z;
        let ix = x + CELL_PAD_LEFT as f32 * z;
        let iy = y + (h - icon_px) / 2.0;
        paint_cond_icon(window, ix, iy, icon_px, &icon.family, icon.level);
        let shift = 16.0 * z;
        pad_left += shift;
        text_left += shift;
        inner_w -= shift;
    }
    if text.is_empty() {
        return;
    }
    // 旋转（`textRotation` ±90 或任意角度）与竖排（255）单元格文字：对应 SheetLens
    // `paintTurnedText`。这里在换行/缩小/溢出分支之前分流，使用整格矩形并裁到格内。
    let rotation = style.map(|s| s.rotation).unwrap_or(0);
    let stacked = style.map(|s| s.stacked).unwrap_or(false);
    // `readingOrder="2"`：RTL 基方向（不改物理对齐，只改混排顺序，同 SheetLens）。
    let rtl = style.and_then(|s| s.reading_order) == Some(2);
    if stacked || rotation != 0 {
        paint_turned_text(
            window, cx, style, &font, size_px, color, x, y, w, h, z, text, rotation, stacked,
            rtl,
        );
        return;
    }
    let wrap = style.map(|s| s.wrap).unwrap_or(false);
    let shrink = style.map(|s| s.shrink).unwrap_or(false);
    if (wrap || shrink) && inner_w <= 0.0 {
        return;
    }

    // 富文本：各 run 自带颜色/字体，放得下才走富文本路径
    if inner_w > 0.0 {
        if let Some(runs) = g.rich.get(&(row, col)) {
            if try_paint_rich(
                window, cx, runs, x, y, w, h, text_left, inner_w, vertical, horizontal, z,
                size_px, color, layout, style, rtl,
            ) {
                return;
            }
        }
    }

    // 自动换行：逐段排版（手动换行符只在自动换行时生效，与 SheetLens layoutLines 一致）
    if wrap {
        let lines = wrap_shaped(window, text, size_px, &font, color, inner_w, rtl);
        if lines.is_empty() {
            return;
        }
        let total_h = lines.len() as f32 * line_h;
        let mut ty = match vertical {
            "top" => y + 1.0,
            "middle" => y + (h - total_h) / 2.0,
            _ => y + h - total_h - 1.0,
        };
        if ty < y {
            ty = y;
        }
        let justify_all = horizontal == "distributed";
        // Excel 把自动换行文字裁在单元格（合并格为整个合并区域）高度内：行高不够时
        // 只显示放得下的行，不会溢出到下一行覆盖别的格子。
        let mask = ContentMask {
            bounds: Bounds {
                origin: point(px(x), px(y)),
                size: size(px(w.max(0.0)), px(h.max(0.0))),
            },
        };
        window.with_content_mask(Some(mask), |window| {
            for (index, wrapped) in lines.iter().enumerate() {
                let lw = wrapped.line.width().as_f32();
                let stretches = (horizontal == "justify" || justify_all)
                    && (index + 1 < lines.len() || justify_all);
                let baseline = baseline_y(&wrapped.line, ty, line_h);
                if stretches
                    && lw < inner_w - 0.5
                    && paint_justified(
                        window, cx, &wrapped.text, size_px, &font, color, text_left, inner_w, ty,
                        line_h,
                    )
                {
                    paint_decoration(
                        window, raw_family, text_left, inner_w, baseline, size_px, color,
                        underline, strike, accounting, Some((text_left, inner_w)),
                    );
                    ty += line_h;
                    continue;
                }
                let tx = match horizontal {
                    "center" | "centerContinuous" => text_left + (inner_w - lw) / 2.0,
                    "right" => text_left + inner_w - lw,
                    _ => text_left,
                };
                let _ = wrapped.line.paint(
                    point(px(tx), px(ty)),
                    px(line_h),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
                paint_decoration(
                    window, raw_family, tx, lw, baseline, size_px, color, underline, strike,
                    accounting, Some((text_left, inner_w)),
                );
                ty += line_h;
            }
        });
        return;
    }

    // 不自动换行时，手动换行符直接抹掉按单行画（SheetLens 的 flatText）
    let flat_text;
    let text = if text.contains('\n') {
        flat_text = text.replace('\n', "");
        flat_text.as_str()
    } else {
        text
    };
    if text.is_empty() {
        return;
    }

    // 缩小字体以适应列宽：最多按实测宽度缩三轮（对应 SheetLens 的 shrink 逻辑）
    let rtl_prefix = if rtl { RTL_MARK.len() } else { 0 };
    let shaped_text: String = if rtl {
        format!("{RTL_MARK}{text}")
    } else {
        text.to_owned()
    };
    if shrink {
        for _ in 0..3 {
            let runs = color_runs(&shaped_text, &font, color, text_color_runs, rtl_prefix);
            let measured = window
                .text_system()
                .shape_line(shaped_text.clone().into(), px(size_px), &runs, None)
                .width()
                .as_f32();
            if measured <= inner_w || measured <= 0.0 {
                break;
            }
            size_px = (size_px * inner_w / measured).max(1.0);
            font = font_with(family.clone(), weight, font_style);
            line_h = size_px * LINE_HEIGHT as f32;
        }
    }

    let runs = color_runs(&shaped_text, &font, color, text_color_runs, rtl_prefix);
    let shaped = window
        .text_system()
        .shape_line(shaped_text.into(), px(size_px), &runs, None);
    let text_w = shaped.width().as_f32();

    let ty = match vertical {
        "top" => y + 1.0,
        "middle" => y + (h - line_h) / 2.0,
        _ => y + h - line_h - 1.0,
    };
    // 分散对齐：按字/词间距把整行铺满单元格宽度
    if horizontal == "distributed" && inner_w > 0.0 && text_w < inner_w - 0.5 {
        let baseline = baseline_y(&shaped, ty, line_h);
        if paint_justified(
            window, cx, text, size_px, &font, color, text_left, inner_w, ty, line_h,
        ) {
            paint_decoration(
                window, raw_family, text_left, inner_w, baseline, size_px, color, underline,
                strike, accounting, Some((text_left, inner_w)),
            );
            return;
        }
    }

    // 溢出框（对应 SheetLens valueBox）：不换行、不缩放、非数字/日期的文字可以向空邻居
    // 延伸——左对齐向右、右对齐向左、居中向两侧，但中心仍钉在自己的格子上；
    // 合并区域和有值的格子会挡住延伸。
    let allow_spill = !in_run
        && !shrink
        && matches!(horizontal, "left" | "center" | "right")
        && kind != "number"
        && kind != "date";
    let (box_offset_x, box_w) = if allow_spill && text_w > inner_w + 0.01 {
        let needed = text_w + pad_left + pad_right;
        let (offset_x, width, _) = spill_box(
            horizontal,
            col,
            w,
            needed,
            m.cols(),
            |c| m.col_w(c) as f32 * z,
            |c| {
                merge_at(g, row, c).is_some() || !cell_text(g, row, c).is_empty()
            },
        );
        (offset_x, width)
    } else {
        (0.0, w)
    };
    let box_x = x + box_offset_x;
    let inner_x = box_x + pad_left;
    let available = box_w - pad_left - pad_right;
    if available <= 0.0 {
        return;
    }
    let tx = match horizontal {
        "center" | "centerContinuous" => text_left + (inner_w - text_w) / 2.0,
        "right" => inner_x + available - text_w,
        _ => inner_x,
    };
    let baseline = baseline_y(&shaped, ty, line_h);
    let needs_clip = text_w > available + 0.01;
    let mut paint_text = |window: &mut Window| {
        let _ = shaped.paint(
            point(px(tx), px(ty)),
            px(line_h),
            TextAlign::Left,
            None,
            window,
            cx,
        );
        paint_decoration(
            window,
            raw_family,
            tx,
            text_w,
            baseline,
            size_px,
            color,
            underline,
            strike,
            accounting,
            Some((inner_x, available)),
        );
    };
    if needs_clip {
        let mask = ContentMask {
            bounds: Bounds {
                origin: point(px(inner_x), px(y)),
                size: size(px(available.max(0.0)), px(h)),
            },
        };
        window.with_content_mask(Some(mask), paint_text);
    } else {
        paint_text(window);
    }
}

/// 分散/两端对齐：把一行文字按词（有空格时）或按字符（日语等无空格时）拉开，铺满 `target_w`。
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_justified(
    window: &mut Window,
    cx: &mut App,
    source: &str,
    size_px: f32,
    font: &Font,
    color: Hsla,
    inner_x: f32,
    target_w: f32,
    ty: f32,
    line_h: f32,
) -> bool {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return false;
    }
    let words: Vec<&str> = trimmed.split_whitespace().collect();
    let parts: Vec<String> = if words.len() > 1 {
        words.into_iter().map(str::to_owned).collect()
    } else {
        trimmed.chars().map(|ch| ch.to_string()).collect()
    };
    if parts.len() < 2 {
        return false;
    }
    let mut shaped: Vec<(gpui::ShapedLine, f32)> = Vec::with_capacity(parts.len());
    let mut ink = 0.0f32;
    for part in &parts {
        let runs = [TextRun {
            len: part.len(),
            font: font.clone(),
            color,
            ..Default::default()
        }];
        let line = window
            .text_system()
            .shape_line(part.clone().into(), px(size_px), &runs, None);
        let part_w = line.width().as_f32();
        ink += part_w;
        shaped.push((line, part_w));
    }
    if ink >= target_w - 0.5 {
        return false;
    }
    let gap = (target_w - ink) / (shaped.len() as f32 - 1.0);
    let mut at = inner_x;
    for (line, part_w) in &shaped {
        let _ = line.paint(
            point(px(at), px(ty)),
            px(line_h),
            TextAlign::Left,
            None,
            window,
            cx,
        );
        at += part_w + gap;
    }
    true
}

#[allow(clippy::too_many_arguments)]
pub(super) fn try_paint_rich(
    window: &mut Window,
    cx: &mut App,
    runs: &[RichRun],
    _x: f32,
    y: f32,
    _w: f32,
    h: f32,
    text_left: f32,
    inner_w: f32,
    vertical: &str,
    horizontal: &str,
    z: f32,
    base_size: f32,
    base_color: Hsla,
    layout: &SheetLayout,
    style: Option<&CellStyle>,
    rtl: bool,
) -> bool {
    struct RichShape {
        shaped: gpui::ShapedLine,
        layout_size: f32,
        draw_size: f32,
        rise: f32,
        family_raw: String,
        underline: Option<&'static str>,
        strike: bool,
        color: Hsla,
    }
    if runs.is_empty() {
        return false;
    }
    let mut shapes: Vec<RichShape> = Vec::with_capacity(runs.len());
    let mut total_w = 0.0f32;
    // RTL 基方向：各 run 按相反顺序排（从右到左），每段自身加 RLM 以 RTL 为基方向。
    let ordered: Vec<&RichRun> = if rtl {
        runs.iter().rev().collect()
    } else {
        runs.iter().collect()
    };
    for run in ordered {
        if run.text.is_empty() {
            continue;
        }
        let layout_size = run
            .font
            .as_ref()
            .and_then(|f| f.size_px)
            .filter(|s| *s > 0.0)
            .map(font_size_px)
            .unwrap_or_else(|| {
                style
                    .and_then(|s| s.size_px)
                    .filter(|s| *s > 0.0)
                    .map(font_size_px)
                    .unwrap_or_else(|| font_size_px(layout.font_size_px))
            }) as f32
            * z;
        let raw_family = run
            .font
            .as_ref()
            .and_then(|f| f.family.as_deref())
            .or(style.and_then(|s| s.family.as_deref()))
            .or(layout.font_family.as_deref());
        let family = mapped_family(raw_family);
        let bold = run
            .font
            .as_ref()
            .and_then(|f| f.bold)
            .unwrap_or_else(|| style.map(|s| s.bold).unwrap_or(false));
        let italic = run
            .font
            .as_ref()
            .and_then(|f| f.italic)
            .unwrap_or_else(|| style.map(|s| s.italic).unwrap_or(false));
        let font = font_with(
            family,
            if bold {
                FontWeight::BOLD
            } else {
                FontWeight::NORMAL
            },
            if italic {
                FontStyle::Italic
            } else {
                FontStyle::Normal
            },
        );
        let vert = run
            .font
            .as_ref()
            .and_then(|f| f.vert_align)
            .or(style.and_then(|s| s.vert_align));
        let draw_size = if vert.is_some() {
            (layout_size * 2.0 / 3.0).max(1.0)
        } else {
            layout_size
        };
        let rise = match vert {
            Some("superscript") => -0.5 * layout_size,
            Some("subscript") => 0.2 * layout_size,
            _ => 0.0,
        };
        let underline = match run.font.as_ref().and_then(|f| f.underline) {
            Some(value) => Some(value),
            None => style.and_then(|s| s.underline),
        };
        let strike = run
            .font
            .as_ref()
            .and_then(|f| f.strike)
            .unwrap_or_else(|| style.map(|s| s.strike).unwrap_or(false));
        let color: Hsla = run
            .color
            .as_deref()
            .and_then(theme::parse_hex)
            .map(Into::into)
            .unwrap_or(base_color);
        let shaped_text = if rtl {
            format!("{RTL_MARK}{}", run.text)
        } else {
            run.text.clone()
        };
        let text_runs = [TextRun {
            len: shaped_text.len(),
            font,
            color,
            ..Default::default()
        }];
        let shaped = window
            .text_system()
            .shape_line(shaped_text.into(), px(draw_size), &text_runs, None);
        total_w += shaped.width().as_f32();
        shapes.push(RichShape {
            shaped,
            layout_size,
            draw_size,
            rise,
            family_raw: raw_family.unwrap_or("").to_owned(),
            underline,
            strike,
            color,
        });
    }
    if shapes.is_empty() || total_w > inner_w {
        return false;
    }
    let tx = match horizontal {
        "center" | "centerContinuous" => text_left + (inner_w - total_w) / 2.0,
        "right" => text_left + inner_w - total_w,
        _ => text_left,
    };
    let max_size = shapes
        .iter()
        .map(|shape| shape.layout_size)
        .fold(base_size, f32::max);
    let line_h = max_size * LINE_HEIGHT as f32;
    let ty = match vertical {
        "top" => y + 1.0,
        "middle" => y + (h - line_h) / 2.0,
        _ => y + h - line_h - 1.0,
    };
    let mut cursor = tx;
    for shape in shapes {
        let run_line_h = shape.draw_size * LINE_HEIGHT as f32;
        let run_y = ty + (line_h - run_line_h) + shape.rise;
        let width = shape.shaped.width().as_f32();
        let baseline = baseline_y(&shape.shaped, run_y, run_line_h);
        let _ = shape.shaped.paint(
            point(px(cursor), px(run_y)),
            px(run_line_h),
            TextAlign::Left,
            None,
            window,
            cx,
        );
        paint_decoration(
            window,
            Some(&shape.family_raw),
            cursor,
            width,
            baseline,
            shape.draw_size,
            shape.color,
            shape.underline,
            shape.strike,
            false,
            Some((text_left, inner_w)),
        );
        cursor += width;
    }
    true
}

/// 超宽文本按字符二分截断到 `max_w` 以内。
/// 按宽度把文本贪心折成多行；保留显式换行。
pub(super) fn is_cjk(ch: char) -> bool {
    let code = ch as u32;
    (0x3000..=0x30ff).contains(&code)
        || (0x3400..=0x4dbf).contains(&code)
        || (0x4e00..=0x9fff).contains(&code)
        || (0xff00..=0xffef).contains(&code)
}

/// 可断行的最小块：CJK 字符各自成块；拉丁词连同末尾的连字符/空白算一块（对应 SheetLens `breakableChunks`）。
pub(super) fn breakable_chunks(paragraph: &str) -> Vec<&str> {
    let mut chunks = Vec::new();
    let mut chars = paragraph.char_indices().peekable();
    while let Some((at, ch)) = chars.next() {
        if is_cjk(ch) {
            chunks.push(&paragraph[at..at + ch.len_utf8()]);
            continue;
        }
        let mut end = at + ch.len_utf8();
        let mut last = ch;
        if last != '-' && !last.is_whitespace() {
            while let Some(&(next_at, next_ch)) = chars.peek() {
                if is_cjk(next_ch) {
                    break;
                }
                chars.next();
                end = next_at + next_ch.len_utf8();
                last = next_ch;
                if last == '-' || last.is_whitespace() {
                    break;
                }
            }
        }
        chunks.push(&paragraph[at..end]);
    }
    chunks
}

pub(super) struct WrappedLine {
    text: String,
    line: gpui::ShapedLine,
}

pub(super) fn wrap_shaped(
    window: &Window,
    text: &str,
    size_px: f32,
    font: &Font,
    color: Hsla,
    max_w: f32,
    rtl: bool,
) -> Vec<WrappedLine> {
    let mut out: Vec<WrappedLine> = Vec::new();
    let shape = |line: &str| {
        let shaped_text: String = if rtl && !line.is_empty() {
            format!("{RTL_MARK}{line}")
        } else {
            line.to_owned()
        };
        let runs = [TextRun {
            len: shaped_text.len(),
            font: font.clone(),
            color,
            ..Default::default()
        }];
        window
            .text_system()
            .shape_line(shaped_text.into(), px(size_px), &runs, None)
    };
    let wrapped = |line: &str| {
        let trimmed = line.trim_end();
        WrappedLine {
            text: trimmed.to_owned(),
            line: shape(trimmed),
        }
    };
    if max_w <= 0.0 {
        out.push(wrapped(""));
        return out;
    }
    let fits = |slice: &str| shape(slice).width().as_f32() <= max_w;
    for paragraph in text.split('\n') {
        if paragraph.is_empty() {
            out.push(wrapped(""));
            continue;
        }
        let mut line = String::new();
        // 当前行在 paragraph 里的起始字节偏移
        let mut pos = 0usize;
        for chunk in breakable_chunks(paragraph) {
            let candidate_end = pos + line.len() + chunk.len();
            if fits(&paragraph[pos..candidate_end]) {
                line.push_str(chunk);
                continue;
            }
            if !line.is_empty() {
                out.push(wrapped(&line));
                pos += line.len();
                line.clear();
            }
            // 单个块比整行还宽时，在块内部按字符拆开（至少取一个字符，保证前进）
            let mut rest = chunk;
            while !rest.is_empty() && !fits(&paragraph[pos..pos + rest.len()]) {
                let boundaries: Vec<usize> = rest
                    .char_indices()
                    .map(|(i, _)| i)
                    .skip(1)
                    .chain(std::iter::once(rest.len()))
                    .collect();
                let mut take = boundaries[0];
                for &boundary in &boundaries {
                    if fits(&rest[..boundary]) {
                        take = boundary;
                    } else {
                        break;
                    }
                }
                let piece = &rest[..take];
                out.push(WrappedLine {
                    text: piece.to_owned(),
                    line: shape(piece),
                });
                rest = &rest[take..];
                pos += take;
                if out.len() > 4096 {
                    return out;
                }
            }
            line = rest.to_owned();
            if out.len() > 4096 {
                return out;
            }
        }
        out.push(wrapped(&line));
        if out.len() > 4096 {
            return out;
        }
    }
    out
}

#[cfg(test)]
mod text_wrap_tests {
    use super::*;

    #[test]
    fn spill_box_matches_value_box_rules() {
        let width = |_c: u32| 10.0;
        // 左对齐向右扩散，遇到有值/合并邻居停下
        let (dx, w, shift) = spill_box("left", 0, 10.0, 33.0, 6, width, |c| c == 3);
        assert_eq!((dx, w, shift), (0.0, 30.0, 0.0));
        // 右对齐向左扩散，偏移为负
        let (dx, w, shift) = spill_box("right", 5, 10.0, 35.0, 6, width, |c| c == 2);
        assert_eq!((dx, w, shift), (-20.0, 30.0, 0.0));
        // 居中两侧等量扩散
        let (dx, w, shift) = spill_box("center", 2, 10.0, 40.0, 5, width, |_| false);
        assert_eq!((dx, w, shift), (-15.0, 40.0, 0.0));
        // 居中一侧没有空间：框不对称，绘图中心偏移抵消（仍需钉在原格中心）
        let (dx, w, shift) = spill_box("center", 0, 10.0, 30.0, 6, width, |_| false);
        assert_eq!((dx, w, shift), (0.0, 20.0, -5.0));
        // 紧邻有值时完全不溢出
        let (dx, w, shift) = spill_box("left", 0, 10.0, 25.0, 6, width, |_| true);
        assert_eq!((dx, w, shift), (0.0, 10.0, 0.0));
    }

    #[test]
    fn breakable_chunks_keep_latin_words_and_split_cjk() {
        assert_eq!(
            breakable_chunks("営業ABC support-system テスト"),
            vec!["営", "業", "ABC ", "support-", "system ", "テ", "ス", "ト"]
        );
        assert_eq!(breakable_chunks("a-b"), vec!["a-", "b"]);
        assert_eq!(breakable_chunks("  "), vec![" ", " "]);
    }

    #[test]
    fn turned_text_placement_matches_sheetlens_rules() {
        // 逆时针 90°（Excel 角度 +90，读作自下而上）：基线贴右缘，末行从底边起
        let (x, y, deg) =
            turned_line_placement(0, 13.0, 50.0, 40.0, 100.0, 2.0, 90, None, "bottom", 10.0, 3.0);
        assert!((x - 35.0).abs() < 1e-4 && (y - 98.0).abs() < 1e-4 && deg == -90.0);
        let (x, _, _) =
            turned_line_placement(1, 13.0, 50.0, 40.0, 100.0, 2.0, 90, None, "bottom", 10.0, 3.0);
        assert!((x - 22.0).abs() < 1e-4, "后续行向单元格内部排");
        // 顺时针 90°（-90）：基线贴左缘
        let (x, y, deg) =
            turned_line_placement(0, 13.0, 50.0, 40.0, 100.0, 2.0, -90, None, "bottom", 10.0, 3.0);
        assert!((x - 5.0).abs() < 1e-4 && (y - 48.0).abs() < 1e-4 && deg == 90.0);
        // 水平居中与垂直对齐
        let (x, y, _) =
            turned_line_placement(0, 13.0, 50.0, 40.0, 100.0, 2.0, 90, Some("center"), "top", 10.0, 3.0);
        assert!((x - 23.5).abs() < 1e-4 && (y - 52.0).abs() < 1e-4);
        let (_, y, _) =
            turned_line_placement(0, 13.0, 50.0, 40.0, 100.0, 2.0, 90, None, "middle", 10.0, 3.0);
        assert!((y - 75.0).abs() < 1e-4);
        // 非四分之一角：行块中心放在格中心
        let (x, y, deg) =
            turned_line_placement(0, 13.0, 30.0, 40.0, 100.0, 2.0, 45, None, "bottom", 10.0, 3.0);
        let rad = (-45.0_f32).to_radians();
        let across = (3.0_f32 - 10.0) / 2.0;
        assert!(
            (x - (20.0 - 15.0 * rad.cos() + across * rad.sin())).abs() < 1e-3
                && (y - (50.0 - 15.0 * rad.sin() - across * rad.cos())).abs() < 1e-3
                && deg == -45.0
        );
    }

    #[test]
    fn rtl_prefix_shifts_character_colour_ranges() {
        // RTL 基方向在文字前加零宽 RLM；按字符颜色区间相对原文，需按前缀字节数平移。
        let shaped = format!("{RTL_MARK}abc");
        let colors = vec![TextColorRun {
            start: 1,
            end: 3,
            color: Some("#FF0000".to_owned()),
        }];
        let font = theme::font(gpui::FontWeight::NORMAL);
        let base: Hsla = theme::foreground().into();
        let runs = color_runs(&shaped, &font, base, Some(&colors), RTL_MARK.len());
        assert_eq!(runs.iter().map(|run| run.len).sum::<usize>(), shaped.len());
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].color, base);
        assert_eq!(
            runs[1].color,
            Hsla::from(theme::parse_hex("#FF0000").unwrap())
        );
        // 非 RTL 时偏移为 0：开头 a 基础色，b..c 红色
        let plain = color_runs("abc", &font, base, Some(&colors), 0);
        assert_eq!(plain.len(), 2);
        assert_eq!(plain[0].len, 1);
        assert_eq!(plain[0].color, base);
        assert_eq!(plain[1].len, 2);
    }

    #[test]
    fn stacked_origin_centres_and_aligns_each_character() {
        let (x, y) = stacked_origin(1, 3, 13.0, 40.0, 100.0, 2.0, None, "top", 10.0);
        assert!((x - 15.0).abs() < 1e-4 && (y - 15.0).abs() < 1e-4);
        let (x, y) = stacked_origin(0, 3, 13.0, 40.0, 100.0, 2.0, Some("left"), "middle", 10.0);
        assert!((x - 2.0).abs() < 1e-4 && (y - 30.5).abs() < 1e-4);
        let (x, y) = stacked_origin(2, 3, 13.0, 40.0, 100.0, 2.0, Some("right"), "bottom", 10.0);
        assert!((x - 28.0).abs() < 1e-4 && (y - 87.0).abs() < 1e-4);
    }

    #[test]
    fn rotated_cell_text_svg_rasterizes_with_system_fonts() {
        let svg = turned_text_svg(
            40.0,
            120.0,
            14.0,
            "#000000".to_owned(),
            1.0,
            &svg_font_family(&["Arial"]),
            "600",
            "normal",
            &[("WWWWWW".to_owned(), 60.0)],
            90,
            None,
            "bottom",
            2.0,
            16.0,
            12.0,
            4.0,
        )
        .expect("turned svg");
        assert!(svg.contains(r#"rotate(-90)"#));
        let renderer = gpui::SvgRenderer::new(std::sync::Arc::new(()));
        let parsed = renderer.parse_svg(svg.as_bytes()).expect("parse");
        let image = renderer
            .render_parsed(
                &parsed,
                gpui::SvgSize::ExactSize(gpui::Size::new(
                    gpui::DevicePixels(40),
                    gpui::DevicePixels(120),
                )),
            )
            .expect("rasterize");
        let bytes = image.as_bytes(0).expect("frame").to_vec();
        let mut min_x = 40usize;
        let mut max_x = 0usize;
        let mut min_y = 120usize;
        let mut max_y = 0usize;
        let mut ink = 0usize;
        for y in 0..120 {
            for x in 0..40 {
                let alpha = bytes[(y * 40 + x) * 4 + 3];
                if alpha > 16 {
                    ink += 1;
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        assert!(ink > 50, "rotated text should rasterize ({ink} ink pixels)");
        assert!(
            max_y - min_y > (max_x - min_x) * 2,
            "90° turned text should run vertically: x {min_x}..{max_x}, y {min_y}..{max_y}"
        );
    }
}
