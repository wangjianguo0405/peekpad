use gpui::{
    AnyElement, Context, FontWeight, MouseButton, MouseDownEvent, Window, div, prelude::*, px,
    rgb,
};

use crate::app::Peekpad;
use crate::i18n::t;
use crate::theme;
use crate::ui::icons::icon;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PaletteKind {
    Fill,
    Font,
}

#[derive(Clone, Copy)]
pub struct PalettePopup {
    pub kind: PaletteKind,
    /// 打开调色板时点击位置的窗口坐标（像素）
    pub x: f32,
    pub y: f32,
}

/// 调色板取色后应用到哪：填充/字体色（ribbon、迷你工具栏）或工作表标签颜色（菜单子项）。
#[derive(Clone)]
pub(crate) enum PalettePick {
    Fill,
    Font,
    TabColor(String),
}

impl PalettePick {
    fn apply(&self, this: &mut Peekpad, color: Option<String>, cx: &mut Context<Peekpad>) {
        match self {
            PalettePick::Fill => this.apply_mark_fill(color, cx),
            PalettePick::Font => this.apply_font_color(color, cx),
            PalettePick::TabColor(sheet) => {
                this.apply_tab_color(sheet, color, cx);
                this.popup_menu = None;
                cx.notify();
            }
        }
    }
}

const STANDARD_PALETTE: [&str; 10] = [
    "#C00000", "#FF0000", "#FFC000", "#FFFF00", "#92D050", "#00B050", "#00B0F0", "#0070C0",
    "#002060", "#7030A0",
];
const CLASSIC_THEME_COLORS: [&str; 10] = [
    "#FFFFFF", "#000000", "#EEECE1", "#1F497D", "#4F81BD", "#C0504D", "#9BBB59", "#8064A2",
    "#4BACC6", "#F79646",
];
/// 每列主题色向白/黑走的 5 级阶梯：正数为向白，负数为向黑（与 SheetLens palette.ts 一致）。
const PALETTE_STEPS: [[f32; 5]; 10] = [
    [-0.05, -0.15, -0.25, -0.35, -0.50],
    [0.50, 0.35, 0.25, 0.15, 0.05],
    [-0.10, -0.25, -0.50, -0.75, -0.90],
    [0.80, 0.60, 0.40, -0.25, -0.50],
    [0.80, 0.60, 0.40, -0.25, -0.50],
    [0.80, 0.60, 0.40, -0.25, -0.50],
    [0.80, 0.60, 0.40, -0.25, -0.50],
    [0.80, 0.60, 0.40, -0.25, -0.50],
    [0.80, 0.60, 0.40, -0.25, -0.50],
    [0.80, 0.60, 0.40, -0.25, -0.50],
];

fn shade_hex(hex: &str, step: f32, dark: bool) -> String {
    let raw = hex.trim_start_matches('#');
    if raw.len() < 6 {
        return hex.to_owned();
    }
    let parse = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&raw[range], 16).unwrap_or(0) as f32 / 255.0
    };
    let (r, g, b) = (parse(0..2), parse(2..4), parse(4..6));
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    let mut h = 0.0f32;
    let mut s = 0.0f32;
    if d != 0.0 {
        s = if l > 0.5 {
            d / (2.0 - max - min)
        } else {
            d / (max + min)
        };
        h = if max == r {
            (g - b) / d + if g < b { 6.0 } else { 0.0 }
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        h *= 60.0;
    }
    let l = if dark {
        l * (1.0 - step)
    } else {
        l + (1.0 - l) * step
    };
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (rr, gg, bb) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let byte = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).floor() as u8;
    format!("#{:02X}{:02X}{:02X}", byte(rr), byte(gg), byte(bb))
}

fn theme_palette(book_colors: &[String]) -> Vec<Vec<String>> {
    let base: Vec<String> = if book_colors.len() == 10
        && book_colors.iter().all(|c| theme::parse_hex(c).is_some())
    {
        book_colors.to_vec()
    } else {
        CLASSIC_THEME_COLORS.iter().map(|c| (*c).to_owned()).collect()
    };
    let mut rows = vec![base.clone()];
    for level in 0..5 {
        let row = base
            .iter()
            .enumerate()
            .map(|(col, color)| {
                let step = PALETTE_STEPS[col][level];
                if step >= 0.0 {
                    shade_hex(color, step, false)
                } else {
                    shade_hex(color, -step, true)
                }
            })
            .collect();
        rows.push(row);
    }
    rows
}

impl Peekpad {
    fn palette_swatch(
        &self,
        id: String,
        hex: &str,
        current: bool,
        pick: PalettePick,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let color = hex.to_owned();
        div()
            .id(id)
            .size(px(22.0))
            .bg(theme::parse_hex(hex).unwrap_or_else(theme::muted))
            .border_1()
            .border_color(if current {
                rgb(0xed7d31)
            } else {
                theme::foreground().alpha(0.15)
            })
            .hover(|style| style.border_color(rgb(0xed7d31)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    pick.apply(this, Some(color.clone()), cx);
                }),
            )
            .into_any_element()
    }

    /// 调色板内容（主题色阶梯 / 标准色 / 最近使用 / 清除项）：弹出式调色板和
    /// 工作表标签颜色子菜单共用同一份（对应 SheetLens ColorPalette）。
    pub(crate) fn palette_content(
        &self,
        current: Option<&str>,
        clear_label: &'static str,
        pick: PalettePick,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = theme_palette(&self.active_theme_colors());
        let is_current = |hex: &str| current.is_some_and(|one| one.eq_ignore_ascii_case(hex));
        let mut panel = div().flex().flex_col();
        let label = |text: &'static str| {
            div()
                .px(px(6.0))
                .py(px(4.0))
                .flex_shrink_0()
                .text_size(theme::ui_px(10.0))
                .line_height(theme::ui_px(14.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::muted_foreground())
                .child(t(text))
        };
        panel = panel.child(label("palette.theme"));
        for (row_ix, row) in theme.iter().enumerate() {
            let mut row_el = div()
                .flex()
                .items_center()
                .flex_shrink_0()
                .gap(px(6.0))
                .px(px(6.0));
            if row_ix == 0 {
                row_el = row_el.mb(px(8.0));
            }
            for (col_ix, hex) in row.iter().enumerate() {
                row_el = row_el.child(self.palette_swatch(
                    format!("pal-theme-{row_ix}-{col_ix}"),
                    hex,
                    is_current(hex),
                    pick.clone(),
                    cx,
                ));
            }
            panel = panel.child(row_el);
        }
        panel = panel.child(label("palette.standard"));
        let mut standard = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(6.0))
            .px(px(6.0));
        for (ix, hex) in STANDARD_PALETTE.iter().enumerate() {
            standard = standard.child(self.palette_swatch(
                format!("pal-std-{ix}"),
                hex,
                is_current(hex),
                pick.clone(),
                cx,
            ));
        }
        panel = panel.child(standard);
        panel = panel.child(label("palette.recent"));
        let mut recent = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(6.0))
            .px(px(6.0));
        for ix in 0..10usize {
            if let Some(hex) = self.recent_colors.get(ix) {
                recent = recent.child(self.palette_swatch(
                    format!("pal-recent-{ix}"),
                    hex,
                    is_current(hex),
                    pick.clone(),
                    cx,
                ));
            } else {
                recent = recent.child(
                    div()
                        .size(px(22.0))
                        .border_1()
                        .border_color(theme::foreground().alpha(0.15)),
                );
            }
        }
        panel = panel.child(recent);
        panel = panel.child(
            div()
                .h(px(1.0))
                .w(px(294.0))
                .mx(px(-4.0))
                .my(px(4.0))
                .flex_shrink_0()
                .bg(theme::border()),
        );
        panel = panel.child(
            div()
                .id("palette-clear")
                .flex()
                .items_center()
                .gap(px(6.0))
                .h(px(24.0))
                .flex_shrink_0()
                .px(px(6.0))
                .rounded(px(theme::RADIUS_MD))
                .text_size(theme::ui_px(12.0))
                .line_height(theme::ui_px(16.0))
                .text_color(theme::foreground())
                .hover(|style| style.bg(theme::accent()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        pick.apply(this, None, cx);
                    }),
                )
                .child(icon("ban", 14.0, theme::foreground()))
                .child(t(clear_label)),
        );
        panel.into_any_element()
    }

    pub(crate) fn render_color_palette(
        &self,
        popup: PalettePopup,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let vp = window.viewport_size();
        let panel_w = 296.0f32;
        let panel_h = 300.0f32;
        // 下拉菜单 align="start"：左缘贴住触发按钮左侧，靠近右/下边缘时夹回视口
        let left = (popup.x - 8.0).clamp(8.0, (vp.width.as_f32() - panel_w - 8.0).max(8.0));
        let top = if popup.y + 14.0 + panel_h > vp.height.as_f32() {
            (popup.y - panel_h - 4.0).max(8.0)
        } else {
            popup.y + 14.0
        };
        let (current, clear_label, pick) = match popup.kind {
            PaletteKind::Fill => (
                self.mark_color.clone(),
                "palette.clear",
                PalettePick::Fill,
            ),
            PaletteKind::Font => (
                self.font_color.clone(),
                "ribbon.fontColorAuto",
                PalettePick::Font,
            ),
        };
        div()
            .id("color-palette")
            .occlude()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(panel_w))
            .p(px(4.0))
            .rounded(px(theme::RADIUS_LG))
            .border_1()
            .border_color(theme::foreground().alpha(0.10))
            .bg(theme::popover())
            .shadow_md()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
            )
            .child(self.palette_content(
                Some(current.as_str()),
                clear_label,
                pick,
                cx,
            ))
            .into_any_element()
    }
}
