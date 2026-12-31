use gpui::{
    ClipboardItem, Context, KeyDownEvent, MouseDownEvent, MouseMoveEvent, Point, Pixels,
    ScrollEvent, Window, point, px,
};
use peekpad_core::Document;
use peekpad_core::excel::Book;

use crate::app::{
    GridMenuState, MenuTarget, MiniToolbarState, OpenDoc, Peekpad, ResizeDrag, ResizeGuide,
    ShapeDragState, SplitScrollBand, SplitScrollDrag,
};
use crate::theme;
use crate::ui::menus::grid::selection_axis_span;
use crate::views::excel::{self, ExcelState, Selection, SelectionKind, ZOOM_WHEEL_STEP};

enum GridHit {
    Corner,
    RowHeader(u32),
    ColHeader(u32),
    Cell(u32, u32),
}

/// 批注悬停框的“过桥”区域（窗口坐标 x0, y0, x1, y1）：批注框自身加上它与单元格之间的带状区。
/// 指针在区域内移动时保持批注框打开，穿过邻居格也不会切到别的批注或关闭
/// （同 SheetLens useGridHover `NoteTip.guard`、`showNoteFor` 的定位规则）。
fn note_guard(
    state: &ExcelState,
    m: &excel::SheetMetrics,
    row: u32,
    col: u32,
    window: &Window,
) -> Option<(f32, f32, f32, f32)> {
    let note = m
        .layout
        .notes
        .iter()
        .find(|note| note.row == row && note.col == col)?;
    let [c1, dx1, r1, dy1, c2, dx2, r2, dy2] = note.anchor;
    let col_off = |c: f64| -> Option<f64> { m.col_offsets.get(c.floor() as usize).copied() };
    let row_off = |r: f64| -> Option<f64> { m.row_offsets.get(r.floor() as usize).copied() };
    let z = state.zoom;
    let box_w = ((col_off(c2)? + dx2 - (col_off(c1)? + dx1)) * z) as f32;
    let box_h = ((row_off(r2)? + dy2 - (row_off(r1)? + dy1)) * z) as f32;
    if box_w <= 0.0 || box_h <= 0.0 {
        return None;
    }
    let (ox, oy) = state.origin.get();
    let (header_w, header_h) = excel::header_dims(state, m);
    let frz_r = state.frozen_rows(m);
    let frz_c = state.frozen_cols(m);
    let scroll_x = if col < frz_c { 0.0 } else { state.scroll_x };
    let scroll_y = if row < frz_r { 0.0 } else { state.scroll_y };
    let cell_left = ox as f64 + header_w + (m.col_offsets[col as usize] - scroll_x) * z;
    let cell_top = oy as f64 + header_h + (m.row_offsets[row as usize] - scroll_y) * z;
    let merge = m.layout.merges.iter().find(|merge| {
        row >= merge.row
            && row < merge.row + merge.rows
            && col >= merge.col
            && col < merge.col + merge.cols
    });
    let cell_width = match merge {
        Some(merge) => m
            .col_offsets
            .get((merge.col + merge.cols) as usize)
            .copied()
            .unwrap_or_else(|| {
                m.col_offsets[merge.col as usize] + m.col_w(merge.col) * merge.cols as f64
            })
            - m.col_offsets[merge.col as usize],
        None => m.col_w(col),
    };
    let cell_right = cell_left + cell_width * z;
    let gap_x = 15.0 * z;
    let vp = window.viewport_size();
    let grid_right = ox as f64 + vp.width.as_f32() as f64;
    let right = cell_right + gap_x;
    let flip = right + box_w as f64 > grid_right;
    let left = if flip {
        cell_left - gap_x - box_w as f64
    } else {
        right
    };
    let top = cell_top - 12.0 * z;
    Some(if flip {
        (left as f32, top as f32, cell_left as f32, (top + box_h as f64) as f32)
    } else {
        (cell_right as f32, top as f32, (left + box_w as f64) as f32, (top + box_h as f64) as f32)
    })
}

enum HBarPress {
    Arrow(i32),
    Drag {
        grab: f32,
        track_x: f32,
        track_len: f32,
    },
    Jump {
        scroll: f64,
        grab: f32,
        track_x: f32,
        track_len: f32,
    },
}

/// 拆分水平滚动条（视觉区间 x0..x0+w，网格局部像素）上按下位置的判定：三角按钮、滑块或轨道。
/// 视觉宽度可能窄于 `split_hbars` 的几何（标签行左条被标签挤短），所以按视觉矩形计算。
fn split_hbar_press(
    x0: f32,
    w: f32,
    view_doc: f64,
    max_scroll: f64,
    content: f64,
    scroll: f64,
    local_x: f32,
) -> Option<HBarPress> {
    if w <= 1.0 || local_x < x0 || local_x > x0 + w {
        return None;
    }
    let arrow = if w > excel::SCROLLBAR_ARROW * 2.0 + 8.0 {
        excel::SCROLLBAR_ARROW
    } else {
        0.0
    };
    if arrow > 0.0 && (local_x < x0 + arrow || local_x > x0 + w - arrow) {
        return Some(HBarPress::Arrow(if local_x < x0 + arrow { -1 } else { 1 }));
    }
    let track_x = x0 + arrow;
    let track_len = (w - arrow * 2.0).max(1.0);
    let share = (view_doc / content.max(1.0)).clamp(0.04, 1.0) as f32;
    let thumb_len = (track_len * share).max(24.0).min(track_len);
    let ratio = if max_scroll > 0.0 {
        (scroll / max_scroll).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let thumb_left = track_x + (track_len - thumb_len) * ratio;
    if local_x >= thumb_left && local_x <= thumb_left + thumb_len {
        return Some(HBarPress::Drag {
            grab: local_x - thumb_left,
            track_x,
            track_len,
        });
    }
    let wanted = local_x - thumb_len / 2.0;
    let track = (track_len - thumb_len).max(1e-6);
    let r = ((wanted - track_x) / track).clamp(0.0, 1.0);
    Some(HBarPress::Jump {
        scroll: r as f64 * max_scroll,
        grab: thumb_len / 2.0,
        track_x,
        track_len,
    })
}

impl Peekpad {
    // ── 鼠标 ────────────────────────────────────────────────────────────────

    fn split_cell_at(
        state: &ExcelState,
        m: &excel::SheetMetrics,
        layout: excel::SplitLayout,
        local_x: f32,
        local_y: f32,
    ) -> (u32, u32) {
        let Some(split) = state.split else {
            return (0, 0);
        };
        let (right, bottom) = layout.pane_at(local_x, local_y);
        let (origin_x, origin_y) = layout.cell_origin(right, bottom);
        let scroll_x = if right { split.h_right } else { split.h_left };
        let scroll_y = if bottom { split.v_bottom } else { split.v_top };
        let z = state.zoom;
        let rows = m.rows().saturating_sub(1) as usize;
        let cols = m.cols().saturating_sub(1) as usize;
        let gx = ((local_x - origin_x) as f64 / z).max(0.0);
        let gy = ((local_y - origin_y) as f64 / z).max(0.0);
        let col = excel::index_at(&m.col_offsets, scroll_x.max(0.0) + gx).min(cols) as u32;
        let row = excel::index_at(&m.row_offsets, scroll_y.max(0.0) + gy).min(rows) as u32;
        (row, col)
    }

    fn hit_grid(state: &ExcelState, m: &excel::SheetMetrics, position: Point<Pixels>) -> GridHit {
        let vp = state.viewport_size();
        let (ox, oy) = state.origin.get();
        let local_x = position.x.as_f32() - ox;
        let local_y = position.y.as_f32() - oy;
        if let Some(layout) = excel::split_layout(state, m, vp) {
            let Some(split) = state.split else {
                return GridHit::Cell(0, 0);
            };
            if local_x < layout.header_w && local_y < layout.header_h {
                return GridHit::Corner;
            }
            let z = state.zoom;
            let rows_max = m.sheet_rows().saturating_sub(1) as usize;
            let cols_max = m.sheet_cols().saturating_sub(1) as usize;
            if local_y < layout.header_h {
                let right = layout.has_x && local_x >= layout.right_x;
                let origin_x = if right { layout.right_x } else { layout.header_w };
                let scroll_x = if right { split.h_right } else { split.h_left };
                let gx = ((local_x - origin_x) as f64 / z).max(0.0);
                let col = excel::index_at(&m.col_offsets, scroll_x.max(0.0) + gx).min(cols_max) as u32;
                return GridHit::ColHeader(col);
            }
            if local_x < layout.header_w {
                let bottom = layout.has_y && local_y >= layout.bottom_y;
                let origin_y = if bottom { layout.bottom_y } else { layout.header_h };
                let scroll_y = if bottom { split.v_bottom } else { split.v_top };
                let gy = ((local_y - origin_y) as f64 / z).max(0.0);
                let row = excel::index_at(&m.row_offsets, scroll_y.max(0.0) + gy).min(rows_max) as u32;
                return GridHit::RowHeader(row);
            }
            let (row, col) = Self::split_cell_at(state, m, layout, local_x, local_y);
            return GridHit::Cell(row, col);
        }
        let x = local_x as f64;
        let y = local_y as f64;
        let (header_w, header_h) = excel::header_dims_for(state, m, vp);
        let z = state.zoom;
        let frz_r = state.frozen_rows(m);
        let frz_c = state.frozen_cols(m);
        if x < header_w && y < header_h {
            return GridHit::Corner;
        }
        if y < header_h {
            return GridHit::ColHeader(excel::col_at_point(m, state.scroll_x, z, frz_c, x - header_w));
        }
        if x < header_w {
            return GridHit::RowHeader(excel::row_at_point(m, state.scroll_y, z, frz_r, y - header_h));
        }
        GridHit::Cell(
            excel::row_at_point(m, state.scroll_y, z, frz_r, y - header_h),
            excel::col_at_point(m, state.scroll_x, z, frz_c, x - header_w),
        )
    }

    /// 指针下的单元格（忽略表头区域，超出范围时夹到边界）。
    fn cell_at(state: &ExcelState, m: &excel::SheetMetrics, position: Point<Pixels>) -> (u32, u32) {
        let vp = state.viewport_size();
        let (ox, oy) = state.origin.get();
        let local_x = position.x.as_f32() - ox;
        let local_y = position.y.as_f32() - oy;
        if let Some(layout) = excel::split_layout(state, m, vp) {
            return Self::split_cell_at(state, m, layout, local_x, local_y);
        }
        let (header_w, header_h) = excel::header_dims_for(state, m, vp);
        let gx = local_x as f64 - header_w;
        let gy = local_y as f64 - header_h;
        let z = state.zoom;
        let row = excel::row_at_point(m, state.scroll_y, z, state.frozen_rows(m), gy);
        let col = excel::col_at_point(m, state.scroll_x, z, state.frozen_cols(m), gx);
        (row, col)
    }

    pub(crate) fn on_grid_mouse_down(
        &mut self,
        ev: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drag_pointer = None;
        self.drag_scroll_running = false;
        self.drag_scroll_gen = self.drag_scroll_gen.wrapping_add(1);
        self.cell_editor_kept_selection = None;
        self.cell_editor_opened_by_click = false;
        self.close_cell_editor(false, cx);
        if self.try_start_shape_drag(ev, cx) {
            cx.stop_propagation();
            return;
        }
        if self.try_outline_action(ev, cx) {
            cx.stop_propagation();
            return;
        }
        if self.try_start_split_drag(ev, cx) {
            cx.stop_propagation();
            return;
        }
        if self.try_start_split_scroll(ev, cx) {
            cx.stop_propagation();
            return;
        }
        if self.try_start_resize(ev, window, cx) {
            cx.stop_propagation();
            return;
        }
        // 拆分状态下单击网格（含表头）：焦点窗格跟随指针所在窗格，键盘导航据此决定滚哪条带
        // （同 SheetLens useGridPointer handleClick 的 setSplitFocus(paneAt(...))）。
        if let Some(state) = self.active_doc_mut().and_then(|doc| doc.excel.as_mut()) {
            if let Some(m) = state.metrics.clone() {
                let vp = state.viewport_size();
                if let Some(layout) = excel::split_layout(state, &m, vp) {
                    if let Some(mut split) = state.split {
                        let (ox, oy) = state.origin.get();
                        let (right, bottom) = layout.pane_at(
                            ev.position.x.as_f32() - ox,
                            ev.position.y.as_f32() - oy,
                        );
                        if split.focus_right != right || split.focus_bottom != bottom {
                            split.focus_right = right;
                            split.focus_bottom = bottom;
                            state.split = Some(split);
                            cx.notify();
                        }
                    }
                }
            }
        }
        let mut filter_click: Option<(u32, Point<Pixels>)> = None;
        let mut value_list_click: Option<(u32, u32)> = None;
        let mut double_click_cell: Option<(u32, u32)> = None;
        let mut hyperlink_click: Option<peekpad_core::excel::HyperlinkCell> = None;
        {
            let Some(doc) = self.active_doc_mut() else {
                return;
            };
            let Some(state) = doc.excel.as_mut() else {
                return;
            };
            let Some(m) = state.metrics.clone() else {
                return;
            };
            let mut handled = false;
            if !handled {
                if let Some((row, col)) = validation_button_at(state, &m, ev.position) {
                    handled = true;
                    value_list_click = Some((row, col));
                }
            }
            if !handled {
                if let Some(data_col) = filter_button_at(state, &m, ev.position) {
                    handled = true;
                    filter_click = Some((data_col, ev.position));
                }
            }
            if !handled {
                let shift = ev.modifiers.shift;
                let ctrl = ev.modifiers.control || ev.modifiers.platform;
                match Self::hit_grid(state, &m, ev.position) {
                    GridHit::Corner => {
                        state.extra_selections.clear();
                        state.selection = Selection {
                            kind: SelectionKind::All,
                            anchor: (0, 0),
                            focus: (m.sheet_rows().saturating_sub(1), m.sheet_cols().saturating_sub(1)),
                            bounds: None,
                        };
                        state.dragging = false;
                    }
                    GridHit::RowHeader(row) => {
                        if ctrl {
                            let col = state.selection.anchor.1;
                            let target = Selection {
                                kind: SelectionKind::Rows,
                                anchor: (row, col),
                                focus: (row, col),
                                bounds: None,
                            };
                            toggle_area_selection(state, &m, target, row, col, true);
                            state.dragging = true;
                        } else {
                            state.extra_selections.clear();
                            if shift && state.selection.kind == SelectionKind::Rows {
                                state.selection.focus = (row, state.selection.anchor.1);
                            } else {
                                let col = state.selection.anchor.1;
                                state.selection = Selection {
                                    kind: SelectionKind::Rows,
                                    anchor: (row, col),
                                    focus: (row, col),
                                    bounds: None,
                                };
                            }
                            state.dragging = true;
                        }
                    }
                    GridHit::ColHeader(col) => {
                        if ctrl {
                            let row = state.selection.anchor.0;
                            let target = Selection {
                                kind: SelectionKind::Cols,
                                anchor: (row, col),
                                focus: (row, col),
                                bounds: None,
                            };
                            toggle_area_selection(state, &m, target, row, col, false);
                            state.dragging = true;
                        } else {
                            state.extra_selections.clear();
                            if shift && state.selection.kind == SelectionKind::Cols {
                                state.selection.focus = (state.selection.anchor.0, col);
                            } else {
                                let row = state.selection.anchor.0;
                                state.selection = Selection {
                                    kind: SelectionKind::Cols,
                                    anchor: (row, col),
                                    focus: (row, col),
                                    bounds: None,
                                };
                            }
                            state.dragging = true;
                        }
                    }
                    GridHit::Cell(row, col) => {
                        let link = if ev.click_count < 2 && !ctrl && !shift {
                            m.layout.hyperlink_at(row, col).cloned()
                        } else {
                            None
                        };
                        if let Some(link) = link {
                            hyperlink_click = Some(link);
                        } else {
                        if ev.click_count >= 2 {
                            let (r, c) = excel::snap_to_merge(&m, row, col);
                            double_click_cell = Some((r, c));
                        }
                        if ctrl && ev.click_count < 2 {
                            let (r, c) = excel::snap_to_merge(&m, row, col);
                            let covered_extra = state
                                .extra_selections
                                .iter()
                                .position(|area| selection_covers(area, &m, r, c));
                            if let Some(index) = covered_extra {
                                state.extra_selections.remove(index);
                                state.dragging = false;
                            } else if selection_covers(&state.selection, &m, r, c) {
                                if let Some(promoted) = state.extra_selections.pop() {
                                    state.selection = promoted;
                                }
                                state.dragging = false;
                            } else {
                                let old = state.selection;
                                state.extra_selections.push(old);
                                state.selection = excel::range_with_merges(&m, (r, c), (r, c));
                                state.focus_at = None;
                                state.dragging = true;
                            }
                        } else {
                            state.extra_selections.clear();
                            if shift && state.selection.kind == SelectionKind::Rows {
                                state.selection.focus = (row, state.selection.anchor.1);
                                state.dragging = false;
                            } else if shift && state.selection.kind == SelectionKind::Cols {
                                state.selection.focus = (state.selection.anchor.0, col);
                                state.dragging = false;
                            } else if shift {
                                state.selection =
                                    excel::range_with_merges(&m, state.selection.anchor, (row, col));
                                state.dragging = false;
                            } else {
                                // 合并格整块视为一个单元格，点击落在左上锚点上
                                let (r, c) = excel::snap_to_merge(&m, row, col);
                                state.selection = Selection::cell(r, c);
                                state.dragging = true;
                            }
                        }
                        }
                    }
                }
            }
        }
        if let Some(link) = hyperlink_click {
            cx.stop_propagation();
            self.follow_hyperlink(&link, cx);
            return;
        }
        if let Some((row, col)) = value_list_click {
            cx.stop_propagation();
            self.open_value_list_at(row, col, false, cx);
            return;
        }
        if let Some((data_col, position)) = filter_click {
            cx.stop_propagation();
            self.open_filter_popup_at(data_col, position, cx);
            return;
        }
        if let Some((row, col)) = double_click_cell {
            if let Some(doc) = self.active_doc_mut() {
                if let Some(state) = doc.excel.as_mut() {
                    state.dragging = false;
                }
            }
            let opened = self.open_cell_editor_at(row, col, window, cx);
            self.cell_editor_opened_by_click = opened;
        }
        cx.notify();
    }

    pub(crate) fn on_grid_mouse_move(
        &mut self,
        ev: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.resize_drag.is_some() {
            self.update_resize_drag(ev.position.x.as_f32(), ev.position.y.as_f32(), cx);
            return;
        }
        if self.split_drag_axis.is_some()
            || self.split_scroll_drag.is_some()
            || self.shape_drag.is_some()
        {
            return;
        }
        let v_grab = self.vscroll_grab;
        let dragging = {
            let Some(doc) = self.active_doc_mut() else {
                return;
            };
            let Some(state) = doc.excel.as_mut() else {
                return;
            };
            let Some(m) = state.metrics.clone() else {
                return;
            };
            if let Some(grab) = v_grab {
                let (vp_w, vp_h) = state.viewport_size();
                let (_, oy_win) = state.origin.get();
                let local_y = ev.position.y.as_f32() as f64 - oy_win as f64;
                let sb = excel::vertical_scrollbar(state, &m, (vp_w, vp_h));
                if sb.visible && sb.track_h > sb.thumb_h {
                    let new_top = (local_y - grab).clamp(
                        sb.track_top as f64,
                        (sb.track_top + sb.track_h) as f64 - sb.thumb_h as f64,
                    );
                    let ratio = (new_top - sb.track_top as f64) / (sb.track_h - sb.thumb_h) as f64;
                    let (_, view_h, _) = excel::view_size(state, &m, (vp_w, vp_h));
                    let max_scroll = (m.grid_height() - view_h).max(0.0);
                    state.scroll_y = ratio.clamp(0.0, 1.0) * max_scroll;
                    excel::clamp_scroll(state, &m);
                    cx.notify();
                }
                true
            } else if state.dragging {
                let (row, col) = Self::cell_at(state, &m, ev.position);
                match state.selection.kind {
                    SelectionKind::Cells => {
                        let next =
                            excel::range_with_merges(&m, state.selection.anchor, (row, col));
                        if next.anchor != state.selection.anchor
                            || next.focus != state.selection.focus
                            || next.bounds != state.selection.bounds
                        {
                            state.selection = next;
                            cx.notify();
                        }
                    }
                    SelectionKind::Rows => {
                        let focus = (row, state.selection.anchor.1);
                        if state.selection.focus != focus {
                            state.selection.focus = focus;
                            cx.notify();
                        }
                    }
                    SelectionKind::Cols => {
                        let focus = (state.selection.anchor.0, col);
                        if state.selection.focus != focus {
                            state.selection.focus = focus;
                            cx.notify();
                        }
                    }
                    SelectionKind::All => {}
                }
                true
            } else {
                false
            }
        };
        if dragging {
            self.clear_hover_tip(cx);
            return;
        }
        self.update_hover_tip(ev, window, cx);
    }

    /// 窗口级鼠标移动：拖选/拖拽列宽行高期间记录指针位置（移出网格区域/窗口也能收到），
    /// 指针到了视口边缘之外就启动自动滚动循环。
    pub(crate) fn track_grid_drag_pointer(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        if self.resize_drag.is_some() {
            self.update_resize_drag(x, y, cx);
            return;
        }
        let dragging = self
            .active_doc()
            .and_then(|doc| doc.excel.as_ref())
            .is_some_and(|state| state.dragging);
        if !dragging {
            return;
        }
        self.drag_pointer = Some((x, y));
        self.ensure_drag_autoscroll(cx);
    }

    /// 拖选指针停在网格视口之外（含表头外的边缘）时，启动约 60fps 的滚动+选区延伸循环
    /// （同 SheetLens useGridPointer `runAutoScroll`：越远越快，最多约 40px/帧）。
    fn ensure_drag_autoscroll(&mut self, cx: &mut Context<Self>) {
        if self.drag_scroll_running {
            return;
        }
        let Some((px, py)) = self.drag_pointer else {
            return;
        };
        let outside = self
            .active_doc()
            .and_then(|doc| {
                let state = doc.excel.as_ref()?;
                if !state.dragging {
                    return Some(false);
                }
                let m = state.metrics.as_ref()?;
                let (vp_w, vp_h) = state.viewport_size();
                let (ox, oy) = state.origin.get();
                let (header_w, header_h) = excel::header_dims_for(state, m, (vp_w, vp_h));
                let left = ox as f64 + header_w;
                let top = oy as f64 + header_h;
                let right = ox as f64 + vp_w as f64;
                let bottom = oy as f64 + vp_h as f64;
                let x = px as f64;
                let y = py as f64;
                Some(x < left || x > right || y < top || y > bottom)
            })
            .unwrap_or(false);
        if !outside {
            return;
        }
        self.drag_scroll_running = true;
        self.drag_scroll_gen = self.drag_scroll_gen.wrapping_add(1);
        let generation = self.drag_scroll_gen;
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(16))
                .await;
            let cont = this.update(cx, |this, cx| this.drag_autoscroll_tick(generation, cx));
            if !matches!(cont, Ok(true)) {
                break;
            }
        })
        .detach();
    }

    /// 自动滚动的一帧：按指针越界的程度滚动视口，并把选区延伸到夹在网格边缘的指针所指的格子。
    /// 返回是否继续循环（指针回到网格内、拖选结束或代次变了就停）。
    fn drag_autoscroll_tick(&mut self, generation: u64, cx: &mut Context<Self>) -> bool {
        if generation != self.drag_scroll_gen {
            return false;
        }
        let Some((ptr_x, ptr_y)) = self.drag_pointer else {
            self.drag_scroll_running = false;
            return false;
        };
        let outcome: Option<bool> = self.active_doc_mut().and_then(|doc| {
            let state = doc.excel.as_mut()?;
            if !state.dragging {
                return None;
            }
            let m = state.metrics.clone()?;
            let (vp_w, vp_h) = state.viewport_size();
            let (ox, oy) = state.origin.get();
            let (header_w, header_h) = excel::header_dims_for(state, &m, (vp_w, vp_h));
            let left = ox as f64 + header_w;
            let top = oy as f64 + header_h;
            let right = ox as f64 + vp_w as f64;
            let bottom = oy as f64 + vp_h as f64;
            let over = |value: f64, low: f64, high: f64| {
                if value < low {
                    value - low
                } else if value > high {
                    value - high
                } else {
                    0.0
                }
            };
            let dx = over(ptr_x as f64, left, right);
            let dy = over(ptr_y as f64, top, bottom);
            if dx == 0.0 && dy == 0.0 {
                return None;
            }
            let speed = |delta: f64| (delta * 0.6).clamp(-40.0, 40.0);
            let before = (state.scroll_x, state.scroll_y);
            state.scroll_x = (state.scroll_x + speed(dx)).max(0.0);
            state.scroll_y = (state.scroll_y + speed(dy)).max(0.0);
            excel::clamp_scroll(state, &m);
            let moved = (state.scroll_x - before.0).abs() > 1e-9
                || (state.scroll_y - before.1).abs() > 1e-9;
            let clamped = point(
                px((ptr_x as f64).clamp(left + 1.0, (right - 1.0).max(left + 1.0)) as f32),
                px((ptr_y as f64).clamp(top + 1.0, (bottom - 1.0).max(top + 1.0)) as f32),
            );
            let (row, col) = Self::cell_at(state, &m, clamped);
            let changed = match state.selection.kind {
                SelectionKind::Cells => {
                    let next = excel::range_with_merges(&m, state.selection.anchor, (row, col));
                    if next.anchor != state.selection.anchor
                        || next.focus != state.selection.focus
                        || next.bounds != state.selection.bounds
                    {
                        state.selection = next;
                        true
                    } else {
                        false
                    }
                }
                SelectionKind::Rows => {
                    let focus = (row, state.selection.anchor.1);
                    if state.selection.focus != focus {
                        state.selection.focus = focus;
                        true
                    } else {
                        false
                    }
                }
                SelectionKind::Cols => {
                    let focus = (state.selection.anchor.0, col);
                    if state.selection.focus != focus {
                        state.selection.focus = focus;
                        true
                    } else {
                        false
                    }
                }
                SelectionKind::All => false,
            };
            Some(moved || changed)
        });
        match outcome {
            Some(notify) => {
                if notify {
                    cx.notify();
                }
                true
            }
            None => {
                self.drag_scroll_running = false;
                false
            }
        }
    }

    fn clear_hover_tip(&mut self, cx: &mut Context<Self>) {
        if self.hover_cell.take().is_some() || self.hover_tip.take().is_some() {
            self.hover_gen = self.hover_gen.wrapping_add(1);
            cx.notify();
        }
    }

    /// 指针停留提示：批注框延迟 550ms 出现（带引线），截断文本立即出现（SheetLens useGridHover）。
    fn update_hover_tip(
        &mut self,
        ev: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.active else {
            self.clear_hover_tip(cx);
            return;
        };
        // 指针走在批注框与单元格之间的“过桥”区域里：保持当前批注框，不改 hover_cell、不关闭。
        if let Some(excel::HoverTip::Note { sheet, row, col }) = self.hover_tip.clone() {
            let guard = self.active_doc().and_then(|doc| {
                let state = doc.excel.as_ref()?;
                if state.sheet != sheet {
                    return None;
                }
                let m = state.metrics.as_ref()?;
                note_guard(state, m, row, col, window)
            });
            if let Some((x0, y0, x1, y1)) = guard {
                let px = ev.position.x.as_f32();
                let py = ev.position.y.as_f32();
                if px >= x0 && px <= x1 && py >= y0 && py <= y1 {
                    return;
                }
            }
        }
        let cell_info = {
            let Some(OpenDoc { doc, excel, .. }) = self.docs.get_mut(index) else {
                return;
            };
            let (Document::Excel(book), Some(state)) = (&mut *doc, excel.as_mut()) else {
                return;
            };
            let mut book_guard = book.borrow_mut();
            let book = &mut *book_guard;
            let Some(m) = state.metrics.clone() else {
                return;
            };
            let (ox, oy) = state.origin.get();
            let local_x = ev.position.x.as_f32() - ox;
            let local_y = ev.position.y.as_f32() - oy;
            let (header_w, header_h) = excel::header_dims(state, &m);
            if (local_x as f64) < header_w || (local_y as f64) < header_h {
                None
            } else {
                let (mut row, mut col) = Self::cell_at(state, &m, ev.position);
                (row, col) = excel::snap_to_merge(&m, row, col);
                if row >= m.sheet_rows() || col >= m.sheet_cols() {
                    None
                } else if m.hidden_rows.contains(&row) || m.hidden_cols.contains(&col) {
                    None
                } else {
                    let sheet = m.sheet.clone();
                    let has_note = m
                        .layout
                        .notes
                        .iter()
                        .any(|n| n.row == row && n.col == col);
                    let text = book
                        .cells(&sheet, row, col, 1, 1)
                        .ok()
                        .and_then(|grid| {
                            grid.get(0)
                                .and_then(|line| line.get(0))
                                .map(|cell| cell.text.clone())
                        })
                        .unwrap_or_default();
                    let z = state.zoom;
                    let style = excel::style_at(&m, row, col);
                    let mut truncated = None;
                    if !has_note && !text.is_empty() && !style.is_some_and(|s| s.shrink) {
                        let merge = excel::merge_containing(&m, row, col);
                        let cols = merge.map(|mr| mr.cols as usize).unwrap_or(1);
                        let rows = merge.map(|mr| mr.rows as usize).unwrap_or(1);
                        let span_w: f64 = (0..cols)
                            .map(|i| m.col_w(col + i as u32))
                            .sum::<f64>()
                            * z
                            - 5.0 * z;
                        let span_h: f64 = (0..rows)
                            .map(|i| m.row_h(row + i as u32))
                            .sum::<f64>()
                            * z;
                        if span_w > 0.0 {
                            let size_px = style
                                .and_then(|s| s.size_px)
                                .filter(|s| *s > 0.0)
                                .unwrap_or(m.layout.font_size_px)
                                * z;
                            let raw_family = style
                                .and_then(|s| s.family.as_deref())
                                .or(m.layout.font_family.as_deref());
                            let mut font = theme::font(if style.is_some_and(|s| s.bold) {
                                gpui::FontWeight::BOLD
                            } else {
                                gpui::FontWeight::NORMAL
                            });
                            font.family = excel::mapped_family(raw_family);
                            if style.is_some_and(|s| s.italic) {
                                font.style = gpui::FontStyle::Italic;
                            }
                            let flat;
                            let measured_text = if text.contains('\n') && !style.is_some_and(|s| s.wrap) {
                                flat = text.replace('\n', "");
                                flat.as_str()
                            } else {
                                text.as_str()
                            };
                            let runs = [gpui::TextRun {
                                len: measured_text.len(),
                                font,
                                color: theme::foreground().into(),
                                ..Default::default()
                            }];
                            let width = window
                                .text_system()
                                .shape_line(
                                    measured_text.to_owned().into(),
                                    px(size_px as f32),
                                    &runs,
                                    None,
                                )
                                .width()
                                .as_f32() as f64;
                            let over = if style.is_some_and(|s| s.wrap) {
                                let lines = (width / span_w).ceil().max(1.0);
                                lines * size_px * 1.269 > span_h + 0.5
                            } else {
                                width > span_w + 0.01
                            };
                            if over {
                                let frz_r = state.frozen_rows(&m);
                                let frz_c = state.frozen_cols(&m);
                                let scroll_x = if col < frz_c { 0.0 } else { state.scroll_x };
                                let scroll_y = if row < frz_r { 0.0 } else { state.scroll_y };
                                let cell_left =
                                    ox as f64 + header_w + (m.col_offsets[col as usize] - scroll_x) * z;
                                let cell_top =
                                    oy as f64 + header_h + (m.row_offsets[row as usize] - scroll_y) * z;
                                truncated = Some((
                                    text.clone(),
                                    cell_left as f32,
                                    (cell_top + span_h) as f32,
                                ));
                            }
                        }
                    }
                    Some((sheet, row, col, has_note, truncated))
                }
            }
        };
        let Some((sheet, row, col, has_note, truncated)) = cell_info else {
            self.clear_hover_tip(cx);
            return;
        };
        let key = (sheet.clone(), row, col);
        if self.hover_cell.as_ref() == Some(&key) {
            return;
        }
        self.hover_cell = Some(key.clone());
        self.hover_gen = self.hover_gen.wrapping_add(1);
        let generation = self.hover_gen;
        self.hover_tip = None;
        if has_note {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(550))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.hover_gen == generation && this.hover_cell.as_ref() == Some(&key) {
                        this.hover_tip = Some(excel::HoverTip::Note {
                            sheet,
                            row,
                            col,
                        });
                        cx.notify();
                    }
                });
            })
            .detach();
        } else if let Some((text, x, y)) = truncated {
            self.hover_tip = Some(excel::HoverTip::Text {
                sheet,
                text,
                x,
                y,
            });
        }
        cx.notify();
    }

    pub fn end_drag(&mut self, cx: &mut Context<Self>) {
        self.drag_pointer = None;
        self.drag_scroll_running = false;
        self.drag_scroll_gen = self.drag_scroll_gen.wrapping_add(1);
        self.resize_pointer = None;
        self.resize_scroll_running = false;
        self.resize_scroll_gen = self.resize_scroll_gen.wrapping_add(1);
        self.vscroll_grab = None;
        self.hscroll_grab = None;
        let panel_resized = self.panel_resize_drag.take().is_some();
        if self.resize_drag.take().is_some()
            || self.resize_guide.take().is_some()
            || self.split_drag_axis.take().is_some()
            || self.split_scroll_drag.take().is_some()
            || self.shape_drag.take().is_some()
            || panel_resized
            || self.welcome_marquee.take().is_some()
        {
            if panel_resized {
                self.save_session();
            }
            cx.notify();
        }
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.excel.as_mut() {
                if state.dragging {
                    state.dragging = false;
                    cx.notify();
                }
            }
        }
    }

    /// 点击/拖动网格右侧纵向滚动条（由覆盖层组件 scrollbar::render_grid_vertical 调用）。
    pub fn vscroll_bar_mouse_down(&mut self, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let Some(state) = doc.excel.as_mut() else {
            return;
        };
        let Some(m) = state.metrics.clone() else {
            return;
        };
        let (vp_w, vp_h) = state.viewport_size();
        let (ox_win, oy_win) = state.origin.get();
        let local_x = ev.position.x.as_f32() as f64 - ox_win as f64;
        let local_y = ev.position.y.as_f32() as f64 - oy_win as f64;
        let sb = excel::vertical_scrollbar(state, &m, (vp_w, vp_h));
        if !sb.visible || local_x < vp_w - excel::SCROLLBAR_W {
            return;
        }
        state.dragging = false;
        let arrow_h = excel::SCROLLBAR_ARROW as f64;
        let arrows = vp_h > arrow_h * 2.0 + 8.0;
        let mut grab: Option<f64> = None;
        if arrows && (local_y < arrow_h || local_y > vp_h - arrow_h) {
            let dir = if local_y < arrow_h { -1.0 } else { 1.0 };
            let (_, view_h, _) = excel::view_size(state, &m, (vp_w, vp_h));
            let max_scroll = (m.grid_height() - view_h).max(0.0);
            let step = m.default_row_h.max(16.0);
            state.scroll_y = (state.scroll_y + dir * step).clamp(0.0, max_scroll);
        } else {
            let y = local_y - sb.thumb_top as f64;
            let thumb_h = sb.thumb_h as f64;
            if y >= 0.0 && y <= thumb_h {
                grab = Some(y);
            } else {
                let new_top = (local_y - thumb_h / 2.0).clamp(
                    sb.track_top as f64,
                    (sb.track_top + sb.track_h) as f64 - thumb_h,
                );
                let ratio = if sb.track_h as f64 > thumb_h {
                    (new_top - sb.track_top as f64) / (sb.track_h as f64 - thumb_h)
                } else {
                    0.0
                };
                let (_, view_h, _) = excel::view_size(state, &m, (vp_w, vp_h));
                let max_scroll = (m.grid_height() - view_h).max(0.0);
                state.scroll_y = ratio.clamp(0.0, 1.0) * max_scroll;
                grab = Some(thumb_h / 2.0);
            }
        }
        self.vscroll_grab = grab;
        cx.notify();
    }

    pub fn hscroll_mouse_down(&mut self, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        let geom = self.hbar_geom.clone();
        let grab = {
            let Some(doc) = self.active_doc_mut() else {
                return;
            };
            let Some(state) = doc.excel.as_mut() else {
                return;
            };
            let Some(m) = state.metrics.clone() else {
                return;
            };
            let Some(target) = excel::h_scroll_target(state, &m) else {
                return;
            };
            let (bar_x, bar_w) = geom.get();
            let bar_w = bar_w as f64;
            if bar_w <= 4.0 {
                return;
            }
            let x = ev.position.x.as_f32() as f64 - bar_x as f64;
            let thumb_len = (bar_w * target.view / target.total).max(24.0).min(bar_w);
            let track = (bar_w - thumb_len).max(1e-6);
            let ratio = (target.scroll / target.max_scroll).clamp(0.0, 1.0);
            let thumb_left = track * ratio;
            if x >= thumb_left && x <= thumb_left + thumb_len {
                Some(x - thumb_left)
            } else {
                let new_left = (x - thumb_len / 2.0).clamp(0.0, track);
                let value = (new_left / track) * target.max_scroll;
                excel::set_h_scroll_target(state, &m, value);
                Some(thumb_len / 2.0)
            }
        };
        self.hscroll_grab = grab;
        cx.notify();
    }

    pub fn hscroll_mouse_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(grab) = self.hscroll_grab else {
            return;
        };
        let geom = self.hbar_geom.clone();
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let Some(state) = doc.excel.as_mut() else {
            return;
        };
        let Some(m) = state.metrics.clone() else {
            return;
        };
        let Some(target) = excel::h_scroll_target(state, &m) else {
            return;
        };
        let (bar_x, bar_w) = geom.get();
        let bar_w = bar_w as f64;
        if bar_w <= 4.0 {
            return;
        }
        let x = ev.position.x.as_f32() as f64 - bar_x as f64;
        let thumb_len = (bar_w * target.view / target.total).max(24.0).min(bar_w);
        let track = (bar_w - thumb_len).max(1e-6);
        let new_left = (x - grab).clamp(0.0, track);
        let value = (new_left / track) * target.max_scroll;
        excel::set_h_scroll_target(state, &m, value);
        cx.notify();
    }

    /// 横向滚动条两端三角按钮：按默认列宽步进滚动网格。
    pub fn hscroll_step(&mut self, dir: i32, cx: &mut Context<Self>) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let Some(state) = doc.excel.as_mut() else {
            return;
        };
        let Some(m) = state.metrics.clone() else {
            return;
        };
        let Some(target) = excel::h_scroll_target(state, &m) else {
            return;
        };
        if target.total <= target.view + 0.5 {
            return;
        }
        let step = m.default_col_px.max(32.0);
        excel::set_h_scroll_target(state, &m, target.scroll + dir as f64 * step);
        cx.notify();
    }

    pub(crate) fn on_grid_scroll(&mut self, ev: &ScrollEvent, cx: &mut Context<Self>) {
        self.close_cell_editor(false, cx);
        self.clear_hover_tip(cx);
        let menu_closed = self.context_menu.take().is_some();
        let mini_closed = self.mini_toolbar.take().is_some();
        let font_closed = std::mem::replace(&mut self.font_menu_open, false);
        let list_closed = self.value_list.take().is_some();
        let note_closed = self.note_preview.take().is_some();
        if menu_closed || mini_closed || font_closed || list_closed || note_closed {
            cx.notify();
        }
        let delta = ev.delta.pixel_delta(px(24.0));
        let dx = delta.x.as_f32() as f64;
        let dy = delta.y.as_f32() as f64;
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let Some(state) = doc.excel.as_mut() else {
            return;
        };
        let Some(m) = state.metrics.clone() else {
            return;
        };
        if ev.modifiers.control {
            let steps = (dy / 40.0).round() as i32;
            if steps != 0 {
                let (ox, oy) = state.origin.get();
                let local = (
                    (ev.position.x.as_f32() - ox) as f64,
                    (ev.position.y.as_f32() - oy) as f64,
                );
                let next = state.zoom + steps as f64 * ZOOM_WHEEL_STEP;
                excel::set_zoom(state, &m, next, Some(local));
                cx.notify();
            }
            return;
        }
        if let Some(mut split) = state.split {
            if let Some(layout) = excel::split_layout(state, &m, state.viewport_size()) {
                let (ox_win, oy_win) = state.origin.get();
                let lx = ev.position.x.as_f32() - ox_win;
                let ly = ev.position.y.as_f32() - oy_win;
                let (right, bottom) = layout.pane_at(lx, ly);
                let z = state.zoom.max(0.01);
                let swap = ev.modifiers.shift && dx == 0.0;
                let ddx = if swap { dy } else { dx } / z;
                let ddy = if swap { 0.0 } else { dy } / z;
                // 竖向带：有行拆分时按指针上下窗格滚 v_top / v_bottom；没有行拆分（只有列拆分）
                // 时所有窗格共用 v_top（同 SheetLens useGridWheel 的 vKey = hasY && bottom ? vBottom : vTop）。
                let (body_h, use_v_bottom) = if layout.has_y {
                    if bottom {
                        ((layout.ch - layout.bottom_y).max(0.0) as f64 / z, true)
                    } else {
                        ((layout.split_y - layout.header_h).max(0.0) as f64 / z, false)
                    }
                } else {
                    ((layout.ch - layout.header_h).max(0.0) as f64 / z, false)
                };
                let max_scroll = (m.grid_height() - body_h).max(0.0);
                let band = if use_v_bottom {
                    &mut split.v_bottom
                } else {
                    &mut split.v_top
                };
                *band = (*band - ddy).clamp(0.0, max_scroll);
                // 横向带：有列拆分时按指针左右窗格滚 h_left / h_right；没有列拆分（只有行拆分）
                // 时所有窗格共用 h_left（同 SheetLens hKey = hasX && right ? hRight : hLeft）。
                let (body_w, use_h_right) = if layout.has_x {
                    if right {
                        ((layout.cw - layout.right_x).max(0.0) as f64 / z, true)
                    } else {
                        ((layout.split_x - layout.header_w).max(0.0) as f64 / z, false)
                    }
                } else {
                    ((layout.cw - layout.header_w).max(0.0) as f64 / z, false)
                };
                let max_scroll = (m.grid_width() - body_w).max(0.0);
                let band = if use_h_right {
                    &mut split.h_right
                } else {
                    &mut split.h_left
                };
                *band = (*band - ddx).clamp(0.0, max_scroll);
                state.split = Some(split);
                cx.notify();
                return;
            }
        }
        // Shift+滚轮横向滚动（同 SheetLens useGridWheel：平台没把轴换过来时用纵向滚动量当横向）。
        let swap = ev.modifiers.shift && dx == 0.0;
        let ddx = if swap { dy } else { dx };
        let ddy = if swap { 0.0 } else { dy };
        state.scroll_x = (state.scroll_x - ddx).max(0.0);
        state.scroll_y = (state.scroll_y - ddy).max(0.0);
        excel::clamp_scroll(state, &m);
        cx.notify();
    }

    // ── 键盘 ────────────────────────────────────────────────────────────────

    pub(crate) fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        if self.settings_open {
            if key == "escape" {
                self.close_settings(cx);
            }
            return;
        }
        // 输入框聚焦时把按键留给输入框
        let typing = self.goto_input.read(cx).focus_handle.is_focused(window)
            || self.formula_name_input.read(cx).focus_handle.is_focused(window)
            || self.find_input.read(cx).focus_handle.is_focused(window)
            || self
                .shortcut_search
                .read(cx)
                .focus_handle
                .is_focused(window)
            || self.mini_size_input.read(cx).focus_handle.is_focused(window)
            || self.sheet_list_filter.read(cx).focus_handle.is_focused(window)
            || self.unhide_filter.read(cx).focus_handle.is_focused(window)
            || self.tree_rename_input.read(cx).focus_handle.is_focused(window)
            || gpui::Focusable::focus_handle(&*self.welcome_search.read(cx), cx).is_focused(window)
            || gpui::Focusable::focus_handle(&*self.tree_search.read(cx), cx).is_focused(window)
            || self.sheet_filter.read(cx).focus_handle.is_focused(window)
            || self.cell_editor_input.read(cx).focus_handle.is_focused(window);
        if self.unhide_dialog.is_some() {
            if !typing && key == "escape" {
                self.close_unhide_dialog(cx);
            }
            return;
        }
        if self.shortcuts_open {
            if !typing && key == "escape" {
                self.close_shortcuts(cx);
            }
            return;
        }
        if self.popup_menu.is_some() {
            let ctrl = ev.keystroke.modifiers.control;
            let alt = ev.keystroke.modifiers.alt;
            if !ctrl && !alt {
                self.handle_popup_menu_key(key, window, cx);
            }
            return;
        }
        if self.sheet_list_menu.is_some() && key == "escape" {
            self.close_sheet_list_menu(cx);
            return;
        }
        if self.tree_renaming.is_some() && !typing {
            if key == "escape" {
                self.cancel_tree_rename(cx);
                return;
            }
        }
        if !typing {
            if self.font_menu_open {
                if key == "escape" {
                    self.close_font_menu(cx);
                }
                return;
            }
            if self.context_menu.is_some() {
                let ctrl = ev.keystroke.modifiers.control;
                let shift = ev.keystroke.modifiers.shift;
                let alt = ev.keystroke.modifiers.alt;
                if !ctrl
                    && !shift
                    && !alt
                    && self.handle_context_menu_key(key, window, cx)
                {
                    return;
                }
                if key == "escape" {
                    self.context_menu = None;
                    self.mini_toolbar = None;
                    self.font_menu_open = false;
                    cx.notify();
                }
                return;
            }
            if let Some(list) = &self.value_list {
                let keyboard = list.trigger_keyboard;
                let len = list.items.len();
                if key == "escape" {
                    self.value_list = None;
                    cx.notify();
                    return;
                }
                if keyboard {
                    match key {
                        "down" => {
                            if let Some(list) = self.value_list.as_mut() {
                                list.active = Some(match list.active {
                                    Some(index) => (index + 1).min(len.saturating_sub(1)),
                                    None => 0,
                                });
                            }
                            cx.notify();
                        }
                        "up" => {
                            if let Some(list) = self.value_list.as_mut() {
                                list.active = Some(match list.active {
                                    Some(index) => index.saturating_sub(1),
                                    None => len.saturating_sub(1),
                                });
                            }
                            cx.notify();
                        }
                        "enter" | "tab" => {
                            self.value_list = None;
                            cx.notify();
                        }
                        _ => {}
                    }
                    return;
                }
                // 指针打开的列表不抢按键：随便按什么键先收起，再交给表格处理
                self.value_list = None;
                cx.notify();
            }
            if key == "escape" {
                let mut closed = false;
                if self.mini_toolbar.take().is_some() {
                    closed = true;
                }
                if self.palette.take().is_some() {
                    closed = true;
                }
                if closed {
                    cx.notify();
                    return;
                }
            }
        }
        if typing {
            return;
        }
        let keystroke = &ev.keystroke;
        let key = keystroke.key.as_str();
        let ctrl = keystroke.modifiers.control;
        let shift = keystroke.modifiers.shift;
        let alt = keystroke.modifiers.alt;
        if ctrl {
            match key {
                "o" => {
                    self.open_dialog(window, cx);
                    return;
                }
                "r" => {
                    // SheetLens Ctrl+R：从磁盘重新加载当前工作簿
                    if let Some(path) = self.active_doc().map(|doc| doc.path.clone()) {
                        self.reload_tab_path(&path, cx);
                    }
                    return;
                }
                "tab" => {
                    // SheetLens Ctrl+Tab / Ctrl+Shift+Tab：上一个 / 下一个工作簿
                    if let Some(index) = self.active {
                        let len = self.docs.len();
                        if len > 1 {
                            self.active = Some(if shift {
                                (index + len - 1) % len
                            } else {
                                (index + 1) % len
                            });
                            cx.notify();
                        }
                    }
                    return;
                }
                "z" => {
                    if shift {
                        self.redo_session(cx);
                    } else {
                        self.undo_session(cx);
                    }
                    return;
                }
                "y" => {
                    self.redo_session(cx);
                    return;
                }
                "e" if shift => {
                    self.toggle_file_tree(cx);
                    return;
                }
                "space" => {
                    self.select_axis(false, cx);
                    return;
                }
                "b" | "i" | "u" => {
                    let style = self.active_cell_style().unwrap_or_default();
                    let patch = match key {
                        "b" => excel::CellFormat {
                            bold: Some(!style.bold),
                            ..Default::default()
                        },
                        "i" => excel::CellFormat {
                            italic: Some(!style.italic),
                            ..Default::default()
                        },
                        _ => excel::CellFormat {
                            underline: Some(if style.underline.is_some() {
                                None
                            } else {
                                Some("single")
                            }),
                            ..Default::default()
                        },
                    };
                    self.apply_cell_format(patch, cx);
                    return;
                }
                "l" if shift => {
                    // SheetLens Ctrl+Shift+L：开关筛选
                    self.toggle_filter(cx);
                    return;
                }
                "w" => {
                    if let Some(index) = self.active {
                        self.close_tab(index, cx);
                        cx.notify();
                    }
                    return;
                }
                "f" => {
                    self.open_find(window, cx);
                    return;
                }
                "g" => {
                    self.open_goto(window, cx);
                    return;
                }
                "pageup" => {
                    self.cycle_sheet(-1, cx);
                    return;
                }
                "pagedown" => {
                    self.cycle_sheet(1, cx);
                    return;
                }
                "a" => {
                    self.select_all(cx);
                    return;
                }
                "c" => {
                    self.copy_selection(cx);
                    return;
                }
                "home" => {
                    self.goto_corner(true, shift, cx);
                    return;
                }
                "end" => {
                    self.goto_corner(false, shift, cx);
                    return;
                }
                "up" | "down" | "left" | "right" => {
                    self.edge_jump(key, shift, cx);
                    return;
                }
                _ => {}
            }
        }
        if key == "f5" {
            self.open_goto(window, cx);
            return;
        }
        if key == "f2" {
            self.open_cell_editor_here(window, cx);
            return;
        }
        if alt && (key == "pageup" || key == "pagedown") {
            self.page_selection_across(if key == "pageup" { -1 } else { 1 }, cx);
            return;
        }
        if key == "space" {
            if shift {
                self.select_axis(true, cx);
            }
            return;
        }
        if alt && key == "down" {
            let anchor = self
                .active_doc()
                .and_then(|doc| doc.excel.as_ref())
                .and_then(|state| {
                    (state.selection.kind == SelectionKind::Cells)
                        .then_some(state.selection.anchor)
                });
            if let Some((row, col)) = anchor {
                if self.open_value_list_at(row, col, true, cx) {
                    return;
                }
            }
        }
        if self.active.is_none() {
            if ctrl && key == "a" {
                self.welcome_select_all_visible(cx);
                return;
            }
            if key == "enter" && !ctrl && !alt && !shift {
                self.welcome_open_selected_files(cx);
                return;
            }
            return;
        }
        match key {
            "up" => self.move_selection(-1, 0, shift, true, cx),
            "down" => self.move_selection(1, 0, shift, true, cx),
            "left" => self.move_selection(0, -1, shift, true, cx),
            "right" => self.move_selection(0, 1, shift, true, cx),
            "pageup" => self.page_selection(-1, shift, cx),
            "pagedown" => self.page_selection(1, shift, cx),
            "home" => self.row_edge(true, shift, cx),
            "end" => self.row_edge(false, shift, cx),
            "escape" => self.collapse_selection(cx),
            "enter" => self.move_selection(if shift { -1 } else { 1 }, 0, false, false, cx),
            "tab" => self.move_selection(0, if shift { -1 } else { 1 }, false, false, cx),
            _ => {}
        }
    }

    fn move_selection(
        &mut self,
        dr: i64,
        dc: i64,
        extend: bool,
        arrow: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let Some(state) = doc.excel.as_mut() else {
            return;
        };
        let Some(m) = state.metrics.clone() else {
            return;
        };
        state.extra_selections.clear();
        let (rows, cols) = (m.rows() as i64, m.cols() as i64);
        let clamp_r = |v: i64| v.clamp(0, (rows - 1).max(0)) as u32;
        let clamp_c = |v: i64| v.clamp(0, (cols - 1).max(0)) as u32;
        // 方向键跳过隐藏行/列（SheetLens stillShownRow / stillShownCol）
        let sheet_rows = m.sheet_rows() as i64;
        let sheet_cols = m.sheet_cols() as i64;
        let next_row = |from: u32, dir: i64| -> u32 {
            if !arrow || dir == 0 {
                return clamp_r(from as i64 + dir);
            }
            let mut row = from as i64 + dir;
            while row >= 0
                && row < sheet_rows
                && m.hidden_rows.contains(&(row as u32))
            {
                row += dir;
            }
            if row < 0 {
                from
            } else {
                clamp_r(row)
            }
        };
        let next_col = |from: u32, dir: i64| -> u32 {
            if !arrow || dir == 0 {
                return clamp_c(from as i64 + dir);
            }
            let mut col = from as i64 + dir;
            while col >= 0
                && col < sheet_cols
                && m.hidden_cols.contains(&(col as u32))
            {
                col += dir;
            }
            if col < 0 {
                from
            } else {
                clamp_c(col)
            }
        };
        match state.selection.kind {
            SelectionKind::All => {
                state.selection = Selection::cell(0, 0);
            }
            SelectionKind::Rows => {
                if extend {
                    let row = next_row(state.selection.focus.0, dr);
                    state.selection.focus = (row, state.selection.anchor.1);
                } else {
                    let row = next_row(state.selection.anchor.0, dr);
                    let col = state.selection.anchor.1;
                    state.selection.anchor = (row, col);
                    state.selection.focus = (row, col);
                }
            }
            SelectionKind::Cols => {
                if extend {
                    let col = next_col(state.selection.focus.1, dc);
                    state.selection.focus = (state.selection.anchor.0, col);
                } else {
                    let row = state.selection.anchor.0;
                    let col = next_col(state.selection.anchor.1, dc);
                    state.selection.anchor = (row, col);
                    state.selection.focus = (row, col);
                }
            }
            SelectionKind::Cells => {
                let anchor = state.selection.anchor;
                let anchor_merge = excel::merge_containing(&m, anchor.0, anchor.1);
                if extend {
                    // Shift 从活动格的合并区对角（或选区当前边缘角）继续走
                    let edge = if !state.selection.is_single_cell() {
                        state.selection.focus
                    } else if let Some(am) = anchor_merge {
                        (am.row + am.rows - 1, am.col + am.cols - 1)
                    } else {
                        anchor
                    };
                    let to = (
                        next_row(edge.0, dr),
                        next_col(edge.1, dc),
                    );
                    state.selection = excel::range_with_merges(&m, anchor, to);
                } else {
                    // 普通移动：越过活动格所在的合并区，再吸附到目标处的合并锚点
                    let mut row = next_row(anchor.0, dr) as i64;
                    let mut col = next_col(anchor.1, dc) as i64;
                    if let Some(am) = anchor_merge {
                        if dr > 0 {
                            row = row.max((am.row + am.rows) as i64);
                        } else if dr < 0 {
                            row = row.min(am.row as i64 - 1);
                        }
                        if dc > 0 {
                            col = col.max((am.col + am.cols) as i64);
                        } else if dc < 0 {
                            col = col.min(am.col as i64 - 1);
                        }
                    }
                    let row = clamp_r(row);
                    let col = clamp_c(col);
                    let (r, c) = excel::snap_to_merge(&m, row, col);
                    state.selection = Selection::cell(r, c);
                }
            }
        }
        excel::ensure_selection_visible(state, &m);
        cx.notify();
    }

    /// Ctrl+方向键：跳到当前数据块边缘（相邻格有值则走到连续块末端，否则跳到下一个有值的格，再没有就到表边界）。
    fn edge_jump(&mut self, key: &str, extend: bool, cx: &mut Context<Self>) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let Some(m) = doc.excel.as_ref().and_then(|state| state.metrics.clone()) else {
            return;
        };
        let (dr, dc): (i64, i64) = match key {
            "up" => (-1, 0),
            "down" => (1, 0),
            "left" => (0, -1),
            _ => (0, 1),
        };
        let (sheet_rows, sheet_cols) = (m.sheet_rows() as i64, m.sheet_cols() as i64);
        let (Document::Excel(book), Some(state)) = (&mut doc.doc, doc.excel.as_mut()) else {
            return;
        };
        let mut book_guard = book.borrow_mut();
        let book = &mut *book_guard;
        state.extra_selections.clear();
        let anchor = state.selection.anchor;
        // 普通跳转从活动格出发；Shift 扩选时从选区当前边缘角继续（与 SheetLens jumpToEdge 一致）
        let start = if extend
            && state.selection.kind == SelectionKind::Cells
            && !state.selection.is_single_cell()
        {
            state.selection.focus
        } else {
            anchor
        };
        let row = (start.0 as i64).clamp(0, (sheet_rows - 1).max(0));
        let col = (start.1 as i64).clamp(0, (sheet_cols - 1).max(0));
        let in_bounds = |r: i64, c: i64| r >= 0 && r < sheet_rows && c >= 0 && c < sheet_cols;
        let has_value = |book: &mut Book, r: i64, c: i64| -> bool {
            book.cells(&m.sheet, r as u32, c as u32, 1, 1)
                .ok()
                .and_then(|grid| {
                    grid.get(0)
                        .and_then(|row| row.get(0))
                        .map(|cell| !cell.text.is_empty())
                })
                .unwrap_or(false)
        };
        let next = (row + dr, col + dc);
        let target = if in_bounds(next.0, next.1) && has_value(book, next.0, next.1) {
            let mut last = next;
            loop {
                let after = (last.0 + dr, last.1 + dc);
                if in_bounds(after.0, after.1) && has_value(book, after.0, after.1) {
                    last = after;
                } else {
                    break;
                }
            }
            last
        } else {
            let last_row = if dr > 0 { sheet_rows - 1 } else { 0 };
            let last_col = if dc > 0 { sheet_cols - 1 } else { 0 };
            let boundary = if dr != 0 {
                (last_row, col)
            } else {
                (row, last_col)
            };
            let mut probe = next;
            let mut found = None;
            while in_bounds(probe.0, probe.1) {
                if has_value(book, probe.0, probe.1) {
                    found = Some(probe);
                    break;
                }
                probe = (probe.0 + dr, probe.1 + dc);
            }
            found.unwrap_or(boundary)
        };
        let target = (target.0 as u32, target.1 as u32);
        match state.selection.kind {
            SelectionKind::Cells if extend => {
                state.selection = excel::range_with_merges(&m, anchor, target);
            }
            _ => {
                let (r, c) = excel::snap_to_merge(&m, target.0, target.1);
                state.selection = Selection::cell(r, c);
            }
        }
        excel::ensure_selection_visible(state, &m);
        cx.notify();
    }

    fn page_selection(&mut self, dir: i64, extend: bool, cx: &mut Context<Self>) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let Some(state) = doc.excel.as_mut() else {
            return;
        };
        let Some(m) = state.metrics.clone() else {
            return;
        };
        state.extra_selections.clear();
        let (_, vp_h) = state.viewport_size();
        let (_, header_h) = excel::header_dims(state, &m);
        let (_, frz_h) = excel::freeze_px(state, &m);
        let page_h = ((vp_h - header_h - frz_h as f64) / state.zoom).max(24.0);
        let target_y = if dir > 0 {
            state.scroll_y + page_h
        } else {
            (state.scroll_y - page_h).max(0.0)
        };
        let first = excel::index_at(&m.row_offsets, state.scroll_y) as i64;
        let target = excel::index_at(&m.row_offsets, target_y) as i64;
        let delta = (target - first).max(1) * dir;
        let rows = m.rows() as i64;
        let clamp_r = |v: i64| v.clamp(0, (rows - 1).max(0)) as u32;
        match state.selection.kind {
            SelectionKind::All => state.selection = Selection::cell(0, 0),
            SelectionKind::Rows => {
                if extend {
                    state.selection.focus = (
                        clamp_r(state.selection.focus.0 as i64 + delta),
                        state.selection.anchor.1,
                    );
                } else {
                    let row = clamp_r(state.selection.anchor.0 as i64 + delta);
                    let col = state.selection.anchor.1;
                    state.selection.anchor = (row, col);
                    state.selection.focus = (row, col);
                }
            }
            SelectionKind::Cols => {}
            SelectionKind::Cells => {
                let anchor = state.selection.anchor;
                let anchor_merge = excel::merge_containing(&m, anchor.0, anchor.1);
                if extend {
                    let edge = if !state.selection.is_single_cell() {
                        state.selection.focus
                    } else if let Some(am) = anchor_merge {
                        (am.row + am.rows - 1, am.col + am.cols - 1)
                    } else {
                        anchor
                    };
                    let to = (clamp_r(edge.0 as i64 + delta), edge.1);
                    state.selection = excel::range_with_merges(&m, anchor, to);
                } else {
                    let mut row = clamp_r(anchor.0 as i64 + delta) as i64;
                    let col = anchor.1;
                    if let Some(am) = anchor_merge {
                        if delta > 0 {
                            row = row.max((am.row + am.rows) as i64);
                        } else {
                            row = row.min(am.row as i64 - 1);
                        }
                    }
                    let row = clamp_r(row);
                    let (r, c) = excel::snap_to_merge(&m, row, col);
                    state.selection = Selection::cell(r, c);
                }
            }
        }
        excel::ensure_selection_visible(state, &m);
        cx.notify();
    }

    fn row_edge(&mut self, to_start: bool, extend: bool, cx: &mut Context<Self>) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let Some(state) = doc.excel.as_mut() else {
            return;
        };
        let Some(m) = state.metrics.clone() else {
            return;
        };
        state.extra_selections.clear();
        let last_col = m.sheet_cols().saturating_sub(1);
        let target = if to_start { 0 } else { last_col };
        match state.selection.kind {
            SelectionKind::Cells => {
                let anchor = state.selection.anchor;
                let anchor_merge = excel::merge_containing(&m, anchor.0, anchor.1);
                if extend {
                    let edge = if !state.selection.is_single_cell() {
                        state.selection.focus
                    } else if let Some(am) = anchor_merge {
                        (am.row + am.rows - 1, am.col + am.cols - 1)
                    } else {
                        anchor
                    };
                    let to = (edge.0.min(m.sheet_rows().saturating_sub(1)), target);
                    state.selection = excel::range_with_merges(&m, anchor, to);
                } else {
                    let row = anchor.0;
                    let mut col = target as i64;
                    if let Some(am) = anchor_merge {
                        if target as i64 > anchor.1 as i64 {
                            col = col.max((am.col + am.cols) as i64);
                        } else if (target as i64) < anchor.1 as i64 {
                            col = col.min(am.col as i64 - 1);
                        }
                    }
                    let col = col.clamp(0, last_col as i64) as u32;
                    let (r, c) = excel::snap_to_merge(&m, row, col);
                    state.selection = Selection::cell(r, c);
                }
            }
            SelectionKind::Cols => {
                if extend {
                    state.selection.focus.1 = target;
                } else {
                    let row = state.selection.anchor.0;
                    state.selection = Selection {
                        kind: SelectionKind::Cols,
                        anchor: (row, target),
                        focus: (row, target),
                        bounds: None,
                    };
                }
            }
            _ => return,
        }
        excel::ensure_selection_visible(state, &m);
        cx.notify();
    }

    fn goto_corner(&mut self, start: bool, extend: bool, cx: &mut Context<Self>) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let Some(state) = doc.excel.as_mut() else {
            return;
        };
        let Some(m) = state.metrics.clone() else {
            return;
        };
        state.extra_selections.clear();
        let target = if start {
            (0, 0)
        } else {
            (
                m.sheet_rows().saturating_sub(1),
                m.sheet_cols().saturating_sub(1),
            )
        };
        if extend {
            let anchor = state.selection.anchor;
            state.selection = excel::range_with_merges(&m, anchor, target);
        } else {
            let (r, c) = excel::snap_to_merge(&m, target.0, target.1);
            state.selection = Selection::cell(r, c);
        }
        excel::ensure_selection_visible(state, &m);
        cx.notify();
    }

    /// 形状覆盖在单元格之上：按下落在某个形状的矩形内就抓住它拖动。
    fn try_start_shape_drag(&mut self, ev: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        let hit = {
            let Some(state) = self.active_doc().and_then(|doc| doc.excel.as_ref()) else {
                return false;
            };
            let Some(m) = state.metrics.clone() else {
                return false;
            };
            if m.layout.drawings.is_empty() || state.split.is_some() {
                return false;
            }
            let (ox, oy) = state.origin.get();
            let (header_w, header_h) = excel::header_dims(state, &m);
            let z = state.zoom;
            let offsets = state
                .shape_offsets
                .get(&state.sheet)
                .cloned()
                .unwrap_or_default();
            let mut found = None;
            for (index, shape) in m.layout.drawings.iter().enumerate().rev() {
                let (bx, by, bw, bh) = excel::shape_doc_box(&m, shape);
                let (dx, dy) = offsets.get(&index).copied().unwrap_or((0.0, 0.0));
                let sx = ox as f64 + header_w + (bx as f64 + dx - state.scroll_x) * z;
                let sy = oy as f64 + header_h + (by as f64 + dy - state.scroll_y) * z;
                let sw = bw as f64 * z;
                let sh = bh as f64 * z;
                let x = ev.position.x.as_f32() as f64;
                let y = ev.position.y.as_f32() as f64;
                if x >= sx && x <= sx + sw.max(4.0) && y >= sy && y <= sy + sh.max(4.0) {
                    found = Some((index, state.sheet.clone(), dx, dy));
                    break;
                }
            }
            found
        };
        let Some((index, sheet, dx, dy)) = hit else {
            return false;
        };
        self.record_session_edit();
        self.shape_drag = Some(ShapeDragState {
            index,
            sheet,
            start_x: ev.position.x.as_f32(),
            start_y: ev.position.y.as_f32(),
            start_offset: (dx, dy),
        });
        if let Some(state) = self.active_doc_mut().and_then(|doc| doc.excel.as_mut()) {
            state.dragging = false;
        }
        cx.notify();
        true
    }

    /// 拖动形状：按指针位移更新会话内的形状偏移（SheetLens ShapeLayer drag）。
    pub(crate) fn update_shape_drag(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let Some(drag) = self.shape_drag.clone() else {
            return;
        };
        let Some(state) = self.active_doc_mut().and_then(|doc| doc.excel.as_mut()) else {
            return;
        };
        if state.sheet != drag.sheet {
            return;
        }
        let z = state.zoom.max(0.01) as f32;
        let offset = (
            drag.start_offset.0 + (x - drag.start_x) as f64 / z as f64,
            drag.start_offset.1 + (y - drag.start_y) as f64 / z as f64,
        );
        state
            .shape_offsets
            .entry(drag.sheet)
            .or_default()
            .insert(drag.index, offset);
        cx.notify();
    }

    /// 命中分级显示沟槽里的 +/- 或角落层级按钮并执行（SheetLens outlineActionAt）。
    fn try_outline_action(&mut self, ev: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        enum Hit {
            RowGroup(crate::views::excel::OutlineGroup),
            ColGroup(crate::views::excel::OutlineGroup),
            RowLevel(u32),
            ColLevel(u32),
        }
        let hit = {
            let Some(state) = self.active_doc().and_then(|doc| doc.excel.as_ref()) else {
                return false;
            };
            let Some(m) = state.metrics.clone() else {
                return false;
            };
            let outline = state.outline(&m.layout);
            if outline.rows.is_none() && outline.cols.is_none() {
                return false;
            }
            let (ox, oy) = state.origin.get();
            let local_x = ev.position.x.as_f32() - ox;
            let local_y = ev.position.y.as_f32() - oy;
            let (header_w, header_h) = excel::header_dims(state, &m);
            let header_w = header_w as f32;
            let header_h = header_h as f32;
            let z = state.zoom as f32;
            let z64 = state.zoom;
            let strip = excel::OUTLINE_STRIP_W * z;
            let pad = excel::OUTLINE_PAD * z;
            let row_gutter = outline.row_gutter() * z;
            let col_gutter = outline.col_gutter() * z;
            let row_band_x = row_gutter;
            let row_band_w = (header_w - row_gutter).max(0.0);
            let col_band_y = col_gutter;
            let col_band_h = (header_h - col_gutter).max(0.0);
            let mut hit = None;
            // 左上角层级按钮
            if local_x >= 0.0 && local_x < header_w && local_y >= 0.0 && local_y < header_h {
                if let Some(rows) = &outline.rows {
                    for index in 0..rows.strips {
                        let size = strip.min(col_band_h).max(0.0);
                        let bx = pad + index as f32 * strip;
                        let by = col_band_y + (col_band_h - size) / 2.0;
                        if local_x >= bx && local_x < bx + size && local_y >= by && local_y < by + size {
                            hit = Some(Hit::RowLevel(index));
                            break;
                        }
                    }
                }
                if hit.is_none() {
                    if let Some(cols) = &outline.cols {
                        for index in 0..cols.strips {
                            let size = strip.min(row_band_w).max(0.0);
                            let bx = row_band_x + (row_band_w - size) / 2.0;
                            let by = pad + index as f32 * strip;
                            if local_x >= bx && local_x < bx + size && local_y >= by && local_y < by + size {
                                hit = Some(Hit::ColLevel(index));
                                break;
                            }
                        }
                    }
                }
            }
            let row_y = |row: u32| -> Option<f32> {
                if row >= m.sheet_rows() || m.hidden_rows.contains(&row) {
                    return None;
                }
                let frz = state.frozen_rows(&m);
                let y = if row < frz {
                    (m.row_offsets[row as usize] * z64) as f32
                } else {
                    ((m.row_offsets[row as usize] - state.scroll_y) * z64) as f32
                };
                Some(header_h + y)
            };
            let col_x = |col: u32| -> Option<f32> {
                if col >= m.sheet_cols() || m.hidden_cols.contains(&col) {
                    return None;
                }
                let frz = state.frozen_cols(&m);
                let x = if col < frz {
                    (m.col_offsets[col as usize] * z64) as f32
                } else {
                    ((m.col_offsets[col as usize] - state.scroll_x) * z64) as f32
                };
                Some(header_w + x)
            };
            if hit.is_none() && local_x >= 0.0 && local_x < row_gutter && local_y >= header_h {
                if let Some(rows) = &outline.rows {
                    for group in &rows.groups {
                        let Some(sy) = row_y(group.summary) else { continue };
                        let row_h_px = (m.row_h(group.summary) * z64) as f32;
                        let size = strip.min(row_h_px).max(0.0);
                        let bx = pad + (group.level.saturating_sub(1)) as f32 * strip
                            + (strip - size) / 2.0;
                        let by = sy + (row_h_px - size) / 2.0;
                        if local_x >= bx && local_x < bx + size && local_y >= by && local_y < by + size {
                            hit = Some(Hit::RowGroup(*group));
                            break;
                        }
                    }
                }
            }
            if hit.is_none() && local_y >= 0.0 && local_y < col_gutter && local_x >= header_w {
                if let Some(cols) = &outline.cols {
                    for group in &cols.groups {
                        let Some(sx) = col_x(group.summary) else { continue };
                        let col_w_px = (m.col_w(group.summary) * z64) as f32;
                        let size = strip.min(col_w_px).max(0.0);
                        let bx = sx + (col_w_px - size) / 2.0;
                        let by = pad + (group.level.saturating_sub(1)) as f32 * strip
                            + (strip - size) / 2.0;
                        if local_x >= bx && local_x < bx + size && local_y >= by && local_y < by + size {
                            hit = Some(Hit::ColGroup(*group));
                            break;
                        }
                    }
                }
            }
            hit
        };
        let Some(hit) = hit else {
            return false;
        };
        let Some(state) = self.active_doc_mut().and_then(|doc| doc.excel.as_mut()) else {
            return true;
        };
        let Some(m) = state.metrics.clone() else {
            return true;
        };
        let outline = state.outline(&m.layout);
        // 组合展开/收起前记下滚动窗格左上角可见的行列：Excel 在隐藏/显示列后
        // 会锚回同一格；展开时若左上角正落在该组明细或汇总列上，则跳到组首。
        let top_col = {
            let frz_c = state.frozen_cols(&m) as usize;
            let frozen_w = m.col_offsets.get(frz_c).copied().unwrap_or(0.0);
            excel::index_at(&m.col_offsets, state.scroll_x + frozen_w) as u32
        };
        let top_row = {
            let frz_r = state.frozen_rows(&m) as usize;
            let frozen_h = m.row_offsets.get(frz_r).copied().unwrap_or(0.0);
            excel::index_at(&m.row_offsets, state.scroll_y + frozen_h) as u32
        };
        let mut row_anchor: Option<u32> = matches!(hit, Hit::RowLevel(_) | Hit::RowGroup(_))
            .then_some(top_row);
        let mut col_anchor: Option<u32> = matches!(hit, Hit::ColLevel(_) | Hit::ColGroup(_))
            .then_some(top_col);
        self.record_session_edit();
        let Some(state) = self.active_doc_mut().and_then(|doc| doc.excel.as_mut()) else {
            return true;
        };
        let sheet = state.sheet.clone();
        match hit {
            Hit::RowLevel(index) | Hit::ColLevel(index) => {
                let is_rows = matches!(hit, Hit::RowLevel(_));
                let line = if is_rows { &outline.rows } else { &outline.cols };
                if let Some(line) = line {
                    let entries: Vec<(u32, u32)> = line.levels.iter().map(|(k, v)| (*k, *v)).collect();
                    for (row, level) in entries {
                        let hidden = level > index;
                        if is_rows {
                            state
                                .hidden_row_overrides
                                .entry(sheet.clone())
                                .or_default()
                                .insert(row, hidden);
                        } else {
                            state
                                .hidden_col_overrides
                                .entry(sheet.clone())
                                .or_default()
                                .insert(row, hidden);
                        }
                    }
                }
            }
            Hit::RowGroup(group) | Hit::ColGroup(group) => {
                let is_rows = matches!(hit, Hit::RowGroup(_));
                let line = if is_rows { &outline.rows } else { &outline.cols };
                if let Some(line) = line {
                    let open = (group.from..=group.to).any(|r| {
                        if is_rows {
                            r < m.sheet_rows() && !m.hidden_rows.contains(&r)
                        } else {
                            r < m.sheet_cols() && !m.hidden_cols.contains(&r)
                        }
                    });
                    let lines: Vec<u32> = (group.from..=group.to)
                        .filter(|line_no| {
                            let level = line.levels.get(line_no).copied().unwrap_or(0);
                            // 与 SheetLens groupToggleLines 一致：收起时连同嵌套明细
                            // 一起隐藏；展开外层只显示本层，内层嵌套保持原状。
                            if open {
                                level >= group.level
                            } else {
                                level == group.level
                            }
                        })
                        .collect();
                    let top = if is_rows { top_row } else { top_col };
                    let in_detail = top >= group.from && top <= group.to;
                    let anchor = if open {
                        if in_detail { group.summary } else { top }
                    } else if in_detail || top == group.summary {
                        group.from
                    } else {
                        top
                    };
                    if is_rows {
                        row_anchor = Some(anchor);
                    } else {
                        col_anchor = Some(anchor);
                    }
                    for line_no in lines {
                        if is_rows {
                            state
                                .hidden_row_overrides
                                .entry(sheet.clone())
                                .or_default()
                                .insert(line_no, open);
                        } else {
                            state
                                .hidden_col_overrides
                                .entry(sheet.clone())
                                .or_default()
                                .insert(line_no, open);
                        }
                    }
                }
            }
        }
        state.rebuild_hidden_metrics();
        if let Some(new_m) = state.metrics.clone() {
            if let Some(start) = col_anchor {
                let frz_c = state.frozen_cols(&new_m) as u32;
                let frozen_w = new_m
                    .col_offsets
                    .get(frz_c as usize)
                    .copied()
                    .unwrap_or(0.0);
                let cols = new_m.sheet_cols();
                let start = start.max(frz_c).min(cols.saturating_sub(1));
                let target = (start..cols)
                    .find(|c| !new_m.hidden_cols.contains(c))
                    .unwrap_or(start);
                state.scroll_x = (new_m.col_offsets.get(target as usize).copied().unwrap_or(0.0)
                    - frozen_w)
                    .max(0.0);
            }
            if let Some(start) = row_anchor {
                let frz_r = state.frozen_rows(&new_m) as u32;
                let frozen_h = new_m
                    .row_offsets
                    .get(frz_r as usize)
                    .copied()
                    .unwrap_or(0.0);
                let rows = new_m.sheet_rows();
                let start = start.max(frz_r).min(rows.saturating_sub(1));
                let target = (start..rows)
                    .find(|r| !new_m.hidden_rows.contains(r))
                    .unwrap_or(start);
                state.scroll_y = (new_m.row_offsets.get(target as usize).copied().unwrap_or(0.0)
                    - frozen_h)
                    .max(0.0);
            }
            excel::clamp_scroll(state, &new_m);
        }
        cx.notify();
        true
    }

    /// 按下拆分隔线（3px 灰线两侧各 5px 手柄）：开始拖动拆分线。
    fn try_start_split_drag(&mut self, ev: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.active_doc().and_then(|doc| doc.excel.as_ref()) else {
            return false;
        };
        let Some(m) = state.metrics.clone() else {
            return false;
        };
        let Some(layout) = excel::split_layout(state, &m, state.viewport_size()) else {
            return false;
        };
        let (ox, oy) = state.origin.get();
        let local_x = ev.position.x.as_f32() - ox;
        let local_y = ev.position.y.as_f32() - oy;
        let hit = 5.0f32;
        let near_x = layout.has_x && (local_x - (layout.split_x + 1.5)).abs() <= hit;
        let near_y = layout.has_y && (local_y - (layout.split_y + 1.5)).abs() <= hit;
        let axis = match (near_x, near_y) {
            (true, true) => {
                let dx = (local_x - (layout.split_x + 1.5)).abs();
                let dy = (local_y - (layout.split_y + 1.5)).abs();
                if dx <= dy { Some(true) } else { Some(false) }
            }
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        };
        let Some(axis) = axis else {
            return false;
        };
        self.split_drag_axis = Some(axis);
        cx.notify();
        true
    }

    /// 拖动拆分隔线：把线吸附到指针最近的可见列/行边界并更新两侧滚动带。
    pub(crate) fn update_split_drag(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let Some(axis) = self.split_drag_axis else {
            return;
        };
        let Some(state) = self.active_doc_mut().and_then(|doc| doc.excel.as_mut()) else {
            return;
        };
        let Some(m) = state.metrics.clone() else {
            return;
        };
        let Some(layout) = excel::split_layout(state, &m, state.viewport_size()) else {
            return;
        };
        let Some(mut split) = state.split else {
            return;
        };
        let (ox, oy) = state.origin.get();
        let local_x = x - ox;
        let local_y = y - oy;
        let z = state.zoom.max(0.01);
        if axis {
            // 指针的屏幕位置换算成文档坐标：拆分线画在左上窗格的坐标里，要加上该窗格的滚动量
            // （同 SheetLens useSplitBars：x = (clientX - rect.left)/z + tl.left - headerW）。
            let doc_x = ((local_x - layout.header_w) as f64 / z + split.h_left).max(0.0);
            let mut best = split.h_right;
            let mut best_d = f64::INFINITY;
            for c in 0..m.sheet_cols() {
                if m.hidden_cols.contains(&c) {
                    continue;
                }
                let edge = m.col_offsets[c as usize + 1];
                let d = (edge - doc_x).abs();
                if d < best_d {
                    best_d = d;
                    best = edge;
                }
            }
            let x_doc = (best - split.h_left).max(0.0);
            split.x_doc = if x_doc < 1.0 { 0.0 } else { x_doc };
            split.h_right = if split.x_doc > 0.0 { best } else { split.h_left };
        } else {
            let doc_y = ((local_y - layout.header_h) as f64 / z + split.v_top).max(0.0);
            let mut best = split.v_bottom;
            let mut best_d = f64::INFINITY;
            for r in 0..m.sheet_rows() {
                if m.hidden_rows.contains(&r) {
                    continue;
                }
                let edge = m.row_offsets[r as usize + 1];
                let d = (edge - doc_y).abs();
                if d < best_d {
                    best_d = d;
                    best = edge;
                }
            }
            let y_doc = (best - split.v_top).max(0.0);
            split.y_doc = if y_doc < 1.0 { 0.0 } else { y_doc };
            split.v_bottom = if split.y_doc > 0.0 { best } else { split.v_top };
        }
        if split.x_doc <= 0.001 && split.y_doc <= 0.001 {
            state.split = None;
        } else {
            state.split = Some(split);
        }
        cx.notify();
    }

    /// 按下拆分窗格竖向滚动条（画布右侧两条中的一条）。
    fn try_start_split_scroll(&mut self, ev: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.active_doc().and_then(|doc| doc.excel.as_ref()) else {
            return false;
        };
        let Some(m) = state.metrics.clone() else {
            return false;
        };
        if state.split.is_none() {
            return false;
        }
        let (ox, oy) = state.origin.get();
        let local_x = ev.position.x.as_f32() - ox;
        let local_y = ev.position.y.as_f32() - oy;
        let bars = excel::split_vbars(state, &m, state.viewport_size());
        let Some(bar) = bars
            .iter()
            .find(|bar| local_x >= bar.x && local_x <= bar.x + bar.w && local_y >= bar.y && local_y <= bar.y + bar.h)
            .copied()
        else {
            return false;
        };
        let band = if bar.bottom {
            SplitScrollBand::VBottom
        } else {
            SplitScrollBand::VTop
        };
        // 顶/底三角步进按钮：按默认行高步进该滚动带（同普通竖向滚动条）。
        if bar.arrow > 0.0 && (local_y < bar.y + bar.arrow || local_y > bar.y + bar.h - bar.arrow) {
            let dir = if local_y < bar.y + bar.arrow { -1.0 } else { 1.0 };
            let Some(state) = self.active_doc_mut().and_then(|doc| doc.excel.as_mut()) else {
                return false;
            };
            let Some(mut split) = state.split else {
                return false;
            };
            let step = m.default_row_h.max(16.0);
            let value = if bar.bottom {
                &mut split.v_bottom
            } else {
                &mut split.v_top
            };
            *value = (*value + dir * step).clamp(0.0, bar.max_scroll);
            state.split = Some(split);
            cx.notify();
            return true;
        }
        let Some(state) = self.active_doc_mut().and_then(|doc| doc.excel.as_mut()) else {
            return false;
        };
        let Some(mut split) = state.split else {
            return false;
        };
        let track_top = bar.y + bar.arrow;
        let track_h = (bar.h - bar.arrow * 2.0).max(1.0);
        let share = (bar.view_doc / m.grid_height().max(1.0)).clamp(0.04, 1.0) as f32;
        let thumb_h = (track_h * share).max(24.0).min(track_h);
        let ratio = if bar.max_scroll > 0.0 {
            (bar.scroll / bar.max_scroll).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let thumb_top = track_top + (track_h - thumb_h) * ratio;
        let grab = if local_y >= thumb_top && local_y <= thumb_top + thumb_h {
            local_y - thumb_top
        } else {
            let wanted = local_y - thumb_h / 2.0;
            let track = (track_h - thumb_h).max(1e-6);
            let r = ((wanted - track_top) / track).clamp(0.0, 1.0);
            let scroll = r as f64 * bar.max_scroll;
            if bar.bottom {
                split.v_bottom = scroll;
            } else {
                split.v_top = scroll;
            }
            state.split = Some(split);
            thumb_h / 2.0
        };
        self.split_scroll_drag = Some(SplitScrollDrag {
            band,
            grab,
            track_start: track_top,
            track_len: track_h,
            max_scroll: bar.max_scroll,
            view_doc: bar.view_doc,
            content: m.grid_height(),
        });
        cx.notify();
        true
    }

    /// 水平拆分滚动条（视觉矩形 `x0..x0+w`，网格局部坐标）上按下：三角按钮步进该带、
    /// 滑块开始拖动或点轨道跳转，拖动状态记下视觉轨道几何。
    fn press_split_hbar(
        &mut self,
        band: SplitScrollBand,
        x0: f32,
        w: f32,
        view_doc: f64,
        max_scroll: f64,
        scroll: f64,
        local_x: f32,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.active_doc_mut().and_then(|doc| doc.excel.as_mut()) else {
            return;
        };
        let Some(m) = state.metrics.clone() else {
            return;
        };
        let content = m.grid_width();
        let Some(press) = split_hbar_press(x0, w, view_doc, max_scroll, content, scroll, local_x)
        else {
            return;
        };
        let Some(mut split) = state.split else {
            return;
        };
        let right = band == SplitScrollBand::HRight;
        match press {
            HBarPress::Arrow(dir) => {
                let step = m.default_col_px.max(32.0);
                let band_ref = if right {
                    &mut split.h_right
                } else {
                    &mut split.h_left
                };
                *band_ref = (*band_ref + dir as f64 * step).clamp(0.0, max_scroll);
                state.split = Some(split);
                self.split_scroll_drag = None;
            }
            HBarPress::Drag {
                grab,
                track_x,
                track_len,
            } => {
                self.split_scroll_drag = Some(SplitScrollDrag {
                    band,
                    grab,
                    track_start: track_x,
                    track_len,
                    max_scroll,
                    view_doc,
                    content,
                });
            }
            HBarPress::Jump {
                scroll: value,
                grab,
                track_x,
                track_len,
            } => {
                if right {
                    split.h_right = value;
                } else {
                    split.h_left = value;
                }
                state.split = Some(split);
                self.split_scroll_drag = Some(SplitScrollDrag {
                    band,
                    grab,
                    track_start: track_x,
                    track_len,
                    max_scroll,
                    view_doc,
                    content,
                });
            }
        }
        cx.notify();
    }

    /// 标签行里拆分横向滚动条宿主按下：按宿主的实际矩形分派左右两条
    /// （标签短时左条从标签末尾画到拆分线，右条从拆分线 + 3px 到末尾留 16px 槽）。
    pub(crate) fn split_tab_hbar_mouse_down(&mut self, window_x: f32, cx: &mut Context<Self>) {
        let info = {
            let Some(doc) = self.active_doc() else {
                return;
            };
            let Some(state) = doc.excel.as_ref() else {
                return;
            };
            let Some(m) = state.metrics.clone() else {
                return;
            };
            if state.split.is_none() {
                return;
            }
            let Some(layout) = excel::split_layout(state, &m, state.viewport_size()) else {
                return;
            };
            let (ox, _) = state.origin.get();
            let bars = excel::split_hbars(state, &m, state.viewport_size());
            (ox, layout, bars)
        };
        let (ox, layout, bars) = info;
        let local_x = window_x - ox;
        let (left_x0, left_x1) =
            excel::split_tab_left_bar_span_with(&layout, self.sheet_bar_width);
        if left_x1 - left_x0 > 0.5 && local_x >= left_x0 && local_x <= left_x1 {
            if let Some(bar) = bars.iter().find(|bar| !bar.right).copied() {
                self.press_split_hbar(
                    SplitScrollBand::HLeft,
                    left_x0,
                    left_x1 - left_x0,
                    bar.view_doc,
                    bar.max_scroll,
                    bar.scroll,
                    local_x,
                    cx,
                );
            }
            return;
        }
        let (right_x0, right_x1) = excel::split_tab_right_bar_span(&layout);
        if right_x1 - right_x0 > 0.5 && local_x >= right_x0 && local_x <= right_x1 {
            if let Some(bar) = bars.iter().find(|bar| bar.right).copied() {
                self.press_split_hbar(
                    SplitScrollBand::HRight,
                    right_x0,
                    right_x1 - right_x0,
                    bar.view_doc,
                    bar.max_scroll,
                    bar.scroll,
                    local_x,
                    cx,
                );
            }
        }
    }

    /// 网格底部 16px 行里的拆分横向滚动条按下：条的位置就是 `split_hbars` 的几何。
    pub(crate) fn split_hbar_mouse_down(
        &mut self,
        right: bool,
        window_x: f32,
        cx: &mut Context<Self>,
    ) {
        let info = {
            let Some(state) = self.active_doc().and_then(|doc| doc.excel.as_ref()) else {
                return;
            };
            let Some(m) = state.metrics.clone() else {
                return;
            };
            if state.split.is_none() {
                return;
            }
            let (ox, _) = state.origin.get();
            let bars = excel::split_hbars(state, &m, state.viewport_size());
            (ox, bars)
        };
        let (ox, bars) = info;
        let local_x = window_x - ox;
        let Some(bar) = bars.iter().find(|bar| bar.right == right).copied() else {
            return;
        };
        let band = if right {
            SplitScrollBand::HRight
        } else {
            SplitScrollBand::HLeft
        };
        self.press_split_hbar(
            band,
            bar.x,
            bar.w,
            bar.view_doc,
            bar.max_scroll,
            bar.scroll,
            local_x,
            cx,
        );
    }

    /// 点击拆分横向滚动条两端的三角按钮：按默认列宽步进对应滚动带（h_left / h_right）。
    pub fn split_hscroll_step(&mut self, right: bool, dir: i32, cx: &mut Context<Self>) {
        let Some(state) = self.active_doc_mut().and_then(|doc| doc.excel.as_mut()) else {
            return;
        };
        let Some(m) = state.metrics.clone() else {
            return;
        };
        let Some(mut split) = state.split else {
            return;
        };
        let bars = excel::split_hbars(state, &m, state.viewport_size());
        let Some(bar) = bars.iter().find(|bar| bar.right == right).copied() else {
            return;
        };
        let step = m.default_col_px.max(32.0);
        let band = if right {
            &mut split.h_right
        } else {
            &mut split.h_left
        };
        *band = (*band + dir as f64 * step).clamp(0.0, bar.max_scroll);
        state.split = Some(split);
        cx.notify();
    }

    /// 拖动拆分窗格滚动条：按按下时记下的轨道几何与指针位置更新对应滚动带。
    pub(crate) fn update_split_scroll_drag(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let Some(drag) = self.split_scroll_drag else {
            return;
        };
        let Some(state) = self.active_doc_mut().and_then(|doc| doc.excel.as_mut()) else {
            return;
        };
        let Some(mut split) = state.split else {
            return;
        };
        let (ox, oy) = state.origin.get();
        let pos = match drag.band {
            SplitScrollBand::VTop | SplitScrollBand::VBottom => y - oy,
            SplitScrollBand::HLeft | SplitScrollBand::HRight => x - ox,
        };
        let share = (drag.view_doc / drag.content.max(1.0)).clamp(0.04, 1.0) as f32;
        let thumb = (drag.track_len * share).max(24.0).min(drag.track_len);
        let max_thumb = (drag.track_len - thumb).max(0.0);
        let top = (pos - drag.grab).clamp(drag.track_start, drag.track_start + max_thumb);
        let ratio = if max_thumb > 0.0 {
            ((top - drag.track_start) / max_thumb).clamp(0.0, 1.0) as f64
        } else {
            0.0
        };
        let value = ratio * drag.max_scroll;
        match drag.band {
            SplitScrollBand::VTop => split.v_top = value,
            SplitScrollBand::VBottom => split.v_bottom = value,
            SplitScrollBand::HLeft => split.h_left = value,
            SplitScrollBand::HRight => split.h_right = value,
        }
        state.split = Some(split);
        cx.notify();
    }

    /// 指针是否落在列头/行头边界（向右/向下 4px 内）；返回 (是否列, 下标)。
    fn resize_boundary_at(
        state: &ExcelState,
        m: &excel::SheetMetrics,
        pos: Point<Pixels>,
    ) -> Option<(bool, u32)> {
        if state.split.is_some() || !state.headings(m) {
            return None;
        }
        let (ox, oy) = state.origin.get();
        let local_x = pos.x.as_f32() - ox;
        let local_y = pos.y.as_f32() - oy;
        let (header_w, header_h) = excel::header_dims(state, m);
        let z = state.zoom;
        let handle = 4.0f64;
        if local_y >= 0.0 && (local_y as f64) < header_h && (local_x as f64) >= header_w {
            let frz = state.frozen_cols(m);
            for c in 0..m.sheet_cols() {
                if m.hidden_cols.contains(&c) {
                    continue;
                }
                let edge = m.col_offsets[c as usize + 1];
                let scroll = if c + 1 <= frz { 0.0 } else { state.scroll_x };
                let x = header_w + (edge - scroll) * z;
                if ((local_x as f64) - x).abs() <= handle * z.max(0.5) {
                    return Some((true, c));
                }
            }
        }
        if local_x >= 0.0 && (local_x as f64) < header_w && (local_y as f64) >= header_h {
            let frz = state.frozen_rows(m);
            for r in 0..m.sheet_rows() {
                if m.hidden_rows.contains(&r) {
                    continue;
                }
                let edge = m.row_offsets[r as usize + 1];
                let scroll = if r + 1 <= frz { 0.0 } else { state.scroll_y };
                let y = header_h + (edge - scroll) * z;
                if ((local_y as f64) - y).abs() <= handle * z.max(0.5) {
                    return Some((false, r));
                }
            }
        }
        None
    }

    /// 列头/行头边界按下：双击自适应列宽/行高，否则开始拖拽调整尺寸。
    fn try_start_resize(
        &mut self,
        ev: &MouseDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let target = {
            let Some(state) = self.active_doc().and_then(|doc| doc.excel.as_ref()) else {
                return false;
            };
            let Some(m) = state.metrics.clone() else {
                return false;
            };
            let Some(target) = Self::resize_boundary_at(state, &m, ev.position) else {
                return false;
            };
            let (col, index) = target;
            let size = if col {
                m.col_w(index)
            } else {
                m.row_h(index)
            };
            (col, index, size)
        };
        let (col, index, size) = target;
        self.record_session_edit();
        if ev.click_count >= 2 {
            self.autofit_axis(col, index, cx);
            cx.notify();
            return true;
        }
        let Some((
            sheet,
            ox,
            oy,
            header_w,
            header_h,
            view_w,
            view_h,
            zoom,
            at,
            start_scroll_x,
            start_scroll_y,
        )) = self.active_doc().and_then(|doc| doc.excel.as_ref()).and_then(|state| {
                let m = state.metrics.as_ref()?;
                let (ox, oy) = state.origin.get();
                let (header_w, header_h) = excel::header_dims(state, m);
                let (vw, vh) = state.viewport.get();
                let z = state.zoom;
                let frz = if col {
                    state.frozen_cols(m)
                } else {
                    state.frozen_rows(m)
                };
                let scroll = if index + 1 <= frz {
                    0.0
                } else if col {
                    state.scroll_x
                } else {
                    state.scroll_y
                };
                let at = if col {
                    ox + header_w as f32
                        + ((m.col_offsets[index as usize] + size - scroll) * z) as f32
                } else {
                    oy + header_h as f32
                        + ((m.row_offsets[index as usize] + size - scroll) * z) as f32
                };
                Some((
                    state.sheet.clone(),
                    ox,
                    oy,
                    header_w as f32,
                    header_h as f32,
                    vw,
                    vh,
                    z,
                    at,
                    state.scroll_x,
                    state.scroll_y,
                ))
            })
        else {
            return true;
        };
        let _ = (header_w, header_h);
        let guide = if col {
            ResizeGuide {
                col: true,
                at,
                from: oy,
                to: oy + if view_h > 0.0 { view_h } else { 600.0 },
                size,
                x: ev.position.x.as_f32() + 12.0,
                y: ev.position.y.as_f32() + 12.0,
            }
        } else {
            ResizeGuide {
                col: false,
                at,
                from: ox,
                to: ox + if view_w > 0.0 { view_w } else { 800.0 },
                size,
                x: ev.position.x.as_f32() + 12.0,
                y: ev.position.y.as_f32() + 12.0,
            }
        };
        let _ = zoom;
        self.resize_pointer = None;
        self.resize_scroll_running = false;
        self.resize_scroll_gen = self.resize_scroll_gen.wrapping_add(1);
        self.resize_drag = Some(ResizeDrag {
            col,
            index,
            start: if col {
                ev.position.x.as_f32()
            } else {
                ev.position.y.as_f32()
            },
            start_size: size,
            sheet,
            start_scroll_x,
            start_scroll_y,
        });
        self.resize_guide = Some(guide);
        cx.notify();
        true
    }

    /// 拖拽列宽/行高：实时更新会话尺寸覆盖并重算网格偏移。
    pub(crate) fn update_resize_drag(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        self.resize_pointer = Some((x, y));
        let Some(drag) = self.resize_drag.clone() else {
            return;
        };
        let updated = {
            let Some(doc) = self.active_doc_mut() else {
                return;
            };
            let Some(state) = doc.excel.as_mut() else {
                return;
            };
            if state.sheet != drag.sheet {
                return;
            }
            let Some(m) = state.metrics.clone() else {
                return;
            };
            let z = state.zoom.max(0.01);
            let (ox, oy) = state.origin.get();
            let (header_w, header_h) = excel::header_dims(state, &m);
            // 视图滚动也算指针位移（拖动到边缘自动滚动时，边界继续跟着指针）。
            let scroll_dx = state.scroll_x - drag.start_scroll_x;
            let scroll_dy = state.scroll_y - drag.start_scroll_y;
            let (at, new_size) = if drag.col {
                let delta = ((x - drag.start) as f64 + scroll_dx) / z;
                let size = (drag.start_size + delta).round().clamp(1.0, 640.0);
                state
                    .col_widths
                    .entry(drag.sheet.clone())
                    .or_default()
                    .insert(drag.index, size);
                state.rebuild_hidden_metrics();
                let Some(new_m) = state.metrics.clone() else {
                    return;
                };
                let frz = state.frozen_cols(&new_m);
                let scroll = if drag.index + 1 <= frz { 0.0 } else { state.scroll_x };
                let at = ox
                    + header_w as f32
                    + ((new_m.col_offsets[drag.index as usize] + size - scroll) * z) as f32;
                (at, size)
            } else {
                let delta = ((y - drag.start) as f64 + scroll_dy) / z;
                let size = (drag.start_size + delta).round().clamp(1.0, 409.0);
                state
                    .row_heights
                    .entry(drag.sheet.clone())
                    .or_default()
                    .insert(drag.index, size);
                state.rebuild_hidden_metrics();
                let Some(new_m) = state.metrics.clone() else {
                    return;
                };
                let frz = state.frozen_rows(&new_m);
                let scroll = if drag.index + 1 <= frz { 0.0 } else { state.scroll_y };
                let at = oy
                    + header_h as f32
                    + ((new_m.row_offsets[drag.index as usize] + size - scroll) * z) as f32;
                (at, size)
            };
            excel::clamp_scroll(state, &state.metrics.clone().unwrap_or(m));
            (at, new_size)
        };
        let (at, new_size) = updated;
        if let Some(guide) = self.resize_guide.as_mut() {
            guide.at = at;
            guide.size = new_size;
            guide.x = x + 12.0;
            guide.y = y + 12.0;
        }
        self.ensure_resize_autoscroll(cx);
        cx.notify();
    }

    /// 拖拽列宽/行高时指针停在网格视口之外：启动约 60fps 的滚动循环（同 SheetLens 的 resize
    /// 边缘自动滚动：列宽只横向滚、行高只纵向滚，滚动后再按指针位置重算边界）。
    fn ensure_resize_autoscroll(&mut self, cx: &mut Context<Self>) {
        if self.resize_scroll_running {
            return;
        }
        let Some((ptr_x, ptr_y)) = self.resize_pointer else {
            return;
        };
        let Some(drag) = self.resize_drag.clone() else {
            return;
        };
        let outside = self
            .active_doc()
            .and_then(|doc| {
                let state = doc.excel.as_ref()?;
                if state.sheet != drag.sheet {
                    return Some(false);
                }
                let m = state.metrics.as_ref()?;
                let (vp_w, vp_h) = state.viewport_size();
                let (ox, oy) = state.origin.get();
                let (header_w, header_h) = excel::header_dims_for(state, m, (vp_w, vp_h));
                let left = ox as f64 + header_w;
                let top = oy as f64 + header_h;
                let right = ox as f64 + vp_w as f64;
                let bottom = oy as f64 + vp_h as f64;
                let x = ptr_x as f64;
                let y = ptr_y as f64;
                Some(if drag.col {
                    x < left || x > right
                } else {
                    y < top || y > bottom
                })
            })
            .unwrap_or(false);
        if !outside {
            return;
        }
        self.resize_scroll_running = true;
        self.resize_scroll_gen = self.resize_scroll_gen.wrapping_add(1);
        let generation = self.resize_scroll_gen;
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(16))
                .await;
            let cont = this.update(cx, |this, cx| this.resize_autoscroll_tick(generation, cx));
            if !matches!(cont, Ok(true)) {
                break;
            }
        })
        .detach();
    }

    fn resize_autoscroll_tick(&mut self, generation: u64, cx: &mut Context<Self>) -> bool {
        if generation != self.resize_scroll_gen {
            return false;
        }
        let Some((ptr_x, ptr_y)) = self.resize_pointer else {
            self.resize_scroll_running = false;
            return false;
        };
        let Some(drag) = self.resize_drag.clone() else {
            self.resize_scroll_running = false;
            return false;
        };
        let scrolled = self.active_doc_mut().and_then(|doc| {
            let state = doc.excel.as_mut()?;
            if state.sheet != drag.sheet {
                return None;
            }
            let m = state.metrics.clone()?;
            let (vp_w, vp_h) = state.viewport_size();
            let (ox, oy) = state.origin.get();
            let (header_w, header_h) = excel::header_dims_for(state, &m, (vp_w, vp_h));
            let left = ox as f64 + header_w;
            let top = oy as f64 + header_h;
            let right = ox as f64 + vp_w as f64;
            let bottom = oy as f64 + vp_h as f64;
            let speed = |delta: f64| (delta * 0.6).clamp(-40.0, 40.0);
            let before = (state.scroll_x, state.scroll_y);
            if drag.col {
                let x = ptr_x as f64;
                if x < left {
                    state.scroll_x = (state.scroll_x + speed(x - left)).max(0.0);
                } else if x > right {
                    state.scroll_x = (state.scroll_x + speed(x - right)).max(0.0);
                }
            } else {
                let y = ptr_y as f64;
                if y < top {
                    state.scroll_y = (state.scroll_y + speed(y - top)).max(0.0);
                } else if y > bottom {
                    state.scroll_y = (state.scroll_y + speed(y - bottom)).max(0.0);
                }
            }
            if (state.scroll_x - before.0).abs() <= 1e-9
                && (state.scroll_y - before.1).abs() <= 1e-9
            {
                return Some(false);
            }
            excel::clamp_scroll(state, &m);
            Some(true)
        });
        match scrolled {
            Some(true) => {
                self.update_resize_drag(ptr_x, ptr_y, cx);
                true
            }
            _ => {
                self.resize_scroll_running = false;
                false
            }
        }
    }

    /// 双击列头/行头边界：按当前内容自适应列宽/行高（同 SheetLens useGridSizing）。
    fn autofit_axis(&mut self, col: bool, index: u32, cx: &mut Context<Self>) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let OpenDoc { doc, excel, .. } = doc;
        let (Document::Excel(book), Some(state)) = (&mut *doc, excel.as_mut()) else {
            return;
        };
        let mut book_guard = book.borrow_mut();
        let book = &mut *book_guard;
        let Some(m) = state.metrics.clone() else {
            return;
        };
        let sheet = state.sheet.clone();
        if col {
            if index >= m.sheet_cols() {
                return;
            }
            let rows = m.sheet_rows();
            let grid = book
                .cells(&sheet, 0, index, rows, 1)
                .unwrap_or_default();
            let mut widest = 0.0f64;
            let mut found = false;
            for r in 0..rows as usize {
                if let Some(text) = grid
                    .get(r)
                    .and_then(|row| row.get(0))
                    .map(|cell| cell.text.as_str())
                    .filter(|text| !text.is_empty())
                {
                    let _ = text;
                    found = true;
                    let width = estimate_text_width(
                        grid.get(r)
                            .and_then(|row| row.get(0))
                            .map(|cell| cell.text.as_str())
                            .unwrap_or(""),
                    );
                    widest = widest.max(width);
                }
            }
            let width = if found {
                widest.ceil().clamp(1.0, 640.0)
            } else {
                m.default_col_px
            };
            state
                .col_widths
                .entry(sheet)
                .or_default()
                .insert(index, width);
        } else {
            if index >= m.sheet_rows() {
                return;
            }
            let cols = m.sheet_cols();
            let grid = book.cells(&sheet, index, 0, 1, cols).unwrap_or_default();
            let mut tallest = m.default_row_h.max(1.0);
            for c in 0..cols {
                if excel::merge_containing(&m, index, c).is_some() {
                    continue;
                }
                let Some(text) = grid
                    .get(0)
                    .and_then(|row| row.get(c as usize))
                    .map(|cell| cell.text.as_str())
                    .filter(|text| !text.is_empty())
                else {
                    continue;
                };
                let patch = state
                    .formats
                    .get(&sheet)
                    .and_then(|map| map.get(&(index, c)));
                let base = excel::style_at(&m, index, c);
                let style = match patch {
                    Some(patch) => Some(excel::apply_format(base, patch)),
                    None => base.cloned(),
                };
                let wrap = style.as_ref().map(|s| s.wrap).unwrap_or(false);
                let size_px = style
                    .as_ref()
                    .and_then(|s| s.size_px)
                    .filter(|s| *s > 0.0)
                    .unwrap_or(m.layout.font_size_px)
                    .max(1.0);
                let lines = if wrap {
                    let avail = (m.col_w(c) - 5.0).max(1.0);
                    let plain = (estimate_text_width(text) - 18.0).max(0.0);
                    ((plain / avail).ceil() as usize)
                        .max(1)
                        .max(text.lines().count())
                } else {
                    1
                };
                tallest = tallest.max(lines as f64 * size_px * 1.269);
            }
            state
                .row_heights
                .entry(sheet)
                .or_default()
                .insert(index, tallest.ceil().clamp(1.0, 409.0));
        }
        state.rebuild_hidden_metrics();
        cx.notify();
    }

    /// Shift+Space / Ctrl+Space：把选区扩展为整行 / 整列（SheetLens rowsBetween / colsBetween）。
    fn select_axis(&mut self, rows: bool, cx: &mut Context<Self>) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let Some(state) = doc.excel.as_mut() else {
            return;
        };
        let Some(m) = state.metrics.clone() else {
            return;
        };
        state.extra_selections.clear();
        let (r0, r1) = state.selection.row_range(m.rows());
        let (c0, c1) = state.selection.col_range(m.cols());
        let active = state.selection.anchor;
        if rows {
            state.selection = Selection {
                kind: SelectionKind::Rows,
                anchor: (r0, active.1),
                focus: (r1, active.1),
                bounds: None,
            };
        } else {
            state.selection = Selection {
                kind: SelectionKind::Cols,
                anchor: (active.0, c0),
                focus: (active.0, c1),
                bounds: None,
            };
        }
        let _ = active;
        excel::ensure_selection_visible(state, &m);
        cx.notify();
    }

    /// Alt+PageUp/PageDown：光标移到同行的左/右一屏处（SheetLens 横向翻屏）。
    fn page_selection_across(&mut self, dir: i64, cx: &mut Context<Self>) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let Some(state) = doc.excel.as_mut() else {
            return;
        };
        let Some(m) = state.metrics.clone() else {
            return;
        };
        state.extra_selections.clear();
        let (vp_w, vp_h) = state.viewport_size();
        let (hw, _) = excel::header_dims(state, &m);
        let across = ((vp_w - hw) / state.zoom).max(1.0);
        let from = state.selection.anchor;
        let x = m.col_offsets.get(from.1 as usize).copied().unwrap_or(0.0)
            + dir as f64 * across;
        let max_col = m.sheet_cols().saturating_sub(1);
        let col = excel::index_at(&m.col_offsets, x.max(0.0)).min(max_col as usize) as u32;
        let row = from.0.min(m.sheet_rows().saturating_sub(1));
        state.selection = Selection::cell(row, col);
        let _ = vp_h;
        excel::ensure_selection_visible(state, &m);
        cx.notify();
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let Some(state) = doc.excel.as_mut() else {
            return;
        };
        let Some(m) = state.metrics.clone() else {
            return;
        };
        state.extra_selections.clear();
        state.selection = Selection {
            kind: SelectionKind::All,
            anchor: (0, 0),
            focus: (m.sheet_rows().saturating_sub(1), m.sheet_cols().saturating_sub(1)),
            bounds: None,
        };
        cx.notify();
    }

    fn collapse_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.excel.as_mut() {
                // Escape 先撤掉复制选框（SheetLens 语义），没有选框时再收拢选区
                if state.copied.take().is_some() {
                    state.copied_since = None;
                    cx.notify();
                    return;
                }
                if !state.extra_selections.is_empty() {
                    state.extra_selections.clear();
                    let (row, col) = state.selection.anchor;
                    state.selection = Selection::cell(row, col);
                    state.dragging = false;
                    cx.notify();
                    return;
                }
                if !state.selection.is_single_cell() {
                    let (row, col) = state.selection.anchor;
                    state.selection = Selection::cell(row, col);
                    state.dragging = false;
                    cx.notify();
                }
            }
        }
    }

    /// 网格右键（对应 SheetLens useGridPointer.handleContextMenu）：命中单元格时移动光标并
    /// 打开菜单 + 迷你工具栏；行列标题菜单作用于整行整列且不弹迷你工具栏；角落只弹单元格菜单。
    pub(crate) fn on_grid_right_click(&mut self, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        self.close_cell_editor(false, cx);
        self.clear_hover_tip(cx);
        let Some(index) = self.active else {
            return;
        };
        let mut next_menu: Option<GridMenuState> = None;
        let mut next_mini: Option<MiniToolbarState> = None;
        let mx = ev.position.x.as_f32();
        let my = ev.position.y.as_f32();
        if let Some(OpenDoc { doc, excel, .. }) = self.docs.get_mut(index) {
            if let (Document::Excel(book), Some(state)) = (&mut *doc, excel.as_mut()) {
                let mut book_guard = book.borrow_mut();
                let book = &mut *book_guard;
                if let Some(m) = state.metrics.clone() {
                    match Self::hit_grid(state, &m, ev.position) {
                        GridHit::Corner => {
                            // SheetLens：角落不移动光标、不弹迷你工具栏，菜单仍作用于当前活动格
                            let (ar, ac) = state.selection.anchor;
                            next_menu = Some(build_cell_menu(book, &m, ar, ac, mx, my));
                        }
                        GridHit::Cell(row, col) => {
                            if !selection_covers(&state.selection, &m, row, col)
                                && !state
                                    .extra_selections
                                    .iter()
                                    .any(|area| selection_covers(area, &m, row, col))
                            {
                                let (r, c) = excel::snap_to_merge(&m, row, col);
                                state.selection = Selection::cell(r, c);
                                state.focus_at = None;
                            }
                            let (ar, ac) = state.selection.anchor;
                            next_menu = Some(build_cell_menu(book, &m, ar, ac, mx, my));
                            next_mini = Some(MiniToolbarState {
                                x: mx,
                                y: my,
                                rect: None,
                                viewport: None,
                            });
                        }
                        GridHit::RowHeader(row) => {
                            let keep = selection_axis_span(&state.selection, &m, true)
                                .is_some_and(|(a, b)| row >= a && row <= b);
                            if !keep {
                                let col = state.selection.anchor.1;
                                state.selection = Selection {
                                    kind: SelectionKind::Rows,
                                    anchor: (row, col),
                                    focus: (row, col),
                                    bounds: None,
                                };
                                state.focus_at = None;
                            }
                            next_menu = Some(GridMenuState {
                                sheet: m.sheet.clone(),
                                target: MenuTarget::Row,
                                index: row,
                                cell: state.selection.anchor,
                                x: mx,
                                y: my,
                                text: String::new(),
                                note: None,
                                dropdown: None,
                            });
                        }
                        GridHit::ColHeader(col) => {
                            let keep = selection_axis_span(&state.selection, &m, false)
                                .is_some_and(|(a, b)| col >= a && col <= b);
                            if !keep {
                                let row = state.selection.anchor.0;
                                state.selection = Selection {
                                    kind: SelectionKind::Cols,
                                    anchor: (row, col),
                                    focus: (row, col),
                                    bounds: None,
                                };
                                state.focus_at = None;
                            }
                            next_menu = Some(GridMenuState {
                                sheet: m.sheet.clone(),
                                target: MenuTarget::Col,
                                index: col,
                                cell: state.selection.anchor,
                                x: mx,
                                y: my,
                                text: String::new(),
                                note: None,
                                dropdown: None,
                            });
                        }
                    }
                }
            }
        }
        let keep_preview = next_menu.as_ref().is_some_and(|menu| {
            self.note_preview
                .as_ref()
                .is_some_and(|(sheet, row, col)| {
                    *sheet == menu.sheet && (*row, *col) == menu.cell
                })
        });
        if !keep_preview {
            self.note_preview = None;
        }
        self.context_menu = next_menu;
        self.mini_toolbar = next_mini;
        self.font_menu_open = false;
        self.value_list = None;
        self.palette = None;
        self.filter_popup = None;
        self.popup_menu = None;
        self.sheet_list_menu = None;
        if self.context_menu.is_some() {
            cx.stop_propagation();
        }
        cx.notify();
    }

    pub(crate) fn copy_selection(&mut self, cx: &mut Context<Self>) {
        let mut tsv: Option<String> = None;
        let mut html: Option<String> = None;
        let mut too_big = false;
        if let Some(index) = self.active {
            if let Some(OpenDoc { doc, excel, .. }) = self.docs.get_mut(index) {
                if let (Document::Excel(book), Some(state)) = (&mut *doc, excel.as_mut()) {
                    let mut book_guard = book.borrow_mut();
                    let book = &mut *book_guard;
                    if let Some(m) = state.metrics.clone() {
                        let (r0, c0, r1, c1) = excel::selection_rect(&state.selection, &m);
                        state.copied = Some((r0, c0, r1, c1));
                        state.copied_since = Some(std::time::Instant::now());
                        tsv = excel::selection_tsv(book, state);
                        too_big = tsv.is_none();
                        if !too_big {
                            html = excel::selection_html(book, state);
                        }
                    }
                }
            }
        }
        if let Some(text) = tsv {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            if let Some(html) = html {
                crate::ui::clipboard::set_rich(&text, &html);
            }
            cx.notify();
        } else if too_big {
            self.error = Some(crate::i18n::t("grid.selectionTooLarge"));
            cx.notify();
        }
    }

}

/// 单元格菜单的状态：活动格文本、批注与列表验证规则（对应 SheetLens useGridMenu）。
fn build_cell_menu(
    book: &mut Book,
    m: &excel::SheetMetrics,
    row: u32,
    col: u32,
    x: f32,
    y: f32,
) -> GridMenuState {
    let text = book
        .cells(&m.sheet, row, col, 1, 1)
        .ok()
        .and_then(|grid| {
            grid.get(0)
                .and_then(|line| line.get(0))
                .map(|cell| cell.text.clone())
        })
        .unwrap_or_default();
    let note = m
        .layout
        .notes
        .iter()
        .find(|n| n.row == row && n.col == col)
        .map(|n| n.text.clone());
    let dropdown = m
        .layout
        .validations
        .iter()
        .find(|rule| {
            rule.kind == "list"
                && !rule.hide_dropdown
                && rule.ranges.iter().any(|range| {
                    row >= range.row
                        && row < range.row + range.rows
                        && col >= range.col
                        && col < range.col + range.cols
                })
        })
        .cloned();
    GridMenuState {
        sheet: m.sheet.clone(),
        target: MenuTarget::Cell,
        index: row,
        cell: (row, col),
        x,
        y,
        text,
        note,
        dropdown,
    }
}

/// 指针是否落在活动格的数据验证下拉小按钮上（几何与 paint_validation_button 一致）。
fn validation_button_at(
    state: &ExcelState,
    m: &excel::SheetMetrics,
    position: Point<Pixels>,
) -> Option<(u32, u32)> {
    if state.split.is_some() || state.selection.kind != SelectionKind::Cells {
        return None;
    }
    let (row, col) = state.selection.anchor;
    if row as usize >= m.row_offsets.len().saturating_sub(1)
        || col as usize >= m.col_offsets.len().saturating_sub(1)
    {
        return None;
    }
    if m.hidden_rows.contains(&row) || m.hidden_cols.contains(&col) {
        return None;
    }
    let rule = m.layout.validations.iter().find(|rule| {
        rule.kind == "list"
            && !rule.hide_dropdown
            && rule.ranges.iter().any(|range| {
                row >= range.row
                    && row < range.row + range.rows
                    && col >= range.col
                    && col < range.col + range.cols
            })
    })?;
    let _ = rule;
    let (vp_w, vp_h) = state.viewport_size();
    let (ox, oy) = state.origin.get();
    let (header_w, header_h) = excel::header_dims(state, m);
    let z = state.zoom;
    let zf = z as f32;
    let frz_r = state.frozen_rows(m);
    let frz_c = state.frozen_cols(m);
    let scroll_x = if col < frz_c { 0.0 } else { state.scroll_x };
    let scroll_y = if row < frz_r { 0.0 } else { state.scroll_y };
    let x = ox + header_w as f32
        + ((m.col_offsets[col as usize] - scroll_x) * z) as f32;
    let y = oy + header_h as f32
        + ((m.row_offsets[row as usize] - scroll_y) * z) as f32;
    let w = m.col_w(col) as f32 * zf;
    let h_doc = m.row_h(row) as f32;
    let h = h_doc * zf;
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let size_doc = 16.0f32.min((h_doc - 2.0).max(9.0));
    let size = size_doc * zf;
    let bx = x + w - zf;
    let by = y + h - size - 2.0 * zf;
    let px_ = position.x.as_f32();
    let py_ = position.y.as_f32();
    if px_ < bx || px_ > bx + size || py_ < by || py_ > by + size {
        return None;
    }
    if px_ < ox + header_w as f32
        || py_ < oy + header_h as f32
        || px_ > ox + vp_w as f32
        || py_ > oy + vp_h as f32
    {
        return None;
    }
    Some((row, col))
}

/// 当前选区是否已覆盖 (row, col)（SheetLens handleContextMenu：覆盖时不改变选区）。
/// Ctrl+点击追加/取消一块选区（SheetLens toggleArea / withArea）：
/// 点在已有附加块上移除该块；点在当前活动块上时把它撤掉并提升最后一块；否则把当前块收进附加列表。
fn toggle_area_selection(
    state: &mut ExcelState,
    m: &excel::SheetMetrics,
    target: Selection,
    row: u32,
    col: u32,
    _rows: bool,
) {
    if let Some(index) = state
        .extra_selections
        .iter()
        .position(|area| selection_covers(area, m, row, col))
    {
        state.extra_selections.remove(index);
        return;
    }
    if selection_covers(&state.selection, m, row, col) {
        if let Some(promoted) = state.extra_selections.pop() {
            state.selection = promoted;
        }
        return;
    }
    let old = state.selection;
    state.extra_selections.push(old);
    state.selection = target;
    state.focus_at = None;
}

fn selection_covers(
    selection: &Selection,
    m: &excel::SheetMetrics,
    row: u32,
    col: u32,
) -> bool {
    match selection.kind {
        SelectionKind::All => true,
        SelectionKind::Rows => {
            let (r0, r1) = selection.row_range(m.rows());
            row >= r0 && row <= r1
        }
        SelectionKind::Cols => {
            let (c0, c1) = selection.col_range(m.cols());
            col >= c0 && col <= c1
        }
        SelectionKind::Cells => {
            let (r0, r1) = selection.row_range(m.rows());
            let (c0, c1) = selection.col_range(m.cols());
            row >= r0 && row <= r1 && col >= c0 && col <= c1
        }
    }
}

/// 指针是否落在自动筛选表头的下拉按钮上；命中返回该按钮对应的数据列（合并标题映射到锚点列）。
fn filter_button_at(
    state: &ExcelState,
    m: &excel::SheetMetrics,
    position: Point<Pixels>,
) -> Option<u32> {
    if state.split.is_some() {
        return None;
    }
    let filter = state.effective_auto_filter(m)?;
    let fr = filter.row;
    if fr >= m.sheet_rows() || m.hidden_rows.contains(&fr) {
        return None;
    }
    let GridHit::Cell(row, col) = Peekpad::hit_grid(state, m, position) else {
        return None;
    };
    if row != fr || col < filter.col || col >= filter.col + filter.cols {
        return None;
    }
    if m.hidden_cols.contains(&col) || filter.hidden_buttons.contains(&col) {
        return None;
    }
    let vp = state.viewport_size();
    let (header_w, header_h) = excel::header_dims_for(state, m, vp);
    let (cx0, cy0) = state.origin.get();
    let z = state.zoom;
    let frz_c = state.frozen_cols(m);
    let frz_r = state.frozen_rows(m);
    let scroll_x = if col < frz_c { 0.0 } else { state.scroll_x };
    let scroll_y = if row < frz_r { 0.0 } else { state.scroll_y };
    let x = cx0 as f64 + header_w + (m.col_offsets[col as usize] - scroll_x) * z;
    let y = cy0 as f64 + header_h + (m.row_offsets[row as usize] - scroll_y) * z;
    let w = m.col_w(col) * z;
    let h = m.row_h(row) * z;
    let size = (h - 2.0).min(17.0);
    if size < 2.0 {
        return None;
    }
    let bx = x + w - 1.0 - size;
    let by = y + h - 1.0 - size;
    let px_ = position.x.as_f32() as f64;
    let py_ = position.y.as_f32() as f64;
    if px_ < bx || px_ > bx + size || py_ < by || py_ > by + size {
        return None;
    }
    let mut data_col = col;
    for mr in &m.layout.merges {
        if fr >= mr.row
            && fr < mr.row + mr.rows
            && col >= mr.col
            && col < mr.col + mr.cols
        {
            data_col = mr.col;
            break;
        }
    }
    Some(data_col)
}



fn is_wide_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
    )
}

/// 与 SheetLens gridMetrics.estimateWidth 一致：宽字符 13.5、其他 7.4 + 18 单元格内边距。
fn estimate_text_width(text: &str) -> f64 {
    let mut width = 0.0;
    for ch in text.chars() {
        width += if is_wide_char(ch) { 13.5 } else { 7.4 };
    }
    width + 18.0
}
