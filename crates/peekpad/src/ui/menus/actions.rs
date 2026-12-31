//! 各处右键菜单的条目构建与动作分发：文件标签、工作表标签/侧栏、文件树、首页文件行。

use std::path::Path;

use gpui::{ClipboardItem, Context, Window};

use crate::app::{OpenDoc, Peekpad};
use crate::i18n::{t, t_fmt};
use crate::ui::menus::popup::{
    check_item, entries_height, fit_entries_width, item, item_enabled, item_enabled_shortcut,
    item_shortcut, palette_submenu, place_context_menu, place_menu_above, separator, submenu,
    MenuAction, MenuEntry, MenuStyle, PopupMenuState, MENU_FRAME,
};
use crate::ui::{menus::sheet as sheet_menus, shell};
use crate::views::excel::sheets::relative_under_roots;
use peekpad_core::Document;

/// 文件树行的菜单类型。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TreeMenuKind {
    Root,
    Folder,
    /// 搜索结果里的工作簿（右键菜单同 SheetLens workbookMenu）。
    File,
}

impl Peekpad {
    fn show_popup_menu(
        &mut self,
        x: f32,
        y: f32,
        style: MenuStyle,
        entries: Vec<MenuEntry>,
        viewport: (f32, f32),
        cx: &mut Context<Self>,
    ) {
        let width = fit_entries_width(&entries, style, style.width);
        let height = MENU_FRAME + entries_height(&entries, style);
        let (left, top) = place_context_menu(x, y, width, height, viewport);
        self.popup_menu = Some(PopupMenuState {
            left,
            top,
            width,
            height,
            style,
            entries,
            submenu: None,
        });
        self.context_menu = None;
        self.mini_toolbar = None;
        self.font_menu_open = false;
        self.sheet_list_menu = None;
        self.palette = None;
        self.filter_popup = None;
        self.value_list = None;
        cx.notify();
    }

    fn copy_entries(
        path: &Path,
        include_name: bool,
        relative: Option<String>,
    ) -> Vec<MenuEntry> {
        let mut out = Vec::new();
        if include_name {
            out.push(item(
                "tree.copyName",
                None,
                MenuAction::CopyText {
                    text: shell::file_name_of(path),
                },
            ));
        }
        out.push(item(
            "tree.copyPath",
            None,
            MenuAction::CopyText {
                text: path.display().to_string(),
            },
        ));
        if let Some(relative) = relative {
            out.push(item(
                "tree.copyRelativePath",
                None,
                MenuAction::CopyText { text: relative },
            ));
        }
        out
    }

    fn open_with_entries(path: &Path, default_label: &'static str) -> Vec<MenuEntry> {
        let openers = shell::list_openers(path);
        let mut out: Vec<MenuEntry> = openers
            .into_iter()
            .map(|opener| {
                item(
                    opener.name,
                    None,
                    MenuAction::OpenWith {
                        path: path.to_path_buf(),
                        exe: Some(opener.exe),
                    },
                )
            })
            .collect();
        if !out.is_empty() {
            out.push(separator());
        }
        out.push(item(
            default_label,
            None,
            MenuAction::OpenWith {
                path: path.to_path_buf(),
                exe: None,
            },
        ));
        out
    }

    /// 顶部文件标签右键（SheetLens FileTabItem）。
    pub fn open_file_tab_menu(
        &mut self,
        path: &Path,
        x: f32,
        y: f32,
        viewport: (f32, f32),
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.docs.iter().position(|doc| doc.path == path) else {
            return;
        };
        let count = self.docs.len();
        let others = count.saturating_sub(1);
        let left_count = index;
        let right_count = count.saturating_sub(index + 1);
        let relative = relative_under_roots(&self.tree_roots, path);
        let style = MenuStyle::FILE_TAB;
        let entries = vec![
            item(
                "tabs.reload",
                Some("rotate-cw"),
                MenuAction::ReloadTab {
                    path: path.to_path_buf(),
                },
            ),
            item(
                "tree.openInNewWindow",
                Some("open-new-window"),
                MenuAction::OpenInNewWindow {
                    path: path.to_path_buf(),
                    close_tab: true,
                },
            ),
            separator(),
            submenu(
                "tree.openWith",
                Some("app-window"),
                true,
                Self::open_with_entries(path, "tabs.openDefault"),
                style,
                160.0,
            ),
            submenu(
                "tree.copy",
                Some("copy"),
                true,
                Self::copy_entries(path, true, relative),
                style,
                style.submenu_width,
            ),
            item(
                "tree.openLocation",
                Some("folder-open"),
                MenuAction::RevealPath {
                    path: path.to_path_buf(),
                },
            ),
            separator(),
            item(
                "tabs.closeThis",
                Some("x"),
                MenuAction::CloseTab {
                    path: path.to_path_buf(),
                },
            ),
            item_enabled(
                "tabs.closeOthers",
                Some("close-square"),
                others > 0,
                MenuAction::CloseOtherTabs {
                    keep: path.to_path_buf(),
                },
            ),
            item_enabled(
                "tabs.closeLeft",
                Some("panel-left-close"),
                left_count > 0,
                MenuAction::CloseTabsLeft {
                    path: path.to_path_buf(),
                },
            ),
            item_enabled(
                "tabs.closeRight",
                Some("panel-right-close"),
                right_count > 0,
                MenuAction::CloseTabsRight {
                    path: path.to_path_buf(),
                },
            ),
            separator(),
            item("tabs.closeAll", Some("close-circle"), MenuAction::CloseAllTabs),
        ];
        // 菜单高度按同一份条目算出来；占位避免未使用警告
        self.show_popup_menu(x, y, style, entries, viewport, cx);
    }

    /// 工作表标签右键（SheetLens TabColorMenu）：取消隐藏、隐藏、复制工作表名、标签颜色。
    pub fn open_sheet_tab_menu(
        &mut self,
        sheet: &str,
        x: f32,
        y: f32,
        viewport: (f32, f32),
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.active_doc() else {
            return;
        };
        let (Document::Excel(book), Some(state)) = (&doc.doc, doc.excel.as_ref()) else {
            return;
        };
        let book = book.borrow();
        let visible = state.visible_sheet_names(&book);
        let hidden_count = book
            .info
            .sheets
            .iter()
            .filter(|one| state.is_sheet_hidden(one))
            .count();
        let selected = state.selected_sheet_names(&book);
        let in_group = selected.iter().any(|one| one == sheet);
        let hide_disabled = visible.len()
            <= if in_group {
                selected.len()
            } else {
                1
            };
        let current = book
            .info
            .sheets
            .iter()
            .find(|one| one.name == sheet)
            .and_then(|one| state.sheet_color(one));
        let style = MenuStyle::SHEET_TAB;
        let entries = vec![
            item_enabled(
                "sheets.unhide",
                Some("eye"),
                hidden_count > 0,
                MenuAction::UnhideSheets,
            ),
            item_enabled(
                "sheets.hide",
                Some("eye-off"),
                !hide_disabled,
                MenuAction::HideSheet {
                    sheet: sheet.to_owned(),
                    tab_group: true,
                },
            ),
            separator(),
            item(
                "sheets.copyName",
                Some("copy"),
                MenuAction::CopyText {
                    text: sheet.to_owned(),
                },
            ),
            palette_submenu("sheets.tabColor", true, sheet.to_owned(), current),
        ];
        let width = fit_entries_width(&entries, style, style.width);
        let height = MENU_FRAME + entries_height(&entries, style);
        let (left, top) = place_menu_above(x, y, width, height, viewport);
        drop(book);
        self.popup_menu = Some(PopupMenuState {
            left,
            top,
            width,
            height,
            style,
            entries,
            submenu: None,
        });
        self.context_menu = None;
        self.mini_toolbar = None;
        self.font_menu_open = false;
        self.sheet_list_menu = None;
        self.palette = None;
        self.filter_popup = None;
        self.value_list = None;
        cx.notify();
    }

    /// 左侧工作表列表行的右键（SheetLens SheetList context menu）。
    pub fn open_sheet_sidebar_menu(
        &mut self,
        sheet: &str,
        x: f32,
        y: f32,
        viewport: (f32, f32),
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.active_doc() else {
            return;
        };
        let (Document::Excel(book), Some(state)) = (&doc.doc, doc.excel.as_ref()) else {
            return;
        };
        let book = book.borrow();
        let Some(info) = book.info.sheets.iter().find(|one| one.name == sheet) else {
            return;
        };
        let is_hidden = state.is_sheet_hidden(info);
        let hidden_count = book
            .info
            .sheets
            .iter()
            .filter(|one| state.is_sheet_hidden(one))
            .count();
        let visible_count = book.info.sheets.len().saturating_sub(hidden_count);
        let pinned = self
            .sheet_pins
            .get(&crate::views::excel::sheets::workbook_key(&doc.path))
            .is_some_and(|names| names.iter().any(|name| name == sheet));
        let style = MenuStyle::SHEET_LIST;
        let entries = vec![
            item_enabled(
                "sheets.unhideItem",
                Some("eye"),
                hidden_count > 0,
                MenuAction::UnhideSheets,
            ),
            item_enabled(
                "sheets.hideItem",
                Some("eye-off"),
                !is_hidden && visible_count > 1,
                MenuAction::HideSheet {
                    sheet: sheet.to_owned(),
                    tab_group: false,
                },
            ),
            separator(),
            item(
                "sheets.copyNameItem",
                Some("copy"),
                MenuAction::CopyText {
                    text: sheet.to_owned(),
                },
            ),
            palette_submenu(
                "sheets.tabColor",
                !is_hidden,
                sheet.to_owned(),
                state.sheet_color(info),
            ),
            separator(),
            item_enabled(
                if pinned { "sheets.unpinItem" } else { "sheets.pinItem" },
                Some(if pinned { "pin-off" } else { "pin" }),
                !is_hidden || pinned,
                MenuAction::ToggleSheetPin {
                    sheet: sheet.to_owned(),
                },
            ),
        ];
        drop(book);
        self.show_popup_menu(x, y, style, entries, viewport, cx);
    }

    fn fold_entries(&self, path: &Path, expanded: bool) -> Vec<MenuEntry> {
        vec![
            item(
                if expanded { "tree.collapse" } else { "tree.expand" },
                Some(if expanded { "chevron-up" } else { "chevron-down" }),
                MenuAction::ToggleTreeFolder {
                    path: path.to_path_buf(),
                },
            ),
            item(
                "tree.expandSubtree",
                Some("expand-subtree"),
                MenuAction::ExpandTreeSubtree {
                    path: path.to_path_buf(),
                },
            ),
            item(
                "tree.collapseSubtree",
                Some("collapse-subtree"),
                MenuAction::CollapseTreeSubtree {
                    path: path.to_path_buf(),
                },
            ),
        ]
    }

    /// 文件树行的右键菜单（SheetLens FileTreeRows + FileTreeMenus）：根目录、文件夹、搜索结果文件。
    pub fn open_tree_menu(
        &mut self,
        path: &Path,
        kind: TreeMenuKind,
        x: f32,
        y: f32,
        viewport: (f32, f32),
        cx: &mut Context<Self>,
    ) {
        let style = MenuStyle::TREE;
        let relative = || {
            relative_under_roots(&self.tree_roots, path)
                .unwrap_or_else(|| path.display().to_string())
        };
        let expanded = self.tree_expanded.contains(path);
        let entries = match kind {
            TreeMenuKind::Root => {
                let mut entries = vec![
                    item(
                        "tree.openInExplorer",
                        Some("folder-open"),
                        MenuAction::OpenInExplorer {
                            path: path.to_path_buf(),
                        },
                    ),
                    item(
                        "tree.refresh",
                        Some("rotate-cw"),
                        MenuAction::RefreshTreeFolder {
                            path: path.to_path_buf(),
                        },
                    ),
                    separator(),
                ];
                entries.extend(self.fold_entries(path, expanded));
                entries.push(separator());
                entries.push(submenu(
                    "tree.copy",
                    Some("copy"),
                    true,
                    Self::copy_entries(path, false, Some(relative())),
                    style,
                    style.submenu_width,
                ));
                entries.push(separator());
                entries.push(item(
                    "tree.rename",
                    Some("pencil"),
                    MenuAction::StartTreeRename {
                        path: path.to_path_buf(),
                    },
                ));
                entries.push(separator());
                entries.push(item(
                    "tree.removeRootItem",
                    Some("x"),
                    MenuAction::RemoveTreeRoot {
                        path: path.to_path_buf(),
                    },
                ));
                entries
            }
            TreeMenuKind::Folder => {
                let mut entries = vec![
                    item(
                        "tree.openInExplorer",
                        Some("folder-open"),
                        MenuAction::OpenInExplorer {
                            path: path.to_path_buf(),
                        },
                    ),
                    item(
                        "tree.refresh",
                        Some("rotate-cw"),
                        MenuAction::RefreshTreeFolder {
                            path: path.to_path_buf(),
                        },
                    ),
                    separator(),
                ];
                entries.extend(self.fold_entries(path, expanded));
                entries.push(separator());
                entries.push(submenu(
                    "tree.copy",
                    Some("copy"),
                    true,
                    Self::copy_entries(path, false, Some(relative())),
                    style,
                    style.submenu_width,
                ));
                entries
            }
            TreeMenuKind::File => {
                let parent = shell::parent_of(path);
                vec![
                    submenu(
                        "tree.openWith",
                        Some("app-window"),
                        true,
                        Self::open_with_entries(path, "tree.openWithDefault"),
                        style,
                        style.submenu_width,
                    ),
                    item(
                        "tree.openInNewWindow",
                        Some("open-new-window"),
                        MenuAction::OpenInNewWindow {
                            path: path.to_path_buf(),
                            close_tab: false,
                        },
                    ),
                    item(
                        "tree.refresh",
                        Some("rotate-cw"),
                        MenuAction::RefreshTreeFolder { path: parent },
                    ),
                    separator(),
                    item(
                        "tree.collapseParent",
                        Some("chevron-up"),
                        MenuAction::CollapseTreeParent {
                            path: path.to_path_buf(),
                        },
                    ),
                    separator(),
                    submenu(
                        "tree.copy",
                        Some("copy"),
                        true,
                        Self::copy_entries(path, true, Some(relative())),
                        style,
                        style.submenu_width,
                    ),
                    separator(),
                    item(
                        "tree.openLocation",
                        Some("folder-open"),
                        MenuAction::RevealPath {
                            path: path.to_path_buf(),
                        },
                    ),
                ]
            }
        };
        self.show_popup_menu(x, y, style, entries, viewport, cx);
    }

    /// 首页文件列表/图标行右键（SheetLens WelcomeFileRow）。
    pub fn open_welcome_row_menu(
        &mut self,
        path: &Path,
        is_dir: bool,
        listed: bool,
        x: f32,
        y: f32,
        viewport: (f32, f32),
        cx: &mut Context<Self>,
    ) {
        let style = MenuStyle::TREE;
        let relative = relative_under_roots(&self.tree_roots, path)
            .unwrap_or_else(|| path.display().to_string());
        let mut entries = vec![item(
            "toolbar.open",
            Some(if is_dir { "folder" } else { "file-spreadsheet" }),
            MenuAction::OpenWelcomeEntry {
                path: path.to_path_buf(),
                is_dir,
            },
        )];
        if !is_dir {
            entries.push(item(
                "tree.openInNewWindow",
                Some("open-new-window"),
                MenuAction::OpenInNewWindow {
                    path: path.to_path_buf(),
                    close_tab: false,
                },
            ));
        }
        if self.welcome_folder.is_some() {
            entries.push(item(
                "tree.refresh",
                Some("rotate-cw"),
                MenuAction::RefreshWelcome,
            ));
        }
        if !is_dir {
            entries.push(submenu(
                "tree.openWith",
                Some("app-window"),
                true,
                Self::open_with_entries(path, "tree.openWithDefault"),
                style,
                style.submenu_width,
            ));
        }
        entries.push(separator());
        entries.push(submenu(
            "tree.copy",
            Some("copy"),
            true,
            Self::copy_entries(path, !is_dir, Some(relative)),
            style,
            style.submenu_width,
        ));
        entries.push(item(
            "tree.openLocation",
            Some("folder-open"),
            MenuAction::RevealPath {
                path: path.to_path_buf(),
            },
        ));
        if !is_dir && listed {
            entries.push(separator());
            entries.push(item(
                t_fmt("toolbar.forget", &[&shell::file_name_of(path)]),
                Some("x"),
                MenuAction::ForgetWelcomeFile {
                    path: path.to_path_buf(),
                },
            ));
        }
        self.show_popup_menu(x, y, style, entries, viewport, cx);
    }

    /// 左上角应用菜单（SheetLens AppMenu）：文件（打开/最近文件/关闭）、视图（文件树/工作表列表/工作表标签）、帮助（快捷键）。
    /// 开始选项卡“排序和筛选”分组菜单（排序占位 + 筛选开关）。
    pub fn open_sort_filter_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let vp = window.viewport_size();
        let mouse = window.mouse_position();
        let style = MenuStyle {
            width: 168.0,
            compact: true,
            icon_px: 16.0,
            submenu_width: 168.0,
        };
        let filter_on = self
            .active_doc()
            .and_then(|doc| doc.excel.as_ref())
            .and_then(|state| {
                state
                    .metrics
                    .as_ref()
                    .and_then(|m| state.effective_auto_filter(m))
            })
            .is_some();
        let entries = vec![
            item_enabled("ribbon.sortAsc", Some("arrow-up"), false, MenuAction::ToggleFilter),
            item_enabled("ribbon.sortDesc", Some("arrow-down"), false, MenuAction::ToggleFilter),
            separator(),
            item(
                if filter_on { "ribbon.clearFilter" } else { "ribbon.filter" },
                Some("funnel"),
                MenuAction::ToggleFilter,
            ),
        ];
        self.show_popup_menu(
            mouse.x.as_f32(),
            mouse.y.as_f32() + 6.0,
            style,
            entries,
            (vp.width.as_f32(), vp.height.as_f32()),
            cx,
        );
    }

    /// 开始选项卡“查找和选择”分组菜单（查找 / 定位）。
    pub fn open_find_select_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let vp = window.viewport_size();
        let mouse = window.mouse_position();
        let style = MenuStyle {
            width: 168.0,
            compact: true,
            icon_px: 16.0,
            submenu_width: 168.0,
        };
        let entries = vec![
            item("ribbon.find", Some("search"), MenuAction::OpenFind),
            item("ribbon.goTo", Some("locate"), MenuAction::OpenGoTo),
        ];
        self.show_popup_menu(
            mouse.x.as_f32(),
            mouse.y.as_f32() + 6.0,
            style,
            entries,
            (vp.width.as_f32(), vp.height.as_f32()),
            cx,
        );
    }

    /// 文件树头部“⋯”菜单：全部展开 / 全部折叠 / 自动定位（SheetLens FileTree）。
    pub fn open_tree_more_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let vp = window.viewport_size();
        let mouse = window.mouse_position();
        let style = MenuStyle {
            width: 168.0,
            compact: true,
            icon_px: 16.0,
            submenu_width: 168.0,
        };
        let entries = vec![
            item("tree.expandAll", Some("chevrons-up-down"), MenuAction::ExpandTreeAll),
            item("tree.collapseAll", Some("chevron-up"), MenuAction::CollapseTreeAll),
            separator(),
            check_item(
                "tree.autoLocate",
                Some("crosshair"),
                self.tree_auto_locate,
                true,
                None,
                MenuAction::ToggleTreeAutoLocate,
            ),
        ];
        self.show_popup_menu(
            mouse.x.as_f32(),
            mouse.y.as_f32() + 6.0,
            style,
            entries,
            (vp.width.as_f32(), vp.height.as_f32()),
            cx,
        );
    }

    /// 数据选项卡“组合”按钮的下拉菜单（组合行 / 组合列 / 取消组合）。
    pub fn open_outline_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let vp = window.viewport_size();
        let mouse = window.mouse_position();
        let style = MenuStyle {
            width: 152.0,
            compact: true,
            icon_px: 16.0,
            submenu_width: 152.0,
        };
        let entries = vec![
            item("ribbon.groupRows", Some("rows-3"), MenuAction::OutlineGroupRows),
            item("ribbon.groupCols", Some("columns-3"), MenuAction::OutlineGroupCols),
            separator(),
            item("ribbon.ungroup", Some("ungroup"), MenuAction::OutlineUngroup),
        ];
        self.show_popup_menu(
            mouse.x.as_f32(),
            mouse.y.as_f32() + 6.0,
            style,
            entries,
            (vp.width.as_f32(), vp.height.as_f32()),
            cx,
        );
    }

    /// 视图选项卡“显示比例”下拉菜单（50%–200% 预设）。
    pub fn open_zoom_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let vp = window.viewport_size();
        let mouse = window.mouse_position();
        let style = MenuStyle {
            width: 104.0,
            compact: true,
            icon_px: 16.0,
            submenu_width: 104.0,
        };
        let entries = [50u32, 75, 100, 125, 150, 200]
            .into_iter()
            .map(|pct| item(format!("{pct}%"), None, MenuAction::SetZoom(pct)))
            .collect();
        self.show_popup_menu(
            mouse.x.as_f32(),
            mouse.y.as_f32() + 6.0,
            style,
            entries,
            (vp.width.as_f32(), vp.height.as_f32()),
            cx,
        );
    }

    pub fn open_app_menu(
        &mut self,
        x: f32,
        y: f32,
        viewport: (f32, f32),
        cx: &mut Context<Self>,
    ) {
        let style = MenuStyle {
            width: 160.0,
            compact: true,
            icon_px: 16.0,
            submenu_width: 176.0,
        };
        let has_workbook = self.active_doc().is_some();
        let mut file_entries = vec![item_shortcut(
            "toolbar.open",
            Some("folder-open"),
            "Ctrl+O",
            MenuAction::OpenDialog,
        )];
        let recents: Vec<std::path::PathBuf> = self.recents.clone();
        if !recents.is_empty() {
            file_entries.push(separator());
            for path in recents.iter().take(10) {
                let name = shell::file_name_of(path);
                file_entries.push(item(
                    name,
                    None,
                    MenuAction::OpenRecent { path: path.clone() },
                ));
            }
            if recents.len() > 10 {
                let more: Vec<MenuEntry> = recents
                    .iter()
                    .skip(10)
                    .map(|path| {
                        item(
                            shell::file_name_of(path),
                            None,
                            MenuAction::OpenRecent { path: path.clone() },
                        )
                    })
                    .collect();
                file_entries.push(submenu("toolbar.more", None, true, more, style, 208.0));
            }
            file_entries.push(separator());
            file_entries.push(item(
                "toolbar.clearRecent",
                None,
                MenuAction::ClearRecents,
            ));
        }
        file_entries.push(separator());
        file_entries.push(item_enabled_shortcut(
            "toolbar.close",
            None,
            "Ctrl+W",
            has_workbook,
            MenuAction::CloseActiveTab,
        ));
        let view_entries = vec![
            check_item(
                "tree.title",
                Some("folder-tree"),
                self.show_file_tree,
                has_workbook,
                Some("Ctrl+Shift+E"),
                MenuAction::ToggleFileTree,
            ),
            check_item(
                "toolbar.sheetList",
                Some("panel-left"),
                self.show_sheet_list,
                has_workbook,
                None,
                MenuAction::ToggleSheetList,
            ),
            check_item(
                "toolbar.sheetTabs",
                Some("panel-bottom"),
                self.show_sheet_tabs,
                has_workbook,
                None,
                MenuAction::ToggleSheetTabs,
            ),
        ];
        let help_entries = vec![item(
            "shortcuts.title",
            Some("keyboard"),
            MenuAction::ShowShortcuts,
        )];
        let entries = vec![
            submenu("toolbar.file", Some("file"), true, file_entries, style, 208.0),
            submenu("toolbar.view", Some("eye"), true, view_entries, style, 176.0),
            submenu("toolbar.help", Some("circle-help"), true, help_entries, style, 176.0),
        ];
        self.show_popup_menu(x, y, style, entries, viewport, cx);
    }

    /// 执行菜单项的动作。`menu_rect` 供“取消隐藏”对话框贴在菜单原位。
    pub(crate) fn perform_menu_action(
        &mut self,
        action: MenuAction,
        menu_rect: Option<(f32, f32, f32, f32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            MenuAction::ReloadTab { path } => self.reload_tab_path(&path, cx),
            MenuAction::OpenInNewWindow { path, close_tab } => {
                self.open_in_new_window(&path, close_tab, window, cx);
            }
            MenuAction::OpenWith { path, exe } => {
                let result = match exe.as_deref() {
                    Some(exe) => shell::open_with(&path, exe),
                    None => shell::open_default(&path),
                };
                if result.is_err() {
                    self.error = Some(t("toast.openFailed"));
                    self.show_toast(t("toast.openFailed"), true, cx);
                }
            }
            MenuAction::CopyText { text } => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.show_toast(t("toast.copied"), false, cx);
            }
            MenuAction::RevealPath { path } => {
                if shell::reveal_in_explorer(&path).is_err() {
                    self.error = Some(t("toast.openFailed"));
                    self.show_toast(t("toast.openFailed"), true, cx);
                }
            }
            MenuAction::OpenInExplorer { path } => {
                if shell::open_in_explorer(&path).is_err() {
                    self.error = Some(t("toast.openFailed"));
                    self.show_toast(t("toast.openFailed"), true, cx);
                }
            }
            MenuAction::CloseTab { path } => {
                self.close_tabs_by_paths(&[path], None, cx);
            }
            MenuAction::CloseOtherTabs { keep } => {
                let others: Vec<std::path::PathBuf> = self
                    .docs
                    .iter()
                    .filter(|doc| doc.path != keep)
                    .map(|doc| doc.path.clone())
                    .collect();
                self.close_tabs_by_paths(&others, Some(&keep), cx);
            }
            MenuAction::CloseTabsLeft { path } => {
                let left: Vec<std::path::PathBuf> = self
                    .docs
                    .iter()
                    .take_while(|doc| doc.path != path)
                    .map(|doc| doc.path.clone())
                    .collect();
                self.close_tabs_by_paths(&left, Some(&path), cx);
            }
            MenuAction::CloseTabsRight { path } => {
                let mut right = Vec::new();
                let mut after = false;
                for doc in &self.docs {
                    if after {
                        right.push(doc.path.clone());
                    } else if doc.path == path {
                        after = true;
                    }
                }
                self.close_tabs_by_paths(&right, Some(&path), cx);
            }
            MenuAction::CloseAllTabs => {
                let all: Vec<std::path::PathBuf> =
                    self.docs.iter().map(|doc| doc.path.clone()).collect();
                self.close_tabs_by_paths(&all, None, cx);
            }
            MenuAction::HideSheet { sheet, tab_group } => {
                self.hide_sheet_action(&sheet, tab_group, cx);
            }
            MenuAction::UnhideSheets => {
                let viewport = window.viewport_size();
                let vp_h = viewport.height.as_f32();
                let anchor = menu_rect.map(|(left, top, _, height)| {
                    (left, vp_h - (top + height))
                });
                let hidden: Vec<String> = self
                    .active_doc()
                    .and_then(|doc| {
                        let (Document::Excel(book), Some(state)) =
                            (&doc.doc, doc.excel.as_ref())
                        else {
                            return None;
                        };
                        let book = book.borrow();
                        Some(
                            book.info
                                .sheets
                                .iter()
                                .filter(|sheet| state.is_sheet_hidden(sheet))
                                .map(|sheet| sheet.name.clone())
                                .collect(),
                        )
                    })
                    .unwrap_or_default();
                self.unhide_filter.update(cx, |field, cx| field.clear(cx));
                let picked = hidden.last().cloned().into_iter().collect();
                self.unhide_dialog = Some(sheet_menus::UnhideDialogState {
                    anchor,
                    picked,
                    shift_anchor: None,
                });
                let handle = self.unhide_filter.read(cx).focus_handle.clone();
                window.focus(&handle, cx);
            }
            MenuAction::SetTabColor { sheet, color } => {
                self.apply_tab_color(&sheet, color, cx);
            }
            MenuAction::ToggleSheetPin { sheet } => {
                self.toggle_sheet_pin(&sheet, cx);
            }
            MenuAction::OpenWelcomeEntry { path, is_dir } => {
                self.welcome_open_entry(path, is_dir, cx);
            }
            MenuAction::RefreshWelcome => {
                cx.notify();
            }
            MenuAction::ForgetWelcomeFile { path } => {
                self.welcome_forget(&path, cx);
            }
            MenuAction::ToggleTreeFolder { path } => self.tree_toggle(&path, cx),
            MenuAction::ExpandTreeSubtree { path } => self.tree_expand_subtree(&path, cx),
            MenuAction::CollapseTreeSubtree { path } => self.tree_collapse_subtree(&path, cx),
            MenuAction::CollapseTreeParent { path } => {
                let parent = shell::parent_of(&path);
                if self.tree_expanded.remove(&parent) {
                    self.save_session();
                }
                cx.notify();
            }
            MenuAction::RefreshTreeFolder { path } => {
                // 重新读取该文件夹及其下已展开的文件夹（不折叠树）；搜索状态下一并重扫查询
                self.tree_refresh_folder(&path, cx);
            }
            MenuAction::RemoveTreeRoot { path } => self.tree_remove_root(&path, cx),
            MenuAction::StartTreeRename { path } => {
                let key = crate::views::excel::sheets::workbook_key(&path);
                let alias = self.tree_names.get(&key).cloned().unwrap_or_default();
                let placeholder = shell::file_name_of(&path);
                self.tree_rename_input.update(cx, |field, cx| {
                    field.placeholder = placeholder.into();
                    field.set_value(alias, cx);
                });
                let handle = self.tree_rename_input.read(cx).focus_handle.clone();
                window.focus(&handle, cx);
                self.tree_renaming = Some(path);
            }
            MenuAction::OpenDialog => self.open_dialog(window, cx),
            MenuAction::OpenRecent { path } => self.open_path(path, cx),
            MenuAction::ClearRecents => self.clear_recents(cx),
            MenuAction::CloseActiveTab => {
                if let Some(index) = self.active {
                    self.close_tab(index, cx);
                }
            }
            MenuAction::ToggleFileTree => {
                self.show_file_tree = !self.show_file_tree;
                self.save_session();
            }
            MenuAction::ToggleSheetList => self.toggle_sheet_list(cx),
            MenuAction::ToggleSheetTabs => self.toggle_sheet_tabs(cx),
            MenuAction::ShowShortcuts => self.open_shortcuts(window, cx),
            MenuAction::OutlineGroupRows => self.apply_outline_command("rows", cx),
            MenuAction::OutlineGroupCols => self.apply_outline_command("cols", cx),
            MenuAction::OutlineUngroup => self.apply_outline_command("ungroup", cx),
            MenuAction::SetZoom(pct) => self.zoom_to_percent(pct, cx),
            MenuAction::ExpandTreeAll => self.tree_expand_all(cx),
            MenuAction::CollapseTreeAll => self.tree_collapse_all(cx),
            MenuAction::ToggleTreeAutoLocate => self.tree_toggle_auto_locate(cx),
            MenuAction::ToggleFilter => self.toggle_filter(cx),
            MenuAction::OpenFind => self.open_find(window, cx),
            MenuAction::OpenGoTo => self.open_goto(window, cx),
        }
        cx.notify();
    }

    pub(crate) fn commit_tree_rename(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.tree_renaming.take() else {
            return;
        };
        let text = self.tree_rename_input.read(cx).text();
        let key = crate::views::excel::sheets::workbook_key(&path);
        let name = text.trim();
        if name.is_empty() {
            self.tree_names.remove(&key);
        } else {
            self.tree_names.insert(key, name.to_owned());
        }
        self.save_session();
        self.refocus_pending = true;
        cx.notify();
    }

    pub(crate) fn cancel_tree_rename(&mut self, cx: &mut Context<Self>) {
        if self.tree_renaming.take().is_some() {
            self.refocus_pending = true;
            cx.notify();
        }
    }

    /// 树里某个根目录的显示名（重命名覆盖，否则目录名）。
    pub fn tree_root_display(&self, path: &Path) -> String {
        let key = crate::views::excel::sheets::workbook_key(path);
        self.tree_names
            .get(&key)
            .cloned()
            .unwrap_or_else(|| shell::file_name_of(path))
    }

    /// 刷新文件标签：从磁盘重新读取并重置该标签的会话状态（SheetLens reloadTab）。
    pub(crate) fn reload_tab_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(index) = self.docs.iter().position(|doc| doc.path == path) else {
            return;
        };
        match peekpad_core::open(path) {
            Ok(doc) => {
                // Store 里同一工作簿替换为新的解析结果（保留所有者集合）；
                // 重读后不再是工作簿时释放本窗口原来的所有权。
                match &doc {
                    Document::Excel(book) => {
                        cx.global_mut::<crate::store::SharedStore>()
                            .replace(path, self.window_id, book.clone());
                    }
                    _ => {
                        cx.global_mut::<crate::store::SharedStore>()
                            .close(path, self.window_id);
                    }
                }
                let name = shell::file_name_of(path);
                let excel = match &doc {
                    Document::Excel(book) => {
                        Some(crate::views::excel::ExcelState::new(&book.borrow()))
                    }
                    _ => None,
                };
                let pdf = match &doc {
                    Document::Pdf(_) => Some(crate::views::pdf::PdfState::default()),
                    _ => None,
                };
                let image = match &doc {
                    Document::Image(_) => Some(crate::views::image::ImageState::default()),
                    _ => None,
                };
                self.docs[index] = OpenDoc {
                    path: path.to_path_buf(),
                    name,
                    doc,
                    excel,
                    pdf,
                    image,
                };
                self.error = None;
            }
            Err(err) => {
                // 同 SheetLens：出错走错误横幅，原标签保持不动
                self.error = Some(format!("{} — {err}", path.display()));
            }
        }
        cx.notify();
    }

    /// 关闭若干标签（按路径）；`activate` 是关闭后要保留为当前的标签（若仍在）。
    pub fn close_tabs_by_paths(
        &mut self,
        paths: &[std::path::PathBuf],
        activate: Option<&Path>,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let gone: std::collections::HashSet<&std::path::Path> =
            paths.iter().map(|path| path.as_path()).collect();
        let active_path = self.active_doc().map(|doc| doc.path.clone());
        for path in paths {
            self.forget_history_path(path);
        }
        if active_path
            .as_deref()
            .is_some_and(|path| gone.contains(path))
        {
            self.reset_cell_editor(true, cx);
        }
        let removed: Vec<std::path::PathBuf> = self
            .docs
            .iter()
            .filter(|doc| gone.contains(doc.path.as_path()))
            .map(|doc| doc.path.clone())
            .collect();
        self.docs.retain(|doc| !gone.contains(doc.path.as_path()));
        for path in &removed {
            cx.global_mut::<crate::store::SharedStore>()
                .close(path, self.window_id);
        }
        if removed.is_empty() {
            return;
        }
        if let Some(activate) = activate {
            if let Some(index) = self.docs.iter().position(|doc| doc.path == activate) {
                self.active = Some(index);
                cx.notify();
                return;
            }
        }
        if let Some(active_path) = active_path {
            if !gone.contains(active_path.as_path()) {
                if let Some(index) = self.docs.iter().position(|doc| doc.path == active_path) {
                    self.active = Some(index);
                    cx.notify();
                    return;
                }
            }
        }
        // 当前标签被关掉了：SheetLens 落到剩下的最后一个标签
        self.active = if self.docs.is_empty() {
            None
        } else {
            Some(self.docs.len() - 1)
        };
        cx.notify();
    }

    /// 菜单打开时的键盘处理：Esc 关闭（先关子菜单），字母匹配 `&` 加速键。
    pub(crate) fn handle_popup_menu_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(menu) = self.popup_menu.as_mut() else {
            return false;
        };
        if key == "escape" {
            if menu.submenu.take().is_some() {
                cx.notify();
            } else {
                self.popup_menu = None;
                cx.notify();
            }
            return true;
        }
        if menu.submenu.is_some() {
            return true;
        }
        if let Some(action) = menu.accelerator_action(key) {
            let rect = menu.rect();
            self.popup_menu = None;
            self.perform_menu_action(action, Some(rect), window, cx);
            cx.notify();
            return true;
        }
        true
    }
}

