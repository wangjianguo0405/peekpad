//! 首页文件列表：详情表头、详情/紧凑列表/图标三种行渲染与行内选择/打开/右键交互。

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, MouseButton, MouseDownEvent, WeakEntity, Window,
    canvas, div, prelude::*, px,
};
use gpui_component::Icon;
use gpui_component::Selectable as _;
use gpui_component::Sizable as _;
use gpui_component::button::{Button as GpuiButton, ButtonVariants as _};
use gpui_component::list::ListItem;

use crate::app::Peekpad;
use crate::theme;
use crate::ui::icons::LucideIcon;
use crate::i18n::t;

use crate::home::entries::{EntryRow, is_html_name, is_markdown_name, is_sheet_name};
pub(super) fn welcome_row_selected(app: &Peekpad, path: &Path) -> bool {
    app.welcome_multi.contains(path)
        || app.welcome_selected.as_deref() == Some(path)
}

/// 视图密度档位（小/中/大）：(纵向内边距, 图标尺寸, 字号, 间距)，随界面字号等比缩放。
/// 按缩放档位取视图密度：(纵向内边距, 图标尺寸, 字号, 间距)。
pub(super) fn welcome_density_for(scale: u8) -> (f32, f32, f32, f32) {
    let (py, glyph, text, gap) = match scale {
        0 => (2.0, 14.0, 12.0, 6.0),
        2 => (6.0, 20.0, 14.0, 10.0),
        _ => (4.0, 16.0, 13.0, 8.0),
    };
    let factor = theme::ui_scale();
    (py * factor, glyph * factor, text * factor, gap * factor)
}

pub(super) fn welcome_density(app: &Peekpad) -> (f32, f32, f32, f32) {
    welcome_density_for(app.welcome_scale)
}

pub(super) fn row_capture(
    path: PathBuf,
    rects: Rc<RefCell<Vec<(PathBuf, f32, f32, f32, f32)>>>,
) -> AnyElement {
    canvas(
        move |bounds, _window, _cx| {
            rects.borrow_mut().push((
                path.clone(),
                bounds.origin.x.as_f32(),
                bounds.origin.y.as_f32(),
                bounds.size.width.as_f32(),
                bounds.size.height.as_f32(),
            ));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

/// 首页文件行图标按格式区分（通用视图用中性灰色，不铺 Excel 绿）。
pub(super) fn file_icon_name(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    if is_sheet_name(name) {
        "file-spreadsheet"
    } else if is_markdown_name(name) || is_html_name(name) || lower.ends_with(".pdf") {
        "file-text"
    } else if [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp"]
        .iter()
        .any(|ext| lower.ends_with(ext))
    {
        "image"
    } else {
        "file"
    }
}

pub(super) fn glyph_for(row: &EntryRow, size: f32) -> AnyElement {
    let name = if row.is_dir {
        "folder"
    } else {
        file_icon_name(&row.name)
    };
    Icon::new(LucideIcon(name))
        .size(px(size))
        .text_color(theme::muted_foreground())
        .into_any_element()
}

pub(super) fn name_color(row: &EntryRow) -> gpui::Rgba {
    if row.missing {
        theme::muted_foreground()
    } else {
        theme::foreground()
    }
}

/// 行内操作按钮：星标（收藏/取消）、从最近/收藏移除、更多菜单；详情表与列表/图标视图共用。
pub(super) fn row_action_buttons(
    index: usize,
    row: &EntryRow,
    pinned: bool,
    listed: bool,
    weak: WeakEntity<Peekpad>,
) -> Div {
    let mut actions = div()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(4.0))
        .flex_shrink_0();
    if !row.is_dir {
        let weak_pin = weak.clone();
        let pin_path = row.path.clone();
        let (star_icon, star_color) = if pinned {
            ("star-filled", theme::favorite_star())
        } else {
            ("star", theme::muted_foreground())
        };
        actions = actions.child(
            GpuiButton::new(("welcome-pin", index))
                .ghost()
                .xsmall()
                .icon(LucideIcon(star_icon))
                .text_color(star_color)
                .on_mouse_down(
                    MouseButton::Left,
                    |_: &MouseDownEvent, _: &mut Window, cx: &mut App| {
                        cx.stop_propagation();
                    },
                )
                .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    cx.stop_propagation();
                    let _ = weak_pin.update(cx, |this, cx| {
                        this.welcome_toggle_pin(&pin_path, cx);
                    });
                }),
        );
    }
    if !row.is_dir && listed {
        let weak_forget = weak.clone();
        let forget_path = row.path.clone();
        actions = actions.child(
            GpuiButton::new(("welcome-forget", index))
                .ghost()
                .xsmall()
                .icon(LucideIcon("trash"))
                .text_color(theme::muted_foreground())
                .on_mouse_down(
                    MouseButton::Left,
                    |_: &MouseDownEvent, _: &mut Window, cx: &mut App| {
                        cx.stop_propagation();
                    },
                )
                .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    cx.stop_propagation();
                    let _ = weak_forget.update(cx, |this, cx| {
                        this.welcome_forget(&forget_path, cx);
                    });
                }),
        );
    }
    let weak_more = weak;
    let path_more = row.path.clone();
    let is_dir = row.is_dir;
    actions.child(
        GpuiButton::new(("welcome-more", index))
            .ghost()
            .xsmall()
            .icon(LucideIcon("ellipsis"))
            .tooltip(t("toolbar.more"))
            .text_color(theme::muted_foreground())
            .on_mouse_down(
                MouseButton::Left,
                move |ev: &MouseDownEvent, window: &mut Window, cx: &mut App| {
                    cx.stop_propagation();
                    let vp = window.viewport_size();
                    let (x, y) = (ev.position.x.as_f32(), ev.position.y.as_f32());
                    let _ = weak_more.update(cx, |this, cx| {
                        this.welcome_collapsed = None;
                        if !welcome_row_selected(this, &path_more) {
                            this.welcome_select(path_more.clone(), cx);
                        }
                        let listed = this.welcome_folder.is_none();
                        this.open_welcome_row_menu(
                            &path_more,
                            is_dir,
                            listed,
                            x,
                            y,
                            (vp.width.as_f32(), vp.height.as_f32()),
                            cx,
                        );
                    });
                },
            ),
    )
}

fn row_context_listener(
    row: &EntryRow,
    cx: &mut Context<Peekpad>,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    let path = row.path.clone();
    let is_dir = row.is_dir;
    cx.listener(move |this: &mut Peekpad, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Peekpad>| {
        cx.stop_propagation();
        this.welcome_collapsed = None;
        if !welcome_row_selected(this, &path) {
            this.welcome_select(path.clone(), cx);
        }
        let vp = window.viewport_size();
        let listed = this.welcome_folder.is_none();
        this.open_welcome_row_menu(
            &path,
            is_dir,
            listed,
            ev.position.x.as_f32(),
            ev.position.y.as_f32(),
            (vp.width.as_f32(), vp.height.as_f32()),
            cx,
        );
    })
}

fn row_open_listener(
    row: &EntryRow,
    cx: &mut Context<Peekpad>,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    let path_open = row.path.clone();
    let path_select = row.path.clone();
    let path_toggle = row.path.clone();
    let path_extend = row.path.clone();
    let is_dir = row.is_dir;
    cx.listener(move |this: &mut Peekpad, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Peekpad>| {
        window.focus(&this.focus_handle, cx);
        if ev.click_count >= 2 {
            this.welcome_open_row_or_selection(path_open.clone(), is_dir, cx);
        } else if ev.modifiers.control || ev.modifiers.platform {
            this.welcome_toggle_multi(path_toggle.clone(), cx);
        } else if ev.modifiers.shift {
            this.welcome_extend_multi(path_extend.clone(), cx);
        } else {
            this.welcome_select(path_select.clone(), cx);
        }
    })
}

pub(super) fn compact_row(index: usize, row: &EntryRow, app: &Peekpad, cx: &mut Context<Peekpad>) -> AnyElement {
    let selected = welcome_row_selected(app, &row.path);
    let (py, glyph_px, text_px, _gap) = welcome_density(app);
    let width = match app.welcome_scale {
        0 => 200.0,
        2 => 256.0,
        _ => 224.0,
    };
    // 紧凑列表项用 gpui-component ListItem：hover 由组件管理；选中态沿用资源管理器
    // 蓝色底（secondary_selected 让组件不再叠加它自己的 hover/active 颜色，并画描边）。
    let weak = cx.entity().downgrade();
    let pinned = app.pinned_files.contains(&row.path);
    let listed = app.welcome_folder.is_none();
    let mut item = ListItem::new(("welcome-row", index))
        .relative()
        .w(px(width))
        .flex_shrink_0()
        .gap(px(0.0))
        .px(px(6.0))
        .py(px(py))
        .rounded(px(theme::RADIUS_SM))
        .text_size(px(text_px))
        .line_height(theme::ui_px(theme::BODY_LINE))
        .text_color(name_color(row))
        .accessibility_label(row.name.clone())
        .on_mouse_down(MouseButton::Left, row_open_listener(row, cx))
        .on_mouse_down(MouseButton::Right, row_context_listener(row, cx))
        .child(row_capture(row.path.clone(), app.welcome_row_rects.clone()))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .w_full()
                .min_w_0()
                .child(glyph_for(row, glyph_px))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(row.name.clone()),
                )
                .child(row_action_buttons(index, row, pinned, listed, weak)),
        );
    if selected {
        item = item
            .bg(theme::explorer_selection())
            .secondary_selected(true);
    }
    item.into_any_element()
}

pub(super) fn tile_row(index: usize, row: &EntryRow, app: &Peekpad, cx: &mut Context<Peekpad>) -> AnyElement {
    let selected = welcome_row_selected(app, &row.path);
    let (tile_w, glyph_px, name_px, tile_h) = match app.welcome_scale {
        0 => (84.0, 24.0, 10.0, 64.0),
        2 => (128.0, 44.0, 12.0, 104.0),
        _ => (104.0, 32.0, 11.0, 80.0),
    };
    let weak = cx.entity().downgrade();
    let pinned = app.pinned_files.contains(&row.path);
    let listed = app.welcome_folder.is_none();
    let mut tile = ListItem::new(("welcome-row", index))
        .relative()
        .flex_col()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .gap(px(0.0))
        .w(px(tile_w))
        .px(px(8.0))
        .py(px(8.0))
        .rounded(px(theme::RADIUS_SM))
        .text_color(name_color(row))
        .accessibility_label(row.name.clone())
        .on_mouse_down(MouseButton::Left, row_open_listener(row, cx))
        .on_mouse_down(MouseButton::Right, row_context_listener(row, cx))
        .child(row_capture(row.path.clone(), app.welcome_row_rects.clone()))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.0))
                .w_full()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .h(px(tile_h - 30.0))
                        .child(glyph_for(row, glyph_px)),
                )
                .child(
                    div()
                        .w_full()
                        .text_size(theme::ui_px(name_px))
                        .line_height(theme::ui_px(name_px + 2.0))
                        .text_center()
                        .child(div().min_w_0().truncate().child(row.name.clone())),
                )
                .child(row_action_buttons(index, row, pinned, listed, weak)),
        );
    if selected {
        tile = tile
            .bg(theme::explorer_selection())
            .secondary_selected(true);
    }
    tile.into_any_element()
}
