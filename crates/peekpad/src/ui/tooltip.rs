//! 统一的应用内悬停提示（对应 SheetLens Hint/Tooltip）：即时显示、可样式化，替代系统 title。

use gpui::{AnyView, App, IntoElement, Render, SharedString, Window, div, prelude::*, px};

use crate::theme;

struct HintView {
    text: SharedString,
}

impl Render for HintView {
    fn render(&mut self, _window: &mut Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
            .px(px(8.0))
            .py(px(4.0))
            .max_w(px(300.0))
            .rounded(px(theme::RADIUS_MD))
            .bg(theme::popover())
            .border_1()
            .border_color(theme::border())
            .shadow_md()
            .text_size(theme::ui_px(11.0))
            .line_height(theme::ui_px(16.0))
            .text_color(theme::foreground())
            .child(self.text.clone())
    }
}

/// 供 `.tooltip(hint("…"))` 使用的构建器。
pub fn hint(label: impl Into<String>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text: SharedString = label.into().into();
    move |_window, cx| {
        let text = text.clone();
        cx.new(|_| HintView { text }).into()
    }
}
