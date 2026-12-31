//! 单元格右键的迷你工具栏与字体下拉（对应 SheetLens `MiniToolbar` / `FontFamilySelect`）。

use gpui::{
    AnyElement, App, Context, FontWeight, MouseButton, MouseDownEvent, Window, div, prelude::*,
    px,
};

use crate::app::Peekpad;
use crate::theme;
use crate::ui::menus::palette::PaletteKind;
use crate::ui::menus::grid::menu_layout;
use crate::ui::icons::icon;
use crate::ui::panels::ribbon::{active_font_px, current_font_labels, points_label};
use crate::views::excel::{self, CellFormat};

/// 机器无法枚举字体时的候选列表（与 SheetLens `FONT_FAMILIES` 一致）。
pub const FONT_FAMILIES: [&str; 11] = [
    "Calibri",
    "Arial",
    "Times New Roman",
    "游ゴシック",
    "Yu Gothic",
    "ＭＳ Ｐゴシック",
    "ＭＳ ゴシック",
    "Meiryo",
    "等线",
    "宋体",
    "微软雅黑",
];

const FONT_BTN_W: f32 = 72.0;
const SIZE_BOX_W: f32 = 44.0;
const TOGGLE_W: f32 = 28.0;
const ROW_GAP: f32 = 2.0;
pub const MINI_TOOLBAR_W: f32 = 278.0;
pub const MINI_TOOLBAR_H: f32 = 70.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct MiniToolbarState {
    /// 触发菜单的右键位置（菜单关闭后用它定位工具栏）。
    pub x: f32,
    pub y: f32,
    /// 首次渲染时按右键菜单定下的位置；菜单关闭后保持不变（同 SheetLens 只在 at 变化时重算）。
    pub rect: Option<(f32, f32)>,
    /// 定位时的窗口尺寸；窗口缩放后关闭工具栏（SheetLens 监听 resize 关闭）。
    pub viewport: Option<(f32, f32)>,
}

impl Peekpad {
    /// 迷你工具栏在窗口中的矩形 (left, top, width, height)。
    /// Excel 把它放在右键菜单上方（随菜单左右对齐），上方放不下时放到菜单下方。
    pub fn mini_toolbar_bounds(&self, viewport: (f32, f32)) -> Option<(f32, f32, f32, f32)> {
        let state = self.mini_toolbar?;
        if let Some((left, top)) = state.rect {
            return Some((left, top, MINI_TOOLBAR_W, MINI_TOOLBAR_H));
        }
        let (vp_w, vp_h) = viewport;
        let margin = 8.0f32;
        let menu_rect = self
            .context_menu
            .as_ref()
            .map(|menu| menu_layout(menu, viewport));
        let sheet_top = self
            .active_doc()
            .and_then(|doc| doc.excel.as_ref())
            .map(|state| state.origin.get().1)
            .unwrap_or(margin);
        let align_right = menu_rect
            .map(|(left, _, width, _)| left + width / 2.0 < state.x)
            .unwrap_or(state.x > vp_w / 2.0);
        let edge = menu_rect
            .map(|(left, _, width, _)| {
                if align_right {
                    left + width
                } else {
                    left
                }
            })
            .unwrap_or(state.x);
        let max_left = (vp_w - MINI_TOOLBAR_W - margin).max(margin);
        let left = if align_right {
            (edge - MINI_TOOLBAR_W).clamp(margin, max_left)
        } else {
            edge.clamp(margin, max_left)
        };
        let mut top = menu_rect.map(|(_, top, _, _)| top).unwrap_or(state.y)
            - MINI_TOOLBAR_H
            - 4.0;
        if top < sheet_top + 4.0 {
            top = menu_rect
                .map(|(_, top, _, height)| top + height)
                .unwrap_or(state.y)
                + 4.0;
        }
        top = top.clamp(margin, (vp_h - MINI_TOOLBAR_H - margin).max(margin));
        Some((left, top, MINI_TOOLBAR_W, MINI_TOOLBAR_H))
    }

    /// 点击迷你工具栏里的命令前：先提交正在输入的字号，并关掉菜单 / 批注 / 调色板。
    pub(crate) fn begin_mini_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_size_box_if_focused(window, cx);
        self.context_menu = None;
        self.note_preview = None;
        self.font_menu_open = false;
        self.palette = None;
    }

    pub(crate) fn commit_size_box_if_focused(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mini_size_input.read(cx).focus_handle.is_focused(window) {
            self.commit_size_text(cx);
            window.focus(&self.focus_handle, cx);
        }
    }

    pub(crate) fn commit_size_text(&mut self, cx: &mut Context<Self>) {
        let text = self.mini_size_input.read(cx).text();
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
                    CellFormat {
                        size_px: Some(size_px),
                        ..Default::default()
                    },
                    cx,
                );
            }
        }
    }

    fn sync_size_input(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.mini_size_input.read(cx).focus_handle.is_focused(window) {
            return;
        }
        let label = points_label(active_font_px(self));
        if self.mini_size_input.read(cx).text() != label {
            self.mini_size_input
                .update(cx, |field, cx| field.set_value(label, cx));
        }
    }

    pub(crate) fn open_font_menu(&mut self, cx: &mut Context<Self>) {
        self.font_menu_open = true;
        cx.notify();
    }

    pub(crate) fn close_font_menu(&mut self, cx: &mut Context<Self>) {
        if self.font_menu_open {
            self.font_menu_open = false;
            cx.notify();
        }
    }

    pub(crate) fn pick_font_family(&mut self, family: String, cx: &mut Context<Self>) {
        self.font_menu_open = false;
        self.apply_cell_format(
            CellFormat {
                family: Some(family),
                ..Default::default()
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn render_mini_toolbar(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let vp = window.viewport_size();
        let (vp_w, vp_h) = (vp.width.as_f32(), vp.height.as_f32());
        if let Some(state) = self.mini_toolbar {
            if let Some(old) = state.viewport {
                if old != (vp_w, vp_h) {
                    self.mini_toolbar = None;
                    self.font_menu_open = false;
                    cx.notify();
                    return None;
                }
            }
            if state.rect.is_none() {
                if let Some((left, top, _, _)) = self.mini_toolbar_bounds((vp_w, vp_h)) {
                    if let Some(current) = self.mini_toolbar.as_mut() {
                        if current.x == state.x && current.y == state.y {
                            current.rect = Some((left, top));
                            current.viewport = Some((vp_w, vp_h));
                        }
                    }
                }
            }
        }
        let (left, top, _, _) = self.mini_toolbar_bounds((vp_w, vp_h))?;
        self.sync_size_input(window, cx);
        let style = self.active_cell_style().unwrap_or_default();
        let horizontal = style.horizontal;
        let vertical = style.vertical.unwrap_or("bottom");
        let (family_label, _) = current_font_labels(self);
        let family_label = if family_label.is_empty() {
            crate::i18n::t("ribbon.defaultFont")
        } else {
            family_label
        };

        let family_button = div()
            .id("mini-font-family")
            .flex()
            .items_center()
            .justify_between()
            .gap(px(4.0))
            .w(px(FONT_BTN_W))
            .h(px(28.0))
            .flex_shrink_0()
            .px(px(6.0))
            .rounded(px(3.0))
            .border_1()
            .border_color(theme::input())
            .bg(theme::background())
            .text_size(theme::ui_px(12.0))
            .line_height(theme::ui_px(16.0))
            .font_weight(FontWeight::NORMAL)
            .text_color(theme::foreground())
            .hover(|style| style.bg(theme::muted()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.begin_mini_action(window, cx);
                    this.open_font_menu(cx);
                }),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .child(family_label),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .opacity(0.6)
                    .child(icon("chevron-down", 12.0, theme::foreground())),
            );

        let size_box = div()
            .w(px(SIZE_BOX_W))
            .h(px(28.0))
            .flex_shrink_0()
            .child(self.mini_size_input.clone());

        let row1 = div()
            .flex()
            .items_center()
            .gap(px(ROW_GAP))
            .h(px(28.0))
            .child(family_button)
            .child(size_box)
            .child(icon_toggle(
                "mini-align-left",
                "align-left",
                horizontal == Some("left"),
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.begin_mini_action(window, cx);
                    this.apply_cell_format(
                        CellFormat {
                            horizontal: Some("left"),
                            ..Default::default()
                        },
                        cx,
                    );
                    cx.notify();
                }),
            ))
            .child(icon_toggle(
                "mini-align-center",
                "align-center",
                horizontal == Some("center"),
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.begin_mini_action(window, cx);
                    this.apply_cell_format(
                        CellFormat {
                            horizontal: Some("center"),
                            ..Default::default()
                        },
                        cx,
                    );
                    cx.notify();
                }),
            ))
            .child(icon_toggle(
                "mini-align-right",
                "align-right",
                horizontal == Some("right"),
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.begin_mini_action(window, cx);
                    this.apply_cell_format(
                        CellFormat {
                            horizontal: Some("right"),
                            ..Default::default()
                        },
                        cx,
                    );
                    cx.notify();
                }),
            ))
            .child(icon_toggle(
                "mini-align-middle",
                "align-middle",
                vertical == "middle",
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.begin_mini_action(window, cx);
                    let next = if this
                        .active_cell_style()
                        .and_then(|s| s.vertical)
                        == Some("middle")
                    {
                        "bottom"
                    } else {
                        "middle"
                    };
                    this.apply_cell_format(
                        CellFormat {
                            vertical: Some(next),
                            ..Default::default()
                        },
                        cx,
                    );
                    cx.notify();
                }),
            ))
            .child(icon_toggle(
                "mini-wrap",
                "wrap-text",
                style.wrap,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.begin_mini_action(window, cx);
                    let next = !this
                        .active_cell_style()
                        .map(|s| s.wrap)
                        .unwrap_or(false);
                    this.apply_cell_format(
                        CellFormat {
                            wrap: Some(next),
                            ..Default::default()
                        },
                        cx,
                    );
                    cx.notify();
                }),
            ));

        let fill_bar = theme::parse_hex(&self.mark_color).unwrap_or(gpui::rgb(0xffe699));
        let font_bar = theme::parse_hex(&self.font_color).unwrap_or(gpui::rgb(0xc00000));

        let fill_split = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .child(
                div()
                    .id("mini-fill")
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .w(px(28.0))
                    .h(px(28.0))
                    .gap(px(1.0))
                    .rounded_l(px(theme::RADIUS_MD))
                    .hover(|style| style.bg(theme::accent()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.begin_mini_action(window, cx);
                            let color = this.mark_color.clone();
                            this.apply_mark_fill(Some(color), cx);
                            cx.notify();
                        }),
                    )
                    .child(icon("fill", 16.0, theme::foreground()))
                    .child(
                        div()
                            .w(px(16.0))
                            .h(px(3.0))
                            .rounded(px(1.0))
                            .border_1()
                            .border_color(theme::foreground().alpha(0.2))
                            .bg(fill_bar),
                    ),
            )
            .child(
                div()
                    .id("mini-fill-more")
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(16.0))
                    .h(px(28.0))
                    .rounded_r(px(theme::RADIUS_MD))
                    .hover(|style| style.bg(theme::accent()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.begin_mini_action(window, cx);
                            this.open_color_palette(PaletteKind::Fill, ev.position, cx);
                            cx.notify();
                        }),
                    )
                    .child(icon("chevron-down", 12.0, theme::foreground())),
            );

        let font_split = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .child(
                div()
                    .id("mini-font-color")
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .w(px(28.0))
                    .h(px(28.0))
                    .gap(px(1.0))
                    .rounded_l(px(theme::RADIUS_MD))
                    .hover(|style| style.bg(theme::accent()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.begin_mini_action(window, cx);
                            let color = this.font_color.clone();
                            this.apply_font_color(Some(color), cx);
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .text_size(theme::ui_px(12.0))
                            .line_height(theme::ui_px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::foreground())
                            .child("A"),
                    )
                    .child(
                        div()
                            .w(px(16.0))
                            .h(px(3.0))
                            .rounded(px(1.0))
                            .border_1()
                            .border_color(theme::foreground().alpha(0.2))
                            .bg(font_bar),
                    ),
            )
            .child(
                div()
                    .id("mini-font-color-more")
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(16.0))
                    .h(px(28.0))
                    .rounded_r(px(theme::RADIUS_MD))
                    .hover(|style| style.bg(theme::accent()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.begin_mini_action(window, cx);
                            this.open_color_palette(PaletteKind::Font, ev.position, cx);
                            cx.notify();
                        }),
                    )
                    .child(icon("chevron-down", 12.0, theme::foreground())),
            );

        let row2 = div()
            .flex()
            .items_center()
            .gap(px(ROW_GAP))
            .h(px(28.0))
            .child(glyph_toggle(
                "mini-bold",
                "B",
                FontWeight::BOLD,
                false,
                style.bold,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.begin_mini_action(window, cx);
                    let next = !this
                        .active_cell_style()
                        .map(|s| s.bold)
                        .unwrap_or(false);
                    this.apply_cell_format(
                        CellFormat {
                            bold: Some(next),
                            ..Default::default()
                        },
                        cx,
                    );
                    cx.notify();
                }),
            ))
            .child(icon_toggle(
                "mini-italic",
                "italic",
                style.italic,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.begin_mini_action(window, cx);
                    let next = !this
                        .active_cell_style()
                        .map(|s| s.italic)
                        .unwrap_or(false);
                    this.apply_cell_format(
                        CellFormat {
                            italic: Some(next),
                            ..Default::default()
                        },
                        cx,
                    );
                    cx.notify();
                }),
            ))
            .child(icon_toggle(
                "mini-underline",
                "underline",
                style.underline.is_some(),
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.begin_mini_action(window, cx);
                    let on = this
                        .active_cell_style()
                        .map(|s| s.underline.is_some())
                        .unwrap_or(false);
                    this.apply_cell_format(
                        CellFormat {
                            underline: Some(if on { None } else { Some("single") }),
                            ..Default::default()
                        },
                        cx,
                    );
                    cx.notify();
                }),
            ))
            .child(fill_split)
            .child(font_split);

        let panel = div()
            .id("mini-toolbar")
            .occlude()
            .absolute()
            .left(px(left))
            .top(px(top))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .rounded(px(theme::RADIUS_MD))
            .border_1()
            .border_color(theme::border())
            .bg(theme::popover())
            .p(px(4.0))
            .text_color(theme::popover_foreground())
            .shadow_lg()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.context_menu = None;
                    this.note_preview = None;
                    this.font_menu_open = false;
                    this.palette = None;
                    cx.notify();
                }),
            )
            .child(row1)
            .child(row2);
        Some(panel.into_any_element())
    }

    pub(crate) fn render_font_menu(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.font_menu_open {
            return None;
        }
        let vp = window.viewport_size();
        let (vp_w, vp_h) = (vp.width.as_f32(), vp.height.as_f32());
        let (tb_left, tb_top, _, _) = self.mini_toolbar_bounds((vp_w, vp_h))?;
        let width = 176.0f32;
        let content_h = (self.font_families.len() as f32 * 24.0 + 8.0).min(272.0);
        let left = (tb_left + 5.0).clamp(8.0, (vp_w - width - 8.0).max(8.0));
        let mut top = tb_top + 5.0 + 28.0 + 4.0;
        if top + content_h > vp_h - 8.0 {
            top = (tb_top - content_h - 4.0).max(8.0);
        }
        let (current_family, _) = current_font_labels(self);
        let current_family = if current_family == crate::i18n::t("ribbon.defaultFont") {
            String::new()
        } else {
            current_family
        };
        let mut panel = div()
            .id("font-menu")
            .occlude()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(width))
            .h(px(272.0))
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
            let name = name.as_str();
            let name_owned = name.to_owned();
            let selected = !current_family.is_empty() && current_family.eq_ignore_ascii_case(name);
            let mut font = theme::font(FontWeight::NORMAL);
            font.family = excel::mapped_family(Some(name));
            let mut row = div()
                .id(("font-option", ix))
                .relative()
                .flex()
                .items_center()
                .gap(px(6.0))
                .h(px(24.0))
                .flex_shrink_0()
                .pl(px(6.0))
                .pr(px(32.0))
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
                        this.pick_font_family(name_owned.clone(), cx);
                    }),
                )
                .child(div().min_w_0().flex_1().truncate().child(name.to_owned()));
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

fn toggle_shell(
    id: &'static str,
    pressed: bool,
    listener: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let button = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(TOGGLE_W))
        .h(px(28.0))
        .flex_shrink_0()
        .rounded(px(theme::RADIUS_MD))
        .on_mouse_down(MouseButton::Left, listener);
    if pressed {
        button.bg(theme::secondary())
    } else {
        button.hover(|style| style.bg(theme::accent()))
    }
}

fn icon_toggle(
    id: &'static str,
    icon_name: &'static str,
    pressed: bool,
    listener: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    toggle_shell(id, pressed, listener)
        .child(icon(icon_name, 14.0, theme::foreground()))
        .into_any_element()
}

fn glyph_toggle(
    id: &'static str,
    glyph: &'static str,
    weight: FontWeight,
    italic: bool,
    pressed: bool,
    listener: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let mut label = div()
        .text_size(theme::ui_px(12.8))
        .line_height(theme::ui_px(16.0))
        .font_weight(weight)
        .text_color(theme::foreground())
        .whitespace_nowrap()
        .child(glyph);
    if italic {
        label = label.italic();
    }
    toggle_shell(id, pressed, listener)
        .child(label)
        .into_any_element()
}
