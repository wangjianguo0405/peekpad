//! 滚动条组件：横向工作表滚动条（GPUI 控件，对应 SheetLens SheetScrollBar.tsx 与标签行
//! trailing）+ 纵向网格滚动条（画布内绘制，对应 SheetLens CanvasGrid 的 vbar / SplitBars）。
//!
//! 横向：⋮ 宽度拖拽手柄 + ◀ 步进三角 + 轨道/滑块 + ▶ 步进三角；宽度默认占标签行 1/3。
//! 纵向：轨道 + 圆角滑块，普通模式与拆分窗格各滚动带共用同一套几何绘制。

use std::rc::Rc;
use std::cell::Cell as StdCell;

use gpui::{
    AnyElement, Bounds, Context, Div, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PathBuilder, Window, canvas, div, point, prelude::*, px, quad, rgb, size, transparent_black,
};

use crate::app::{PanelKind, Peekpad};
use crate::i18n::t;
use crate::theme;
use crate::ui::icons::icon;
use crate::ui::tooltip::hint;
use crate::views::excel;

/// 工作表横向滚动条（含 ⋮ 手柄与左右三角）。
/// `row_width` 是标签行可用宽度，用于未拖动时的默认宽度（1/3 行宽）。
pub fn render_sheet_horizontal(app: &Peekpad, row_width: f32, cx: &mut Context<Peekpad>) -> Div {
    // 横向滚动条快照：(总宽, 可视宽, scroll_x)，单位都是未缩放文档像素
    let hbar_data: Option<(f64, f64, f64)> = app.active_doc().and_then(|doc| {
        let state = doc.excel.as_ref()?;
        let m = state.metrics.as_ref()?;
        let target = excel::h_scroll_target(state, m)?;
        Some((target.total, target.view, target.scroll))
    });
    let geom: Rc<StdCell<(f32, f32)>> = app.hbar_geom.clone();
    let hbar_canvas = canvas(
        {
            let geom = geom.clone();
            move |bounds, _window, _cx| {
                geom.set((bounds.origin.x.as_f32(), bounds.size.width.as_f32()));
            }
        },
        move |bounds, _, window, _cx| {
            let Some((total, view, scroll_x)) = hbar_data else {
                return;
            };
            let w = bounds.size.width.as_f32();
            let h = bounds.size.height.as_f32();
            if total <= view || w <= 4.0 {
                return;
            }
            let thumb_len = ((w as f64 * view / total) as f32).max(24.0).min(w);
            let max_scroll = (total - view).max(1e-6);
            let ratio = (scroll_x / max_scroll).clamp(0.0, 1.0) as f32;
            let left = (w - thumb_len) * ratio;
            let thumb_h = 6.0f32;
            let thumb_bounds = Bounds {
                origin: point(
                    px(bounds.origin.x.as_f32() + left),
                    px(bounds.origin.y.as_f32() + (h - thumb_h) / 2.0),
                ),
                size: size(px(thumb_len), px(thumb_h)),
            };
            window.paint_quad(quad(
                thumb_bounds,
                px(3.0),
                theme::scrollbar_thumb(),
                px(0.0),
                transparent_black(),
                Default::default(),
            ));
        },
    )
    .size_full();

    // 滚动条宽度：默认占行宽 1/3，拖动手柄后为固定像素宽（最小 120，SheetLens sheetBarWidth）。
    let bar_width = app
        .sheet_bar_width
        .unwrap_or_else(|| (row_width / 3.0).max(96.0));
    let hbar = div()
        .id("sheet-hscroll")
        .relative()
        .w(px(bar_width))
        .min_w(px(96.0))
        .h_full()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                window.focus(&this.focus_handle, cx);
                this.hscroll_mouse_down(ev, cx);
            }),
        )
        .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _window, cx| {
            this.hscroll_mouse_move(ev, cx)
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _: &MouseUpEvent, _window, cx| this.end_drag(cx)),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(|this, _: &MouseUpEvent, _window, cx| this.end_drag(cx)),
        )
        .child(hbar_canvas);

    let grip = sheet_bar_grip(cx);

    let (can_left, can_right) = match hbar_data {
        Some((total, view, scroll_x)) => {
            let scrollable = total > view + 0.5;
            (
                scrollable && scroll_x > 0.5,
                scrollable && scroll_x < total - view - 0.5,
            )
        }
        None => (false, false),
    };

    div()
        .flex()
        .flex_shrink_0()
        .items_stretch()
        .h_full()
        .child(grip)
        .child(scroll_triangle("sheet-hscroll-left", -1, can_left, cx))
        .child(hbar)
        .child(scroll_triangle("sheet-hscroll-right", 1, can_right, cx))
}

/// 工作表横向滚动条左侧的竖向三点（⋮）拖拽手柄：按住左右拖动调整横向滚动条宽度
/// （普通模式调整唯一横条；拆分模式调整左窗格的横条，标签条让出剩余宽度）。
pub(crate) fn sheet_bar_grip(cx: &mut Context<Peekpad>) -> AnyElement {
    div()
        .id("sheet-bar-grip")
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .w(px(16.0))
        .h_full()
        .cursor_col_resize()
        .tooltip(hint(t("app.resizeSheetScrollBar")))
        .hover(|style| style.bg(theme::foreground().alpha(0.08)))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.start_panel_resize(PanelKind::SheetBar, ev.position.x.as_f32());
                cx.notify();
            }),
        )
        .child(icon(
            "ellipsis-vertical",
            12.0,
            theme::muted_foreground().alpha(0.6),
        ))
        .into_any_element()
}

/// 工作表横向滚动条一端的三角步进按钮（Excel 滚动条两端 ◀ ▶）。
fn scroll_triangle(
    id: &'static str,
    dir: i32,
    enabled: bool,
    cx: &mut Context<Peekpad>,
) -> AnyElement {
    let color = if enabled {
        theme::muted_foreground()
    } else {
        theme::muted_foreground().alpha(0.35)
    };
    let tri = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let cx_ = bounds.origin.x.as_f32() + bounds.size.width.as_f32() / 2.0;
            let cy = bounds.origin.y.as_f32() + bounds.size.height.as_f32() / 2.0;
            let mut pb = PathBuilder::fill();
            if dir < 0 {
                pb.move_to(point(px(cx_ + 2.5), px(cy - 4.5)));
                pb.line_to(point(px(cx_ + 2.5), px(cy + 4.5)));
                pb.line_to(point(px(cx_ - 3.5), px(cy)));
            } else {
                pb.move_to(point(px(cx_ - 2.5), px(cy - 4.5)));
                pb.line_to(point(px(cx_ + 3.5), px(cy)));
                pb.line_to(point(px(cx_ - 2.5), px(cy + 4.5)));
            }
            pb.close();
            if let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size_full();
    let mut button = div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .w(px(14.0))
        .h_full()
        .tooltip(hint(t(if dir < 0 { "sheetBar.scrollLeft" } else { "sheetBar.scrollRight" })))
        .child(tri);
    if enabled {
        button = button
            .hover(|style| style.bg(theme::foreground().alpha(0.08)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.hscroll_step(dir, cx);
                }),
            );
    }
    button.into_any_element()
}

/// 网格右侧纵向滚动条（作为真实覆盖层放在网格画布之上）：
/// 自带命中区域，点击/拖动不会穿透到下面的单元格；拆分模式下返回 None（拆分的滚动带在画布内画）。
pub fn render_grid_vertical(app: &Peekpad, cx: &mut Context<Peekpad>) -> Option<AnyElement> {
    let doc = app.active_doc()?;
    let state = doc.excel.as_ref()?;
    let m = state.metrics.as_ref()?;
    let vp = state.viewport_size();
    if !excel::vertical_scrollbar(state, m, vp).visible {
        return None;
    }
    let (_, view_h, _) = excel::view_size(state, m, vp);
    let grid_height = m.grid_height();
    let scroll = state.scroll_y;
    let sb_w = excel::SCROLLBAR_W as f32;
    let bar_canvas = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            paint_vertical(
                window,
                bounds.origin.x.as_f32(),
                bounds.origin.y.as_f32(),
                bounds.size.height.as_f32(),
                view_h,
                grid_height,
                scroll,
            );
        },
    )
    .size_full();
    Some(
        div()
            .id("grid-vscroll")
            .absolute()
            .top_0()
            .right_0()
            .w(px(sb_w))
            .h_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.focus_handle, cx);
                    this.vscroll_bar_mouse_down(ev, cx);
                }),
            )
            .child(bar_canvas)
            .into_any_element(),
    )
}

/// 纵向滚动条单条滚动带的滑块绘制（轨道区域已由调用方铺底）。
fn paint_vertical_thumb(
    window: &mut Window,
    sb_x: f32,
    track_top: f32,
    track_h: f32,
    view_doc: f64,
    grid_height: f64,
    scroll: f64,
) {
    if track_h <= 1.0 || grid_height <= 0.0 {
        return;
    }
    let sb_w = excel::SCROLLBAR_W as f32;
    let max_scroll = (grid_height - view_doc).max(0.0);
    let ratio = if max_scroll > 0.0 {
        (scroll / max_scroll).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let share = (view_doc / grid_height).clamp(0.04, 1.0) as f32;
    let thumb_h = (track_h * share).max(24.0).min(track_h);
    let thumb_top = track_top + (track_h - thumb_h) * ratio;
    let thumb = Bounds {
        origin: point(px(sb_x + (sb_w - 6.0) / 2.0), px(thumb_top)),
        size: size(px(6.0), px(thumb_h)),
    };
    window.paint_quad(quad(
        thumb,
        px(3.0),
        theme::scrollbar_thumb(),
        px(0.0),
        transparent_black(),
        Default::default(),
    ));
}

fn paint_scroll_triangle(window: &mut Window, cx_: f32, cy: f32, up: bool, enabled: bool) {
    let color = if enabled {
        theme::muted_foreground()
    } else {
        theme::muted_foreground().alpha(0.35)
    };
    let mut pb = PathBuilder::fill();
    if up {
        pb.move_to(point(px(cx_ - 4.5), px(cy + 3.5)));
        pb.line_to(point(px(cx_ + 4.5), px(cy + 3.5)));
        pb.line_to(point(px(cx_), px(cy - 3.5)));
    } else {
        pb.move_to(point(px(cx_ - 4.5), px(cy - 3.5)));
        pb.line_to(point(px(cx_ + 4.5), px(cy - 3.5)));
        pb.line_to(point(px(cx_), px(cy + 3.5)));
    }
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

/// 纵向滚动条（普通模式）：浅灰轨道 + 顶/底三角步进按钮 + 圆角滑块。
/// 三角占用的高度不计入滑块轨道（与 geometry::vertical_scrollbar 一致）。
pub fn paint_vertical(
    window: &mut Window,
    sb_x: f32,
    top: f32,
    height: f32,
    view_doc: f64,
    grid_height: f64,
    scroll: f64,
) {
    if height <= 1.0 || grid_height <= 0.0 {
        return;
    }
    let sb_w = excel::SCROLLBAR_W as f32;
    window.paint_quad(quad(
        Bounds {
            origin: point(px(sb_x), px(top)),
            size: size(px(sb_w), px(height)),
        },
        px(0.0),
        rgb(0xf3f3f3),
        px(0.0),
        transparent_black(),
        Default::default(),
    ));
    let arrow = if height > excel::SCROLLBAR_ARROW * 2.0 + 8.0 {
        excel::SCROLLBAR_ARROW
    } else {
        0.0
    };
    let cx_ = sb_x + sb_w / 2.0;
    let max_scroll = (grid_height - view_doc).max(0.0);
    if arrow > 0.0 {
        paint_scroll_triangle(window, cx_, top + arrow / 2.0, true, scroll > 0.5);
        paint_scroll_triangle(
            window,
            cx_,
            top + height - arrow / 2.0,
            false,
            scroll < max_scroll - 0.5,
        );
    }
    let track_top = top + arrow;
    let track_h = (height - arrow * 2.0).max(1.0);
    paint_vertical_thumb(window, sb_x, track_top, track_h, view_doc, grid_height, scroll);
}

/// 拆分窗格竖向滚动条带（SheetLens SplitBars vTop / vBottom，原生滚动条）：
/// 浅灰轨道 + 顶/底三角步进按钮 + 圆角滑块，与普通模式 `paint_vertical` 同款；带太矮时不画三角。
pub fn paint_split_vertical(
    window: &mut Window,
    sb_x: f32,
    track_top: f32,
    track_h: f32,
    view_doc: f64,
    grid_height: f64,
    scroll: f64,
) {
    if track_h <= 1.0 || grid_height <= 0.0 {
        return;
    }
    let sb_w = excel::SCROLLBAR_W as f32;
    window.paint_quad(quad(
        Bounds {
            origin: point(px(sb_x), px(track_top)),
            size: size(px(sb_w), px(track_h)),
        },
        px(0.0),
        rgb(0xf3f3f3),
        px(0.0),
        transparent_black(),
        Default::default(),
    ));
    let arrow = if track_h > excel::SCROLLBAR_ARROW * 2.0 + 8.0 {
        excel::SCROLLBAR_ARROW
    } else {
        0.0
    };
    let cx_ = sb_x + sb_w / 2.0;
    let max_scroll = (grid_height - view_doc).max(0.0);
    if arrow > 0.0 {
        paint_scroll_triangle(window, cx_, track_top + arrow / 2.0, true, scroll > 0.5);
        paint_scroll_triangle(
            window,
            cx_,
            track_top + track_h - arrow / 2.0,
            false,
            scroll < max_scroll - 0.5,
        );
    }
    let thumb_track_top = track_top + arrow;
    let thumb_track_h = (track_h - arrow * 2.0).max(1.0);
    paint_vertical_thumb(
        window,
        sb_x,
        thumb_track_top,
        thumb_track_h,
        view_doc,
        grid_height,
        scroll,
    );
}

/// 横向滚动条一端的三角步进按钮图形（拆分横条用；与 `scroll_triangle` 同形状）。
pub(crate) fn paint_h_triangle(window: &mut Window, cx_: f32, cy: f32, dir: i32, enabled: bool) {
    let color = if enabled {
        theme::muted_foreground()
    } else {
        theme::muted_foreground().alpha(0.35)
    };
    let mut pb = PathBuilder::fill();
    if dir < 0 {
        pb.move_to(point(px(cx_ + 2.5), px(cy - 4.5)));
        pb.line_to(point(px(cx_ + 2.5), px(cy + 4.5)));
        pb.line_to(point(px(cx_ - 3.5), px(cy)));
    } else {
        pb.move_to(point(px(cx_ - 2.5), px(cy - 4.5)));
        pb.line_to(point(px(cx_ + 3.5), px(cy)));
        pb.line_to(point(px(cx_ - 2.5), px(cy + 4.5)));
    }
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}
