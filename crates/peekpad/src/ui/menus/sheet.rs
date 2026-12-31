//! 工作表列表菜单（右键标签条翻页箭头，SheetLens SheetListMenu）与“取消隐藏工作表”对话框
//! （SheetLens UnhideDialog）。

use gpui::{
    AnyElement, Context, FontWeight, MouseButton, MouseDownEvent, Window, div, prelude::*, px, rgb,
};
use peekpad_core::Document;

use crate::app::Peekpad;
use crate::i18n::{t, t_fmt};
use crate::theme;
use crate::ui::icons::icon;

const LIST_W: f32 = 192.0;
const LIST_ROW_H: f32 = 24.0;
const LIST_MAX_ROWS_H: f32 = 240.0;
const UNHIDE_W: f32 = 240.0;
const UNHIDE_H: f32 = 296.0;

#[derive(Clone, Debug)]
pub struct SheetListMenuState {
    /// 右键在翻页箭头上的窗口坐标。
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug)]
pub struct UnhideDialogState {
    /// 菜单原来的左缘与距窗口底部的距离（SheetLens UnhideAnchor）。
    pub anchor: Option<(f32, f32)>,
    pub picked: Vec<String>,
    pub shift_anchor: Option<usize>,
}

impl Peekpad {
    pub(crate) fn hidden_sheet_names(&self) -> Vec<String> {
        self.active_doc()
            .and_then(|doc| {
                let (Document::Excel(book), Some(state)) = (&doc.doc, doc.excel.as_ref()) else {
                    return None;
                };
                let book = book.borrow();
                Some(
                    book.info
                        .sheets
                        .iter()
                        .filter(|sheet| state.is_sheet_hidden(sheet))
                        .map(|sheet| sheet.name.clone())
                        .collect(),
                )
            })
            .unwrap_or_default()
    }

    pub(crate) fn open_sheet_list_menu(
        &mut self,
        x: f32,
        y: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.popup_menu = None;
        self.context_menu = None;
        self.mini_toolbar = None;
        self.font_menu_open = false;
        self.palette = None;
        self.filter_popup = None;
        self.value_list = None;
        self.sheet_list_filter.update(cx, |field, cx| field.clear(cx));
        self.sheet_list_menu = Some(SheetListMenuState { x, y });
        let handle = self.sheet_list_filter.read(cx).focus_handle.clone();
        window.focus(&handle, cx);
        cx.notify();
    }

    pub(crate) fn close_sheet_list_menu(&mut self, cx: &mut Context<Self>) {
        if self.sheet_list_menu.take().is_some() {
            self.sheet_list_filter.update(cx, |field, cx| field.clear(cx));
            self.refocus_pending = true;
            cx.notify();
        }
    }

    /// 列表菜单的筛选框回车：选中第一张匹配的工作表并关闭（SheetLens）。
    pub(crate) fn sheet_list_submit(&mut self, cx: &mut Context<Self>) {
        let query = self.sheet_list_filter.read(cx).text().trim().to_lowercase();
        let first = self
            .active_doc()
            .and_then(|doc| {
                let (Document::Excel(book), Some(state)) = (&doc.doc, doc.excel.as_ref()) else {
                    return None;
                };
                let book = book.borrow();
                Some(
                    state
                        .visible_sheet_names(&book)
                        .into_iter()
                        .find(|name| query.is_empty() || name.to_lowercase().contains(&query)),
                )
            })
            .flatten();
        if let Some(name) = first {
            self.select_sheet(&name, cx);
        }
        self.close_sheet_list_menu(cx);
    }

    pub(crate) fn sheet_list_click(&mut self, name: &str, cx: &mut Context<Self>) {
        self.select_sheet(name, cx);
        self.close_sheet_list_menu(cx);
    }

    pub(crate) fn render_sheet_list_menu(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let menu = self.sheet_list_menu.as_ref()?;
        let vp = window.viewport_size();
        let (vp_w, vp_h) = (vp.width.as_f32(), vp.height.as_f32());
        let query = self.sheet_list_filter.read(cx).text();
        let needle = query.trim().to_lowercase();
        let (all, active) = self
            .active_doc()
            .and_then(|doc| {
                let (Document::Excel(book), Some(state)) = (&doc.doc, doc.excel.as_ref()) else {
                    return None;
                };
                let book = book.borrow();
                Some((state.visible_sheet_names(&book), state.sheet.clone()))
            })
            .unwrap_or_default();
        let listed: Vec<String> = all
            .into_iter()
            .filter(|name| needle.is_empty() || name.to_lowercase().contains(&needle))
            .collect();
        let list_h = if listed.is_empty() {
            40.0
        } else {
            (listed.len() as f32 * LIST_ROW_H).min(LIST_MAX_ROWS_H)
        };
        // 边框 2 + 内边距 8 + 标题 22 + 筛选行 36 + 列表
        let height = 10.0 + 22.0 + 36.0 + list_h;
        let left = menu.x.clamp(8.0, (vp_w - LIST_W - 8.0).max(8.0));
        let top = if menu.y + 4.0 + height + 8.0 > vp_h {
            (menu.y - 3.0 - height).max(8.0)
        } else {
            (menu.y + 4.0).max(8.0)
        };
        let mut panel = div()
            .id("sheet-list-menu")
            .occlude()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(LIST_W))
            .flex()
            .flex_col()
            .p(px(4.0))
            .rounded(px(theme::RADIUS_LG))
            .border_1()
            .border_color(theme::foreground().alpha(0.10))
            .bg(theme::popover())
            .text_color(theme::popover_foreground())
            .shadow_md()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(6.0))
                    .py(px(4.0))
                    .text_size(theme::ui_px(10.0))
                    .line_height(theme::ui_px(14.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::muted_foreground())
                    .child(t("sheets.list")),
            );
        let mut filter_row = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .flex_shrink_0()
            .mx(px(4.0))
            .mb(px(4.0))
            .px(px(4.0))
            .pb(px(4.0))
            .border_b_1()
            .border_color(theme::border())
            .h(px(32.0))
            .child(icon("search", 14.0, theme::muted_foreground()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(self.sheet_list_filter.clone()),
            );
        if !query.is_empty() {
            filter_row = filter_row.child(
                div()
                    .id("sheet-list-filter-clear")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(16.0))
                    .flex_shrink_0()
                    .rounded(px(theme::RADIUS_SM))
                    .hover(|style| style.bg(theme::accent()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.sheet_list_filter
                                .update(cx, |field, cx| field.clear(cx));
                            let handle = this.sheet_list_filter.read(cx).focus_handle.clone();
                            window.focus(&handle, cx);
                        }),
                    )
                    .child(icon("x", 12.0, theme::muted_foreground())),
            );
        }
        panel = panel.child(filter_row);
        let mut list = div()
            .id("sheet-list-rows")
            .flex()
            .flex_col()
            .max_h(px(LIST_MAX_ROWS_H))
            .overflow_y_scroll();
        if listed.is_empty() {
            list = list.child(
                div()
                    .px(px(8.0))
                    .py(px(12.0))
                    .text_size(theme::ui_px(12.0))
                    .line_height(theme::ui_px(16.0))
                    .text_color(theme::muted_foreground())
                    .child(t("sheets.none")),
            );
        }
        for (ix, name) in listed.into_iter().enumerate() {
            let is_active = name == active;
            let label = name.clone();
            let mut row = div()
                .id(("sheet-list-row", ix))
                .relative()
                .flex()
                .items_center()
                .h(px(LIST_ROW_H))
                .flex_shrink_0()
                .pl(px(6.0))
                .pr(px(32.0))
                .rounded(px(theme::RADIUS_MD))
                .text_size(theme::ui_px(12.0))
                .line_height(theme::ui_px(16.0))
                .text_color(theme::foreground())
                .hover(|style| style.bg(theme::accent()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.sheet_list_click(&name, cx);
                    }),
                )
                .child(div().min_w_0().truncate().child(label));
            if is_active {
                row = row.child(
                    div()
                        .absolute()
                        .right(px(8.0))
                        .top(px(4.0))
                        .child(icon("check", 16.0, theme::foreground())),
                );
            }
            list = list.child(row);
        }
        Some(panel.child(list).into_any_element())
    }

    // ── 取消隐藏工作表对话框 ─────────────────────────────────────────────

    pub(crate) fn toggle_unhide_name(
        &mut self,
        name: &str,
        shift: bool,
        cx: &mut Context<Self>,
    ) {
        let hidden = self.hidden_sheet_names();
        let Some(state) = self.unhide_dialog.as_mut() else {
            return;
        };
        let index = hidden.iter().position(|one| one == name);
        if shift {
            if let (Some(anchor), Some(index)) = (state.shift_anchor, index) {
                let (lo, hi) = if anchor <= index {
                    (anchor, index)
                } else {
                    (index, anchor)
                };
                for one in &hidden[lo..=hi] {
                    if !state.picked.contains(one) {
                        state.picked.push(one.clone());
                    }
                }
                cx.notify();
                return;
            }
        }
        if let Some(index) = index {
            state.shift_anchor = Some(index);
        }
        if let Some(pos) = state.picked.iter().position(|one| one == name) {
            state.picked.remove(pos);
        } else {
            state.picked.push(name.to_owned());
        }
        cx.notify();
    }

    pub(crate) fn unhide_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.unhide_dialog.take() else {
            return;
        };
        self.unhide_filter.update(cx, |field, cx| field.clear(cx));
        self.refocus_pending = true;
        if !state.picked.is_empty() {
            self.unhide_sheets(&state.picked, cx);
        }
        cx.notify();
    }

    pub(crate) fn close_unhide_dialog(&mut self, cx: &mut Context<Self>) {
        if self.unhide_dialog.take().is_some() {
            self.unhide_filter.update(cx, |field, cx| field.clear(cx));
            self.refocus_pending = true;
            cx.notify();
        }
    }

    pub(crate) fn render_unhide_dialog(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let state = self.unhide_dialog.as_ref()?;
        let vp = window.viewport_size();
        let (vp_w, vp_h) = (vp.width.as_f32(), vp.height.as_f32());
        let hidden = self.hidden_sheet_names();
        let query = self.unhide_filter.read(cx).text();
        let needle = query.trim().to_lowercase();
        let visible: Vec<String> = hidden
            .iter()
            .filter(|name| needle.is_empty() || name.to_lowercase().contains(&needle))
            .cloned()
            .collect();
        let (left, top) = match state.anchor {
            Some((anchor_left, bottom)) => {
                let left = anchor_left.clamp(8.0, (vp_w - UNHIDE_W - 8.0).max(8.0));
                let top = (vp_h - bottom - UNHIDE_H).clamp(8.0, (vp_h - UNHIDE_H - 8.0).max(8.0));
                (left, top)
            }
            None => (
                ((vp_w - UNHIDE_W) / 2.0).max(8.0),
                ((vp_h - UNHIDE_H) / 2.0).max(8.0),
            ),
        };
        let mut list = div()
            .id("unhide-list")
            .h(px(122.0))
            .flex_shrink_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .rounded(px(theme::RADIUS))
            .border_1()
            .border_color(theme::border());
        if visible.is_empty() {
            list = list.child(
                div()
                    .px(px(8.0))
                    .py(px(8.0))
                    .text_size(theme::ui_px(12.0))
                    .line_height(theme::ui_px(16.0))
                    .text_color(theme::muted_foreground())
                    .child(t("sheets.none")),
            );
        }
        for (ix, name) in visible.into_iter().enumerate() {
            let picked = state.picked.contains(&name);
            let label = name.clone();
            let label_for_click = label.clone();
            let mut row = div()
                .id(("unhide-row", ix))
                .flex()
                .items_center()
                .h(px(20.0))
                .w_full()
                .flex_shrink_0()
                .px(px(8.0))
                .text_size(theme::ui_px(12.0))
                .line_height(theme::ui_px(20.0))
                .text_color(theme::foreground())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        if ev.click_count >= 2 {
                            let names = vec![label_for_click.clone()];
                            this.unhide_filter.update(cx, |field, cx| field.clear(cx));
                            this.unhide_dialog = None;
                            this.refocus_pending = true;
                            this.unhide_sheets(&names, cx);
                        } else {
                            this.toggle_unhide_name(&label_for_click, ev.modifiers.shift, cx);
                        }
                    }),
                )
                .child(div().min_w_0().truncate().child(label));
            if picked {
                row = row.bg(rgb(0x0f6cbd)).text_color(rgb(0xffffff));
            } else {
                row = row.hover(|style| style.bg(theme::accent().alpha(0.4)));
            }
            list = list.child(row);
        }
        let can_confirm = !state.picked.is_empty();
        let confirm_label = if state.picked.len() > 1 {
            t_fmt("sheets.unhideCount", &[&state.picked.len().to_string()])
        } else {
            t("sheets.unhideItem")
        };
        let mut button = div()
            .id("unhide-confirm")
            .flex()
            .items_center()
            .justify_center()
            .h(px(28.0))
            .px(px(10.0))
            .rounded(px(theme::RADIUS_MD))
            .text_size(theme::ui_px(12.0))
            .line_height(theme::ui_px(16.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::primary_foreground())
            .bg(theme::primary())
            .child(confirm_label);
        if can_confirm {
            button = button.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.unhide_confirm(cx);
                }),
            );
        } else {
            button = button.opacity(0.5);
        }
        let panel = div()
            .id("unhide-dialog")
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(UNHIDE_W))
            .h(px(UNHIDE_H))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .p(px(24.0))
            .rounded(px(theme::RADIUS_LG))
            .border_1()
            .border_color(theme::border())
            .bg(theme::background())
            .text_color(theme::foreground())
            .shadow_lg()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
            )
            .child(
                div()
                    .text_size(theme::ui_px(14.0))
                    .line_height(theme::ui_px(20.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t("sheets.unhideTitle")),
            )
            .child(
                div()
                    .h(px(28.0))
                    .flex_shrink_0()
                    .child(self.unhide_filter.clone()),
            )
            .child(list)
            .child(div().flex_1())
            .child(div().flex().justify_end().child(button));
        let overlay = div()
            .id("unhide-overlay")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .bg(rgb(0x000000).alpha(0.5))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, cx| this.close_unhide_dialog(cx)),
            )
            .child(panel);
        Some(overlay.into_any_element())
    }
}
