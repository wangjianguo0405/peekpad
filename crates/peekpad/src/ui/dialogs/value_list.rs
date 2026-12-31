//! 列表数据验证的下拉（对应 SheetLens `ValueList` / `validationListItems`）。
//!
//! 只读查看器不回写单元格：点选某一项只关闭列表，与 SheetLens 一致。

use std::collections::{HashMap, HashSet};

use gpui::{AnyElement, Context, MouseButton, MouseDownEvent, Window, div, prelude::*, px};
use peekpad_core::Document;
use peekpad_core::excel::Book;

use crate::app::{OpenDoc, Peekpad};
use crate::theme;
use crate::views::excel;

/// 一个列表规则能读取的最大单元格数，防止整列引用拖慢界面。
const MAX_CELLS: u64 = 10_000;

#[derive(Clone, Debug)]
pub struct ValueListPopup {
    pub sheet: String,
    pub row: u32,
    pub col: u32,
    /// 单元格左下角（窗口坐标），渲染时按视口夹紧。
    pub x: f32,
    pub y: f32,
    pub items: Vec<String>,
    /// 由 Alt+Down 打开（焦点在列表上，方向键移动高亮）；由指针打开时为 false。
    pub trigger_keyboard: bool,
    /// 键盘打开时方向键走过的高亮项。
    pub active: Option<usize>,
}

/// 规则允许的值：内联 `"a,b,c"`、单元格引用（可带工作表名），
/// 以及先经工作簿定义名称（`<definedName>`）转成上述两种之一。
pub(crate) fn validation_list_items(
    book: &mut Book,
    current_sheet: &str,
    formula: Option<&str>,
    names: &HashMap<String, String>,
) -> Vec<String> {
    let mut text = formula.unwrap_or("").trim().to_owned();
    let mut seen: HashSet<String> = HashSet::new();
    for _ in 0..4 {
        if text.is_empty() {
            break;
        }
        let bare = text
            .strip_prefix('=')
            .map(str::trim)
            .unwrap_or(text.as_str())
            .to_owned();
        text = bare;
        if text.starts_with('"') {
            break;
        }
        let Some(target) = defined_name(names, &text) else {
            break;
        };
        if target.eq_ignore_ascii_case(&text) || !seen.insert(target.clone()) {
            break;
        }
        text = target;
    }
    if text.is_empty() {
        return Vec::new();
    }
    if let Some(rest) = text.strip_prefix('"') {
        let inner = rest.strip_suffix('"').unwrap_or(rest).replace("\"\"", "\"");
        return inner
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect();
    }
    let (target_sheet, range_text) = split_sheet(&text, current_sheet);
    let Some(((row_a, col_a), (row_b, col_b))) = excel::parse_range(&range_text) else {
        return Vec::new();
    };
    let from_row = row_a.min(row_b);
    let to_row = row_a.max(row_b);
    let from_col = col_a.min(col_b);
    let to_col = col_a.max(col_b);
    let rows = (to_row - from_row) as u64 + 1;
    let cols = (to_col - from_col) as u64 + 1;
    if rows.saturating_mul(cols) > MAX_CELLS {
        return Vec::new();
    }
    let cells = book
        .cells(&target_sheet, from_row, from_col, rows as u32, cols as u32)
        .unwrap_or_default();
    cells
        .into_iter()
        .flatten()
        .map(|cell| cell.text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .collect()
}

fn defined_name(names: &HashMap<String, String>, name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    names
        .iter()
        .find(|(candidate, _)| candidate.eq_ignore_ascii_case(name))
        .map(|(_, formula)| formula.clone())
}

/// `Sheet2!A1:B2` / `'My Sheet'!A1:B2` 取工作表名；不带 `!` 表示当前表。
fn split_sheet(text: &str, current: &str) -> (String, String) {
    let text = text.trim();
    if let Some(rest) = text.strip_prefix('\'') {
        let mut out = String::new();
        let mut chars = rest.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '\'' {
                if chars.peek() == Some(&'\'') {
                    out.push('\'');
                    chars.next();
                } else {
                    let remainder: String = chars.collect();
                    if let Some(after) = remainder.strip_prefix('!') {
                        return (out, after.to_owned());
                    }
                    break;
                }
            } else {
                out.push(ch);
            }
        }
    } else if let Some((sheet, rest)) = text.split_once('!') {
        return (sheet.to_owned(), rest.to_owned());
    }
    (current.to_owned(), text.to_owned())
}

impl Peekpad {
    /// 在指定单元格处打开列表验证下拉；该格没有可显示的列表规则时返回 false。
    pub(crate) fn open_value_list_at(
        &mut self,
        row: u32,
        col: u32,
        trigger_keyboard: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let outcome = {
            let Some(doc) = self.active_doc_mut() else {
                return false;
            };
            let OpenDoc {
                doc, excel: state, ..
            } = doc;
            let (Document::Excel(book), Some(state)) = (&mut *doc, state.as_mut()) else {
                return false;
            };
            let mut book = book.borrow_mut();
            let Some(m) = state.metrics.clone() else {
                return false;
            };
            let Some(rule) = m.layout.validations.iter().find(|rule| {
                rule.kind == "list"
                    && !rule.hide_dropdown
                    && rule.ranges.iter().any(|range| {
                        row >= range.row
                            && row < range.row + range.rows
                            && col >= range.col
                            && col < range.col + range.cols
                    })
            }) else {
                return false;
            };
            let items = validation_list_items(
                &mut book,
                &m.sheet,
                rule.formula1.as_deref(),
                &m.layout.names,
            );
            let popup = if items.is_empty() {
                None
            } else {
                let (ox, oy) = state.origin.get();
                let (header_w, header_h) = excel::header_dims(state, &m);
                let z = state.zoom;
                let frz_r = state.frozen_rows(&m);
                let frz_c = state.frozen_cols(&m);
                let scroll_x = if col < frz_c { 0.0 } else { state.scroll_x };
                let scroll_y = if row < frz_r { 0.0 } else { state.scroll_y };
                let x = ox as f64
                    + header_w
                    + (m.col_offsets[col as usize] - scroll_x) * z;
                let y = oy as f64
                    + header_h
                    + (m.row_offsets[row as usize] - scroll_y) * z
                    + m.row_h(row) * z
                    + 2.0;
                Some(ValueListPopup {
                    sheet: m.sheet.clone(),
                    row,
                    col,
                    x: x as f32,
                    y: y as f32,
                    items,
                    trigger_keyboard,
                    active: None,
                })
            };
            Some(popup)
        };
        let Some(popup) = outcome else {
            return false;
        };
        self.value_list = popup;
        self.context_menu = None;
        self.mini_toolbar = None;
        self.font_menu_open = false;
        self.palette = None;
        self.note_preview = None;
        self.popup_menu = None;
        self.sheet_list_menu = None;
        cx.notify();
        true
    }

    pub(crate) fn render_value_list(
        &self,
        popup: &ValueListPopup,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let vp = window.viewport_size();
        let (vp_w, vp_h) = (vp.width.as_f32(), vp.height.as_f32());
        let content_h = popup.items.len() as f32 * 24.0 + 8.0;
        let box_h = content_h.min(256.0);
        let left = popup.x.min(vp_w - 208.0).max(8.0);
        let top = popup.y.min(vp_h - box_h - 8.0).max(8.0);
        let mut panel = div()
            .id("value-list")
            .occlude()
            .absolute()
            .left(px(left))
            .top(px(top))
            .min_w(px(192.0))
            .max_h(px(256.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .border_1()
            .border_color(theme::border())
            .bg(theme::background())
            .py(px(4.0))
            .text_size(theme::ui_px(12.0))
            .line_height(theme::ui_px(16.0))
            .text_color(theme::foreground())
            .shadow_md()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.value_list = None;
                    cx.notify();
                }),
            );
        for (ix, item) in popup.items.iter().enumerate() {
            let mut row = div()
                .id(("value-list-item", ix))
                .flex()
                .items_center()
                .flex_shrink_0()
                .h(px(24.0))
                .px(px(8.0))
                .whitespace_nowrap()
                .text_color(theme::foreground())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.value_list = None;
                        cx.notify();
                    }),
                );
            if popup.active == Some(ix) {
                row = row.bg(theme::accent());
            } else {
                row = row.hover(|style| style.bg(theme::accent()));
            }
            panel = panel.child(row.child(item.clone()));
        }
        panel.into_any_element()
    }
}
