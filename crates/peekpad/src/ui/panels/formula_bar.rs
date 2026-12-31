use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, MouseButton, MouseDownEvent, div, prelude::*, px,
};

use crate::app::Peekpad;
use crate::theme;
use crate::ui::icons::icon;
use crate::ui::text_field::TextField;

/// 名称框 + 值栏，对应 SheetLens 的 FormulaBar：底色 muted，两个字段白底。
/// 名称框可点击输入引用跳转（回车提交，Esc 还原）；有值时右侧出现展开/收起箭头，
/// 展开后值区最多 96px 高、可滚动换行显示。
pub fn render(
    name_input: Option<Entity<TextField>>,
    reference: &str,
    value: &str,
    expanded: bool,
    cx: &mut Context<Peekpad>,
) -> Div {
    let has_value = !value.is_empty();
    let mut bar = div()
        .flex()
        .flex_shrink_0()
        .items_start()
        .overflow_hidden()
        .border_b_1()
        .border_color(theme::border())
        .bg(theme::muted())
        .pr(px(6.0))
        .text_size(theme::ui_px(theme::TEXT_XS))
        .line_height(theme::ui_px(15.0));
    if !expanded {
        bar = bar.h(px(28.0));
    }
    // 名称框：未输入时显示当前选区引用，点击后换成输入框（同 SheetLens FormulaBar）。
    let name_box: AnyElement = if let Some(name_input) = name_input {
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .w(px(96.0))
            .h(px(28.0))
            .px(px(1.0))
            .border_r_1()
            .border_color(theme::border())
            .bg(theme::background())
            .font_family("Consolas")
            .child(name_input)
            .into_any_element()
    } else {
        div()
            .id("formula-name-box")
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .w(px(96.0))
            .h(px(28.0))
            .px(px(4.0))
            .border_r_1()
            .border_color(theme::border())
            .bg(theme::background())
            .font_family("Consolas")
            .truncate()
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.begin_formula_name_edit(window, cx);
                }),
            )
            .child(reference.to_owned())
            .into_any_element()
    };
    bar = bar.child(name_box);

    let toggle = |icon_name: &'static str| {
        div()
            .id("formula-expand")
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(px(14.0))
            .rounded(px(theme::RADIUS_SM))
            .hover(|style| style.bg(theme::accent()))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.formula_expanded = !this.formula_expanded;
                cx.notify();
            }))
            .child(icon(icon_name, 14.0, theme::muted_foreground()))
    };

    let field = if expanded {
        let mut expanded_col = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .bg(theme::background())
            .child(
                div()
                    .id("formula-value")
                    .w_full()
                    .min_w_0()
                    .py(px(6.0))
                    .pl(px(8.0))
                    .pr(px(24.0))
                    .max_h(px(96.0))
                    .overflow_y_scroll()
                    .whitespace_normal()
                    .child(value.to_owned()),
            );
        if has_value {
            expanded_col = expanded_col.child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .right(px(0.0))
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .child(toggle("chevron-up")),
            );
        }
        expanded_col
    } else {
        let mut row = div()
            .flex()
            .min_w_0()
            .w_full()
            .items_start()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .py(px(6.0))
                    .pl(px(8.0))
                    .child(value.to_owned()),
            );
        if has_value {
            row = row.child(div().mt(px(6.0)).child(toggle("chevron-down")));
        }
        div()
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .items_start()
            .h(px(28.0))
            .bg(theme::background())
            .child(row)
    };
    bar.child(field)
}
