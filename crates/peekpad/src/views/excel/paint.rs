use gpui::{
    App, Bounds, ContentMask, Font, FontStyle, FontWeight, Hsla, PathBuilder, Pixels, Rgba,
    TextAlign, TextRun, Window, fill, linear_color_stop, linear_gradient, point, px, rgb, size,
};

use crate::theme;

use super::borders::*;
use super::decor::*;
use super::geometry::*;
use super::model::*;
use super::style::*;
use super::text::*;

// ── 绘制 ────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
pub(super) struct RectF {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

pub(super) struct Pane {
    rect: RectF,
    row_first: u32,
    row_last: u32,
    col_first: u32,
    col_last: u32,
    scroll_x: f64,
    scroll_y: f64,
    ox: f32,
    oy: f32,
    /// 左侧溢出文字搜索不得越过的冻结列下界（对应 SheetLens 冻结窗格的分隔）。
    col_floor: u32,
}

pub fn paint(bounds: Bounds<Pixels>, g: &GridPaint, window: &mut Window, cx: &mut App) {
    let m = &g.metrics;
    let z = g.zoom as f32;
    let left = bounds.origin.x.as_f32();
    let top = bounds.origin.y.as_f32();
    let right_edge = left + bounds.size.width.as_f32();
    let bottom = top + bounds.size.height.as_f32();

    window.paint_quad(fill(bounds, theme::background()));
    if g.copied.is_some() {
        // 复制选框的蚂蚁线靠连续重绘推进相位
        window.request_animation_frame();
    }
    if let Some(split) = g.split {
        paint_split(bounds, g, split, window, cx);
        return;
    }

    let show_headings = g.show_headings;
    let row_gutter = if show_headings { g.outline.row_gutter() * z } else { 0.0 };
    let col_gutter = if show_headings { g.outline.col_gutter() * z } else { 0.0 };
    let header_h = if show_headings {
        COL_HEADER_H as f32 * z + col_gutter
    } else {
        0.0
    };
    let rows = m.rows();
    let cols = m.cols();
    let frz_r = g.frozen_rows.min(rows);
    let frz_c = g.frozen_cols.min(cols);
    let frz_h_px = if frz_r > 0 {
        (m.row_offsets[frz_r as usize] * z as f64) as f32
    } else {
        0.0
    };
    let frz_w_px = if frz_c > 0 {
        (m.col_offsets[frz_c as usize] * z as f64) as f32
    } else {
        0.0
    };

    let oy = top + header_h;
    // 竖向滚动条是否出现，出现时右边留出滚动条宽度
    let view_h_doc0 = ((bottom - oy) / z).max(1.0) as f64;
    let vbar = m.grid_height() - view_h_doc0 > 0.5;
    let sb_w = if vbar { SCROLLBAR_W as f32 } else { 0.0 };
    let right = right_edge - sb_w;
    // 主滚动区可见行决定行头宽度（最大行号的位数）
    let main_view_h = view_h_doc0;
    let last_scroll_row = index_at(&m.row_offsets, g.scroll_y.max(0.0) + main_view_h - 0.001) as u32;
    let last_visible_row = last_scroll_row
        .max(frz_r.saturating_sub(1))
        .min(rows.saturating_sub(1));
    let header_w = if show_headings {
        row_header_width(last_visible_row + 1) as f32 * z + row_gutter
    } else {
        0.0
    };
    let ox = left + header_w;

    let fw = frz_w_px.min((right - ox).max(0.0));
    let fh = frz_h_px.min((bottom - oy).max(0.0));

    let main_view_w = ((right - ox) / z).max(1.0) as f64;
    let main_view_h = ((bottom - oy) / z).max(1.0) as f64;
    let mr0 = (index_at(&m.row_offsets, g.scroll_y.max(0.0)) as u32)
        .max(frz_r)
        .min(rows.saturating_sub(1));
    let mr1 = (index_at(&m.row_offsets, g.scroll_y.max(0.0) + main_view_h - 0.001) as u32)
        .max(mr0)
        .min(rows.saturating_sub(1));
    let mc0 = (index_at(&m.col_offsets, g.scroll_x.max(0.0)) as u32)
        .max(frz_c)
        .min(cols.saturating_sub(1));
    let mc1 = (index_at(&m.col_offsets, g.scroll_x.max(0.0) + main_view_w - 0.001) as u32)
        .max(mc0)
        .min(cols.saturating_sub(1));

    let mut panes: Vec<Pane> = Vec::new();
    if frz_r > 0 && frz_c > 0 && fw > 0.0 && fh > 0.0 {
        panes.push(Pane {
            rect: RectF {
                x0: ox,
                y0: oy,
                x1: ox + fw,
                y1: oy + fh,
            },
            row_first: 0,
            row_last: frz_r - 1,
            col_first: 0,
            col_last: frz_c - 1,
            scroll_x: 0.0,
            scroll_y: 0.0,
            ox,
            oy,
            col_floor: 0,
        });
    }
    if frz_r > 0 && fh > 0.0 && right - ox - fw > 0.0 {
        panes.push(Pane {
            rect: RectF {
                x0: ox + fw,
                y0: oy,
                x1: right,
                y1: oy + fh,
            },
            row_first: 0,
            row_last: frz_r - 1,
            col_first: mc0,
            col_last: mc1,
            scroll_x: g.scroll_x,
            scroll_y: 0.0,
            ox,
            oy,
            col_floor: frz_c,
        });
    }
    if frz_c > 0 && fw > 0.0 && bottom - oy - fh > 0.0 {
        panes.push(Pane {
            rect: RectF {
                x0: ox,
                y0: oy + fh,
                x1: ox + fw,
                y1: bottom,
            },
            row_first: mr0,
            row_last: mr1,
            col_first: 0,
            col_last: frz_c - 1,
            scroll_x: 0.0,
            scroll_y: g.scroll_y,
            ox,
            oy,
            col_floor: 0,
        });
    }
    if right - ox - fw > 0.0 && bottom - oy - fh > 0.0 {
        panes.push(Pane {
            rect: RectF {
                x0: ox + fw,
                y0: oy + fh,
                x1: right,
                y1: bottom,
            },
            row_first: mr0,
            row_last: mr1,
            col_first: mc0,
            col_last: mc1,
            scroll_x: g.scroll_x,
            scroll_y: g.scroll_y,
            ox,
            oy,
            col_floor: frz_c,
        });
    }

    for pane in &panes {
        paint_pane(window, cx, g, pane, z);
    }

    // 行列表头（钉在顶部/左侧，盖住滚到下面的内容）
    if show_headings {
        let muted = theme::muted();
        let gl = theme::gridline();
        let muted_fg: Hsla = theme::muted_foreground().into();
        let accent: Hsla = theme::selection_ink().into();
        let row_band_x = left + row_gutter;
        let row_band_w = (header_w - row_gutter).max(0.0);
        let col_band_y = top + col_gutter;
        let col_band_h = (header_h - col_gutter).max(0.0);
        fill_rect(window, row_band_x, col_band_y, row_band_w, col_band_h, muted);
        fill_rect(window, ox, col_band_y, right - ox, col_band_h, muted);
        fill_rect(window, row_band_x, oy, row_band_w, bottom - oy, muted);
        if row_gutter > 0.0 || col_gutter > 0.0 {
            let bg = theme::background();
            if row_gutter > 0.0 {
                fill_rect(window, left, top, row_gutter, bottom - top, bg);
            }
            if col_gutter > 0.0 {
                fill_rect(window, left, top, right - left, col_gutter, bg);
            }
            fill_rect(window, left, top, row_gutter, col_gutter, bg);
        }
        fill_rect(window, ox - 1.0, top, 1.0, bottom - top, gl);
        fill_rect(window, left, oy - 1.0, right - left, 1.0, gl);

        let gutter_px = (GUTTER_FONT_PX * z).max(1.0);
        let gutter_family = mapped_family(m.layout.font_family.as_deref());
        let gutter_font =
            font_with(gutter_family.clone(), FontWeight::NORMAL, FontStyle::Normal);
        let gutter_font_bold = font_with(gutter_family, FontWeight::BOLD, FontStyle::Normal);
        let line_h = gutter_px * LINE_HEIGHT as f32;

        let sel = g.selection;
        let lit_row = |row: u32| -> bool {
            match sel.kind {
                SelectionKind::Rows => {
                    let (a, b) = sel.row_range(rows);
                    row >= a && row <= b
                }
                SelectionKind::Cols => false,
                SelectionKind::All => row < m.sheet_rows(),
                SelectionKind::Cells => {
                    if sel.is_single_cell() {
                        if let Some(mr) = merge_in_sheet(g, sel.anchor.0, sel.anchor.1) {
                            row >= mr.row && row < mr.row + mr.rows
                        } else {
                            row == sel.anchor.0
                        }
                    } else {
                        let (a, b) = sel.row_range(rows);
                        row >= a && row <= b
                    }
                }
            }
        };
        let lit_col = |col: u32| -> bool {
            match sel.kind {
                SelectionKind::Cols => {
                    let (a, b) = sel.col_range(cols);
                    col >= a && col <= b
                }
                SelectionKind::Rows => false,
                SelectionKind::All => col < m.sheet_cols(),
                SelectionKind::Cells => {
                    if sel.is_single_cell() {
                        if let Some(mr) = merge_in_sheet(g, sel.anchor.0, sel.anchor.1) {
                            col >= mr.col && col < mr.col + mr.cols
                        } else {
                            col == sel.anchor.1
                        }
                    } else {
                        let (a, b) = sel.col_range(cols);
                        col >= a && col <= b
                    }
                }
            }
        };

        // 列头条目：冻结列与可滚动列各自裁切到自己的条带（滚动列不压到冻结列表头上）
        let mut col_frozen: Vec<(u32, f32, f32)> = Vec::new();
        for c in 0..frz_c {
            if m.hidden_cols.contains(&c) {
                continue;
            }
            let x = ox + (m.col_offsets[c as usize] * z as f64) as f32;
            col_frozen.push((c, x, m.col_w(c) as f32 * z));
        }
        let mut col_entries: Vec<(u32, f32, f32)> = Vec::new();
        for c in mc0..=mc1 {
            if c < frz_c || m.hidden_cols.contains(&c) {
                continue;
            }
            let x = ox + ((m.col_offsets[c as usize] - g.scroll_x) * (z as f64)) as f32;
            col_entries.push((c, x, m.col_w(c) as f32 * z));
        }
        let mut paint_col_entries = |window: &mut Window,
                                 entries: Vec<(u32, f32, f32)>,
                                 x0: f32,
                                 x1: f32| {
            if x1 <= x0 {
                return;
            }
            let col_mask = ContentMask {
                bounds: Bounds {
                    origin: point(px(x0), px(col_band_y)),
                    size: size(px(x1 - x0), px(col_band_h)),
                },
            };
            window.with_content_mask(Some(col_mask), |window| {
                for (c, x, w) in entries {
                    if x + w - 1.0 < x0 || x >= x1 {
                        continue;
                    }
                    fill_rect(window, x + w - 1.0, col_band_y, 1.0, col_band_h, gl);
                    let lit = lit_col(c);
                    if lit {
                        fill_rect(window, x, col_band_y, w, col_band_h - 1.0, theme::gutter_tint());
                    }
                    let label = column_label(c);
                    paint_gutter_label(
                        window,
                        cx,
                        &label,
                        x + (w - 1.0) / 2.0,
                        col_band_y + col_band_h / 2.0,
                        line_h,
                        gutter_px,
                        if lit { &gutter_font_bold } else { &gutter_font },
                        if lit { accent } else { muted_fg },
                    );
                }
            });
        };
        let frozen_right = (ox + fw).min(right);
        paint_col_entries(window, col_frozen, ox, frozen_right);
        paint_col_entries(window, col_entries, frozen_right, right);

        // 自动筛选生效时，筛选范围内（不含表头行）的行号用蓝色（FILTERED_INK #0000FF）
        let filtered_ink: Hsla = rgb(0x0000ff).into();
        let row_filtered = |row: u32| -> bool {
            g.filtering
                && g.auto_filter
                    .as_ref()
                    .is_some_and(|f| row > f.row && row < f.row + f.rows)
        };
        // 行头条目：冻结行与可滚动行同理，各自裁切到自己的条带
        let mut row_frozen: Vec<(u32, f32, f32)> = Vec::new();
        for r in 0..frz_r {
            if m.hidden_rows.contains(&r) {
                continue;
            }
            let y = oy + (m.row_offsets[r as usize] * z as f64) as f32;
            row_frozen.push((r, y, m.row_h(r) as f32 * z));
        }
        let mut row_entries: Vec<(u32, f32, f32)> = Vec::new();
        for r in mr0..=mr1 {
            if r < frz_r || m.hidden_rows.contains(&r) {
                continue;
            }
            let y = oy + ((m.row_offsets[r as usize] - g.scroll_y) * (z as f64)) as f32;
            row_entries.push((r, y, m.row_h(r) as f32 * z));
        }
        let mut paint_row_entries = |window: &mut Window,
                                 entries: Vec<(u32, f32, f32)>,
                                 y0: f32,
                                 y1: f32| {
            if y1 <= y0 {
                return;
            }
            let row_mask = ContentMask {
                bounds: Bounds {
                    origin: point(px(row_band_x), px(y0)),
                    size: size(px(row_band_w), px(y1 - y0)),
                },
            };
            window.with_content_mask(Some(row_mask), |window| {
                for (r, y, h) in entries {
                    if y + h - 1.0 < y0 || y >= y1 {
                        continue;
                    }
                    fill_rect(window, row_band_x, y + h - 1.0, row_band_w, 1.0, gl);
                    let lit = lit_row(r);
                    if lit {
                        fill_rect(window, row_band_x, y, row_band_w - 1.0, h, theme::gutter_tint());
                    }
                    let label = (r + 1).to_string();
                    paint_gutter_label(
                        window,
                        cx,
                        &label,
                        row_band_x + (row_band_w - 1.0) / 2.0,
                        y + h / 2.0,
                        line_h,
                        gutter_px,
                        if lit { &gutter_font_bold } else { &gutter_font },
                        if lit {
                            accent
                        } else if row_filtered(r) {
                            filtered_ink
                        } else {
                            muted_fg
                        },
                    );
                }
            });
        };
        let frozen_bottom = (oy + fh).min(bottom);
        paint_row_entries(window, row_frozen, oy, frozen_bottom);
        paint_row_entries(window, row_entries, frozen_bottom, bottom);
        paint_outline_chrome(
            window, cx, g, left, top, header_w, header_h, row_gutter, col_gutter, right, bottom,
        );
    }

    // 冻结线（Excel 的 #9B9B9B）：贯穿表头，位于滚动区首像素（SheetLens 同）
    let freeze_line = rgb(0x9b9b9b);
    if frz_c > 0 && fw > 0.0 {
        fill_rect(window, ox + fw, top, 1.0, bottom - top, freeze_line);
    }
    if frz_r > 0 && fh > 0.0 {
        fill_rect(window, left, oy + fh, right_edge - left, 1.0, freeze_line);
    }

    // 竖向滚动条由覆盖层组件（ui/panels/scrollbar.rs::render_grid_vertical）绘制，
    // 位于画布之上并直接接收鼠标事件，避免点击穿透到单元格。
}

/// 拆分窗格：四个窗格各有自己的滚动带，每个窗格连同它自己的行/列表头一起裁切绘制，
/// 中间 3px #D3D3D3 分隔条贯穿包括表头在内的整个画布（对应 SheetLens splitPanes）。
#[derive(Clone, Copy)]
struct SplitPane {
    clip: RectF,
    frame_x: f32,
    frame_y: f32,
    ox: f32,
    oy: f32,
    view_w: f32,
    view_h: f32,
    scroll_x: f64,
    scroll_y: f64,
    col_first: u32,
    col_last: u32,
    row_first: u32,
    row_last: u32,
}

fn paint_split(
    bounds: Bounds<Pixels>,
    g: &GridPaint,
    split: SplitView,
    window: &mut Window,
    cx: &mut App,
) {
    let m = &g.metrics;
    let z = g.zoom as f32;
    let z64 = g.zoom;
    let left = bounds.origin.x.as_f32();
    let top = bounds.origin.y.as_f32();
    let cw = bounds.size.width.as_f32();
    let ch = bounds.size.height.as_f32();
    let show_headings = g.show_headings;
    let row_gutter = if show_headings { g.outline.row_gutter() * z } else { 0.0 };
    let col_gutter = if show_headings { g.outline.col_gutter() * z } else { 0.0 };
    let header_h = if show_headings {
        COL_HEADER_H as f32 * z + col_gutter
    } else {
        0.0
    };
    let has_x = split.x_doc > 0.001;
    let has_y = split.y_doc > 0.001;
    // 行头宽度按最靠下窗格可见的最大行号估算（全局一致）
    let body_h_doc = ((ch - header_h) / z).max(1.0) as f64;
    let last_est = index_at(&m.row_offsets, split.v_bottom.max(split.v_top) + body_h_doc) as u32;
    let header_w = if show_headings {
        row_header_width((last_est + 1).min(m.sheet_rows())) as f32 * z + row_gutter
    } else {
        0.0
    };
    let split_x = if has_x {
        (header_w + (split.x_doc * z64) as f32).clamp(header_w + 1.0, (cw - 3.0).max(header_w + 1.0))
    } else {
        0.0
    };
    let split_y = if has_y {
        (header_h + (split.y_doc * z64) as f32).clamp(header_h + 1.0, (ch - 3.0).max(header_h + 1.0))
    } else {
        0.0
    };
    let bar = 3.0f32;
    let right_x = split_x + bar;
    let bottom_y = split_y + bar;
    let rows = m.rows();
    let cols = m.cols();

    let mut specs: Vec<(RectF, f32, f32, f32, f32, f32, f32, f64, f64)> = Vec::new();
    // (clip_rel, frame_x, frame_y, ox_rel, oy_rel, view_w, view_h, scroll_x, scroll_y)
    if has_x && has_y {
        specs.push((
            RectF { x0: 0.0, y0: 0.0, x1: split_x, y1: split_y },
            0.0, 0.0, header_w, header_h, split_x, split_y, split.h_left, split.v_top,
        ));
        specs.push((
            RectF { x0: right_x, y0: 0.0, x1: cw, y1: split_y },
            right_x - header_w, 0.0, right_x, header_h, cw - (right_x - header_w), split_y,
            split.h_right, split.v_top,
        ));
        specs.push((
            RectF { x0: 0.0, y0: bottom_y, x1: split_x, y1: ch },
            0.0, bottom_y - header_h, header_w, bottom_y, split_x, ch - (bottom_y - header_h),
            split.h_left, split.v_bottom,
        ));
        specs.push((
            RectF { x0: right_x, y0: bottom_y, x1: cw, y1: ch },
            right_x - header_w, bottom_y - header_h, right_x, bottom_y,
            cw - (right_x - header_w), ch - (bottom_y - header_h), split.h_right, split.v_bottom,
        ));
    } else if has_x {
        specs.push((
            RectF { x0: 0.0, y0: 0.0, x1: split_x, y1: ch },
            0.0, 0.0, header_w, header_h, split_x, ch, split.h_left, split.v_top,
        ));
        specs.push((
            RectF { x0: right_x, y0: 0.0, x1: cw, y1: ch },
            right_x - header_w, 0.0, right_x, header_h, cw - (right_x - header_w), ch,
            split.h_right, split.v_top,
        ));
    } else if has_y {
        specs.push((
            RectF { x0: 0.0, y0: 0.0, x1: cw, y1: split_y },
            0.0, 0.0, header_w, header_h, cw, split_y, split.h_left, split.v_top,
        ));
        specs.push((
            RectF { x0: 0.0, y0: bottom_y, x1: cw, y1: ch },
            0.0, bottom_y - header_h, header_w, bottom_y, cw, ch - (bottom_y - header_h),
            split.h_left, split.v_bottom,
        ));
    }

    let mut panes: Vec<(SplitPane, Pane)> = Vec::new();
    for (clip_rel, frame_x, frame_y, ox_rel, oy_rel, view_w, view_h, scroll_x, scroll_y) in specs {
        let clip = RectF {
            x0: left + clip_rel.x0,
            y0: top + clip_rel.y0,
            x1: left + clip_rel.x1,
            y1: top + clip_rel.y1,
        };
        let ox = left + ox_rel;
        let oy = top + oy_rel;
        let body_w = ((clip.x1 - ox) / z).max(1.0) as f64;
        let body_h = ((clip.y1 - oy) / z).max(1.0) as f64;
        let col_first = index_at(&m.col_offsets, scroll_x.max(0.0))
            .min(cols.saturating_sub(1) as usize) as u32;
        let col_last = index_at(&m.col_offsets, scroll_x.max(0.0) + body_w - 0.001)
            .max(col_first as usize)
            .min(cols.saturating_sub(1) as usize) as u32;
        let row_first = index_at(&m.row_offsets, scroll_y.max(0.0))
            .min(rows.saturating_sub(1) as usize) as u32;
        let row_last = index_at(&m.row_offsets, scroll_y.max(0.0) + body_h - 0.001)
            .max(row_first as usize)
            .min(rows.saturating_sub(1) as usize) as u32;
        let pane = Pane {
            rect: RectF {
                x0: clip.x0,
                y0: clip.y0,
                x1: clip.x1,
                y1: clip.y1,
            },
            row_first,
            row_last,
            col_first,
            col_last,
            scroll_x,
            scroll_y,
            ox,
            oy,
            col_floor: 0,
        };
        panes.push((
            SplitPane {
                clip,
                frame_x,
                frame_y,
                ox,
                oy,
                view_w,
                view_h,
                scroll_x,
                scroll_y,
                col_first,
                col_last,
                row_first,
                row_last,
            },
            pane,
        ));
    }

    for (_, pane) in &panes {
        paint_pane(window, cx, g, pane, z);
    }
    if show_headings {
        for (sp, _) in &panes {
            paint_split_headers(window, cx, g, sp, left, top, header_w, header_h, z);
        }
    }
    // 拆分隔条：贯穿表头与格子的 3px 灰条
    let bar_color = rgb(0xd3d3d3);
    if has_x {
        fill_rect(window, left + split_x, top, bar, ch, bar_color);
    }
    if has_y {
        fill_rect(window, left, top + split_y, cw, bar, bar_color);
    }

    // 拆分窗格竖向滚动条：右侧各滚动带一条（组件：ui/panels/scrollbar.rs）
    let sb_w = 14.0f32;
    let sb_x = left + cw - sb_w;
    let paint_split_vbar =
        |window: &mut Window, band_y: f32, band_h: f32, view_doc: f64, scroll: f64| {
            if band_h <= 1.0 {
                return;
            }
            crate::ui::panels::scrollbar::paint_split_vertical(
                window,
                sb_x,
                top + band_y,
                band_h,
                view_doc,
                m.grid_height(),
                scroll,
            );
        };
    if has_y {
        // 上带可见体高 = 上带高 - 表头高；下带没有表头，可见体高 = ch - bottom_y（与 split_vbars 一致）。
        let top_view = ((split_y - header_h).max(1.0) as f64 / z64).max(1.0);
        let bottom_view = ((ch - bottom_y).max(1.0) as f64 / z64).max(1.0);
        paint_split_vbar(window, 0.0, split_y, top_view, split.v_top);
        paint_split_vbar(window, split_y, ch - split_y, bottom_view, split.v_bottom);
    } else {
        let full_view = ((ch - header_h).max(1.0) as f64 / z64).max(1.0);
        paint_split_vbar(window, 0.0, ch, full_view, split.v_top);
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_split_headers(
    window: &mut Window,
    cx: &mut App,
    g: &GridPaint,
    sp: &SplitPane,
    left: f32,
    top: f32,
    header_w: f32,
    header_h: f32,
    z: f32,
) {
    let m = &g.metrics;
    let muted = theme::muted();
    let gl = theme::gridline();
    let muted_fg: Hsla = theme::muted_foreground().into();
    let accent: Hsla = theme::selection_ink().into();
    let gutter_px = (GUTTER_FONT_PX * z).max(1.0);
    let gutter_family = mapped_family(m.layout.font_family.as_deref());
    let gutter_font = font_with(gutter_family.clone(), FontWeight::NORMAL, FontStyle::Normal);
    let gutter_font_bold = font_with(gutter_family, FontWeight::BOLD, FontStyle::Normal);
    let line_h = gutter_px * LINE_HEIGHT as f32;
    let sel = g.selection;
    let rows = m.rows();
    let cols = m.cols();
    let lit_row = |row: u32| -> bool {
        match sel.kind {
            SelectionKind::Rows => {
                let (a, b) = sel.row_range(rows);
                row >= a && row <= b
            }
            SelectionKind::Cols => false,
            SelectionKind::All => row < m.sheet_rows(),
            SelectionKind::Cells => {
                if sel.is_single_cell() {
                    if let Some(mr) = merge_in_sheet(g, sel.anchor.0, sel.anchor.1) {
                        row >= mr.row && row < mr.row + mr.rows
                    } else {
                        row == sel.anchor.0
                    }
                } else {
                    let (a, b) = sel.row_range(rows);
                    row >= a && row <= b
                }
            }
        }
    };
    let lit_col = |col: u32| -> bool {
        match sel.kind {
            SelectionKind::Cols => {
                let (a, b) = sel.col_range(cols);
                col >= a && col <= b
            }
            SelectionKind::Rows => false,
            SelectionKind::All => col < m.sheet_cols(),
            SelectionKind::Cells => {
                if sel.is_single_cell() {
                    if let Some(mr) = merge_in_sheet(g, sel.anchor.0, sel.anchor.1) {
                        col >= mr.col && col < mr.col + mr.cols
                    } else {
                        col == sel.anchor.1
                    }
                } else {
                    let (a, b) = sel.col_range(cols);
                    col >= a && col <= b
                }
            }
        }
    };
    let filtered_ink: Hsla = rgb(0x0000ff).into();
    let row_filtered = |row: u32| -> bool {
        g.filtering
            && g.auto_filter
                .as_ref()
                .is_some_and(|f| row > f.row && row < f.row + f.rows)
    };

    let clip_mask = ContentMask {
        bounds: Bounds {
            origin: point(px(sp.clip.x0), px(sp.clip.y0)),
            size: size(
                px((sp.clip.x1 - sp.clip.x0).max(0.0)),
                px((sp.clip.y1 - sp.clip.y0).max(0.0)),
            ),
        },
    };
    let frame_x = left + sp.frame_x;
    let frame_y = top + sp.frame_y;
    let ox = sp.ox;
    let oy = sp.oy;
    let view_right = frame_x + sp.view_w;
    let view_bottom = frame_y + sp.view_h;
    let col_band_w = (view_right - ox).max(0.0);
    let row_band_h = (view_bottom - oy).max(0.0);
    window.with_content_mask(Some(clip_mask), |window| {
        fill_rect(window, frame_x, frame_y, header_w, header_h, muted);
        fill_rect(window, ox, frame_y, col_band_w, header_h, muted);
        fill_rect(window, frame_x, oy, header_w, row_band_h, muted);
        fill_rect(window, ox - 1.0, frame_y, 1.0, sp.view_h, gl);
        fill_rect(window, frame_x, oy - 1.0, sp.view_w, 1.0, gl);

        // 列标题
        let col_mask = ContentMask {
            bounds: Bounds {
                origin: point(px(ox), px(frame_y)),
                size: size(px(col_band_w.max(0.0)), px(header_h)),
            },
        };
        window.with_content_mask(Some(col_mask), |window| {
            for c in sp.col_first..=sp.col_last {
                if m.hidden_cols.contains(&c) {
                    continue;
                }
                let x = ox + ((m.col_offsets[c as usize] - sp.scroll_x) * z as f64) as f32;
                let w = m.col_w(c) as f32 * z;
                if x + w - 1.0 < ox || x >= view_right {
                    continue;
                }
                fill_rect(window, x + w - 1.0, frame_y, 1.0, header_h, gl);
                let lit = lit_col(c);
                if lit {
                    fill_rect(window, x, frame_y, w, header_h - 1.0, theme::gutter_tint());
                }
                paint_gutter_label(
                    window,
                    cx,
                    &column_label(c),
                    x + (w - 1.0) / 2.0,
                    frame_y + header_h / 2.0,
                    line_h,
                    gutter_px,
                    if lit { &gutter_font_bold } else { &gutter_font },
                    if lit { accent } else { muted_fg },
                );
            }
        });
        // 行标题
        let row_mask = ContentMask {
            bounds: Bounds {
                origin: point(px(frame_x), px(oy)),
                size: size(px(header_w), px(row_band_h.max(0.0))),
            },
        };
        window.with_content_mask(Some(row_mask), |window| {
            for r in sp.row_first..=sp.row_last {
                if m.hidden_rows.contains(&r) {
                    continue;
                }
                let y = oy + ((m.row_offsets[r as usize] - sp.scroll_y) * z as f64) as f32;
                let h = m.row_h(r) as f32 * z;
                if y + h - 1.0 < oy || y >= view_bottom {
                    continue;
                }
                fill_rect(window, frame_x, y + h - 1.0, header_w, 1.0, gl);
                let lit = lit_row(r);
                if lit {
                    fill_rect(window, frame_x, y, header_w - 1.0, h, theme::gutter_tint());
                }
                let label = (r + 1).to_string();
                paint_gutter_label(
                    window,
                    cx,
                    &label,
                    frame_x + (header_w - 1.0) / 2.0,
                    y + h / 2.0,
                    line_h,
                    gutter_px,
                    if lit { &gutter_font_bold } else { &gutter_font },
                    if lit {
                        accent
                    } else if row_filtered(r) {
                        filtered_ink
                    } else {
                        muted_fg
                    },
                );
            }
        });
    });
}
/// 工作表行/列标题带里的分级显示沟槽：每条分级 16px 条带、括号线、汇总行/列上的
/// +/- 按钮，和左上角按层级显示按钮（SheetLens paintOutlineGutter / paintRowGroup /
/// paintColGroup / paintOutlineButton / paintLevelButton）。
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_outline_chrome(
    window: &mut Window,
    cx: &mut App,
    g: &GridPaint,
    left: f32,
    top: f32,
    header_w: f32,
    header_h: f32,
    row_gutter: f32,
    col_gutter: f32,
    right: f32,
    bottom: f32,
) {
    let outline = &g.outline;
    if outline.rows.is_none() && outline.cols.is_none() {
        return;
    }
    let m = &g.metrics;
    let z = g.zoom as f32;
    let z64 = g.zoom;
    let ox = left + header_w;
    let oy = top + header_h;
    let strip_w = super::model::OUTLINE_STRIP_W * z;
    let pad = super::model::OUTLINE_PAD * z;
    let line_color = rgb(0xababab);
    let face = rgb(0xe4e4e4);
    let border = rgb(0x828790);
    let ink = rgb(0x646464);
    let row_band_x = left + row_gutter;
    let row_band_w = (header_w - row_gutter).max(0.0);
    let col_band_y = top + col_gutter;
    let col_band_h = (header_h - col_gutter).max(0.0);
    let frz_r = g.frozen_rows.min(m.rows()) as usize;
    let frz_c = g.frozen_cols.min(m.cols()) as usize;
    let frozen_w = (m.col_offsets[frz_c] * z64) as f32;
    let frozen_h = (m.row_offsets[frz_r] * z64) as f32;
    let frozen_right = (ox + frozen_w).min(right);
    let frozen_bottom = (oy + frozen_h).min(bottom);
    let main_left = if frz_c > 0 { frozen_right } else { ox };
    let main_top = if frz_r > 0 { frozen_bottom } else { oy };

    let with_clip = |window: &mut Window,
                     x0: f32,
                     y0: f32,
                     x1: f32,
                     y1: f32,
                     f: &mut dyn FnMut(&mut Window)| {
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let mask = ContentMask {
            bounds: Bounds {
                origin: point(px(x0), px(y0)),
                size: size(px(x1 - x0), px(y1 - y0)),
            },
        };
        window.with_content_mask(Some(mask), f);
    };

    let row_y = |row: u32| -> Option<f32> {
        if row >= m.sheet_rows() || m.hidden_rows.contains(&row) {
            return None;
        }
        let frz = g.frozen_rows;
        let y = if row < frz {
            oy + (m.row_offsets[row as usize] * z64) as f32
        } else {
            oy + ((m.row_offsets[row as usize] - g.scroll_y) * z64) as f32
        };
        Some(y)
    };
    let col_x = |col: u32| -> Option<f32> {
        if col >= m.sheet_cols() || m.hidden_cols.contains(&col) {
            return None;
        }
        let frz = g.frozen_cols;
        let x = if col < frz {
            ox + (m.col_offsets[col as usize] * z64) as f32
        } else {
            ox + ((m.col_offsets[col as usize] - g.scroll_x) * z64) as f32
        };
        Some(x)
    };

    let outline_button = |window: &mut Window, x: f32, y: f32, size: f32, open: bool| {
        if size < 6.0 {
            return;
        }
        fill_rect(window, x, y, size, size, face);
        let bw = 1.0f32;
        fill_rect(window, x, y, size, bw, border);
        fill_rect(window, x, y + size - bw, size, bw, border);
        fill_rect(window, x, y, bw, size, border);
        fill_rect(window, x + size - bw, y, bw, size, border);
        let c = size / 2.0;
        let arm = (size / 6.0).max(2.0);
        let th = (size / 8.0).max(1.0);
        fill_rect(window, x + c - arm, y + c - th / 2.0, arm * 2.0, th, ink);
        if !open {
            fill_rect(window, x + c - th / 2.0, y + c - arm, th, arm * 2.0, ink);
        }
    };

    if let Some(rows) = &outline.rows {
        if rows.strips > 0 {
            let mut buttons: std::collections::HashSet<u32> = std::collections::HashSet::new();
            for group in &rows.groups {
                if group.summary < m.sheet_rows() && !m.hidden_rows.contains(&group.summary) {
                    buttons.insert(group.summary);
                }
            }
            for group in &rows.groups {
                let open = (group.from..=group.to).any(|r| {
                    r < m.sheet_rows() && !m.hidden_rows.contains(&r)
                });
                let line_x = left + pad + 5.0 * z + (group.level.saturating_sub(1)) as f32 * strip_w;
                let summary_after = rows.summary_after;
                let draw_bracket = |window: &mut Window,
                                    last: u32,
                                    y1: f32,
                                    y2: f32| {
                    let y2 = y2 + (m.row_h(last) * z64) as f32;
                    fill_rect(window, line_x, y1, 1.0, y2 - y1, line_color);
                    if summary_after {
                        fill_rect(window, line_x, y1, 4.0 * z, 1.0, line_color);
                    } else {
                        fill_rect(window, line_x, y2 - 1.0, 4.0 * z, 1.0, line_color);
                    }
                };
                // 括号线只属于明细行：汇总行/按钮滚出可见区时仍按可见部分画（与 Excel 一致）。
                if open {
                    let first = (group.from..=group.to)
                        .find(|r| *r < m.sheet_rows() && !m.hidden_rows.contains(r));
                    let last = (group.from..=group.to)
                        .rev()
                        .find(|r| *r < m.sheet_rows() && !m.hidden_rows.contains(r));
                    if let (Some(first), Some(last)) = (first, last) {
                        if let (Some(y1), Some(y2)) = (row_y(first), row_y(last)) {
                            if frz_r > 0 && (first as usize) < frz_r {
                                with_clip(window, left, oy, left + row_gutter.max(1.0), frozen_bottom, &mut |window| {
                                    draw_bracket(window, last, y1, y2);
                                });
                            }
                            if frz_r == 0 || (last as usize) >= frz_r {
                                with_clip(window, left, main_top, left + row_gutter.max(1.0), bottom, &mut |window| {
                                    draw_bracket(window, last, y1, y2);
                                });
                            }
                        }
                    }
                }
                // +/- 按钮只画在汇总行所在的窗格内；滚出可见区自然被裁剪。
                if let Some(sy) = row_y(group.summary) {
                    let row_h_px = (m.row_h(group.summary) * z64) as f32;
                    let (ry0, ry1) = if frz_r > 0 && (group.summary as usize) < frz_r {
                        (oy, frozen_bottom)
                    } else {
                        (main_top, bottom)
                    };
                    if sy + row_h_px > ry0 && sy < ry1 {
                        let size = strip_w.min(row_h_px).max(0.0);
                        let strip_start =
                            left + pad + (group.level.saturating_sub(1)) as f32 * strip_w;
                        let bx = strip_start + (strip_w - size) / 2.0;
                        let by = sy + (row_h_px - size) / 2.0;
                        with_clip(window, left, ry0, left + row_gutter.max(1.0), ry1, &mut |window| {
                            outline_button(window, bx, by, size, open);
                        });
                    }
                }
            }
            // 层级小圆点：按冻结/主窗格裁剪，避免滚到冻结带下的列/行在边界外漏点。
            let draw_row_dots = |window: &mut Window, frozen: bool| {
                for (row, level) in &rows.levels {
                    if *level >= rows.strips
                        || m.hidden_rows.contains(row)
                        || buttons.contains(row)
                        || *row >= m.sheet_rows()
                    {
                        continue;
                    }
                    if frz_r > 0 && ((*row as usize) < frz_r) != frozen {
                        continue;
                    }
                    if frz_r == 0 && frozen {
                        continue;
                    }
                    if let Some(y) = row_y(*row) {
                        let row_h_px = (m.row_h(*row) * z64) as f32;
                        let x = left + pad + 5.0 * z + (*level as f32) * strip_w;
                        let cy = y + row_h_px / 2.0;
                        fill_rect(window, x, cy - 1.0, 2.0, 2.0, line_color);
                    }
                }
            };
            if frz_r > 0 && frozen_bottom > oy {
                with_clip(window, left, oy, left + row_gutter.max(1.0), frozen_bottom, &mut |window| {
                    draw_row_dots(window, true);
                });
            }
            if bottom > main_top {
                with_clip(window, left, main_top, left + row_gutter.max(1.0), bottom, &mut |window| {
                    draw_row_dots(window, false);
                });
            }
            // 左上角行层级按钮
            let gutter_font = font_with(
                mapped_family(m.layout.font_family.as_deref()),
                FontWeight::NORMAL,
                FontStyle::Normal,
            );
            for index in 0..rows.strips {
                let size = strip_w.min(col_band_h).max(0.0);
                if size < 6.0 {
                    continue;
                }
                let bx = left + pad + index as f32 * strip_w;
                let by = col_band_y + (col_band_h - size) / 2.0;
                fill_rect(window, bx, by, size, size, face);
                let bw = 1.0f32;
                fill_rect(window, bx, by, size, bw, border);
                fill_rect(window, bx, by + size - bw, size, bw, border);
                fill_rect(window, bx, by, bw, size, border);
                fill_rect(window, bx + size - bw, by, bw, size, border);
                paint_gutter_label(
                    window,
                    cx,
                    &(index + 1).to_string(),
                    bx + size / 2.0,
                    by + size / 2.0,
                    size,
                    (size * 0.55).max(8.0),
                    &gutter_font,
                    ink.into(),
                );
            }
        }
    }

    if let Some(cols) = &outline.cols {
        if cols.strips > 0 {
            let mut buttons: std::collections::HashSet<u32> = std::collections::HashSet::new();
            for group in &cols.groups {
                if group.summary < m.sheet_cols() && !m.hidden_cols.contains(&group.summary) {
                    buttons.insert(group.summary);
                }
            }
            for group in &cols.groups {
                let open = (group.from..=group.to).any(|c| {
                    c < m.sheet_cols() && !m.hidden_cols.contains(&c)
                });
                let line_y = top + pad + 5.0 * z + (group.level.saturating_sub(1)) as f32 * strip_w;
                let summary_after = cols.summary_after;
                let draw_bracket = |window: &mut Window, last: u32, x1: f32, x2: f32| {
                    let x2 = x2 + (m.col_w(last) * z64) as f32;
                    fill_rect(window, x1, line_y, x2 - x1, 1.0, line_color);
                    if summary_after {
                        fill_rect(window, x1, line_y, 1.0, 4.0 * z, line_color);
                    } else {
                        fill_rect(window, x2 - 1.0, line_y, 1.0, 4.0 * z, line_color);
                    }
                };
                if open {
                    let first = (group.from..=group.to)
                        .find(|c| *c < m.sheet_cols() && !m.hidden_cols.contains(c));
                    let last = (group.from..=group.to)
                        .rev()
                        .find(|c| *c < m.sheet_cols() && !m.hidden_cols.contains(c));
                    if let (Some(first), Some(last)) = (first, last) {
                        if let (Some(x1), Some(x2)) = (col_x(first), col_x(last)) {
                            if frz_c > 0 && (first as usize) < frz_c {
                                with_clip(window, ox, top, frozen_right, oy, &mut |window| {
                                    draw_bracket(window, last, x1, x2);
                                });
                            }
                            if frz_c == 0 || (last as usize) >= frz_c {
                                with_clip(window, main_left, top, right, oy, &mut |window| {
                                    draw_bracket(window, last, x1, x2);
                                });
                            }
                        }
                    }
                }
                if let Some(sx) = col_x(group.summary) {
                    let col_w_px = (m.col_w(group.summary) * z64) as f32;
                    let (cx0, cx1) = if frz_c > 0 && (group.summary as usize) < frz_c {
                        (ox, frozen_right)
                    } else {
                        (main_left, right)
                    };
                    if sx + col_w_px > cx0 && sx < cx1 {
                        let size = strip_w.min(col_w_px).max(0.0);
                        let strip_start =
                            top + pad + (group.level.saturating_sub(1)) as f32 * strip_w;
                        let bx = sx + (col_w_px - size) / 2.0;
                        let by = strip_start + (strip_w - size) / 2.0;
                        with_clip(window, cx0, top, cx1, oy, &mut |window| {
                            outline_button(window, bx, by, size, open);
                        });
                    }
                }
            }
            let draw_col_dots = |window: &mut Window, frozen: bool| {
                for (col, level) in &cols.levels {
                    if *level >= cols.strips
                        || m.hidden_cols.contains(col)
                        || buttons.contains(col)
                        || *col >= m.sheet_cols()
                    {
                        continue;
                    }
                    if frz_c > 0 && ((*col as usize) < frz_c) != frozen {
                        continue;
                    }
                    if frz_c == 0 && frozen {
                        continue;
                    }
                    if let Some(x) = col_x(*col) {
                        let col_w_px = (m.col_w(*col) * z64) as f32;
                        let y = top + pad + 5.0 * z + (*level as f32) * strip_w;
                        let cx = x + col_w_px / 2.0;
                        fill_rect(window, cx - 1.0, y, 2.0, 2.0, line_color);
                    }
                }
            };
            if frz_c > 0 && frozen_right > ox {
                with_clip(window, ox, top, frozen_right, oy, &mut |window| {
                    draw_col_dots(window, true);
                });
            }
            if right > main_left {
                with_clip(window, main_left, top, right, oy, &mut |window| {
                    draw_col_dots(window, false);
                });
            }
            // 左上角列层级按钮
            let gutter_font = font_with(
                mapped_family(m.layout.font_family.as_deref()),
                FontWeight::NORMAL,
                FontStyle::Normal,
            );
            for index in 0..cols.strips {
                let size = strip_w.min(row_band_w).max(0.0);
                if size < 6.0 {
                    continue;
                }
                let bx = row_band_x + (row_band_w - size) / 2.0;
                let by = top + pad + index as f32 * strip_w;
                fill_rect(window, bx, by, size, size, face);
                let bw = 1.0f32;
                fill_rect(window, bx, by, size, bw, border);
                fill_rect(window, bx, by + size - bw, size, bw, border);
                fill_rect(window, bx, by, bw, size, border);
                fill_rect(window, bx + size - bw, by, bw, size, border);
                paint_gutter_label(
                    window,
                    cx,
                    &(index + 1).to_string(),
                    bx + size / 2.0,
                    by + size / 2.0,
                    size,
                    (size * 0.55).max(8.0),
                    &gutter_font,
                    ink.into(),
                );
            }
        }
    }
}

/// 打印区域在文档坐标（未缩放工作表像素）里的矩形：(x0, y0, x1, y1)。
pub(super) fn print_rect_doc(m: &SheetMetrics) -> Option<(f64, f64, f64, f64)> {
    let area = m.layout.print_area?;
    if area.rows == 0 || area.cols == 0 {
        return None;
    }
    let off = |offsets: &[f64], index: usize| offsets[index.min(offsets.len().saturating_sub(1))];
    Some((
        off(&m.col_offsets, area.col as usize),
        off(&m.row_offsets, area.row as usize),
        off(&m.col_offsets, area.col as usize + area.cols as usize),
        off(&m.row_offsets, area.row as usize + area.rows as usize),
    ))
}

pub(super) const OUTSIDE_PRINT: u32 = 0xa0a0a0;
pub(super) const PAGE_BREAK_INK: u32 = 0x0000d0;
pub(super) const PAGE_NUMBER_INK: u32 = 0x969696;

/// 分页预览里每页中央的“第 N 页”水印（#969696；普通视图不画）。
pub(super) fn paint_page_watermark(
    window: &mut Window,
    cx: &mut App,
    number: u32,
    center_x: f32,
    center_y: f32,
    page_w_px: f32,
    page_h_px: f32,
    z: f32,
) {
    let label = crate::i18n::t_fmt("print.page", &[&number.to_string()]);
    let size = (104.0 * z).min(page_h_px * 0.9).max(1.0);
    if size < 2.0 {
        return;
    }
    let font = theme::font(FontWeight::NORMAL);
    let color: Hsla = rgb(PAGE_NUMBER_INK).into();
    let shape = |size_px: f32| {
        let runs = [TextRun {
            len: label.len(),
            font: font.clone(),
            color,
            ..Default::default()
        }];
        window
            .text_system()
            .shape_line(label.clone().into(), px(size_px), &runs, None)
    };
    let mut line = shape(size);
    let mut size_px = size;
    let room = page_w_px * 0.9;
    let drawn = line.width().as_f32();
    if drawn > room && drawn > 0.0 {
        size_px = (size * room / drawn).max(1.0);
        line = shape(size_px);
    }
    let line_w = line.width().as_f32();
    let line_h = size_px * 1.2;
    let _ = line.paint(
        point(px(center_x - line_w / 2.0), px(center_y - line_h / 2.0)),
        px(line_h),
        TextAlign::Left,
        None,
        window,
        cx,
    );
}

/// 分页线：自动分页为 2px 虚线（实 9 / 空 3），手动分页为 3px 实线，颜色 #0000D0。
pub(super) fn paint_page_break(
    window: &mut Window,
    vertical: bool,
    at: f32,
    from: f32,
    to: f32,
    manual: bool,
    z: f32,
    color: Rgba,
) {
    let width = if manual { 3.0 * z } else { 2.0 * z }.max(1.0);
    if to <= from {
        return;
    }
    let mut draw = |a: f32, b: f32| {
        if b <= a {
            return;
        }
        if vertical {
            fill_rect(window, at - width / 2.0, a, width, b - a, color);
        } else {
            fill_rect(window, a, at - width / 2.0, b - a, width, color);
        }
    };
    if manual {
        draw(from, to);
        return;
    }
    let on = 9.0 * z;
    let off = 3.0 * z;
    let step = (on + off).max(1.0);
    let mut pos = from;
    while pos < to {
        draw(pos, (pos + on).min(to));
        pos += step;
    }
}

pub(super) fn has_fill(m: &SheetMetrics, row: u32, col: u32) -> bool {
    if row >= m.sheet_rows() || col >= m.sheet_cols() {
        return false;
    }
    // 合并区域按锚点样式算填充（对应 SheetLens hasFill 查 mergeView.at）：
    // 否则有底色的合并格左/上边界会被相邻格画出网格线。
    let anchor = m.layout.merges.iter().find(|mr| {
        !m.hidden_rows.contains(&mr.row)
            && row >= mr.row
            && row < mr.row + mr.rows
            && col >= mr.col
            && col < mr.col + mr.cols
    });
    let (r, c) = anchor.map(|mr| (mr.row, mr.col)).unwrap_or((row, col));
    style_at(m, r, c)
        .map(|style| style.fill.is_some() || style.pattern.is_some())
        .unwrap_or(false)
}

pub(super) fn column_filled(m: &SheetMetrics, col: u32, row_from: u32, row_to: u32) -> bool {
    (row_from..=row_to).any(|row| has_fill(m, row, col))
}

pub(super) fn row_filled(m: &SheetMetrics, row: u32, col_from: u32, col_to: u32) -> bool {
    (col_from..=col_to).any(|col| has_fill(m, row, col))
}

/// 是否是 Center-Across 跨列运行里的一个格子（水平居中且未合并）。
pub(super) fn center_joinable(g: &GridPaint, row: u32, col: u32) -> bool {
    let m = &g.metrics;
    if col >= m.sheet_cols() || row >= m.sheet_rows() {
        return false;
    }
    if merge_at(g, row, col).is_some() {
        return false;
    }
    style_at(m, row, col).and_then(|style| style.horizontal) == Some("centerContinuous")
}

/// 找到 (row, col) 所在的 Center-Across 运行区间（含两端）；只有一格时返回 None。
pub(super) fn center_run_bounds(g: &GridPaint, row: u32, col: u32) -> Option<(u32, u32)> {
    if !center_joinable(g, row, col) {
        return None;
    }
    let mut start = col;
    while start > 0 && center_joinable(g, row, start - 1) && cell_text(g, row, start).is_empty() {
        start -= 1;
    }
    let mut end = start;
    while center_joinable(g, row, end + 1) && cell_text(g, row, end + 1).is_empty() {
        end += 1;
    }
    (end > start).then_some((start, end))
}

pub(super) fn paint_pane(window: &mut Window, cx: &mut App, g: &GridPaint, pane: &Pane, z: f32) {
    let m = &g.metrics;
    let (x0, y0, x1, y1) = (pane.rect.x0, pane.rect.y0, pane.rect.x1, pane.rect.y1);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let mask = ContentMask {
        bounds: Bounds {
            origin: point(px(x0), px(y0)),
            size: size(px(x1 - x0), px(y1 - y0)),
        },
    };
    window.with_content_mask(Some(mask), |window| {
        let col_x = |col: u32| {
            pane.ox + ((m.col_offsets[col as usize] - pane.scroll_x) * (z as f64)) as f32
        };
        let row_y = |row: u32| {
            pane.oy + ((m.row_offsets[row as usize] - pane.scroll_y) * (z as f64)) as f32
        };
        let z64 = z as f64;
        let doc_x = |doc: f64| pane.ox + ((doc - pane.scroll_x) * z64) as f32;
        let doc_y = |doc: f64| pane.oy + ((doc - pane.scroll_y) * z64) as f32;

        let doc_origin_x = (pane.ox as f64 - pane.scroll_x * z64) as f32;
        let doc_origin_y = (pane.oy as f64 - pane.scroll_y * z64) as f32;
        let page_break = g.view_mode == ViewMode::PageBreak;
        let page_rect = print_rect_doc(m);
        let page_px = page_rect.map(|(px0, py0, px1, py1)| {
            (doc_x(px0), doc_y(py0), doc_x(px1), doc_y(py1))
        });

        // 0. 分页预览：打印区域外铺灰（#A0A0A0），打印区域内留白
        if page_break {
            if let Some((px0, py0, px1, py1)) = page_px {
                fill_rect(window, x0, y0, x1 - x0, y1 - y0, rgb(OUTSIDE_PRINT));
                fill_rect(
                    window,
                    px0,
                    py0,
                    px1 - px0,
                    py1 - py0,
                    theme::background(),
                );
            }
        }

        // 分页预览下，单元格填充/图案只画在打印区域内（与 SheetLens fillBlock 一致）
        let clipped_fill = |cx0: f32, cy0: f32, w: f32, h: f32| -> Option<(f32, f32, f32, f32)> {
            if page_break {
                let (px0, py0, px1, py1) = page_px?;
                let ix = cx0.max(px0);
                let iy = cy0.max(py0);
                let ix1 = (cx0 + w).min(px1);
                let iy1 = (cy0 + h).min(py1);
                if ix1 > ix && iy1 > iy {
                    return Some((ix, iy, ix1 - ix, iy1 - iy));
                }
                return None;
            }
            Some((cx0, cy0, w, h))
        };

        // 2. 单元格表面：填充、数据条、边框与逐格网格线
        //    合并区域先整块绘制（锚点滚出视口时也画出可见部分），普通循环跳过被合并覆盖的格子。
        let gl = theme::gridline();
        let hair = 1.0f32;
        for mr in &g.merges {
            let last_r = mr.row + mr.rows.saturating_sub(1);
            let last_c = mr.col + mr.cols.saturating_sub(1);
            if last_r < pane.row_first
                || mr.row > pane.row_last
                || last_c < pane.col_first
                || mr.col > pane.col_last
            {
                continue;
            }
            let cx0 = col_x(mr.col);
            let cy0 = row_y(mr.row);
            let cx1 = pane.ox
                + ((m.col_offsets[(mr.col + mr.cols).min(m.cols()) as usize] - pane.scroll_x)
                    * z64) as f32;
            let cy1 = pane.oy
                + ((m.row_offsets[(mr.row + mr.rows).min(m.rows()) as usize] - pane.scroll_y)
                    * z64) as f32;
            let w = cx1 - cx0;
            let h = cy1 - cy0;
            let style = style_at(m, mr.row, mr.col);
            let mark = g.marks.get(&(mr.row, mr.col));
            if let Some(color) = mark.and_then(|hex| theme::parse_hex(hex)) {
                if let Some((fx, fy, fw, fh)) = clipped_fill(cx0, cy0, w, h) {
                    fill_rect(window, fx, fy, fw, fh, color);
                }
            } else if let Some(style) = style {
                if let Some(fill_hex) = style.fill.as_deref() {
                    if let Some(color) = theme::parse_hex(fill_hex) {
                        if let Some((fx, fy, fw, fh)) = clipped_fill(cx0, cy0, w, h) {
                            fill_rect(window, fx, fy, fw, fh, color);
                        }
                    }
                } else if let Some(pattern) = &style.pattern {
                    if let Some((fx, fy, fw, fh)) = clipped_fill(cx0, cy0, w, h) {
                        paint_pattern(window, fx, fy, fw, fh, pattern, doc_origin_x, doc_origin_y, z);
                    }
                }
            }
            let filled = style
                .map(|s| s.fill.is_some() || s.pattern.is_some())
                .unwrap_or(false);
            for rr in mr.row..=last_r {
                if m.hidden_rows.contains(&rr) {
                    continue;
                }
                let sub_y = row_y(rr);
                let sub_h = (m.row_h(rr) as f32) * z;
                for cc in mr.col..=last_c {
                    if m.hidden_cols.contains(&cc) {
                        continue;
                    }
                    let sub_x = col_x(cc);
                    let sub_w = (m.col_w(cc) as f32) * z;
                    let interior = Interior {
                        top: rr > mr.row,
                        bottom: rr < last_r,
                        left: cc > mr.col,
                        right: cc < last_c,
                    };
                    let edges = resolved_edges(m, rr, cc, 1, 1, Some(interior));
                    if g.show_grid_lines && !filled {
                        if cc == last_c
                            && edges.right.is_none()
                            && !column_filled(m, last_c + 1, mr.row, last_r)
                        {
                            fill_rect(window, sub_x + sub_w - hair, sub_y, hair, sub_h, gl);
                        }
                        if rr == last_r
                            && edges.bottom.is_none()
                            && !row_filled(m, last_r + 1, mr.col, last_c)
                        {
                            fill_rect(window, sub_x, sub_y + sub_h - hair, sub_w, hair, gl);
                        }
                    }
                    paint_edges(window, &edges, sub_x, sub_y, sub_w, sub_h);
                }
            }
            paint_diagonal(window, style, cx0, cy0, w, h, z);
            // 批注标记画在合并区右上角、位于文字之下（对应 SheetLens paintSpanSurface）
            if g.notes.contains(&(mr.row, mr.col)) {
                paint_note_mark(window, cx0, cy0, w, z);
            }
        }
        for r in pane.row_first..=pane.row_last {
            if m.hidden_rows.contains(&r) {
                continue;
            }
            for c in pane.col_first..=pane.col_last {
                if m.hidden_cols.contains(&c) {
                    continue;
                }
                if merge_at(g, r, c).is_some() {
                    continue;
                }
                // ② 普通单元格（Center-Across 运行的格子也是普通格：各自保留填充/网格线，
                // 只把运行内部的左右边框去掉，文字由后面的文字阶段在锚点整段居中绘制）
                let cx0 = col_x(c);
                let cy0 = row_y(r);
                let w = (m.col_w(c) as f32) * z;
                let h = (m.row_h(r) as f32) * z;
                let style = style_at(m, r, c);
                let mark = g.marks.get(&(r, c));
                if let Some(color) = mark.and_then(|hex| theme::parse_hex(hex)) {
                    if let Some((fx, fy, fw, fh)) = clipped_fill(cx0, cy0, w, h) {
                        fill_rect(window, fx, fy, fw, fh, color);
                    }
                } else if let Some(style) = style {
                    if let Some(fill_hex) = style.fill.as_deref() {
                        if let Some(color) = theme::parse_hex(fill_hex) {
                            if let Some((fx, fy, fw, fh)) = clipped_fill(cx0, cy0, w, h) {
                                fill_rect(window, fx, fy, fw, fh, color);
                            }
                        }
                    } else if let Some(pattern) = &style.pattern {
                        if let Some((fx, fy, fw, fh)) = clipped_fill(cx0, cy0, w, h) {
                            paint_pattern(window, fx, fy, fw, fh, pattern, doc_origin_x, doc_origin_y, z);
                        }
                    }
                }
                if let Some(bar) = g.data_bars.get(&(r, c)) {
                    paint_data_bar(window, bar, cx0, cy0, w, h);
                }
                let filled = style
                    .map(|s| s.fill.is_some() || s.pattern.is_some())
                    .unwrap_or(false);
                let interior = center_run_bounds(g, r, c).map(|(start, end)| Interior {
                    top: false,
                    bottom: false,
                    left: c > start,
                    right: c < end,
                });
                let edges = resolved_edges(m, r, c, 1, 1, interior);
                if g.show_grid_lines && !filled {
                    if edges.right.is_none() && !has_fill(m, r, c + 1) {
                        fill_rect(window, cx0 + w - hair, cy0, hair, h, gl);
                    }
                    if edges.bottom.is_none() && !has_fill(m, r + 1, c) {
                        fill_rect(window, cx0, cy0 + h - hair, w, hair, gl);
                    }
                }
                paint_edges(window, &edges, cx0, cy0, w, h);
                paint_diagonal(window, style, cx0, cy0, w, h, z);
                if g.notes.contains(&(r, c)) {
                    paint_note_mark(window, cx0, cy0, w, z);
                }
            }
        }

        // 3. 分页预览：页号水印（在填充之上、文字之下）
        if page_break {
            if let Some(pag) = &g.pagination {
                for page in &pag.pages {
                    let sx0 = doc_x(page.x0);
                    let sy0 = doc_y(page.y0);
                    let sx1 = doc_x(page.x1);
                    let sy1 = doc_y(page.y1);
                    if sx1 < x0 || sx0 > x1 || sy1 < y0 || sy0 > y1 {
                        continue;
                    }
                    paint_page_watermark(
                        window,
                        cx,
                        page.number,
                        (sx0 + sx1) / 2.0,
                        (sy0 + sy1) / 2.0,
                        sx1 - sx0,
                        sy1 - sy0,
                        z,
                    );
                }
            }
        }

        // 4. 单元格文字与批注标记：合并区域先整块绘制（含滚出视口锚点的可见部分）
        for mr in &g.merges {
            let last_r = mr.row + mr.rows.saturating_sub(1);
            let last_c = mr.col + mr.cols.saturating_sub(1);
            if last_r < pane.row_first
                || mr.row > pane.row_last
                || last_c < pane.col_first
                || mr.col > pane.col_last
            {
                continue;
            }
            let cx0 = col_x(mr.col);
            let cy0 = row_y(mr.row);
            let cx1 = pane.ox
                + ((m.col_offsets[(mr.col + mr.cols).min(m.cols()) as usize] - pane.scroll_x)
                    * z64) as f32;
            let cy1 = pane.oy
                + ((m.row_offsets[(mr.row + mr.rows).min(m.rows()) as usize] - pane.scroll_y)
                    * z64) as f32;
            let w = cx1 - cx0;
            let h = cy1 - cy0;
            // 合并格文字不溢出合并区、不画条件格式图标（对应 SheetLens paintSpanText）
            paint_cell_text(window, cx, g, mr.row, mr.col, cx0, cy0, w, h, z, None, true);
        }
        for r in pane.row_first..=pane.row_last {
            if m.hidden_rows.contains(&r) {
                continue;
            }
            // 左侧滚出视口的文字，其向右溢出的尾段仍画进可见区（对应 SheetLens spillFromLeft）
            if pane.col_first > 0 {
                let first = pane.col_first;
                let mut floor = pane.col_floor as i64 - 1;
                floor = floor.max(g.cells_origin.1 as i64 - 1);
                for mr in &m.layout.merges {
                    if mr.col < first && r >= mr.row && r < mr.row + mr.rows {
                        let last = mr.col + mr.cols - 1;
                        floor = floor.max(last.min(first - 1) as i64);
                    }
                }
                let mut col = first as i64 - 1;
                let mut spill_col = None;
                while col > floor {
                    let c = col as u32;
                    if !cell_text(g, r, c).is_empty() {
                        if !m.hidden_cols.contains(&c) {
                            spill_col = Some(c);
                        }
                        break;
                    }
                    col -= 1;
                }
                if let Some(sc) = spill_col {
                    let sx = col_x(sc);
                    let sy = row_y(r);
                    let sw = (m.col_w(sc) as f32) * z;
                    let sh = (m.row_h(r) as f32) * z;
                    let icon = g.icons.get(&(r, sc));
                    paint_cell_text(window, cx, g, r, sc, sx, sy, sw, sh, z, icon, false);
                }
            }
            for c in pane.col_first..=pane.col_last {
                if m.hidden_cols.contains(&c) {
                    continue;
                }
                if merge_at(g, r, c).is_some() {
                    continue;
                }
                if let Some((start, end)) = center_run_bounds(g, r, c) {
                    if c != start {
                        continue;
                    }
                    let cx0 = col_x(start);
                    let cx1 = pane.ox
                        + ((m.col_offsets[(end + 1).min(m.cols()) as usize] - pane.scroll_x) * z64)
                            as f32;
                    let cy0 = row_y(r);
                    let h = (m.row_h(r) as f32) * z;
                    let w = cx1 - cx0;
                    let icon = g.icons.get(&(r, start));
                    paint_cell_text(window, cx, g, r, start, cx0, cy0, w, h, z, icon, true);
                    continue;
                }
                let cx0 = col_x(c);
                let cy0 = row_y(r);
                let w = (m.col_w(c) as f32) * z;
                let h = (m.row_h(r) as f32) * z;
                let icon = g.icons.get(&(r, c));
                paint_cell_text(window, cx, g, r, c, cx0, cy0, w, h, z, icon, false);
            }
        }

        // 5. 分页预览：分页线与打印区域边框（#0000D0；普通视图没有这层标记）
        if page_break {
            if let Some((px0, py0, px1, py1)) = page_rect {
                if let Some(pag) = &g.pagination {
                    let ink = rgb(PAGE_BREAK_INK);
                    let py_top = doc_y(py0);
                    let py_bottom = doc_y(py1);
                    let px_left = doc_x(px0);
                    let px_right = doc_x(px1);
                    for line in &pag.cols {
                        let at = doc_x(line.at + if line.manual { 0.5 } else { 0.0 });
                        if at < x0 - 4.0 || at > x1 + 4.0 {
                            continue;
                        }
                        paint_page_break(
                            window, true, at, py_top, py_bottom, line.manual, z, ink,
                        );
                    }
                    for line in &pag.rows {
                        let at = doc_y(line.at + if line.manual { 0.5 } else { 0.0 });
                        if at < y0 - 4.0 || at > y1 + 4.0 {
                            continue;
                        }
                        paint_page_break(
                            window, false, at, px_left, px_right, line.manual, z, ink,
                        );
                    }
                }

                // 打印区域边框（#0000D0，与 SheetLens 实测一致）：
                // 左/上 2px 压在页面内缘，右/下 3px 紧贴页面外缘并盖住边界格线。
                let bx0 = doc_x(px0);
                let by0 = doc_y(py0);
                let bx1 = doc_x(px1);
                let by1 = doc_y(py1);
                let ink = rgb(PAGE_BREAK_INK);
                let left_t = (2.0 * z).max(1.0);
                let right_t = (3.0 * z).max(1.0);
                let bw = (bx1 - bx0).max(0.0);
                let bh = (by1 - by0).max(0.0);
                fill_rect(window, bx0, by0, bw + right_t, left_t, ink);
                fill_rect(window, bx0, by1, bw + right_t, right_t, ink);
                fill_rect(window, bx0, by0, left_t, bh + right_t, ink);
                fill_rect(window, bx1, by0, right_t, bh + right_t, ink);
            }
        }

        // 6. 焦点单元格十字（SheetLens paintFocusCross：铺在文字/页面标记之上、选区之下）
        let focus_at = g.focus_at.or(if g.focus_cell
            && g.selection.kind == SelectionKind::Cells
        {
            Some(g.selection.anchor)
        } else {
            None
        });
        if let Some((fr, fc)) = focus_at {
            {
                let wash = theme::focus_wash();
                let merge = merge_in_sheet(g, fr, fc);
                let (r0, r1) = merge
                    .map(|mr| (mr.row, mr.row + mr.rows - 1))
                    .unwrap_or((fr, fr));
                let (c0, c1) = merge
                    .map(|mr| (mr.col, mr.col + mr.cols - 1))
                    .unwrap_or((fc, fc));
                for rr in r0..=r1 {
                    if rr < pane.row_first
                        || rr > pane.row_last
                        || m.hidden_rows.contains(&rr)
                    {
                        continue;
                    }
                    fill_rect(window, x0, row_y(rr), x1 - x0, (m.row_h(rr) as f32) * z, wash);
                }
                for cc in c0..=c1 {
                    if cc < pane.col_first
                        || cc > pane.col_last
                        || m.hidden_cols.contains(&cc)
                    {
                        continue;
                    }
                    fill_rect(window, col_x(cc), y0, (m.col_w(cc) as f32) * z, y1 - y0, wash);
                }
            }
        }

        // 7. 选区
        paint_selection(window, g, pane, &col_x, &row_y, z);

        // 8. 活动格的数据验证下拉按钮（SheetLens paintOverlay）
        paint_validation_button(window, g, pane, &col_x, &row_y, z);

        // 9. Ctrl+C 复制选框（合并区撑大后的爬动虚线）
        paint_marquee(window, g, pane, &col_x, &row_y);

        // 10. 自动筛选表头按钮（SheetLens 是 DOM 叠层，这里画进画布）
        paint_filter_buttons(window, g, pane, &col_x, &row_y, z);

        // 11. 形状与图片图层（SheetLens ShapeLayer 位于画布之上）
        if !g.shapes.is_empty() {
            super::shapes::paint_shapes(
                window,
                cx,
                m,
                &g.shapes,
                &g.shape_media,
                &g.shape_offsets,
                &col_x,
                &row_y,
                z,
            );
        }
    });
}

/// Ctrl+C 复制选框：白色底衬 + 绿色 4/3 像素爬动虚线，碰到合并格向外撑大。
/// 对应 SheetLens `marquee` 与 paintOverlay 里的 copied 循环。
fn paint_marquee(
    window: &mut Window,
    g: &GridPaint,
    pane: &Pane,
    col_x: &impl Fn(u32) -> f32,
    row_y: &impl Fn(u32) -> f32,
) {
    let Some((r0, c0, r1, c1)) = g.copied else {
        return;
    };
    let m = &g.metrics;
    let mut rect = (r0, c0, r1, c1);
    for mr in &m.layout.merges {
        let (mb, mrgt) = (mr.row + mr.rows - 1, mr.col + mr.cols - 1);
        if rect.0 <= mb && mr.row <= rect.2 && rect.1 <= mrgt && mr.col <= rect.3 {
            rect.0 = rect.0.min(mr.row);
            rect.1 = rect.1.min(mr.col);
            rect.2 = rect.2.max(mb);
            rect.3 = rect.3.max(mrgt);
        }
    }
    let (r0, c0, r1, c1) = rect;
    if r1 < pane.row_first
        || r0 > pane.row_last
        || c1 < pane.col_first
        || c0 > pane.col_last
        || m.hidden_rows.contains(&r0)
        || m.hidden_rows.contains(&r1)
    {
        return;
    }
    let x = col_x(c0);
    let y = row_y(r0);
    let w = col_x(c1 + 1) - x;
    let h = row_y(r1 + 1) - y;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let ink = theme::selection_ink();
    draw_ring(window, x, y, w, h, theme::background());
    let phase = g.ants.rem_euclid(7.0);
    let mut dashed = |horizontal: bool, ox: f32, oy: f32, len: f32| {
        let mut pos = -phase;
        while pos < len {
            let a = pos.max(0.0);
            let b = (pos + 4.0).min(len);
            if b > a {
                if horizontal {
                    fill_rect(window, ox + a, oy, b - a, 2.0, ink);
                } else {
                    fill_rect(window, ox, oy + a, 2.0, b - a, ink);
                }
            }
            pos += 7.0;
        }
    };
    let t = 2.0f32;
    dashed(true, x, y, w + 1.0);
    dashed(true, x, y + h - t + 1.0, w + 1.0);
    dashed(false, x, y, h + 1.0);
    dashed(false, x + w - t + 1.0, y, h + 1.0);
}

/// 活动格若有列表验证且未隐藏下拉按钮，在格子右边界外挂一个 16×16 小方按钮。
fn paint_validation_button(
    window: &mut Window,
    g: &GridPaint,
    pane: &Pane,
    col_x: &impl Fn(u32) -> f32,
    row_y: &impl Fn(u32) -> f32,
    z: f32,
) {
    if g.selection.kind != SelectionKind::Cells {
        return;
    }
    let m = &g.metrics;
    let (ar, ac) = g.selection.anchor;
    if ar < pane.row_first
        || ar > pane.row_last
        || ac < pane.col_first
        || ac > pane.col_last
        || m.hidden_rows.contains(&ar)
        || m.hidden_cols.contains(&ac)
    {
        return;
    }
    let Some(rule) = validation_at(m, ar, ac) else {
        return;
    };
    if rule.kind != "list" || rule.hide_dropdown {
        return;
    }
    let h_doc = m.row_h(ar) as f32;
    let w = (m.col_w(ac) as f32) * z;
    let h = h_doc * z;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let size_doc = 16.0f32.min((h_doc - 2.0).max(9.0));
    let size = size_doc * z;
    let bx = col_x(ac) + w - z;
    let by = row_y(ar) + h - size - 2.0 * z;
    fill_rect(window, bx, by, size, size, theme::background());
    draw_ring(window, bx, by, size, size, theme::border());
    let cx = bx + size / 2.0;
    let cy = by + size / 2.0;
    let mut path = PathBuilder::fill();
    path.add_polygon(
        &[
            point(px(cx - 3.5 * z), px(cy - 1.5 * z)),
            point(px(cx + 3.5 * z), px(cy - 1.5 * z)),
            point(px(cx), px(cy + 2.5 * z)),
        ],
        true,
    );
    if let Ok(path) = path.build() {
        window.paint_path(path, theme::muted_foreground());
    }
}

/// 自动筛选表头右下角的下拉按钮：未筛选是倒三角，已筛选/条件筛选是漏斗。
fn paint_filter_buttons(
    window: &mut Window,
    g: &GridPaint,
    pane: &Pane,
    col_x: &impl Fn(u32) -> f32,
    row_y: &impl Fn(u32) -> f32,
    z: f32,
) {
    if g.split.is_some() {
        return;
    }
    let m = &g.metrics;
    let Some(filter) = g.auto_filter.as_ref() else {
        return;
    };
    let fr = filter.row;
    if fr < pane.row_first
        || fr > pane.row_last
        || m.hidden_rows.contains(&fr)
        || m.row_h(fr) <= 0.0
    {
        return;
    }
    let border = rgb(0xa6acb3);
    let glyph = rgb(0x656769);
    let top = rgb(0xfeffff);
    let bottom = rgb(0xeff2f7);
    for cc in filter.col..filter.col + filter.cols {
        if cc < pane.col_first || cc > pane.col_last {
            continue;
        }
        if m.hidden_cols.contains(&cc) || filter.hidden_buttons.contains(&cc) {
            continue;
        }
        let w = (m.col_w(cc) as f32) * z;
        let h = (m.row_h(fr) as f32) * z;
        if w <= 2.0 || h <= 2.0 {
            continue;
        }
        let size = (h - 2.0).min(17.0);
        if size < 2.0 {
            continue;
        }
        let bx = col_x(cc) + w - 1.0 - size;
        let by = row_y(fr) + h - 1.0 - size;
        // 1px #a6acb3 外框 + 白到浅灰蓝的纵向渐变面
        fill_rect(window, bx, by, size, size, border);
        if size > 2.0 {
            fill_rect(
                window,
                bx + 1.0,
                by + 1.0,
                size - 2.0,
                size - 2.0,
                linear_gradient(
                    180.0,
                    linear_color_stop(top, 0.0),
                    linear_color_stop(bottom, 1.0),
                ),
            );
        }
        let mut data_col = cc;
        for mr in &m.layout.merges {
            if fr >= mr.row
                && fr < mr.row + mr.rows
                && cc >= mr.col
                && cc < mr.col + mr.cols
            {
                data_col = mr.col;
                break;
            }
        }
        let active_filter =
            filter.applied.contains_key(&data_col) || filter.custom.contains(&data_col);
        let inner = (size - 2.0).max(1.0);
        let scale = inner / 15.0;
        let ox = bx + 1.0;
        let oy = by + 1.0;
        let pt = |x: f32, y: f32| point(px(ox + x * scale), px(oy + y * scale));
        let mut path = PathBuilder::fill();
        if active_filter {
            path.add_polygon(&[pt(4.5, 3.0), pt(15.0, 3.0), pt(11.0, 6.0), pt(11.0, 11.0), pt(8.0, 11.0), pt(8.0, 6.0)], true);
            path.add_polygon(&[pt(1.5, 9.0), pt(7.5, 9.0), pt(4.5, 12.0)], true);
        } else {
            path.add_polygon(&[pt(4.0, 6.0), pt(11.0, 6.0), pt(7.5, 9.5)], true);
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, glyph);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_gutter_label(
    window: &mut Window,
    cx: &mut App,
    label: &str,
    center_x: f32,
    center_y: f32,
    line_h: f32,
    font_px: f32,
    font: &Font,
    color: Hsla,
) {
    let runs = [TextRun {
        len: label.len(),
        font: font.clone(),
        color,
        ..Default::default()
    }];
    let line = window
        .text_system()
        .shape_line(label.to_owned().into(), px(font_px), &runs, None);
    let w = line.width().as_f32();
    let _ = line.paint(
        point(px(center_x - w / 2.0), px(center_y - line_h / 2.0)),
        px(line_h),
        TextAlign::Left,
        None,
        window,
        cx,
    );
}

pub(super) fn paint_selection(
    window: &mut Window,
    g: &GridPaint,
    pane: &Pane,
    col_x: &impl Fn(u32) -> f32,
    row_y: &impl Fn(u32) -> f32,
    z: f32,
) {
    let m = &g.metrics;
    let (rows, cols) = (m.rows(), m.cols());
    let (sheet_rows, sheet_cols) = (m.sheet_rows(), m.sheet_cols());
    let ink = theme::selection_ink();
    let wash = theme::selection_wash();
    let cell_rect = |r: u32, c: u32, rspan: u32, cspan: u32| -> (f32, f32, f32, f32) {
        let x = col_x(c);
        let y = row_y(r);
        let x1 = col_x((c + cspan).min(cols));
        let y1 = row_y((r + rspan).min(rows));
        (x, y, x1 - x, y1 - y)
    };
    let mut areas: Vec<Selection> = vec![g.selection];
    areas.extend(g.extra_selections.iter().copied());
    for sel in areas {
    match sel.kind {
        SelectionKind::All => {
            let (x, y, w, h) = cell_rect(0, 0, sheet_rows, sheet_cols);
            fill_rect(window, x, y, w, h, wash);
        }
        SelectionKind::Rows => {
            let (r0, r1) = sel.row_range(rows);
            let (x, _, w, _) = cell_rect(0, 0, 1, cols);
            for r in pane.row_first..=pane.row_last {
                if r < r0 || r > r1 || m.hidden_rows.contains(&r) {
                    continue;
                }
                fill_rect(window, x, row_y(r), w, m.row_h(r) as f32 * z, wash);
            }
        }
        SelectionKind::Cols => {
            let (c0, c1) = sel.col_range(cols);
            let (_, y, _, h) = cell_rect(0, 0, rows, 1);
            for c in pane.col_first..=pane.col_last {
                if c < c0 || c > c1 || m.hidden_cols.contains(&c) {
                    continue;
                }
                fill_rect(window, col_x(c), y, m.col_w(c) as f32 * z, h, wash);
            }
        }
        SelectionKind::Cells => {
            let (ar, ac) = sel.anchor;
            let single = sel.is_single_cell();
            let anchor_merge = merge_in_sheet(g, ar, ac).copied();
            if single {
                // 单个格子（或整个合并区域）只描绿框，不铺底色
                let (r0, c0, rs, cs) = anchor_merge
                    .map(|mr| (mr.row, mr.col, mr.rows, mr.cols))
                    .unwrap_or((ar, ac, 1, 1));
                let (x, y, w, h) = cell_rect(r0, c0, rs, cs);
                draw_ring(window, x, y, w, h, ink);
            } else {
                let (r0, r1) = sel.row_range(rows);
                let (c0, c1) = sel.col_range(cols);
                // 选区覆盖到的合并区域整块铺淡绿（包括活动格所在的合并区域）
                for mr in &g.merges {
                    if mr.row >= r0 && mr.row <= r1 && mr.col >= c0 && mr.col <= c1 {
                        let (x, y, w, h) = cell_rect(mr.row, mr.col, mr.rows, mr.cols);
                        fill_rect(window, x, y, w, h, wash);
                    }
                }
                for r in pane.row_first..=pane.row_last {
                    if r < r0 || r > r1 || m.hidden_rows.contains(&r) {
                        continue;
                    }
                    for c in pane.col_first..=pane.col_last {
                        if c < c0 || c > c1 || m.hidden_cols.contains(&c) {
                            continue;
                        }
                        if merge_at(g, r, c).is_some() {
                            continue;
                        }
                        // 活动格（非合并）留白只描框
                        if anchor_merge.is_none() && r == ar && c == ac {
                            continue;
                        }
                        let (x, y, w, h) = cell_rect(r, c, 1, 1);
                        fill_rect(window, x, y, w, h, wash);
                    }
                }
                let (bx, by, bw, bh) = cell_rect(r0, c0, r1 - r0 + 1, c1 - c0 + 1);
                draw_ring(window, bx, by, bw, bh, ink);
                if anchor_merge.is_none() {
                    let (ax, ay, aw, ah) = cell_rect(ar, ac, 1, 1);
                    draw_ring(window, ax, ay, aw, ah, ink);
                }
            }
        }
    }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peekpad_core::excel::{MergeRect, SheetLayout};
    use std::collections::{HashMap, HashSet};
    use std::rc::Rc;

    fn grid_with_offscreen_merge() -> GridPaint {
        let mut layout = SheetLayout::empty();
        layout.rows = 10;
        layout.cols = 20;
        layout.merges.push(MergeRect { row: 0, col: 0, rows: 2, cols: 8 });
        let metrics = SheetMetrics {
            sheet: "S".into(),
            layout,
            col_offsets: (0..=20).map(|i| i as f64 * 20.0).collect(),
            row_offsets: (0..=10).map(|i| i as f64 * 15.0).collect(),
            hidden_rows: HashSet::new(),
            hidden_cols: HashSet::new(),
            mdw: 7.0,
            default_row_h: 15.0,
            default_col_px: 20.0,
            col_width_overrides: HashMap::new(),
            row_height_overrides: HashMap::new(),
        };
        GridPaint {
            metrics: Rc::new(metrics),
            scroll_x: 400.0,
            scroll_y: 300.0,
            selection: Selection::cell(0, 0),
            cells: Vec::new(),
            cells_origin: (0, 0),
            // 可视窗口已滚到合并区域之外，快照里没有它
            merges: Vec::new(),
            zoom: 1.0,
            show_grid_lines: true,
            show_headings: true,
            frozen_rows: 0,
            frozen_cols: 0,
            notes: HashSet::new(),
            data_bars: HashMap::new(),
            icons: HashMap::new(),
            rich: HashMap::new(),
            view_mode: ViewMode::Normal,
            pagination: None,
            focus_cell: false,
            focus_at: None,
            copied: None,
            ants: 0.0,
            split: None,
            formats: HashMap::new(),
            marks: HashMap::new(),
            text_colors: HashMap::new(),
            extra_selections: Vec::new(),
            auto_filter: None,
            filtering: false,
            outline: EffectiveOutline::default(),
            shapes: Vec::new(),
            shape_media: Rc::new(HashMap::new()),
            shape_offsets: HashMap::new(),
        }
    }

    #[test]
    fn offscreen_merge_still_resolves_for_headers_and_selection() {
        let g = grid_with_offscreen_merge();
        assert!(merge_at(&g, 1, 3).is_none());
        let merge = merge_in_sheet(&g, 1, 3).expect("full sheet merge lookup");
        assert_eq!((merge.row, merge.col, merge.rows, merge.cols), (0, 0, 2, 8));
        assert!(merge_in_sheet(&g, 2, 3).is_none());
    }
}
