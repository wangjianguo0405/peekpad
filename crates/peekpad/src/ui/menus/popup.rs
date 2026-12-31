//! 通用右键菜单：文件标签、工作表标签/列表、文件树、首页文件行的菜单共用一套渲染与键盘加速键。
//! 样式对齐 SheetLens 的 ContextMenuContent / DropdownMenuContent（圆角、阴影、图标列、分隔线、子菜单）。

use std::path::PathBuf;

use gpui::{
    AnyElement, Context, MouseButton, MouseDownEvent, MouseMoveEvent, Window, div, prelude::*, px,
};

use crate::app::Peekpad;
use crate::theme;
use crate::ui::menus::palette::PalettePick;
use crate::i18n::t;
use crate::ui::menus::grid::accelerated_label;
use crate::ui::icons::icon;

pub const SEP_H: f32 = 9.0;
pub const MENU_FRAME: f32 = 10.0; // 边框 1×2 + 内边距 4×2
pub const PALETTE_SUBMENU_W: f32 = 296.0;
pub const PALETTE_SUBMENU_H: f32 = 293.0;

#[derive(Clone, Debug)]
pub enum MenuAction {
    // 文件标签 / 文件树 / 首页共用
    ReloadTab {
        path: PathBuf,
    },
    OpenInNewWindow {
        path: PathBuf,
        close_tab: bool,
    },
    OpenWith {
        path: PathBuf,
        exe: Option<String>,
    },
    CopyText {
        text: String,
    },
    RevealPath {
        path: PathBuf,
    },
    OpenInExplorer {
        path: PathBuf,
    },
    CloseTab {
        path: PathBuf,
    },
    CloseOtherTabs {
        keep: PathBuf,
    },
    CloseTabsLeft {
        path: PathBuf,
    },
    CloseTabsRight {
        path: PathBuf,
    },
    CloseAllTabs,
    // 工作表标签 / 侧栏
    HideSheet {
        sheet: String,
        tab_group: bool,
    },
    UnhideSheets,
    SetTabColor {
        sheet: String,
        color: Option<String>,
    },
    ToggleSheetPin {
        sheet: String,
    },
    // 首页文件行
    OpenWelcomeEntry {
        path: PathBuf,
        is_dir: bool,
    },
    RefreshWelcome,
    ForgetWelcomeFile {
        path: PathBuf,
    },
    // 文件树
    ToggleTreeFolder {
        path: PathBuf,
    },
    ExpandTreeSubtree {
        path: PathBuf,
    },
    CollapseTreeSubtree {
        path: PathBuf,
    },
    CollapseTreeParent {
        path: PathBuf,
    },
    RefreshTreeFolder {
        path: PathBuf,
    },
    RemoveTreeRoot {
        path: PathBuf,
    },
    StartTreeRename {
        path: PathBuf,
    },
    ExpandTreeAll,
    CollapseTreeAll,
    ToggleTreeAutoLocate,
    // 左上角应用菜单
    OpenDialog,
    OpenRecent {
        path: PathBuf,
    },
    ClearRecents,
    CloseActiveTab,
    ToggleFileTree,
    ToggleSheetList,
    ToggleSheetTabs,
    ShowShortcuts,
    OutlineGroupRows,
    OutlineGroupCols,
    OutlineUngroup,
    SetZoom(u32),
    ToggleFilter,
    OpenFind,
    OpenGoTo,
}

#[derive(Clone, Copy, Debug)]
pub struct MenuStyle {
    pub width: f32,
    /// 12px 字、24px 项高（文件标签 / 工作表标签）；否则 14px 字、28px 项高（网格 / 文件树 / 首页）。
    pub compact: bool,
    pub icon_px: f32,
    pub submenu_width: f32,
}

impl MenuStyle {
    pub const FILE_TAB: Self = Self {
        width: 176.0,
        compact: true,
        icon_px: 16.0,
        submenu_width: 128.0,
    };
    pub const SHEET_TAB: Self = Self {
        width: 176.0,
        compact: true,
        icon_px: 16.0,
        submenu_width: PALETTE_SUBMENU_W,
    };
    pub const TREE: Self = Self {
        width: 160.0,
        compact: false,
        icon_px: 12.0,
        submenu_width: 160.0,
    };
    pub const SHEET_LIST: Self = Self {
        width: 160.0,
        compact: false,
        icon_px: 12.0,
        submenu_width: PALETTE_SUBMENU_W,
    };

    pub fn item_h(self) -> f32 {
        if self.compact { 24.0 } else { 28.0 }
    }
}

#[derive(Clone)]
pub enum SubmenuKind {
    Entries {
        entries: Vec<MenuEntry>,
        width: f32,
        style: MenuStyle,
    },
    TabPalette {
        sheet: String,
        current: Option<String>,
    },
}

#[derive(Clone)]
pub struct MenuItem {
    pub label: String,
    pub icon: Option<&'static str>,
    pub enabled: bool,
    pub action: Option<MenuAction>,
    pub submenu: Option<SubmenuKind>,
    pub shortcut: Option<&'static str>,
    /// 复选框菜单项：Some(true/false) 显示勾选状态。
    pub checked: Option<bool>,
}

#[derive(Clone)]
pub enum MenuEntry {
    Item(MenuItem),
    Separator,
}

fn label_text(label: impl Into<String>) -> String {
    let label = label.into();
    t(&label)
}

pub fn item(label: impl Into<String>, icon: Option<&'static str>, action: MenuAction) -> MenuEntry {
    MenuEntry::Item(MenuItem {
        label: label_text(label),
        icon,
        enabled: true,
        action: Some(action),
        submenu: None,
        shortcut: None,
        checked: None,
    })
}

pub fn item_enabled(
    label: impl Into<String>,
    icon: Option<&'static str>,
    enabled: bool,
    action: MenuAction,
) -> MenuEntry {
    MenuEntry::Item(MenuItem {
        label: label_text(label),
        icon,
        enabled,
        action: Some(action),
        submenu: None,
        shortcut: None,
        checked: None,
    })
}

pub fn item_shortcut(
    label: impl Into<String>,
    icon: Option<&'static str>,
    shortcut: &'static str,
    action: MenuAction,
) -> MenuEntry {
    MenuEntry::Item(MenuItem {
        label: label_text(label),
        icon,
        enabled: true,
        action: Some(action),
        submenu: None,
        shortcut: Some(shortcut),
        checked: None,
    })
}

pub fn item_enabled_shortcut(
    label: impl Into<String>,
    icon: Option<&'static str>,
    shortcut: &'static str,
    enabled: bool,
    action: MenuAction,
) -> MenuEntry {
    MenuEntry::Item(MenuItem {
        label: label_text(label),
        icon,
        enabled,
        action: Some(action),
        submenu: None,
        shortcut: Some(shortcut),
        checked: None,
    })
}

pub fn check_item(
    label: impl Into<String>,
    icon: Option<&'static str>,
    checked: bool,
    enabled: bool,
    shortcut: Option<&'static str>,
    action: MenuAction,
) -> MenuEntry {
    MenuEntry::Item(MenuItem {
        label: label_text(label),
        icon,
        enabled,
        action: Some(action),
        submenu: None,
        shortcut,
        checked: Some(checked),
    })
}

/// 按当前语言的实际标签估算菜单所需宽度（SheetLens 菜单是 min-w，会随文字变宽）。
pub fn fit_entries_width(entries: &[MenuEntry], style: MenuStyle, min_width: f32) -> f32 {
    let font = if style.compact { 12.0f32 } else { 14.0f32 };
    let mut width = min_width;
    for entry in entries {
        if let MenuEntry::Item(item) = entry {
            let text = item.label.clone();
            let text_w: f32 = text
                .chars()
                .map(|ch| {
                    if ch == '&' {
                        0.0
                    } else if ch.is_ascii() {
                        font * if ch.is_ascii_uppercase() { 0.66 } else { 0.58 }
                    } else {
                        font
                    }
                })
                .sum();
            let extra = if item.submenu.is_some() {
                22.0
            } else {
                let shortcut_w = item
                    .shortcut
                    .map(|shortcut| {
                        shortcut
                            .chars()
                            .map(|ch| if ch.is_ascii() { font * 0.58 } else { font })
                            .sum::<f32>()
                            + 14.0
                    })
                    .unwrap_or(0.0);
                shortcut_w + if item.checked == Some(true) { 22.0 } else { 0.0 }
            };
            let needs = 44.0 + text_w + extra;
            width = width.max(needs.ceil());
        }
    }
    width
}

pub fn submenu(
    label: impl Into<String>,
    icon: Option<&'static str>,
    enabled: bool,
    entries: Vec<MenuEntry>,
    style: MenuStyle,
    width: f32,
) -> MenuEntry {
    let width = fit_entries_width(&entries, style, width);
    MenuEntry::Item(MenuItem {
        label: label_text(label),
        icon,
        enabled,
        action: None,
        submenu: Some(SubmenuKind::Entries {
            entries,
            width,
            style,
        }),
        shortcut: None,
        checked: None,
    })
}

pub fn palette_submenu(
    label: impl Into<String>,
    enabled: bool,
    sheet: String,
    current: Option<String>,
) -> MenuEntry {
    MenuEntry::Item(MenuItem {
        label: label_text(label),
        icon: None,
        enabled,
        action: None,
        submenu: Some(SubmenuKind::TabPalette { sheet, current }),
        shortcut: None,
        checked: None,
    })
}

pub fn separator() -> MenuEntry {
    MenuEntry::Separator
}

pub fn entries_height(entries: &[MenuEntry], style: MenuStyle) -> f32 {
    entries
        .iter()
        .map(|entry| match entry {
            MenuEntry::Separator => SEP_H,
            MenuEntry::Item(_) => style.item_h(),
        })
        .sum()
}

#[derive(Clone)]
pub struct PopupMenuState {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub style: MenuStyle,
    pub entries: Vec<MenuEntry>,
    pub submenu: Option<usize>,
}

impl PopupMenuState {
    pub fn rect(&self) -> (f32, f32, f32, f32) {
        (self.left, self.top, self.width, self.height)
    }

    /// 按下加速键（菜单项标签里的 `&C` 等）时命中的顶层启用项。
    pub fn accelerator_action(&self, key: &str) -> Option<MenuAction> {
        if key.chars().count() != 1 {
            return None;
        }
        let target = key.chars().next()?.to_uppercase().next()?;
        self.entries.iter().find_map(|entry| match entry {
            MenuEntry::Item(item) if item.enabled => {
                let action = item.action.as_ref()?;
                let at = item.label.find('&')?;
                let next = item.label[at + 1..].chars().next()?;
                (next.to_uppercase().next() == Some(target)).then(|| action.clone())
            }
            _ => None,
        })
    }
}

/// 上下文菜单（文件标签 / 文件树 / 首页）在指针旁的落点：靠近右/下边缘时翻转并夹回视口。
pub fn place_context_menu(x: f32, y: f32, width: f32, height: f32, vp: (f32, f32)) -> (f32, f32) {
    let (vp_w, vp_h) = vp;
    let left = x.clamp(8.0, (vp_w - width - 8.0).max(8.0));
    let top = if y + height + 8.0 > vp_h {
        (y - height).max(8.0)
    } else {
        y.max(8.0)
    };
    (left, top)
}

/// 工作表标签菜单（SheetLens TabColorMenu）：菜单左缘在指针右侧 4px、底边在指针上方 3px；
/// 上方放不下时翻到下方。
pub fn place_menu_above(x: f32, y: f32, width: f32, height: f32, vp: (f32, f32)) -> (f32, f32) {
    let (vp_w, vp_h) = vp;
    let left = (x + 4.0).clamp(8.0, (vp_w - width - 8.0).max(8.0));
    let above = y - 3.0 - height;
    let top = if above >= 8.0 {
        above
    } else {
        (y + 4.0).clamp(8.0, (vp_h - height - 8.0).max(8.0))
    };
    (left, top)
}

fn item_row(
    index: usize,
    item: &MenuItem,
    style: MenuStyle,
    cx: &mut Context<Peekpad>,
) -> AnyElement {
    let is_submenu = item.submenu.is_some();
    let mut row = div()
        .id(("menu-item", index))
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(style.item_h()))
        .flex_shrink_0()
        .px(px(6.0))
        .rounded(px(theme::RADIUS_MD))
        .text_color(theme::popover_foreground());
    row = if style.compact {
        row.text_size(theme::ui_px(12.0)).line_height(theme::ui_px(16.0))
    } else {
        row.text_size(theme::ui_px(14.0)).line_height(theme::ui_px(20.0))
    };
    if !item.enabled {
        row = row.opacity(0.5);
    } else if is_submenu {
        row = row
            .hover(|s| s.bg(theme::accent()))
            .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
                if let Some(menu) = this.popup_menu.as_mut() {
                    if menu.submenu != Some(index) {
                        menu.submenu = Some(index);
                        cx.notify();
                    }
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Some(menu) = this.popup_menu.as_mut() {
                        menu.submenu = Some(index);
                        cx.notify();
                    }
                }),
            );
    } else if let Some(action) = item.action.clone() {
        row = row.hover(|s| {
            s.bg(theme::accent()).text_color(theme::accent_foreground())
        });
        row = row.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                let rect = this.popup_menu.as_ref().map(PopupMenuState::rect);
                this.popup_menu = None;
                this.perform_menu_action(action.clone(), rect, window, cx);
                cx.notify();
            }),
        );
    }
    let icon_color = theme::popover_foreground();
    row = row.child(
        div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .flex_shrink_0()
            .child(match item.icon {
                Some(name) => icon(name, style.icon_px, icon_color),
                None => div().size(px(style.icon_px)).into_any_element(),
            }),
    );
    let label = item.label.clone();
    if is_submenu {
        row = row
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .child(label),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .child(icon("chevron-right", 16.0, icon_color)),
            );
    } else {
        row = row.child(accelerated_label(&label));
        if item.shortcut.is_some() || item.checked == Some(true) {
            row = row.child(div().flex_1());
        }
        if item.checked == Some(true) {
            row = row.child(icon("check", 16.0, icon_color));
        }
        if let Some(shortcut) = item.shortcut {
            row = row.child(
                div()
                    .flex_shrink_0()
                    .text_size(theme::ui_px(11.0))
                    .line_height(theme::ui_px(14.0))
                    .text_color(theme::muted_foreground())
                    .child(shortcut),
            );
        }
    }
    row.into_any_element()
}

fn menu_panel(
    id: &'static str,
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    entries: Vec<AnyElement>,
    shadow_lg: bool,
    cx: &mut Context<Peekpad>,
) -> AnyElement {
    let mut panel = div()
        .id(id)
        .occlude()
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(width))
        .h(px(height))
        .flex()
        .flex_col()
        .p(px(4.0))
        .rounded(px(theme::RADIUS_LG))
        .border_1()
        .border_color(theme::foreground().alpha(0.10))
        .bg(theme::popover())
        .text_color(theme::popover_foreground())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
        );
    panel = if shadow_lg { panel.shadow_lg() } else { panel.shadow_md() };
    for child in entries {
        panel = panel.child(child);
    }
    panel.into_any_element()
}

impl Peekpad {
    /// 渲染当前弹出的通用菜单（主面板 + 已打开的子菜单），返回按顺序叠加的浮层。
    pub(crate) fn render_popup_menu(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(state) = self.popup_menu.as_ref() else {
            return Vec::new();
        };
        let vp = window.viewport_size();
        let (vp_w, vp_h) = (vp.width.as_f32(), vp.height.as_f32());
        let mut children: Vec<AnyElement> = Vec::new();
        for (index, entry) in state.entries.iter().enumerate() {
            match entry {
                MenuEntry::Separator => children.push(
                    div()
                        .h(px(1.0))
                        .w(px(state.width - 2.0))
                        .mx(px(-4.0))
                        .my(px(4.0))
                        .flex_shrink_0()
                        .bg(theme::border())
                        .into_any_element(),
                ),
                MenuEntry::Item(item) => {
                    children.push(item_row(index, item, state.style, cx));
                }
            }
        }
        let style = state.style;
        let mut outlines = Vec::new();
        outlines.push(menu_panel(
            "popup-menu",
            state.left,
            state.top,
            state.width,
            state.height,
            children,
            false,
            cx,
        ));
        if let Some(index) = state.submenu {
            if let Some(MenuEntry::Item(item)) = state.entries.get(index) {
                if item.enabled {
                    if let Some(sub) = &item.submenu {
                        let offset: f32 = state
                            .entries
                            .iter()
                            .take(index)
                            .map(|entry| match entry {
                                MenuEntry::Separator => SEP_H,
                                MenuEntry::Item(_) => style.item_h(),
                            })
                            .sum();
                        let trigger_top = state.top + 5.0 + offset;
                        match sub {
                            SubmenuKind::Entries {
                                entries,
                                width,
                                style: sub_style,
                            } => {
                                let height = MENU_FRAME + entries_height(entries, *sub_style);
                                let mut left = state.left + state.width + 2.0;
                                if left + width > vp_w - 8.0 {
                                    left = (state.left - width - 2.0).max(8.0);
                                }
                                let top = trigger_top.clamp(8.0, (vp_h - height - 8.0).max(8.0));
                                let mut sub_children: Vec<AnyElement> = Vec::new();
                                for (sub_ix, entry) in entries.iter().enumerate() {
                                    match entry {
                                        MenuEntry::Separator => sub_children.push(
                                            div()
                                                .h(px(1.0))
                                                .w(px(width - 2.0))
                                                .mx(px(-4.0))
                                                .my(px(4.0))
                                                .flex_shrink_0()
                                                .bg(theme::border())
                                                .into_any_element(),
                                        ),
                                        MenuEntry::Item(sub_item) => sub_children.push(
                                            item_row(1000 + sub_ix, sub_item, *sub_style, cx),
                                        ),
                                    }
                                }
                                outlines.push(menu_panel(
                                    "popup-submenu",
                                    left,
                                    top,
                                    *width,
                                    height,
                                    sub_children,
                                    true,
                                    cx,
                                ));
                            }
                            SubmenuKind::TabPalette { sheet, current } => {
                                let width = PALETTE_SUBMENU_W;
                                let height = PALETTE_SUBMENU_H;
                                let mut left = state.left + state.width + 2.0;
                                if left + width > vp_w - 8.0 {
                                    left = (state.left - width - 2.0).max(8.0);
                                }
                                let top = trigger_top.clamp(8.0, (vp_h - height - 8.0).max(8.0));
                                let content = self.palette_content(
                                    current.as_deref(),
                                    "sheets.tabColorNone",
                                    PalettePick::TabColor(sheet.clone()),
                                    cx,
                                );
                                outlines.push(
                                    div()
                                        .id("popup-submenu-palette")
                                        .occlude()
                                        .absolute()
                                        .left(px(left))
                                        .top(px(top))
                                        .w(px(width))
                                        .h(px(height))
                                        .p(px(4.0))
                                        .rounded(px(theme::RADIUS_LG))
                                        .border_1()
                                        .border_color(theme::foreground().alpha(0.10))
                                        .bg(theme::popover())
                                        .text_color(theme::popover_foreground())
                                        .shadow_lg()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|_, _: &MouseDownEvent, _, cx| {
                                                cx.stop_propagation()
                                            }),
                                        )
                                        .child(content)
                                        .into_any_element(),
                                );
                            }
                        }
                    }
                }
            }
        }
        outlines
    }
}

