//! 首页（没有打开文件时的落地页），对齐 SheetLens Welcome 页：
//! 左侧边栏（应用名 + 最近/收藏 + 文件夹树 + 页脚）、右侧工具栏（搜索 + 打开）、
//! 分类标签（全部/表格/Markdown/HTML）、计数与视图切换、详情/列表/图标三种视图、面包屑。
//!
//! 子模块：`file_tree` 文件树渲染、`sidebar` 侧栏/折叠栏/面包屑、`rows` 三种文件视图与行交互。
//! 文件条目收集/排序与文件树模型在非 UI 层 `crate::home::{entries,tree}`。

mod rows;
mod sidebar;
mod file_tree;
mod table;

pub(crate) use file_tree::render_file_tree;
pub use table::WelcomeTableDelegate;

use gpui::{
    Context, Div, MouseButton, MouseDownEvent, ScrollEvent, Window, div, prelude::*, px,
};

use crate::app::{Peekpad, WelcomeCategory, WelcomeList, WelcomeView};
use crate::i18n::t;
use crate::theme::{self, TextTokens};
use crate::ui::icons::icon;
use gpui_component::button::{Button as GpuiButton, ButtonVariants as _};
use gpui_component::input::Input;
use gpui_component::resizable::{h_resizable, resizable_panel};
use gpui_component::sidebar::SidebarToggleButton;
use gpui_component::tab::{Tab, TabBar};
use gpui_component::Sizable as _;

use crate::home::entries::collect_entries;
use rows::{compact_row, tile_row};
use sidebar::{render_crumbs, render_rail, render_rail_tree_popover, render_sidebar};

pub fn render(app: &Peekpad, window: &mut Window, cx: &mut Context<Peekpad>) -> Div {
    let query = app.welcome_search.read(cx).value().to_string();
    let weak = cx.entity().downgrade();
    let rows = collect_entries(app, &query);
    *app.welcome_visible_paths.borrow_mut() = rows.iter().map(|row| row.path.clone()).collect();
    app.welcome_row_rects.borrow_mut().clear();

    let mut root = div()
        .relative()
        .flex()
        .flex_row()
        .flex_1()
        .min_h_0()
        .w_full()
        .bg(theme::background());

    if app.welcome_sidebar_collapsed {
        root = root.child(render_rail(app, cx));
        if app.welcome_rail_tree_open {
            root = root.child(render_rail_tree_popover(app, cx));
        }
    }

    let mut main = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .p(px(24.0));

    // 搜索框（gpui-component Input）+ 打开文件（gpui-component Button），统一正文 13/20
    let search_box = div().relative().w_full().max_w(px(320.0)).child(
        Input::new(&app.welcome_search)
            .cleanable(true)
            .prefix(icon("search", 14.0, theme::muted_foreground()))
            .text_size(theme::ui_px(theme::BODY_SIZE))
            .line_height(theme::ui_px(theme::BODY_LINE))
            .w_full(),
    );
    let weak_open = weak.clone();
    let open_button = GpuiButton::new("welcome-open")
        .primary()
        .h(px(28.0))
        .child(icon("folder-open", 14.0, theme::primary_foreground()))
        .child(div().ui_body().child(t("welcome.open")))
        .on_click(move |_, window, cx| {
            let _ = weak_open.update(cx, |this, cx| this.open_dialog(window, cx));
        });
    // 工具栏错误提示条（分类/搜索行下方，红底红字）。
    if let Some(error) = app.error.clone() {
        main = main.child(
            div()
                .mt(px(8.0))
                .max_w(px(448.0))
                .rounded(px(theme::RADIUS_SM))
                .bg(theme::destructive().alpha(0.1))
                .px(px(8.0))
                .py(px(4.0))
                .text_size(theme::ui_px(11.0))
                .text_color(theme::destructive())
                .child(error),
        );
    }

    // 分类标签 + 右侧搜索框/打开按钮（文件数与视图切换在底部状态栏）
    let in_folder = app.welcome_folder.is_some();
    let active_category = match app.welcome_category {
        WelcomeCategory::All => 0usize,
        WelcomeCategory::Sheets => 1,
        WelcomeCategory::Markdown => 2,
        WelcomeCategory::Html => 3,
    };
    let weak_cats = weak.clone();
    let category_tabs = TabBar::new("welcome-cats")
        .pill()
        .small()
        .selected_index(active_category)
        .on_click(move |index, _window, cx| {
            let category = match *index {
                1 => WelcomeCategory::Sheets,
                2 => WelcomeCategory::Markdown,
                3 => WelcomeCategory::Html,
                _ => WelcomeCategory::All,
            };
            let _ = weak_cats.update(cx, |this, cx| this.welcome_set_category(category, cx));
        })
        .child(
            Tab::new()
                .aria_label(t("welcome.all"))
                .child(div().ui_body().child(t("welcome.all"))),
        )
        .child(
            Tab::new()
                .aria_label(t("welcome.sheets"))
                .child(div().ui_body().child(t("welcome.sheets"))),
        )
        .child(
            Tab::new()
                .aria_label(t("welcome.markdown"))
                .child(div().ui_body().child(t("welcome.markdown"))),
        )
        .child(
            Tab::new()
                .aria_label(t("welcome.html"))
                .child(div().ui_body().child(t("welcome.html"))),
        );

    let weak_toggle = weak.clone();
    let sidebar_toggle = SidebarToggleButton::new()
        .side(gpui_component::Side::Left)
        .collapsed(app.welcome_sidebar_collapsed)
        .accessibility_label(t(if app.welcome_sidebar_collapsed {
            "welcome.expandSidebar"
        } else {
            "welcome.collapseSidebar"
        }))
        .on_click(move |_, _, cx| {
            let _ = weak_toggle.update(cx, |this, cx| this.welcome_toggle_sidebar(cx));
        });
    main = main.child(
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(sidebar_toggle)
            .child(category_tabs)
            .child(div().flex_1())
            .child(search_box)
            .child(open_button),
    );

    if let Some(folder) = &app.welcome_folder {
        main = main.child(render_crumbs(app, folder, cx));
    }

    if rows.is_empty() {
        let source_has_files = match app.welcome_list {
            WelcomeList::Recent => !app.recents.is_empty(),
            WelcomeList::Pinned => !app.pinned_files.is_empty(),
        };
        let empty = if in_folder && app.welcome_entries_error.get() && query.trim().is_empty() {
            t("tree.error")
        } else if !query.trim().is_empty()
            || (!in_folder && app.welcome_category != WelcomeCategory::All && source_has_files)
        {
            t("welcome.noMatch")
        } else if in_folder {
            match app.welcome_category {
                WelcomeCategory::All => t("welcome.emptyFolder"),
                WelcomeCategory::Sheets => t("welcome.emptyFolderSheets"),
                WelcomeCategory::Markdown => t("welcome.emptyFolderMarkdown"),
                WelcomeCategory::Html => t("welcome.emptyFolderHtml"),
            }
        } else if app.welcome_list == WelcomeList::Pinned {
            t("welcome.noFavorites")
        } else {
            t("welcome.noRecent")
        };
        main = main.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .mt(px(8.0))
                .child(
                    div()
                        .py(px(48.0))
                        .flex()
                        .justify_center()
                        .ui_body()
                        .text_color(theme::muted_foreground())
                        .child(empty),
                ),
        );
    } else if app.welcome_view == WelcomeView::Details {
        // 详情视图：gpui-component DataTable（表头/列宽/虚拟滚动由组件负责）。
        let listed = app.welcome_folder.is_none();
        let data = table::TableSyncData {
            rows: rows
                .iter()
                .map(|row| table::TableRowData {
                    row: row.clone(),
                    pinned: app.pinned_files.contains(&row.path),
                    listed,
                })
                .collect(),
            selected: app.welcome_multi.clone(),
            active: app.welcome_selected.clone(),
            columns: app.welcome_columns,
            actions_width: {
                let sidebar_w = if app.welcome_sidebar_collapsed {
                    48.0
                } else {
                    app.welcome_sidebar_width
                };
                let table_w = (window.viewport_size().width.as_f32() - sidebar_w - 48.0).max(200.0);
                let used: f32 = app.welcome_columns.iter().sum();
                (table_w - used).max(88.0)
            },
            scale: app.welcome_scale,
            sort_key: Some(app.home_sort_key),
            sort_desc: app.home_sort_desc,
            sortable: !listed,
            rects: Some(app.welcome_row_rects.clone()),
        };
        table::sync_table(app, data, cx);
        main = main.child(
            div()
                .id("welcome-details")
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .mt(px(8.0))
                .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| {
                    if ev.modifiers.control {
                        let delta = ev.delta.pixel_delta(px(24.0)).y.as_f32();
                        let steps = if delta > 0.0 { 1 } else if delta < 0.0 { -1 } else { 0 };
                        if steps != 0 {
                            this.welcome_step_view(steps, cx);
                        }
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                        if ev.click_count == 1 {
                            this.welcome_blank_mouse_down(
                                ev.position.x.as_f32(),
                                ev.position.y.as_f32(),
                                ev.modifiers.control || ev.modifiers.platform,
                                cx,
                            );
                        }
                    }),
                )
                .child(table::render_table(app, cx)),
        );
    } else {
        let mut list = div()
            .id("welcome-list")
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .mt(px(8.0))
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| {
                if ev.modifiers.control {
                    let delta = ev.delta.pixel_delta(px(24.0)).y.as_f32();
                    let steps = if delta > 0.0 { 1 } else if delta < 0.0 { -1 } else { 0 };
                    if steps != 0 {
                        this.welcome_step_view(steps, cx);
                    }
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    if ev.click_count == 1 {
                        this.welcome_blank_mouse_down(
                            ev.position.x.as_f32(),
                            ev.position.y.as_f32(),
                            ev.modifiers.control || ev.modifiers.platform,
                            cx,
                        );
                    }
                }),
            );
        match app.welcome_view {
            WelcomeView::Details => {}
            WelcomeView::List => {
                let mut wrap = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_x(px(12.0))
                    .gap_y(px(2.0))
                    .pb(px(12.0));
                for (index, row) in rows.iter().enumerate() {
                    wrap = wrap.child(compact_row(index, row, app, cx));
                }
                list = list.child(wrap);
            }
            WelcomeView::Tiles => {
                let mut wrap = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(4.0))
                    .pb(px(12.0));
                for (index, row) in rows.iter().enumerate() {
                    wrap = wrap.child(tile_row(index, row, app, cx));
                }
                list = list.child(wrap);
            }
        }
        main = main.child(list);
    }
    if app.welcome_sidebar_collapsed {
        root.child(main)
    } else {
        // 展开侧栏与主区域交给 gpui-component ResizablePanelGroup：拖动分隔条改宽度，
        // 宽度写回 welcome_sidebar_width 并持久化；窗口缩放时侧栏保持宽度。
        let weak_resize = weak.clone();
        root.child(
            h_resizable("welcome-sidebar-resizable")
                .on_resize(move |state, _window, cx| {
                    let width = state
                        .read(cx)
                        .sizes()
                        .first()
                        .map(|size| size.as_f32())
                        .unwrap_or(0.0);
                    if width > 0.0 {
                        let _ = weak_resize
                            .update(cx, |this, cx| this.welcome_set_sidebar_width(width, cx));
                    }
                })
                .child(
                    resizable_panel()
                        .size(px(app.welcome_sidebar_width))
                        .size_range(px(180.0)..px(420.0))
                        .fixed()
                        .child(render_sidebar(app, window, cx)),
                )
                .child(resizable_panel().child(main)),
        )
    }
}

// ── 数据 ────────────────────────────────────────────────────────────────────

