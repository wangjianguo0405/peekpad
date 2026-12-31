use gpui::{
    AnyElement, App, ClickEvent, Context, Div, FontWeight, MouseButton, MouseDownEvent, Rgba,
    Window, div, prelude::*, px, rgb, transparent_black,
};

use crate::app::{PaletteKind, Peekpad, RibbonTab};
use crate::i18n::{t, t_fmt};
use crate::theme::{self, TextTokens};
use crate::ui::icons::icon;
use crate::ui::tooltip::hint;
use crate::views::excel;

const TABS: &[(RibbonTab, &str)] = &[
    (RibbonTab::Home, "ribbon.tabHome"),
    (RibbonTab::Insert, "ribbon.insert"),
    (RibbonTab::Draw, "ribbon.tabDraw"),
    (RibbonTab::PageLayout, "ribbon.pageLayoutView"),
    (RibbonTab::Formulas, "ribbon.tabFormulas"),
    (RibbonTab::Data, "ribbon.data"),
    (RibbonTab::Review, "ribbon.tabReview"),
    (RibbonTab::View, "toolbar.view"),
];

#[derive(Clone, Copy)]
struct BandFit {
    tight: bool,
    hidden_groups: usize,
    total_groups: usize,
}

thread_local! {
    static BAND_FIT: std::cell::Cell<BandFit> = const {
        std::cell::Cell::new(BandFit { tight: false, hidden_groups: 0, total_groups: usize::MAX })
    };
    static GROUP_CURSOR: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn band_tight() -> bool {
    BAND_FIT.with(|fit| fit.get().tight)
}

/// 当前正在构建的分组是否已被窄窗适配收起了小按钮文字（SheetLens data-icons-only）。
fn icons_only_now() -> bool {
    BAND_FIT.with(|fit| {
        let fit = fit.get();
        if fit.hidden_groups == 0 || fit.total_groups == usize::MAX {
            return false;
        }
        let index = GROUP_CURSOR.with(|cursor| cursor.get());
        index + fit.hidden_groups >= fit.total_groups
    })
}

/// 功能区，对应 SheetLens Ribbon：顶部撤销/重做 + 选项卡，下方 104px 高的白底内容带。
pub fn render(app: &Peekpad, window: &Window, cx: &mut Context<Peekpad>) -> Div {
    let mut outer = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .bg(theme::muted())
        .px(px(8.0))
        .pb(px(8.0));

    let mut tabs_row = div()
        .flex()
        .items_stretch()
        .gap(px(2.0))
        .pt(px(2.0))
        .h(px(26.0))
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(2.0))
                .border_r_1()
                .border_color(theme::border())
                .pr(px(4.0))
                .mr(px(2.0))
                .child(history_button("undo", !app.undo_stack.is_empty(), cx.listener(|this, _: &ClickEvent, _, cx| this.undo_session(cx))))
                .child(history_button("redo", !app.redo_stack.is_empty(), cx.listener(|this, _: &ClickEvent, _, cx| this.redo_session(cx)))),
        );

    for (index, (tab, label)) in TABS.iter().enumerate() {
        let tab = *tab;
        let active = app.ribbon_tab == tab;
        let underline: gpui::Hsla = if active {
            theme::primary().into()
        } else {
            transparent_black()
        };
        let mut item = div()
            .id(("ribbon-tab", index))
            .flex()
            .flex_col()
            .flex_shrink_0()
            .text_size(theme::ui_px(13.0))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.ribbon_tab = tab;
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .px(px(10.0))
                    .child(t(label)),
            )
            .child(div().h(px(2.0)).mx(px(6.0)).rounded_full().bg(underline));
        item = if active {
            item.text_color(theme::foreground())
        } else {
            item.text_color(theme::muted_foreground())
                .hover(|style| style.text_color(theme::foreground()))
        };
        tabs_row = tabs_row.child(item);
    }

    tabs_row = tabs_row.child(div().flex_1()).child(
        div()
            .id("ribbon-collapse")
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(px(24.0))
            .rounded(px(3.0))
            .tooltip(hint(t(if app.ribbon_collapsed {
                "ribbon.expandRibbon"
            } else {
                "ribbon.collapseRibbon"
            })))
            .hover(|style| style.bg(theme::accent()))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_ribbon_collapsed(cx)))
            .child(icon(
                if app.ribbon_collapsed {
                    "chevron-down"
                } else {
                    "chevron-up"
                },
                14.0,
                theme::muted_foreground(),
            )),
    );
    outer = outer.child(tabs_row);
    if app.ribbon_collapsed {
        return outer;
    }

    // 窄窗适配（SheetLens Ribbon fit）：空间不够时先收紧间距，再从右侧分组起逐步
    // 收起小按钮文字；所有图标仍保留，命令始终可点。
    let mut available = window.viewport_size().width.as_f32();
    if app.show_file_tree && app.active.is_some() {
        available -= app.file_tree_width + 4.0;
    }
    if app.show_sheet_list && app.active.is_some() {
        available -= app.sheet_sidebar_width + 4.0;
    }
    let (total_groups, estimated_width, savings_per_group) = match app.ribbon_tab {
        RibbonTab::Home => (7usize, 1280.0f32, 64.0f32),
        RibbonTab::View => (4, 720.0, 70.0),
        RibbonTab::PageLayout => (PAGE_LAYOUT_HEAD.groups.len() + 2, 920.0, 64.0),
        RibbonTab::Insert => (INSERT_TAB.groups.len(), 900.0, 70.0),
        RibbonTab::Draw => (DRAW_TAB.groups.len(), 720.0, 70.0),
        RibbonTab::Formulas => (FORMULAS_TAB.groups.len(), 820.0, 70.0),
        RibbonTab::Data => (DATA_TAB.groups.len(), 760.0, 70.0),
        RibbonTab::Review => (REVIEW_TAB.groups.len(), 700.0, 70.0),
    };
    let inner = (available - 24.0).max(120.0);
    let tight = inner < estimated_width;
    let hidden_groups = if tight {
        (((estimated_width - inner) / savings_per_group).ceil() as usize).clamp(0, total_groups)
    } else {
        0
    };
    BAND_FIT.with(|fit| {
        fit.set(BandFit {
            tight,
            hidden_groups,
            total_groups,
        })
    });
    GROUP_CURSOR.with(|cursor| cursor.set(0));
    let body = match app.ribbon_tab {
        RibbonTab::Home => home_tab(app, cx),
        RibbonTab::View => view_tab(app, cx),
        other => simple_tab(other, app, cx),
    };
    BAND_FIT.with(|fit| {
        fit.set(BandFit {
            tight: false,
            hidden_groups: 0,
            total_groups: usize::MAX,
        })
    });
    outer.child(
        div()
            .flex()
            .items_stretch()
            .gap(if tight { px(0.0) } else { px(2.0) })
            .h(px(104.0))
            .mt(px(4.0))
            .rounded(px(theme::RADIUS_LG))
            .border_1()
            .border_color(theme::border().alpha(0.6))
            .bg(theme::background())
            .px(if tight { px(6.0) } else { px(12.0) })
            .py(px(4.0))
            .shadow_sm()
            .overflow_hidden()
            .child(body),
    )
}

fn history_button(
    name: &'static str,
    enabled: bool,
    listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let mut button = div()
        .id(name)
        .flex()
        .items_center()
        .justify_center()
        .size(px(24.0))
        .rounded(px(3.0))
        .tooltip(hint(t(if name == "undo" { "toolbar.undo" } else { "toolbar.redo" })));
    if enabled {
        button = button
            .hover(|style| style.bg(theme::accent()))
            .on_click(listener)
            .child(icon(name, 14.0, theme::muted_foreground()));
    } else {
        button = button
            .opacity(0.4)
            .child(icon(name, 14.0, theme::muted_foreground()));
    }
    button.into_any_element()
}

fn group(label: &'static str, content: Div) -> Div {
    GROUP_CURSOR.with(|cursor| cursor.set(cursor.get() + 1));
    let side_pad = if band_tight() { 5.0 } else { 8.0 };
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .h_full()
        .px(px(side_pad))
        .py(px(2.0))
        .gap(px(4.0))
        .border_r_1()
        .border_color(theme::border())
        .child(div().flex().flex_1().items_center().child(content))
        .child(
            div()
                .text_size(theme::ui_px(10.0))
                .line_height(theme::ui_px(10.0))
                .text_color(theme::muted_foreground().alpha(0.8))
                .whitespace_nowrap()
                .child(t(label)),
        )
}

/// 功能区最后一个分组：不画右侧分隔线。
fn group_last(label: &'static str, content: Div) -> Div {
    group(label, content).border_r_0()
}

/// Ribbon 按钮禁用时保持前景色、整体 50% 透明（shadcn Button 的 `disabled:opacity-50`）。
fn enabled_color(_enabled: bool) -> Rgba {
    theme::foreground()
}

fn button_label(label: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .w(px(44.0))
        .h(px(36.0))
        .child(
            div()
                // 固定 44px 宽并允许换行：长标签（如“编辑数据透视表”）折成多行，不再溢出压到相邻按钮
                // （同 SheetLens RibbonLarge 的 w-11 + line-clamp-3 + whitespace-normal）。
                .w_full()
                .overflow_hidden()
                .text_size(theme::ui_px(11.0))
                .line_height(theme::ui_px(11.0))
                .text_center()
                .whitespace_normal()
                .child(t(label)),
        )
}

fn large_button(icon_name: Option<&'static str>, label: &'static str, enabled: bool) -> Div {
    let mut button = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .min_h(px(58.0))
        .min_w(px(if band_tight() { 0.0 } else { 56.0 }))
        .px(px(if band_tight() { 5.0 } else { 8.0 }))
        .rounded(px(3.0));
    if let Some(name) = icon_name {
        button = button.child(div().flex().items_center().justify_center().h(px(26.0)).child(icon(
            name,
            26.0,
            enabled_color(enabled),
        )));
    }
    button = button.child(button_label(label));
    if enabled {
        button
            .text_color(theme::foreground())
            .hover(|style| style.bg(theme::accent()))
    } else {
        button.text_color(theme::foreground()).opacity(0.5)
    }
}

/// RibbonButton：h-7、图标 + 文字的宽行按钮（如“自动换行”“合并后居中”）。
fn small_button(icon_name: Option<&'static str>, label: &'static str, enabled: bool) -> Div {
    let mut button = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(28.0))
        .px(px(8.0))
        .rounded(px(3.0))
        .type_xs()
        .whitespace_nowrap();
    button = if enabled {
        button
            .text_color(theme::foreground())
            .hover(|style| style.bg(theme::accent()))
    } else {
        button.text_color(theme::foreground()).opacity(0.5)
    };
    if let Some(name) = icon_name {
        button = button.child(icon(name, 15.0, enabled_color(enabled)));
    }
    if icons_only_now() && icon_name.is_some() {
        button
    } else {
        button.child(t(label))
    }
}

/// RibbonSmall：h-6 的紧凑行，放在大按钮旁边或“编辑”组里纵向堆叠。
fn ribbon_small(icon_name: Option<&'static str>, label: &'static str, enabled: bool) -> Div {
    let mut button = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(24.0))
        .px(px(6.0))
        .rounded(px(2.0))
        .type_xs()
        .whitespace_nowrap();
    button = if enabled {
        button
            .text_color(theme::foreground())
            .hover(|style| style.bg(theme::accent()))
    } else {
        button.text_color(theme::foreground()).opacity(0.5)
    };
    if let Some(name) = icon_name {
        button = button.child(icon(name, 15.0, enabled_color(enabled)));
    }
    if icons_only_now() && icon_name.is_some() {
        button
    } else {
        button.child(t(label))
    }
}

/// RibbonMenuButton (compact)：h-5、10px 字号的小行，带下拉箭头（样式/单元格组）。
fn compact_menu_button(icon_name: &'static str, label: &'static str, enabled: bool) -> Div {
    let mut button = div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .h(px(20.0))
        .px(px(6.0))
        .rounded(px(3.0))
        .text_size(theme::ui_px(10.0))
        .whitespace_nowrap();
    button = if enabled {
        button
            .text_color(theme::foreground())
            .hover(|style| style.bg(theme::accent()))
    } else {
        button.text_color(theme::foreground()).opacity(0.5)
    };
    let mut button = button.child(icon(icon_name, 14.0, enabled_color(enabled)));
    if !icons_only_now() {
        button = button.child(t(label));
    }
    button.child(
        div()
            .flex()
            .items_center()
            .opacity(0.6)
            .child(icon("chevron-down", 12.0, enabled_color(enabled))),
    )
}

/// 用小符号/字母代替图标的按钮（B、I、U、S、$、% 等），尺寸对齐 RibbonIcon（28×28）。
fn text_icon_button(
    glyph: &'static str,
    weight: FontWeight,
    italic: bool,
    enabled: bool,
) -> Div {
    let mut button = div()
        .flex()
        .items_center()
        .justify_center()
        .h(px(28.0))
        .min_w(px(28.0))
        .px(px(4.0))
        .rounded(px(3.0))
        .text_size(theme::ui_px(12.0))
        .font_weight(weight)
        .whitespace_nowrap();
    if italic {
        button = button.italic();
    }
    button = if enabled {
        button
            .text_color(theme::foreground())
            .hover(|style| style.bg(theme::accent()))
    } else {
        button.text_color(theme::foreground()).opacity(0.5)
    };
    button.child(glyph)
}

fn icon_button(name: &'static str, enabled: bool) -> Div {
    let mut button = div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded(px(3.0));
    button = if enabled {
        button.hover(|style| style.bg(theme::accent()))
    } else {
        button.opacity(0.5)
    };
    button.child(icon(name, 15.0, enabled_color(enabled)))
}

fn combo(text: String, width: f32) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(4.0))
        .h(px(28.0))
        .w(px(width))
        .px(px(8.0))
        .rounded(px(3.0))
        .border_1()
        .border_color(theme::input())
        .bg(theme::background())
        .type_xs()
        .text_color(theme::foreground())
        .overflow_hidden()
        .whitespace_nowrap()
        .child(div().min_w_0().truncate().child(text))
        .child(div().flex().items_center().opacity(0.6).child(icon(
            "chevron-down",
            12.0,
            theme::foreground(),
        )))
}

fn format_text_button(
    id: &'static str,
    glyph: &'static str,
    weight: FontWeight,
    italic: bool,
    pressed: bool,
    listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let mut button = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(28.0))
        .min_w(px(28.0))
        .px(px(4.0))
        .rounded(px(3.0))
        .text_size(theme::ui_px(12.0))
        .font_weight(weight)
        .whitespace_nowrap()
        .text_color(theme::foreground())
        .on_click(listener);
    if italic {
        button = button.italic();
    }
    if pressed {
        button = button.bg(theme::accent());
    }
    button.hover(|style| style.bg(theme::accent())).child(glyph).into_any_element()
}

fn format_icon_button(
    id: &'static str,
    name: &'static str,
    pressed: bool,
    listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let mut button = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded(px(3.0))
        .on_click(listener);
    if pressed {
        button = button.bg(theme::accent());
    }
    button
        .hover(|style| style.bg(theme::accent()))
        .child(icon(name, 15.0, theme::foreground()))
        .into_any_element()
}

fn format_small_button(
    id: &'static str,
    name: &'static str,
    label: &'static str,
    pressed: bool,
    listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let mut button = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(28.0))
        .px(px(8.0))
        .rounded(px(3.0))
        .type_xs()
        .whitespace_nowrap()
        .text_color(theme::foreground())
        .on_click(listener);
    if pressed {
        button = button.bg(theme::accent());
    }
    let mut button = button
        .hover(|style| style.bg(theme::accent()))
        .child(icon(name, 15.0, theme::foreground()));
    if !icons_only_now() {
        button = button.child(t(label));
    }
    button.tooltip(hint(t(label))).into_any_element()
}

fn step_font_px(size_px: f64, direction: i32) -> f64 {
    const STEPS: [f64; 16] = [8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 26.0, 28.0, 36.0, 48.0, 72.0];
    let points = size_px * 0.75;
    let next = if direction > 0 {
        STEPS.iter().copied().find(|size| *size > points + 0.001)
    } else {
        STEPS.iter().rev().copied().find(|size| *size < points - 0.001)
    };
    next.map(|size| size * 4.0 / 3.0).unwrap_or(size_px)
}

pub(crate) fn active_font_px(app: &Peekpad) -> f64 {
    let fallback = app
        .active_doc()
        .and_then(|doc| doc.excel.as_ref())
        .and_then(|state| state.metrics.as_ref())
        .map(|m| m.layout.font_size_px)
        .unwrap_or(12.0);
    app.active_cell_style()
        .and_then(|style| style.size_px)
        .filter(|size| *size > 0.0)
        .unwrap_or(fallback)
}

/// 字号框里的磅值：像素 × 0.75，最多一位小数（SheetLens SizeBox）。
pub(crate) fn points_label(size_px: f64) -> String {
    let points = (size_px * 0.75 * 10.0).round() / 10.0;
    if (points - points.round()).abs() < 0.05 {
        format!("{}", points.round() as i32)
    } else {
        format!("{points:.1}")
    }
}

fn fill_color_split(app: &Peekpad, cx: &mut Context<Peekpad>) -> Div {
    let bar = theme::parse_hex(&app.mark_color).unwrap_or(rgb(0xffe699));
    div()
        .flex()
        .items_center()
        .child(
            div()
                .id("fmt-fill")
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .h(px(28.0))
                .px(px(4.0))
                .gap(px(1.0))
                .rounded(px(3.0))
                .hover(|style| style.bg(theme::accent()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        let color = this.mark_color.clone();
                        this.apply_mark_fill(Some(color), cx);
                    }),
                )
                .child(icon("fill", 15.0, theme::foreground()))
                .child(div().w(px(14.0)).h(px(3.0)).rounded(px(1.0)).bg(bar)),
        )
        .child(
            div()
                .id("fmt-fill-more")
                .flex()
                .items_center()
                .justify_center()
                .h(px(28.0))
                .w(px(14.0))
                .rounded(px(3.0))
                .hover(|style| style.bg(theme::accent()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.open_color_palette(PaletteKind::Fill, ev.position, cx);
                    }),
                )
                .child(icon("chevron-down", 12.0, theme::foreground())),
        )
}

fn font_color_split(app: &Peekpad, cx: &mut Context<Peekpad>) -> Div {
    let bar = theme::parse_hex(&app.font_color).unwrap_or(rgb(0xc00000));
    div()
        .flex()
        .items_center()
        .child(
            div()
                .id("fmt-font-color")
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .h(px(28.0))
                .px(px(4.0))
                .gap(px(1.0))
                .rounded(px(3.0))
                .hover(|style| style.bg(theme::accent()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        let color = this.font_color.clone();
                        this.apply_font_color(Some(color), cx);
                    }),
                )
                .child(
                    div()
                        .text_size(theme::ui_px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::foreground())
                        .child("A"),
                )
                .child(div().w(px(14.0)).h(px(3.0)).rounded(px(1.0)).bg(bar)),
        )
        .child(
            div()
                .id("fmt-font-color-more")
                .flex()
                .items_center()
                .justify_center()
                .h(px(28.0))
                .w(px(14.0))
                .rounded(px(3.0))
                .hover(|style| style.bg(theme::accent()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.open_color_palette(PaletteKind::Font, ev.position, cx);
                    }),
                )
                .child(icon("chevron-down", 12.0, theme::foreground())),
        )
}

fn filter_on(app: &Peekpad) -> bool {
    app.active_doc()
        .and_then(|doc| doc.excel.as_ref())
        .and_then(|state| {
            state
                .metrics
                .as_ref()
                .and_then(|m| state.effective_auto_filter(m))
        })
        .is_some()
}

fn home_tab(app: &Peekpad, cx: &mut Context<Peekpad>) -> Div {
    let (family, _size) = current_font_labels(app);
    let style = app.active_cell_style().unwrap_or_default();
    let vertical = style.vertical.unwrap_or("bottom");
    let horizontal = style.horizontal;
    div()
        .flex()
        .items_stretch()
        .gap(px(2.0))
        .h_full()
        // 剪贴板
        .child(group(
            "ribbon.clipboard",
            div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .child(large_button(Some("clipboard-paste"), "ribbon.paste", false))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap(px(2.0))
                        .child(ribbon_small(Some("scissors"), "ribbon.cut", false))
                        .child(ribbon_small(Some("copy"), "tree.copy", false))
                        .child(ribbon_small(Some("brush"), "ribbon.formatPainter", false)),
                ),
        ))
        // 字体
        .child(group(
            "ribbon.font",
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .child(
                            div()
                                .id("fmt-font-family")
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(4.0))
                                .h(px(28.0))
                                .w(px(144.0))
                                .px(px(6.0))
                                .rounded(px(3.0))
                                .border_1()
                                .border_color(theme::input())
                                .type_xs()
                                .text_color(theme::foreground())
                                .whitespace_nowrap()
                                .hover(|style| style.bg(theme::accent()))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                        cx.stop_propagation();
                                        this.ribbon_font_menu =
                                            Some((ev.position.x.as_f32(), ev.position.y.as_f32() + 6.0));
                                        cx.notify();
                                    }),
                                )
                                .child(div().min_w_0().truncate().child(family))
                                .child(icon("chevron-down", 12.0, theme::foreground())),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .h(px(28.0))
                                .w(px(44.0))
                                .px(px(2.0))
                                .rounded(px(3.0))
                                .border_1()
                                .border_color(theme::input())
                                .bg(theme::background())
                                .text_size(theme::ui_px(12.0))
                                .child(app.ribbon_size_input.clone()),
                        )
                        .child(format_text_button(
                            "fmt-size-up",
                            "A▴",
                            FontWeight::SEMIBOLD,
                            false,
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                let next = step_font_px(active_font_px(this), 1);
                                this.apply_cell_format(
                                    excel::CellFormat {
                                        size_px: Some(next),
                                        ..Default::default()
                                    },
                                    cx,
                                );
                            }),
                        ))
                        .child(format_text_button(
                            "fmt-size-down",
                            "A▾",
                            FontWeight::SEMIBOLD,
                            false,
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                let next = step_font_px(active_font_px(this), -1);
                                this.apply_cell_format(
                                    excel::CellFormat {
                                        size_px: Some(next),
                                        ..Default::default()
                                    },
                                    cx,
                                );
                            }),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .child(format_text_button(
                            "fmt-bold",
                            "B",
                            FontWeight::BOLD,
                            false,
                            style.bold,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                let next = !this
                                    .active_cell_style()
                                    .map(|s| s.bold)
                                    .unwrap_or(false);
                                this.apply_cell_format(
                                    excel::CellFormat {
                                        bold: Some(next),
                                        ..Default::default()
                                    },
                                    cx,
                                );
                            }),
                        ))
                        .child(format_text_button(
                            "fmt-italic",
                            "I",
                            FontWeight::NORMAL,
                            true,
                            style.italic,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                let next = !this
                                    .active_cell_style()
                                    .map(|s| s.italic)
                                    .unwrap_or(false);
                                this.apply_cell_format(
                                    excel::CellFormat {
                                        italic: Some(next),
                                        ..Default::default()
                                    },
                                    cx,
                                );
                            }),
                        ))
                        .child(format_text_button(
                            "fmt-underline",
                            "U",
                            FontWeight::NORMAL,
                            false,
                            style.underline.is_some(),
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                let on = this
                                    .active_cell_style()
                                    .map(|s| s.underline.is_some())
                                    .unwrap_or(false);
                                this.apply_cell_format(
                                    excel::CellFormat {
                                        underline: Some(if on { None } else { Some("single") }),
                                        ..Default::default()
                                    },
                                    cx,
                                );
                            }),
                        ))
                        .child(format_text_button(
                            "fmt-strike",
                            "S",
                            FontWeight::NORMAL,
                            false,
                            style.strike,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                let next = !this
                                    .active_cell_style()
                                    .map(|s| s.strike)
                                    .unwrap_or(false);
                                this.apply_cell_format(
                                    excel::CellFormat {
                                        strike: Some(next),
                                        ..Default::default()
                                    },
                                    cx,
                                );
                            }),
                        ))
                        .child(icon_button("borders", true))
                        .child(fill_color_split(app, cx))
                        .child(font_color_split(app, cx)),
                ),
        ))
        // 对齐
        .child(group(
            "ribbon.align",
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(1.0))
                        .child(
                            div()
                                .flex()
                                .gap(px(2.0))
                                .child(format_icon_button(
                                    "fmt-align-top",
                                    "align-top",
                                    vertical == "top",
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.apply_cell_format(
                                            excel::CellFormat {
                                                vertical: Some("top"),
                                                ..Default::default()
                                            },
                                            cx,
                                        );
                                    }),
                                ))
                                .child(format_icon_button(
                                    "fmt-align-middle",
                                    "align-middle",
                                    vertical == "middle",
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.apply_cell_format(
                                            excel::CellFormat {
                                                vertical: Some("middle"),
                                                ..Default::default()
                                            },
                                            cx,
                                        );
                                    }),
                                ))
                                .child(format_icon_button(
                                    "fmt-align-bottom",
                                    "align-bottom",
                                    vertical == "bottom",
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.apply_cell_format(
                                            excel::CellFormat {
                                                vertical: Some("bottom"),
                                                ..Default::default()
                                            },
                                            cx,
                                        );
                                    }),
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(2.0))
                                .child(format_icon_button(
                                    "fmt-align-left",
                                    "align-left",
                                    horizontal == Some("left"),
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.apply_cell_format(
                                            excel::CellFormat {
                                                horizontal: Some("left"),
                                                ..Default::default()
                                            },
                                            cx,
                                        );
                                    }),
                                ))
                                .child(format_icon_button(
                                    "fmt-align-center",
                                    "align-center",
                                    horizontal == Some("center"),
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.apply_cell_format(
                                            excel::CellFormat {
                                                horizontal: Some("center"),
                                                ..Default::default()
                                            },
                                            cx,
                                        );
                                    }),
                                ))
                                .child(format_icon_button(
                                    "fmt-align-right",
                                    "align-right",
                                    horizontal == Some("right"),
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.apply_cell_format(
                                            excel::CellFormat {
                                                horizontal: Some("right"),
                                                ..Default::default()
                                            },
                                            cx,
                                        );
                                    }),
                                )),
                        ),
                )
                .child(div().w(px(1.0)).h(px(58.0)).bg(theme::border()))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(format_small_button(
                            "fmt-wrap",
                            "wrap-text",
                            "ribbon.wrap",
                            style.wrap,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                let next = !this
                                    .active_cell_style()
                                    .map(|s| s.wrap)
                                    .unwrap_or(false);
                                this.apply_cell_format(
                                    excel::CellFormat {
                                        wrap: Some(next),
                                        ..Default::default()
                                    },
                                    cx,
                                );
                            }),
                        ))
                        .child(small_button(Some("merge-cells"), "ribbon.mergeCells", false)),
                ),
        ))
        // 数字
        .child(group(
            "ribbon.number",
            div()
                .flex()
                .flex_col()
                .h_full()
                .gap(px(2.0))
                .child(combo(t("ribbon.general"), 132.0).opacity(0.5))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .gap(px(2.0))
                        .child(icon_button("currency", false))
                        .child(icon_button("percent", false))
                        .child(text_icon_button(",", FontWeight::SEMIBOLD, false, false))
                        .child(text_icon_button(".00←", FontWeight::SEMIBOLD, false, false))
                        .child(text_icon_button(".00→", FontWeight::SEMIBOLD, false, false)),
                ),
        ))
        // 样式
        .child(group(
            "ribbon.styles",
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(compact_menu_button("sparkle", "ribbon.conditionalFormatting", false))
                .child(compact_menu_button("table", "ribbon.tableStyles", false))
                .child(compact_menu_button("layout-grid", "ribbon.cellStyles", false)),
        ))
        // 单元格
        .child(group(
            "ribbon.cells",
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(compact_menu_button("grid-plus", "ribbon.insert", false))
                .child(compact_menu_button("grid-x", "ribbon.delete", false))
                .child(compact_menu_button("sliders", "ribbon.format", false)),
        ))
        // 编辑
        .child(group_last(
            "ribbon.edit",
            div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap(px(2.0))
                        .child(ribbon_small(Some("sigma"), "ribbon.autoSum", false))
                        .child(ribbon_small(Some("fill-down"), "ribbon.fill", false))
                        .child(ribbon_small(Some("eraser"), "ribbon.clear", false)),
                )
                .child(action_large_button(
                    "ribbon-sort",
                    Some("sort-az"),
                    "ribbon.sortFilter",
                    false,
                    filter_on(app),
                    true,
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.open_sort_filter_menu(window, cx)
                    }),
                ))
                .child(action_large_button(
                    "ribbon-find",
                    Some("search"),
                    "ribbon.findSelect",
                    false,
                    false,
                    true,
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.open_find_select_menu(window, cx)
                    }),
                )),
        ))
}

pub(crate) fn current_font_labels(app: &Peekpad) -> (String, String) {
    let Some(excel) = app
        .active_doc()
        .and_then(|doc| doc.excel.as_ref())
    else {
        return (t("ribbon.defaultFont"), "11".to_owned());
    };
    let Some(metrics) = excel.metrics.as_ref() else {
        return (t("ribbon.defaultFont"), "11".to_owned());
    };
    let layout = &metrics.layout;
    let style = app.active_cell_style();
    let family = style
        .as_ref()
        .and_then(|s| s.family.clone())
        .or_else(|| layout.font_family.clone())
        .unwrap_or_else(|| t("ribbon.defaultFont"));
    let size_px = style
        .as_ref()
        .and_then(|s| s.size_px)
        .unwrap_or(layout.font_size_px)
        .max(1.0);
    (family, points_label(size_px))
}

// ── 其余选项卡：按 SheetLens 各 Ribbon*.tsx 的分组、图标与按钮文字排版 ──────
// （这些命令目前都还是禁用占位，先对齐外观。）

enum SimpleItem {
    Large(&'static str, &'static str),
    LargeCaret(&'static str, &'static str),
    Inline(&'static str, &'static str),
    Mini(&'static str, &'static str),
    Compact(&'static str, &'static str),
    Stack(&'static [SimpleItem]),
}

struct SimpleGroup {
    label: &'static str,
    items: &'static [SimpleItem],
}

struct SimpleTab {
    groups: &'static [SimpleGroup],
}

const INSERT_TAB: SimpleTab = SimpleTab {
    groups: &[
        SimpleGroup {
            label: "ribbon.table",
            items: &[
                SimpleItem::Large("table-2", "ribbon.pivotTable"),
                SimpleItem::Large("table-properties", "ribbon.pivotTableEdit"),
                SimpleItem::Large("table", "ribbon.table"),
            ],
        },
        SimpleGroup {
            label: "ribbon.illustrations",
            items: &[
                SimpleItem::Large("image", "ribbon.picture"),
                SimpleItem::Stack(&[
                    SimpleItem::Compact("shapes", "ribbon.shapes"),
                    SimpleItem::Compact("sparkle", "ribbon.icons"),
                    SimpleItem::Compact("scan", "ribbon.screenshot"),
                ]),
            ],
        },
        SimpleGroup {
            label: "ribbon.checkbox",
            items: &[SimpleItem::Large("square-check", "ribbon.checkbox")],
        },
        SimpleGroup {
            label: "ribbon.charts",
            items: &[
                SimpleItem::Large("chart-column", "ribbon.recommendedCharts"),
                SimpleItem::Large("chart-spline", "ribbon.pivotChart"),
            ],
        },
        SimpleGroup {
            label: "ribbon.sparklines",
            items: &[SimpleItem::Large("activity", "ribbon.sparklines")],
        },
        SimpleGroup {
            label: "ribbon.filterTools",
            items: &[
                SimpleItem::Large("sliders", "ribbon.slicer"),
                SimpleItem::Large("calendar-days", "ribbon.timeline"),
            ],
        },
        SimpleGroup {
            label: "ribbon.links",
            items: &[SimpleItem::Large("link", "ribbon.hyperlink")],
        },
        SimpleGroup {
            label: "notes.title",
            items: &[SimpleItem::Large("message-square-plus", "ribbon.newComment")],
        },
        SimpleGroup {
            label: "ribbon.textTools",
            items: &[
                SimpleItem::Large("type", "ribbon.textBox"),
                SimpleItem::Large("panel-top", "ribbon.headerFooter"),
                SimpleItem::Large("text-cursor-input", "ribbon.wordArt"),
            ],
        },
        SimpleGroup {
            label: "ribbon.symbols",
            items: &[
                SimpleItem::Large("square-function", "ribbon.tabFormulas"),
                SimpleItem::Large("omega", "ribbon.symbols"),
            ],
        },
    ],
};

const DRAW_TAB: SimpleTab = SimpleTab {
    groups: &[
        SimpleGroup {
            label: "ribbon.drawTools",
            items: &[
                SimpleItem::Large("pen", "ribbon.pen"),
                SimpleItem::Large("eraser", "ribbon.eraser"),
                SimpleItem::Large("lasso-select", "ribbon.lasso"),
            ],
        },
        SimpleGroup {
            label: "ribbon.selectGroup",
            items: &[SimpleItem::Inline("mouse-pointer-2", "ribbon.selectObjects")],
        },
        SimpleGroup {
            label: "ribbon.pens",
            items: &[
                SimpleItem::Large("highlighter", "ribbon.highlighter"),
                SimpleItem::Large("pen-tool", "ribbon.inkPen"),
            ],
        },
        SimpleGroup {
            label: "ribbon.convert",
            items: &[
                SimpleItem::Inline("shapes", "ribbon.inkToShape"),
                SimpleItem::Inline("square-function", "ribbon.inkToMath"),
            ],
        },
        SimpleGroup {
            label: "ribbon.inkActions",
            items: &[
                SimpleItem::Inline("trash", "ribbon.clearInk"),
                SimpleItem::Inline("x", "ribbon.exitDrawing"),
            ],
        },
    ],
};

const PAGE_LAYOUT_HEAD: SimpleTab = SimpleTab {
    groups: &[
        SimpleGroup {
            label: "ribbon.theme",
            items: &[
                SimpleItem::Large("palette", "ribbon.theme"),
                SimpleItem::Large("paintbrush", "ribbon.themeColors"),
                SimpleItem::Large("type", "ribbon.font"),
            ],
        },
        SimpleGroup {
            label: "ribbon.pageSetup",
            items: &[
                SimpleItem::Large("ruler", "ribbon.margins"),
                SimpleItem::Large("rectangle-horizontal", "ribbon.orientation"),
                SimpleItem::Large("file", "ribbon.paperSize"),
                SimpleItem::Large("printer", "ribbon.printArea"),
                SimpleItem::Large("between-horizontal-start", "ribbon.breaks"),
                SimpleItem::Large("list-ordered", "ribbon.printTitles"),
            ],
        },
    ],
};

const FORMULAS_TAB: SimpleTab = SimpleTab {
    groups: &[
        SimpleGroup {
            label: "ribbon.functionLibrary",
            items: &[
                SimpleItem::Large("sigma", "ribbon.autoSum"),
                SimpleItem::Large("square-function", "ribbon.insertFunction"),
                SimpleItem::Large("book-bookmark", "ribbon.recentFunctions"),
            ],
        },
        SimpleGroup {
            label: "ribbon.definedNames",
            items: &[
                SimpleItem::Large("bookmark", "ribbon.nameManager"),
                SimpleItem::Large("tag", "ribbon.defineName"),
                SimpleItem::Large("square-function", "ribbon.useInFormula"),
            ],
        },
        SimpleGroup {
            label: "ribbon.formulaAuditing",
            items: &[
                SimpleItem::Large("arrow-up", "ribbon.tracePrecedents"),
                SimpleItem::Large("arrow-down", "ribbon.traceDependents"),
                SimpleItem::Large("square-function", "ribbon.showFormulas"),
                SimpleItem::Large("circle-exclamation", "ribbon.errorChecking"),
            ],
        },
        SimpleGroup {
            label: "ribbon.calculation",
            items: &[
                SimpleItem::Large("calculator", "ribbon.calculationOptions"),
                SimpleItem::Large("refresh", "ribbon.calculateNow"),
            ],
        },
    ],
};

const DATA_TAB: SimpleTab = SimpleTab {
    groups: &[
        SimpleGroup {
            label: "ribbon.pivotTable",
            items: &[
                SimpleItem::Large("table-2", "ribbon.pivotTable"),
                SimpleItem::Large("refresh", "tree.refresh"),
            ],
        },
        SimpleGroup {
            label: "ribbon.getData",
            items: &[
                SimpleItem::Large("file-text", "ribbon.fromText"),
                SimpleItem::Large("merge", "ribbon.mergeWorkbooks"),
                SimpleItem::Large("refresh", "ribbon.refreshAll"),
                SimpleItem::Large("link", "ribbon.queriesConnections"),
            ],
        },
        SimpleGroup {
            label: "ribbon.sortFilter",
            items: &[
                SimpleItem::Large("arrow-down-up", "ribbon.sort"),
                SimpleItem::Large("funnel", "ribbon.filter"),
                SimpleItem::Large("eraser", "ribbon.clear"),
                SimpleItem::Large("rotate-cw", "ribbon.reapply"),
                SimpleItem::Large("sliders", "ribbon.advanced"),
            ],
        },
        SimpleGroup {
            label: "ribbon.dataTools",
            items: &[
                SimpleItem::Large("split", "ribbon.textToColumns"),
                SimpleItem::Large("zap", "ribbon.flashFill"),
                SimpleItem::Large("copy-x", "ribbon.removeDuplicates"),
                SimpleItem::Large("shield-check", "ribbon.dataValidation"),
                SimpleItem::Large("calculator", "ribbon.consolidate"),
                SimpleItem::Large("chart-line", "ribbon.whatIf"),
            ],
        },
        SimpleGroup {
            label: "ribbon.outline",
            items: &[
                SimpleItem::LargeCaret("grid-plus", "ribbon.group"),
                SimpleItem::Large("grid-x", "ribbon.ungroup"),
                SimpleItem::Large("sigma", "ribbon.subtotal"),
                SimpleItem::Stack(&[
                    SimpleItem::Mini("list-plus", "ribbon.showDetail"),
                    SimpleItem::Mini("list-minus", "ribbon.hideDetail"),
                ]),
            ],
        },
    ],
};

const REVIEW_TAB: SimpleTab = SimpleTab {
    groups: &[
        SimpleGroup {
            label: "ribbon.proofing",
            items: &[
                SimpleItem::Large("spell-check", "ribbon.spelling"),
                SimpleItem::Large("book-open", "ribbon.thesaurus"),
                SimpleItem::Large("file-spreadsheet", "ribbon.workbookStats"),
            ],
        },
        SimpleGroup {
            label: "notes.title",
            items: &[
                SimpleItem::Large("message-square-plus", "ribbon.newComment"),
                SimpleItem::Large("message-square", "ribbon.showComments"),
            ],
        },
        SimpleGroup {
            label: "ribbon.protect",
            items: &[
                SimpleItem::Large("lock", "ribbon.protectSheet"),
                SimpleItem::Large("shield", "ribbon.protectWorkbook"),
            ],
        },
        SimpleGroup {
            label: "toolbar.language",
            items: &[SimpleItem::Large("languages", "ribbon.translate")],
        },
    ],
};

fn large_caret_button(icon_name: &'static str, label: &'static str) -> Div {
    div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .child(large_button(Some(icon_name), label, false))
        .child(
            div()
                .absolute()
                .bottom(px(0.0))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .opacity(0.5)
                .child(icon("chevron-down", 12.0, theme::foreground())),
        )
}

fn simple_tab(tab: RibbonTab, app: &Peekpad, cx: &mut Context<Peekpad>) -> Div {
    if tab == RibbonTab::PageLayout {
        return page_layout_tab(app, cx);
    }
    let data = match tab {
        RibbonTab::Insert => &INSERT_TAB,
        RibbonTab::Draw => &DRAW_TAB,
        RibbonTab::Formulas => &FORMULAS_TAB,
        RibbonTab::Data => &DATA_TAB,
        RibbonTab::Review => &REVIEW_TAB,
        _ => &INSERT_TAB,
    };
    let mut row = div().flex().items_stretch().gap(px(2.0)).h_full();
    let filter_on = filter_on(app);
    for (index, group_data) in data.groups.iter().enumerate() {
        let mut content = div().flex().items_center().gap(px(2.0));
        for item in group_data.items {
            if tab == RibbonTab::Data {
                if let SimpleItem::Large(icon_name, label) = item {
                    if *label == "ribbon.filter" {
                        content = content.child(action_large_button(
                            "ribbon-filter",
                            Some(*icon_name),
                            if filter_on { "ribbon.clearFilter" } else { "ribbon.filter" },
                            false,
                            filter_on,
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_filter(cx)),
                        ));
                        continue;
                    }
                    if *label == "ribbon.ungroup" {
                        content = content.child(action_large_button(
                            "ribbon-ungroup",
                            Some(*icon_name),
                            "ribbon.ungroup",
                            false,
                            false,
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.apply_outline_command("ungroup", cx)
                            }),
                        ));
                        continue;
                    }
                }
                if let SimpleItem::LargeCaret(icon_name, label) = item {
                    if *label == "ribbon.group" {
                        content = content.child(action_large_button(
                            "ribbon-group",
                            Some(*icon_name),
                            "ribbon.group",
                            false,
                            false,
                            true,
                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.open_outline_menu(window, cx)
                            }),
                        ));
                        continue;
                    }
                }
            }
            content = content.child(match item {
                SimpleItem::Large(icon_name, label) => large_button(Some(icon_name), label, false),
                SimpleItem::LargeCaret(icon_name, label) => large_caret_button(icon_name, label),
                SimpleItem::Inline(icon_name, label) => small_button(Some(icon_name), label, false),
                SimpleItem::Mini(icon_name, label) => ribbon_small(Some(icon_name), label, false),
                SimpleItem::Compact(icon_name, label) => compact_menu_button(icon_name, label, false),
                SimpleItem::Stack(items) => {
                    let mut stack = div().flex().flex_col().justify_center().gap(px(2.0));
                    for inner in *items {
                        stack = stack.child(match inner {
                            SimpleItem::Compact(icon_name, label) => {
                                compact_menu_button(icon_name, label, false)
                            }
                            SimpleItem::Mini(icon_name, label) => {
                                ribbon_small(Some(icon_name), label, false)
                            }
                            SimpleItem::Inline(icon_name, label) => {
                                small_button(Some(icon_name), label, false)
                            }
                            _ => large_button(None, "", false),
                        });
                    }
                    stack
                }
            });
        }
        let mut cell = group(group_data.label, content);
        if index + 1 == data.groups.len() {
            cell = cell.border_r_0();
        }
        row = row.child(cell);
    }
    row
}

fn page_field(icon_name: &'static str, label: &'static str, value: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(icon(
            icon_name,
            16.0,
            theme::muted_foreground().alpha(0.7),
        ))
        .child(
            div()
                .w(px(48.0))
                .text_size(theme::ui_px(11.0))
                .line_height(theme::ui_px(11.0))
                .whitespace_nowrap()
                .text_color(theme::muted_foreground().alpha(0.8))
                .child(format!("{}:", t(label))),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(4.0))
                .h(px(24.0))
                .w(px(86.0))
                .px(px(6.0))
                .rounded(px(2.0))
                .border_1()
                .border_color(theme::input())
                .opacity(0.5)
                .text_size(theme::ui_px(11.0))
                .child(div().min_w_0().truncate().child(value))
                .child(
                    div()
                        .opacity(0.6)
                        .child(icon("chevron-down", 12.0, theme::foreground())),
                ),
        )
}

fn sheet_option_col(
    title: &'static str,
    view_id: &'static str,
    checked: bool,
    view_listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    print_id: &'static str,
) -> Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(4.0))
        .child(
            div()
                .text_size(theme::ui_px(10.0))
                .line_height(theme::ui_px(10.0))
                .text_color(theme::muted_foreground().alpha(0.8))
                .child(t(title)),
        )
        .child(toggle_button(view_id, "ribbon.checkView", checked, true, view_listener))
        .child(toggle_button(
            print_id,
            "ribbon.checkPrint",
            false,
            false,
            |_, _, _| {},
        ))
}

fn page_layout_tab(app: &Peekpad, cx: &mut Context<Peekpad>) -> Div {
    let (grid_lines, headings) = app
        .active_doc()
        .and_then(|doc| doc.excel.as_ref())
        .map(|state| match &state.metrics {
            Some(m) => (state.grid_lines(m), state.headings(m)),
            None => (false, false),
        })
        .unwrap_or((false, false));
    let (width_value, height_value, scale_value) = app
        .active_doc()
        .and_then(|doc| doc.excel.as_ref())
        .and_then(|state| state.metrics.as_ref())
        .map(|m| {
            let setup = &m.layout.page_setup;
            let width = if setup.fit_to_page && setup.fit_to_width > 0 {
                t_fmt("ribbon.pageCount_other", &[&setup.fit_to_width.to_string()])
            } else {
                t("ribbon.fontColorAuto")
            };
            let height = if setup.fit_to_page && setup.fit_to_height > 0 {
                t_fmt("ribbon.pageCount_other", &[&setup.fit_to_height.to_string()])
            } else {
                t("ribbon.fontColorAuto")
            };
            (width, height, format!("{}%", setup.scale))
        })
        .unwrap_or_else(|| (t("ribbon.fontColorAuto"), t("ribbon.fontColorAuto"), "100%".to_owned()));

    let mut row = div().flex().items_stretch().gap(px(2.0)).h_full();
    for group_data in PAGE_LAYOUT_HEAD.groups {
        let mut content = div().flex().items_center().gap(px(2.0));
        for item in group_data.items {
            if let SimpleItem::Large(icon_name, label) = item {
                content = content.child(large_button(Some(icon_name), label, false));
            }
        }
        row = row.child(group(group_data.label, content));
    }
    row.child(group(
        "ribbon.scaleToFit",
        div()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(2.0))
            .child(page_field("move-horizontal", "ribbon.width", width_value))
            .child(page_field("move-vertical", "ribbon.height", height_value))
            .child(page_field("scaling", "ribbon.scalePercent", scale_value)),
    ))
    .child(group_last(
        "ribbon.sheetOptions",
        div()
            .flex()
            .items_stretch()
            .gap(px(8.0))
            .child(sheet_option_col(
                "ribbon.gridlines",
                "pl-grid-view",
                grid_lines,
                cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_grid_lines(cx)),
                "pl-grid-print",
            ))
            .child(div().w(px(1.0)).bg(theme::border()))
            .child(sheet_option_col(
                "ribbon.headings",
                "pl-headings-view",
                headings,
                cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_headings(cx)),
                "pl-headings-print",
            )),
    ))
}

/// “视图”选项卡：网格线/标题开关、缩放、缩放至选定区域、冻结窗格都是真按钮。
fn view_tab(app: &Peekpad, cx: &mut Context<Peekpad>) -> Div {
    let (grid_lines, headings, frozen, split_on) = app
        .active_doc()
        .and_then(|doc| doc.excel.as_ref())
        .map(|state| match &state.metrics {
            Some(metrics) => (
                state.grid_lines(metrics),
                state.headings(metrics),
                state.is_frozen(metrics),
                state.split.is_some(),
            ),
            None => (false, false, false, false),
        })
        .unwrap_or((false, false, false, false));

    let view_mode = app.active_view_mode();
    div()
        .flex()
        .items_stretch()
        .gap(px(2.0))
        .h_full()
        .child(group(
            "ribbon.workbookViews",
            div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .child(action_large_button(
                    "ribbon-view-normal",
                    Some("view-normal"),
                    "ribbon.normalView",
                    false,
                    view_mode == excel::ViewMode::Normal,
                    false,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.set_view_mode(excel::ViewMode::Normal, cx)
                    }),
                ))
                .child(action_large_button(
                    "ribbon-view-pagebreak",
                    Some("view-pagebreak"),
                    "ribbon.pageBreakView",
                    false,
                    view_mode == excel::ViewMode::PageBreak,
                    false,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.set_view_mode(excel::ViewMode::PageBreak, cx)
                    }),
                ))
                .child(large_button(Some("view-layout"), "ribbon.pageLayoutView", false)),
        ))
        .child(group(
            "ribbon.show",
            div()
                .flex()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(toggle_button(
                            "toggle-ruler",
                            "ribbon.ruler",
                            false,
                            false,
                            cx.listener(|_, _: &ClickEvent, _, _| {}),
                        ))
                        .child(toggle_button(
                            "toggle-grid-lines",
                            "ribbon.gridlines",
                            grid_lines,
                            true,
                            cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_grid_lines(cx)),
                        ))
                        .child(toggle_button(
                            "toggle-formula-bar",
                            "ribbon.formulaBar",
                            true,
                            false,
                            cx.listener(|_, _: &ClickEvent, _, _| {}),
                        ))
                        .child(toggle_button(
                            "toggle-sheet-tabs",
                            "ribbon.sheetTabs",
                            app.show_sheet_tabs,
                            true,
                            cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_sheet_tabs(cx)),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(toggle_button(
                            "toggle-headings",
                            "ribbon.headings",
                            headings,
                            true,
                            cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_headings(cx)),
                        ))
                        .child(toggle_button(
                            "toggle-focus-cell",
                            "ribbon.focusCellShort",
                            app.focus_cell,
                            true,
                            cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_focus_cell(cx)),
                        ))
                        .child(toggle_button(
                            "toggle-sidebar",
                            "ribbon.sidebar",
                            app.show_sheet_list,
                            true,
                            cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_sheet_list(cx)),
                        )),
                ),
        ))
        .child(group(
            "ribbon.zoomGroup",
            div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .child(action_large_button(
                    "ribbon-zoom-menu",
                    Some("zoom-in"),
                    "ribbon.zoomGroup",
                    false,
                    false,
                    true,
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.open_zoom_menu(window, cx)
                    }),
                ))
                .child(action_large_button(
                    "ribbon-zoom-100",
                    Some("fit-100"),
                    "ribbon.zoom100",
                    false,
                    false,
                    false,
                    cx.listener(|this, _: &ClickEvent, _, cx| this.zoom_reset(cx)),
                ))
                .child(action_large_button(
                    "ribbon-zoom-selection",
                    Some("zoom-selection"),
                    "ribbon.zoomToSelection",
                    false,
                    false,
                    false,
                    cx.listener(|this, _: &ClickEvent, _, cx| this.zoom_to_selection(cx)),
                )),
        ))
        .child(group_last(
            "ribbon.window",
            div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .child(action_large_button(
                    "ribbon-freeze",
                    Some("freeze"),
                    "ribbon.freezePanes",
                    false,
                    frozen,
                    false,
                    cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_freeze(cx)),
                ))
                .child(action_large_button(
                    "ribbon-split",
                    Some("split-panes"),
                    "ribbon.splitPanes",
                    false,
                    split_on,
                    false,
                    cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_split(cx)),
                ))
                .child(large_button(Some("plus"), "ribbon.newWindow", false))
                .child(large_button(Some("layout-grid"), "ribbon.arrangeAll", false))
                .child(large_button(Some("columns-3"), "ribbon.viewSideBySide", false)),
        ))
}

fn action_large_button(
    id: &'static str,
    icon_name: Option<&'static str>,
    label: &'static str,
    disabled: bool,
    pressed: bool,
    caret: bool,
    listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let mut button = div()
        .id(id)
        .relative()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .min_h(px(58.0))
        .min_w(px(56.0))
        .px(px(8.0))
        .rounded(px(3.0));
    if let Some(name) = icon_name {
        button = button.child(div().flex().items_center().justify_center().h(px(26.0)).child(icon(
            name,
            26.0,
            enabled_color(!disabled),
        )));
    }
    button = button.child(button_label(label));
    if caret {
        button = button.child(
            div()
                .absolute()
                .bottom(px(0.0))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .opacity(0.6)
                .child(icon("chevron-down", 12.0, enabled_color(!disabled))),
        );
    }
    button = if disabled {
        button.text_color(theme::foreground()).opacity(0.5)
    } else if pressed {
        button
            .bg(theme::accent())
            .text_color(theme::foreground())
            .hover(|style| style.bg(theme::accent()))
            .on_click(listener)
    } else {
        button
            .text_color(theme::foreground())
            .hover(|style| style.bg(theme::accent()))
            .on_click(listener)
    };
    button.into_any_element()
}

/// RibbonCheck：12px 方框 + 11px 灰字；`enabled=false` 时只显示（不可点）。
fn toggle_button(
    id: &'static str,
    label: &'static str,
    checked: bool,
    enabled: bool,
    listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let mut mark = div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(12.0))
        .rounded(px(2.0))
        .border_1();
    mark = if checked {
        let color = theme::foreground().alpha(0.6);
        mark.border_color(color)
            .bg(color)
            .child(icon("check", 8.0, theme::background()))
    } else {
        mark.border_color(theme::input())
    };
    let mut item = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.0))
        .whitespace_nowrap()
        .text_size(theme::ui_px(11.0))
        .text_color(theme::muted_foreground().alpha(0.7))
        .child(mark);
    if !icons_only_now() {
        item = item.child(t(label));
    }
    if enabled {
        item = item
            .hover(|style| style.text_color(theme::foreground()))
            .on_click(listener);
    }
    item.into_any_element()
}

impl Peekpad {
    /// 同步功能区字号框显示（未聚焦时跟随活动单元格字号）。
    pub(crate) fn sync_ribbon_size_input(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .active_doc()
            .and_then(|doc| doc.excel.as_ref())
            .is_none()
        {
            return;
        }
        if self.ribbon_size_input.read(cx).focus_handle.is_focused(window) {
            return;
        }
        let label = points_label(active_font_px(self));
        if self.ribbon_size_input.read(cx).text() != label {
            self.ribbon_size_input
                .update(cx, |field, cx| field.set_value(label, cx));
        }
    }

    pub(crate) fn commit_ribbon_size_text(&mut self, cx: &mut Context<Self>) {
        let text = self.ribbon_size_input.read(cx).text();
        let points = text
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && *value > 0.0);
        if let Some(points) = points {
            let size_px = points * 4.0 / 3.0;
            if (active_font_px(self) - size_px).abs() > 0.01 {
                self.apply_cell_format(
                    excel::CellFormat {
                        size_px: Some(size_px),
                        ..Default::default()
                    },
                    cx,
                );
            }
        }
        let label = points_label(active_font_px(self));
        self.ribbon_size_input
            .update(cx, |field, cx| field.set_value(label, cx));
    }

    pub(crate) fn render_ribbon_font_menu(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (anchor_x, anchor_y) = self.ribbon_font_menu?;
        let vp = window.viewport_size();
        let (vp_w, vp_h) = (vp.width.as_f32(), vp.height.as_f32());
        let width = 208.0f32;
        let left = anchor_x.clamp(8.0, (vp_w - width - 8.0).max(8.0));
        let top = anchor_y.clamp(8.0, (vp_h - 340.0).max(8.0));
        let (current_family, _) = current_font_labels(self);
        let current_family = if current_family == t("ribbon.defaultFont") {
            String::new()
        } else {
            current_family
        };
        let mut panel = div()
            .id("ribbon-font-menu")
            .occlude()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(width))
            .max_h(px(320.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .rounded(px(theme::RADIUS_LG))
            .border_1()
            .border_color(theme::foreground().alpha(0.10))
            .bg(theme::popover())
            .p(px(4.0))
            .text_color(theme::popover_foreground())
            .shadow_md()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
            );
        for (ix, name) in self.font_families.iter().enumerate() {
            let name_owned = name.clone();
            let selected = !current_family.is_empty() && current_family.eq_ignore_ascii_case(name);
            let mut font = theme::font(FontWeight::NORMAL);
            font.family = excel::mapped_family(Some(name));
            let mut row = div()
                .id(("ribbon-font-option", ix))
                .relative()
                .flex()
                .items_center()
                .h(px(24.0))
                .flex_shrink_0()
                .pl(px(6.0))
                .pr(px(28.0))
                .rounded(px(theme::RADIUS_MD))
                .text_size(theme::ui_px(12.0))
                .line_height(theme::ui_px(16.0))
                .text_color(theme::foreground())
                .font(font)
                .hover(|style| style.bg(theme::accent()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.ribbon_font_menu = None;
                        this.pick_font_family(name_owned.clone(), cx);
                        cx.notify();
                    }),
                )
                .child(div().min_w_0().flex_1().truncate().child(name.clone()));
            if selected {
                row = row.child(
                    div()
                        .absolute()
                        .right(px(8.0))
                        .top(px(4.0))
                        .child(icon("check", 16.0, theme::foreground())),
                );
            }
            panel = panel.child(row);
        }
        Some(panel.into_any_element())
    }
}
