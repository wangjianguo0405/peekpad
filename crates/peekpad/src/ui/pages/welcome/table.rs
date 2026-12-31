//! 首页详情视图：gpui-component 的 DataTable（TableState + TableDelegate）。
//!
//! 表头排序/列宽拖动/虚拟滚动交给组件；行内选择、双击打开、右键菜单、框选与行内按钮
//! 仍走原来的 Peekpad 逻辑（在 render_tr/render_td 里挂事件，行矩形捕获继续供框选使用）。

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Edges, FontWeight, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, ParentElement, Stateful, Styled, WeakEntity,
    Window, div, prelude::*, px,
};
use gpui_component::Sizable as _;
use gpui_component::table::{Column, ColumnSort, DataTable, TableDelegate, TableState};

use crate::app::{HomeSortKey, Peekpad};
use crate::home::entries::EntryRow;
use crate::i18n::t;
use crate::theme;

use super::rows::{
    glyph_for, name_color, row_capture, welcome_density_for, welcome_row_selected,
};

const ACTIONS_WIDTH: f32 = 88.0;

#[derive(Clone, PartialEq)]
pub(super) struct TableRowData {
    pub row: EntryRow,
    pub pinned: bool,
    pub listed: bool,
}

#[derive(Clone)]
pub(super) struct TableSyncData {
    pub rows: Vec<TableRowData>,
    pub selected: HashSet<PathBuf>,
    pub active: Option<PathBuf>,
    pub columns: [f32; 4],
    /// 操作列填满剩余宽度（至少 ACTIONS_WIDTH），内容在单元格内靠右。
    pub actions_width: f32,
    pub scale: u8,
    pub sort_key: Option<HomeSortKey>,
    pub sort_desc: bool,
    /// False when the current list has no column sorting.
    pub sortable: bool,
    pub rects: Option<Rc<RefCell<Vec<(PathBuf, f32, f32, f32, f32)>>>>,
}

pub struct WelcomeTableDelegate {
    weak: WeakEntity<Peekpad>,
    rows: Vec<TableRowData>,
    selected: HashSet<PathBuf>,
    active: Option<PathBuf>,
    columns: [f32; 4],
    actions_width: f32,
    scale: u8,
    sort_key: Option<HomeSortKey>,
    sort_desc: bool,
    sortable: bool,
    rects: Option<Rc<RefCell<Vec<(PathBuf, f32, f32, f32, f32)>>>>,
}

impl WelcomeTableDelegate {
    pub(crate) fn new(weak: WeakEntity<Peekpad>) -> Self {
        Self {
            weak,
            rows: Vec::new(),
            selected: HashSet::new(),
            active: None,
            columns: [340.0, 280.0, 130.0, 90.0],
            actions_width: ACTIONS_WIDTH,
            scale: 1,
            sort_key: None,
            sort_desc: false,
            sortable: true,
            rects: None,
        }
    }

    fn sync(&mut self, data: TableSyncData) -> bool {
        let changed = self.rows != data.rows
            || self.selected != data.selected
            || self.active != data.active
            || self.columns != data.columns
            || (self.actions_width - data.actions_width).abs() > 0.01
            || self.scale != data.scale
            || self.sort_key != data.sort_key
            || self.sort_desc != data.sort_desc
            || self.sortable != data.sortable;
        self.rows = data.rows;
        self.selected = data.selected;
        self.active = data.active;
        self.columns = data.columns;
        self.actions_width = data.actions_width;
        self.scale = data.scale;
        self.sort_key = data.sort_key;
        self.sort_desc = data.sort_desc;
        self.sortable = data.sortable;
        self.rects = data.rects;
        changed
    }

    fn sort_for(&self, key: HomeSortKey) -> ColumnSort {
        if !self.sortable {
            return ColumnSort::Default;
        }
        if self.sort_key == Some(key) {
            if self.sort_desc {
                ColumnSort::Descending
            } else {
                ColumnSort::Ascending
            }
        } else {
            ColumnSort::Default
        }
    }

}

impl TableDelegate for WelcomeTableDelegate {
    fn columns_count(&self, _: &App) -> usize {
        5
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        let width = self.columns.get(col_ix).copied().unwrap_or(120.0);
        // 行高由 Size::Size 控制，单元格上下不留内边距，内容在行内垂直居中。
        let pad = Edges {
            top: px(0.0),
            bottom: px(0.0),
            left: px(8.0),
            right: px(8.0),
        };
        match col_ix {
            0 => Column::new("name", t("welcome.name"))
                .sort(self.sort_for(HomeSortKey::Name))
                .width(px(width))
                .min_width(px(120.0))
                .paddings(pad),
            1 => Column::new("modified", t("welcome.modified"))
                .sort(self.sort_for(HomeSortKey::Modified))
                .width(px(width))
                .min_width(px(90.0))
                .paddings(pad),
            2 => Column::new("kind", t("welcome.kind"))
                .sort(self.sort_for(HomeSortKey::Kind))
                .width(px(width))
                .min_width(px(100.0))
                .paddings(pad),
            3 => Column::new("size", t("welcome.size"))
                .sort(self.sort_for(HomeSortKey::Size))
                .width(px(width))
                .min_width(px(60.0))
                .paddings(pad),
            _ => Column::new("actions", "")
                .width(px(self.actions_width.max(ACTIONS_WIDTH)))
                .min_width(px(ACTIONS_WIDTH))
                .resizable(false)
                .movable(false)
                .selectable(false)
                .paddings(pad),
        }
    }

    fn render_th(
        &mut self,
        col_ix: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let label = self.column(col_ix, cx).name;
        let key = match col_ix {
            0 => Some(HomeSortKey::Name),
            1 => Some(HomeSortKey::Modified),
            2 => Some(HomeSortKey::Kind),
            3 => Some(HomeSortKey::Size),
            _ => None,
        };
        let mut th = div()
            .id(("welcome-th", col_ix))
            .flex()
            .items_center()
            .w_full()
            .h_full()
            .min_w_0()
            .truncate()
            .text_size(theme::ui_px(theme::SECONDARY_SIZE))
            .line_height(theme::ui_px(theme::SECONDARY_LINE))
            .font_weight(FontWeight::MEDIUM);
        if let Some(key) = key.filter(|_| self.sortable) {
            let weak = self.weak.clone();
            // 沿用首页旧行为：点表头文字即可切换排序（右侧排序图标仍由组件处理）。
            th = th.on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| this.welcome_sort_by(key, cx));
            });
        }
        th.child(label)
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        _sort: ColumnSort,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        if !self.sortable {
            return;
        }
        let key = match col_ix {
            0 => HomeSortKey::Name,
            1 => HomeSortKey::Modified,
            2 => HomeSortKey::Kind,
            3 => HomeSortKey::Size,
            _ => return,
        };
        let weak = self.weak.clone();
        let _ = weak.update(cx, |this, cx| this.welcome_sort_by(key, cx));
    }

    /// gpui-component 默认会在最后一列后留 12px 空列（`w_3`），操作列已经填满
    /// 剩余宽度时这会让表格横向多出 12px 滚动范围；这里不要这段尾部空列。
    fn render_last_empty_col(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div()
    }

    fn render_tr(
        &mut self,
        row_ix: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        let Some(data) = self.rows.get(row_ix).cloned() else {
            return div().id(("welcome-row", row_ix));
        };
        let weak = self.weak.clone();
        let path = data.row.path.clone();
        let is_dir = data.row.is_dir;
        let selected = welcome_row_selected_from(&self.selected, &self.active, &path);

        // 左键：沿用原来的单击/多选/Shift 区间/双击打开逻辑（在 MouseDown 上处理，
        // 双击第二下 click_count=2 时恢复收起的多选并打开）。
        let weak_left = weak.clone();
        let (path_left, path_toggle, path_extend) = (path.clone(), path.clone(), path.clone());
        let left = move |ev: &MouseDownEvent, window: &mut Window, cx: &mut App| {
            if let Ok(focus) = weak_left.read_with(cx, |this, _| this.focus_handle.clone()) {
                window.focus(&focus, cx);
            }
            let ctrl = ev.modifiers.control || ev.modifiers.platform;
            let shift = ev.modifiers.shift;
            let double = ev.click_count >= 2;
            let _ = weak_left.update(cx, |this, cx| {
                if double {
                    this.welcome_open_row_or_selection(path_left.clone(), is_dir, cx);
                } else if ctrl {
                    this.welcome_toggle_multi(path_toggle.clone(), cx);
                } else if shift {
                    this.welcome_extend_multi(path_extend.clone(), cx);
                } else {
                    this.welcome_select(path_left.clone(), cx);
                }
            });
        };

        // 右键：选中（未选中时）并打开首页行菜单。
        let weak_right = weak.clone();
        let path_right = path.clone();
        let right = move |ev: &MouseDownEvent, window: &mut Window, cx: &mut App| {
            cx.stop_propagation();
            let vp = window.viewport_size();
            let (x, y) = (ev.position.x.as_f32(), ev.position.y.as_f32());
            let _ = weak_right.update(cx, |this, cx| {
                this.welcome_collapsed = None;
                if !welcome_row_selected(this, &path_right) {
                    this.welcome_select(path_right.clone(), cx);
                }
                let listed = this.welcome_folder.is_none();
                this.open_welcome_row_menu(
                    &path_right,
                    is_dir,
                    listed,
                    x,
                    y,
                    (vp.width.as_f32(), vp.height.as_f32()),
                    cx,
                );
            });
        };

        let mut row = div()
            .id(("welcome-row", row_ix))
            .group("welcome-row")
            .relative()
            .on_mouse_down(MouseButton::Left, left)
            .on_mouse_down(MouseButton::Right, right);
        if selected {
            // 选中高亮用绝对底层铺色，不受 Table 行 hover 样式影响。
            row = row.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .bg(theme::explorer_selection()),
            );
        }
        if let Some(rects) = &self.rects {
            row = row.child(row_capture(path, rects.clone()));
        }
        let _ = cx;
        row
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(data) = self.rows.get(row_ix).cloned() else {
            return div().into_any_element();
        };
        let (py, glyph_px, text_px, gap) = welcome_density_for(self.scale);
        let _ = py;
        match col_ix {
            0 => div()
                .flex()
                .items_center()
                .gap(px(gap))
                .w_full()
                .h_full()
                .min_w_0()
                .text_size(px(text_px))
                .line_height(theme::ui_px(theme::BODY_LINE))
                .child(glyph_for(&data.row, glyph_px))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(name_color(&data.row))
                        .child(data.row.name.clone()),
                )
                .into_any_element(),
            1 => div()
                .flex()
                .items_center()
                .w_full()
                .h_full()
                .whitespace_nowrap()
                .text_size(px(text_px))
                .line_height(theme::ui_px(theme::BODY_LINE))
                .text_color(theme::muted_foreground())
                .child(data.row.modified.clone())
                .into_any_element(),
            2 => div()
                .flex()
                .items_center()
                .w_full()
                .h_full()
                .min_w_0()
                .text_size(px(text_px))
                .line_height(theme::ui_px(theme::BODY_LINE))
                .text_color(theme::muted_foreground())
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(data.row.kind.clone()),
                )
                .into_any_element(),
            3 => div()
                .flex()
                .items_center()
                .w_full()
                .h_full()
                .whitespace_nowrap()
                .text_size(px(text_px))
                .line_height(theme::ui_px(theme::BODY_LINE))
                .text_color(theme::muted_foreground())
                .child(data.row.size.clone())
                .into_any_element(),
            _ => self.render_actions(row_ix, &data, cx).into_any_element(),
        }
    }
}

impl WelcomeTableDelegate {
    fn render_actions(
        &self,
        row_ix: usize,
        data: &TableRowData,
        _cx: &mut Context<TableState<Self>>,
    ) -> Div {
        super::rows::row_action_buttons(
            row_ix,
            &data.row,
            data.pinned,
            data.listed,
            self.weak.clone(),
        )
    }
}

fn welcome_row_selected_from(
    selected: &HashSet<PathBuf>,
    active: &Option<PathBuf>,
    path: &std::path::Path,
) -> bool {
    selected.contains(path) || active.as_deref() == Some(path)
}

/// 在首页渲染里把当前条目/选中状态/列宽等同步给 TableState，必要时 refresh。
pub(super) fn sync_table(app: &Peekpad, data: TableSyncData, cx: &mut Context<Peekpad>) {
    let table = app.welcome_table.clone();
    table.update(cx, |state, cx| {
        if state.delegate_mut().sync(data) {
            state.refresh(cx);
        }
    });
}

/// 首页详情表的 DataTable 元素（行高随视图密度档位变化）。
pub(super) fn render_table(app: &Peekpad, cx: &mut Context<Peekpad>) -> AnyElement {
    let (py, glyph_px, text_px, _) = welcome_density_for(app.welcome_scale);
    let row_h = (py * 2.0 + glyph_px.max(text_px * 1.5).max(20.0) + 1.0).round();
    let _ = cx;
    DataTable::new(&app.welcome_table)
        .bordered(false)
        .stripe(false)
        .header_row_height(px(30.0))
        .with_size(gpui_component::Size::Size(px(row_h)))
        .into_any_element()
}
