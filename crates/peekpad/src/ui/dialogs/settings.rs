//! 设置对话框（对应 SheetLens SettingsDialog）：左侧导航 + 右侧分组卡片。
//!
//! 分类：通用 / 外观 / 首页与文件树 / 电子表格 / 更新 / 快捷键 / 关于。
//! 所有分组卡片、行与控件共用一组字号/行高 token；下拉、开关、按钮、图标、搜索框、
//! 键帽等控件迁到 gpui-component（Select / Switch / Button / Icon / Input / Kbd），
//! 弹层由组件自身的 Popover 管理，不再在 Peekpad 上保留打开状态字段。

use gpui::{
    AnyElement, ClickEvent, Context, FontWeight, MouseButton, MouseDownEvent, Rgba, SharedString,
    Window, div, prelude::*, px, rgb,
};
use gpui_component::button::{Button as GpuiButton, ButtonVariants as _};
use gpui_component::input::Input;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::searchable_list::{SearchableListDelegate, SearchableListItem};
use gpui_component::select::{Select, SelectItem, SelectState};
use gpui_component::switch::Switch;
use gpui_component::{Disableable as _, Icon, Sizable as _, Size};

use crate::app::{APP_NAME, Peekpad, WelcomeView};
use crate::i18n::{t, t_fmt, Locale};
use crate::theme;
use crate::ui::dialogs::shortcuts::{render_shortcuts_grid, shortcuts_match};
use crate::ui::icons::LucideIcon;
use crate::update::{ReleaseNote, UpdatePhase, UpdateState, is_newer_version, short_date};

const GITHUB_URL: &str = "https://github.com/wangjianguo0405/peekpad";
const GITHUB_REPO: &str = "github.com/wangjianguo0405/peekpad";
const RELEASES_URL: &str = "https://github.com/wangjianguo0405/peekpad/releases";

// ── 布局与排版 token（设置页统一使用）────────────────────────────────────────

/// 设置面板尺寸（在窗口内居中显示）。
pub const PANEL_W: f32 = 840.0;
pub const PANEL_H: f32 = 580.0;
/// 左侧导航宽度。
pub const SIDEBAR_W: f32 = 200.0;
const SIDEBAR_PAD: f32 = 12.0;
const NAV_ITEM_H: f32 = 32.0;
const NAV_ITEM_GAP: f32 = 2.0;
const SEARCH_H: f32 = 30.0;
/// 右侧内容区左右/顶部内边距。
const CONTENT_PAD_X: f32 = 28.0;
const HEADER_TOP: f32 = 16.0;
const HEADER_BOTTOM: f32 = 12.0;
const CONTENT_BOTTOM: f32 = 24.0;
/// 分组卡片：卡片圆角、行内边距、分组间距、卡片圆角内的行分隔线。
const CARD_RADIUS: f32 = 12.0;
const GROUP_GAP: f32 = 20.0;
const ROW_PAD_X: f32 = 16.0;
const ROW_PAD_Y: f32 = 10.0;
/// 控件统一高度（Select、按钮、搜索框）。
const CONTROL_H: f32 = 30.0;
/// 下拉选择器统一宽度。
const SELECT_W: f32 = 168.0;

mod tokens {
    use crate::theme;

    /// 页面标题（面包屑末级）：16/24 semibold。
    pub const PAGE_TITLE_SIZE: f32 = 16.0;
    pub const PAGE_TITLE_LINE: f32 = 24.0;
    /// 分组标题：12/18 medium muted。
    pub const GROUP_TITLE_SIZE: f32 = 12.0;
    pub const GROUP_TITLE_LINE: f32 = 18.0;
    /// 行标题：正文 13/20 medium。
    pub const ROW_TITLE_SIZE: f32 = theme::BODY_SIZE;
    pub const ROW_TITLE_LINE: f32 = theme::BODY_LINE;
    /// 行说明：次要 12/18 muted。
    pub const DESC_SIZE: f32 = theme::SECONDARY_SIZE;
    pub const DESC_LINE: f32 = theme::SECONDARY_LINE;
    /// 控件与按钮文字：正文 13/20。
    pub const CONTROL_SIZE: f32 = theme::BODY_SIZE;
    pub const CONTROL_LINE: f32 = theme::BODY_LINE;
    /// 辅助信息（数量、日期、版本号）：11/16 muted。
    pub const AUX_SIZE: f32 = theme::AUX_SIZE;
    pub const AUX_LINE: f32 = theme::AUX_LINE;
    /// 徽标（NEW / 当前）：10/14 semibold。
    pub const BADGE_SIZE: f32 = 10.0;
    pub const BADGE_LINE: f32 = 14.0;
}

use tokens::*;

trait SettingsText: Styled + Sized {
    fn page_title(self) -> Self {
        self.text_size(theme::ui_px(PAGE_TITLE_SIZE))
            .line_height(theme::ui_px(PAGE_TITLE_LINE))
            .font_weight(FontWeight::SEMIBOLD)
    }

    fn group_title(self) -> Self {
        self.text_size(theme::ui_px(GROUP_TITLE_SIZE))
            .line_height(theme::ui_px(GROUP_TITLE_LINE))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::muted_foreground())
    }

    fn row_title(self) -> Self {
        self.text_size(theme::ui_px(ROW_TITLE_SIZE))
            .line_height(theme::ui_px(ROW_TITLE_LINE))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::foreground())
    }

    fn row_desc(self) -> Self {
        self.text_size(theme::ui_px(DESC_SIZE))
            .line_height(theme::ui_px(DESC_LINE))
            .text_color(theme::muted_foreground())
    }

    fn control_text(self) -> Self {
        self.text_size(theme::ui_px(CONTROL_SIZE))
            .line_height(theme::ui_px(CONTROL_LINE))
    }

    fn aux_text(self) -> Self {
        self.text_size(theme::ui_px(AUX_SIZE))
            .line_height(theme::ui_px(AUX_LINE))
            .text_color(theme::muted_foreground())
    }

    fn badge_text(self) -> Self {
        self.text_size(theme::ui_px(BADGE_SIZE))
            .line_height(theme::ui_px(BADGE_LINE))
            .font_weight(FontWeight::SEMIBOLD)
    }
}

impl<T: Styled> SettingsText for T {}

// ── 分区与 Select 选项类型 ────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingsSection {
    General,
    Appearance,
    Home,
    Spreadsheet,
    Updates,
    Shortcuts,
    About,
}

impl SettingsSection {
    pub const ALL: [SettingsSection; 7] = [
        SettingsSection::General,
        SettingsSection::Appearance,
        SettingsSection::Home,
        SettingsSection::Spreadsheet,
        SettingsSection::Updates,
        SettingsSection::Shortcuts,
        SettingsSection::About,
    ];

    pub fn title_key(self) -> &'static str {
        match self {
            SettingsSection::General => "settings.general",
            SettingsSection::Appearance => "settings.appearance",
            SettingsSection::Home => "settings.homeAndTree",
            SettingsSection::Spreadsheet => "settings.spreadsheet",
            SettingsSection::Updates => "settings.changelog",
            SettingsSection::Shortcuts => "shortcuts.title",
            SettingsSection::About => "settings.about",
        }
    }

    fn nav_id(self) -> &'static str {
        match self {
            SettingsSection::General => "settings-nav-general",
            SettingsSection::Appearance => "settings-nav-appearance",
            SettingsSection::Home => "settings-nav-home",
            SettingsSection::Spreadsheet => "settings-nav-spreadsheet",
            SettingsSection::Updates => "settings-nav-updates",
            SettingsSection::Shortcuts => "settings-nav-shortcuts",
            SettingsSection::About => "settings-nav-about",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            SettingsSection::General => "sliders",
            SettingsSection::Appearance => "palette",
            SettingsSection::Home => "folder-tree",
            SettingsSection::Spreadsheet => "table",
            SettingsSection::Updates => "history",
            SettingsSection::Shortcuts => "keyboard",
            SettingsSection::About => "info",
        }
    }
}

/// 界面语言下拉项。
#[derive(Clone, PartialEq, Eq)]
pub struct LocaleOption(pub Locale);

impl SelectItem for LocaleOption {
    type Value = Locale;

    fn title(&self) -> SharedString {
        self.0.label().into()
    }

    fn value(&self) -> &Locale {
        &self.0
    }
}

/// 界面字体下拉项（None = 系统默认）。
#[derive(Clone, PartialEq, Eq)]
pub struct FontOption(pub Option<String>);

impl SelectItem for FontOption {
    type Value = Option<String>;

    fn title(&self) -> SharedString {
        match &self.0 {
            None => t("settings.systemDefault").into(),
            Some(name) => name.clone().into(),
        }
    }

    fn value(&self) -> &Option<String> {
        &self.0
    }
}

fn hours_label(hours: u32) -> String {
    if hours == 1 {
        t("settings.everyHours_one")
    } else {
        t_fmt("settings.everyHours_other", &[&hours.to_string()])
    }
}

/// 更新检查间隔下拉项（值即小时数）。
#[derive(Clone, PartialEq, Eq)]
pub struct HoursOption(pub u32);

impl SelectItem for HoursOption {
    type Value = u32;

    fn title(&self) -> SharedString {
        hours_label(self.0).into()
    }

    fn value(&self) -> &u32 {
        &self.0
    }
}

/// 首页显示方式下拉项（与状态栏视图菜单的 5 档一致）。
#[derive(Clone, PartialEq, Eq)]
pub struct WelcomeViewOption {
    value: (WelcomeView, u8),
}

impl WelcomeViewOption {
    pub fn all() -> Vec<Self> {
        [
            (WelcomeView::Details, 1),
            (WelcomeView::List, 1),
            (WelcomeView::Tiles, 0),
            (WelcomeView::Tiles, 1),
            (WelcomeView::Tiles, 2),
        ]
        .into_iter()
        .map(|value| Self { value })
        .collect()
    }

    fn title_key(&self) -> &'static str {
        match self.value {
            (WelcomeView::Details, _) => "welcome.viewDetails",
            (WelcomeView::List, _) => "welcome.viewList",
            (WelcomeView::Tiles, 0) => "welcome.viewSmall",
            (WelcomeView::Tiles, 1) => "welcome.viewMedium",
            _ => "welcome.viewLarge",
        }
    }
}

impl SelectItem for WelcomeViewOption {
    type Value = (WelcomeView, u8);

    fn title(&self) -> SharedString {
        t(self.title_key()).into()
    }

    fn value(&self) -> &(WelcomeView, u8) {
        &self.value
    }
}

// ── 行与分组构建 ──────────────────────────────────────────────────────────────

struct Row {
    title: String,
    description: Option<String>,
    description_color: Option<Rgba>,
    keywords: &'static [&'static str],
    control: AnyElement,
}

impl Row {
    fn new(
        title_key: &str,
        description_key: Option<&str>,
        keywords: &'static [&'static str],
        control: AnyElement,
    ) -> Self {
        Self {
            title: t(title_key),
            description: description_key.map(t),
            description_color: None,
            keywords,
            control,
        }
    }

    fn with_text(
        title: String,
        description: Option<String>,
        keywords: &'static [&'static str],
        control: AnyElement,
    ) -> Self {
        Self {
            title,
            description,
            description_color: None,
            keywords,
            control,
        }
    }

    fn colored(mut self, color: Rgba) -> Self {
        self.description_color = Some(color);
        self
    }

    fn matches(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        self.title.to_lowercase().contains(query)
            || self
                .description
                .as_ref()
                .is_some_and(|description| description.to_lowercase().contains(query))
            || self
                .keywords
                .iter()
                .any(|keyword| keyword.to_lowercase().contains(query))
    }

    fn render(self) -> AnyElement {
        let mut desc = div().row_desc();
        if let Some(color) = self.description_color {
            desc = desc.text_color(color);
        }
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(24.0))
            .px(px(ROW_PAD_X))
            .py(px(ROW_PAD_Y))
            .min_w_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .flex_1()
                    .min_w_0()
                    .child(div().row_title().child(self.title))
                    .when_some(self.description, |column, description| {
                        column.child(desc.child(description))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(8.0))
                    .flex_shrink_0()
                    .child(self.control),
            )
            .into_any_element()
    }
}

fn with_dividers(rows: Vec<AnyElement>) -> Vec<AnyElement> {
    rows.into_iter()
        .enumerate()
        .map(|(index, row)| {
            if index == 0 {
                row
            } else {
                div()
                    .border_t_1()
                    .border_color(theme::border())
                    .child(row)
                    .into_any_element()
            }
        })
        .collect()
}

fn group_shell(
    title: String,
    description: Option<String>,
    header_action: Option<AnyElement>,
    children: Vec<AnyElement>,
) -> AnyElement {
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .px(px(2.0))
        .min_w_0()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .min_w_0()
                .child(div().group_title().child(title))
                .when_some(description, |column, description| {
                    column.child(div().row_desc().child(description))
                }),
        )
        .when_some(header_action, |row, action| row.child(action));
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .w_full()
        .child(header)
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .rounded(px(CARD_RADIUS))
                .border_1()
                .border_color(theme::border())
                .bg(theme::sidebar())
                .overflow_hidden()
                .children(children),
        )
        .into_any_element()
}

/// 过滤行后包装成分组卡片；没有命中行时返回 None（整组隐藏）。
fn rows_group(
    title: String,
    description: Option<String>,
    rows: Vec<Row>,
    query: &str,
) -> Option<AnyElement> {
    let title_hit = !query.is_empty() && title.to_lowercase().contains(query);
    let rows: Vec<AnyElement> = rows
        .into_iter()
        .filter(|row| title_hit || row.matches(query))
        .map(Row::render)
        .collect();
    if rows.is_empty() {
        return None;
    }
    Some(group_shell(title, description, None, with_dividers(rows)))
}

fn finish_section(groups: Vec<AnyElement>) -> (AnyElement, bool) {
    let matched = !groups.is_empty();
    (
        div()
            .flex()
            .flex_col()
            .gap(px(GROUP_GAP))
            .w_full()
            .children(groups)
            .into_any_element(),
        matched,
    )
}

// ── 控件 helpers ──────────────────────────────────────────────────────────────

fn with_action(
    cx: &mut Context<Peekpad>,
    action: impl Fn(&mut Peekpad, &mut Window, &mut Context<Peekpad>) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static {
    let weak = cx.entity().downgrade();
    move |_, window, cx| {
        let _ = weak.update(cx, |this, cx| action(this, window, cx));
    }
}

fn labeled_button(
    id: &'static str,
    label: String,
    icon_name: Option<&'static str>,
    primary: bool,
    disabled: bool,
    cx: &mut Context<Peekpad>,
    action: impl Fn(&mut Peekpad, &mut Window, &mut Context<Peekpad>) + 'static,
) -> AnyElement {
    let mut button = GpuiButton::new(id)
        .when(primary, |button| button.primary())
        .when(!primary, |button| button.outline())
        .with_size(Size::Small)
        .h(px(CONTROL_H))
        .px(px(10.0))
        .disabled(disabled)
        .child(div().control_text().child(label))
        .on_click(with_action(cx, action));
    if let Some(icon_name) = icon_name {
        button = button.icon(LucideIcon(icon_name));
    }
    button.into_any_element()
}

fn icon_button(
    id: &'static str,
    icon_name: &'static str,
    tooltip: String,
    disabled: bool,
    cx: &mut Context<Peekpad>,
    action: impl Fn(&mut Peekpad, &mut Window, &mut Context<Peekpad>) + 'static,
) -> AnyElement {
    GpuiButton::new(id)
        .ghost()
        .with_size(Size::Small)
        .w(px(30.0))
        .h(px(CONTROL_H))
        .icon(LucideIcon(icon_name))
        .tooltip(tooltip)
        .disabled(disabled)
        .on_click(with_action(cx, action))
        .into_any_element()
}

fn switch_control(
    id: &'static str,
    checked: bool,
    cx: &mut Context<Peekpad>,
    on_change: impl Fn(&mut Peekpad, bool, &mut Context<Peekpad>) + 'static,
) -> AnyElement {
    let weak = cx.entity().downgrade();
    Switch::new(id)
        .checked(checked)
        .with_size(Size::Medium)
        .on_click(move |next: &bool, _window, cx: &mut gpui::App| {
            let next = *next;
            let _ = weak.update(cx, |this, cx| on_change(this, next, cx));
        })
        .into_any_element()
}

fn select_control<D>(
    state: &gpui::Entity<SelectState<D>>,
    width: f32,
    accessibility: String,
    disabled: bool,
    search_placeholder: Option<String>,
) -> AnyElement
where
    D: SearchableListDelegate + 'static,
    <D::Item as SearchableListItem>::Value: PartialEq + Clone,
{
    let mut select = Select::new(state)
        .with_size(Size::Small)
        .w_full()
        .h(px(CONTROL_H))
        .px(px(10.0))
        .text_size(theme::ui_px(CONTROL_SIZE))
        .line_height(theme::ui_px(CONTROL_LINE))
        .icon(LucideIcon("chevrons-up-down"))
        .disabled(disabled)
        .accessibility_label(accessibility);
    if let Some(placeholder) = search_placeholder {
        select = select
            .search_placeholder(placeholder)
            .menu_width(px(width.max(240.0)))
            .menu_max_h(px(320.0));
    }
    div()
        .w(px(width))
        .h(px(CONTROL_H))
        .flex_shrink_0()
        .child(select)
        .into_any_element()
}

/// 字号步进器：gpui-component ghost 图标按钮（− / +）+ 当前字号。
fn font_size_control(size: u32, cx: &mut Context<Peekpad>) -> AnyElement {
    let weak_minus = cx.entity().downgrade();
    let weak_plus = cx.entity().downgrade();
    let decrement = GpuiButton::new("settings-font-size-decrease")
        .ghost()
        .with_size(Size::XSmall)
        .w(px(26.0))
        .h(px(26.0))
        .icon(LucideIcon("minus"))
        .tooltip(t("settings.fontSizeDecrease"))
        .disabled(size <= theme::MIN_UI_FONT_SIZE)
        .on_click(move |_, _, cx| {
            let _ = weak_minus.update(cx, |this, cx| {
                let next = this.ui_font_size.saturating_sub(1);
                this.set_ui_font_size(next, cx);
            });
        });
    let increment = GpuiButton::new("settings-font-size-increase")
        .ghost()
        .with_size(Size::XSmall)
        .w(px(26.0))
        .h(px(26.0))
        .icon(LucideIcon("plus"))
        .tooltip(t("settings.fontSizeIncrease"))
        .disabled(size >= theme::MAX_UI_FONT_SIZE)
        .on_click(move |_, _, cx| {
            let _ = weak_plus.update(cx, |this, cx| {
                let next = this.ui_font_size.saturating_add(1);
                this.set_ui_font_size(next, cx);
            });
        });
    div()
        .flex()
        .items_center()
        .justify_between()
        .w(px(112.0))
        .h(px(CONTROL_H))
        .px(px(3.0))
        .rounded(px(theme::RADIUS))
        .border_1()
        .border_color(theme::border())
        .bg(theme::background())
        .child(decrement)
        .child(
            div()
                .flex()
                .flex_1()
                .justify_center()
                .control_text()
                .text_color(theme::foreground())
                .child(size.to_string()),
        )
        .child(increment)
        .into_any_element()
}

fn clear_list_control(
    count: usize,
    id: &'static str,
    cx: &mut Context<Peekpad>,
    action: impl Fn(&mut Peekpad, &mut Context<Peekpad>) + 'static,
) -> AnyElement {
    let weak = cx.entity().downgrade();
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .aux_text()
                .child(t_fmt("welcome.fileCount_other", &[&count.to_string()])),
        )
        .child(
            GpuiButton::new(id)
                .outline()
                .with_size(Size::Small)
                .h(px(CONTROL_H))
                .px(px(10.0))
                .disabled(count == 0)
                .child(div().control_text().child(t("settings.clear")))
                .on_click(move |_, _window, cx| {
                    let _ = weak.update(cx, |this, cx| action(this, cx));
                }),
        )
        .into_any_element()
}

// ── 发布记录 ──────────────────────────────────────────────────────────────────

/// 发布说明：`## 版本` 单独一行加粗，`### 分组` 作为小标题，其余正文按原样折行。
fn render_release_notes(text: &str) -> AnyElement {
    let mut column = div()
        .id("release-notes")
        .flex()
        .flex_col()
        .gap(px(2.0))
        .max_h(px(180.0))
        .overflow_y_scroll()
        .rounded(px(theme::RADIUS))
        .border_1()
        .border_color(theme::border())
        .bg(theme::background())
        .p(px(10.0))
        .text_size(theme::ui_px(AUX_SIZE))
        .line_height(theme::ui_px(AUX_LINE))
        .text_color(theme::muted_foreground());
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            column = column.child(
                div()
                    .pt(px(4.0))
                    .text_size(theme::ui_px(DESC_SIZE))
                    .line_height(theme::ui_px(DESC_LINE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::foreground())
                    .child(rest.to_owned()),
            );
        } else if let Some(rest) = line.strip_prefix("### ") {
            column = column.child(
                div()
                    .pt(px(2.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::foreground())
                    .child(rest.to_owned()),
            );
        } else if line.trim().is_empty() {
            column = column.child(div().h(px(4.0)));
        } else {
            column = column.child(div().whitespace_normal().child(line.to_owned()));
        }
    }
    column.into_any_element()
}

fn release_row(
    index: usize,
    release: &ReleaseNote,
    current_version: &str,
    expanded: bool,
    cx: &mut Context<Peekpad>,
) -> AnyElement {
    let is_new = is_newer_version(&release.version, current_version);
    let is_current = release.version == current_version;
    let version_toggle = release.version.clone();
    let mut header = div()
        .id(("settings-release", index))
        .flex()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .px(px(ROW_PAD_X))
        .py(px(ROW_PAD_Y))
        .cursor_pointer()
        .hover(|style| style.bg(theme::foreground().alpha(0.03)))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            if this.update_state.opened_release.as_deref() == Some(version_toggle.as_str()) {
                this.update_state.opened_release = None;
            } else {
                this.update_state.opened_release = Some(version_toggle.clone());
            }
            cx.notify();
        }))
        .child(
            Icon::new(LucideIcon(if expanded {
                "chevron-down"
            } else {
                "chevron-right"
            }))
            .size(px(14.0))
            .text_color(theme::muted_foreground()),
        )
        .child(
            div()
                .control_text()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::foreground())
                .child(release.version.clone()),
        );
    if is_new {
        header = header.child(
            div()
                .px(px(6.0))
                .py(px(1.0))
                .rounded_full()
                .bg(theme::primary())
                .badge_text()
                .text_color(theme::primary_foreground())
                .child(t("settings.new")),
        );
    }
    if is_current {
        header = header.child(
            div()
                .px(px(6.0))
                .py(px(1.0))
                .rounded_full()
                .border_1()
                .border_color(theme::border())
                .badge_text()
                .text_color(theme::muted_foreground())
                .child(t("settings.current")),
        );
    }
    header = header.child(div().flex_1());
    if let Some(published) = &release.published {
        header = header.child(
            div()
                .flex_shrink_0()
                .aux_text()
                .child(t_fmt("settings.published", &[&short_date(published)])),
        );
    }
    let mut row = div().flex().flex_col().w_full().child(header);
    if expanded {
        let body: AnyElement = match release.notes.as_deref() {
            Some(notes) if !notes.trim().is_empty() => render_release_notes(notes),
            _ => div().row_desc().child("—").into_any_element(),
        };
        row = row.child(div().px(px(ROW_PAD_X)).pb(px(ROW_PAD_Y)).child(body));
    }
    row.into_any_element()
}

fn releases_element(state: &UpdateState, current_version: &str, cx: &mut Context<Peekpad>) -> AnyElement {
    let mut parts: Vec<AnyElement> = Vec::new();
    if let Some(error) = &state.releases_error {
        parts.push(
            div()
                .px(px(ROW_PAD_X))
                .py(px(ROW_PAD_Y))
                .text_size(theme::ui_px(DESC_SIZE))
                .line_height(theme::ui_px(DESC_LINE))
                .text_color(theme::destructive())
                .whitespace_normal()
                .child(error.clone())
                .into_any_element(),
        );
    }
    match &state.releases {
        Some(releases) if releases.is_empty() => parts.push(
            div()
                .px(px(ROW_PAD_X))
                .py(px(ROW_PAD_Y))
                .row_desc()
                .child(t("settings.noReleases"))
                .into_any_element(),
        ),
        Some(releases) => {
            for (index, release) in releases.iter().enumerate() {
                let expanded = state.opened_release.as_deref() == Some(release.version.as_str());
                parts.push(release_row(index, release, current_version, expanded, cx));
            }
        }
        None if state.releases_error.is_none() => parts.push(
            div()
                .px(px(ROW_PAD_X))
                .py(px(ROW_PAD_Y))
                .row_desc()
                .child("…")
                .into_any_element(),
        ),
        None => {}
    }
    div()
        .flex()
        .flex_col()
        .w_full()
        .children(with_dividers(parts))
        .into_any_element()
}

// ── 对话框状态方法 ────────────────────────────────────────────────────────────

impl Peekpad {
    pub fn open_settings(&mut self, section: SettingsSection, cx: &mut Context<Self>) {
        self.settings_open = true;
        self.settings_section = section;
        self.settings_search_reset = true;
        self.context_menu = None;
        self.palette = None;
        self.filter_popup = None;
        cx.notify();
    }

    pub fn close_settings(&mut self, cx: &mut Context<Self>) {
        if self.settings_open {
            self.settings_open = false;
            cx.notify();
        }
    }

    pub fn set_settings_section(&mut self, section: SettingsSection, cx: &mut Context<Self>) {
        self.settings_section = section;
        cx.notify();
    }

    /// 外部状态（会话恢复、其它入口切换视图/语言/间隔）变化后，把三个 Select 的选中值同步回来。
    fn sync_settings_selects(&self, window: &mut Window, cx: &mut Context<Self>) {
        let locale = self.locale;
        if self
            .settings_language_select
            .read(cx)
            .selected_value()
            .copied()
            != Some(locale)
        {
            self.settings_language_select.update(cx, |state, cx| {
                state.set_selected_value(&locale, window, cx);
            });
        }
        let font = self.ui_font_family.clone();
        if self.settings_font_select.read(cx).selected_value().cloned() != Some(font.clone()) {
            self.settings_font_select.update(cx, |state, cx| {
                state.set_selected_value(&font, window, cx);
            });
        }
        let hours = self.update_prefs.interval_hours;
        if self
            .settings_update_interval_select
            .read(cx)
            .selected_value()
            .copied()
            != Some(hours)
        {
            self.settings_update_interval_select.update(cx, |state, cx| {
                state.set_selected_value(&hours, window, cx);
            });
        }
        let view = (self.welcome_view, self.welcome_scale);
        if self
            .settings_welcome_view_select
            .read(cx)
            .selected_value()
            .copied()
            != Some(view)
        {
            self.settings_welcome_view_select.update(cx, |state, cx| {
                state.set_selected_value(&view, window, cx);
            });
        }
    }

    fn empty_search_state(&self, cx: &mut Context<Self>) -> AnyElement {
        let weak = cx.entity().downgrade();
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.0))
            .w_full()
            .py(px(56.0))
            .child(
                Icon::new(LucideIcon("search"))
                    .size(px(24.0))
                    .text_color(theme::muted_foreground().alpha(0.5)),
            )
            .child(div().row_desc().child(t("settings.searchNoMatch")))
            .child(
                GpuiButton::new("settings-clear-search")
                    .outline()
                    .with_size(Size::Small)
                    .h(px(CONTROL_H))
                    .px(px(10.0))
                    .child(div().control_text().child(t("settings.clearSearch")))
                    .on_click(move |_, window, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.settings_search
                                .update(cx, |state, cx| state.set_value("", window, cx));
                            cx.notify();
                        });
                    }),
            )
            .into_any_element()
    }

    fn section_content(
        &self,
        section: SettingsSection,
        query: &str,
        cx: &mut Context<Self>,
    ) -> (AnyElement, bool) {
        let section_title = t(section.title_key()).to_lowercase();
        let effective_query = if !query.is_empty() && section_title.contains(query) {
            ""
        } else {
            query
        };
        match section {
            SettingsSection::General => self.general_section(effective_query, cx),
            SettingsSection::Appearance => self.appearance_section(effective_query, cx),
            SettingsSection::Home => self.home_section(effective_query, cx),
            SettingsSection::Spreadsheet => self.spreadsheet_section(effective_query, cx),
            SettingsSection::Updates => self.updates_section(effective_query, cx),
            SettingsSection::Shortcuts => self.shortcuts_section(effective_query, cx),
            SettingsSection::About => self.about_section(effective_query, cx),
        }
    }

    fn general_section(&self, query: &str, _cx: &mut Context<Self>) -> (AnyElement, bool) {
        let language = Row::new(
            "settings.uiLanguage",
            Some("settings.uiLanguageHint"),
            &["language", "locale", "interface", "语言", "言語"],
            select_control(
                &self.settings_language_select,
                SELECT_W,
                t("settings.uiLanguage"),
                false,
                None,
            ),
        );
        let groups: Vec<AnyElement> = [
            rows_group(t("settings.groupLanguage"), None, vec![language], query),
        ]
        .into_iter()
        .flatten()
        .collect();
        finish_section(groups)
    }

    fn appearance_section(&self, query: &str, cx: &mut Context<Self>) -> (AnyElement, bool) {
        let font_rows = vec![
            Row::new(
                "settings.font",
                Some("settings.fontHint"),
                &["font", "typeface", "family", "字体", "フォント"],
                select_control(
                    &self.settings_font_select,
                    200.0,
                    t("settings.font"),
                    false,
                    Some(t("settings.searchFont")),
                ),
            ),
            Row::new(
                "settings.fontSize",
                Some("settings.fontSizeHint"),
                &[
                    "font size",
                    "fontsize",
                    "size",
                    "zoom",
                    "字号",
                    "文字サイズ",
                ],
                font_size_control(self.ui_font_size, cx),
            ),
        ];
        let font_group = rows_group(t("settings.groupFont"), None, font_rows, query);
        let rows = vec![
            Row::new(
                "settings.showStatusBar",
                Some("settings.showStatusBarHint"),
                &["status bar", "statusbar", "状态栏", "ステータスバー"],
                switch_control(
                    "settings-toggle-status-bar",
                    self.show_status_bar,
                    cx,
                    |this, next, cx| this.set_show_status_bar(next, cx),
                ),
            ),
            Row::new(
                "settings.collapseRibbon",
                Some("settings.collapseRibbonHint"),
                &["ribbon", "collapse", "toolbar", "功能区", "リボン"],
                switch_control(
                    "settings-toggle-ribbon",
                    self.ribbon_collapsed,
                    cx,
                    |this, next, cx| {
                        if this.ribbon_collapsed != next {
                            this.toggle_ribbon_collapsed(cx);
                        }
                    },
                ),
            ),
            Row::new(
                "settings.theme",
                Some("settings.themeHint"),
                &["theme", "light", "dark", "主题", "テーマ"],
                div()
                    .control_text()
                    .text_color(theme::muted_foreground())
                    .child(t("settings.themeLight"))
                    .into_any_element(),
            ),
        ];
        let interface_group = rows_group(t("settings.groupInterface"), None, rows, query);
        finish_section([font_group, interface_group].into_iter().flatten().collect())
    }

    fn home_section(&self, query: &str, cx: &mut Context<Self>) -> (AnyElement, bool) {
        let home_group = rows_group(
            t("settings.groupHome"),
            None,
            vec![
                Row::new(
                    "settings.homeView",
                    Some("settings.homeViewHint"),
                    &["home", "view", "list", "tiles", "details", "首页", "显示方式"],
                    select_control(
                        &self.settings_welcome_view_select,
                        SELECT_W,
                        t("settings.homeView"),
                        false,
                        None,
                    ),
                ),
                Row::new(
                    "settings.showHomeSidebar",
                    Some("settings.showHomeSidebarHint"),
                    &["sidebar", "home", "侧栏", "サイドバー"],
                    switch_control(
                        "settings-toggle-home-sidebar",
                        !self.welcome_sidebar_collapsed,
                        cx,
                        |this, next, cx| {
                            let should_collapse = !next;
                            if this.welcome_sidebar_collapsed != should_collapse {
                                this.welcome_toggle_sidebar(cx);
                            }
                        },
                    ),
                ),
            ],
            query,
        );
        let tree_group = rows_group(
            t("tree.title"),
            None,
            vec![
                Row::new(
                    "settings.autoLocateTree",
                    Some("settings.autoLocateTreeHint"),
                    &["tree", "auto", "locate", "file tree", "文件树", "自动定位"],
                    switch_control(
                        "settings-toggle-tree-auto-locate",
                        self.tree_auto_locate,
                        cx,
                        |this, next, cx| {
                            if this.tree_auto_locate != next {
                                this.tree_toggle_auto_locate(cx);
                            }
                        },
                    ),
                ),
                Row::new(
                    "settings.showFileTree",
                    Some("settings.showFileTreeHint"),
                    &["file tree", "panel", "文件树", "ツリー"],
                    switch_control(
                        "settings-toggle-file-tree",
                        self.show_file_tree,
                        cx,
                        |this, next, cx| {
                            if this.show_file_tree != next {
                                this.toggle_file_tree(cx);
                            }
                        },
                    ),
                ),
            ],
            query,
        );
        let library_group = rows_group(
            t("settings.groupLibrary"),
            None,
            vec![
                Row::new(
                    "settings.recentFiles",
                    Some("settings.recentFilesHint"),
                    &["recent", "history", "clear", "最近", "清除"],
                    clear_list_control(self.recents.len(), "settings-clear-recents", cx, |this, cx| {
                        this.clear_recents(cx)
                    }),
                ),
                Row::new(
                    "settings.favoriteFiles",
                    Some("settings.favoriteFilesHint"),
                    &["favorite", "favorites", "pinned", "star", "收藏", "清除"],
                    clear_list_control(
                        self.pinned_files.len(),
                        "settings-clear-pinned",
                        cx,
                        |this, cx| this.clear_pinned(cx),
                    ),
                ),
            ],
            query,
        );
        finish_section([home_group, tree_group, library_group].into_iter().flatten().collect())
    }

    fn spreadsheet_section(&self, query: &str, cx: &mut Context<Self>) -> (AnyElement, bool) {
        let rows = vec![
            Row::new(
                "settings.focusCell",
                Some("settings.focusCellHint"),
                &["focus cell", "cross", "highlight", "焦点", "十字"],
                switch_control(
                    "settings-toggle-focus-cell",
                    self.focus_cell,
                    cx,
                    |this, next, cx| {
                        if this.focus_cell != next {
                            this.toggle_focus_cell(cx);
                        }
                    },
                ),
            ),
            Row::new(
                "settings.showSheetList",
                Some("settings.showSheetListHint"),
                &["sheet list", "sidebar", "sheets", "工作表列表", "シート一覧"],
                switch_control(
                    "settings-toggle-sheet-list",
                    self.show_sheet_list,
                    cx,
                    |this, next, cx| {
                        if this.show_sheet_list != next {
                            this.toggle_sheet_list(cx);
                        }
                    },
                ),
            ),
            Row::new(
                "settings.showSheetTabs",
                Some("settings.showSheetTabsHint"),
                &["sheet tabs", "tabs", "工作表标签", "シート見出し"],
                switch_control(
                    "settings-toggle-sheet-tabs",
                    self.show_sheet_tabs,
                    cx,
                    |this, next, cx| {
                        if this.show_sheet_tabs != next {
                            this.toggle_sheet_tabs(cx);
                        }
                    },
                ),
            ),
        ];
        let groups: Vec<AnyElement> =
            [rows_group(t("settings.groupWorkbook"), None, rows, query)]
                .into_iter()
                .flatten()
                .collect();
        finish_section(groups)
    }

    fn updates_section(&self, query: &str, cx: &mut Context<Self>) -> (AnyElement, bool) {
        let current_version = env!("CARGO_PKG_VERSION");
        let state = &self.update_state;
        let checking = state.phase == UpdatePhase::Checking;
        let prefs_group = rows_group(
            t("settings.groupUpdatePrefs"),
            None,
            vec![
                Row::new(
                    "settings.autoCheck",
                    Some("settings.autoCheckHint"),
                    &["update", "check", "automatic", "更新", "自动检查"],
                    switch_control(
                        "settings-toggle-update-check",
                        self.update_prefs.check,
                        cx,
                        |this, next, cx| {
                            if this.update_prefs.check != next {
                                let mut prefs = this.update_prefs;
                                prefs.check = next;
                                this.set_update_preferences(prefs, cx);
                            }
                        },
                    ),
                ),
                Row::new(
                    "settings.checkInterval",
                    Some("settings.checkIntervalHint"),
                    &["interval", "hours", "update", "间隔", "間隔"],
                    select_control(
                        &self.settings_update_interval_select,
                        SELECT_W,
                        t("settings.checkInterval"),
                        !self.update_prefs.check,
                        None,
                    ),
                ),
                Row::new(
                    "settings.autoDownload",
                    Some("settings.autoDownloadHint"),
                    &["download", "automatic", "update", "下载", "ダウンロード"],
                    switch_control(
                        "settings-toggle-update-download",
                        self.update_prefs.download,
                        cx,
                        |this, next, cx| {
                            if this.update_prefs.download != next {
                                let mut prefs = this.update_prefs;
                                prefs.download = next;
                                this.set_update_preferences(prefs, cx);
                            }
                        },
                    ),
                ),
            ],
            query,
        );

        let (status_text, status_error) = if checking {
            (t("update.checking"), false)
        } else if let Some(latest) = &state.latest {
            (
                t_fmt("update.availablePlain", &[latest.version.as_str()]),
                false,
            )
        } else if let Some(error) = &state.error {
            (error.clone(), true)
        } else if state.checked {
            (t("update.latest"), false)
        } else {
            (t("update.notChecked"), false)
        };

        let mut version_control = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(div().aux_text().child(format!("v{current_version}")))
            .child(labeled_button(
                "settings-check-updates",
                t("toolbar.checkUpdates"),
                Some("refresh"),
                false,
                checking,
                cx,
                |this, _window, cx| this.check_for_updates(cx),
            ));
        if state.latest.is_some() && !checking {
            version_control = version_control.child(labeled_button(
                "settings-download-update",
                t("update.download"),
                Some("download"),
                true,
                false,
                cx,
                |_this, _window, cx| cx.open_url(RELEASES_URL),
            ));
        }
        let mut version_row = Row::with_text(
            t("settings.currentVersion"),
            Some(status_text),
            &["version", "current", "status", "check", "update", "版本", "状態"],
            version_control.into_any_element(),
        );
        if status_error {
            version_row = version_row.colored(theme::destructive());
        }

        let releases_control = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(labeled_button(
                "settings-view-github",
                t("settings.viewGithub"),
                Some("external-link"),
                false,
                false,
                cx,
                |_this, _window, cx| cx.open_url(RELEASES_URL),
            ))
            .child(icon_button(
                "settings-refresh-releases",
                "rotate-cw",
                t("settings.refresh"),
                state.loading_releases,
                cx,
                |this, _window, cx| this.load_releases(cx),
            ));
        let releases_header = Row::new(
            "settings.releases",
            Some("settings.changelogHint"),
            &[
                "release",
                "releases",
                "changelog",
                "notes",
                "update",
                "发布记录",
                "更新日志",
            ],
            releases_control.into_any_element(),
        );
        let show_releases = query.is_empty() || releases_header.matches(query);
        let mut release_rows: Vec<AnyElement> = Vec::new();
        if version_row.matches(query) {
            release_rows.push(version_row.render());
        }
        if releases_header.matches(query) {
            release_rows.push(releases_header.render());
        }
        if show_releases {
            release_rows.push(releases_element(state, current_version, cx));
        }
        let releases_group = if release_rows.is_empty() {
            None
        } else {
            Some(group_shell(
                t("settings.groupReleases"),
                None,
                None,
                with_dividers(release_rows),
            ))
        };
        finish_section([prefs_group, releases_group].into_iter().flatten().collect())
    }

    fn shortcuts_section(&self, query: &str, cx: &mut Context<Self>) -> (AnyElement, bool) {
        let shortcut_query = self.shortcut_search.read(cx).text().trim().to_lowercase();
        let title = t("shortcuts.title");
        let description = t("shortcuts.description");
        let title_matches = query.is_empty()
            || title.to_lowercase().contains(query)
            || description.to_lowercase().contains(query)
            || ["shortcut", "shortcuts", "keyboard", "key", "快捷键", "ショートカット"]
                .iter()
                .any(|keyword| keyword.contains(query));
        let matched = query.is_empty() || title_matches || shortcuts_match(query);
        if !matched {
            return (div().into_any_element(), false);
        }
        let search_box = div()
            .w(px(220.0 * theme::ui_scale()))
            .h(px(28.0 * theme::ui_scale().max(1.0)))
            .flex_shrink_0()
            .child(self.shortcut_search.clone())
            .into_any_element();
        let grid = div()
            .px(px(ROW_PAD_X))
            .py(px(12.0))
            .w_full()
            .child(render_shortcuts_grid(
                query,
                &shortcut_query,
                196.0 * theme::ui_scale(),
                1,
                None,
            ))
            .into_any_element();
        let group = group_shell(title, Some(description), Some(search_box), vec![grid]);
        (
            div()
                .flex()
                .flex_col()
                .gap(px(GROUP_GAP))
                .w_full()
                .child(group)
                .into_any_element(),
            true,
        )
    }

    fn about_section(&self, query: &str, cx: &mut Context<Self>) -> (AnyElement, bool) {
        let rows = vec![
            Row::new(
                "settings.version",
                Some("settings.appTagline"),
                &["version", "about", "peekpad", "版本", "バージョン"],
                div()
                    .control_text()
                    .text_color(theme::foreground())
                    .child(format!("{} {}", APP_NAME, env!("CARGO_PKG_VERSION")))
                    .into_any_element(),
            ),
            Row::with_text(
                t("settings.openSource"),
                Some(GITHUB_REPO.to_owned()),
                &["github", "source", "star", "开源", "オープンソース"],
                labeled_button(
                    "settings-star-github",
                    t("settings.starOnGithub"),
                    Some("star"),
                    false,
                    false,
                    cx,
                    |_this, _window, cx| cx.open_url(GITHUB_URL),
                ),
            ),
        ];
        let groups: Vec<AnyElement> =
            [rows_group(t("settings.groupAbout"), None, rows, query)]
                .into_iter()
                .flatten()
                .collect();
        finish_section(groups)
    }

    fn nav_item(
        &self,
        section: SettingsSection,
        active: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let icon_color = if active {
            theme::foreground()
        } else {
            theme::muted_foreground()
        };
        let mut item = div()
            .id(section.nav_id())
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(NAV_ITEM_H))
            .px(px(8.0))
            .flex_shrink_0()
            .rounded(px(theme::RADIUS))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.set_settings_section(section, cx)
            }))
            .child(
                Icon::new(LucideIcon(section.icon()))
                    .size(px(15.0))
                    .text_color(icon_color),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .control_text()
                    .font_weight(if active {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(icon_color)
                    .child(t(section.title_key())),
            );
        if active {
            item = item.bg(theme::foreground().alpha(0.07));
        } else {
            item = item.hover(|style| style.bg(theme::foreground().alpha(0.04)));
        }
        item.into_any_element()
    }

    pub(crate) fn render_settings_dialog(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.sync_settings_selects(window, cx);
        let query = self.settings_search.read(cx).value().trim().to_lowercase();
        let mut built: Vec<(SettingsSection, AnyElement, bool)> = Vec::new();
        if !query.is_empty() {
            for section in SettingsSection::ALL {
                let (element, matched) = self.section_content(section, &query, cx);
                built.push((section, element, matched));
            }
        }
        let visible: Vec<SettingsSection> = if query.is_empty() {
            SettingsSection::ALL.to_vec()
        } else {
            built
                .iter()
                .filter(|(_, _, matched)| *matched)
                .map(|(section, _, _)| *section)
                .collect()
        };
        let selected = self.settings_section;
        let effective = if query.is_empty() || visible.contains(&selected) {
            selected
        } else {
            visible.first().copied().unwrap_or(selected)
        };
        let content: AnyElement = if query.is_empty() {
            self.section_content(effective, &query, cx).0
        } else if let Some((_, element, _)) = built
            .iter_mut()
            .find(|(section, _, matched)| *section == effective && *matched)
        {
            std::mem::replace(element, div().into_any_element())
        } else {
            self.empty_search_state(cx)
        };

        let search_box = div().w_full().child(
            Input::new(&self.settings_search)
                .with_size(Size::Small)
                .cleanable(true)
                .prefix(
                    Icon::new(LucideIcon("search"))
                        .size(px(14.0))
                        .text_color(theme::muted_foreground()),
                )
                .w_full()
                .h(px(SEARCH_H))
                .px(px(10.0))
                .text_size(theme::ui_px(CONTROL_SIZE))
                .line_height(theme::ui_px(CONTROL_LINE)),
        );

        let mut sidebar = div()
            .id("settings-sidebar")
            .flex()
            .flex_col()
            .gap(px(NAV_ITEM_GAP))
            .w(px(SIDEBAR_W))
            .h_full()
            .flex_shrink_0()
            .border_r_1()
            .border_color(theme::border())
            .bg(theme::muted().alpha(0.55))
            .p(px(SIDEBAR_PAD))
            .child(search_box)
            .child(div().h(px(8.0)).flex_shrink_0());
        for section in &visible {
            sidebar = sidebar.child(self.nav_item(*section, *section == effective, cx));
        }

        let close = GpuiButton::new("settings-close")
            .ghost()
            .with_size(Size::Small)
            .size(px(28.0))
            .icon(LucideIcon("x"))
            .tooltip(t("toolbar.close"))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close_settings(cx)));

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .flex_shrink_0()
            .px(px(CONTENT_PAD_X))
            .pt(px(HEADER_TOP))
            .pb(px(HEADER_BOTTOM))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .min_w_0()
                    .child(
                        div()
                            .text_size(theme::ui_px(DESC_SIZE))
                            .line_height(theme::ui_px(DESC_LINE))
                            .text_color(theme::muted_foreground())
                            .child(t("settings.title")),
                    )
                    .child(
                        Icon::new(LucideIcon("chevron-right"))
                            .size(px(12.0))
                            .text_color(theme::muted_foreground().alpha(0.6)),
                    )
                    .child(div().page_title().child(t(effective.title_key()))),
            )
            .child(close);

        let body = div()
            .id("settings-content")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .px(px(CONTENT_PAD_X))
            .pb(px(CONTENT_BOTTOM))
            .child(content);

        let content_area = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(header)
            .child(body);

        let panel = div()
            .id("settings-panel")
            .flex()
            .flex_row()
            .w(px(PANEL_W))
            .h(px(PANEL_H))
            .overflow_hidden()
            .rounded(px(theme::RADIUS_XL))
            .border_1()
            .border_color(theme::border())
            .bg(theme::background())
            .text_color(theme::foreground())
            .shadow_lg()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
            )
            .child(sidebar)
            .child(content_area);

        div()
            .id("settings-overlay")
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
                cx.listener(|this, _: &MouseDownEvent, _, cx| this.close_settings(cx)),
            )
            .child(panel)
            .into_any_element()
    }
}
