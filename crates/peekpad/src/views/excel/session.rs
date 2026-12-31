use std::collections::{HashMap, HashSet};

use gpui::{Context, Point, Pixels};
use peekpad_core::Document;
use peekpad_core::excel::{AutoFilter, CellStyle};

use crate::app::{OpenDoc, PaletteKind, PalettePopup, Peekpad};
use crate::theme;
use crate::ui::dialogs::filter_popup::FilterPopup;
use crate::views::excel;
use crate::views::excel::{ExcelState, SelectionKind, TextColorRun};

impl Peekpad {
    // ── 视图开关、缩放与冻结 ────────────────────────────────────────────────

    pub fn toggle_grid_lines(&mut self, cx: &mut Context<Self>) {
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.excel.as_mut() {
                if let Some(m) = state.metrics.clone() {
                    state.show_grid_lines = Some(!state.grid_lines(&m));
                    cx.notify();
                }
            }
        }
    }

    pub fn toggle_headings(&mut self, cx: &mut Context<Self>) {
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.excel.as_mut() {
                if let Some(m) = state.metrics.clone() {
                    state.show_headings = Some(!state.headings(&m));
                    excel::clamp_scroll(state, &m);
                    cx.notify();
                }
            }
        }
    }

    pub fn toggle_freeze(&mut self, cx: &mut Context<Self>) {
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.excel.as_mut() {
                if let Some(m) = state.metrics.clone() {
                    excel::toggle_freeze(state, &m);
                    cx.notify();
                }
            }
        }
    }

    /// View > 拆分：在活动单元格左上角劈开窗格，四块各有自己的滚动带；与冻结互斥。
    pub fn toggle_split(&mut self, cx: &mut Context<Self>) {
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.excel.as_mut() {
                let Some(m) = state.metrics.clone() else {
                    return;
                };
                if let Some(prev) = state.split.take() {
                    // 关闭拆分回到左上窗格的位置（Excel 行为）
                    state.scroll_x = prev.h_left;
                    state.scroll_y = prev.v_top;
                    excel::clamp_scroll(state, &m);
                } else {
                    state.freeze = Some((0, 0));
                    let (vp_w, vp_h) = state.viewport_size();
                    let (hw, hh) = excel::header_dims(state, &m);
                    let z = state.zoom;
                    let view_w = ((vp_w - hw) / z).max(1.0);
                    let view_h = ((vp_h - hh) / z).max(1.0);
                    let h_left = state.scroll_x;
                    let v_top = state.scroll_y;
                    let (ar, ac) = state.selection.anchor;
                    // 拆分线穿过活动单元格的左上角。在 A1 没有可劈出的窗格，Excel 把窗口
                    // 对半劈开：线落在这格下方/右侧最近的列/行边界（同 SheetLens：把 A1 换成
                    // 屏幕中点处的列与行，再按该单元格的左上角定位拆分线）。
                    let (split_col, split_row) = if ac == 0 && ar == 0 {
                        let col = excel::index_at(&m.col_offsets, h_left + view_w / 2.0) as u32;
                        let row = excel::index_at(&m.row_offsets, v_top + view_h / 2.0) as u32;
                        (col, row)
                    } else {
                        (ac, ar)
                    };
                    let col_ok = split_col > 0 && (split_col as usize) < m.cols() as usize;
                    let row_ok = split_row > 0 && (split_row as usize) < m.rows() as usize;
                    let h_right = if col_ok {
                        m.col_offsets[split_col as usize]
                    } else {
                        h_left
                    };
                    let v_bottom = if row_ok {
                        m.row_offsets[split_row as usize]
                    } else {
                        v_top
                    };
                    let x_doc = (h_right - h_left).max(0.0);
                    let y_doc = (v_bottom - v_top).max(0.0);
                    if x_doc > 0.001 || y_doc > 0.001 {
                        state.split = Some(excel::SplitView {
                            x_doc: if x_doc > 0.001 { x_doc } else { 0.0 },
                            y_doc: if y_doc > 0.001 { y_doc } else { 0.0 },
                            v_top,
                            v_bottom,
                            h_left,
                            h_right,
                            focus_right: false,
                            focus_bottom: false,
                        });
                    }
                }
                cx.notify();
            }
        }
    }

    /// 数据选项卡的分级显示：按选区组合行/列，或取消组合（SheetLens applyOutline）。
    pub fn apply_outline_command(&mut self, action: &str, cx: &mut Context<Self>) {
        let Some(state) = self.active_doc_mut().and_then(|doc| doc.excel.as_mut()) else {
            return;
        };
        let Some(m) = state.metrics.clone() else {
            return;
        };
        let Some((r0, c0, r1, c1)) = Self::selection_bounds(state, &m) else {
            return;
        };
        let r0 = r0.min(m.sheet_rows().saturating_sub(1));
        let r1 = r1.min(m.sheet_rows().saturating_sub(1));
        let c0 = c0.min(m.sheet_cols().saturating_sub(1));
        let c1 = c1.min(m.sheet_cols().saturating_sub(1));
        let sheet = state.sheet.clone();
        let outline = state.session_outline.entry(sheet).or_default();
        match action {
            "rows" => outline.added_rows.push((r0, r1)),
            "cols" => outline.added_cols.push((c0, c1)),
            _ => {
                let rows_axis = state.selection.kind != SelectionKind::Cols;
                let (from, to) = if rows_axis { (r0, r1) } else { (c0, c1) };
                let (added, removed) = if rows_axis {
                    (&mut outline.added_rows, &mut outline.removed_rows)
                } else {
                    (&mut outline.added_cols, &mut outline.removed_cols)
                };
                removed.push((from, to));
                added.retain(|(start, end)| *end < from || *start > to);
            }
        }
        cx.notify();
    }

    // ── 会话内格式 / 填充颜色 / 字体颜色 ─────────────────────────────────────

    /// 活动单元格最终生效的样式（文件样式 + 会话格式补丁）。
    pub fn active_cell_style(&self) -> Option<CellStyle> {
        let state = self.active_doc()?.excel.as_ref()?;
        let m = state.metrics.as_ref()?;
        let (row, col) = state.selection.anchor;
        let base = excel::style_at(m, row, col);
        let patch = state
            .formats
            .get(&state.sheet)
            .and_then(|map| map.get(&(row, col)));
        Some(match patch {
            Some(patch) => excel::apply_format(base, patch),
            None => base.cloned().unwrap_or_default(),
        })
    }

    pub fn active_theme_colors(&self) -> Vec<String> {
        if let Some(doc) = self.active_doc() {
            if let Document::Excel(book) = &doc.doc {
                return book.borrow().info.theme_colors.clone();
            }
        }
        Vec::new()
    }

    fn selection_bounds(
        state: &ExcelState,
        m: &excel::SheetMetrics,
    ) -> Option<(u32, u32, u32, u32)> {
        Self::area_bounds(&state.selection, m)
    }

    fn area_bounds(
        selection: &excel::Selection,
        m: &excel::SheetMetrics,
    ) -> Option<(u32, u32, u32, u32)> {
        let (rows, cols) = (m.rows(), m.cols());
        let (r0, r1) = selection.row_range(rows);
        let (c0, c1) = selection.col_range(cols);
        let last_row = rows.saturating_sub(1);
        let last_col = cols.saturating_sub(1);
        let sr = m.sheet_rows().saturating_sub(1);
        let sc = m.sheet_cols().saturating_sub(1);
        match selection.kind {
            SelectionKind::Cells => Some((
                r0.min(last_row),
                c0.min(last_col),
                r1.min(last_row),
                c1.min(last_col),
            )),
            SelectionKind::Rows => Some((r0.min(sr), 0, r1.min(sr), sc)),
            SelectionKind::Cols => Some((0, c0.min(sc), sr, c1.min(sc))),
            SelectionKind::All => Some((0, 0, sr, sc)),
        }
    }

    /// 当前选区（活动块 + Ctrl 追加的附加块）各自的绝对矩形。
    fn selection_rects(
        state: &ExcelState,
        m: &excel::SheetMetrics,
    ) -> Vec<(u32, u32, u32, u32)> {
        let mut out = Vec::new();
        for area in std::iter::once(&state.selection).chain(state.extra_selections.iter()) {
            if let Some(rect) = Self::area_bounds(area, m) {
                out.push(rect);
            }
        }
        out
    }

    pub fn apply_cell_format(&mut self, patch: excel::CellFormat, cx: &mut Context<Self>) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let Some(state) = doc.excel.as_mut() else {
            return;
        };
        let Some(m) = state.metrics.clone() else {
            return;
        };
        let rects = Self::selection_rects(state, &m);
        if rects.is_empty() {
            return;
        }
        self.record_session_edit();
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let Some(state) = doc.excel.as_mut() else {
            return;
        };
        let sheet = state.sheet.clone();
        let map = state.formats.entry(sheet).or_default();
        for (r0, c0, r1, c1) in rects {
            for r in r0..=r1 {
                for c in c0..=c1 {
                    map.entry((r, c)).or_default().merge_from(&patch);
                }
            }
        }
        cx.notify();
    }

    /// 用当前填充颜色给选区铺底（`None` 清除），对应 SheetLens 的审查标记。
    pub fn apply_mark_fill(&mut self, fill: Option<String>, cx: &mut Context<Self>) {
        if let Some(color) = &fill {
            if theme::parse_hex(color).is_some() {
                self.mark_color = color.clone();
                self.remember_recent_color(color);
            }
        }
        self.palette = None;
        let Some(doc) = self.active_doc_mut() else {
            cx.notify();
            return;
        };
        let Some(state) = doc.excel.as_mut() else {
            cx.notify();
            return;
        };
        let Some(m) = state.metrics.clone() else {
            cx.notify();
            return;
        };
        let rects = Self::selection_rects(state, &m);
        if rects.is_empty() {
            cx.notify();
            return;
        }
        self.record_session_edit();
        let Some(doc) = self.active_doc_mut() else {
            cx.notify();
            return;
        };
        let Some(state) = doc.excel.as_mut() else {
            cx.notify();
            return;
        };
        let sheet = state.sheet.clone();
        let map = state.marks.entry(sheet).or_default();
        for (r0, c0, r1, c1) in rects {
            match &fill {
                Some(color) => {
                    for r in r0..=r1 {
                        for c in c0..=c1 {
                            map.insert((r, c), color.clone());
                        }
                    }
                }
                None => {
                    for r in r0..=r1 {
                        for c in c0..=c1 {
                            map.remove(&(r, c));
                        }
                    }
                }
            }
        }
        cx.notify();
    }

    /// 设置选区字体颜色；`None` 恢复自动颜色。
    pub fn apply_font_color(&mut self, color: Option<String>, cx: &mut Context<Self>) {
        if let Some(value) = &color {
            if theme::parse_hex(value).is_some() {
                self.font_color = value.clone();
                self.remember_recent_color(value);
            }
        }
        self.palette = None;
        // 编辑层还开着：按实时选区着色；已因点击功能区关闭：用关闭前暂存的选区（SheetLens keptStretch）。
        let mut stretch: Option<(String, u32, u32, std::ops::Range<usize>)> = None;
        if let Some(editor) = self.cell_editor.clone() {
            if let Some(range) = self.cell_editor_input.read(cx).selected_byte_range() {
                let same_cell = self
                    .active_doc()
                    .is_some_and(|doc| doc.path == editor.path && doc.excel.as_ref().is_some_and(|state| state.sheet == editor.sheet));
                if same_cell {
                    stretch = Some((editor.sheet, editor.row, editor.col, range));
                }
            }
        } else if let Some((path, sheet, row, col, range)) = self.cell_editor_kept_selection.clone()
        {
            let same_cell = self.active_doc().is_some_and(|doc| {
                doc.path == path
                    && doc
                        .excel
                        .as_ref()
                        .is_some_and(|state| state.sheet == sheet)
            });
            if same_cell {
                stretch = Some((sheet, row, col, range));
            }
        }
        if let Some((sheet, row, col, range)) = stretch {
            self.record_session_edit();
            let map = self
                .active_doc_mut()
                .and_then(|doc| doc.excel.as_mut())
                .map(|state| state.text_colors.entry(sheet).or_default());
            if let Some(map) = map {
                map.entry((row, col)).or_default().push(TextColorRun {
                    start: range.start,
                    end: range.end,
                    color: color.clone(),
                });
            }
            cx.notify();
            return;
        }
        let patch = excel::CellFormat {
            color: Some(color),
            ..Default::default()
        };
        self.apply_cell_format(patch, cx);
        cx.notify();
    }

    pub(crate) fn remember_recent_color(&mut self, color: &str) {
        let upper = color.to_ascii_uppercase();
        self.recent_colors.retain(|existing| existing != &upper);
        self.recent_colors.insert(0, upper);
        self.recent_colors.truncate(10);
    }

    pub fn open_color_palette(
        &mut self,
        kind: PaletteKind,
        anchor: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.filter_popup = None;
        self.palette = Some(PalettePopup {
            kind,
            x: anchor.x.as_f32(),
            y: anchor.y.as_f32(),
        });
        cx.notify();
    }

    pub fn close_color_palette(&mut self, cx: &mut Context<Self>) {
        if self.palette.take().is_some() {
            cx.notify();
        }
    }

    // ── 自动筛选 ────────────────────────────────────────────────────────────

    /// 数据/开始选项卡的“筛选”：给当前区域加上自动筛选，或清除生效中的筛选。
    pub fn toggle_filter(&mut self, cx: &mut Context<Self>) {
        self.filter_popup = None;
        let Some(doc) = self.active_doc_mut() else {
            cx.notify();
            return;
        };
        let OpenDoc { doc, excel, .. } = doc;
        let (Document::Excel(book), Some(state)) = (&mut *doc, excel.as_mut()) else {
            cx.notify();
            return;
        };
        let mut book_guard = book.borrow_mut();
        let book = &mut *book_guard;
        let Some(m) = state.metrics.clone() else {
            cx.notify();
            return;
        };
        let sheet = state.sheet.clone();
        if state.effective_auto_filter(&m).is_some() {
            state.filter_off.insert(sheet.clone(), true);
            state.filter_area.remove(&sheet);
            state.filter_values.remove(&sheet);
            state.filter_hidden.remove(&sheet);
            state.rebuild_hidden_metrics();
        } else {
            let (ar, ac) = state.selection.anchor;
            if let Ok(block) = book.current_region(&sheet, ar, ac) {
                let area = AutoFilter {
                    row: block.row,
                    col: block.col,
                    rows: block.rows,
                    cols: block.cols,
                    applied: HashMap::new(),
                    custom: Vec::new(),
                    hidden_buttons: Vec::new(),
                };
                state.filter_off.insert(sheet.clone(), false);
                state.filter_area.insert(sheet.clone(), area);
                state.filter_values.remove(&sheet);
                state.filter_hidden.remove(&sheet);
                state.rebuild_hidden_metrics();
            }
        }
        cx.notify();
    }

    /// 更新某一列的筛选值（None / 空 = 清除该列筛选），重算隐藏行并重建行偏移。
    fn apply_filter_column(&mut self, data_col: u32, values: Option<Vec<String>>, cx: &mut Context<Self>) {
        self.filter_popup = None;
        let Some(doc) = self.active_doc_mut() else {
            cx.notify();
            return;
        };
        let OpenDoc { doc, excel, .. } = doc;
        let (Document::Excel(book), Some(state)) = (&mut *doc, excel.as_mut()) else {
            cx.notify();
            return;
        };
        let mut book_guard = book.borrow_mut();
        let book = &mut *book_guard;
        let Some(m) = state.metrics.clone() else {
            cx.notify();
            return;
        };
        let Some(mut filter) = state.effective_auto_filter(&m) else {
            cx.notify();
            return;
        };
        let sheet = state.sheet.clone();
        let mut map = state.filter_values.get(&sheet).cloned().unwrap_or_default();
        match values {
            Some(values) if !values.is_empty() => {
                map.insert(data_col, values);
            }
            _ => {
                map.remove(&data_col);
            }
        }
        filter.applied = map.iter().map(|(c, v)| (*c, v.clone())).collect();
        state.filter_off.insert(sheet.clone(), false);
        state.filter_area.insert(sheet.clone(), filter.clone());
        let criteria: Vec<(u32, Vec<String>)> =
            map.iter().map(|(c, v)| (*c, v.clone())).collect();
        let first = filter.row + 1;
        let last = filter
            .row
            .saturating_add(filter.rows.saturating_sub(1))
            .min(m.sheet_rows().saturating_sub(1));
        let hidden: HashSet<u32> = if criteria.is_empty() || filter.rows == 0 || first > last {
            HashSet::new()
        } else {
            match book.filter_rows(&sheet, first, last, &criteria, 2_000_000) {
                Ok(shown) => {
                    let shown_set: HashSet<u32> = shown.into_iter().collect();
                    (first..=last)
                        .filter(|row| !shown_set.contains(row))
                        .collect()
                }
                Err(_) => HashSet::new(),
            }
        };
        state.filter_values.insert(sheet.clone(), map);
        state.filter_hidden.insert(sheet.clone(), hidden.clone());
        state.rebuild_hidden_metrics();
        cx.notify();
    }

    pub(crate) fn open_filter_popup_at(&mut self, data_col: u32, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.palette = None;
        let popup = {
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
            let Some(filter) = state.effective_auto_filter(&m) else {
                return;
            };
            let sheet = state.sheet.clone();
            let first = filter.row + 1;
            let last = filter
                .row
                .saturating_add(filter.rows.saturating_sub(1))
                .min(m.sheet_rows().saturating_sub(1));
            let map = state.filter_values.get(&sheet).cloned().unwrap_or_default();
            let criteria: Vec<(u32, Vec<String>)> =
                map.iter().map(|(c, v)| (*c, v.clone())).collect();
            let values = if first <= last {
                book.column_values(&sheet, data_col, first, last, &criteria, None, 200)
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let checked: HashSet<String> = map
                .get(&data_col)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .collect();
            Some(FilterPopup {
                sheet,
                button_col: data_col,
                data_col,
                first_row: first,
                last_row: last,
                values,
                checked,
                query: String::new(),
                loading: false,
                error: None,
                x: position.x.as_f32(),
                y: position.y.as_f32(),
            })
        };
        if let Some(popup) = popup {
            self.filter_popup = Some(popup);
            self.filter_search.update(cx, |field, cx| field.clear(cx));
            cx.notify();
        }
    }

    /// 筛选弹窗顶部的值搜索：按查询词向后端重查不同值（受其它列条件影响）。
    pub(crate) fn refresh_filter_popup_values(&mut self, cx: &mut Context<Self>) {
        let Some(popup) = self.filter_popup.as_ref() else {
            return;
        };
        let query = self.filter_search.read(cx).text();
        let (sheet, col, first, last) = (
            popup.sheet.clone(),
            popup.data_col,
            popup.first_row,
            popup.last_row,
        );
        let result = {
            let Some(doc) = self.active_doc_mut() else {
                return;
            };
            let OpenDoc { doc, excel, .. } = doc;
            let (Document::Excel(book), Some(state)) = (&mut *doc, excel.as_ref()) else {
                return;
            };
            let mut book_guard = book.borrow_mut();
            let book = &mut *book_guard;
            let criteria: Vec<(u32, Vec<String>)> = state
                .filter_values
                .get(&sheet)
                .map(|map| map.iter().map(|(c, v)| (*c, v.clone())).collect())
                .unwrap_or_default();
            if first <= last {
                book.column_values(
                    &sheet,
                    col,
                    first,
                    last,
                    &criteria,
                    if query.trim().is_empty() { None } else { Some(query.as_str()) },
                    1000,
                )
            } else {
                Ok(Vec::new())
            }
        };
        if let Some(popup) = self.filter_popup.as_mut() {
            popup.query = query;
            popup.loading = false;
            match result {
                Ok(values) => {
                    popup.values = values;
                    popup.error = None;
                }
                Err(err) => {
                    popup.error = Some(err);
                }
            }
            cx.notify();
        }
    }

    pub fn toggle_filter_popup_value(&mut self, value: String, cx: &mut Context<Self>) {
        if let Some(popup) = self.filter_popup.as_mut() {
            if !popup.checked.remove(&value) {
                popup.checked.insert(value);
            }
            cx.notify();
        }
    }

    pub fn apply_filter_popup(&mut self, cx: &mut Context<Self>) {
        let Some(popup) = self.filter_popup.clone() else {
            return;
        };
        if popup.checked.is_empty() {
            self.apply_filter_column(popup.data_col, None, cx);
        } else {
            let mut values: Vec<String> = popup.checked.into_iter().collect();
            values.sort();
            self.apply_filter_column(popup.data_col, Some(values), cx);
        }
    }

    pub fn clear_filter_popup_column(&mut self, cx: &mut Context<Self>) {
        let Some(popup) = self.filter_popup.clone() else {
            return;
        };
        self.apply_filter_column(popup.data_col, None, cx);
    }

    pub fn close_filter_popup(&mut self, cx: &mut Context<Self>) {
        if self.filter_popup.take().is_some() {
            cx.notify();
        }
    }

}
