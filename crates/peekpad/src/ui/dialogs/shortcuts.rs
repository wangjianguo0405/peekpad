//! 快捷键参考对话框（对应 SheetLens ShortcutsDialog）：按 SheetLens 的快捷键清单列出，
//! 带搜索过滤，Esc / 点遮罩 / 右上角关闭。

use gpui::{
    AnyElement, ClickEvent, Context, FontWeight, MouseButton, MouseDownEvent, Window, div,
    prelude::*, px, rgb,
};

use crate::app::Peekpad;
use crate::i18n::t;
use crate::theme::{self, TextTokens};
use crate::ui::icons::icon;
use gpui_component::kbd::Kbd;

struct Shortcut {
    keys: &'static [&'static str],
    label: &'static str,
}

const SHORTCUTS: &[Shortcut] = &[
    Shortcut { keys: &["Ctrl+O"], label: "welcome.open" },
    Shortcut { keys: &["Ctrl+W"], label: "shortcuts.close" },
    Shortcut { keys: &["Ctrl+R"], label: "shortcuts.reload" },
    Shortcut { keys: &["Ctrl+Z", "Ctrl+Y"], label: "shortcuts.undoRedo" },
    Shortcut { keys: &["Ctrl+Tab", "Ctrl+Shift+Tab"], label: "shortcuts.workbook" },
    Shortcut { keys: &["Ctrl+Shift+E"], label: "shortcuts.fileTree" },
    Shortcut { keys: &["Ctrl+F"], label: "shortcuts.search" },
    Shortcut { keys: &["Ctrl+G", "F5"], label: "shortcuts.goTo" },
    Shortcut { keys: &["Ctrl+A"], label: "shortcuts.selectAll" },
    Shortcut { keys: &["Shift+Space", "Ctrl+Space"], label: "shortcuts.rowColumn" },
    Shortcut { keys: &["Ctrl+C"], label: "shortcuts.copy" },
    Shortcut { keys: &["←↑↓→"], label: "shortcuts.move" },
    Shortcut { keys: &["Shift+←↑↓→"], label: "shortcuts.extend" },
    Shortcut { keys: &["Ctrl+←↑↓→"], label: "shortcuts.edge" },
    Shortcut {
        keys: &["Ctrl+Shift+Home", "Ctrl+Shift+End"],
        label: "shortcuts.extendEnds",
    },
    Shortcut { keys: &["PageUp", "PageDown"], label: "shortcuts.page" },
    Shortcut { keys: &["Alt+PageUp", "Alt+PageDown"], label: "shortcuts.pageAcross" },
    Shortcut { keys: &["Enter", "Tab"], label: "shortcuts.enterTab" },
    Shortcut { keys: &["Home", "End"], label: "shortcuts.rowEnds" },
    Shortcut { keys: &["Ctrl+Home", "Ctrl+End"], label: "shortcuts.sheetEnds" },
    Shortcut { keys: &["Ctrl+PageUp", "Ctrl+PageDown"], label: "shortcuts.sheetStep" },
    Shortcut { keys: &["Ctrl+B", "Ctrl+I", "Ctrl+U"], label: "shortcuts.format" },
    Shortcut { keys: &["Ctrl+Shift+L"], label: "shortcuts.filter" },
    Shortcut { keys: &["Esc"], label: "shortcuts.escape" },
];

fn key_combo(combo: &str) -> AnyElement {
    let mut row = div().flex().items_center().gap(px(2.0));
    for part in combo.split('+') {
        row = row.child(
            Kbd::label(part.to_owned())
                .text_size(theme::ui_px(10.0))
                .line_height(theme::ui_px(14.0))
                .px(px(4.0))
                .py(px(1.0))
                .min_w(px(0.0)),
        );
    }
    row.into_any_element()
}

fn shortcut_matches(shortcut: &Shortcut, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let query = query.to_lowercase();
    t(shortcut.label).to_lowercase().contains(&query)
        || shortcut
            .keys
            .iter()
            .any(|combo| combo.to_lowercase().contains(&query))
}

/// 是否有快捷键的说明或按键组合匹配查询词（设置页全局搜索判断分区是否命中）。
pub(crate) fn shortcuts_match(query: &str) -> bool {
    !query.trim().is_empty()
        && SHORTCUTS
            .iter()
            .any(|shortcut| shortcut_matches(shortcut, query.trim()))
}

/// 快捷键列表（独立快捷键对话框与设置 › 快捷键共用）。
/// `primary` 与 `secondary` 同时生效（各自为空时不参与过滤）；`columns` 为 1 或 2；
/// `max_height` 为 Some 时列表自身滚动。
pub(crate) fn render_shortcuts_grid(
    primary: &str,
    secondary: &str,
    keys_width: f32,
    columns: usize,
    max_height: Option<f32>,
) -> AnyElement {
    let shown: Vec<&Shortcut> = SHORTCUTS
        .iter()
        .filter(|shortcut| shortcut_matches(shortcut, primary) && shortcut_matches(shortcut, secondary))
        .collect();
    let mut root = div()
        .id("shortcuts-list")
        .flex()
        .flex_row()
        .gap(px(20.0))
        .w_full();
    if let Some(height) = max_height {
        root = root.h(px(height)).overflow_y_scroll();
    }
    if shown.is_empty() {
        return root
            .justify_center()
            .child(
                div()
                    .flex()
                    .flex_1()
                    .justify_center()
                    .py(px(24.0))
                    .text_size(theme::ui_px(12.0))
                    .line_height(theme::ui_px(18.0))
                    .text_color(theme::muted_foreground())
                    .child(t("shortcuts.noMatch")),
            )
            .into_any_element();
    }
    let per_column = shown.len().div_ceil(columns.max(1));
    for column_ix in 0..columns.max(1) {
        let start = column_ix * per_column;
        let end = ((column_ix + 1) * per_column).min(shown.len());
        if start >= end {
            continue;
        }
        let group = &shown[start..end];
        let mut col = div().flex().flex_col().flex_1().min_w_0().gap(px(4.0));
        for shortcut in group {
            let mut keys = div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap(px(3.0))
                .w(px(keys_width))
                .flex_shrink_0();
            for (ix, combo) in shortcut.keys.iter().enumerate() {
                if ix > 0 {
                    keys = keys.child(
                        div()
                            .text_size(theme::ui_px(10.0))
                            .line_height(theme::ui_px(14.0))
                            .text_color(theme::muted_foreground().alpha(0.6))
                            .child("/"),
                    );
                }
                keys = keys.child(key_combo(combo));
            }
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .min_w_0()
                    .child(keys)
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .text_size(theme::ui_px(theme::BODY_SIZE))
                            .line_height(theme::ui_px(theme::BODY_LINE))
                            .text_color(theme::foreground())
                            .child(t(shortcut.label)),
                    ),
            );
        }
        root = root.child(col);
    }
    root.into_any_element()
}

impl Peekpad {
    pub fn open_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shortcuts_open = true;
        self.popup_menu = None;
        self.context_menu = None;
        self.palette = None;
        self.filter_popup = None;
        self.shortcut_search.update(cx, |field, cx| field.clear(cx));
        let handle = self.shortcut_search.read(cx).focus_handle.clone();
        window.focus(&handle, cx);
        cx.notify();
    }

    pub fn close_shortcuts(&mut self, cx: &mut Context<Self>) {
        if self.shortcuts_open {
            self.shortcuts_open = false;
            self.shortcut_search.update(cx, |field, cx| field.clear(cx));
            self.refocus_pending = true;
            cx.notify();
        }
    }

    pub(crate) fn render_shortcuts_dialog(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.shortcuts_open {
            return None;
        }
        let vp = window.viewport_size();
        let list_w = (vp.width.as_f32() - 24.0).min(672.0).max(320.0);
        let query = self.shortcut_search.read(cx).text().trim().to_lowercase();
        let columns = render_shortcuts_grid(&query, "", 140.0 * theme::ui_scale(), 2, Some(272.0));
        let panel = div()
            .id("shortcuts-panel")
            .flex()
            .flex_col()
            .gap(px(16.0))
            .w(px(list_w))
            .h(px(500.0))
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
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(theme::ui_px(14.0))
                            .line_height(theme::ui_px(20.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t("shortcuts.title")),
                    )
                    .child(
                        div()
                            .type_xs()
                            .text_color(theme::muted_foreground())
                            .child(t("shortcuts.description")),
                    ),
            )
            .child(
                div()
                    .h(px(28.0))
                    .flex_shrink_0()
                    .child(self.shortcut_search.clone()),
            )
            .child(columns);
        let close = div()
            .id("shortcuts-close")
            .absolute()
            .top(px(10.0))
            .right(px(10.0))
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.0))
            .rounded(px(theme::RADIUS_SM))
            .hover(|style| style.bg(theme::accent()))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close_shortcuts(cx)))
            .child(icon("x", 16.0, theme::muted_foreground()));
        Some(
            div()
                .id("shortcuts-overlay")
                .occlude()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgb(0x000000).alpha(0.5))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _: &MouseDownEvent, _, cx| this.close_shortcuts(cx)),
                )
                .child(div().relative().child(panel).child(close))
                .into_any_element(),
        )
    }
}
