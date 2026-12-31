//! 文件树视图：侧栏文件树/工作簿旁文件树/搜索树的渲染（行、展开、菜单、刷新）。
//! 行模型与虚拟滚动使用 gpui-component 的 Tree / TreeState / TreeItem / TreeEntry。

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FontWeight, KeyDownEvent, MouseButton,
    MouseDownEvent, SharedString, StyleRefinement, WeakEntity, Window, div, prelude::*, px,
    transparent_black,
};
use gpui_component::Sizable as _;
use gpui_component::Selectable as _;
use gpui_component::Icon;
use gpui_component::button::{Button as GpuiButton, ButtonVariants as _};
use gpui_component::input::Input;
use gpui_component::list::ListItem;
use gpui_component::tree::{TreeEntry, TreeItem, TreeState};

use crate::app::Peekpad;
use crate::home::entries::is_sheet_name;
use crate::home::tree::{
    SearchNode, TreeNode, prune_search_tree, tree_child_key, tree_root_label,
};
use crate::i18n::t;
use crate::theme::{self, TextTokens};
use crate::ui::icons::LucideIcon;
use crate::ui::menus::actions::TreeMenuKind;
use crate::ui::text_field::TextField;

const ROW_H: f32 = 32.0;

fn row_icon(name: &'static str, size: f32) -> AnyElement {
    Icon::new(LucideIcon(name))
        .size(px(size))
        .text_color(theme::muted_foreground())
        .into_any_element()
}

pub(super) fn tree_action(
    id: &'static str,
    icon_name: &'static str,
    listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let tip = match id {
        "tree-search" => "tree.search",
        "tree-close-search" => "search.close",
        "tree-refresh" => "tree.refresh",
        "tree-add-root" => "tree.addRoot",
        "tree-more" => "toolbar.more",
        _ => "",
    };
    let mut button = GpuiButton::new(id)
        .ghost()
        .xsmall()
        .icon(LucideIcon(icon_name))
        .text_color(theme::muted_foreground())
        .on_click(listener);
    if !tip.is_empty() {
        button = button.tooltip(t(tip));
    }
    button.into_any_element()
}

pub(super) fn tree_hint(text: &'static str) -> Div {
    div()
        .px(px(8.0))
        .py(px(4.0))
        .type_xs()
        .text_color(theme::muted_foreground())
        .child(t(text))
}

#[derive(Clone)]
enum RowKind {
    Folder {
        expanded: bool,
        can_expand: bool,
        search: bool,
    },
    File {
        search: bool,
        root_label: String,
        folder: String,
    },
    Loading,
    Error,
}

#[derive(Clone)]
struct RowMeta {
    path: PathBuf,
    display: String,
    location: String,
    alias_note: Option<String>,
    is_root: bool,
    is_file: bool,
    selected: bool,
    current: bool,
    is_renaming: bool,
    kind: RowKind,
}

struct TreeBuild {
    items: Vec<TreeItem>,
    metas: HashMap<SharedString, RowMeta>,
}

struct TreeBuilder<'a> {
    app: &'a Peekpad,
    workbook_mode: bool,
    metas: HashMap<SharedString, RowMeta>,
    next_id: usize,
}

impl<'a> TreeBuilder<'a> {
    fn fresh_id(&mut self) -> SharedString {
        let id: SharedString = format!("tree-item-{}", self.next_id).into();
        self.next_id += 1;
        id
    }

    fn push_meta(&mut self, id: &SharedString, meta: RowMeta) {
        self.metas.insert(id.clone(), meta);
    }

    fn loading_row(&mut self, parent: &Path) -> TreeItem {
        let id = self.fresh_id();
        let label: SharedString = t("tree.loading").into();
        self.push_meta(
            &id,
            RowMeta {
                path: parent.to_path_buf(),
                display: label.to_string(),
                location: String::new(),
                alias_note: None,
                is_root: false,
                is_file: false,
                selected: false,
                current: false,
                is_renaming: false,
                kind: RowKind::Loading,
            },
        );
        TreeItem::new(id, label).disabled(true)
    }

    fn error_row(&mut self, parent: &Path) -> TreeItem {
        let id = self.fresh_id();
        let label: SharedString = t("tree.error").into();
        self.push_meta(
            &id,
            RowMeta {
                path: parent.to_path_buf(),
                display: label.to_string(),
                location: String::new(),
                alias_note: None,
                is_root: false,
                is_file: false,
                selected: false,
                current: false,
                is_renaming: false,
                kind: RowKind::Error,
            },
        );
        TreeItem::new(id, label).disabled(true)
    }

    fn normal_folder(
        &mut self,
        path: &Path,
        is_root: bool,
        expanded_set: &HashSet<PathBuf>,
        nodes: &HashMap<PathBuf, TreeNode>,
    ) -> TreeItem {
        let id = self.fresh_id();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let display = if is_root {
            self.app.tree_root_display(path)
        } else {
            name
        };
        let alias_note = if is_root {
            let key = crate::views::excel::sheets::workbook_key(path);
            self.app.tree_names.get(&key).and_then(|alias| {
                let real = crate::ui::shell::file_name_of(path);
                if alias == &real {
                    return None;
                }
                let folder = path
                    .parent()
                    .and_then(|parent| parent.file_name())
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Some(if folder.is_empty() {
                    real
                } else {
                    format!("{real} · {folder}")
                })
            })
        } else {
            None
        };
        let expanded = expanded_set.contains(path);
        let selected = self.app.welcome_folder.as_deref() == Some(path);
        let current = self.app.active_doc().is_some_and(|doc| {
            crate::views::excel::sheets::workbook_key(&doc.path)
                == crate::views::excel::sheets::workbook_key(path)
        });
        let is_renaming = self.app.tree_renaming.as_deref() == Some(path);
        self.push_meta(
            &id,
            RowMeta {
                path: path.to_path_buf(),
                display: display.clone(),
                location: String::new(),
                alias_note,
                is_root,
                is_file: false,
                selected,
                current,
                is_renaming,
                kind: RowKind::Folder {
                    expanded,
                    can_expand: true,
                    search: false,
                },
            },
        );
        let mut item = TreeItem::new(id, display).folder(true).expanded(expanded);
        if !expanded {
            return item;
        }
        match nodes.get(path) {
            None | Some(TreeNode::Loading) => {
                item = item.child(self.loading_row(path));
            }
            Some(TreeNode::Error) => {
                item = item.child(self.error_row(path));
            }
            Some(TreeNode::Ready(entries)) => {
                for entry in entries.iter().filter(|entry| entry.is_dir) {
                    let child = self.normal_folder(&entry.path, false, expanded_set, nodes);
                    item = item.child(child);
                }
                if self.workbook_mode {
                    for entry in entries.iter().filter(|entry| !entry.is_dir) {
                        let fid = self.fresh_id();
                        self.push_meta(
                            &fid,
                            RowMeta {
                                path: entry.path.clone(),
                                display: entry.name.clone(),
                                location: String::new(),
                                alias_note: None,
                                is_root: false,
                                is_file: true,
                                selected: false,
                                current: false,
                                is_renaming: false,
                                kind: RowKind::File {
                                    search: false,
                                    root_label: String::new(),
                                    folder: String::new(),
                                },
                            },
                        );
                        item = item.child(TreeItem::new(fid, entry.name.clone()).folder(false));
                    }
                }
            }
        }
        item
    }

    fn search_folder(
        &mut self,
        key: &Path,
        node: &SearchNode,
        is_root: bool,
        folded: &HashSet<PathBuf>,
    ) -> TreeItem {
        let id = self.fresh_id();
        let hide_files = !self.workbook_mode;
        let display = if is_root {
            self.app.tree_root_display(key)
        } else {
            key.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let location = if is_root {
            key.parent()
                .map(|parent| parent.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            String::new()
        };
        let can_expand = !node.folders.is_empty() || (!hide_files && !node.files.is_empty());
        let expanded = !folded.contains(key);
        let selected = !is_root && self.app.welcome_folder.as_deref() == Some(key);
        self.push_meta(
            &id,
            RowMeta {
                path: key.to_path_buf(),
                display: display.clone(),
                location,
                alias_note: None,
                is_root,
                is_file: false,
                selected,
                current: false,
                is_renaming: false,
                kind: RowKind::Folder {
                    expanded,
                    can_expand,
                    search: true,
                },
            },
        );
        let mut item = TreeItem::new(id, display)
            .folder(true)
            .expanded(expanded && can_expand);
        if !(expanded && can_expand) {
            return item;
        }
        for (name, child) in &node.folders {
            let child_path = tree_child_key(key, name);
            let child_item = self.search_folder(&child_path, child, false, folded);
            item = item.child(child_item);
        }
        if !hide_files {
            for hit in &node.files {
                let fid = self.fresh_id();
                self.push_meta(
                    &fid,
                    RowMeta {
                        path: hit.path.clone(),
                        display: hit.name.clone(),
                        location: String::new(),
                        alias_note: None,
                        is_root: false,
                        is_file: true,
                        selected: false,
                        current: false,
                        is_renaming: false,
                        kind: RowKind::File {
                            search: true,
                            root_label: tree_root_label(&hit.root),
                            folder: hit.folder.clone(),
                        },
                    },
                );
                item = item.child(TreeItem::new(fid, hit.name.clone()).folder(false));
            }
        }
        item
    }
}

fn build_tree(app: &Peekpad, workbook_mode: bool, search_active: bool) -> TreeBuild {
    let mut builder = TreeBuilder {
        app,
        workbook_mode,
        metas: HashMap::new(),
        next_id: 0,
    };
    let items = if search_active {
        let tree = prune_search_tree(&app.tree_search_results);
        let mut items = Vec::new();
        for (root, node) in &tree {
            items.push(builder.search_folder(root, node, true, &app.tree_search_folded));
        }
        items
    } else {
        let nodes = app.tree_nodes.borrow();
        let mut items = Vec::new();
        for root in &app.tree_roots {
            items.push(builder.normal_folder(root, true, &app.tree_expanded, &nodes));
        }
        items
    };
    TreeBuild {
        items,
        metas: builder.metas,
    }
}

fn hash_tree_items(items: &[TreeItem], hasher: &mut DefaultHasher) {
    for item in items {
        item.id.hash(hasher);
        item.label.hash(hasher);
        item.is_folder().hash(hasher);
        item.is_expanded().hash(hasher);
        item.is_disabled().hash(hasher);
        item.children.len().hash(hasher);
        hash_tree_items(&item.children, hasher);
    }
}

fn row_shell(ix: usize, content: impl gpui::IntoElement) -> ListItem {
    ListItem::new(ix)
        .w_full()
        .h(px(ROW_H))
        .px(px(4.0))
        .py(px(0.0))
        .gap(px(0.0))
        .text_size(theme::ui_px(theme::BODY_SIZE))
        .line_height(theme::ui_px(theme::BODY_LINE))
        .child(content)
}

fn render_tree_row(
    ix: usize,
    depth: usize,
    meta: &RowMeta,
    workbook_mode: bool,
    weak: &WeakEntity<Peekpad>,
    rename_input: &Entity<TextField>,
) -> ListItem {
    let indent = 4.0 + depth as f32 * 12.0;
    if matches!(meta.kind, RowKind::Loading) {
        return row_shell(
            ix,
            div()
                .flex()
                .items_center()
                .w_full()
                .h(px(ROW_H))
                .pl(px(indent + 16.0))
                .pr(px(2.0))
                .text_size(theme::ui_px(theme::SECONDARY_SIZE))
                .line_height(theme::ui_px(theme::SECONDARY_LINE))
                .text_color(theme::muted_foreground())
                .child(t("tree.loading")),
        );
    }
    if matches!(meta.kind, RowKind::Error) {
        return row_shell(
            ix,
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .w_full()
                .h(px(ROW_H))
                .pl(px(indent + 16.0))
                .pr(px(2.0))
                .text_size(theme::ui_px(theme::SECONDARY_SIZE))
                .line_height(theme::ui_px(theme::SECONDARY_LINE))
                .text_color(theme::muted_foreground())
                .child(row_icon("circle-exclamation", 13.0))
                .child(t("tree.error")),
        );
    }

    let (is_search_folder, is_search_file, expanded, can_expand) = match &meta.kind {
        RowKind::Folder {
            expanded,
            can_expand,
            search,
        } => (*search, false, *expanded, *can_expand),
        RowKind::File { search, .. } => (false, *search, false, false),
        RowKind::Loading | RowKind::Error => unreachable!(),
    };
    let is_file = meta.is_file;
    let folder_icon = if is_file {
        if is_search_file || is_sheet_name(&meta.display) {
            "file-spreadsheet"
        } else {
            "file-text"
        }
    } else if expanded && can_expand && (!is_search_folder || can_expand) {
        if is_search_folder && !can_expand {
            "folder"
        } else {
            "folder-open"
        }
    } else {
        "folder"
    };
    let chevron = if expanded && can_expand {
        "chevron-down"
    } else {
        "chevron-right"
    };

    let chevron_el: AnyElement = if is_file || !can_expand {
        div().w(px(16.0)).flex_shrink_0().into_any_element()
    } else {
        let path_toggle = meta.path.clone();
        let weak_toggle = weak.clone();
        GpuiButton::new(("tree-toggle", ix))
            .ghost()
            .with_size(gpui_component::Size::XSmall)
            .w(px(16.0))
            .h(px(16.0))
            .p_0()
            .icon(LucideIcon(chevron))
            .text_color(theme::muted_foreground())
            .on_mouse_down(
                MouseButton::Left,
                move |_: &MouseDownEvent, _window: &mut Window, cx: &mut App| {
                    cx.stop_propagation();
                    let path = path_toggle.clone();
                    let _ = weak_toggle.update(cx, |this, cx| {
                        if is_search_folder {
                            this.tree_search_toggle_fold(&path, cx);
                        } else {
                            this.tree_toggle(&path, cx);
                        }
                    });
                },
            )
            .into_any_element()
    };

    let body: AnyElement = if meta.is_renaming && !is_file {
        div()
            .id(("tree-rename", ix))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(4.0))
            .h(px(ROW_H))
            .px(px(6.0))
            .on_mouse_down(
                MouseButton::Left,
                |_: &MouseDownEvent, _: &mut Window, cx: &mut App| {
                    cx.stop_propagation();
                },
            )
            .child(row_icon(folder_icon, 14.0))
            .child(div().flex_1().min_w_0().child(rename_input.clone()))
            .into_any_element()
    } else {
        let mut body = div()
            .id(("tree-row", ix))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(4.0))
            .h(px(ROW_H))
            .px(px(6.0))
            .text_size(theme::ui_px(if is_search_file {
                theme::SECONDARY_SIZE
            } else {
                theme::BODY_SIZE
            }));
        let weak_body = weak.clone();
        let path_body = meta.path.clone();
        if is_file {
            body = body.on_mouse_down(
                MouseButton::Left,
                move |_: &MouseDownEvent, window: &mut Window, cx: &mut App| {
                    cx.stop_propagation();
                    if let Ok(focus) =
                        weak_body.read_with(cx, |this, _| this.focus_handle.clone())
                    {
                        window.focus(&focus, cx);
                    }
                    let path = path_body.clone();
                    let _ = weak_body.update(cx, |this, cx| this.tree_open_file(path, cx));
                },
            );
        } else {
            let toggle_search = is_search_folder;
            body = body.on_mouse_down(
                MouseButton::Left,
                move |ev: &MouseDownEvent, window: &mut Window, cx: &mut App| {
                    cx.stop_propagation();
                    if let Ok(focus) =
                        weak_body.read_with(cx, |this, _| this.focus_handle.clone())
                    {
                        window.focus(&focus, cx);
                    }
                    let path = path_body.clone();
                    let double = ev.click_count >= 2;
                    let _ = weak_body.update(cx, |this, cx| {
                        if workbook_mode {
                            if toggle_search {
                                this.tree_search_toggle_fold(&path, cx);
                            } else {
                                this.tree_toggle(&path, cx);
                            }
                        } else if double {
                            if toggle_search {
                                this.tree_search_toggle_fold(&path, cx);
                            } else {
                                this.tree_toggle(&path, cx);
                            }
                        } else {
                            this.welcome_navigate(Some(path), cx);
                        }
                    });
                },
            );
        }
        body = body
            .child(row_icon(folder_icon, 14.0))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .whitespace_nowrap()
                    .child(meta.display.clone()),
            );
        if is_search_folder && meta.is_root && !meta.location.is_empty() {
            body = body.child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .whitespace_nowrap()
                    .text_size(theme::ui_px(11.0))
                    .text_color(theme::muted_foreground())
                    .child(meta.location.clone()),
            );
        } else if let Some(note) = &meta.alias_note {
            body = body.child(
                div()
                    .min_w_0()
                    .truncate()
                    .whitespace_nowrap()
                    .text_size(theme::ui_px(11.0))
                    .text_color(theme::muted_foreground())
                    .child(note.clone()),
            );
        }
        if is_search_file
            && let RowKind::File {
                root_label, folder, ..
            } = &meta.kind
        {
            body = body
                .child(div().flex_1())
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(theme::ui_px(11.0))
                        .text_color(theme::muted_foreground())
                        .child(format!("{root_label} {folder}")),
                );
        }
        body.into_any_element()
    };

    let weak_menu = weak.clone();
    let menu_path = meta.path.clone();
    let menu_kind = if is_file {
        TreeMenuKind::File
    } else if meta.is_root {
        TreeMenuKind::Root
    } else {
        TreeMenuKind::Folder
    };
    let mut line = div()
        .id(("tree-line", ix))
        .group("tree-line")
        .flex()
        .items_center()
        .w_full()
        .h(px(ROW_H))
        .rounded(px(theme::RADIUS_SM))
        .border_1()
        .border_color(transparent_black())
        .pl(px(indent))
        .pr(px(2.0))
        .on_mouse_down(
            MouseButton::Right,
            move |ev: &MouseDownEvent, window: &mut Window, cx: &mut App| {
                cx.stop_propagation();
                let vp = window.viewport_size();
                let (x, y) = (ev.position.x.as_f32(), ev.position.y.as_f32());
                let path = menu_path.clone();
                let _ = weak_menu.update(cx, |this, cx| {
                    this.open_tree_menu(
                        &path,
                        menu_kind,
                        x,
                        y,
                        (vp.width.as_f32(), vp.height.as_f32()),
                        cx,
                    );
                });
            },
        )
        .child(chevron_el)
        .child(body);

    if meta.is_root && !meta.is_renaming && !is_search_folder {
        let weak_remove = weak.clone();
        let path_remove = meta.path.clone();
        let remove = GpuiButton::new(("tree-remove-root", ix))
            .ghost()
            .with_size(gpui_component::Size::XSmall)
            .icon(LucideIcon("x"))
            .text_color(theme::muted_foreground())
            .on_mouse_down(
                MouseButton::Left,
                |_: &MouseDownEvent, _: &mut Window, cx: &mut App| {
                    cx.stop_propagation();
                },
            )
            .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                cx.stop_propagation();
                let path = path_remove.clone();
                let _ = weak_remove.update(cx, |this, cx| this.tree_remove_root(&path, cx));
            });
        line = line.child(
            div()
                .flex_shrink_0()
                .opacity(0.0)
                .group_hover("tree-line", |style| style.opacity(0.6))
                .child(remove),
        );
    }
    if meta.current {
        line = line.child(
            div()
                .flex_shrink_0()
                .mr(px(4.0))
                .size(px(6.0))
                .rounded_full()
                .bg(theme::foreground().alpha(0.5)),
        );
    }

    let line = if meta.selected {
        line.bg(theme::explorer_selection())
            .text_color(theme::foreground())
            .border_color(theme::explorer_selection_border())
    } else if meta.current {
        line.bg(theme::accent().alpha(0.6))
            .text_color(theme::foreground())
    } else {
        line.text_color(theme::foreground())
    };
    row_shell(ix, line)
}

/// gpui-component 的 `tree()` 外面套了一层 Scrollable，滚动条画在内容区里且被
/// Sidebar 的横向裁剪吃掉；这里直接用它的底层 `gpui_base::Tree` 渲染同一份
/// `TreeState`/`ListItem`，滚动条由侧栏外层右侧留白里的独立 Scrollbar 负责。
fn tree_view<R>(state: &Entity<TreeState>, render_item: R) -> impl gpui::IntoElement
where
    R: Fn(usize, &TreeEntry, bool, &mut Window, &mut App) -> ListItem + 'static,
{
    gpui_base::Tree::new(state)
        .item(move |ix, entry, entry_state, window, cx| {
            let selected = entry_state.is_selected();
            render_item(ix, entry, selected, window, cx)
                .disabled(entry.is_disabled())
                .selected(selected)
                .selected_neighbors(
                    entry_state.is_previous_selected(),
                    entry_state.is_next_selected(),
                )
                .secondary_selected(entry_state.is_right_clicked())
                .into_any_element()
        })
        .list_style(StyleRefinement::default().flex_grow_1().size_full())
        .relative()
        .size_full()
}

pub(crate) fn render_file_tree(
    app: &Peekpad,
    workbook_mode: bool,
    cx: &mut Context<Peekpad>,
) -> Div {
    // 已展开却尚未读取的文件夹（会话恢复后首次绘制等）：立刻显示“正在读取…”并后台读取。
    app.tree_ensure_loaded(cx);
    let mut col = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .border_t_1()
        .border_color(theme::border())
        .pt(px(4.0));

    let query = app.tree_search.read(cx).value().to_string();
    let mut header = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(4.0))
        .pl(px(8.0))
        .pr(px(4.0))
        .py(px(4.0));
    if app.tree_searching {
        let input = Input::new(&app.tree_search)
            .with_size(gpui_component::Size::Small)
            .w_full()
            .text_size(theme::ui_px(theme::BODY_SIZE))
            .line_height(theme::ui_px(theme::BODY_LINE))
            .prefix(row_icon("search", 12.0));
        header = header
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .on_key_down(cx.listener(
                        |this, ev: &KeyDownEvent, window, cx| {
                            if ev.keystroke.key == "escape" {
                                cx.stop_propagation();
                                this.tree_set_searching(false, window, cx);
                            }
                        },
                    ))
                    .child(input),
            )
            .child(tree_action(
                "tree-close-search",
                "x",
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.tree_set_searching(false, window, cx)
                }),
            ));
    } else {
        header = header
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(theme::ui_px(theme::AUX_SIZE))
                    .line_height(theme::ui_px(theme::AUX_LINE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::muted_foreground())
                    .child(t("tree.title")),
            )
            .child(tree_action(
                "tree-search",
                "search",
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.tree_set_searching(true, window, cx)
                }),
            ))
            .child(tree_action(
                "tree-refresh",
                "refresh",
                cx.listener(|this, _: &ClickEvent, _, cx| this.tree_refresh(cx)),
            ))
            .child(tree_action(
                "tree-add-root",
                "plus",
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.tree_add_root_dialog(window, cx)
                }),
            ))
            .child(tree_action(
                "tree-more",
                "ellipsis-vertical",
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.open_tree_more_menu(window, cx)
                }),
            ));
    }
    col = col.child(header);

    let search_active = app.tree_searching && !query.trim().is_empty();
    let build = build_tree(app, workbook_mode, search_active);
    let mut hasher = DefaultHasher::new();
    workbook_mode.hash(&mut hasher);
    search_active.hash(&mut hasher);
    hash_tree_items(&build.items, &mut hasher);
    let hash = hasher.finish();
    let state_is_empty = app.tree_state.read(cx).entry(0).is_none();
    let needs_sync = app.tree_sync_hash.get() != hash
        || build.items.is_empty() != state_is_empty;
    let TreeBuild { items, metas } = build;
    let metas = Rc::new(metas);
    if needs_sync {
        app.tree_sync_hash.set(hash);
        app.tree_state.update(cx, |state, cx| state.set_items(items, cx));
    }

    let show_hint = if search_active && app.tree_search_results.is_empty() {
        Some(if app.tree_search_busy {
            "tree.searching"
        } else {
            "welcome.noMatch"
        })
    } else if !search_active && app.tree_roots.is_empty() {
        Some("tree.empty")
    } else {
        None
    };
    if let Some(key) = show_hint {
        col = col.child(
            div()
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(tree_hint(key)),
        );
        return col;
    }

    if app.tree_locate_pending.get() {
        if let Some(active_path) = app.active_doc().map(|doc| doc.path.clone()) {
            let active = crate::views::excel::sheets::workbook_key(&active_path);
            let mut target: Option<usize> = None;
            let mut fallback: Option<(usize, usize)> = None;
            {
                let state = app.tree_state.read(cx);
                let mut ix = 0usize;
                while let Some(entry) = state.entry(ix) {
                    if let Some(meta) = metas.get(&entry.item().id)
                        && !meta.is_file
                        && !matches!(meta.kind, RowKind::Loading | RowKind::Error)
                    {
                        if crate::views::excel::sheets::workbook_key(&meta.path) == active {
                            target = Some(ix);
                            break;
                        }
                        if !workbook_mode && active_path.starts_with(&meta.path) {
                            let depth = entry.depth();
                            if fallback.map_or(true, |(best, _)| depth >= best) {
                                fallback = Some((depth, ix));
                            }
                        }
                    }
                    ix += 1;
                }
            }
            let target = target.or_else(|| fallback.map(|(_, ix)| ix));
            if let Some(index) = target {
                app.tree_scroll
                    .scroll_to_item(index, gpui::ScrollStrategy::Nearest);
                app.tree_locate_pending.set(false);
            }
        } else {
            app.tree_locate_pending.set(false);
        }
    }

    let weak = cx.entity().downgrade();
    let rename_input = app.tree_rename_input.clone();
    let metas_for_render = metas.clone();
    let tree_el = tree_view(&app.tree_state, move |ix, entry: &TreeEntry, _, _, _| {
        match metas_for_render.get(&entry.item().id).cloned() {
            Some(meta) => render_tree_row(ix, entry.depth(), &meta, workbook_mode, &weak, &rename_input),
            None => row_shell(ix, div().h(px(ROW_H))),
        }
    });
    col.child(
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(tree_el),
    )
}
