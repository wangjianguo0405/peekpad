//! 设计令牌：对应 SheetLens `src/index.css` 里的 shadcn 浅色主题变量
//! （oklch 值换算为 sRGB）、Tailwind 圆角/字号/行高阶梯；界面字体使用系统字体。

use std::cell::{Cell, RefCell};
use std::collections::HashSet;

use gpui::{
    Font, FontFallbacks, FontStyle, FontWeight, Pixels, Rgba, SharedString, Styled, px, rgb,
};

// ── 颜色（src/index.css :root）────────────────────────────────────────────────

pub fn background() -> Rgba {
    rgb(0xffffff)
}

pub fn foreground() -> Rgba {
    rgb(0x0a0a0a)
}

pub fn card() -> Rgba {
    background()
}

pub fn card_foreground() -> Rgba {
    foreground()
}

pub fn popover() -> Rgba {
    background()
}

pub fn popover_foreground() -> Rgba {
    foreground()
}

/// `--primary`：oklch(0.205 0 0) = #171717（主按钮底色）。
pub fn primary() -> Rgba {
    rgb(0x171717)
}

/// `--primary-foreground`：oklch(0.985 0 0) = #fafafa。
pub fn primary_foreground() -> Rgba {
    rgb(0xfafafa)
}

/// gpui-component secondary（neutral-200）。
pub fn secondary() -> Rgba {
    rgb(0xe5e5e5)
}

pub fn secondary_foreground() -> Rgba {
    rgb(0x171717)
}

pub fn muted() -> Rgba {
    rgb(0xf5f5f5)
}

pub fn muted_foreground() -> Rgba {
    rgb(0x737373)
}

pub fn accent() -> Rgba {
    rgb(0xf5f5f5)
}

pub fn accent_foreground() -> Rgba {
    rgb(0x171717)
}

/// gpui-component danger（red-500）。
pub fn destructive() -> Rgba {
    rgb(0xef4444)
}

pub fn success() -> Rgba {
    rgb(0x22c55e)
}

pub fn info() -> Rgba {
    rgb(0x06b6d4)
}

pub fn warning() -> Rgba {
    rgb(0xeab308)
}

pub fn border() -> Rgba {
    rgb(0xe5e5e5)
}

pub fn input() -> Rgba {
    border()
}

/// `--ring`：oklch(0.708 0 0) = #a1a1a1（聚焦描边）。
pub fn ring() -> Rgba {
    rgb(0xa1a1a1)
}

pub fn sidebar() -> Rgba {
    rgb(0xfafafa)
}

pub fn sidebar_foreground() -> Rgba {
    foreground()
}

pub fn sidebar_accent() -> Rgba {
    accent()
}

pub fn sidebar_border() -> Rgba {
    border()
}

pub fn sidebar_ring() -> Rgba {
    ring()
}

/// 文件标签栏底色：gpui-component 的 `tab_bar.background`（neutral-100）。
pub fn file_tabs_bg() -> Rgba {
    rgb(0xf5f5f5)
}

/// 状态栏底色：gpui-component 的 `status_bar.background`。
pub fn status_bar() -> Rgba {
    rgb(0xf8f8f8)
}

/// 滚动条滑块：gpui-component 的 `scrollbar.thumb.background`（#a3a3a3e6）。
pub fn scrollbar_thumb() -> Rgba {
    rgb(0xa3a3a3).alpha(230.0 / 255.0)
}

/// 通用文字选区：gpui-component 的 `selection.background`（#55a0fc4d）。
pub fn text_selection() -> Rgba {
    rgb(0x55a0fc).alpha(0x4d as f32 / 255.0)
}

/// Markdown 链接色：gpui-component 的 `link`（#0a0a0a）。
pub fn link() -> Rgba {
    rgb(0x0a0a0a)
}

/// Windows 资源管理器（详细信息视图）选中项底色：浅蓝 #CCE8FF（活动窗口）。
pub fn explorer_selection() -> Rgba {
    rgb(0xcce8ff)
}

/// 资源管理器选中项描边：略深的浅蓝 #99D1FF。
pub fn explorer_selection_border() -> Rgba {
    rgb(0x99d1ff)
}

/// 首页“已收藏”实心星标：通用视图用金黄色（amber-500），不沿用 Excel 绿。
pub fn favorite_star() -> Rgba {
    rgb(0xf59e0b)
}

/// Excel 强调绿：工作簿视图内的活动标签下划线、焦点十字等。
pub fn excel_green() -> Rgba {
    rgb(0x107c41)
}

/// Excel 选区墨色。
pub fn selection_ink() -> Rgba {
    rgb(0x217346)
}

/// 网格线：border 色 60% 透明度。
pub fn gridline() -> Rgba {
    rgb(0xe5e5e5).alpha(0.6)
}

/// 选中行列的表头着色（叠在 muted 不透明底色上）。
pub fn gutter_tint() -> Rgba {
    rgb(0x217346).alpha(0.18)
}

/// 选区整块淡绿。
pub fn selection_wash() -> Rgba {
    rgb(0x217346).alpha(0.07)
}

/// 焦点单元格的行列十字淡绿（SheetLens FOCUS_WASH）。
pub fn focus_wash() -> Rgba {
    rgb(0x217346).alpha(0.10)
}

/// 解析布局里给出的 `#RRGGBB` / `#RRGGBBAA` 颜色。
pub fn parse_hex(hex: &str) -> Option<Rgba> {
    let hex = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    match hex.len() {
        6 => u32::from_str_radix(hex, 16).ok().map(rgb),
        8 => {
            let value = u32::from_str_radix(&hex[..6], 16).ok()?;
            let alpha = u8::from_str_radix(&hex[6..], 16).ok()?;
            Some(rgb(value).alpha(alpha as f32 / 255.0))
        }
        _ => None,
    }
}

// ── 圆角（Tailwind v4 + shadcn `--radius: 0.625rem` = 10px）──────────────────

// 圆角采用 gpui-component 的档位：radius = 6，radius_lg = 8，xl = 12，sm = radius / 2 = 3。
pub const RADIUS_XS: f32 = 3.0;
pub const RADIUS: f32 = 6.0;
pub const RADIUS_SM: f32 = 6.0;
pub const RADIUS_MD: f32 = 6.0;
pub const RADIUS_LG: f32 = 8.0;
pub const RADIUS_XL: f32 = 12.0;

// ── 排版 ──────────────────────────────────────────────────────────────────────

/// 应用界面字体：与 gpui-component 相同，用 GPUI 的 `.SystemUIFont`（Windows 解析为 Segoe UI），
/// 回退交给系统（不再维护自己的 CJK 字体回退列表）。
pub const FONT_FAMILY: &str = ".SystemUIFont";

/// Tailwind `text-xs`：12px / 行高 16px。
pub const TEXT_XS: f32 = 12.0;
pub const LEADING_XS: f32 = 16.0;
/// Tailwind `text-sm`：14px / 行高 20px。
pub const TEXT_SM: f32 = 14.0;
pub const LEADING_SM: f32 = 20.0;
/// Tailwind preflight 给 html 设的行高 1.5。
pub const LEADING_NORMAL: f32 = 1.5;

/// 界面字号范围与默认值（设置 › 外观 › 字号）；13 为基准大小，其它字号按 `字号 / 13` 等比缩放界面文字。
pub const DEFAULT_UI_FONT_SIZE: u32 = 13;
pub const MIN_UI_FONT_SIZE: u32 = 11;
pub const MAX_UI_FONT_SIZE: u32 = 16;

/// 统一排版档位（随界面字号缩放）：正文 13/20、次要 12/18、辅助 11/16。
pub const BODY_SIZE: f32 = 13.0;
pub const BODY_LINE: f32 = 20.0;
pub const SECONDARY_SIZE: f32 = 12.0;
pub const SECONDARY_LINE: f32 = 18.0;
pub const AUX_SIZE: f32 = 11.0;
pub const AUX_LINE: f32 = 16.0;

thread_local! {
    /// 用户选择的界面字体（None = 跟随界面语言自动选择）。
    static UI_FONT_FAMILY: RefCell<Option<String>> = const { RefCell::new(None) };
    /// 本机已安装字体族（小写），用于挑选默认字体与过滤回退链；None/空 = 未枚举，按候选名直接使用。
    static UI_FONT_AVAILABLE: RefCell<Option<HashSet<String>>> = const { RefCell::new(None) };
    static UI_FONT_SIZE: Cell<u32> = const { Cell::new(DEFAULT_UI_FONT_SIZE) };
}

pub fn set_ui_font_family(family: Option<String>) {
    UI_FONT_FAMILY.with(|current| *current.borrow_mut() = family);
}

pub fn ui_font_family() -> Option<String> {
    UI_FONT_FAMILY.with(|current| current.borrow().clone())
}

pub fn set_ui_font_available(families: &[String]) {
    UI_FONT_AVAILABLE.with(|current| {
        *current.borrow_mut() = Some(families.iter().map(|name| name.to_lowercase()).collect());
    });
}

fn ui_font_available(name: &str) -> bool {
    UI_FONT_AVAILABLE.with(|current| match current.borrow().as_ref() {
        None => true,
        Some(set) => set.is_empty() || set.contains(&name.to_lowercase()),
    })
}

/// 各界面语言的默认字体候选（方案 A：用系统自带字体，按界面语言选择）。
fn default_font_candidates(locale: crate::i18n::Locale) -> &'static [&'static str] {
    #[cfg(windows)]
    {
        match locale {
            crate::i18n::Locale::ZhCn => &[
                "Microsoft YaHei UI",
                "Microsoft YaHei",
                "Yu Gothic UI",
                "Segoe UI",
            ],
            crate::i18n::Locale::Ja => &[
                "Yu Gothic UI",
                "Yu Gothic",
                "Meiryo UI",
                "Microsoft YaHei UI",
                "Segoe UI",
            ],
            crate::i18n::Locale::En => &["Segoe UI", "Microsoft YaHei UI", "Yu Gothic UI"],
        }
    }
    #[cfg(not(windows))]
    {
        let _ = locale;
        &[FONT_FAMILY]
    }
}

/// 显式回退链：按界面语言把当前语言的主字体排在最前，其次另一种 CJK 字体，最后拉丁。
fn fallback_font_candidates(locale: crate::i18n::Locale) -> &'static [&'static str] {
    #[cfg(windows)]
    {
        match locale {
            crate::i18n::Locale::ZhCn => {
                &["Microsoft YaHei UI", "Yu Gothic UI", "Segoe UI"]
            }
            crate::i18n::Locale::Ja => {
                &["Yu Gothic UI", "Microsoft YaHei UI", "Segoe UI"]
            }
            crate::i18n::Locale::En => {
                &["Segoe UI", "Microsoft YaHei UI", "Yu Gothic UI"]
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = locale;
        &[]
    }
}

/// 实际使用的界面字体族：用户选过字体用所选字体，否则按界面语言挑第一个已安装的默认字体。
pub fn resolved_ui_font_family() -> SharedString {
    if let Some(selected) = ui_font_family() {
        let selected = selected.trim();
        if !selected.is_empty() {
            return selected.to_owned().into();
        }
    }
    let locale = crate::i18n::current_locale();
    for candidate in default_font_candidates(locale) {
        if ui_font_available(candidate) {
            return (*candidate).into();
        }
    }
    FONT_FAMILY.into()
}

/// 界面字体的显式回退链（去掉主字体、未安装字体与重复项）。
pub fn resolved_ui_font_fallbacks() -> Vec<String> {
    let locale = crate::i18n::current_locale();
    let primary = resolved_ui_font_family();
    let mut list: Vec<String> = Vec::new();
    for candidate in fallback_font_candidates(locale) {
        if *candidate == primary.as_ref() || !ui_font_available(candidate) {
            continue;
        }
        if !list.iter().any(|name| name == candidate) {
            list.push((*candidate).to_owned());
        }
    }
    list
}

pub fn set_ui_font_size(size: u32) {
    UI_FONT_SIZE.with(|current| {
        current.set(size.clamp(MIN_UI_FONT_SIZE, MAX_UI_FONT_SIZE))
    });
}

pub fn ui_font_size() -> u32 {
    UI_FONT_SIZE.with(|current| current.get())
}

/// 界面文字缩放比例：以 13 为 1.0。
pub fn ui_scale() -> f32 {
    ui_font_size() as f32 / DEFAULT_UI_FONT_SIZE as f32
}

/// 按界面字号等比缩放一个基准像素值（字号、行高与图标等界面尺寸统一走这里）。
pub fn ui_px(base: f32) -> Pixels {
    px(base * ui_scale())
}

/// 给 `SidebarMenuItem::label_style` 等需要 `StyleRefinement` 的组件生成一套文字样式。
pub fn text_style_refinement(size: f32, line: f32, weight: FontWeight) -> gpui::StyleRefinement {
    let mut element = gpui::div()
        .text_size(ui_px(size))
        .line_height(ui_px(line))
        .font_weight(weight);
    element.style().clone()
}

/// 文档内容回退字体（工作簿单元格/批注等，不跟随界面字体设置）。
pub fn font(weight: FontWeight) -> Font {
    Font {
        family: FONT_FAMILY.into(),
        weight,
        style: FontStyle::Normal,
        ..Default::default()
    }
}

/// 界面字体：用户所选字体或按界面语言解析的默认字体，并带显式 CJK 回退链。
pub fn ui_font(weight: FontWeight) -> Font {
    let fallbacks = resolved_ui_font_fallbacks();
    Font {
        family: resolved_ui_font_family(),
        weight,
        style: FontStyle::Normal,
        fallbacks: (!fallbacks.is_empty()).then(|| FontFallbacks::from_fonts(fallbacks)),
        ..Default::default()
    }
}

/// Tailwind 字号令牌（`text-xs` / `text-sm`，含行高）的简写扩展。
/// （GPUI 自带的 `text_xs`/`text_sm` 只设字号，不管行高；字号与行高跟随界面字号缩放。）
pub trait TextTokens: Styled + Sized {
    fn type_xs(self) -> Self {
        self.text_size(ui_px(TEXT_XS)).line_height(ui_px(LEADING_XS))
    }

    fn type_sm(self) -> Self {
        self.text_size(ui_px(TEXT_SM)).line_height(ui_px(LEADING_SM))
    }

    /// 正文档：13/20。
    fn ui_body(self) -> Self {
        self.text_size(ui_px(BODY_SIZE)).line_height(ui_px(BODY_LINE))
    }

    /// 次要档：12/18。
    fn ui_secondary(self) -> Self {
        self.text_size(ui_px(SECONDARY_SIZE))
            .line_height(ui_px(SECONDARY_LINE))
    }

    /// 辅助档：11/16。
    fn ui_aux(self) -> Self {
        self.text_size(ui_px(AUX_SIZE))
            .line_height(ui_px(AUX_LINE))
    }
}

impl<T: Styled> TextTokens for T {}
