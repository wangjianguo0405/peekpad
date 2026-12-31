use gpui::{
    Bounds, ContentMask, PathBuilder, Rgba, Window, point, px, rgb, size,
};
use peekpad_core::excel::{BorderEdge, CellBorder, CellStyle};

use crate::theme;

use super::decor::fill_rect;
use super::model::SheetMetrics;
use super::style::style_at;

/// 一个格子（或合并区域里某个边界格子）四边最终生效的边框（对应 SheetLens `resolvedEdges`）。
pub(super) struct BoxEdges<'a> {
    pub(super) top: Option<&'a BorderEdge>,
    pub(super) right: Option<&'a BorderEdge>,
    pub(super) bottom: Option<&'a BorderEdge>,
    pub(super) left: Option<&'a BorderEdge>,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Interior {
    pub(super) top: bool,
    pub(super) right: bool,
    pub(super) bottom: bool,
    pub(super) left: bool,
}

/// 两条共享边谁赢：更粗的赢；同粗看样式优先级（rank），全相同则后读到的（右/下邻居）赢。
pub(super) fn heavier<'a>(a: Option<&'a BorderEdge>, b: Option<&'a BorderEdge>) -> Option<&'a BorderEdge> {
    match (a, b) {
        (None, other) | (other, None) => other,
        (Some(a), Some(b)) => {
            if a.rank > b.rank {
                Some(a)
            } else {
                Some(b)
            }
        }
    }
}

/// 解析一个格子的四边边框：本格自己的边与相邻格对侧的边按 Excel 规则裁决；
/// `interior` 标出朝向合并区域内部的边（合并区域内部不画边框）。
pub(super) fn resolved_edges<'a>(
    m: &'a SheetMetrics,
    row: u32,
    col: u32,
    rows: u32,
    cols: u32,
    interior: Option<Interior>,
) -> BoxEdges<'a> {
    let style_border = |r: u32, c: u32| -> Option<&'a CellBorder> {
        style_at(m, r, c).and_then(|style| style.border.as_ref())
    };
    let own = style_border(row, col);
    let (max_rows, max_cols) = (m.sheet_rows(), m.sheet_cols());
    let below = row + rows;
    let right_of = col + cols;
    let above = if row > 0 && col < max_cols {
        style_border(row - 1, col)
    } else {
        None
    };
    let under = if below < max_rows && col < max_cols {
        style_border(below, col)
    } else {
        None
    };
    let beside = if col > 0 && row < max_rows {
        style_border(row, col - 1)
    } else {
        None
    };
    let beyond = if right_of < max_cols && row < max_rows {
        style_border(row, right_of)
    } else {
        None
    };
    let inner = interior.unwrap_or_default();
    BoxEdges {
        top: if inner.top {
            None
        } else {
            heavier(
                own.and_then(|b| b.top.as_ref()),
                above.and_then(|b| b.bottom.as_ref()),
            )
        },
        right: if inner.right {
            None
        } else {
            heavier(
                own.and_then(|b| b.right.as_ref()),
                beyond.and_then(|b| b.left.as_ref()),
            )
        },
        bottom: if inner.bottom {
            None
        } else {
            heavier(
                own.and_then(|b| b.bottom.as_ref()),
                under.and_then(|b| b.top.as_ref()),
            )
        },
        left: if inner.left {
            None
        } else {
            heavier(
                own.and_then(|b| b.left.as_ref()),
                beside.and_then(|b| b.right.as_ref()),
            )
        },
    }
}

/// Excel 各种虚线边框的节奏（屏幕像素，不随缩放变化），照 SheetLens `BORDER_DASH`。
pub(super) fn border_dash(line: &str) -> &'static [f32] {
    match line {
        "hair" => &[1.0, 1.0],
        "dotted" => &[2.0, 2.0],
        "dashed" => &[3.0, 1.0],
        "dashDot" => &[9.0, 3.0, 3.0, 3.0],
        "dashDotDot" => &[9.0, 3.0, 3.0, 3.0, 3.0, 3.0],
        "slantDashDot" => &[9.0, 3.0, 3.0, 3.0],
        "mediumDashed" => &[9.0, 3.0],
        "mediumDashDot" => &[9.0, 3.0, 3.0, 3.0],
        "mediumDashDotDot" => &[9.0, 3.0, 3.0, 3.0, 3.0, 3.0],
        _ => &[],
    }
}

/// 画一条边框：实线、双线或虚线；粗度用屏幕像素（与 SheetLens 一致，不随缩放变粗）。
/// `x`/`y` 是边的起点（水平边在格子上/下沿，垂直边在左/右沿）。
pub(super) fn paint_edge(
    window: &mut Window,
    edge: &BorderEdge,
    horizontal: bool,
    x: f32,
    y: f32,
    length: f32,
    color_fallback: Rgba,
) {
    let color = edge
        .color
        .as_deref()
        .and_then(theme::parse_hex)
        .unwrap_or(color_fallback);
    let ink = edge.width.max(1) as f32;
    let mut segment = |start: f32, len: f32, offset: f32, thickness: f32| {
        if len <= 0.0 {
            return;
        }
        if horizontal {
            fill_rect(window, x + start, y + offset, len, thickness, color);
        } else {
            fill_rect(window, x + offset, y + start, thickness, len, color);
        }
    };
    match edge.line {
        "double" => {
            let part = (ink / 3.0).max(1.0);
            let offset = ink - part;
            segment(0.0, length, 0.0, part);
            segment(0.0, length, offset, part);
        }
        line => {
            let dash = border_dash(line);
            if dash.is_empty() {
                segment(0.0, length, 0.0, ink);
            } else {
                let mut pos = 0.0f32;
                let mut index = 0usize;
                while pos < length {
                    let step = dash[index % dash.len()];
                    if index % 2 == 0 {
                        segment(pos, step.min(length - pos), 0.0, ink);
                    }
                    pos += step;
                    index += 1;
                }
            }
        }
    }
}

/// 对角斜线边框（左下到右上 / 左上到右下）。坐标与线宽都是屏幕像素，
/// 画在格子矩形内（对应 SheetLens `paintDiagonal`）。
pub(super) fn paint_diagonal(
    window: &mut Window,
    style: Option<&CellStyle>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    _z: f32,
) {
    let Some(border) = style.and_then(|s| s.border.as_ref()) else {
        return;
    };
    let (Some(edge), up, down) = (&border.diagonal, border.diagonal_up, border.diagonal_down)
    else {
        return;
    };
    if (!up && !down) || w <= 0.0 || h <= 0.0 {
        return;
    }
    let color = edge
        .color
        .as_deref()
        .and_then(theme::parse_hex)
        .unwrap_or_else(theme::foreground);
    let ink = edge.width.max(1) as f32;
    let double = edge.line == "double";
    let line_w = if double {
        (ink / 3.0).max(1.0)
    } else {
        ink
    };
    // 端点收在格子最后一个像素内，避免斜线压到相邻格；缩放后仍按屏幕像素。
    let x2 = x + w - 1.0;
    let y2 = y + h - 1.0;
    let dash = if double { &[][..] } else { border_dash(edge.line) };
    let mask = ContentMask {
        bounds: Bounds {
            origin: point(px(x), px(y)),
            size: size(px(w.max(0.0)), px(h.max(0.0))),
        },
    };
    let off = ink / 3.0;
    let passes: &[f32] = if double { &[-off, off] } else { &[0.0] };
    window.with_content_mask(Some(mask), |window| {
        for &off in passes {
            let mut segment = |ax: f32, ay: f32, bx: f32, by: f32| {
                let length = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
                if length <= 0.0 {
                    return;
                }
                let nx = (-(by - ay) / length) * off;
                let ny = ((bx - ax) / length) * off;
                let mut builder = PathBuilder::stroke(px(line_w));
                if !dash.is_empty() {
                    let pattern: Vec<_> = dash.iter().map(|v| px(*v)).collect();
                    builder = builder.dash_array(&pattern);
                }
                builder.move_to(point(px(ax + nx), px(ay + ny)));
                builder.line_to(point(px(bx + nx), px(by + ny)));
                if let Ok(path) = builder.build() {
                    window.paint_path(path, color);
                }
            };
            if down {
                segment(x, y, x2, y2);
            }
            if up {
                segment(x, y2, x2, y);
            }
        }
    });
}

pub(super) fn paint_edges(
    window: &mut Window,
    edges: &BoxEdges<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) {
    let fallback = rgb(0x000000);
    if let Some(edge) = edges.top {
        paint_edge(window, edge, true, x, y, w, fallback);
    }
    if let Some(edge) = edges.bottom {
        paint_edge(window, edge, true, x, y + h, w, fallback);
    }
    if let Some(edge) = edges.left {
        paint_edge(window, edge, false, x, y, h, fallback);
    }
    if let Some(edge) = edges.right {
        paint_edge(window, edge, false, x + w, y, h, fallback);
    }
}

#[cfg(test)]
mod border_tests {
    use super::*;
    use std::collections::HashMap;
    use peekpad_core::excel::{CellStyle, MergeRect, SheetLayout};
    use super::super::model::build_metrics;
    use peekpad_core::excel::CellBorder;

    fn blue(width: u8, rank: u8) -> BorderEdge {
        BorderEdge {
            line: "solid",
            width,
            rank,
            color: Some("#0000D0".to_owned()),
        }
    }

    fn border(
        top: Option<BorderEdge>,
        right: Option<BorderEdge>,
        bottom: Option<BorderEdge>,
        left: Option<BorderEdge>,
    ) -> Option<CellBorder> {
        Some(CellBorder {
            top,
            right,
            bottom,
            left,
            diagonal: None,
            diagonal_up: false,
            diagonal_down: false,
        })
    }

    #[test]
    fn shared_edges_use_the_heavier_border() {
        let mut layout = SheetLayout::empty();
        layout.rows = 2;
        layout.cols = 1;
        layout.styles = vec![
            CellStyle {
                border: border(
                    None,
                    None,
                    Some(BorderEdge {
                        line: "solid",
                        width: 1,
                        rank: 1,
                        color: Some("#000000".to_owned()),
                    }),
                    None,
                ),
                ..Default::default()
            },
            CellStyle {
                border: border(Some(blue(2, 30)), None, None, None),
                ..Default::default()
            },
        ];
        let mut runs: HashMap<u32, Vec<[u32; 3]>> = HashMap::new();
        runs.insert(0, vec![[0, 0, 0]]);
        runs.insert(1, vec![[0, 0, 1]]);
        layout.cell_runs = runs;
        let m = build_metrics("S", layout, 7.0);
        let upper_bottom = resolved_edges(&m, 0, 0, 1, 1, None)
            .bottom
            .and_then(|edge| edge.color.clone());
        let lower_top = resolved_edges(&m, 1, 0, 1, 1, None)
            .top
            .and_then(|edge| edge.color.clone());
        assert_eq!(upper_bottom.as_deref(), Some("#0000D0"));
        assert_eq!(lower_top.as_deref(), Some("#0000D0"));
    }

    #[test]
    fn merged_region_outline_is_resolved_from_its_boundary_cells() {
        // A1:B2 合并，蓝色外框分散记录在四个边界格上（Excel 就是这样存的）
        let mut layout = SheetLayout::empty();
        layout.rows = 2;
        layout.cols = 2;
        layout.merges = vec![MergeRect {
            row: 0,
            col: 0,
            rows: 2,
            cols: 2,
        }];
        layout.styles = vec![
            CellStyle {
                border: border(Some(blue(2, 10)), None, None, Some(blue(2, 10))),
                ..Default::default()
            },
            CellStyle {
                border: border(None, Some(blue(2, 10)), None, None),
                ..Default::default()
            },
            CellStyle {
                border: border(None, None, Some(blue(2, 10)), None),
                ..Default::default()
            },
            CellStyle {
                border: border(None, Some(blue(2, 10)), Some(blue(2, 10)), None),
                ..Default::default()
            },
        ];
        let mut runs: HashMap<u32, Vec<[u32; 3]>> = HashMap::new();
        runs.insert(0, vec![[0, 0, 0], [1, 1, 1]]);
        runs.insert(1, vec![[0, 0, 2], [1, 1, 3]]);
        layout.cell_runs = runs;
        let m = build_metrics("S", layout, 7.0);

        let a1 = resolved_edges(
            &m,
            0,
            0,
            1,
            1,
            Some(Interior {
                top: false,
                right: true,
                bottom: true,
                left: false,
            }),
        );
        assert!(a1.top.is_some() && a1.left.is_some());
        assert!(a1.right.is_none() && a1.bottom.is_none());

        let b1 = resolved_edges(
            &m,
            0,
            1,
            1,
            1,
            Some(Interior {
                top: false,
                right: false,
                bottom: true,
                left: true,
            }),
        );
        assert!(b1.right.is_some());
        assert!(b1.top.is_none() && b1.left.is_none() && b1.bottom.is_none());

        let a2 = resolved_edges(
            &m,
            1,
            0,
            1,
            1,
            Some(Interior {
                top: true,
                right: true,
                bottom: false,
                left: false,
            }),
        );
        // A2 自己没画左框，但左边格是区域内部，所以左边也不继承任何线
        assert!(a2.bottom.is_some());
        assert!(a2.top.is_none() && a2.right.is_none() && a2.left.is_none());

        let b2 = resolved_edges(
            &m,
            1,
            1,
            1,
            1,
            Some(Interior {
                top: true,
                right: false,
                bottom: false,
                left: true,
            }),
        );
        assert!(b2.right.is_some() && b2.bottom.is_some());
        assert_eq!(b2.right.unwrap().color.as_deref(), Some("#0000D0"));
        assert_eq!(b2.bottom.unwrap().color.as_deref(), Some("#0000D0"));
    }
}
