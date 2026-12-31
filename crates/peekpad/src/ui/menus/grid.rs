//! 网格右键菜单与批注预览（对应 SheetLens GridContextMenu / NoteTip）。

use gpui::{
    AnyElement, ClipboardItem, Context, HighlightStyle, MouseButton, MouseDownEvent, PathBuilder,
    StyledText, UnderlineStyle, Window, canvas, div, point, prelude::*, px, relative, rgb,
};
use peekpad_core::excel::DataValidation;

use crate::app::{FindScope, Peekpad};
use crate::i18n::t;
use crate::theme::TextTokens;
use crate::theme;
use crate::ui::icons::icon;
use crate::views::excel::{self, SheetMetrics, Selection, SelectionKind};

const MENU_W: f32 = 216.0;
const MENU_PAD: f32 = 4.0;
const ITEM_H: f32 = 28.0;
/// 分隔线 h-px + 上下 my-1：1 + 4 + 4。
const SEP_H: f32 = 9.0;

/// 右键菜单的作用对象：单元格 / 行标题 / 列标题。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuTarget {
    Cell,
    Row,
    Col,
}

#[derive(Clone)]
pub struct GridMenuState {
    pub sheet: String,
    pub target: MenuTarget,
    /// 表头菜单作用的目标行/列；单元格菜单为活动格行列。
    pub index: u32,
    /// 活动单元格（单元格菜单的复制引用/批注/列表/搜索以它为准）。
    pub cell: (u32, u32),
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub note: Option<String>,
    /// 活动格的列表验证规则（可显示下拉时）。
    pub dropdown: Option<DataValidation>,
}

/// 菜单各项高度之和（含分隔线，不含面板内边距）。
fn menu_content_height(menu: &GridMenuState) -> f32 {
    if menu.target != MenuTarget::Cell {
        return ITEM_H + SEP_H + ITEM_H * 2.0;
    }
    let mut height = ITEM_H * 2.0;
    if menu.note.is_some() || menu.dropdown.is_some() || !menu.text.is_empty() {
        height += SEP_H;
    }
    if menu.note.is_some() {
        height += ITEM_H;
    }
    if menu.dropdown.is_some() {
        height += ITEM_H;
    }
    if !menu.text.is_empty() {
        height += ITEM_H;
    }
    height
}

/// 右键菜单在窗口中的矩形 (left, top, width, height)：靠近右/下边缘时翻转，
/// 与 SheetLens 的 Radix ContextMenu 碰撞处理一致。
pub(crate) fn menu_layout(menu: &GridMenuState, viewport: (f32, f32)) -> (f32, f32, f32, f32) {
    let (vp_w, vp_h) = viewport;
    let width = MENU_W;
    let height = menu_content_height(menu) + MENU_PAD * 2.0;
    let left = menu.x.clamp(8.0, (vp_w - width - 8.0).max(8.0));
    let top = if menu.y + height + 8.0 > vp_h {
        (menu.y - height).max(8.0)
    } else {
        menu.y.max(8.0)
    };
    (left, top, width, height)
}

/// Excel 菜单字符串（`复制(&C)`）拆成显示文本与下划线字母的字节范围。
pub(crate) fn accelerated_parts(label: &str) -> (String, Option<(usize, usize)>) {
    let mut display = String::new();
    let mut underline: Option<(usize, usize)> = None;
    if let Some(at) = label.find('&') {
        let rest = &label[at + 1..];
        if let Some(ch) = rest.chars().next() {
            display.push_str(&label[..at]);
            let start = display.len();
            display.push(ch);
            let end = display.len();
            underline = Some((start, end));
            display.push_str(&rest[ch.len_utf8()..]);
        } else {
            display.push_str(label);
        }
    } else {
        display.push_str(label);
    }
    (display, underline)
}

/// 去掉 `&`，把后面的字母画下划线（SheetLens `Accelerated`）。
pub(crate) fn accelerated_label(label: &str) -> AnyElement {
    let (display, underline) = accelerated_parts(label);
    let mut text = StyledText::new(display);
    if let Some((start, end)) = underline {
        text = text.with_highlights([(
            start..end,
            HighlightStyle {
                underline: Some(UnderlineStyle {
                    thickness: px(1.0),
                    color: None,
                    wavy: false,
                }),
                ..Default::default()
            },
        )]);
    }
    text.into_any_element()
}

/// 某方向选区覆盖的行/列区间（整行整列或单元格区域）。
pub(crate) fn selection_axis_span(
    selection: &Selection,
    m: &SheetMetrics,
    rows: bool,
) -> Option<(u32, u32)> {
    match selection.kind {
        SelectionKind::All => Some((
            0,
            if rows {
                m.sheet_rows().saturating_sub(1)
            } else {
                m.sheet_cols().saturating_sub(1)
            },
        )),
        SelectionKind::Rows => {
            if rows {
                Some(selection.row_range(m.rows()))
            } else {
                None
            }
        }
        SelectionKind::Cols => {
            if rows {
                None
            } else {
                Some(selection.col_range(m.cols()))
            }
        }
        SelectionKind::Cells => Some(if rows {
            selection.row_range(m.rows())
        } else {
            selection.col_range(m.cols())
        }),
    }
}

fn menu_item(
    id: String,
    icon_name: &'static str,
    label: String,
    listener: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(ITEM_H))
        .px(px(6.0))
        .rounded(px(theme::RADIUS_MD))
        .type_sm()
        .text_color(theme::popover_foreground())
        .hover(|style| {
            style
                .bg(theme::accent())
                .text_color(theme::accent_foreground())
        })
        .on_mouse_down(MouseButton::Left, listener)
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(16.0))
                .flex_shrink_0()
                .child(icon(icon_name, 16.0, theme::popover_foreground())),
        )
        .child(accelerated_label(&t(&label)))
        .into_any_element()
}

fn menu_separator() -> AnyElement {
    div()
        .h(px(1.0))
        .w(px(MENU_W - 2.0))
        .mx(px(-MENU_PAD))
        .my(px(4.0))
        .flex_shrink_0()
        .bg(theme::border())
        .into_any_element()
}

impl Peekpad {
    pub(crate) fn context_copy(&mut self, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.copy_selection(cx);
        cx.notify();
    }

    pub(crate) fn context_copy_reference(&mut self, cx: &mut Context<Self>) {
        self.context_menu = None;
        if let Some(state) = self.active_doc().and_then(|doc| doc.excel.as_ref()) {
            let reference = state
                .metrics
                .as_ref()
                .map(|m| match state.selection.kind {
                    SelectionKind::All => state.selection.reference(m.sheet_rows()),
                    _ => state.selection.reference(m.rows()),
                })
                .unwrap_or_default();
            if !reference.is_empty() {
                cx.write_to_clipboard(ClipboardItem::new_string(reference));
                self.show_toast(t("toast.copied"), false, cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn context_toggle_note(&mut self, cx: &mut Context<Self>) {
        let Some(menu) = self.context_menu.take() else {
            return;
        };
        if menu.note.is_some() {
            let key = (menu.sheet.clone(), menu.cell.0, menu.cell.1);
            if self.note_preview.as_ref() == Some(&key) {
                self.note_preview = None;
            } else {
                self.note_preview = Some(key);
            }
        }
        cx.notify();
    }

    pub(crate) fn context_pick_from_list(&mut self, cx: &mut Context<Self>) {
        let Some(menu) = self.context_menu.take() else {
            return;
        };
        if menu.dropdown.is_some() {
            self.open_value_list_at(menu.cell.0, menu.cell.1, false, cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn context_search_value(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.context_menu.take() else {
            return;
        };
        if menu.text.is_empty() {
            cx.notify();
            return;
        }
        self.find_scope = FindScope::Sheet;
        self.find_input
            .update(cx, |field, cx| field.set_value(menu.text.as_str(), cx));
        self.open_find(window, cx);
        cx.notify();
    }

    /// 隐藏 / 取消隐藏当前右键目标对应的行或列（会话内覆盖，不写回文件）。
    pub(crate) fn context_hide_header(&mut self, hidden: bool, cx: &mut Context<Self>) {
        let Some(menu) = self.context_menu.take() else {
            return;
        };
        let rows = match menu.target {
            MenuTarget::Row => true,
            MenuTarget::Col => false,
            MenuTarget::Cell => {
                cx.notify();
                return;
            }
        };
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
        let sheet = state.sheet.clone();
        let max_index = if rows {
            m.sheet_rows().saturating_sub(1)
        } else {
            m.sheet_cols().saturating_sub(1)
        };
        let (mut from, mut to) = selection_axis_span(&state.selection, &m, rows)
            .unwrap_or((menu.index, menu.index));
        from = from.min(max_index);
        to = to.min(max_index);
        if !hidden {
            // 取消隐藏：把紧挨着选区的隐藏行列一并展开（隐藏行列宽度为 0，点不到）
            let hidden_set = if rows {
                &m.hidden_rows
            } else {
                &m.hidden_cols
            };
            while from > 0 && hidden_set.contains(&(from - 1)) {
                from -= 1;
            }
            while to < max_index && hidden_set.contains(&(to + 1)) {
                to += 1;
            }
        }
        if from <= to {
            self.record_session_edit();
            let Some(doc) = self.active_doc_mut() else {
                cx.notify();
                return;
            };
            let Some(state) = doc.excel.as_mut() else {
                cx.notify();
                return;
            };
            let target = if rows {
                &mut state.hidden_row_overrides
            } else {
                &mut state.hidden_col_overrides
            };
            let overrides = target.entry(sheet).or_default();
            for index in from..=to {
                overrides.insert(index, hidden);
            }
            state.rebuild_hidden_metrics();
        }
        cx.notify();
    }

    /// 菜单打开时的键盘快捷键（&C / &R / &N / &L / &F / &H / &U）。
    pub(crate) fn handle_context_menu_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(menu) = self.context_menu.clone() else {
            return false;
        };
        match key {
            "escape" => {
                self.context_menu = None;
                self.mini_toolbar = None;
                self.font_menu_open = false;
                cx.notify();
            }
            "c" => self.context_copy(cx),
            "r" if menu.target == MenuTarget::Cell => self.context_copy_reference(cx),
            "n" if menu.note.is_some() => self.context_toggle_note(cx),
            "l" if menu.dropdown.is_some() => self.context_pick_from_list(cx),
            "f" if !menu.text.is_empty() => self.context_search_value(window, cx),
            "h" if menu.target != MenuTarget::Cell => self.context_hide_header(true, cx),
            "u" if menu.target != MenuTarget::Cell => self.context_hide_header(false, cx),
            _ => return false,
        }
        true
    }

    pub(crate) fn render_grid_context_menu(
        &self,
        menu: &GridMenuState,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut items: Vec<AnyElement> = Vec::new();
        items.push(menu_item(
            "cell-menu-copy".to_owned(),
            "copy",
            "grid.copy".to_owned(),
            cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.context_copy(cx);
            }),
        ));
        if menu.target == MenuTarget::Cell {
            items.push(menu_item(
                "cell-menu-copy-ref".to_owned(),
                "hash",
                "grid.copyReference".to_owned(),
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.context_copy_reference(cx);
                }),
            ));
            if menu.note.is_some() || menu.dropdown.is_some() || !menu.text.is_empty() {
                items.push(menu_separator());
            }
            if menu.note.is_some() {
                let showing = self.note_preview.as_ref()
                    == Some(&(menu.sheet.clone(), menu.cell.0, menu.cell.1));
                let label = if showing {
                    "grid.hideNote"
                } else {
                    "grid.showNote"
                };
                items.push(menu_item(
                    "cell-menu-note".to_owned(),
                    "message-square-text",
                    label.to_owned(),
                    cx.listener(|this, _: &MouseDownEvent, _, cx| {
                        this.context_toggle_note(cx);
                    }),
                ));
            }
            if menu.dropdown.is_some() {
                items.push(menu_item(
                    "cell-menu-pick-list".to_owned(),
                    "list",
                    "grid.pickFromList".to_owned(),
                    cx.listener(|this, _: &MouseDownEvent, _, cx| {
                        this.context_pick_from_list(cx);
                    }),
                ));
            }
            if !menu.text.is_empty() {
                items.push(menu_item(
                    "cell-menu-search".to_owned(),
                    "search",
                    "grid.searchValue".to_owned(),
                    cx.listener(|this, _: &MouseDownEvent, window, cx| {
                        this.context_search_value(window, cx);
                    }),
                ));
            }
        } else {
            items.push(menu_separator());
            items.push(menu_item(
                "cell-menu-hide".to_owned(),
                "eye-off",
                "sheets.hide".to_owned(),
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.context_hide_header(true, cx);
                }),
            ));
            items.push(menu_item(
                "cell-menu-unhide".to_owned(),
                "eye",
                "sheets.unhide".to_owned(),
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.context_hide_header(false, cx);
                }),
            ));
        }
        let vp = window.viewport_size();
        let (left, top, width, _) =
            menu_layout(menu, (vp.width.as_f32(), vp.height.as_f32()));
        let mut panel = div()
            .id("grid-context-menu")
            .occlude()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(width))
            .flex()
            .flex_col()
            .p(px(MENU_PAD))
            .rounded(px(theme::RADIUS_LG))
            .border_1()
            .border_color(theme::foreground().alpha(0.10))
            .bg(theme::popover())
            .text_color(theme::popover_foreground())
            .shadow_md()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.mini_toolbar = None;
                    this.font_menu_open = false;
                    cx.notify();
                }),
            );
        for item in items {
            panel = panel.child(item);
        }
        panel.into_any_element()
    }

    /// 指向某单元格的批注框（鼠标悬停或右键“显示批注”共用）：VML 框尺寸，
    /// 贴在合并区右上角之外，右侧放不下时翻到左侧，并画出指向单元格的 1px 引线和三角箭头。
    fn render_note_for(
        &self,
        sheet: &str,
        row: u32,
        col: u32,
        window: &Window,
    ) -> Option<AnyElement> {
        let doc = self.active_doc()?;
        let state = doc.excel.as_ref()?;
        if state.sheet != sheet {
            return None;
        }
        let m = state.metrics.as_ref()?;
        let note = m
            .layout
            .notes
            .iter()
            .find(|n| n.row == row && n.col == col)?;
        if m.hidden_rows.contains(&row) {
            return None;
        }
        let [c1, dx1, r1, dy1, c2, dx2, r2, dy2] = note.anchor;
        let col_off = |c: f64| -> Option<f64> {
            m.col_offsets.get(c.floor() as usize).copied()
        };
        let row_off = |r: f64| -> Option<f64> {
            m.row_offsets.get(r.floor() as usize).copied()
        };
        let box_left_doc = col_off(c1)? + dx1;
        let box_right_doc = col_off(c2)? + dx2;
        let box_top_doc = row_off(r1)? + dy1;
        let box_bottom_doc = row_off(r2)? + dy2;
        let z = state.zoom;
        let box_w = ((box_right_doc - box_left_doc) * z) as f32;
        let box_h = ((box_bottom_doc - box_top_doc) * z) as f32;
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
        // 引线：从批注框靠近单元格的角指向单元格右上角，与 SheetLens NoteTip 相同（1px + 6×6 箭头）
        let from_x = if flip { left + box_w as f64 } else { left };
        let from_y = top;
        let to_x = cell_right;
        let to_y = cell_top;
        let leader = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let dx = (to_x - from_x) as f32;
                let dy = (to_y - from_y) as f32;
                let len = (dx * dx + dy * dy).sqrt();
                if len < 1.0 {
                    return;
                }
                let ux = dx / len;
                let uy = dy / len;
                let back = 6.0f32.min(len);
                let bx = to_x as f32 - ux * back;
                let by = to_y as f32 - uy * back;
                let nx = -uy;
                let ny = ux;
                let fx = from_x as f32;
                let fy = from_y as f32;
                let mut line = PathBuilder::fill();
                line.move_to(point(px(fx + nx * 0.5), px(fy + ny * 0.5)));
                line.line_to(point(px(bx + nx * 0.5), px(by + ny * 0.5)));
                line.line_to(point(px(bx - nx * 0.5), px(by - ny * 0.5)));
                line.line_to(point(px(fx - nx * 0.5), px(fy - ny * 0.5)));
                line.close();
                if let Ok(path) = line.build() {
                    window.paint_path(path, rgb(0x000000));
                }
                let mut head = PathBuilder::fill();
                head.move_to(point(px(to_x as f32), px(to_y as f32)));
                head.line_to(point(px(bx + nx * 3.0), px(by + ny * 3.0)));
                head.line_to(point(px(bx - nx * 3.0), px(by - ny * 3.0)));
                head.close();
                if let Ok(path) = head.build() {
                    window.paint_path(path, rgb(0x000000));
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let note_font = note.font.as_ref();
        let mut font = theme::font(if note_font.is_some_and(|f| f.bold) {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::NORMAL
        });
        if note_font.is_some_and(|f| f.italic) {
            font.style = gpui::FontStyle::Italic;
        }
        let family = note_font
            .and_then(|f| f.family.clone())
            .or_else(|| m.layout.font_family.clone());
        if let Some(family) = family {
            font.family = excel::mapped_family(Some(&family));
        }
        let size_px = note_font
            .and_then(|f| f.size_px)
            .unwrap_or(12.0) as f32
            * z as f32;
        let box_el = div()
            .id("note-preview")
            .absolute()
            .left(px(left as f32))
            .top(px(top as f32))
            .w(px(box_w))
            .min_h(px(box_h))
            .overflow_hidden()
            .p(px(4.0 * z as f32))
            .border_1()
            .border_color(rgb(0x000000))
            .bg(rgb(0xffffe1))
            .text_color(rgb(0x000000))
            .text_size(px(size_px))
            .line_height(relative(1.25))
            .font(font)
            .child(if note.text.is_empty() {
                t("notes.emptyNote")
            } else {
                note.text.clone()
            });
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .child(leader)
                .child(box_el)
                .into_any_element(),
        )
    }

    pub(crate) fn render_note_preview(
        &self,
        window: &Window,
        _cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (sheet, row, col) = self.note_preview.clone()?;
        self.render_note_for(&sheet, row, col, window)
    }

    /// 指针悬停提示：批注框（带引线）或截断单元格的完整文本提示。
    pub(crate) fn render_hover_tip(
        &self,
        window: &Window,
        _cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        match self.hover_tip.as_ref()? {
            excel::HoverTip::Note { sheet, row, col } => {
                self.render_note_for(sheet, *row, *col, window)
            }
            excel::HoverTip::Text {
                sheet,
                text,
                x,
                y,
            } => {
                let active = self
                    .active_doc()
                    .and_then(|doc| doc.excel.as_ref())
                    .is_some_and(|state| &state.sheet == sheet);
                if !active {
                    return None;
                }
                let vp = window.viewport_size();
                let left = x.min((vp.width.as_f32() - 160.0).max(8.0)).max(8.0);
                let top = y.min((vp.height.as_f32() - 32.0).max(8.0)).max(8.0);
                Some(
                    div()
                        .id("hover-text-tip")
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .max_w(px(320.0))
                        .border_1()
                        .border_color(theme::border())
                        .bg(theme::background())
                        .px(px(6.0))
                        .py(px(4.0))
                        .text_size(theme::ui_px(11.0))
                        .line_height(relative(1.3))
                        .text_color(theme::foreground())
                        .whitespace_normal()
                        .shadow_md()
                        .child(text.clone())
                        .into_any_element(),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::accelerated_parts;

    #[test]
    fn accelerator_labels_drop_ampersand_and_underline_the_letter() {
        let (text, range) = accelerated_parts("复制(&C)");
        assert_eq!(text, "复制(C)");
        // `C` 位于字节 7..8（“复制(” = 3+3+1 字节）
        assert_eq!(&text[range.unwrap().0..range.unwrap().1], "C");
        let (text, range) = accelerated_parts("显示批注(&N)");
        assert_eq!(text, "显示批注(N)");
        assert_eq!(&text[range.unwrap().0..range.unwrap().1], "N");
        let (text, range) = accelerated_parts("无快捷键");
        assert_eq!(text, "无快捷键");
        assert!(range.is_none());
    }
}
