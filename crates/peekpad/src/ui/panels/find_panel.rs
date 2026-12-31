use gpui::{
    AnyElement, App, ClickEvent, Context, Div, FontWeight, MouseButton, MouseDownEvent, Window,
    div, prelude::*, px, rgb,
};

use crate::app::{FindScope, Peekpad};
use crate::i18n::{t, t_fmt};
use crate::theme::{self, TextTokens};
use crate::ui::icons::icon;
use crate::views::excel;

impl Peekpad {
    pub(crate) fn render_find_panel(&self, cx: &mut Context<Self>) -> Div {
        let query = self.find_input.read(cx).text();
        let trimmed = query.trim();
        let count = self.find_hits.len();
        let count_text = if trimmed.is_empty() {
            t("search.typeToSearch")
        } else if count >= 5000 {
            t_fmt("search.resultsCount", &[&format!("{count}+")])
        } else {
            t_fmt("search.resultsCount", &[&count.to_string()])
        };
        let hit_fg = rgb(0xffffff);
        let hit_sub = rgb(0xffffff).alpha(0.75);
        let hit_bg = rgb(0x0f6cbd);

        let panel = div()
            .flex()
            .flex_col()
            .w(px(self.find_width))
            .h_full()
            .flex_shrink_0()
            .border_l_1()
            .border_color(theme::border())
            .bg(theme::sidebar())
            .type_xs()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(8.0))
                    .py(px(6.0))
                    .border_b_1()
                    .border_color(theme::border())
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::foreground())
                            .child(t("search.title")),
                    )
                    .child(
                        div()
                            .id("find-close")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(24.0))
                            .rounded(px(theme::RADIUS_MD))
                            .hover(|style| style.bg(theme::accent()))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close_find(cx)))
                            .child(icon("x", 14.0, theme::muted_foreground())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .p(px(8.0))
                    .border_b_1()
                    .border_color(theme::border())
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .child(self.find_input.clone())
                            .child(
                                div()
                                    .id("find-history")
                                    .absolute()
                                    .right(px(2.0))
                                    .top(px(2.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w(px(20.0))
                                    .h(px(24.0))
                                    .rounded(px(theme::RADIUS_MD))
                                    .hover(|style| style.bg(theme::accent()))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _: &MouseDownEvent, _, cx| {
                                            cx.stop_propagation();
                                            this.toggle_find_history(cx);
                                        }),
                                    )
                                    .child(
                                        div()
                                            .opacity(0.6)
                                            .child(icon("chevron-down", 14.0, theme::muted_foreground())),
                                    ),
                            )
                            .when(self.find_history_open, |field_box| {
                                field_box.child(gpui::deferred(self.render_find_history_menu(cx)))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(4.0))
                            .child(find_toggle(
                                "find-scope-sheet",
                                "search.thisSheet",
                                self.find_scope == FindScope::Sheet,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.find_set_scope(FindScope::Sheet, cx)
                                }),
                            ))
                            .child(find_toggle(
                                "find-scope-workbook",
                                "search.workbook",
                                self.find_scope == FindScope::Workbook,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.find_set_scope(FindScope::Workbook, cx)
                                }),
                            ))
                            .child(div().mx(px(2.0)).h(px(12.0)).w(px(1.0)).bg(theme::border()))
                            .child(find_toggle(
                                "find-case",
                                "Aa",
                                self.find_case_sensitive,
                                cx.listener(|this, _: &ClickEvent, _, cx| this.find_toggle_case(cx)),
                            ))
                            .child(find_toggle(
                                "find-whole-cell",
                                "search.wholeCell",
                                self.find_whole_cell,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.find_toggle_whole_cell(cx)
                                }),
                            ))
                            .child(find_toggle(
                                "find-regex",
                                ".*",
                                self.find_regex,
                                cx.listener(|this, _: &ClickEvent, _, cx| this.find_toggle_regex(cx)),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(theme::ui_px(10.0))
                            .text_color(theme::muted_foreground())
                            .child(count_text),
                    ),
            );

        let mut list = div()
            .id("find-results")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(4.0))
            .gap(px(1.0));
        for (index, hit) in self.find_hits.iter().enumerate() {
            let active = self.find_index == Some(index);
            let cell = excel::cell_reference(hit.row, hit.col);
            let sheet = hit.sheet.clone();
            let preview = if hit.text.is_empty() {
                " ".to_owned()
            } else {
                hit.text.clone()
            };
            let (row_bg, chip_bg, chip_fg, sheet_fg, text_fg) = if active {
                (hit_bg, hit_fg.alpha(0.25), hit_fg, hit_sub, hit_fg)
            } else {
                (
                    rgb(0x000000).alpha(0.0),
                    theme::muted(),
                    theme::foreground(),
                    theme::muted_foreground(),
                    theme::foreground().alpha(0.9),
                )
            };
            let mut row = div()
                .id(("find-hit", index))
                .flex()
                .flex_col()
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(theme::RADIUS_SM))
                .text_size(theme::ui_px(11.0))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.find_pick(index, cx);
                    window.focus(&this.focus_handle, cx);
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(theme::ui_px(10.0))
                        .child(
                            div()
                                .px(px(4.0))
                                .py(px(1.0))
                                .rounded(px(theme::RADIUS_SM))
                                .font_family("Consolas")
                                .font_weight(FontWeight::MEDIUM)
                                .bg(chip_bg)
                                .text_color(chip_fg)
                                .child(cell),
                        )
                        .child(div().min_w_0().truncate().text_color(sheet_fg).child(sheet)),
                )
                .child(
                    div()
                        .mt(px(2.0))
                        .min_w_0()
                        .truncate()
                        .text_color(text_fg)
                        .child(preview),
                );
            if active {
                row = row.bg(row_bg);
            } else {
                row = row.hover(|style| style.bg(theme::accent().alpha(0.5)));
            }
            list = list.child(row);
        }
        panel.child(list)
    }

    /// 搜索框右侧箭头展开的“最近搜索”下拉（最近 8 条，同 SheetLens SearchPanel）。
    fn render_find_history_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut menu = div()
            .id("find-history-menu")
            .occlude()
            .absolute()
            .top(px(30.0))
            .left(px(0.0))
            .right(px(0.0))
            .flex()
            .flex_col()
            .p(px(4.0))
            .rounded(px(theme::RADIUS_LG))
            .border_1()
            .border_color(theme::foreground().alpha(0.10))
            .bg(theme::popover())
            .shadow_md()
            .text_size(theme::ui_px(12.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
            )
            .child(
                div()
                    .px(px(6.0))
                    .py(px(3.0))
                    .text_size(theme::ui_px(10.0))
                    .text_color(theme::muted_foreground())
                    .child(t("search.history")),
            );
        if self.find_history.is_empty() {
            return menu
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(4.0))
                        .text_size(theme::ui_px(11.0))
                        .text_color(theme::muted_foreground())
                        .child(t("search.historyEmpty")),
                )
                .into_any_element();
        }
        for (index, text) in self.find_history.iter().enumerate() {
            let pick = text.clone();
            menu = menu.child(
                div()
                    .id(("find-history-item", index))
                    .flex()
                    .items_center()
                    .h(px(26.0))
                    .px(px(6.0))
                    .rounded(px(theme::RADIUS_MD))
                    .hover(|style| style.bg(theme::accent()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.pick_find_history(pick.clone(), cx);
                        }),
                    )
                    .child(div().min_w_0().truncate().child(text.clone())),
            );
        }
        menu.into_any_element()
    }

}

fn find_toggle(
    id: &'static str,
    label: &'static str,
    on: bool,
    listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let mut button = div()
        .id(id)
        .rounded(px(theme::RADIUS_SM))
        .px(px(6.0))
        .py(px(2.0))
        .text_size(theme::ui_px(10.0))
        .on_click(listener)
        .child(t(label));
    button = if on {
        button
            .bg(theme::primary())
            .text_color(theme::primary_foreground())
    } else {
        button
            .bg(theme::muted())
            .text_color(theme::muted_foreground())
            .hover(|style| style.bg(theme::accent()))
    };
    button.into_any_element()
}


