use gpui::{
    AnyElement, Context, FontWeight, MouseButton, MouseDownEvent, Window, div, prelude::*, px,
};
use peekpad_core::excel::ValueCount;

use crate::app::Peekpad;
use crate::i18n::{t, t_fmt};
use crate::theme;
use crate::views::excel;

#[derive(Clone)]
pub struct FilterPopup {
    pub sheet: String,
    pub button_col: u32,
    pub data_col: u32,
    pub first_row: u32,
    pub last_row: u32,
    pub values: Vec<ValueCount>,
    pub checked: std::collections::HashSet<String>,
    pub query: String,
    pub loading: bool,
    pub error: Option<String>,
    pub x: f32,
    pub y: f32,
}

impl Peekpad {
    pub(crate) fn render_filter_popup(
        &self,
        popup: FilterPopup,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let vp = window.viewport_size();
        let width = 256.0f32;
        let left = popup.x.clamp(8.0, (vp.width.as_f32() - width - 8.0).max(8.0));
        let top = if popup.y + 340.0 > vp.height.as_f32() {
            (popup.y - 300.0).max(8.0)
        } else {
            (popup.y + 4.0).max(8.0)
        };
        let mut list = div()
            .id("filter-values")
            .max_h(px(224.0))
            .overflow_y_scroll()
            .p(px(4.0))
            .flex()
            .flex_col()
            .gap(px(1.0));
        for (ix, item) in popup.values.iter().enumerate() {
            let value = item.value.clone();
            let checked = popup.checked.contains(&value);
            let label = if value.is_empty() {
                t("filter.blank")
            } else {
                value.clone()
            };
            let check_box = div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(14.0))
                .rounded(px(2.0))
                .border_1()
                .border_color(if checked { theme::primary() } else { theme::input() })
                .bg(if checked { theme::primary() } else { theme::background() })
                .text_size(theme::ui_px(10.0))
                .text_color(theme::primary_foreground())
                .child(if checked { "✓" } else { "" });
            let row = div()
                .id(format!("filter-opt-{ix}"))
                .flex()
                .items_center()
                .gap(px(8.0))
                .h(px(24.0))
                .px(px(6.0))
                .rounded(px(theme::RADIUS_SM))
                .text_size(theme::ui_px(11.0))
                .text_color(theme::foreground())
                .hover(|style| style.bg(theme::accent()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.toggle_filter_popup_value(value.clone(), cx);
                    }),
                )
                .child(check_box)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(label),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(theme::ui_px(10.0))
                        .text_color(theme::muted_foreground())
                        .child(item.count.to_string()),
                );
            list = list.child(row);
        }
        if popup.values.is_empty() {
            let message = if popup.query.trim().is_empty() {
                t("filter.emptyValues")
            } else {
                t("filter.noMatch")
            };
            list = list.child(
                div()
                    .px(px(8.0))
                    .py(px(12.0))
                    .text_size(theme::ui_px(11.0))
                    .text_color(theme::muted_foreground())
                    .child(message),
            );
        }
        let count_text = if popup.checked.is_empty() {
            t("filter.allValues")
        } else {
            t_fmt("filter.selected", &[&popup.checked.len().to_string()])
        };
        let footer = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .border_t_1()
            .border_color(theme::border())
            .p(px(6.0))
            .child(
                div()
                    .text_size(theme::ui_px(10.0))
                    .text_color(theme::muted_foreground())
                    .child(count_text),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .id("filter-clear-col")
                            .flex()
                            .items_center()
                            .justify_center()
                            .h(px(24.0))
                            .px(px(8.0))
                            .rounded(px(theme::RADIUS_SM))
                            .text_size(theme::ui_px(11.0))
                            .text_color(theme::foreground())
                            .hover(|style| style.bg(theme::accent()))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    this.clear_filter_popup_column(cx);
                                }),
                            )
                            .child(t("ribbon.clear")),
                    )
                    .child(
                        div()
                            .id("filter-apply")
                            .flex()
                            .items_center()
                            .justify_center()
                            .h(px(24.0))
                            .px(px(10.0))
                            .rounded(px(theme::RADIUS_SM))
                            .bg(theme::primary())
                            .text_size(theme::ui_px(11.0))
                            .text_color(theme::primary_foreground())
                            .hover(|style| style.opacity(0.9))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    this.apply_filter_popup(cx);
                                }),
                            )
                            .child(t("filter.apply")),
                    ),
            );
        div()
            .id("filter-popup")
            .occlude()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(width))
            .flex()
            .flex_col()
            .rounded(px(theme::RADIUS_MD))
            .border_1()
            .border_color(theme::border())
            .bg(theme::popover())
            .text_color(theme::popover_foreground())
            .shadow_sm()
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(10.0))
                    .h(px(30.0))
                    .border_b_1()
                    .border_color(theme::border())
                    .text_size(theme::ui_px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child(t_fmt(
                        "filter.columnTitle",
                        &[&excel::column_label(popup.data_col)],
                    )),
            )
            .child(
                div()
                    .border_b_1()
                    .border_color(theme::border())
                    .p(px(6.0))
                    .child(self.filter_search.clone()),
            )
            .child(list)
            .child(if let Some(error) = &popup.error {
                div()
                    .border_t_1()
                    .border_color(theme::border())
                    .px(px(8.0))
                    .py(px(4.0))
                    .text_size(theme::ui_px(10.0))
                    .text_color(theme::destructive())
                    .child(error.clone())
                    .into_any_element()
            } else {
                div().into_any_element()
            })
            .child(footer)
            .into_any_element()
    }
}


