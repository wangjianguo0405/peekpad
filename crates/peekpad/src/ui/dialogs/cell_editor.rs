//! 只读单元格文字层（对应 SheetLens CellEditor / useGridEditing）：双击或 F2 在单元格上
//! 打开可选中复制的文字层，Escape / Enter / 点击网格其余位置关闭；不写回工作簿。

use gpui::{
    AnyElement, Context, Hsla, MouseButton, MouseDownEvent, Rgba, Window, div, prelude::*, px,
};
use peekpad_core::Document;

use crate::app::Peekpad;
use crate::theme;
use crate::ui::text_field::CellEditorSkin;
use crate::views::excel::{self, GridPaint};

/// 只读文字层里与画布一致的逐段着色：富文本 run 的颜色（带 `<rPr>` 却未写颜色的 run 用自动墨色）
/// 叠加会话里的按字符字体颜色（对应 SheetLens CellEditor 的 `textRuns`）。
fn editor_color_highlights(
    g: &GridPaint,
    row: u32,
    col: u32,
    text: &str,
    base: Hsla,
) -> Vec<(std::ops::Range<usize>, Hsla)> {
    let file_runs = g.rich.get(&(row, col));
    let own = g.text_colors.get(&(row, col)).map(Vec::as_slice).unwrap_or(&[]);
    if file_runs.is_none() && own.is_empty() {
        return Vec::new();
    }
    let chars: Vec<(usize, usize)> = text
        .char_indices()
        .map(|(start, ch)| (start, start + ch.len_utf8()))
        .collect();
    // None 表示沿用整格基础色。
    let mut colors: Vec<Option<Hsla>> = vec![None; chars.len()];
    if let Some(runs) = file_runs {
        let default_ink: Hsla = theme::foreground().into();
        let mut at = 0usize;
        for run in runs {
            let run_start = at;
            let run_end = at + run.text.len();
            for (index, (start, _)) in chars.iter().enumerate() {
                if *start >= run_start && *start < run_end {
                    colors[index] = match run
                        .color
                        .as_deref()
                        .and_then(theme::parse_hex)
                        .map(Into::into)
                    {
                        Some(color) => Some(color),
                        None if run.font.is_some() => Some(default_ink),
                        None => None,
                    };
                }
            }
            at = run_end;
        }
    }
    for run in own {
        let parsed: Option<Hsla> = run
            .color
            .as_deref()
            .and_then(theme::parse_hex)
            .map(Into::into);
        for (index, (start, _)) in chars.iter().enumerate() {
            if *start >= run.start && *start < run.end {
                colors[index] = parsed;
            }
        }
    }
    let mut out: Vec<(std::ops::Range<usize>, Hsla)> = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let Some(color) = colors[index] else {
            index += 1;
            continue;
        };
        if color == base {
            index += 1;
            continue;
        }
        let start = chars[index].0;
        let mut end = chars[index].1;
        index += 1;
        while index < chars.len() && colors[index] == Some(color) {
            end = chars[index].1;
            index += 1;
        }
        out.push((start..end, color));
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct CellEditorState {
    pub path: std::path::PathBuf,
    pub sheet: String,
    pub row: u32,
    pub col: u32,
    pub kind: &'static str,
}

/// 最近一帧只读文字层的实际边框（窗口坐标）与底色，供无头测试断言。
#[derive(Clone, Copy)]
pub struct CellEditorBox {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub background: Rgba,
}

impl Peekpad {
    /// 在指定单元格（合并格吸附到左上锚点）打开只读文字层；空格子不打开。
    pub fn open_cell_editor_at(
        &mut self,
        row: u32,
        col: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let opened = if let Some(doc) = self.active_doc_mut() {
            let crate::app::OpenDoc {
                path,
                doc,
                excel: state,
                ..
            } = doc;
            let Some(state) = state.as_ref() else {
                return false;
            };
            let Some(m) = state.metrics.as_ref() else {
                return false;
            };
            let (row, col) = crate::views::excel::snap_to_merge(m, row, col);
            let cell = match &*doc {
                Document::Excel(book) => book
                    .borrow_mut()
                    .cells(&m.sheet, row, col, 1, 1)
                    .ok()
                    .and_then(|grid| {
                        grid.get(0)
                            .and_then(|line| line.get(0))
                            .map(|cell| (cell.text.clone(), cell.kind))
                    }),
                _ => None,
            };
            match cell {
                Some((text, kind)) if !text.is_empty() => {
                    Some((path.clone(), m.sheet.clone(), row, col, text, kind))
                }
                _ => None,
            }
        } else {
            None
        };
        let Some((path, sheet, row, col, text, kind)) = opened else {
            return false;
        };
        self.cell_editor = Some(CellEditorState {
            path,
            sheet,
            row,
            col,
            kind,
        });
        self.cell_editor_kept_selection = None;
        self.context_menu = None;
        self.mini_toolbar = None;
        self.font_menu_open = false;
        self.palette = None;
        self.filter_popup = None;
        self.value_list = None;
        self.popup_menu = None;
        self.sheet_list_menu = None;
        self.cell_editor_input.update(cx, |field, cx| {
            field.set_value(text, cx);
            field.select_all(cx);
        });
        let handle = self.cell_editor_input.read(cx).focus_handle.clone();
        window.focus(&handle, cx);
        self.cell_editor_focus_pending = true;
        cx.notify();
        true
    }

    /// F2：在当前活动单元格打开只读文字层。
    pub fn open_cell_editor_here(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((row, col)) = self
            .active_doc()
            .and_then(|doc| doc.excel.as_ref())
            .filter(|state| state.selection.kind == crate::views::excel::SelectionKind::Cells)
            .map(|state| state.selection.anchor)
        else {
            return false;
        };
        self.open_cell_editor_at(row, col, window, cx)
    }

    pub fn close_cell_editor(&mut self, refocus: bool, cx: &mut Context<Self>) -> bool {
        self.cell_editor_focus_pending = false;
        if self.cell_editor.take().is_some() {
            if refocus {
                self.refocus_pending = true;
            }
            cx.notify();
            true
        } else {
            false
        }
    }

    /// 点击功能区等编辑层外区域关闭前，记住只读文字层的选区，
    /// 让随后的字体颜色操作仍能作用于这段文字（SheetLens keptStretch）。
    pub(crate) fn remember_cell_editor_selection(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.cell_editor.clone() else {
            return;
        };
        if let Some(range) = self.cell_editor_input.read(cx).selected_byte_range() {
            self.cell_editor_kept_selection = Some((
                editor.path,
                editor.sheet,
                editor.row,
                editor.col,
                range,
            ));
        }
    }

    /// 工作表/工作簿切换或关闭编辑层时清空状态与暂存选区。
    pub fn reset_cell_editor(&mut self, refocus: bool, cx: &mut Context<Self>) {
        self.cell_editor_kept_selection = None;
        self.cell_editor_opened_by_click = false;
        self.cell_editor_focus_pending = false;
        self.close_cell_editor(refocus, cx);
    }

    pub(crate) fn render_cell_editor(
        &self,
        grid_paint: Option<&GridPaint>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let editor = self.cell_editor.as_ref()?;
        let g = grid_paint?;
        let doc = self.active_doc()?;
        let state = doc.excel.as_ref()?;
        if doc.path != editor.path || state.sheet != editor.sheet {
            return None;
        }
        let m = state.metrics.as_ref()?;
        if m.hidden_rows.contains(&editor.row) || m.hidden_cols.contains(&editor.col) {
            return None;
        }
        let z = state.zoom;
        let merge = excel::merge_containing(m, editor.row, editor.col);
        let (r0, r1, c0, c1) = merge
            .map(|mr| (mr.row, mr.row + mr.rows, mr.col, mr.col + mr.cols))
            .unwrap_or((editor.row, editor.row + 1, editor.col, editor.col + 1));
        let frz_r = state.frozen_rows(m);
        let frz_c = state.frozen_cols(m);
        let scroll_x = if editor.col < frz_c { 0.0 } else { state.scroll_x };
        let scroll_y = if editor.row < frz_r { 0.0 } else { state.scroll_y };
        let col_x = |c: usize| -> f64 {
            m.col_offsets.get(c).copied().unwrap_or_else(|| m.grid_width())
        };
        let row_y = |r: usize| -> f64 {
            m.row_offsets.get(r).copied().unwrap_or_else(|| m.grid_height())
        };
        let cell_x = ((col_x(c0 as usize) - scroll_x) * z) as f32;
        let cell_y = ((row_y(r0 as usize) - scroll_y) * z) as f32;
        let cell_w = (((col_x(c1 as usize) - col_x(c0 as usize)) * z) as f32).max(1.0);
        let cell_h = (((row_y(r1 as usize) - row_y(r0 as usize)) * z) as f32).max(1.0);
        let text = self.cell_editor_input.read(cx).text();
        let layout = excel::cell_editor_layout(
            window,
            g,
            editor.row,
            editor.col,
            editor.kind,
            &text,
            cell_x,
            cell_y,
            cell_w,
            cell_h,
        );
        let skin = CellEditorSkin {
            font: layout.font.clone(),
            font_size: layout.font_size,
            line_height: layout.line_height,
            color: layout.color,
            align: layout.align,
            text_left: layout.text_left,
            text_top: layout.text_top,
            text_width: layout.text_width,
            wrap: layout.wrap,
            rtl: layout.rtl,
            color_highlights: editor_color_highlights(
                g,
                editor.row,
                editor.col,
                &text,
                layout.color,
            ),
        };
        let field = self.cell_editor_input.clone();
        if field.read(cx).cell_skin.as_ref() != Some(&skin) {
            field.update(cx, |field, cx| {
                field.cell_skin = Some(skin);
                cx.notify();
            });
        }
        let (ox, oy) = state.origin.get();
        let (header_w, header_h) = excel::header_dims(state, m);
        let (vw, vh) = state.viewport.get();
        let clip_left = ox + header_w as f32;
        let clip_top = oy + header_h as f32;
        let clip_w = (vw - header_w as f32).max(0.0);
        let clip_h = (vh - header_h as f32).max(0.0);
        self.cell_editor_box.set(Some(CellEditorBox {
            left: clip_left + layout.left,
            top: clip_top + layout.top,
            width: layout.width,
            height: layout.height,
            background: layout.background.into(),
        }));
        let editor_element = div()
            .id("cell-editor")
            .absolute()
            .left(px(layout.left))
            .top(px(layout.top))
            .w(px(layout.width))
            .h(px(layout.height))
            .overflow_hidden()
            .bg(layout.background)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
            )
            .child(field.into_any_element())
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .border_2()
                    .border_color(theme::selection_ink()),
            );
        Some(
            div()
                .id("cell-editor-clip")
                .absolute()
                .left(px(clip_left))
                .top(px(clip_top))
                .w(px(clip_w))
                .h(px(clip_h))
                .overflow_hidden()
                .child(editor_element)
                .into_any_element(),
        )
    }
}
