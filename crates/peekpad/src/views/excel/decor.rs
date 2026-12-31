use gpui::{
    Background, Bounds, PathBuilder, Rgba, Window, fill,
    linear_color_stop, linear_gradient, point, px, rgb, size,
};
use peekpad_core::excel::{CellPattern, DataBarCell};

use super::model::RING_W;
use crate::theme;

// ── 绘制辅助 ────────────────────────────────────────────────────────────────

pub(super) fn fill_rect(window: &mut Window, x: f32, y: f32, w: f32, h: f32, color: impl Into<Background>) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    window.paint_quad(fill(
        Bounds {
            origin: point(px(x), px(y)),
            size: size(px(w), px(h)),
        },
        color,
    ));
}

/// 选区描边：固定 2 屏幕像素宽（不随缩放变化）。上/左压住格子起始边，下/右各向外多出 1 像素，
/// 与 SheetLens 的 `ring()` 画法一致。
pub(super) fn draw_ring(window: &mut Window, x: f32, y: f32, w: f32, h: f32, color: Rgba) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let t = RING_W;
    fill_rect(window, x, y, w + 1.0, t, color);
    fill_rect(window, x, y + h - t + 1.0, w + 1.0, t, color);
    fill_rect(window, x, y, t, h + 1.0, color);
    fill_rect(window, x + w - t + 1.0, y, t, h + 1.0, color);
}

pub(super) fn pattern_tile(kind: &str) -> Option<&'static [&'static str]> {
    match kind {
        "lightGray" => Some(&["#...#...", "..#...#.", "#...#...", "..#...#.", "#...#...", "..#...#.", "#...#...", "..#...#."]),
        "mediumGray" => Some(&["#.#.#.#.", ".#.#.#.#", "#.#.#.#.", ".#.#.#.#", "#.#.#.#.", ".#.#.#.#", "#.#.#.#.", ".#.#.#.#"]),
        "darkGray" => Some(&["###.###.", "#.###.##", "###.###.", "#.###.##", "###.###.", "#.###.##", "###.###.", "#.###.##"]),
        "gray125" => Some(&["#...#...", "........", "..#...#.", "........", "#...#...", "........", "..#...#.", "........"]),
        "gray0625" => Some(&["#.......", "........", "....#...", "........", "#.......", "........", "....#...", "........"]),
        "darkHorizontal" => Some(&["########", "########", "........", "........", "########", "########", "........", "........"]),
        "darkVertical" => Some(&["##..##..", "##..##..", "##..##..", "##..##..", "##..##..", "##..##..", "##..##..", "##..##.."]),
        "darkDown" => Some(&["##..##..", ".##..##.", "..##..##", "#..##..#", "##..##..", ".##..##.", "..##..##", "#..##..#"]),
        "darkUp" => Some(&["..##..##", ".##..##.", "##..##..", "#..##..#", "..##..##", ".##..##.", "##..##..", "#..##..#"]),
        "lightGrid" => Some(&["########", "#...#...", "#...#...", "#...#...", "########", "#...#...", "#...#...", "#...#..."]),
        "lightTrellis" => Some(&["#...#...", ".#.#.#.#", "..#...#.", ".#.#.#.#", "#...#...", ".#.#.#.#", "..#...#.", ".#.#.#.#"]),
        "darkTrellis" => Some(&["########", ".##..##.", "########", "#..##..#", "########", ".##..##.", "########", "#..##..#"]),
        "darkGrid" => Some(&["#..##..#", ".##..##.", ".##..##.", "#..##..#", "#..##..#", ".##..##.", ".##..##.", "#..##..#"]),
        "lightHorizontal" => Some(&["########", "........", "........", "........", "########", "........", "........", "........"]),
        "lightVertical" => Some(&["#...#...", "#...#...", "#...#...", "#...#...", "#...#...", "#...#...", "#...#...", "#...#..."]),
        "lightDown" => Some(&["#...#...", ".#...#..", "..#...#.", "...#...#", "#...#...", ".#...#..", "..#...#.", "...#...#"]),
        "lightUp" => Some(&["...#...#", "..#...#.", ".#...#..", "#...#...", "...#...#", "..#...#.", ".#...#..", "#...#..."]),
        _ => None,
    }
}

/// Excel 单元格图案填充：按 8×8 瓦片逐像素铺，原点钉在 A1 左上角
/// （与 SheetLens canvasPatterns 一致，跨格图案连续对齐）。
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_pattern(
    window: &mut Window,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pattern: &CellPattern,
    origin_x: f32,
    origin_y: f32,
    z: f32,
) {
    let Some(rows) = pattern_tile(&pattern.kind) else {
        return;
    };
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let fg = theme::parse_hex(&pattern.fg).unwrap_or(rgb(0x000000));
    let bg = theme::parse_hex(&pattern.bg).unwrap_or_else(theme::background);
    fill_rect(window, x, y, w, h, bg);
    let tile = 8.0 * z;
    if tile <= 0.0 {
        return;
    }
    let mut ty = ((y - origin_y) / tile).floor() as i64;
    loop {
        let tile_y = origin_y + ty as f32 * tile;
        if tile_y >= y + h {
            break;
        }
        if tile_y + tile > y {
            let mut tx = ((x - origin_x) / tile).floor() as i64;
            loop {
                let tile_x = origin_x + tx as f32 * tile;
                if tile_x >= x + w {
                    break;
                }
                if tile_x + tile > x {
                    for (row_ix, row) in rows.iter().enumerate() {
                        let py0 = tile_y + row_ix as f32 * z;
                        let py1 = py0 + z;
                        let iy0 = py0.max(y);
                        let iy1 = py1.min(y + h);
                        if iy1 <= iy0 {
                            continue;
                        }
                        let bytes = row.as_bytes();
                        let mut col_ix = 0usize;
                        while col_ix < 8 {
                            if bytes[col_ix] != b'#' {
                                col_ix += 1;
                                continue;
                            }
                            let start = col_ix;
                            while col_ix < 8 && bytes[col_ix] == b'#' {
                                col_ix += 1;
                            }
                            let px0 = tile_x + start as f32 * z;
                            let px1 = tile_x + col_ix as f32 * z;
                            let ix0 = px0.max(x);
                            let ix1 = px1.min(x + w);
                            if ix1 > ix0 {
                                fill_rect(window, ix0, iy0, ix1 - ix0, iy1 - iy0, fg);
                            }
                        }
                    }
                }
                tx += 1;
            }
        }
        ty += 1;
    }
}

pub(super) fn paint_data_bar(window: &mut Window, bar: &DataBarCell, x: f32, y: f32, w: f32, h: f32) {
    let color = theme::parse_hex(&bar.color).unwrap_or(rgb(0x638EC6));
    let lighten = |c: Rgba, amount: f32| -> Rgba {
        let mix = |v: f32| v + (1.0 - v) * amount;
        Rgba {
            r: mix(c.r),
            g: mix(c.g),
            b: mix(c.b),
            a: c.a,
        }
    };
    let bx0 = x + (w as f64 * bar.from.min(bar.to)) as f32;
    let bx1 = x + (w as f64 * bar.from.max(bar.to)) as f32;
    let width = bx1 - bx0;
    if width > 0.0 {
        // SheetLens：从规则色渐变到接近白色（83%），负值条方向翻转，深色端贴着轴。
        let light = lighten(color, 0.83);
        let (start, end) = if bar.negative {
            (light, color)
        } else {
            (color, light)
        };
        fill_rect(
            window,
            bx0,
            y,
            width,
            h,
            linear_gradient(
                90.0,
                linear_color_stop(start, 0.0),
                linear_color_stop(end, 1.0),
            ),
        );
    }
    if let Some(axis) = bar.axis {
        let axis_color = bar
            .axis_color
            .as_deref()
            .and_then(theme::parse_hex)
            .unwrap_or(rgb(0x000000));
        let ax = (x + (w as f64 * axis) as f32).round();
        fill_rect(window, ax, y, 1.0, h, axis_color);
    }
}

const ICON_RED: u32 = 0xD65532;
const ICON_RED_EDGE: u32 = 0x9E381C;
const ICON_AMBER: u32 = 0xEAC282;
const ICON_AMBER_EDGE: u32 = 0xA98A4E;
const ICON_GREEN: u32 = 0x67A38F;
const ICON_GREEN_EDGE: u32 = 0x36725E;
const ICON_GREY: u32 = 0xA8A8A8;
const ICON_GREY_EDGE: u32 = 0x6E6E6E;
const ICON_BLUE: u32 = 0x5B9BD5;
const ICON_EMPTY: u32 = 0xD9D9D9;
const ICON_INK: u32 = 0xFFFFFF;

fn cond_colours(level: u8, count: u8, grey: bool) -> (Rgba, Rgba) {
    if grey {
        return (rgb(ICON_GREY), rgb(ICON_GREY_EDGE));
    }
    if level == 0 {
        (rgb(ICON_RED), rgb(ICON_RED_EDGE))
    } else if level >= count.saturating_sub(1) {
        (rgb(ICON_GREEN), rgb(ICON_GREEN_EDGE))
    } else {
        (rgb(ICON_AMBER), rgb(ICON_AMBER_EDGE))
    }
}

fn cond_disc(
    window: &mut Window,
    cx: f32,
    cy: f32,
    radius: f32,
    fill: Option<Rgba>,
    edge: Option<Rgba>,
    edge_width: f32,
) {
    let circle = |pb: &mut PathBuilder| {
        pb.move_to(point(px(cx + radius), px(cy)));
        pb.arc_to(
            point(px(radius), px(radius)),
            px(0.0),
            false,
            true,
            point(px(cx - radius), px(cy)),
        );
        pb.arc_to(
            point(px(radius), px(radius)),
            px(0.0),
            false,
            true,
            point(px(cx + radius), px(cy)),
        );
        pb.close();
    };
    if let Some(color) = fill {
        let mut pb = PathBuilder::fill();
        circle(&mut pb);
        if let Ok(path) = pb.build() {
            window.paint_path(path, color);
        }
    }
    if let Some(color) = edge {
        let mut pb = PathBuilder::stroke(px(edge_width));
        circle(&mut pb);
        if let Ok(path) = pb.build() {
            window.paint_path(path, color);
        }
    }
}

fn cond_polygon(
    window: &mut Window,
    points: &[(f32, f32)],
    fill: Rgba,
    edge: Rgba,
    edge_width: f32,
) {
    if points.is_empty() {
        return;
    }
    let mut fill_pb = PathBuilder::fill();
    fill_pb.move_to(point(px(points[0].0), px(points[0].1)));
    for &(x, y) in &points[1..] {
        fill_pb.line_to(point(px(x), px(y)));
    }
    fill_pb.close();
    if let Ok(path) = fill_pb.build() {
        window.paint_path(path, fill);
    }
    let mut stroke_pb = PathBuilder::stroke(px(edge_width));
    stroke_pb.move_to(point(px(points[0].0), px(points[0].1)));
    for &(x, y) in &points[1..] {
        stroke_pb.line_to(point(px(x), px(y)));
    }
    stroke_pb.close();
    if let Ok(path) = stroke_pb.build() {
        window.paint_path(path, edge);
    }
}

fn cond_line(window: &mut Window, x0: f32, y0: f32, x1: f32, y1: f32, color: Rgba, width: f32) {
    let mut pb = PathBuilder::stroke(px(width.max(0.1)));
    pb.move_to(point(px(x0), px(y0)));
    pb.line_to(point(px(x1), px(y1)));
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

/// 条件格式图标集（SheetLens condIcons.ts）：14px 方框内用矢量绘制，按级别着色。
/// `x`/`y` 为方框左上角（已按缩放变换），`size` 为方框边长。
pub(super) fn paint_cond_icon(
    window: &mut Window,
    x: f32,
    y: f32,
    size: f32,
    family: &str,
    level: u8,
) {
    if size <= 0.0 {
        return;
    }
    let cx = x + size / 2.0;
    let cy = y + size / 2.0;
    let unit = size / 14.0;
    let stroke_w = unit.max(0.3);

    let arrows = family
        .as_bytes()
        .first()
        .filter(|byte| (b'3'..=b'5').contains(byte))
        .filter(|_| family.contains("Arrows"))
        .map(|byte| (byte - b'0') as u8);
    if let Some(count) = arrows {
        let grey = family.ends_with("Gray");
        let level = level.min(count.saturating_sub(1));
        let angle = std::f32::consts::PI * (1.0 - level as f32 / (count as f32 - 1.0).max(1.0));
        let (fill, edge) = cond_colours(level, count, grey);
        let shaft = size * 0.36;
        let head = size * 0.5;
        let half = size * 0.9;
        let raw = [
            (0.0, -half / 2.0),
            (head / 2.0, -half / 2.0 + head * 0.7),
            (shaft / 2.0, -half / 2.0 + head * 0.7),
            (shaft / 2.0, half / 2.0),
            (-shaft / 2.0, half / 2.0),
            (-shaft / 2.0, -half / 2.0 + head * 0.7),
            (-head / 2.0, -half / 2.0 + head * 0.7),
        ];
        let (sin, cos) = angle.sin_cos();
        let points: Vec<(f32, f32)> = raw
            .iter()
            .map(|&(px_, py_)| (cx + px_ * cos - py_ * sin, cy + px_ * sin + py_ * cos))
            .collect();
        cond_polygon(window, &points, fill, edge, stroke_w);
        return;
    }
    if family.starts_with("3TrafficLights") || family.starts_with("4TrafficLights") {
        let count = if family.starts_with('4') { 4 } else { 3 };
        let (fill, edge) = cond_colours(level.min(count - 1), count, false);
        cond_disc(
            window,
            cx,
            cy,
            size * 0.42,
            Some(fill),
            Some(edge),
            stroke_w,
        );
        return;
    }
    if family == "3Flags" {
        let (fill, edge) = cond_colours(level.min(2), 3, false);
        let half = size * 0.42;
        let points = [
            (cx - half, cy - half),
            (cx + half, cy - half * 0.4),
            (cx + half * 0.2, cy),
            (cx + half, cy + half * 0.4),
            (cx - half, cy + half),
        ];
        cond_polygon(window, &points, fill, edge, stroke_w);
        return;
    }
    if family == "3Signs" {
        let (fill, edge) = cond_colours(level.min(2), 3, false);
        cond_disc(
            window,
            cx,
            cy,
            size * 0.42,
            Some(fill),
            Some(edge),
            stroke_w,
        );
        return;
    }
    if family == "3Symbols" || family == "3Symbols2" {
        let (fill, edge) = cond_colours(level.min(2), 3, false);
        cond_disc(
            window,
            cx,
            cy,
            size * 0.42,
            Some(fill),
            Some(edge),
            stroke_w,
        );
        let ink: Rgba = rgb(ICON_INK);
        let r = size * 0.18;
        let glyph_w = 2.0 * unit;
        match level {
            0 => {
                cond_line(window, cx - r, cy - r, cx + r, cy + r, ink, glyph_w);
                cond_line(window, cx + r, cy - r, cx - r, cy + r, ink, glyph_w);
            }
            1 => {
                cond_line(window, cx, cy - r * 1.4, cx, cy + r * 0.2, ink, glyph_w);
                cond_line(window, cx, cy + r * 1.3, cx, cy + r * 1.4, ink, glyph_w);
            }
            _ => {
                cond_line(window, cx - r, cy, cx - r * 0.2, cy + r * 0.8, ink, glyph_w);
                cond_line(window, cx - r * 0.2, cy + r * 0.8, cx + r, cy - r * 0.8, ink, glyph_w);
            }
        }
        return;
    }
    if family == "4Rating" || family == "5Rating" {
        let count: u8 = if family == "4Rating" { 4 } else { 5 };
        let gap = size * 0.12;
        let width = (size * 0.86 - gap * (count as f32 - 1.0)) / count as f32;
        let left = cx - (size * 0.86) / 2.0;
        for index in 0..count {
            let height = size * (0.3 + (0.6 * (index as f32 + 1.0)) / count as f32);
            let color: Rgba = if index <= level {
                rgb(ICON_BLUE)
            } else {
                rgb(ICON_EMPTY)
            };
            fill_rect(
                window,
                left + index as f32 * (width + gap),
                cy + size * 0.43 - height,
                width,
                height,
                color,
            );
        }
        return;
    }
    if family == "5Quarters" {
        let radius = size * 0.43;
        let start = -std::f32::consts::FRAC_PI_2;
        for index in 0..4u8 {
            let a0 = start + index as f32 * std::f32::consts::FRAC_PI_2;
            let a1 = a0 + std::f32::consts::FRAC_PI_2;
            let p0 = (cx + radius * a0.cos(), cy + radius * a0.sin());
            let p1 = (cx + radius * a1.cos(), cy + radius * a1.sin());
            let color: Rgba = if index <= level {
                rgb(ICON_BLUE)
            } else {
                rgb(ICON_EMPTY)
            };
            let mut pb = PathBuilder::fill();
            pb.move_to(point(px(cx), px(cy)));
            pb.line_to(point(px(p0.0), px(p0.1)));
            pb.arc_to(
                point(px(radius), px(radius)),
                px(0.0),
                false,
                true,
                point(px(p1.0), px(p1.1)),
            );
            pb.close();
            if let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
        }
        let mut outline = PathBuilder::stroke(px(stroke_w));
        outline.move_to(point(px(cx + radius), px(cy)));
        outline.arc_to(
            point(px(radius), px(radius)),
            px(0.0),
            false,
            true,
            point(px(cx - radius), px(cy)),
        );
        outline.arc_to(
            point(px(radius), px(radius)),
            px(0.0),
            false,
            true,
            point(px(cx + radius), px(cy)),
        );
        outline.close();
        if let Ok(path) = outline.build() {
            window.paint_path(path, rgb(ICON_BLUE));
        }
        return;
    }
    if family == "4RedToBlack" {
        let t = level.min(3) as f32 / 3.0;
        let mix = |channel: u32| (channel as f32 * (1.0 - t)).round() as u32;
        let fill: Rgba = rgb((mix(0xd6) << 16) | (mix(0x55) << 8) | mix(0x32));
        cond_disc(window, cx, cy, size * 0.42, Some(fill), None, stroke_w);
        return;
    }
    // 未知图标族：与 SheetLens 一致不画（避免把错误符号画到格子里）。
}

pub(super) fn paint_note_mark(window: &mut Window, x: f32, y: f32, w: f32, z: f32) {
    let s = (6.0 * z).clamp(4.0, 12.0);
    let mut pb = PathBuilder::fill();
    pb.move_to(point(px(x + w - s), px(y)));
    pb.line_to(point(px(x + w), px(y)));
    pb.line_to(point(px(x + w), px(y + s)));
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, rgb(0xff0000));
    }
}
