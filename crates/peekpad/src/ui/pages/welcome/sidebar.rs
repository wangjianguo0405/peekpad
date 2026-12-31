//! 首页侧栏：应用信息/最近收藏入口/文件树/页脚、折叠图标栏、浮层文件树与路径面包屑。

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, FontWeight, MouseButton, MouseDownEvent,
    IntoElement, ParentElement, Window, div, prelude::*, px,
};
use gpui_component::breadcrumb::{Breadcrumb, BreadcrumbItem};
use gpui_component::button::{Button as GpuiButton, ButtonVariants as _};
use gpui_component::scroll::{Scrollbar, ScrollbarAxis, ScrollbarMode};
use gpui_component::sidebar::{
    Sidebar, SidebarCollapsible, SidebarFooter, SidebarHeader, SidebarItem, SidebarMenu,
    SidebarMenuItem,
};
use gpui_component::{Collapsible, Disableable as _, Icon, IconName, Selectable as _, Side, Sizable as _};

use crate::app::{Peekpad, SettingsSection, WelcomeList};
use crate::i18n::t;
use crate::theme;
use crate::ui::icons::LucideIcon;

use super::render_file_tree;

/// 侧栏里包着首页文件树的自定义 SidebarItem：文件树在 render_sidebar 里先按当前
/// 应用状态构造好元素，这里只负责按给定高度放进 Sidebar 的虚拟列表行。
#[derive(Clone)]
struct WelcomeTreeItem {
    slot: Rc<RefCell<Option<AnyElement>>>,
    height: f32,
}

impl Collapsible for WelcomeTreeItem {
    fn is_collapsed(&self) -> bool {
        false
    }

    fn collapsed(self, _collapsed: bool) -> Self {
        self
    }
}

impl SidebarItem for WelcomeTreeItem {
    fn render(
        self,
        _id: impl Into<ElementId>,
        _window: &mut Window,
        _cx: &mut App,
    ) -> impl IntoElement {
        let tree = self.slot.borrow_mut().take();
        // 必须是定高 flex 列：文件树根是 flex_1，只有定高容器才能把高度传给它，
        // 让树列表内部 overflow_y_scroll 生效（否则树按内容撑开，滚不动）。
        div()
            .flex()
            .flex_col()
            .w_full()
            .h(px(self.height))
            .min_h_0()
            .when_some(tree, |this, tree| this.child(tree))
    }
}

/// 首页侧栏的 Sidebar 子项：一组导航菜单（最近/收藏）或内嵌文件树。
#[derive(Clone)]
enum WelcomeSidebarItem {
    Menu(SidebarMenu),
    Tree(WelcomeTreeItem),
}

impl Collapsible for WelcomeSidebarItem {
    fn is_collapsed(&self) -> bool {
        match self {
            Self::Menu(menu) => menu.is_collapsed(),
            Self::Tree(_) => false,
        }
    }

    fn collapsed(self, collapsed: bool) -> Self {
        match self {
            Self::Menu(menu) => Self::Menu(menu.collapsed(collapsed)),
            Self::Tree(tree) => Self::Tree(tree),
        }
    }
}

impl SidebarItem for WelcomeSidebarItem {
    fn render(
        self,
        id: impl Into<ElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement {
        match self {
            Self::Menu(menu) => SidebarItem::render(menu, id, window, cx).into_any_element(),
            Self::Tree(tree) => SidebarItem::render(tree, id, window, cx).into_any_element(),
        }
    }
}

pub(super) fn render_sidebar(
    app: &Peekpad,
    window: &mut Window,
    cx: &mut Context<Peekpad>,
) -> AnyElement {
    let weak = cx.entity().downgrade();
    let recent_active = app.welcome_folder.is_none() && app.welcome_list == WelcomeList::Recent;
    let pinned_active = app.welcome_folder.is_none() && app.welcome_list == WelcomeList::Pinned;

    // 品牌行：应用图标 + 名称（切换侧边栏按钮在首页工具栏“全部”左侧）
    let header = SidebarHeader::new()
        .h(px(28.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .min_w_0()
                .child(Icon::new(LucideIcon("file-spreadsheet")).size(px(16.0)))
                .child(
                    div()
                        .text_size(theme::ui_px(theme::BODY_SIZE))
                        .line_height(theme::ui_px(theme::BODY_LINE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::foreground())
                        .child("Peekpad"),
                ),
        );

    // 最近 / 收藏（SidebarMenu + SidebarMenuItem，计数走 suffix，选中走 active）
    let weak_recent = weak.clone();
    let recent_count = app.recents.len().to_string();
    let recent_item = SidebarMenuItem::new(t("welcome.recent"))
        .id("welcome-side-recent")
        .icon(LucideIcon("clock"))
        .active(recent_active)
        .label_style(theme::text_style_refinement(
            theme::BODY_SIZE,
            theme::BODY_LINE,
            FontWeight::NORMAL,
        ))
        .suffix(move |_, _| {
            div()
                .text_size(theme::ui_px(theme::AUX_SIZE))
                .line_height(theme::ui_px(theme::AUX_LINE))
                .text_color(theme::muted_foreground())
                .child(recent_count.clone())
        })
        .on_click(move |_, _, cx| {
            let _ = weak_recent.update(cx, |this, cx| {
                this.welcome_show_list(WelcomeList::Recent, cx)
            });
        });
    let weak_pinned = weak.clone();
    let pinned_count = app.pinned_files.len().to_string();
    let pinned_item = SidebarMenuItem::new(t("welcome.favorites"))
        .id("welcome-side-pinned")
        .icon(LucideIcon("star"))
        .active(pinned_active)
        .label_style(theme::text_style_refinement(
            theme::BODY_SIZE,
            theme::BODY_LINE,
            FontWeight::NORMAL,
        ))
        .suffix(move |_, _| {
            div()
                .text_size(theme::ui_px(theme::AUX_SIZE))
                .line_height(theme::ui_px(theme::AUX_LINE))
                .text_color(theme::muted_foreground())
                .child(pinned_count.clone())
        })
        .on_click(move |_, _, cx| {
            let _ = weak_pinned.update(cx, |this, cx| {
                this.welcome_show_list(WelcomeList::Pinned, cx)
            });
        });
    let menu = SidebarMenu::new().child(recent_item).child(pinned_item);

    // 文件树：按侧栏可用高度给固定高度（Sidebar 的列表行按内容高度测量）。
    // 首页没有功能区/公式栏，上方只有文件标签 40、下方状态栏 24。
    let chrome = 40.0 + 24.0;
    let sidebar_h = (window.viewport_size().height.as_f32() - chrome).max(120.0);
    // Sidebar 头部（pt_3 + SidebarHeader）约 52、菜单两行 64 加首尾留白 24，底部 56，再留 2px 余量，合计 186。
    // 字号小于 13 时侧栏固定高度部分不会同比缩得那么快，保持至少 186 避免内容溢出出现滚动条。
    let tree_h = (sidebar_h - 186.0 * theme::ui_scale().max(1.0)).max(120.0);
    let tree_el = render_file_tree(app, false, cx).into_any_element();
    let tree_item = WelcomeTreeItem {
        slot: Rc::new(RefCell::new(Some(tree_el))),
        height: tree_h,
    };

    // 页脚：与 gpui-component Sidebar 示例一致（头像图标 + 登录用户名 + 上下箭头）；整行点击打开设置，
    // 悬浮高亮交给 SidebarFooter 自己（不再套一层 Button 的 hover，避免双重悬浮底色）。
    let weak_footer = weak.clone();
    let user_name = std::env::var("USERNAME")
        .ok()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "Peekpad".to_owned());
    let footer_row = div()
        .id("welcome-footer-brand")
        .flex()
        .flex_1()
        .min_w_0()
        .h(px(28.0))
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .cursor_pointer()
        .on_click(move |_, _, cx| {
            let _ = weak_footer
                .update(cx, |this, cx| this.open_settings(SettingsSection::General, cx));
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .min_w_0()
                .child(Icon::new(IconName::CircleUser).size(px(16.0)))
                .child(
                    div()
                        .text_size(theme::ui_px(theme::BODY_SIZE))
                        .line_height(theme::ui_px(theme::BODY_LINE))
                        .min_w_0()
                        .truncate()
                        .child(user_name),
                )
                .when(app.update_available(), |this| {
                    this.child(
                        div()
                            .size(px(6.0))
                            .rounded_full()
                            .bg(theme::primary()),
                    )
                }),
        )
        .child(
            Icon::new(LucideIcon("chevrons-up-down"))
                .size(px(14.0))
                .text_color(theme::muted_foreground()),
        );
    // 页脚上方加一条横线，和文件树内容分开。
    let footer = div()
        .w_full()
        .border_t_1()
        .border_color(theme::border())
        .child(SidebarFooter::new().child(footer_row));

    // Sidebar 内容区左右各 12px 内边距保持对称。Sidebar 的内容列表会裁剪横向溢出，
    // 文件树自带的滚动条落在裁剪区内看不到，所以在侧栏外层的右侧留白里单独叠一个
    // 常显滚动条（绑定同一个 TreeState 滚动句柄）；它只占右侧 12px 留白，不压内容。
    let sidebar = Sidebar::<WelcomeSidebarItem>::new("welcome-sidebar")
        .side(Side::Left)
        .collapsible(SidebarCollapsible::None)
        .w_full()
        .h_full()
        .bg(theme::sidebar())
        .border_color(theme::border())
        .header(header)
        .child(WelcomeSidebarItem::Menu(menu))
        .child(WelcomeSidebarItem::Tree(tree_item))
        .footer(footer);
    // 侧栏坐标：头部 40 + 菜单行(pt12 + 两行 28+8+28=76) =116；文件树头部约 33；
    // 树列表底部在侧栏底往上的 70px（页脚区）。和 render_sidebar 的 tree_h 估算一致。
    let tree_scrollbar = div()
        .id("welcome-tree-scrollbar-gutter")
        .absolute()
        .top(px(149.0))
        .bottom(px(70.0))
        .right(px(0.0))
        .w(px(12.0))
        .child(
            Scrollbar::new(&app.tree_scroll)
                .id("welcome-tree-scrollbar")
                .axis(ScrollbarAxis::Vertical)
                .mode(ScrollbarMode::Always)
                .viewport_from_layout(),
        );
    div()
        .relative()
        .w_full()
        .h_full()
        .child(sidebar)
        .child(tree_scrollbar)
        .into_any_element()
}

/// 首页侧栏/图标栏的更新入口（有比当前版本更新的发布时出现，同 SheetLens WelcomeSidebar）。
pub(super) fn welcome_update_button(cx: &mut Context<Peekpad>) -> AnyElement {
    let button = GpuiButton::new("welcome-update")
        .ghost()
        .with_size(gpui_component::Size::Medium)
        .w(px(28.0))
        .h(px(28.0))
        .p_0()
        .icon(LucideIcon("download"))
        .text_color(theme::primary())
        .tooltip(t("toolbar.updateAvailable"))
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_updates(cx)));
    div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .flex_shrink_0()
        .child(button)
        .child(
            div()
                .absolute()
                .top(px(2.0))
                .right(px(2.0))
                .size(px(6.0))
                .rounded_full()
                .bg(theme::primary()),
        )
        .into_any_element()
}

pub(super) fn render_rail(app: &Peekpad, cx: &mut Context<Peekpad>) -> Div {
    let recent_active = app.welcome_folder.is_none() && app.welcome_list == WelcomeList::Recent;
    let pinned_active = app.welcome_folder.is_none() && app.welcome_list == WelcomeList::Pinned;
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.0))
        .w(px(48.0))
        .h_full()
        .flex_shrink_0()
        .border_r_1()
        .border_color(theme::border())
        .bg(theme::sidebar())
        .py(px(8.0))
        .child(rail_button(
            "welcome-rail-recent",
            "clock",
            "welcome.recent",
            recent_active,
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.welcome_show_list(WelcomeList::Recent, cx)
            }),
        ))
        .child(rail_button(
            "welcome-rail-pinned",
            "star",
            "welcome.favorites",
            pinned_active,
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.welcome_show_list(WelcomeList::Pinned, cx)
            }),
        ))
        // 折叠图标栏的文件树：悬停弹出浮层（同 SheetLens WelcomeSidebar 的 Popover 触发器）。
        .child(
            div()
                .id("welcome-rail-folder-wrap")
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    if *hovered {
                        this.welcome_rail_tree_enter(cx);
                    } else {
                        this.welcome_rail_tree_leave(cx);
                    }
                }))
                .child(
                    GpuiButton::new("welcome-rail-folder")
                        .ghost()
                        .with_size(gpui_component::Size::Medium)
                        .icon(LucideIcon("folder-tree"))
                        .text_color(theme::muted_foreground())
                        .tooltip(t("tree.title"))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            if this.welcome_rail_tree_open {
                                this.welcome_rail_tree_gen =
                                    this.welcome_rail_tree_gen.wrapping_add(1);
                                this.welcome_rail_tree_open = false;
                                cx.notify();
                            } else {
                                this.welcome_rail_tree_enter(cx);
                            }
                        })),
                ),
        )
        .child(div().flex_1())
        .child(if app.update_available() {
            welcome_update_button(cx)
        } else {
            div().into_any_element()
        })
        .child(rail_button(
            "welcome-rail-settings",
            "settings",
            "settings.title",
            false,
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.open_settings(SettingsSection::General, cx)
            }),
        ))
}

/// 折叠图标栏右侧悬停弹出的文件树浮层（同 SheetLens WelcomeSidebar Popover：宽 18rem、
/// 高 min(28rem,70vh)、只列文件夹；点文件夹进入浏览并收起浮层）。
pub(super) fn render_rail_tree_popover(app: &Peekpad, cx: &mut Context<Peekpad>) -> AnyElement {
    let panel = div()
        .id("welcome-rail-tree-popover")
        .occlude()
        .absolute()
        .left(px(56.0))
        .top(px(8.0))
        .w(px(288.0))
        .h(px(448.0))
        .flex()
        .flex_col()
        .rounded(px(theme::RADIUS_LG))
        .border_1()
        .border_color(theme::foreground().alpha(0.10))
        .bg(theme::popover())
        .shadow_lg()
        .p(px(8.0))
        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
            if *hovered {
                this.welcome_rail_tree_enter(cx);
            } else {
                this.welcome_rail_tree_leave(cx);
            }
        }))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
        )
        .child(render_file_tree(app, false, cx));
    gpui::deferred(panel).into_any_element()
}

pub(super) fn rail_button(
    id: &'static str,
    icon_name: &'static str,
    tip: &'static str,
    active: bool,
    listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    GpuiButton::new(id)
        .ghost()
        .with_size(gpui_component::Size::Medium)
        .icon(LucideIcon(icon_name))
        .selected(active)
        .text_color(if active {
            theme::foreground()
        } else {
            theme::muted_foreground()
        })
        .tooltip(t(tip))
        .on_click(listener)
        .into_any_element()
}

// ── 工具栏/视图 ─────────────────────────────────────────────────────────────

fn crumb_nav_button(
    id: &'static str,
    icon_name: &'static str,
    tip: &'static str,
    enabled: bool,
    listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    GpuiButton::new(id)
        .ghost()
        .with_size(gpui_component::Size::Small)
        .icon(LucideIcon(icon_name))
        .text_color(theme::muted_foreground())
        .tooltip(t(tip))
        .disabled(!enabled)
        .on_click(listener)
        .into_any_element()
}

pub(super) fn render_crumbs(app: &Peekpad, folder: &Path, cx: &mut Context<Peekpad>) -> Div {
    let mut segments: Vec<(String, PathBuf)> = Vec::new();
    let mut current = folder.to_path_buf();
    loop {
        let label = current
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| current.display().to_string());
        segments.push((label, current.clone()));
        match current.parent() {
            Some(parent) if parent != current => current = parent.to_path_buf(),
            _ => break,
        }
    }
    segments.reverse();

    // 后退/前进/上一级用 gpui-component Button（ghost + 管理 tooltip），路径段用 Breadcrumb。
    let back_ok = app.welcome_trail_at > 0;
    let forward_ok = app.welcome_trail_at + 1 < app.welcome_trail.len();
    let up_ok = folder.parent().is_some();
    let mut bar = div()
        .mt(px(8.0))
        .flex()
        .items_center()
        .gap(px(2.0))
        .min_w_0()
        .child(crumb_nav_button(
            "welcome-back",
            "arrow-left",
            "welcome.back",
            back_ok,
            cx.listener(|this, _: &ClickEvent, _, cx| this.welcome_trail_step(-1, cx)),
        ))
        .child(crumb_nav_button(
            "welcome-forward",
            "arrow-right",
            "welcome.forward",
            forward_ok,
            cx.listener(|this, _: &ClickEvent, _, cx| this.welcome_trail_step(1, cx)),
        ))
        .child(crumb_nav_button(
            "welcome-up",
            "arrow-up",
            "welcome.up",
            up_ok,
            cx.listener(|this, _: &ClickEvent, _, cx| this.welcome_up(cx)),
        ));
    let count = segments.len();
    let mut items: Vec<BreadcrumbItem> = Vec::with_capacity(count);
    for (index, (label, path)) in segments.into_iter().enumerate() {
        let last = index + 1 == count;
        let target = path.clone();
        let mut item = BreadcrumbItem::new(label)
            .disabled(last)
            .text_size(theme::ui_px(theme::SECONDARY_SIZE))
            .line_height(theme::ui_px(theme::SECONDARY_LINE))
            .px(px(5.0))
            .py(px(3.0))
            .rounded(px(theme::RADIUS_SM));
        if !last {
            item = item.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.welcome_navigate(Some(target.clone()), cx)
            }));
        }
        items.push(item);
    }
    bar = bar.child(
        Breadcrumb::new()
            .id("welcome-breadcrumb")
            .text_size(theme::ui_px(theme::SECONDARY_SIZE))
            .line_height(theme::ui_px(theme::SECONDARY_LINE))
            .gap(px(2.0))
            .min_w_0()
            .children(items),
    );
    bar
}
