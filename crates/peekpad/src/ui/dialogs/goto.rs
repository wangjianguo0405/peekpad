use gpui::{AnyElement, ClickEvent, Context, FontWeight, div, prelude::*, px, rgb};

use crate::app::Peekpad;
use crate::i18n::t;
use crate::theme::{self, TextTokens};

impl Peekpad {
    pub(crate) fn render_goto_overlay(&self, cx: &mut Context<Self>) -> AnyElement {
        let hint: AnyElement = if let Some(err) = &self.goto_error {
            div()
                .text_size(theme::ui_px(11.0))
                .text_color(theme::destructive())
                .child(err.clone())
                .into_any_element()
        } else {
            div()
                .text_size(theme::ui_px(11.0))
                .text_color(theme::muted_foreground())
                .child(t("goTo.hint"))
                .into_any_element()
        };
        div()
            .id("goto-overlay")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(0x000000).alpha(0.18))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .w(px(340.0))
                    .p(px(16.0))
                    .rounded(px(theme::RADIUS_LG))
                    .border_1()
                    .border_color(theme::border())
                    .bg(theme::popover())
                    .text_color(theme::popover_foreground())
                    .child(
                        div()
                            .type_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::foreground())
                            .child(t("ribbon.goTo")),
                    )
                    .child(self.goto_input.clone())
                    .child(hint)
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .id("goto-cancel")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .h(px(28.0))
                                    .px(px(10.0))
                                    .rounded(px(theme::RADIUS_MD))
                                    .border_1()
                                    .border_color(theme::border())
                                    .bg(theme::background())
                                    .type_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::foreground())
                                    .hover(|style| style.bg(theme::muted()))
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.close_goto(cx)
                                    }))
                                    .child(t("update.cancel")),
                            )
                            .child(
                                div()
                                    .id("goto-ok")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .h(px(28.0))
                                    .px(px(10.0))
                                    .rounded(px(theme::RADIUS_MD))
                                    .bg(theme::primary())
                                    .type_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::primary_foreground())
                                    .hover(|style| style.bg(theme::primary().alpha(0.8)))
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.apply_goto(cx)
                                    }))
                                    .child(t("goTo.ok")),
                            ),
                    ),
            )
            .into_any_element()
    }

}
