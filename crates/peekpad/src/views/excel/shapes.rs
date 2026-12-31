//! 形状与图片图层（对应 SheetLens ShapeLayer / presetShapes / ShapeLayerGeometry / ShapeText）：
//! 解析 OOXML 预置/自定义几何并画进 GPUI 画布，支持纯色/线性与径向渐变/8×8 图案填充、
//! 描边/虚线、箭头、文本（含旋转）、内嵌图片与拖动偏移；渐变与图案用 SVG 光栅化贴图。

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::OnceLock;

use gpui::{
    App, Background, Bounds, ContentMask, Corners, Font, FontStyle, FontWeight, Hsla, Image,
    ImageFormat, PathBuilder, Point, Pixels, SharedString, TextAlign, TextRun, Window, point, px,
    size,
};
use peekpad_core::excel::{
    Anchor, Arrow, CustomGeometry, Fill, MediaImage, PatternFill, Run, Shape, Stop, Stroke, Text,
    TextSpacing,
};
use serde::Deserialize;
use serde_json::Value;

use super::model::SheetMetrics;
use super::shape_patterns::shape_pattern_tile;
use super::style::font_with;
use super::emf_raster;
use super::picture_raster;
use super::svg_raster::{
    css_color, paint_svg_image, paint_svg_image_keyed, svg_font_family, svg_num, xml_escape,
};
use super::text::{RTL_MARK, breakable_chunks};
use super::mapped_family;
use crate::theme;

const ANGLE: f64 = std::f64::consts::TAU / 21600000.0;
const PT_TO_PX: f32 = 4.0 / 3.0;
/// 椭圆形状的文本内缩比例（SheetLens `ELLIPSE_TEXT_INSET`）。
const ELLIPSE_TEXT_INSET: f32 = (1.0 - std::f32::consts::FRAC_1_SQRT_2) / 2.0;

#[derive(Clone, Debug)]
pub enum ShapeCmd {
    Move(f32, f32),
    Line(f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Quad(f32, f32, f32, f32),
    Arc {
        rx: f32,
        ry: f32,
        large: bool,
        sweep: bool,
        x: f32,
        y: f32,
    },
    Close,
}

/// `<a:path fill="...">`: how this path shades the shape fill.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PathFillMode {
    #[default]
    Norm,
    None,
    Lighten,
    LightenLess,
    Darken,
    DarkenLess,
}

impl PathFillMode {
    fn from_attr(value: Option<&str>) -> Self {
        match value {
            None | Some("norm") => Self::Norm,
            Some("none") => Self::None,
            Some("lighten") => Self::Lighten,
            Some("lightenLess") => Self::LightenLess,
            Some("darken") => Self::Darken,
            Some("darkenLess") => Self::DarkenLess,
            _ => Self::Norm,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ShapePath {
    pub cmds: Vec<ShapeCmd>,
    pub filled: bool,
    pub stroked: bool,
    pub fill_mode: PathFillMode,
}

fn shade_hex(hex: &str, white: f32, dark: f32) -> String {
    let channel = |range: std::ops::Range<usize>| {
        u8::from_str_radix(hex.get(range).unwrap_or(""), 16).unwrap_or(0) as f32
    };
    let value = |c: f32| (c * dark + 255.0 * white).round().clamp(0.0, 255.0) as u8;
    format!(
        "#{:02X}{:02X}{:02X}",
        value(channel(1..3)),
        value(channel(3..5)),
        value(channel(5..7))
    )
}

/// Applies a path's fill mode (`lightenLess` etc.) to the shape's fill,
/// including every gradient stop (Excel's smiley eyes are a darkened face gradient).
fn shade_fill(fill: &Fill, mode: PathFillMode) -> Fill {
    let (white, dark) = match mode {
        PathFillMode::Lighten => (0.4, 0.6),
        PathFillMode::LightenLess => (0.2, 0.8),
        PathFillMode::Darken => (0.0, 0.6),
        PathFillMode::DarkenLess => (0.0, 0.8),
        PathFillMode::Norm | PathFillMode::None => return fill.clone(),
    };
    Fill {
        color: shade_hex(&fill.color, white, dark),
        alpha: fill.alpha,
        stops: fill
            .stops
            .iter()
            .map(|stop| Stop {
                pos: stop.pos,
                color: shade_hex(&stop.color, white, dark),
                alpha: stop.alpha,
            })
            .collect(),
        angle: fill.angle,
        pattern: fill.pattern.as_ref().map(|pattern| PatternFill {
            kind: pattern.kind.clone(),
            fg: pattern.fg.as_deref().map(|c| shade_hex(c, white, dark)),
            bg: pattern.bg.as_deref().map(|c| shade_hex(c, white, dark)),
        }),
        radial: fill.radial.clone(),
    }
}

#[derive(Deserialize)]
struct PresetDef {
    av: Vec<(String, String)>,
    gd: Vec<(String, String)>,
    p: Vec<PathDef>,
}

#[derive(Deserialize)]
struct PathDef {
    #[serde(default)]
    w: Option<f64>,
    #[serde(default)]
    h: Option<f64>,
    #[serde(default)]
    f: Option<String>,
    #[serde(default)]
    s: Option<String>,
    c: Vec<Vec<Value>>,
}

fn presets() -> &'static HashMap<String, PresetDef> {
    static PRESETS: OnceLock<HashMap<String, PresetDef>> = OnceLock::new();
    PRESETS.get_or_init(|| {
        serde_json::from_str(include_str!("preset-shapes.json")).unwrap_or_default()
    })
}

fn value_token(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

fn base_guides(w: f64, h: f64) -> HashMap<String, f64> {
    let mut vars = HashMap::new();
    let ss = w.min(h);
    let mut set = |name: &str, value: f64| {
        vars.insert(name.to_owned(), value);
    };
    set("w", w);
    set("h", h);
    set("l", 0.0);
    set("t", 0.0);
    set("r", w);
    set("b", h);
    set("hc", w / 2.0);
    set("vc", h / 2.0);
    set("ss", ss);
    set("ls", w.max(h));
    set("wd2", w / 2.0);
    set("wd3", w / 3.0);
    set("wd4", w / 4.0);
    set("wd5", w / 5.0);
    set("wd6", w / 6.0);
    set("wd8", w / 8.0);
    set("wd10", w / 10.0);
    set("wd32", w / 32.0);
    set("hd2", h / 2.0);
    set("hd3", h / 3.0);
    set("hd4", h / 4.0);
    set("hd5", h / 5.0);
    set("hd6", h / 6.0);
    set("hd8", h / 8.0);
    set("hd10", h / 10.0);
    set("hd32", h / 32.0);
    set("ssd2", ss / 2.0);
    set("ssd4", ss / 4.0);
    set("ssd6", ss / 6.0);
    set("ssd8", ss / 8.0);
    set("ssd16", ss / 16.0);
    set("ssd32", ss / 32.0);
    set("cd2", 10800000.0);
    set("cd4", 5400000.0);
    set("cd8", 2700000.0);
    set("3cd4", 16200000.0);
    set("3cd8", 8100000.0);
    set("5cd8", 13500000.0);
    set("7cd8", 18900000.0);
    vars
}

fn evaluate(
    tokens: &[String],
    at: usize,
    vars: &HashMap<String, f64>,
) -> (f64, usize) {
    let Some(operator) = tokens.get(at).map(String::as_str) else {
        return (0.0, at + 1);
    };
    let operand = |index: usize| evaluate(tokens, index, vars);
    match operator {
        "val" => {
            let token = tokens.get(at + 1).map(String::as_str).unwrap_or("");
            let value = vars
                .get(token)
                .copied()
                .or_else(|| token.parse::<f64>().ok())
                .unwrap_or(0.0);
            (value, at + 2)
        }
        "*/" => {
            let (a, i) = operand(at + 1);
            let (b, j) = operand(i);
            let (c, k) = operand(j);
            (if c == 0.0 { 0.0 } else { (a * b) / c }, k)
        }
        "+/" => {
            let (a, i) = operand(at + 1);
            let (b, j) = operand(i);
            let (c, k) = operand(j);
            (if c == 0.0 { 0.0 } else { (a + b) / c }, k)
        }
        "+-" => {
            let (a, i) = operand(at + 1);
            let (b, j) = operand(i);
            let (c, k) = operand(j);
            (a + b - c, k)
        }
        "?:" => {
            let (a, i) = operand(at + 1);
            let (b, j) = operand(i);
            let (c, k) = operand(j);
            (if a > 0.0 { b } else { c }, k)
        }
        "pin" => {
            let (low, i) = operand(at + 1);
            let (value, j) = operand(i);
            let (high, k) = operand(j);
            (value.clamp(low.min(high), low.max(high)), k)
        }
        "mod" => {
            let (a, i) = operand(at + 1);
            let (b, j) = operand(i);
            let (c, k) = operand(j);
            ((a * a + b * b + c * c).sqrt(), k)
        }
        "abs" => {
            let (a, i) = operand(at + 1);
            (a.abs(), i)
        }
        "sqrt" => {
            let (a, i) = operand(at + 1);
            (a.max(0.0).sqrt(), i)
        }
        "min" => {
            let (a, i) = operand(at + 1);
            let (b, j) = operand(i);
            (a.min(b), j)
        }
        "max" => {
            let (a, i) = operand(at + 1);
            let (b, j) = operand(i);
            (a.max(b), j)
        }
        "sin" | "cos" | "tan" => {
            let (scale, i) = operand(at + 1);
            let (angle, j) = operand(i);
            let turn = angle * ANGLE;
            let trig = match operator {
                "sin" => turn.sin(),
                "cos" => turn.cos(),
                _ => turn.tan(),
            };
            (scale * trig, j)
        }
        "at2" => {
            let (a, i) = operand(at + 1);
            let (b, j) = operand(i);
            (b.atan2(a) / ANGLE, j)
        }
        "cat2" | "sat2" => {
            let (scale, i) = operand(at + 1);
            let (a, j) = operand(i);
            let (b, k) = operand(j);
            let turn = b.atan2(a);
            let trig = if operator == "cat2" {
                turn.cos()
            } else {
                turn.sin()
            };
            (scale * trig, k)
        }
        other => {
            let value = vars
                .get(other)
                .copied()
                .or_else(|| other.parse::<f64>().ok())
                .unwrap_or(0.0);
            (value, at + 1)
        }
    }
}

fn formula(text: &str, vars: &HashMap<String, f64>) -> f64 {
    let tokens: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
    evaluate(&tokens, 0, vars).0
}

fn point_at(
    tokens: &[String],
    at: usize,
    vars: &HashMap<String, f64>,
    sx: f64,
    sy: f64,
) -> (f32, f32, usize) {
    let (x, next) = evaluate(tokens, at, vars);
    let (y, after) = evaluate(tokens, next, vars);
    ((x * sx) as f32, (y * sy) as f32, after)
}

/// 把 DrawingML 椭圆弧命令转成 `ShapeCmd::Arc`。整圆（sweep = 360°）拆成两段
/// 180° 弧：起点终点相同的一段 SVG/PathBuilder 弧会退化成不画任何东西。
fn push_arc_commands(
    cmds: &mut Vec<ShapeCmd>,
    cur: &mut (f32, f32),
    rx: f64,
    ry: f64,
    start: f64,
    sweep: f64,
) {
    let cx = cur.0 as f64 - rx * start.cos();
    let cy = cur.1 as f64 - ry * start.sin();
    let full = sweep.abs() >= std::f64::consts::TAU - 1e-6;
    let segments = if full { 2 } else { 1 };
    let part = if full { sweep / 2.0 } else { sweep };
    let mut angle = start;
    for _ in 0..segments {
        let end_x = (cx + rx * (angle + part).cos()) as f32;
        let end_y = (cy + ry * (angle + part).sin()) as f32;
        cmds.push(ShapeCmd::Arc {
            rx: rx.abs() as f32,
            ry: ry.abs() as f32,
            large: part.abs() > std::f64::consts::PI,
            sweep: part >= 0.0,
            x: end_x,
            y: end_y,
        });
        *cur = (end_x, end_y);
        angle += part;
    }
}

pub fn resolve_preset(name: &str, w: f32, h: f32, adjust: &[f64]) -> Option<Vec<ShapePath>> {
    let preset = presets().get(name)?;
    let w64 = w as f64;
    let h64 = h as f64;
    let mut vars = base_guides(w64, h64);
    for (index, (key, default_formula)) in preset.av.iter().enumerate() {
        let value = adjust
            .get(index)
            .copied()
            .unwrap_or_else(|| formula(default_formula, &vars));
        vars.insert(key.clone(), value);
    }
    for (key, expression) in &preset.gd {
        let value = formula(expression, &vars);
        vars.insert(key.clone(), value);
    }
    let mut out = Vec::new();
    for path in &preset.p {
        let pw = path.w.filter(|v| *v > 0.0).unwrap_or(w64);
        let ph = path.h.filter(|v| *v > 0.0).unwrap_or(h64);
        // A connector that is exactly horizontal or vertical has one zero
        // side; dividing 0 by 0 here would turn every coordinate into NaN and
        // the whole line would be dropped by the path builder.
        let sx = if pw > 0.0 { w64 / pw } else { 1.0 };
        let sy = if ph > 0.0 { h64 / ph } else { 1.0 };
        let mut cmds = Vec::new();
        let mut cur = (0.0f32, 0.0f32);
        for command in &path.c {
            let Some(first) = command.first() else {
                continue;
            };
            let kind = value_token(first);
            let tokens: Vec<String> = command[1..].iter().map(value_token).collect();
            match kind.as_str() {
                "m" => {
                    let (x, y, _) = point_at(&tokens, 0, &vars, sx, sy);
                    cur = (x, y);
                    cmds.push(ShapeCmd::Move(x, y));
                }
                "l" => {
                    let (x, y, _) = point_at(&tokens, 0, &vars, sx, sy);
                    cur = (x, y);
                    cmds.push(ShapeCmd::Line(x, y));
                }
                "c" => {
                    let (x1, y1, i) = point_at(&tokens, 0, &vars, sx, sy);
                    let (x2, y2, j) = point_at(&tokens, i, &vars, sx, sy);
                    let (x, y, _) = point_at(&tokens, j, &vars, sx, sy);
                    cur = (x, y);
                    cmds.push(ShapeCmd::Cubic(x1, y1, x2, y2, x, y));
                }
                "q" => {
                    let (x1, y1, i) = point_at(&tokens, 0, &vars, sx, sy);
                    let (x, y, _) = point_at(&tokens, i, &vars, sx, sy);
                    cur = (x, y);
                    cmds.push(ShapeCmd::Quad(x1, y1, x, y));
                }
                "a" => {
                    let rx = formula(tokens.first().map(String::as_str).unwrap_or(""), &vars) * sx;
                    let ry = formula(tokens.get(1).map(String::as_str).unwrap_or(""), &vars) * sy;
                    let start =
                        formula(tokens.get(2).map(String::as_str).unwrap_or(""), &vars) * ANGLE;
                    let sweep =
                        formula(tokens.get(3).map(String::as_str).unwrap_or(""), &vars) * ANGLE;
                    push_arc_commands(&mut cmds, &mut cur, rx, ry, start, sweep);
                }
                _ => cmds.push(ShapeCmd::Close),
            }
        }
        if !cmds.is_empty() {
            let fill_mode = PathFillMode::from_attr(path.f.as_deref());
            out.push(ShapePath {
                cmds,
                filled: fill_mode != PathFillMode::None,
                stroked: path.s.as_deref() != Some("false"),
                fill_mode,
            });
        }
    }
    (!out.is_empty()).then_some(out)
}

pub fn resolve_custom(custom: &CustomGeometry, w: f32, h: f32) -> Option<Vec<ShapePath>> {
    let mut out = Vec::new();
    for path in &custom.paths {
        let pw = if path.w > 0.0 { path.w } else { w as f64 };
        let ph = if path.h > 0.0 { path.h } else { h as f64 };
        let mut vars = base_guides(pw, ph);
        for guide in &custom.guides {
            let value = formula(&guide.formula, &vars);
            vars.insert(guide.name.clone(), value);
        }
        let sx = if pw > 0.0 { w as f64 / pw } else { 1.0 };
        let sy = if ph > 0.0 { h as f64 / ph } else { 1.0 };
        let eval_x = |text: &str| (formula(text, &vars) * sx) as f32;
        let eval_y = |text: &str| (formula(text, &vars) * sy) as f32;
        let mut cmds = Vec::new();
        let mut cur = (0.0f32, 0.0f32);
        for command in &path.commands {
            match command.kind.as_str() {
                "moveTo" => {
                    if let Some(p0) = command.points.first() {
                        let (x, y) = (eval_x(&p0[0]), eval_y(&p0[1]));
                        cur = (x, y);
                        cmds.push(ShapeCmd::Move(x, y));
                    }
                }
                "lnTo" => {
                    if let Some(p0) = command.points.first() {
                        let (x, y) = (eval_x(&p0[0]), eval_y(&p0[1]));
                        cur = (x, y);
                        cmds.push(ShapeCmd::Line(x, y));
                    }
                }
                "cubicBezTo" => {
                    if let (Some(p0), Some(p1), Some(p2)) = (
                        command.points.first(),
                        command.points.get(1),
                        command.points.get(2),
                    ) {
                        let (x, y) = (eval_x(&p2[0]), eval_y(&p2[1]));
                        cur = (x, y);
                        cmds.push(ShapeCmd::Cubic(
                            eval_x(&p0[0]),
                            eval_y(&p0[1]),
                            eval_x(&p1[0]),
                            eval_y(&p1[1]),
                            x,
                            y,
                        ));
                    }
                }
                "quadBezTo" => {
                    if let (Some(p0), Some(p1)) =
                        (command.points.first(), command.points.get(1))
                    {
                        let (x, y) = (eval_x(&p1[0]), eval_y(&p1[1]));
                        cur = (x, y);
                        cmds.push(ShapeCmd::Quad(
                            eval_x(&p0[0]),
                            eval_y(&p0[1]),
                            x,
                            y,
                        ));
                    }
                }
                "arcTo" => {
                    let Some(arc) = &command.arc else { continue };
                    let rx = formula(&arc[0], &vars) * sx;
                    let ry = formula(&arc[1], &vars) * sy;
                    let start = formula(&arc[2], &vars) * ANGLE;
                    let sweep = formula(&arc[3], &vars) * ANGLE;
                    push_arc_commands(&mut cmds, &mut cur, rx, ry, start, sweep);
                }
                "close" => cmds.push(ShapeCmd::Close),
                _ => {}
            }
        }
        if !cmds.is_empty() {
            let fill_mode = PathFillMode::from_attr(path.fill.as_deref());
            out.push(ShapePath {
                cmds,
                filled: fill_mode != PathFillMode::None,
                stroked: path.stroke != Some(false),
                fill_mode,
            });
        }
    }
    (!out.is_empty()).then_some(out)
}

/// 锚点在文档像素坐标系里的外框 (x, y, w, h)：两格锚点由两角单元格决定；
/// 单格/绝对锚点保留文件写的像素尺寸，不再回推列宽。
fn anchor_doc_box(m: &SheetMetrics, anchor: &Anchor) -> (f32, f32, f32, f32) {
    let anchor_x = |col: u32, off: f64| -> f32 {
        let base = m
            .col_offsets
            .get(col as usize)
            .copied()
            .unwrap_or_else(|| m.grid_width() + (col as usize).saturating_sub(m.cols() as usize) as f64 * m.default_col_px);
        (base + if m.hidden_cols.contains(&col) { 0.0 } else { off }) as f32
    };
    let anchor_y = |row: u32, off: f64| -> f32 {
        let base = m
            .row_offsets
            .get(row as usize)
            .copied()
            .unwrap_or_else(|| m.grid_height() + (row as usize).saturating_sub(m.rows() as usize) as f64 * m.default_row_h);
        (base + if m.hidden_rows.contains(&row) { 0.0 } else { off }) as f32
    };
    match anchor {
        Anchor::TwoCell {
            from_col,
            from_x,
            from_row,
            from_y,
            to_col,
            to_x,
            to_row,
            to_y,
        } => {
            let x = anchor_x(*from_col, *from_x);
            let y = anchor_y(*from_row, *from_y);
            (
                x,
                y,
                (anchor_x(*to_col, *to_x) - x).max(0.0),
                (anchor_y(*to_row, *to_y) - y).max(0.0),
            )
        }
        Anchor::OneCell {
            col,
            x,
            row,
            y,
            width,
            height,
        } => (
            anchor_x(*col, *x),
            anchor_y(*row, *y),
            *width as f32,
            *height as f32,
        ),
        Anchor::Absolute {
            x,
            y,
            width,
            height,
        } => (*x as f32, *y as f32, *width as f32, *height as f32),
    }
}

/// 形状在工作表文档像素坐标系里的矩形 (x, y, w, h)。
pub fn shape_doc_box(m: &SheetMetrics, shape: &Shape) -> (f32, f32, f32, f32) {
    let (x, y, w, h) = anchor_doc_box(m, &shape.anchor);
    match &shape.group {
        Some(group) => (
            x + group.fx as f32 * w,
            y + group.fy as f32 * h,
            group.fw as f32 * w,
            group.fh as f32 * h,
        ),
        None => (x, y, w, h),
    }
}

fn color_with_alpha(hex: &str, alpha: f32) -> Hsla {
    let base = theme::parse_hex(hex).unwrap_or(theme::foreground());
    let mut hsla: Hsla = base.into();
    hsla.a = (hsla.a * alpha.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    hsla
}

fn paint_path_cmds(
    window: &mut Window,
    cmds: &[ShapeCmd],
    map: &impl Fn(f32, f32) -> (f32, f32),
    fill_bg: Option<Background>,
    stroke: Option<(Hsla, f32, Option<&str>)>,
) {
    if let Some(bg) = fill_bg {
        let mut pb = PathBuilder::fill();
        for cmd in cmds {
            match cmd {
                ShapeCmd::Move(x, y) => {
                    let (x, y) = map(*x, *y);
                    pb.move_to(point(px(x), px(y)));
                }
                ShapeCmd::Line(x, y) => {
                    let (x, y) = map(*x, *y);
                    pb.line_to(point(px(x), px(y)));
                }
                ShapeCmd::Cubic(x1, y1, x2, y2, x, y) => {
                    let (x1, y1) = map(*x1, *y1);
                    let (x2, y2) = map(*x2, *y2);
                    let (x, y) = map(*x, *y);
                    pb.cubic_bezier_to(
                        point(px(x), px(y)),
                        point(px(x1), px(y1)),
                        point(px(x2), px(y2)),
                    );
                }
                ShapeCmd::Quad(x1, y1, x, y) => {
                    let (x1, y1) = map(*x1, *y1);
                    let (x, y) = map(*x, *y);
                    pb.curve_to(point(px(x), px(y)), point(px(x1), px(y1)));
                }
                ShapeCmd::Arc {
                    rx,
                    ry,
                    large,
                    sweep,
                    x,
                    y,
                } => {
                    let (x, y) = map(*x, *y);
                    pb.arc_to(
                        point(px(*rx), px(*ry)),
                        px(0.0),
                        *large,
                        *sweep,
                        point(px(x), px(y)),
                    );
                }
                ShapeCmd::Close => pb.close(),
            }
        }
        if let Ok(path) = pb.build() {
            window.paint_path(path, bg);
        }
    }
    if let Some((color, width, dash)) = stroke {
        // Excel snaps hairline outlines to whole pixels, so a 0.5pt line is a
        // solid 1px line rather than two half-covered ones.
        let width = width.max(1.0);
        let mut pb = PathBuilder::stroke(px(width));
        if let Some(dash) = dash {
            let parts: Vec<Pixels> = dash
                .split_whitespace()
                .filter_map(|p| p.parse::<f32>().ok())
                .map(|v| px(v * width))
                .collect();
            if !parts.is_empty() {
                pb = pb.dash_array(&parts);
            }
        }
        let snapped = match cmds {
            [ShapeCmd::Move(x1, y1), ShapeCmd::Line(x2, y2)] => {
                let (ax, ay) = map(*x1, *y1);
                let (bx, by) = map(*x2, *y2);
                if (ax - bx).abs() < 0.01 && (ay - by).abs() > 0.01 {
                    let sx = ax.floor() + 0.5;
                    Some(((sx, ay), (sx, by)))
                } else if (ay - by).abs() < 0.01 && (ax - bx).abs() > 0.01 {
                    let sy = ay.floor() + 0.5;
                    Some(((ax, sy), (bx, sy)))
                } else {
                    None
                }
            }
            _ => None,
        };
        for cmd in cmds {
            match cmd {
                ShapeCmd::Move(x, y) => {
                    let (x, y) = snapped.map(|(a, _)| a).unwrap_or_else(|| map(*x, *y));
                    pb.move_to(point(px(x), px(y)));
                }
                ShapeCmd::Line(x, y) => {
                    let (x, y) = snapped.map(|(_, b)| b).unwrap_or_else(|| map(*x, *y));
                    pb.line_to(point(px(x), px(y)));
                }
                ShapeCmd::Cubic(x1, y1, x2, y2, x, y) => {
                    let (x1, y1) = map(*x1, *y1);
                    let (x2, y2) = map(*x2, *y2);
                    let (x, y) = map(*x, *y);
                    pb.cubic_bezier_to(
                        point(px(x), px(y)),
                        point(px(x1), px(y1)),
                        point(px(x2), px(y2)),
                    );
                }
                ShapeCmd::Quad(x1, y1, x, y) => {
                    let (x1, y1) = map(*x1, *y1);
                    let (x, y) = map(*x, *y);
                    pb.curve_to(point(px(x), px(y)), point(px(x1), px(y1)));
                }
                ShapeCmd::Arc {
                    rx,
                    ry,
                    large,
                    sweep,
                    x,
                    y,
                } => {
                    let (x, y) = map(*x, *y);
                    pb.arc_to(
                        point(px(*rx), px(*ry)),
                        px(0.0),
                        *large,
                        *sweep,
                        point(px(x), px(y)),
                    );
                }
                ShapeCmd::Close => pb.close(),
            }
        }
        if let Ok(path) = pb.build() {
            window.paint_path(path, color);
        }
    }
}

fn is_quarter_turn(rot: f64) -> bool {
    (rot.abs() as i64) % 180 == 90
}

/// 把几何框（`gw`×`gh`）里的点映射到锚点框（`w`×`h`）的坐标：先翻转，再处理
/// 四分之一转的平移，最后绕锚点中心旋转（对应 SheetLens `placement`）。
#[allow(clippy::too_many_arguments)]
fn place_point(
    rot: f64,
    flip_h: bool,
    flip_v: bool,
    w: f32,
    h: f32,
    gw: f32,
    gh: f32,
    x: f32,
    y: f32,
) -> (f32, f32) {
    let mut px_ = if flip_h { gw - x } else { x };
    let mut py_ = if flip_v { gh - y } else { y };
    if is_quarter_turn(rot) {
        px_ += (w - gw) / 2.0;
        py_ += (h - gh) / 2.0;
    }
    if rot != 0.0 {
        // 90° 的整数倍取精确 sin/cos，避免浮点误差让旋转后的边框/贴图落在半像素上。
        let degrees = rot.rem_euclid(360.0);
        let (sin, cos) = if degrees.abs() < 1e-9 || (degrees - 360.0).abs() < 1e-9 {
            (0.0, 1.0)
        } else if (degrees - 90.0).abs() < 1e-9 {
            (1.0, 0.0)
        } else if (degrees - 180.0).abs() < 1e-9 {
            (0.0, -1.0)
        } else if (degrees - 270.0).abs() < 1e-9 {
            (-1.0, 0.0)
        } else {
            (rot as f32).to_radians().sin_cos()
        };
        let cx = w / 2.0;
        let cy = h / 2.0;
        let dx = px_ - cx;
        let dy = py_ - cy;
        px_ = cx + dx * cos - dy * sin;
        py_ = cy + dx * sin + dy * cos;
    }
    (px_, py_)
}

/// 几何框（以及可选的文本溢出框）经放置变换后的轴对齐包围盒 `(x, y, w, h)`。
#[allow(clippy::too_many_arguments)]
fn placed_aabb(
    rot: f64,
    flip_h: bool,
    flip_v: bool,
    w: f32,
    h: f32,
    gw: f32,
    gh: f32,
    extra: Option<(f32, f32, f32, f32)>,
) -> (f32, f32, f32, f32) {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut include = |x0: f32, y0: f32, x1: f32, y1: f32| {
        for (px_, py_) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
            let (tx, ty) = place_point(rot, flip_h, flip_v, w, h, gw, gh, px_, py_);
            min_x = min_x.min(tx);
            min_y = min_y.min(ty);
            max_x = max_x.max(tx);
            max_y = max_y.max(ty);
        }
    };
    include(0.0, 0.0, gw, gh);
    if let Some((ex, ey, ew, eh)) = extra {
        include(ex, ey, ex + ew.max(0.0), ey + eh.max(0.0));
    }
    (
        min_x,
        min_y,
        (max_x - min_x).max(0.0),
        (max_y - min_y).max(0.0),
    )
}

/// SVG `transform` 字符串，顺序与 SheetLens 的 `placement` 一致（先翻转、再平移、后旋转）。
fn placement_transform(
    rot: f64,
    flip_h: bool,
    flip_v: bool,
    w: f32,
    h: f32,
    gw: f32,
    gh: f32,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if rot != 0.0 {
        parts.push(format!(
            "rotate({} {} {})",
            svg_num(rot as f32),
            svg_num(w / 2.0),
            svg_num(h / 2.0)
        ));
    }
    if is_quarter_turn(rot) {
        parts.push(format!(
            "translate({} {})",
            svg_num((w - gw) / 2.0),
            svg_num((h - gh) / 2.0)
        ));
    }
    if flip_h || flip_v {
        parts.push(format!(
            "translate({} {}) scale({} {}) translate({} {})",
            svg_num(gw / 2.0),
            svg_num(gh / 2.0),
            if flip_h { -1 } else { 1 },
            if flip_v { -1 } else { 1 },
            svg_num(-gw / 2.0),
            svg_num(-gh / 2.0)
        ));
    }
    parts.join(" ")
}

fn path_data(cmds: &[ShapeCmd]) -> String {
    let mut out = String::new();
    for cmd in cmds {
        match cmd {
            ShapeCmd::Move(x, y) => out.push_str(&format!("M{} {}", svg_num(*x), svg_num(*y))),
            ShapeCmd::Line(x, y) => out.push_str(&format!("L{} {}", svg_num(*x), svg_num(*y))),
            ShapeCmd::Cubic(x1, y1, x2, y2, x, y) => out.push_str(&format!(
                "C{} {} {} {} {} {}",
                svg_num(*x1),
                svg_num(*y1),
                svg_num(*x2),
                svg_num(*y2),
                svg_num(*x),
                svg_num(*y)
            )),
            ShapeCmd::Quad(x1, y1, x, y) => out.push_str(&format!(
                "Q{} {} {} {}",
                svg_num(*x1),
                svg_num(*y1),
                svg_num(*x),
                svg_num(*y)
            )),
            ShapeCmd::Arc {
                rx,
                ry,
                large,
                sweep,
                x,
                y,
            } => out.push_str(&format!(
                "A{} {} 0 {} {} {} {}",
                svg_num(*rx),
                svg_num(*ry),
                *large as u8,
                *sweep as u8,
                svg_num(*x),
                svg_num(*y)
            )),
            ShapeCmd::Close => out.push('Z'),
        }
    }
    out
}

/// `<linearGradient>`/`<radialGradient>`（对应 SheetLens ShapeLayer 的 defs）。
fn gradient_defs(fill: &Fill, w: f32, h: f32, id: &str) -> String {
    let stops: String = fill
        .stops
        .iter()
        .map(|stop| {
            format!(
                r#"<stop offset="{}" stop-color="{}" stop-opacity="{}"/>"#,
                svg_num(stop.pos as f32),
                xml_escape(&stop.color, true),
                svg_num(stop.alpha as f32)
            )
        })
        .collect();
    match &fill.radial {
        None => {
            let radians = (fill.angle as f32).to_radians();
            let dx = radians.cos() / 2.0;
            let dy = radians.sin() / 2.0;
            format!(
                r#"<linearGradient id="{id}" x1="{}" y1="{}" x2="{}" y2="{}">{stops}</linearGradient>"#,
                svg_num(0.5 - dx),
                svg_num(0.5 - dy),
                svg_num(0.5 + dx),
                svg_num(0.5 + dy)
            )
        }
        Some(radial) => {
            let [left, top, right, bottom] = radial.focus;
            let cx = left + (1.0 - left - right) / 2.0;
            let cy = top + (1.0 - top - bottom) / 2.0;
            if radial.kind == "circle" {
                let radius = ((w / 2.0).powi(2) + (h / 2.0).powi(2))
                    .sqrt()
                    .max(1.0);
                format!(
                    r#"<radialGradient id="{id}" gradientUnits="userSpaceOnUse" cx="{}" cy="{}" r="{}">{stops}</radialGradient>"#,
                    svg_num(w * cx as f32),
                    svg_num(h * cy as f32),
                    svg_num(radius)
                )
            } else {
                format!(
                    r#"<radialGradient id="{id}" cx="{}" cy="{}" r="0.5">{stops}</radialGradient>"#,
                    svg_num(cx as f32),
                    svg_num(cy as f32)
                )
            }
        }
    }
}

/// 8×8 的 `<pattern>`：锚在形状左上角，恒为 8 个屏幕像素（已按缩放后的坐标生成）。
fn pattern_defs(pattern: &PatternFill, tile: &[&str; 8], id: &str) -> String {
    let fg = pattern.fg.as_deref().unwrap_or("#000000");
    let bg = pattern.bg.as_deref().unwrap_or("#FFFFFF");
    let mut out = format!(
        r#"<pattern id="{id}" width="8" height="8" patternUnits="userSpaceOnUse"><rect width="8" height="8" fill="{}"/>"#,
        xml_escape(bg, true)
    );
    for (y, row) in tile.iter().enumerate() {
        for (x, ch) in row.bytes().enumerate() {
            if ch == b'#' {
                out.push_str(&format!(
                    r#"<rect x="{x}" y="{y}" width="1" height="1" fill="{}"/>"#,
                    xml_escape(fg, true)
                ));
            }
        }
    }
    out.push_str("</pattern>");
    out
}

/// 渐变（含径向）与图案填充走 SVG 光栅化；纯色填充仍直接画路径。
/// 把图片嵌进带形状放置变换与裁剪的 SVG（对应 SheetLens ShapeLayer 的图片分支）。
fn picture_svg(
    shape: &Shape,
    w: f32,
    h: f32,
    gw: f32,
    gh: f32,
    data_uri: &str,
) -> Option<String> {
    let (min_x, min_y, aabb_w, aabb_h) =
        placed_aabb(shape.rot, shape.flip_h, shape.flip_v, w, h, gw, gh, None);
    if aabb_w <= 0.0 || aabb_h <= 0.0 {
        return None;
    }
    let [crop_l, crop_t, crop_r, crop_b] = shape.crop.unwrap_or([0.0; 4]);
    let keep_x = 1.0 - crop_l - crop_r;
    let keep_y = 1.0 - crop_t - crop_b;
    let iw = if keep_x > 0.001 { gw / keep_x as f32 } else { gw };
    let ih = if keep_y > 0.001 { gh / keep_y as f32 } else { gh };
    let ix = if keep_x > 0.001 {
        -crop_l as f32 * iw
    } else {
        0.0
    };
    let iy = if keep_y > 0.001 {
        -crop_t as f32 * ih
    } else {
        0.0
    };
    let placement = placement_transform(shape.rot, shape.flip_h, shape.flip_v, w, h, gw, gh);
    let clip = shape.crop.is_some();
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">"#,
        svg_num(aabb_w),
        svg_num(aabb_h),
        svg_num(aabb_w),
        svg_num(aabb_h)
    );
    if clip {
        svg.push_str(&format!(
            r#"<defs><clipPath id="picClip"><rect width="{}" height="{}"/></clipPath></defs>"#,
            svg_num(gw),
            svg_num(gh)
        ));
    }
    svg.push_str(&format!(
        r#"<g transform="translate({} {})">"#,
        svg_num(-min_x),
        svg_num(-min_y)
    ));
    if placement.is_empty() {
        svg.push_str("<g>");
    } else {
        svg.push_str(&format!(r#"<g transform="{placement}">"#));
    }
    if clip {
        svg.push_str(r#"<g clip-path="url(#picClip)">"#);
    }
    svg.push_str(&format!(
        r#"<image href="{}" x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="none"/>"#,
        data_uri,
        svg_num(ix),
        svg_num(iy),
        svg_num(iw),
        svg_num(ih)
    ));
    if clip {
        svg.push_str("</g>");
    }
    svg.push_str("</g></g></svg>");
    Some(svg)
}

fn picture_cache_salt(
    shape: &Shape,
    image: &MediaImage,
    w: f32,
    h: f32,
    gw: f32,
    gh: f32,
    target_px: Option<(u32, u32)>,
) -> u64 {
    let mut hasher = DefaultHasher::new();
    image.id.hash(&mut hasher);
    target_px.hash(&mut hasher);
    shape.rot.to_bits().hash(&mut hasher);
    shape.flip_h.hash(&mut hasher);
    shape.flip_v.hash(&mut hasher);
    shape.crop.map(|crop| crop.map(f64::to_bits)).hash(&mut hasher);
    for value in [w, h, gw, gh] {
        value.to_bits().hash(&mut hasher);
    }
    hasher.finish()
}

fn fill_uses_svg(fill: &Fill) -> bool {
    !fill.stops.is_empty()
        || fill
            .pattern
            .as_ref()
            .is_some_and(|pattern| shape_pattern_tile(&pattern.kind).is_some())
}

fn fill_svg(
    shape: &Shape,
    fill: &Fill,
    paths: &[ShapePath],
    w: f32,
    h: f32,
    gw: f32,
    gh: f32,
) -> Option<String> {
    if !fill_uses_svg(fill) {
        return None;
    }
    let filled: Vec<&ShapePath> = paths.iter().filter(|path| path.filled).collect();
    if filled.is_empty() {
        return None;
    }
    let (min_x, min_y, box_w, box_h) =
        placed_aabb(shape.rot, shape.flip_h, shape.flip_v, w, h, gw, gh, None);
    if box_w <= 0.0 || box_h <= 0.0 {
        return None;
    }
    let mut defs = String::new();
    let mut paints: Vec<(PathFillMode, String, f32)> = Vec::new();
    for path in &filled {
        if paints.iter().any(|(mode, _, _)| *mode == path.fill_mode) {
            continue;
        }
        let shaded = shade_fill(fill, path.fill_mode);
        let id = format!("fill{}", paints.len());
        if !shaded.stops.is_empty() {
            defs.push_str(&gradient_defs(&shaded, w, h, &id));
        } else if let Some(pattern) = &shaded.pattern {
            let tile = shape_pattern_tile(&pattern.kind)?;
            defs.push_str(&pattern_defs(pattern, tile, &id));
        } else {
            continue;
        }
        paints.push((
            path.fill_mode,
            format!("url(#{id})"),
            shaded.alpha.clamp(0.0, 1.0) as f32,
        ));
    }
    if paints.is_empty() {
        return None;
    }
    let placement = placement_transform(shape.rot, shape.flip_h, shape.flip_v, w, h, gw, gh);
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">"#,
        svg_num(box_w),
        svg_num(box_h),
        svg_num(box_w),
        svg_num(box_h)
    );
    svg.push_str("<defs>");
    svg.push_str(&defs);
    svg.push_str("</defs>");
    svg.push_str(&format!(
        r#"<g transform="translate({} {})">"#,
        svg_num(-min_x),
        svg_num(-min_y)
    ));
    if placement.is_empty() {
        svg.push_str("<g>");
    } else {
        svg.push_str(&format!(r#"<g transform="{placement}">"#));
    }
    let mut painted = false;
    for path in filled {
        let data = path_data(&path.cmds);
        let Some((_, paint, opacity)) = paints.iter().find(|(mode, _, _)| *mode == path.fill_mode)
        else {
            continue;
        };
        if data.is_empty() {
            continue;
        }
        painted = true;
        svg.push_str(&format!(
            r#"<path d="{}" fill="{}" fill-opacity="{}"/>"#,
            data,
            paint,
            svg_num(*opacity)
        ));
    }
    svg.push_str("</g></g></svg>");
    painted.then_some(svg)
}

/// 外链图片缺失时的占位 SVG：图片几何框内的虚线框 + 居中的“链接图片不可用”文字，
/// 随形状的旋转/翻转/四分之一转一起变换（SheetLens 没有外链图片，这是 peekpad 外链能力的提示）。
fn missing_picture_svg(shape: &Shape, w: f32, h: f32, gw: f32, gh: f32) -> Option<String> {
    let (min_x, min_y, box_w, box_h) =
        placed_aabb(shape.rot, shape.flip_h, shape.flip_v, w, h, gw, gh, None);
    if box_w <= 0.0 || box_h <= 0.0 {
        return None;
    }
    let placement = placement_transform(shape.rot, shape.flip_h, shape.flip_v, w, h, gw, gh);
    let (stroke_hex, _) = css_color(theme::muted_foreground().into());
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">"#,
        svg_num(box_w),
        svg_num(box_h),
        svg_num(box_w),
        svg_num(box_h)
    );
    svg.push_str(&format!(
        r#"<g transform="translate({} {})">"#,
        svg_num(-min_x),
        svg_num(-min_y)
    ));
    if placement.is_empty() {
        svg.push_str("<g>");
    } else {
        svg.push_str(&format!(r#"<g transform="{placement}">"#));
    }
    let inset = 1.0f32.min(gw / 4.0).min(gh / 4.0).max(0.0);
    let rw = (gw - inset * 2.0).max(0.0);
    let rh = (gh - inset * 2.0).max(0.0);
    svg.push_str(&format!(
        r#"<rect x="{}" y="{}" width="{}" height="{}" fill="none" stroke="{}" stroke-width="1" stroke-dasharray="4 3"/>"#,
        svg_num(inset),
        svg_num(inset),
        svg_num(rw),
        svg_num(rh),
        stroke_hex
    ));
    if gw >= 28.0 && gh >= 16.0 {
        let label = crate::i18n::t("image.linkedMissing");
        let size = (11.0f32)
            .min((gw * 0.12).max(8.0))
            .min((gh * 0.5).max(8.0));
        let face = mapped_family(None).to_string();
        let family = svg_font_family(&[face.as_str()]);
        let baseline = gh / 2.0 + size * 0.35;
        svg.push_str(&format!(
            r#"<text x="{}" y="{}" font-family="{}" font-size="{}" fill="{}" text-anchor="middle">{}</text>"#,
            svg_num(gw / 2.0),
            svg_num(baseline),
            xml_escape(&family, true),
            svg_num(size),
            stroke_hex,
            xml_escape(&label, false)
        ));
    }
    svg.push_str("</g></g></svg>");
    Some(svg)
}

fn fill_background(fill: &Fill) -> Background {
    color_with_alpha(&fill.color, fill.alpha as f32).into()
}

fn stroke_dash(dash: Option<&str>) -> Option<&'static str> {
    let dash = dash?;
    Some(match dash {
        "dash" => "4 3",
        "dashDot" => "4 3 1 3",
        "lgDash" => "8 3",
        "lgDashDot" => "8 3 1 3",
        "lgDashDotDot" => "8 3 1 3 1 3",
        "sysDash" => "3 1",
        "sysDot" => "1 1",
        "sysDashDot" => "3 1 1 1",
        "sysDashDotDot" => "3 1 1 1 1 1",
        _ => return None,
    })
}

fn image_format(mime: &str) -> Option<ImageFormat> {
    Some(match mime {
        "image/png" => ImageFormat::Png,
        "image/jpeg" => ImageFormat::Jpeg,
        "image/gif" => ImageFormat::Gif,
        "image/bmp" => ImageFormat::Bmp,
        "image/tiff" => ImageFormat::Tiff,
        "image/webp" => ImageFormat::Webp,
        "image/svg+xml" => ImageFormat::Svg,
        _ => return None,
    })
}

struct ShapeTextPiece {
    text: String,
    gpui_family: SharedString,
    svg_family: String,
    bold: bool,
    italic: bool,
}

struct ShapeTextLine {
    pieces: Vec<ShapeTextPiece>,
    text: String,
    width: f32,
    ascent: f32,
    line_h: f32,
    /// `spcBef` / `spcAft` before/after this line's paragraph.
    before: f32,
    after: f32,
    align: String,
    shaped: Option<gpui::ShapedLine>,
}

/// 竖排（wordArtVertRtl / wordArtVert / eaVert）里的一个字符。
struct ShapeTextGlyph {
    piece: ShapeTextPiece,
    text: String,
    width: f32,
    ascent: f32,
    line_h: f32,
    shaped: Option<gpui::ShapedLine>,
}

/// 竖排时自成一列（从上往下排）的字符序列。
struct ShapeTextColumn {
    glyphs: Vec<ShapeTextGlyph>,
    width: f32,
    height: f32,
    before: f32,
    after: f32,
}

/// DrawingML paragraph spacing in layout pixels: `spcPts` converted from points,
/// otherwise `spcPct` of `natural` (the font's single line height).
fn spacing_value(spacing: &TextSpacing, natural: f32, z: f32) -> Option<f32> {
    if let Some(pts) = spacing.pts {
        Some(pts as f32 * PT_TO_PX * z)
    } else {
        spacing.pct.map(|pct| natural * pct as f32)
    }
}

/// Excel lays horizontal text out at roughly 1.3em per line, and taller when
/// the font's own line box already exceeds that.
fn single_line_height(natural: f32, size_px: f32) -> f32 {
    (size_px * 1.3).max(natural * 1.137)
}

/// 竖排方向：`Some(true)` 列从右往左排（wordArtVertRtl / eaVert），
/// `Some(false)` 列从左往右排（wordArtVert）；`None` 按横排处理。
fn stacked_vertical_rtl(vert: &str) -> Option<bool> {
    match vert {
        "wordArtVertRtl" | "eaVert" => Some(true),
        "wordArtVert" | "mongolianVert" => Some(false),
        _ => None,
    }
}

fn push_vertical_column(columns: &mut Vec<ShapeTextColumn>, glyphs: Vec<ShapeTextGlyph>, width: f32) {
    let height: f32 = glyphs.iter().map(|glyph| glyph.line_h).sum();
    columns.push(ShapeTextColumn {
        width,
        height,
        before: 0.0,
        after: 0.0,
        glyphs,
    });
}

/// 竖排文字：每个字符正立，逐字向下排列；`wrap` 时超过内高换到下一列。
fn layout_shape_columns(
    window: &Window,
    text: &Text,
    size_px: f32,
    color: Hsla,
    capacity: f32,
    z: f32,
) -> Vec<ShapeTextColumn> {
    let base_font = base_font_for_text(text);
    let base_shaped = window.text_system().shape_line(
        " ".into(),
        px(size_px),
        &[TextRun {
            len: 1,
            font: base_font,
            color,
            ..Default::default()
        }],
        None,
    );
    let base_ascent = base_shaped.ascent.as_f32().max(0.0);
    let base_descent = base_shaped.descent.as_f32().max(0.0);
    let base_h = if base_ascent + base_descent > 0.5 {
        base_ascent + base_descent
    } else {
        size_px * 1.2
    };
    // Vertical lines become columns; Excel spaces them at 1.3em regardless of
    // the font's own (sometimes fallback-inflated) line box.
    let single_h = size_px * 1.3;
    let mut columns: Vec<ShapeTextColumn> = Vec::new();
    for (para_index, para) in text.paras.iter().enumerate() {
        let spacing = text.line_spacing.get(para_index);
        let column_w = spacing
            .and_then(|value| spacing_value(value, single_h, z))
            .unwrap_or(single_h);
        let before_px = text
            .space_before
            .get(para_index)
            .and_then(|value| spacing_value(value, single_h, z))
            .unwrap_or(0.0);
        let after_px = text
            .space_after
            .get(para_index)
            .and_then(|value| spacing_value(value, single_h, z))
            .unwrap_or(0.0);
        let first_column = columns.len();
        let mut current: Vec<ShapeTextGlyph> = Vec::new();
        let mut current_h = 0.0f32;
        for run in para {
            for ch in run.text.chars() {
                if ch == '\n' {
                    push_vertical_column(&mut columns, std::mem::take(&mut current), column_w);
                    current_h = 0.0;
                    continue;
                }
                let piece = piece_for_run(text, run, ch.to_string());
                let shaped =
                    shape_pieces_line(window, std::slice::from_ref(&piece), size_px, color);
                let (width, ascent, natural_h) = match &shaped {
                    Some(line) => {
                        let width = line.width().as_f32();
                        let ascent = line.ascent.as_f32().max(0.0);
                        let descent = line.descent.as_f32().max(0.0);
                        let line_h = if ascent + descent > 0.5 {
                            ascent + descent
                        } else {
                            base_h
                        };
                        (width, ascent, line_h)
                    }
                    None => (0.0, base_ascent, base_h),
                };
                let line_h = (size_px * 1.18).max(natural_h);
                if text.wrap
                    && capacity > 0.0
                    && !current.is_empty()
                    && current_h + line_h > capacity + 0.5
                {
                    push_vertical_column(&mut columns, std::mem::take(&mut current), column_w);
                    current_h = 0.0;
                }
                current.push(ShapeTextGlyph {
                    piece,
                    text: ch.to_string(),
                    width,
                    ascent,
                    line_h,
                    shaped,
                });
                current_h += line_h;
            }
        }
        push_vertical_column(&mut columns, current, column_w);
        if columns.len() > first_column {
            columns[first_column].before = before_px;
            if let Some(last) = columns.last_mut() {
                last.after = after_px;
            }
        }
    }
    columns
}

#[allow(clippy::too_many_arguments)]
fn vertical_shape_text_svg(
    columns: &[ShapeTextColumn],
    col_xs: &[f32],
    text: &Text,
    size_px: f32,
    color: Hsla,
    start_y: f32,
    aabb_x: f32,
    aabb_y: f32,
    aabb_w: f32,
    aabb_h: f32,
    placement: &str,
) -> Option<String> {
    let (fill_hex, fill_alpha) = css_color(color);
    let base_family = svg_family_for(text, None);
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">"#,
        svg_num(aabb_w),
        svg_num(aabb_h),
        svg_num(aabb_w),
        svg_num(aabb_h)
    );
    svg.push_str(&format!(
        r#"<g transform="translate({} {})">"#,
        svg_num(-aabb_x),
        svg_num(-aabb_y)
    ));
    if placement.is_empty() {
        svg.push_str("<g>");
    } else {
        svg.push_str(&format!(r#"<g transform="{placement}">"#));
    }
    let mut painted = false;
    for (column, col_x) in columns.iter().zip(col_xs.iter()) {
        let mut gy = start_y;
        let center_x = col_x + column.width / 2.0;
        for glyph in &column.glyphs {
            if !glyph.text.is_empty() {
                if !glyph.text.trim().is_empty() {
                    painted = true;
                }
                let baseline = gy + glyph.ascent;
                svg.push_str(&format!(
                    r#"<text x="{}" y="{}" font-family="{}" font-size="{}" fill="{}" fill-opacity="{}" text-anchor="middle" xml:space="preserve">"#,
                    svg_num(center_x),
                    svg_num(baseline),
                    xml_escape(&base_family, true),
                    svg_num(size_px),
                    xml_escape(&fill_hex, true),
                    svg_num(fill_alpha)
                ));
                svg.push_str(&format!(
                    r#"<tspan font-family="{}" font-weight="{}" font-style="{}">{}</tspan>"#,
                    xml_escape(&glyph.piece.svg_family, true),
                    if glyph.piece.bold { "bold" } else { "normal" },
                    if glyph.piece.italic { "italic" } else { "normal" },
                    xml_escape(&glyph.piece.text, false)
                ));
                svg.push_str("</text>");
            }
            gy += glyph.line_h;
        }
    }
    if !painted {
        return None;
    }
    svg.push_str("</g></g></svg>");
    Some(svg)
}

fn run_faces<'a>(text: &'a Text, run: Option<&'a Run>) -> Vec<&'a str> {
    let mut faces: Vec<&'a str> = Vec::new();
    let mut push = |face: Option<&'a str>| {
        if let Some(face) = face.map(str::trim).filter(|face| !face.is_empty()) {
            if !faces
                .iter()
                .any(|known| known.eq_ignore_ascii_case(face))
            {
                faces.push(face);
            }
        }
    };
    if let Some(run) = run {
        push(run.family.as_deref());
        push(run.ea.as_deref());
        push(run.cs.as_deref());
    }
    push(text.family.as_deref());
    push(text.ea.as_deref());
    push(text.cs.as_deref());
    faces
}

fn svg_family_for(text: &Text, run: Option<&Run>) -> String {
    let mut mapped: Vec<String> = run_faces(text, run)
        .iter()
        .map(|face| mapped_family(Some(face)).to_string())
        .collect();
    if mapped.is_empty() {
        mapped.push(mapped_family(None).to_string());
    }
    let refs: Vec<&str> = mapped.iter().map(String::as_str).collect();
    svg_font_family(&refs)
}

fn piece_for_run(text: &Text, run: &Run, piece_text: String) -> ShapeTextPiece {
    let faces = run_faces(text, Some(run));
    let primary = faces.first().copied();
    ShapeTextPiece {
        text: piece_text,
        gpui_family: mapped_family(primary),
        svg_family: svg_family_for(text, Some(run)),
        bold: run.bold,
        italic: run.italic,
    }
}

fn base_font_for_text(text: &Text) -> Font {
    let faces = run_faces(text, None);
    let family = mapped_family(faces.first().copied());
    let any_bold = text.paras.iter().flatten().any(|run| run.bold);
    font_with(
        family,
        if any_bold {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        },
        FontStyle::Normal,
    )
}

fn piece_runs(pieces: &[ShapeTextPiece], color: Hsla) -> Vec<TextRun> {
    pieces
        .iter()
        .filter(|piece| !piece.text.is_empty())
        .map(|piece| TextRun {
            len: piece.text.len(),
            font: font_with(
                piece.gpui_family.clone(),
                if piece.bold {
                    FontWeight::BOLD
                } else {
                    FontWeight::NORMAL
                },
                if piece.italic {
                    FontStyle::Italic
                } else {
                    FontStyle::Normal
                },
            ),
            color,
            ..Default::default()
        })
        .collect()
}

fn shape_pieces_line(
    window: &Window,
    pieces: &[ShapeTextPiece],
    size_px: f32,
    color: Hsla,
) -> Option<gpui::ShapedLine> {
    let text: String = pieces.iter().map(|piece| piece.text.as_str()).collect();
    if text.is_empty() {
        return None;
    }
    let runs = piece_runs(pieces, color);
    Some(
        window
            .text_system()
            .shape_line(text.into(), px(size_px), &runs, None),
    )
}

fn split_pieces(
    full: &str,
    spans: &[(usize, usize, &Run)],
    start: usize,
    end: usize,
    text: &Text,
    rtl: bool,
) -> Vec<ShapeTextPiece> {
    let mut pieces = Vec::new();
    // 段落 `rtl="1"`：该行第一个片段前加零宽 RLM，让 GPUI 排版器与 usvg 按从右到左排。
    let mut marked = !rtl;
    for &(span_start, span_end, run) in spans {
        let from = span_start.max(start);
        let to = span_end.min(end);
        if to <= from {
            continue;
        }
        let mut piece_text = full[from..to].to_owned();
        if !marked {
            piece_text.insert_str(0, RTL_MARK);
            marked = true;
        }
        pieces.push(piece_for_run(text, run, piece_text));
    }
    pieces
}

fn trim_range(full: &str, start: usize, end: usize) -> (usize, usize) {
    if end <= start {
        return (start, start);
    }
    let slice = &full[start..end];
    let trimmed = slice.trim_end();
    (start, end - (slice.len() - trimmed.len()))
}

fn hangs_at_line_end(chunk: &str) -> bool {
    matches!(
        chunk,
        "，" | "。" | "、" | "；" | "：" | "！" | "？" | "）" | "】" | "》" | "」" | "』" | "〉"
            | "…" | "．" | "," | "." | ";" | ":" | "!" | "?" | ")"
    )
}

/// 形状文本按源字节区间折行：不换行时只在显式换行符处断开；换行时在 CJK 之间、
/// 连字符/空白之后断行，整词放不下再拆词（对应 SheetLens `layoutLines`）。
fn wrap_line_ranges(
    full: &str,
    wrap: bool,
    capacity: f32,
    fits: &dyn Fn(usize, usize) -> bool,
) -> Vec<(usize, usize)> {
    if !wrap {
        let mut out = Vec::new();
        let mut start = 0usize;
        for (index, ch) in full.char_indices() {
            if ch == '\n' {
                out.push((start, index));
                start = index + ch.len_utf8();
            }
        }
        out.push((start, full.len()));
        return out;
    }
    if capacity <= 0.0 {
        return vec![(0, 0)];
    }
    let mut out = Vec::new();
    let mut offset = 0usize;
    for segment in full.split('\n') {
        let base = offset;
        offset += segment.len() + 1;
        if segment.is_empty() {
            out.push((base, base));
            continue;
        }
        let mut pos = 0usize;
        let mut line_len = 0usize;
        for chunk in breakable_chunks(segment) {
            let candidate_end = pos + line_len + chunk.len();
            if fits(base + pos, base + candidate_end) {
                line_len += chunk.len();
                continue;
            }
            // Excel lets closing punctuation hang past the right edge instead of
            // starting the next line with it.
            if line_len > 0 && hangs_at_line_end(chunk) {
                line_len += chunk.len();
                out.push(trim_range(full, base + pos, base + pos + line_len));
                pos += line_len;
                line_len = 0;
                continue;
            }
            if line_len > 0 {
                out.push(trim_range(full, base + pos, base + pos + line_len));
                pos += line_len;
            }
            let mut rest = chunk;
            while !rest.is_empty() && !fits(base + pos, base + pos + rest.len()) {
                let boundaries: Vec<usize> = rest
                    .char_indices()
                    .map(|(i, ch)| i + ch.len_utf8())
                    .collect();
                let mut take = boundaries[0];
                for &boundary in &boundaries {
                    if fits(base + pos, base + pos + boundary) {
                        take = boundary;
                    } else {
                        break;
                    }
                }
                out.push(trim_range(full, base + pos, base + pos + take));
                pos += take;
                rest = &rest[take..];
            }
            line_len = rest.len();
        }
        out.push(trim_range(full, base + pos, base + pos + line_len));
    }
    out
}

fn layout_shape_lines(
    window: &Window,
    text: &Text,
    size_px: f32,
    color: Hsla,
    capacity: f32,
    z: f32,
) -> Vec<ShapeTextLine> {
    let base_font = base_font_for_text(text);
    let base_shaped = window.text_system().shape_line(
        " ".into(),
        px(size_px),
        &[TextRun {
            len: 1,
            font: base_font,
            color,
            ..Default::default()
        }],
        None,
    );
    let base_ascent = base_shaped.ascent.as_f32().max(0.0);
    let base_descent = base_shaped.descent.as_f32().max(0.0);
    let base_h = single_line_height(
        if base_ascent + base_descent > 0.5 {
            base_ascent + base_descent
        } else {
            size_px * 1.2
        },
        size_px,
    );
    let mut lines: Vec<ShapeTextLine> = Vec::new();
    for (para_index, para) in text.paras.iter().enumerate() {
        let align = text
            .aligns
            .get(para_index)
            .cloned()
            .unwrap_or_else(|| text.align.clone());
        let rtl = text.rtl.get(para_index).copied().unwrap_or(false);
        let spacing = text.line_spacing.get(para_index);
        let before_px = text
            .space_before
            .get(para_index)
            .and_then(|value| spacing_value(value, base_h, z))
            .unwrap_or(0.0);
        let after_px = text
            .space_after
            .get(para_index)
            .and_then(|value| spacing_value(value, base_h, z))
            .unwrap_or(0.0);
        let first_line = lines.len();
        let mut full = String::new();
        let mut spans: Vec<(usize, usize, &Run)> = Vec::new();
        for run in para {
            let start = full.len();
            full.push_str(&run.text);
            spans.push((start, full.len(), run));
        }
        let fits = |a: usize, b: usize| -> bool {
            if b <= a {
                return true;
            }
            let pieces = split_pieces(&full, &spans, a, b, text, rtl);
            match shape_pieces_line(window, &pieces, size_px, color) {
                Some(line) => line.width().as_f32() <= capacity,
                None => true,
            }
        };
        let ranges = wrap_line_ranges(&full, text.wrap, capacity, &fits);
        for (start, end) in ranges {
            let start = start.min(full.len());
            let end = end.min(full.len());
            let pieces = split_pieces(&full, &spans, start, end, text, rtl);
            let shaped = shape_pieces_line(window, &pieces, size_px, color);
            let line_text = shaped
                .as_ref()
                .map(|line| line.text.to_string())
                .unwrap_or_default();
            let (width, ascent, natural_h) = match &shaped {
                Some(line) => {
                    let width = line.width().as_f32();
                    let ascent = line.ascent.as_f32().max(0.0);
                    let descent = line.descent.as_f32().max(0.0);
                    let line_h = if ascent + descent > 0.5 {
                        ascent + descent
                    } else {
                        base_h
                    };
                    (width, ascent, line_h)
                }
                None => (0.0, base_ascent, base_h),
            };
            let single_h = single_line_height(natural_h, size_px);
            let line_h = spacing
                .and_then(|value| spacing_value(value, single_h, z))
                .unwrap_or(single_h);
            lines.push(ShapeTextLine {
                pieces,
                text: line_text,
                width,
                ascent,
                line_h,
                before: 0.0,
                after: 0.0,
                align: align.clone(),
                shaped,
            });
        }
        if lines.len() > first_line {
            lines[first_line].before = before_px;
            if let Some(last) = lines.last_mut() {
                last.after = after_px;
            }
        }
    }
    lines
}

#[allow(clippy::too_many_arguments)]
fn paint_shape_text(
    window: &mut Window,
    cx: &mut App,
    shape: &Shape,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    gw: f32,
    gh: f32,
    z: f32,
) {
    let Some(text) = &shape.text else {
        return;
    };
    let size_px = (text.size_pt as f32 * PT_TO_PX * z).max(1.0);
    let color: Hsla = theme::parse_hex(&text.color)
        .map(Into::into)
        .unwrap_or_else(|| theme::foreground().into());
    let inset_left = text.insets[0] as f32 * z;
    let inset_top = text.insets[1] as f32 * z;
    let inset_right = text.insets[2] as f32 * z;
    let inset_bottom = text.insets[3] as f32 * z;
    let (edge_x, edge_y) = if shape.kind == "ellipse" {
        (gw * ELLIPSE_TEXT_INSET, gh * ELLIPSE_TEXT_INSET)
    } else {
        (0.0, 0.0)
    };
    let inner_x = edge_x + inset_left;
    let inner_y = edge_y + inset_top;
    let inner_w = (gw - edge_x * 2.0 - inset_left - inset_right).max(0.0);
    let inner_h = (gh - edge_y * 2.0 - inset_top - inset_bottom).max(0.0);
    if let Some(rtl) = stacked_vertical_rtl(&text.vert) {
        let columns = layout_shape_columns(window, text, size_px, color, inner_h, z);
        if columns.is_empty() {
            return;
        }
        let block_h = columns
            .iter()
            .map(|column| column.height)
            .fold(0.0f32, f32::max);
        let start_y = match text.valign.as_str() {
            "middle" => inner_y + (inner_h - block_h) / 2.0,
            "bottom" => inner_y + inner_h - block_h,
            _ => inner_y,
        };
        let mut col_xs = Vec::with_capacity(columns.len());
        if rtl {
            let mut cursor = inner_x + inner_w;
            for column in &columns {
                cursor -= column.before + column.width + column.after;
                col_xs.push(cursor + column.after);
            }
        } else {
            let mut cursor = inner_x;
            for column in &columns {
                cursor += column.before;
                col_xs.push(cursor);
                cursor += column.width + column.after;
            }
        }
        // Excel 的 flipH/flipV 只翻转形状几何，文字本身始终正向绘制；文字只跟随旋转。
        let placed = shape.rot != 0.0;
        if !placed {
            for (column, col_x) in columns.iter().zip(col_xs.iter()) {
                let mut gy = start_y;
                for glyph in &column.glyphs {
                    if let Some(shaped) = &glyph.shaped {
                        let gx = col_x + (column.width - glyph.width).max(0.0) / 2.0;
                        let _ = shaped.paint(
                            point(px(x + gx), px(y + gy)),
                            px(glyph.line_h),
                            TextAlign::Left,
                            None,
                            window,
                            cx,
                        );
                    }
                    gy += glyph.line_h;
                }
            }
            return;
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for (column, col_x) in columns.iter().zip(col_xs.iter()) {
            if column
                .glyphs
                .iter()
                .any(|glyph| !glyph.text.trim().is_empty())
            {
                min_x = min_x.min(*col_x);
                max_x = max_x.max(col_x + column.width);
                min_y = min_y.min(start_y);
                max_y = max_y.max(start_y + column.height);
            }
        }
        if !min_x.is_finite() {
            return;
        }
        let extra = Some((
            min_x - 1.0,
            min_y - 1.0,
            (max_x - min_x) + 2.0,
            (max_y - min_y) + 2.0,
        ));
        let (aabb_x, aabb_y, aabb_w, aabb_h) =
            placed_aabb(shape.rot, false, false, w, h, gw, gh, extra);
        if aabb_w <= 0.0 || aabb_h <= 0.0 {
            return;
        }
        let placement = placement_transform(shape.rot, false, false, w, h, gw, gh);
        let Some(svg) = vertical_shape_text_svg(
            &columns,
            &col_xs,
            text,
            size_px,
            color,
            start_y,
            aabb_x,
            aabb_y,
            aabb_w,
            aabb_h,
            &placement,
        ) else {
            return;
        };
        let bounds = Bounds {
            origin: point(px(x + aabb_x), px(y + aabb_y)),
            size: size(px(aabb_w), px(aabb_h)),
        };
        paint_svg_image(window, cx, &svg, bounds);
        return;
    }
    let lines = layout_shape_lines(window, text, size_px, color, inner_w, z);
    let total_h: f32 = lines
        .iter()
        .map(|line| line.before + line.line_h + line.after)
        .sum();
    let start_y = match text.valign.as_str() {
        "middle" => inner_y + (inner_h - total_h) / 2.0,
        "bottom" => inner_y + inner_h - total_h,
        _ => inner_y,
    };
    let line_left = |line: &ShapeTextLine| -> f32 {
        match line.align.as_str() {
            "center" => inner_x + (inner_w - line.width) / 2.0,
            "right" => inner_x + inner_w - line.width,
            _ => inner_x,
        }
    };
    let placed = shape.rot != 0.0;
    if !placed {
        let mut ty = start_y;
        for line in &lines {
            ty += line.before;
            if let Some(shaped) = &line.shaped {
                let tx = line_left(line);
                let _ = shaped.paint(
                    point(px(x + tx), px(y + ty)),
                    px(line.line_h),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            ty += line.line_h + line.after;
        }
        return;
    }
    if lines.is_empty() {
        return;
    }
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut ty = start_y;
    for line in &lines {
        ty += line.before;
        if !line.text.is_empty() {
            let left = line_left(line);
            min_x = min_x.min(left);
            max_x = max_x.max(left + line.width);
        }
        min_y = min_y.min(ty);
        max_y = max_y.max(ty + line.line_h);
        ty += line.line_h + line.after;
    }
    if !min_x.is_finite() {
        return;
    }
    let extra = Some((
        min_x - 1.0,
        min_y - 1.0,
        (max_x - min_x) + 2.0,
        (max_y - min_y) + 2.0,
    ));
    let (aabb_x, aabb_y, aabb_w, aabb_h) =
        placed_aabb(shape.rot, false, false, w, h, gw, gh, extra);
    if aabb_w <= 0.0 || aabb_h <= 0.0 {
        return;
    }
    let placement = placement_transform(shape.rot, false, false, w, h, gw, gh);
    let Some(svg) = shape_text_svg(
        &lines, text, size_px, color, inner_x, inner_w, start_y, aabb_x, aabb_y, aabb_w,
        aabb_h, &placement,
    ) else {
        return;
    };
    let bounds = Bounds {
        origin: point(px(x + aabb_x), px(y + aabb_y)),
        size: size(px(aabb_w), px(aabb_h)),
    };
    paint_svg_image(window, cx, &svg, bounds);
}

#[allow(clippy::too_many_arguments)]
fn shape_text_svg(
    lines: &[ShapeTextLine],
    text: &Text,
    size_px: f32,
    color: Hsla,
    inner_x: f32,
    inner_w: f32,
    start_y: f32,
    aabb_x: f32,
    aabb_y: f32,
    aabb_w: f32,
    aabb_h: f32,
    placement: &str,
) -> Option<String> {
    let (fill_hex, fill_alpha) = css_color(color);
    let base_family = svg_family_for(text, None);
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">"#,
        svg_num(aabb_w),
        svg_num(aabb_h),
        svg_num(aabb_w),
        svg_num(aabb_h)
    );
    svg.push_str(&format!(
        r#"<g transform="translate({} {})">"#,
        svg_num(-aabb_x),
        svg_num(-aabb_y)
    ));
    if placement.is_empty() {
        svg.push_str("<g>");
    } else {
        svg.push_str(&format!(r#"<g transform="{placement}">"#));
    }
    let mut painted = false;
    let mut ty = start_y;
    for line in lines {
        ty += line.before;
        if line.text.is_empty() {
            ty += line.line_h + line.after;
            continue;
        }
        painted = true;
        let baseline = ty + line.ascent;
        let align = line.align.as_str();
        let (anchor_x, anchor) = match align {
            "center" => (inner_x + inner_w / 2.0, "middle"),
            "right" => (inner_x + inner_w, "end"),
            _ => (inner_x, "start"),
        };
        svg.push_str(&format!(
            r#"<text x="{}" y="{}" font-family="{}" font-size="{}" fill="{}" fill-opacity="{}" text-anchor="{}" xml:space="preserve">"#,
            svg_num(anchor_x),
            svg_num(baseline),
            xml_escape(&base_family, true),
            svg_num(size_px),
            xml_escape(&fill_hex, true),
            svg_num(fill_alpha),
            anchor
        ));
        for piece in &line.pieces {
            if piece.text.is_empty() {
                continue;
            }
            svg.push_str(&format!(
                r#"<tspan font-family="{}" font-weight="{}" font-style="{}">{}</tspan>"#,
                xml_escape(&piece.svg_family, true),
                if piece.bold { "bold" } else { "normal" },
                if piece.italic { "italic" } else { "normal" },
                xml_escape(&piece.text, false)
            ));
        }
        svg.push_str("</text>");
        ty += line.line_h + line.after;
    }
    if !painted {
        return None;
    }
    svg.push_str("</g></g></svg>");
    Some(svg)
}

/// 把一张工作表上的形状画进当前画布窗格（坐标与单元格一致，随滚动/缩放移动）。
pub fn paint_shapes(
    window: &mut Window,
    cx: &mut App,
    m: &SheetMetrics,
    shapes: &[Shape],
    media: &HashMap<String, MediaImage>,
    offsets: &HashMap<usize, (f64, f64)>,
    col_x: &impl Fn(u32) -> f32,
    row_y: &impl Fn(u32) -> f32,
    z: f32,
) {
    let doc = |col: u32, off: f64| -> f32 {
        let base = col_x(col);
        base + if m.hidden_cols.contains(&col) {
            0.0
        } else {
            (off * z as f64) as f32
        }
    };
    let doc_y = |row: u32, off: f64| -> f32 {
        let base = row_y(row);
        base + if m.hidden_rows.contains(&row) {
            0.0
        } else {
            (off * z as f64) as f32
        }
    };
    // 绝对锚点的坐标从工作表原点量起；col_x(0)/row_y(0) 即当前窗格原点减去滚动。
    let origin_x = col_x(0);
    let origin_y = row_y(0);
    let z64 = z as f64;
    for (index, shape) in shapes.iter().enumerate() {
        let (outer_x, outer_y, outer_w, outer_h) = match &shape.anchor {
            Anchor::TwoCell {
                from_col,
                from_x,
                from_row,
                from_y,
                to_col,
                to_x,
                to_row,
                to_y,
            } => {
                let left = doc(*from_col, *from_x);
                let top = doc_y(*from_row, *from_y);
                (
                    left,
                    top,
                    (doc(*to_col, *to_x) - left).max(0.0),
                    (doc_y(*to_row, *to_y) - top).max(0.0),
                )
            }
            Anchor::OneCell {
                col,
                x,
                row,
                y,
                width,
                height,
            } => (
                doc(*col, *x),
                doc_y(*row, *y),
                (*width * z64) as f32,
                (*height * z64) as f32,
            ),
            Anchor::Absolute {
                x,
                y,
                width,
                height,
            } => (
                origin_x + (*x * z64) as f32,
                origin_y + (*y * z64) as f32,
                (*width * z64) as f32,
                (*height * z64) as f32,
            ),
        };
        let (x, y, w, h) = match &shape.group {
            Some(group) => (
                outer_x + group.fx as f32 * outer_w,
                outer_y + group.fy as f32 * outer_h,
                group.fw as f32 * outer_w,
                group.fh as f32 * outer_h,
            ),
            None => (outer_x, outer_y, outer_w, outer_h),
        };
        let (ox, oy) = offsets
            .get(&index)
            .map(|(dx, dy)| (*dx as f32 * z, *dy as f32 * z))
            .unwrap_or((0.0, 0.0));
        let x = x + ox;
        let y = y + oy;
        let flat = shape.kind.contains("Connector") || shape.kind == "line";
        if (w <= 0.0 && h <= 0.0) || (!flat && (w <= 0.0 || h <= 0.0)) {
            continue;
        }
        let quarter = is_quarter_turn(shape.rot);
        let gw = if quarter { h } else { w };
        let gh = if quarter { w } else { h };
        let map = |px_: f32, py_: f32| -> (f32, f32) {
            let (mx, my) = place_point(
                shape.rot, shape.flip_h, shape.flip_v, w, h, gw, gh, px_, py_,
            );
            (x + mx, y + my)
        };
        let supported = |image: &MediaImage| {
            emf_raster::is_metafile_mime(image.mime) || image_format(image.mime).is_some()
        };
        let image = shape
            .media
            .as_deref()
            .and_then(|key| media.get(key))
            .filter(|image| supported(image))
            .or_else(|| {
                shape
                    .link
                    .as_deref()
                    .and_then(|key| media.get(key))
                    .filter(|image| supported(image))
            });
        // 外链图片缺失或抓取失败：在图片位置画虚线框与“链接图片不可用”占位提示。
        if image.is_none() && shape.link.is_some() {
            if let Some(svg) = missing_picture_svg(shape, w, h, gw, gh) {
                let (aabb_x, aabb_y, aabb_w, aabb_h) =
                    placed_aabb(shape.rot, shape.flip_h, shape.flip_v, w, h, gw, gh, None);
                if aabb_w > 0.0 && aabb_h > 0.0 {
                    let bounds = Bounds {
                        origin: point(px(x + aabb_x), px(y + aabb_y)),
                        size: size(px(aabb_w), px(aabb_h)),
                    };
                    paint_svg_image(window, cx, &svg, bounds);
                }
            }
            continue;
        }
        if let Some(image) = image {
            let [crop_l, crop_t, crop_r, crop_b] = shape.crop.unwrap_or([0.0; 4]);
            let keep_x = 1.0 - crop_l - crop_r;
            let keep_y = 1.0 - crop_t - crop_b;
            let iw = if keep_x > 0.001 { gw / keep_x as f32 } else { gw };
            let ih = if keep_y > 0.001 { gh / keep_y as f32 } else { gh };
            // 旋转或翻转的图片：转成 PNG data URI 嵌入带放置变换/裁剪的 SVG 光栅化。
            if shape.rot != 0.0 || shape.flip_h || shape.flip_v {
                let target_px = emf_raster::is_metafile_mime(image.mime)
                    .then(|| emf_raster::raster_size(iw, ih, window.scale_factor()));
                if let Some(data_uri) = picture_raster::data_uri(cx, image, target_px) {
                    if let Some(svg) = picture_svg(shape, w, h, gw, gh, &data_uri) {
                        let (aabb_x, aabb_y, aabb_w, aabb_h) = placed_aabb(
                            shape.rot, shape.flip_h, shape.flip_v, w, h, gw, gh, None,
                        );
                        if aabb_w > 0.0 && aabb_h > 0.0 {
                            let bounds = Bounds {
                                origin: point(px(x + aabb_x), px(y + aabb_y)),
                                size: size(px(aabb_w), px(aabb_h)),
                            };
                            let salt =
                                picture_cache_salt(shape, image, w, h, gw, gh, target_px);
                            paint_svg_image_keyed(window, cx, &svg, bounds, salt);
                            continue;
                        }
                    }
                }
            }
            let ix = x - crop_l as f32 * iw;
            let iy = y - crop_t as f32 * ih;
            let bounds = Bounds {
                origin: point(px(x), px(y)),
                size: size(px(gw), px(gh)),
            };
            let image_bounds = Bounds {
                origin: point(px(ix), px(iy)),
                size: size(px(iw), px(ih)),
            };
            let render = if emf_raster::is_metafile_mime(image.mime) {
                emf_raster::metafile_image(
                    image.bytes.as_slice(),
                    image.mime,
                    iw,
                    ih,
                    window.scale_factor(),
                )
            } else {
                image_format(image.mime).and_then(|fmt| {
                    let gpui_image =
                        std::sync::Arc::new(Image::from_bytes(fmt, image.bytes.clone()));
                    gpui_image.use_render_image(window, cx)
                })
            };
            if let Some(render) = render {
                let pane_mask = window.content_mask();
                let merged = ContentMask {
                    bounds: pane_mask.bounds.intersect(&bounds),
                };
                let _ = window.with_content_mask(Some(merged), |window| {
                    let _ = window.paint_image(
                        bounds,
                        image_bounds,
                        Corners::default(),
                        render,
                        0,
                        false,
                    );
                });
            }
            continue;
        }
        let paths = shape
            .custom
            .as_ref()
            .and_then(|custom| resolve_custom(custom, gw, gh))
            .or_else(|| resolve_preset(&shape.kind, gw, gh, &shape.adjust))
            .unwrap_or_else(|| {
                vec![ShapePath {
                    cmds: vec![
                        ShapeCmd::Move(0.0, 0.0),
                        ShapeCmd::Line(gw, 0.0),
                        ShapeCmd::Line(gw, gh),
                        ShapeCmd::Line(0.0, gh),
                        ShapeCmd::Close,
                    ],
                    filled: false,
                    stroked: true,
                    fill_mode: PathFillMode::None,
                }]
            });
        // 渐变（含径向多停靠点）与图案填充逐像素光栅化后贴图，纯色填充仍走路径。
        if let Some(fill) = shape.fill.as_ref() {
            if fill_uses_svg(fill) {
                if let Some(svg) = fill_svg(shape, fill, &paths, w, h, gw, gh) {
                    let (aabb_x, aabb_y, aabb_w, aabb_h) = placed_aabb(
                        shape.rot, shape.flip_h, shape.flip_v, w, h, gw, gh, None,
                    );
                    if aabb_w > 0.0 && aabb_h > 0.0 {
                        let bounds = Bounds {
                            origin: point(px(x + aabb_x), px(y + aabb_y)),
                            size: size(px(aabb_w), px(aabb_h)),
                        };
                        paint_svg_image(window, cx, &svg, bounds);
                    }
                }
            }
        }
        let stroke = shape.line.as_ref().map(|line| {
            (
                color_with_alpha(&line.color, line.alpha as f32),
                line.width as f32 * z,
                stroke_dash(line.dash.as_deref()),
            )
        });
        for path in &paths {
            let fill_bg = shape
                .fill
                .as_ref()
                .filter(|fill| !fill_uses_svg(fill))
                .map(|fill| fill_background(&shade_fill(fill, path.fill_mode)));
            paint_path_cmds(
                window,
                &path.cmds,
                &map,
                if path.filled { fill_bg } else { None },
                if path.stroked { stroke } else { None },
            );
            if path.stroked && paths.len() == 1 {
                // 箭头只画在单路径的连接线/箭线上：起点是 headEnd，终点是 tailEnd。
                if let (Some(line), Some(ends)) = (&shape.line, path_ends(&path.cmds)) {
                    if let (Some(head), Some(from)) = (&line.head, ends.start_from) {
                        let (fx, fy) = map(from.0, from.1);
                        let (tx, ty) = map(ends.start.0, ends.start.1);
                        paint_arrow(window, fx, fy, tx, ty, line, head, z);
                    }
                    if let (Some(tail), Some(from)) = (&line.tail, ends.end_from) {
                        let (fx, fy) = map(from.0, from.1);
                        let (tx, ty) = map(ends.end.0, ends.end.1);
                        paint_arrow(window, fx, fy, tx, ty, line, tail, z);
                    }
                }
            }
        }
        paint_shape_text(window, cx, shape, x, y, w, h, gw, gh, z);
    }
}

struct PathEnds {
    start: (f32, f32),
    start_from: Option<(f32, f32)>,
    end: (f32, f32),
    end_from: Option<(f32, f32)>,
}

/// 路径起点/终点以及用于确定两端切线方向的相邻点（对应 SVG 标记的朝向）。
fn path_ends(cmds: &[ShapeCmd]) -> Option<PathEnds> {
    let mut start: Option<(f32, f32)> = None;
    let mut cur: Option<(f32, f32)> = None;
    let mut start_from: Option<(f32, f32)> = None;
    let mut end_from: Option<(f32, f32)> = None;
    let mut end: Option<(f32, f32)> = None;
    for cmd in cmds {
        match cmd {
            ShapeCmd::Move(x, y) => {
                if start.is_none() {
                    start = Some((*x, *y));
                }
                cur = Some((*x, *y));
            }
            ShapeCmd::Line(x, y) => {
                let from = cur?;
                if start_from.is_none() {
                    start_from = Some((*x, *y));
                }
                end_from = Some(from);
                end = Some((*x, *y));
                cur = Some((*x, *y));
            }
            ShapeCmd::Cubic(x1, y1, x2, y2, x, y) => {
                cur?;
                if start_from.is_none() {
                    start_from = Some((*x1, *y1));
                }
                end_from = Some((*x2, *y2));
                end = Some((*x, *y));
                cur = Some((*x, *y));
            }
            ShapeCmd::Quad(x1, y1, x, y) => {
                cur?;
                if start_from.is_none() {
                    start_from = Some((*x1, *y1));
                }
                end_from = Some((*x1, *y1));
                end = Some((*x, *y));
                cur = Some((*x, *y));
            }
            ShapeCmd::Arc {
                large: _,
                sweep: _,
                x,
                y,
                ..
            } => {
                let from = cur?;
                if start_from.is_none() {
                    start_from = Some((*x, *y));
                }
                end_from = Some(from);
                end = Some((*x, *y));
                cur = Some((*x, *y));
            }
            ShapeCmd::Close => {}
        }
    }
    Some(PathEnds {
        start: start?,
        start_from,
        end: end?,
        end_from,
    })
}

#[allow(clippy::too_many_arguments)]
fn paint_arrow(
    window: &mut Window,
    from_x: f32,
    from_y: f32,
    tip_x: f32,
    tip_y: f32,
    line: &Stroke,
    arrow: &Arrow,
    z: f32,
) {
    // SheetLens ShapeArrows：尺寸是线宽的倍数（sm/med/lg），带下限，随缩放放大。
    let line_width = line.width as f32;
    let length_factor = match arrow.length.as_str() {
        "sm" => 4.0,
        "lg" => 8.0,
        _ => 6.0,
    };
    let width_factor = match arrow.width.as_str() {
        "sm" => 2.0,
        "lg" => 4.0,
        _ => 3.0,
    };
    let length = (length_factor * line_width).max(8.0) * z;
    let half = (width_factor * line_width).max(4.0) * z;
    let dx = tip_x - from_x;
    let dy = tip_y - from_y;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.5 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;
    let bx = tip_x - ux * length;
    let by = tip_y - uy * length;
    let color = color_with_alpha(&line.color, line.alpha as f32);
    match arrow.kind.as_str() {
        "oval" => {
            // 椭圆头是一个落在端点上（不是尖端指向端点）的圆点。
            let mut pb = PathBuilder::fill();
            pb.move_to(point(px(tip_x + half), px(tip_y)));
            pb.arc_to(
                point(px(half), px(half)),
                px(0.0),
                false,
                true,
                point(px(tip_x - half), px(tip_y)),
            );
            pb.arc_to(
                point(px(half), px(half)),
                px(0.0),
                false,
                true,
                point(px(tip_x + half), px(tip_y)),
            );
            pb.close();
            if let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
        }
        "diamond" => {
            let mx = tip_x - ux * (length / 2.0);
            let my = tip_y - uy * (length / 2.0);
            let mut pb = PathBuilder::fill();
            pb.move_to(point(px(bx), px(by)));
            pb.line_to(point(px(mx + nx * half), px(my + ny * half)));
            pb.line_to(point(px(tip_x), px(tip_y)));
            pb.line_to(point(px(mx - nx * half), px(my - ny * half)));
            pb.close();
            if let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
        }
        "stealth" => {
            let nx_ = tip_x - ux * (length * 0.6);
            let ny_ = tip_y - uy * (length * 0.6);
            let mut pb = PathBuilder::fill();
            pb.move_to(point(px(tip_x), px(tip_y)));
            pb.line_to(point(px(bx + nx * half), px(by + ny * half)));
            pb.line_to(point(px(nx_), px(ny_)));
            pb.line_to(point(px(bx - nx * half), px(by - ny * half)));
            pb.close();
            if let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
        }
        "arrow" => {
            // 开放箭头：两条线画出 V 形而不是填充区域。
            let width = (half / z / 3.0).max(1.0) * z;
            let mut pb = PathBuilder::stroke(px(width));
            pb.move_to(point(px(bx + nx * half), px(by + ny * half)));
            pb.line_to(point(px(tip_x), px(tip_y)));
            pb.line_to(point(px(bx - nx * half), px(by - ny * half)));
            if let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
        }
        _ => {
            let mut pb = PathBuilder::fill();
            pb.move_to(point(px(tip_x), px(tip_y)));
            pb.line_to(point(px(bx + nx * half), px(by + ny * half)));
            pb.line_to(point(px(bx - nx * half), px(by - ny * half)));
            pb.close();
            if let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
        }
    }
}

/// 测试用：确保 Fill/Background 等类型被引用，避免 dead_code 警告。
#[allow(dead_code)]
fn _shape_types(_: Option<&Fill>, _: Option<Background>, _: Option<Point<Pixels>>) {}

#[cfg(test)]
mod shape_render_tests {
    use super::*;
    use peekpad_core::excel::Stop;

    fn rasterize(svg: &str, width: u32, height: u32) -> Vec<u8> {
        let renderer = gpui::SvgRenderer::new(std::sync::Arc::new(()));
        let parsed = renderer.parse_svg(svg.as_bytes()).expect("parse generated svg");
        let image = renderer
            .render_parsed(
                &parsed,
                gpui::SvgSize::ExactSize(gpui::Size::new(
                    gpui::DevicePixels(width as i32),
                    gpui::DevicePixels(height as i32),
                )),
            )
            .expect("rasterize generated svg");
        image.as_bytes(0).expect("frame bytes").to_vec()
    }

    /// 返回 RGBA（由 BGRA 换回）。
    fn pixel(bytes: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
        let at = (y * width + x) * 4;
        [bytes[at + 2], bytes[at + 1], bytes[at], bytes[at + 3]]
    }

    fn rect_paths(w: f32, h: f32) -> Vec<ShapePath> {
        resolve_preset("rect", w, h, &[]).expect("rect preset")
    }

    #[test]
    fn placement_and_aabb_match_rotation_rules() {
        // 90° 旋转：几何框 h×w 放回锚点框 w×h
        let (ax, ay, aw, ah) = placed_aabb(90.0, false, false, 20.0, 10.0, 10.0, 20.0, None);
        assert!((ax).abs() < 1e-3 && (ay).abs() < 1e-3);
        assert!((aw - 20.0).abs() < 1e-3 && (ah - 10.0).abs() < 1e-3);
        // 45° 旋转：包围盒按旋转后的几何框扩大
        let (_, _, bw, bh) = placed_aabb(45.0, false, false, 20.0, 10.0, 20.0, 10.0, None);
        let expected = (20.0 + 10.0) / 2.0_f32.sqrt();
        assert!((bw - expected).abs() < 1e-2 && (bh - expected).abs() < 1e-2);
        let transform = placement_transform(45.0, true, false, 20.0, 10.0, 20.0, 10.0);
        assert!(transform.starts_with("rotate(45 10 5) "));
        assert!(transform.contains("scale(-1 1)"));
        // 四分之一转带平移
        let quarter = placement_transform(90.0, false, false, 20.0, 10.0, 10.0, 20.0);
        assert_eq!(quarter, "rotate(90 10 5) translate(5 -5)");
    }

    #[test]
    fn pattern_fill_rasterizes_eight_pixel_tiles() {
        let fill = Fill {
            color: "#0000FF".to_owned(),
            alpha: 1.0,
            stops: Vec::new(),
            angle: 0.0,
            pattern: Some(PatternFill {
                kind: "pct50".to_owned(),
                fg: Some("#FF0000".to_owned()),
                bg: Some("#0000FF".to_owned()),
            }),
            radial: None,
        };
        let shape = Shape {
            kind: "rect".to_owned(),
            fill: Some(fill.clone()),
            ..Shape::default()
        };
        let paths = rect_paths(16.0, 16.0);
        let svg = fill_svg(&shape, &fill, &paths, 16.0, 16.0, 16.0, 16.0).expect("fill svg");
        assert!(svg.contains(r#"width="8" height="8" patternUnits="userSpaceOnUse""#));
        let bytes = rasterize(&svg, 16, 16);
        // pct50 第一行 "#.#.#.#."：奇数像素是底色，偶数像素是图案色
        assert_eq!(pixel(&bytes, 16, 0, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(&bytes, 16, 1, 0), [0, 0, 255, 255]);
        // 8px 后瓦片从头重复，锚在形状左上角
        assert_eq!(pixel(&bytes, 16, 8, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(&bytes, 16, 9, 0), [0, 0, 255, 255]);
        assert_eq!(pixel(&bytes, 16, 0, 1), [0, 0, 255, 255]);
    }

    #[test]
    fn linear_and_radial_gradients_render_all_stops() {
        let linear = Fill {
            color: "#FF0000".to_owned(),
            alpha: 1.0,
            stops: vec![
                Stop { pos: 0.0, color: "#FF0000".to_owned(), alpha: 1.0 },
                Stop { pos: 0.5, color: "#00FF00".to_owned(), alpha: 1.0 },
                Stop { pos: 1.0, color: "#0000FF".to_owned(), alpha: 1.0 },
            ],
            angle: 0.0,
            pattern: None,
            radial: None,
        };
        let shape = Shape {
            kind: "rect".to_owned(),
            fill: Some(linear.clone()),
            ..Shape::default()
        };
        let paths = rect_paths(48.0, 8.0);
        let svg = fill_svg(&shape, &linear, &paths, 48.0, 8.0, 48.0, 8.0).expect("linear svg");
        assert!(svg.contains("<linearGradient"));
        assert!(svg.contains(r##"offset="0.5" stop-color="#00FF00""##));
        let bytes = rasterize(&svg, 48, 8);
        let middle = pixel(&bytes, 48, 24, 4);
        assert!(middle[1] > 200 && middle[0] < 60 && middle[2] < 60, "{middle:?}");

        let radial = Fill {
            color: "#FF0000".to_owned(),
            alpha: 1.0,
            stops: vec![
                Stop { pos: 0.0, color: "#FF0000".to_owned(), alpha: 1.0 },
                Stop { pos: 1.0, color: "#0000FF".to_owned(), alpha: 1.0 },
            ],
            angle: 0.0,
            pattern: None,
            radial: Some(peekpad_core::excel::RadialPath {
                kind: "circle".to_owned(),
                focus: [0.0; 4],
            }),
        };
        let shape = Shape {
            kind: "rect".to_owned(),
            fill: Some(radial.clone()),
            ..Shape::default()
        };
        let paths = rect_paths(32.0, 32.0);
        let svg = fill_svg(&shape, &radial, &paths, 32.0, 32.0, 32.0, 32.0).expect("radial svg");
        assert!(svg.contains("gradientUnits=\"userSpaceOnUse\""));
        let bytes = rasterize(&svg, 32, 32);
        let center = pixel(&bytes, 32, 16, 16);
        assert!(center[0] > 200 && center[2] < 60, "center {center:?}");
        // 圆半径到四角：角点接近末停靠色，边中点仍在中间色附近
        let edge = pixel(&bytes, 32, 31, 16);
        let corner = pixel(&bytes, 32, 31, 31);
        assert!(edge[2] > 80 && corner[2] > edge[2], "edge {edge:?} corner {corner:?}");
    }

    #[test]
    fn rotated_pattern_fill_follows_placement() {
        let fill = Fill {
            color: "#FFFFFF".to_owned(),
            alpha: 1.0,
            stops: Vec::new(),
            angle: 0.0,
            pattern: Some(PatternFill {
                kind: "horz".to_owned(),
                fg: Some("#FF0000".to_owned()),
                bg: Some("#0000FF".to_owned()),
            }),
            radial: None,
        };
        let shape = Shape {
            kind: "rect".to_owned(),
            rot: 90.0,
            fill: Some(fill.clone()),
            ..Shape::default()
        };
        // 原本 20×10，转 90° 后仍占 20×10 的锚点框；图案随几何框一起旋转
        let svg = fill_svg(&shape, &fill, &rect_paths(10.0, 20.0), 20.0, 10.0, 10.0, 20.0)
            .expect("rotated svg");
        assert!(svg.contains(r#"transform="rotate(90 10 5) translate(5 -5)""#));
        assert!(svg.contains(r#"patternUnits="userSpaceOnUse""#));
        let bytes = rasterize(&svg, 20, 10);
        // horz 的横线旋转后成为竖线：局部 y=0..1 的线落在 x=19，y=8..9 落在 x=11
        let fg = pixel(&bytes, 20, 19, 0);
        assert!(fg[0] > 200 && fg[2] < 60, "fg {fg:?}");
        let fg = pixel(&bytes, 20, 11, 5);
        assert!(fg[0] > 200 && fg[2] < 60, "fg {fg:?}");
        let bg = pixel(&bytes, 20, 18, 5);
        assert!(bg[2] > 200 && bg[0] < 60, "bg {bg:?}");
    }

    fn png_data_uri(width: u32, height: u32, rgba: Vec<u8>) -> String {
        let buffer = image::RgbaImage::from_raw(width, height, rgba).expect("rgba buffer");
        let mut cursor = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(buffer)
            .write_to(&mut cursor, image::ImageFormat::Png)
            .expect("png encode");
        format!(
            "data:image/png;base64,{}",
            peekpad_core::excel::base64(cursor.get_ref())
        )
    }

    #[test]
    fn rotated_and_cropped_picture_svg_matches_placement() {
        // 2×2 四色图：左上红、右上绿、左下蓝、右下白
        let quad = png_data_uri(
            2,
            2,
            vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ],
        );
        let rotated = Shape {
            kind: "picture".to_owned(),
            rot: 90.0,
            ..Shape::default()
        };
        let svg = picture_svg(&rotated, 20.0, 20.0, 20.0, 20.0, &quad).expect("rotated svg");
        let bytes = rasterize(&svg, 20, 20);
        let top_right = pixel(&bytes, 20, 15, 5);
        assert!(top_right[0] > 200 && top_right[1] < 40 && top_right[2] < 40, "red moved right: {top_right:?}");
        let top_left = pixel(&bytes, 20, 5, 5);
        assert!(top_left[2] > 200 && top_left[0] < 40, "blue moved left: {top_left:?}");
        let bottom_right = pixel(&bytes, 20, 15, 15);
        assert!(bottom_right[1] > 200 && bottom_right[0] < 40, "green moved down: {bottom_right:?}");

        // 水平翻转：红绿互换左右
        let flipped = Shape {
            kind: "picture".to_owned(),
            flip_h: true,
            ..Shape::default()
        };
        let svg = picture_svg(&flipped, 20.0, 20.0, 20.0, 20.0, &quad).expect("flipped svg");
        let bytes = rasterize(&svg, 20, 20);
        let top_left = pixel(&bytes, 20, 5, 5);
        assert!(top_left[1] > 200 && top_left[0] < 40, "green flipped to left: {top_left:?}");

        // 4×4 蓝边红心图，裁掉四周 25% 后只剩红色
        let mut inner = Vec::new();
        for y in 0..4 {
            for x in 0..4 {
                let center = (1..=2).contains(&x) && (1..=2).contains(&y);
                if center {
                    inner.extend_from_slice(&[255, 0, 0, 255]);
                } else {
                    inner.extend_from_slice(&[0, 0, 255, 255]);
                }
            }
        }
        let framed = png_data_uri(4, 4, inner);
        let cropped = Shape {
            kind: "picture".to_owned(),
            crop: Some([0.25, 0.25, 0.25, 0.25]),
            ..Shape::default()
        };
        let svg = picture_svg(&cropped, 20.0, 20.0, 20.0, 20.0, &framed).expect("cropped svg");
        assert!(svg.contains("clip-path=\"url(#picClip)\""));
        let bytes = rasterize(&svg, 20, 20);
        let center = pixel(&bytes, 20, 10, 10);
        assert!(center[0] > 200 && center[2] < 40, "crop keeps centre: {center:?}");
        let corner = pixel(&bytes, 20, 2, 2);
        assert!(
            corner[0] > corner[2],
            "cropped outer ring is not shown at the edge: {corner:?}"
        );
    }

    #[test]
    fn rotated_shape_text_svg_rasterizes_runs() {
        let text = Text {
            color: "#112233".to_owned(),
            ..Text::default()
        };
        let family = svg_font_family(&["Arial"]);
        let lines = vec![
            ShapeTextLine {
                pieces: vec![ShapeTextPiece {
                    text: "Bold".to_owned(),
                    gpui_family: "Arial".into(),
                    svg_family: family.clone(),
                    bold: true,
                    italic: false,
                }],
                text: "Bold".to_owned(),
                width: 30.0,
                ascent: 11.0,
                line_h: 15.0,
                before: 0.0,
                after: 0.0,
                align: "center".to_owned(),
                shaped: None,
            },
            ShapeTextLine {
                pieces: Vec::new(),
                text: String::new(),
                width: 0.0,
                ascent: 0.0,
                line_h: 15.0,
                before: 0.0,
                after: 0.0,
                align: "left".to_owned(),
                shaped: None,
            },
            ShapeTextLine {
                pieces: vec![ShapeTextPiece {
                    text: "label".to_owned(),
                    gpui_family: "Arial".into(),
                    svg_family: family,
                    bold: false,
                    italic: true,
                }],
                text: "label".to_owned(),
                width: 30.0,
                ascent: 11.0,
                line_h: 15.0,
                before: 0.0,
                after: 0.0,
                align: "center".to_owned(),
                shaped: None,
            },
        ];
        let svg = shape_text_svg(
            &lines,
            &text,
            14.0,
            gpui::rgb(0x112233).into(),
            4.0,
            92.0,
            4.0,
            0.0,
            0.0,
            100.0,
            100.0,
            "rotate(-90 50 50)",
        )
        .expect("shape text svg");
        assert!(svg.contains(r#"transform="rotate(-90 50 50)""#));
        assert!(svg.contains(r#"font-weight="bold""#));
        assert!(svg.contains(r#"font-style="italic""#));
        assert!(svg.contains(">label</tspan>"));
        // 空行把第二行整体下移一行高：4 + 15 + 15，基线再 + 11
        assert!(svg.contains(r#"y="45""#), "{svg}");
        let bytes = rasterize(&svg, 100, 100);
        let ink = bytes.chunks_exact(4).filter(|px| px[3] > 16).count();
        assert!(ink > 30, "shape text should rasterize ({ink} ink pixels)");
    }

    #[test]
    fn rtl_paragraph_gets_leading_mark_and_missing_picture_placeholder_rasterizes() {
        // 形状段落 rtl：该行首个片段前加零宽 RLM，后续片段不受影响。
        let text = Text::default();
        let run = Run::default();
        let spans = vec![(0usize, 3usize, &run), (3usize, 7usize, &run)];
        let pieces = split_pieces("abc def", &spans, 0, 7, &text, true);
        assert_eq!(pieces[0].text, format!("{RTL_MARK}abc"));
        assert_eq!(pieces[1].text, " def");
        let ltr = split_pieces("abc def", &spans, 0, 7, &text, false);
        assert_eq!(ltr[0].text, "abc");
        // 每行各自带 RLM：折行后的第二行也要按 RTL 基方向排。
        let second = split_pieces("abc def", &spans, 3, 7, &text, true);
        assert_eq!(second[0].text, format!("{RTL_MARK} def"));

        // 外链图片缺失的占位框：虚线框 + 居中文字，光栅化后有墨迹；旋转时带旋转变换。
        let mut shape = Shape::default();
        shape.kind = "picture".to_owned();
        shape.link = Some("missing.png".to_owned());
        let svg = missing_picture_svg(&shape, 120.0, 60.0, 120.0, 60.0).expect("placeholder svg");
        assert!(svg.contains("stroke-dasharray"));
        assert!(svg.contains(crate::i18n::t("image.linkedMissing").as_str()));
        let ink = rasterize(&svg, 120, 60)
            .chunks_exact(4)
            .filter(|px| px[3] > 16)
            .count();
        assert!(ink > 20, "placeholder should draw ({ink} ink pixels)");
        shape.rot = 90.0;
        let rotated =
            missing_picture_svg(&shape, 60.0, 120.0, 120.0, 60.0).expect("rotated placeholder");
        assert!(rotated.contains("rotate(90"), "{rotated}");
    }
}
