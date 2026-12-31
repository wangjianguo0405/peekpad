use gpui::{
    AnyElement, Bounds, Context, Div, FontWeight, MouseButton, MouseDownEvent, Window, canvas,
    div, linear_color_stop, linear_gradient, point, prelude::*, px, quad, rgb, size,
    transparent_black,
};
use peekpad_core::Document;

use crate::app::Peekpad;
use crate::theme;
use crate::i18n::t;
use crate::ui::icons::icon;
use crate::ui::tooltip::hint;
use crate::views::excel;

/// 标签拖动状态：从哪个可见标签开始、指针起点/当前位置、是否已越过拖动阈值、落点缝隙。
#[derive(Clone, Debug)]
pub struct SheetTabDragState {
    pub name: String,
    /// 可见工作表顺序里的起始下标（隐藏表不在内）。
    pub from: usize,
    pub start_x: f32,
    pub last_x: f32,
    pub moved: bool,
    pub gap: Option<usize>,
    pub gap_x: Option<f32>,
    pub tab_top: f32,
    pub tab_height: f32,
}

impl Peekpad {
    pub(crate) fn on_sheet_tab_press(
        &mut self,
        name: &str,
        from: usize,
        x: f32,
        ctrl: bool,
        shift: bool,
        cx: &mut Context<Self>,
    ) {
        self.sheet_tab_click(name, ctrl, shift, cx);
        if !ctrl && !shift {
            self.sheet_tab_drag = Some(SheetTabDragState {
                name: name.to_owned(),
                from,
                start_x: x,
                last_x: x,
                moved: false,
                gap: None,
                gap_x: None,
                tab_top: 0.0,
                tab_height: 26.0,
            });
        }
    }

    pub(crate) fn update_sheet_tab_drag(&mut self, x: f32, cx: &mut Context<Self>) {
        let Some(drag) = self.sheet_tab_drag.as_mut() else {
            return;
        };
        drag.last_x = x;
        if !drag.moved && (x - drag.start_x).abs() < 4.0 {
            return;
        }
        drag.moved = true;
        let rects = self.sheet_tab_rects.borrow();
        let mut gap = rects.len();
        let mut gap_x = rects.last().map(|rect| rect.1 + rect.3);
        for (ix, rect) in rects.iter().enumerate() {
            if x < rect.1 + rect.3 / 2.0 {
                gap = ix;
                gap_x = Some(rect.1);
                break;
            }
        }
        if let Some(rect) = rects.first() {
            drag.tab_top = rect.2;
            drag.tab_height = rect.4;
        }
        drag.gap = Some(gap);
        drag.gap_x = gap_x;
        cx.notify();
    }

    pub(crate) fn end_sheet_tab_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.sheet_tab_drag.take() else {
            return;
        };
        self.sheet_tab_rects.borrow_mut().clear();
        if drag.moved {
            if let Some(gap) = drag.gap {
                let to = if gap > drag.from { gap - 1 } else { gap };
                if to != drag.from {
                    self.reorder_sheets_visible(drag.from, to, cx);
                }
            }
        }
        cx.notify();
    }

    /// 拖动标签时在落点缝隙处画的 2px 绿色竖线（SheetLens drop 标记）。
    pub(crate) fn render_sheet_tab_drop(&self) -> Option<AnyElement> {
        let drag = self.sheet_tab_drag.as_ref()?;
        if !drag.moved {
            return None;
        }
        let x = drag.gap_x?;
        let (top, height) = (drag.tab_top, drag.tab_height);
        Some(
            div()
                .absolute()
                .left(px(x - 1.0))
                .top(px(top))
                .w(px(2.0))
                .h(px(height))
                .bg(theme::excel_green())
                .into_any_element(),
        )
    }
}

impl Peekpad {
    /// 双击工作表标签：打开只读名称框（SheetLens SheetTab 双击名称）。
    pub(crate) fn start_sheet_name_edit(
        &mut self,
        name: &str,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        self.sheet_name_editing = Some(name.to_owned());
        self.sheet_name_input
            .update(cx, |field, cx| field.set_value(name, cx));
        let handle = self.sheet_name_input.read(cx).focus_handle.clone();
        window.focus(&handle, cx);
        cx.notify();
    }

    pub(crate) fn close_sheet_name_edit(&mut self, cx: &mut Context<Self>) {
        if self.sheet_name_editing.take().is_some() {
            self.refocus_pending = true;
            cx.notify();
        }
    }

    /// 标签条左右翻页箭头：滚动到相邻/首尾标签（Ctrl 跳到两端）。
    pub(crate) fn sheet_tabs_arrow_click(&mut self, dir: i32, ctrl: bool, cx: &mut Context<Self>) {
        let rects = self.sheet_tab_rects.borrow().clone();
        if rects.is_empty() {
            return;
        }
        let target = if ctrl {
            if dir > 0 { rects.len() - 1 } else { 0 }
        } else {
            let (left, _, width, _) = self.sheet_tab_viewport_rect.get();
            let right = left + width;
            if dir > 0 {
                rects
                    .iter()
                    .position(|r| r.1 + r.3 > right + 0.5)
                    .unwrap_or(rects.len() - 1)
            } else {
                rects
                    .iter()
                    .rposition(|r| r.1 < left - 0.5)
                    .unwrap_or(0)
            }
        };
        self.sheet_tab_scroll.scroll_to_item(target);
        cx.notify();
    }

    /// 点击标签条溢出省略号：选中刚刚滚出视野的那张表并滚入视野（SheetLens reveal）。
    pub(crate) fn sheet_tabs_reveal(&mut self, dir: i32, cx: &mut Context<Self>) {
        let rects = self.sheet_tab_rects.borrow().clone();
        if rects.is_empty() {
            return;
        }
        let (left, _, width, _) = self.sheet_tab_viewport_rect.get();
        let right = left + width;
        let index = if dir > 0 {
            rects
                .iter()
                .position(|r| r.1 >= right - 0.5)
                .or_else(|| rects.iter().position(|r| r.1 + r.3 > right + 0.5))
        } else {
            rects
                .iter()
                .rposition(|r| r.1 + r.3 <= left + 0.5)
                .or_else(|| rects.iter().rposition(|r| r.1 < left - 0.5))
        };
        let Some(index) = index else {
            return;
        };
        let name = rects[index].0.clone();
        self.sheet_tab_click(&name, false, false, cx);
        self.sheet_tab_scroll.scroll_to_item(index);
        cx.notify();
    }
}

/// 网格下方的工作表标签条，对应 SheetLens SheetTabs：
/// 左右翻页箭头 + 工作表标签 + 分隔点 + 可拖动的横向滚动条。
pub fn render(app: &Peekpad, window: &Window, cx: &mut Context<Peekpad>) -> Div {
    app.sheet_tab_rects.borrow_mut().clear();
    let split_bars: Vec<(excel::SplitHBar, f32)> = app
        .active_doc()
        .and_then(|doc| {
            let state = doc.excel.as_ref()?;
            let m = state.metrics.as_ref()?;
            if state.split.is_none() {
                return None;
            }
            Some(
                excel::split_hbars(state, m, state.viewport_size())
                    .into_iter()
                    .map(|bar| {
                        let share =
                            (bar.view_doc / m.grid_width().max(1.0)).clamp(0.04, 1.0) as f32;
                        (bar, share)
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .unwrap_or_default();
    // 两条列带拆分（split.x_doc > 0）：标签行要换成拆分横条宿主，标签区受拆分线约束。
    let split_layout: Option<excel::SplitLayout> = app.active_doc().and_then(|doc| {
        let state = doc.excel.as_ref()?;
        let m = state.metrics.as_ref()?;
        let split = state.split?;
        if split.x_doc <= 0.001 {
            return None;
        }
        excel::split_layout(state, m, state.viewport_size())
    });
    let mut strip = div()
        .relative()
        .flex()
        .flex_shrink_0()
        .items_stretch()
        .h(px(26.0))
        .border_t_1()
        .border_color(theme::border())
        .bg(theme::muted().alpha(0.4))
        .text_size(theme::ui_px(theme::TEXT_XS))
        .line_height(theme::ui_px(theme::LEADING_XS));

    let max_scroll_x = app.sheet_tab_scroll.max_offset().x.as_f32();
    let offset_x = -app.sheet_tab_scroll.offset().x.as_f32();
    let overflowing = max_scroll_x > 0.5;
    let at_start = offset_x <= 0.5;
    let at_end = offset_x + 0.5 >= max_scroll_x;

    let arrow_button = |id: &'static str,
                        icon_name: &'static str,
                        enabled: bool,
                        dir: i32,
                        trailing_border: bool,
                        cx: &mut Context<Peekpad>| {
        let mut button = div()
            .id(id)
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .px(px(6.0))
            .border_r_1()
            .border_color(theme::border())
            .tooltip(hint(t(if dir < 0 {
                if id.ends_with("left") { "sheets.scrollTabsLeft" } else { "sheets.showLeft" }
            } else if id.ends_with("right") && id.contains("more") {
                "sheets.showRight"
            } else {
                "sheets.scrollTabsRight"
            })))
            .child(icon(icon_name, 14.0, theme::muted_foreground()));
        if trailing_border {
            button = button.border_r_1();
        }
        if enabled {
            button
                .hover(|style| style.bg(theme::accent().alpha(0.4)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                        this.sheet_tabs_arrow_click(
                            dir,
                            ev.modifiers.control || ev.modifiers.platform,
                            cx,
                        );
                    }),
                )
        } else {
            button.opacity(0.3)
        }
    };
    let reveal_button = |id: &'static str,
                         dir: i32,
                         enabled: bool,
                         leading_border: bool,
                         cx: &mut Context<Peekpad>| {
        let mut button = div()
            .id(id)
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .px(px(4.0))
            .tooltip(hint(t(if dir < 0 {
                "sheets.showLeft"
            } else {
                "sheets.showRight"
            })))
            .child(if enabled {
                icon("ellipsis", 14.0, theme::muted_foreground())
            } else {
                icon("ellipsis", 14.0, theme::muted_foreground().alpha(0.0))
            });
        if leading_border {
            button = button.border_l_1().border_color(theme::border());
        } else {
            button = button.border_r_1().border_color(theme::border());
        }
        if enabled {
            button
                .hover(|style| style.bg(theme::accent().alpha(0.4)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        this.sheet_tabs_reveal(dir, cx);
                    }),
                )
        } else {
            button
        }
    };

    // 翻页箭头：右键打开“工作表列表”菜单；左键滚动标签条
    let arrows = div()
        .flex()
        .flex_shrink_0()
        .items_stretch()
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.open_sheet_list_menu(
                    ev.position.x.as_f32(),
                    ev.position.y.as_f32(),
                    window,
                    cx,
                );
            }),
        )
        .child(arrow_button(
            "sheet-tabs-left",
            "chevron-left",
            overflowing && !at_start,
            -1,
            false,
            cx,
        ))
        .child(arrow_button(
            "sheet-tabs-right",
            "chevron-right",
            overflowing && !at_end,
            1,
            true,
            cx,
        ));
    strip = strip.child(arrows);
    if overflowing {
        strip = strip.child(reveal_button("sheet-tabs-more-left", -1, !at_start, false, cx));
    }

    let view_capture = app.sheet_tab_viewport_rect.clone();
    let view_canvas = canvas(
        move |bounds, _window, _cx| {
            view_capture.set((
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
    .size_full();
    let mut tabs_scroller = div()
        .id("sheet-tabs-scroll")
        .flex()
        .items_stretch()
        .min_w_0()
        .h_full()
        .overflow_x_scroll()
        .track_scroll(&app.sheet_tab_scroll);
    // 拆分（两条列带）：标签按内容宽度收缩，最多到拆分线前（扣掉翻页箭头与省略号按钮），
    // 给标签末尾到拆分线之间的左带横向拆分条留出位置（SheetLens maxWidth = splitX - stripLeft）。
    let tabs_cap: Option<f32> = split_layout.map(|layout| {
        // 翻页箭头 54 + 溢出时两侧省略号 46 + 滚动条左侧的 ⋮ 宽度手柄 16；标签止于它们之前。
        let chrome = 54.0 + if overflowing { 46.0 } else { 0.0 } + 16.0;
        // 左带横向滚动条占左窗格（0..split_x）右侧（默认 1/3，可用 ⋮ 手柄调宽），标签止于左条之前（同 Excel）。
        let (left_x0, _) = excel::split_tab_left_bar_span_with(&layout, app.sheet_bar_width);
        (left_x0 - chrome).max(0.0)
    });
    if let Some(cap) = tabs_cap {
        tabs_scroller = tabs_scroller.flex_none().max_w(px(cap));
    } else {
        tabs_scroller = tabs_scroller.flex_1();
    }
    let mut active_visible_index: Option<usize> = None;
    let active_sheet_name: String = app
        .active_doc()
        .and_then(|doc| doc.excel.as_ref())
        .map(|state| state.sheet.clone())
        .unwrap_or_default();
    let editing_name = app.sheet_name_editing.clone();

    if let Some(doc) = app.active_doc() {
        if let Document::Excel(book) = &doc.doc {
            let book = book.borrow();
            let active_sheet = active_sheet_name.clone();
            let selected: Vec<String> = doc
                .excel
                .as_ref()
                .map(|state| state.selected_sheet_names(&book))
                .unwrap_or_else(|| vec![active_sheet.clone()]);
            let mut visible_index = 0usize;
            for (index, sheet) in book.info.sheets.iter().enumerate() {
                let effective_hidden = doc
                    .excel
                    .as_ref()
                    .map(|state| state.is_sheet_hidden(sheet))
                    .unwrap_or(sheet.hidden);
                if effective_hidden {
                    continue;
                }
                let from_visible = visible_index;
                visible_index += 1;
                let is_active = sheet.name == active_sheet;
                if is_active {
                    active_visible_index = Some(from_visible);
                }
                let is_selected = selected.iter().any(|name| name == &sheet.name);
                let name = sheet.name.clone();
                let tab_color = doc
                    .excel
                    .as_ref()
                    .and_then(|state| state.sheet_color(sheet))
                    .and_then(|hex| theme::parse_hex(&hex));
                let rects_capture = app.sheet_tab_rects.clone();
                let capture_name = sheet.name.clone();
                let bounds_canvas = canvas(
                    move |bounds, _window, _cx| {
                        rects_capture.borrow_mut().push((
                            capture_name.clone(),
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
                .size_full();
                let is_editing = editing_name.as_deref() == Some(sheet.name.as_str());
                let label: AnyElement = if is_editing {
                    div()
                        .id(("sheet-tab-edit", index))
                        .w(px(96.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
                        )
                        .child(app.sheet_name_input.clone())
                        .into_any_element()
                } else {
                    sheet.name.clone().into_any_element()
                };
                let mut tab = div()
                    .id(("sheet-tab", index))
                    .relative()
                    .flex()
                    .flex_shrink_0()
                    .items_stretch()
                    .border_b_2()
                    .whitespace_nowrap()
                    .on_mouse_down(MouseButton::Left, cx.listener({
                        let name = name.clone();
                        move |this, ev: &MouseDownEvent, window, cx| {
                            window.focus(&this.focus_handle, cx);
                            let ctrl = ev.modifiers.control || ev.modifiers.platform;
                            let shift = ev.modifiers.shift;
                            if ev.click_count >= 2 && !ctrl && !shift {
                                this.sheet_tab_click(&name, false, false, cx);
                                this.start_sheet_name_edit(&name, window, cx);
                                return;
                            }
                            this.on_sheet_tab_press(
                                &name,
                                from_visible,
                                ev.position.x.as_f32(),
                                ctrl,
                                shift,
                                cx,
                            );
                        }
                    }))
                    .on_mouse_down(MouseButton::Right, cx.listener({
                        let name = name.clone();
                        move |this, ev: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            let vp = window.viewport_size();
                            this.open_sheet_tab_menu(
                                &name,
                                ev.position.x.as_f32(),
                                ev.position.y.as_f32(),
                                (vp.width.as_f32(), vp.height.as_f32()),
                                cx,
                            );
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .px(px(12.0))
                            .py(px(4.0))
                            .child(label),
                    )
                    .child(div().w(px(1.0)).bg(theme::border()));
                tab = match (is_active, tab_color) {
                    (true, Some(color)) => {
                        let top = mix_white(color, 0.02);
                        let bottom = mix_white(color, 0.45);
                        tab.border_color(theme::excel_green())
                            .bg(linear_gradient(
                                180.0,
                                linear_color_stop(top, 0.0),
                                linear_color_stop(bottom, 1.0),
                            ))
                            .text_color(theme::foreground())
                            .font_weight(FontWeight::MEDIUM)
                    }
                    (false, Some(color)) => {
                        let ink = if is_dark(color) {
                            rgb(0xffffff)
                        } else {
                            rgb(0x000000)
                        };
                        let hover_color = mix_white(color, 0.9);
                        tab.border_color(if is_selected {
                            theme::excel_green().alpha(0.4)
                        } else {
                            rgb(0x000000).alpha(0.0)
                        })
                        .bg(color)
                        .text_color(ink)
                        .hover(move |style| style.bg(hover_color))
                    }
                    (true, None) => tab
                        .border_color(theme::excel_green())
                        .bg(theme::background())
                        .text_color(theme::foreground())
                        .font_weight(FontWeight::MEDIUM),
                    (false, None) => {
                        if is_selected {
                            tab.border_color(theme::excel_green().alpha(0.4))
                                .bg(theme::background())
                                .text_color(theme::foreground())
                        } else {
                            tab.border_color(transparent_black())
                                .text_color(theme::muted_foreground())
                                .hover(|style| style.bg(theme::accent().alpha(0.4)))
                        }
                    }
                };
                tab = tab.child(bounds_canvas);
                if app
                    .sheet_tab_drag
                    .as_ref()
                    .is_some_and(|drag| drag.moved && drag.name == sheet.name)
                {
                    tab = tab.opacity(0.7);
                }
                tabs_scroller = tabs_scroller.child(tab);
            }
        }
    }
    // 活动表发生变化时把它的标签滚进视野（Ctrl+PageDown、搜索跳转、定位）。
    if let Some(index) = active_visible_index {
        let key = format!("{}::{active_sheet_name}", crate::i18n::current_locale().code());
        let mut last = app.last_tab_sheet.borrow_mut();
        if last.as_deref() != Some(key.as_str()) {
            *last = Some(key);
            app.sheet_tab_scroll.scroll_to_item(index);
        }
    }
    let mut tabs_host = div().relative().flex().items_stretch().h_full();
    if let Some(cap) = tabs_cap {
        // 拆分时标签区固定占满到拆分横条前的 ⋮ 手柄为止：标签少时手柄和横条仍停在左窗格右侧，
        // 不会跟着标签缩到左边。
        tabs_host = tabs_host.flex_none().w(px(cap)).max_w(px(cap));
    } else {
        tabs_host = tabs_host.flex_1().min_w(px(96.0));
    }
    strip = strip.child(tabs_host.child(view_canvas).child(tabs_scroller));
    if overflowing {
        strip = strip.child(reveal_button("sheet-tabs-more-right", 1, !at_end, true, cx));
    }

    // 标签行尾部的横向滚动条：
    // - 普通状态：工作表横向滚动条（⋮ 手柄 + ◀ 轨道/滑块 ▶）。
    // - 行拆分（单一列带）：滚动条位置不变，只把驱动对象换成拆分带的 h_left（SheetLens 同）。
    // - 列拆分（两条列带）：标签止于拆分线，右段换成右窗格的拆分滚动条，从拆分线开始
    //   （SheetLens SheetTabs 的 splitX + SheetTabSplitBar）。
    let vp_w = window.viewport_size().width.as_f32();
    let mut row_width = vp_w;
    if app.show_file_tree && app.active.is_some() {
        row_width -= app.file_tree_width + 4.0;
    }
    if app.show_sheet_list && app.active.is_some() {
        row_width -= app.sheet_sidebar_width + 4.0;
    }
    if app.find_open {
        row_width -= app.find_width + 4.0;
    }
    if let Some(layout) = split_layout {
        strip = strip.child(super::scrollbar::sheet_bar_grip(cx));
        strip = strip.child(split_hbar_host(app, &split_bars, layout, cx));
    } else {
        strip = strip.child(super::scrollbar::render_sheet_horizontal(app, row_width, cx));
    }
    strip
}

/// 标签行里拆分状态下的横向滚动条宿主（对应 Excel 拆分后的标签行）：
/// 左带横条占左窗格右侧 1/3（至少 96px）、右端紧贴拆分线，驱动 h_left；右带横条从拆分线
/// 右侧 3px 画到行末前 16px（留竖向滚动条槽），驱动 h_right；拆分线以 3px 灰条穿过标签行；
/// 条太短时没有三角按钮。条的位置由 `split_tab_left_bar_span` / `split_tab_right_bar_span`
/// 按拆分线决定，与标签多少无关（标签区在渲染时已按左条起点封顶）。
fn split_hbar_host(
    app: &Peekpad,
    split_bars: &[(excel::SplitHBar, f32)],
    layout: excel::SplitLayout,
    cx: &mut Context<Peekpad>,
) -> AnyElement {
    let Some(origin_rc) = app
        .active_doc()
        .and_then(|doc| doc.excel.as_ref())
        .map(|state| state.origin.clone())
    else {
        return div().into_any_element();
    };
    let bars_paint = split_bars.to_vec();
    let split_line = layout.split_x;
    let (left_x0, left_x1) = excel::split_tab_left_bar_span_with(&layout, app.sheet_bar_width);
    let (right_x0, right_x1) = excel::split_tab_right_bar_span(&layout);
    // 供 ⋮ 宽度手柄读取当前左条宽（起点/宽度；start_panel_resize 的 SheetBar 分支）。
    let hbar_geom = app.hbar_geom.clone();
    let origin_rc_pre = origin_rc.clone();
    let left_w = left_x1 - left_x0;
    let bar_canvas = canvas(
        move |_, _, _| {
            hbar_geom.set((origin_rc_pre.get().0 + left_x0, left_w));
        },
        move |bounds, _, window, _cx| {
            let ox = origin_rc.get().0;
            let y = bounds.origin.y.as_f32();
            let h = bounds.size.height.as_f32();
            let host_left = bounds.origin.x.as_f32();
            let host_right = host_left + bounds.size.width.as_f32();
            let paint_bar = |window: &mut Window, gx0: f32, gx1: f32, right: bool| {
                let x0 = ox + gx0;
                let x1 = ox + gx1;
                if x1 - x0 <= 1.0 {
                    return;
                }
                let Some((bar, share)) =
                    bars_paint.iter().find(|(bar, _)| bar.right == right).copied()
                else {
                    return;
                };
                paint_split_hbar_full(window, x0, x1 - x0, y, h, bar.scroll, bar.max_scroll, share);
            };
            // 拆分线穿过标签行：3px 灰条（与网格里的拆分隔条对齐）。
            let line_x = ox + split_line;
            if line_x + 3.0 > host_left && line_x < host_right {
                window.paint_quad(quad(
                    Bounds {
                        origin: point(px(line_x), px(y)),
                        size: size(px(3.0), px(h)),
                    },
                    px(0.0),
                    rgb(0xd3d3d3),
                    px(0.0),
                    transparent_black(),
                    Default::default(),
                ));
            }
            paint_bar(window, left_x0, left_x1, false);
            paint_bar(window, right_x0, right_x1, true);
        },
    )
    .size_full();
    div()
        .id("split-hbar-host")
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.split_tab_hbar_mouse_down(ev.position.x.as_f32(), cx);
            }),
        )
        .child(bar_canvas)
        .into_any_element()
}

/// 画一条完整的拆分横向滚动条（可见区间 x0..x0+w 窗口像素）：与未拆分的普通横向滚动条
/// 同款——透明轨道上只有一条 6px 高的圆角滑块（#c1c1c1）——外加两端 ◀▶ 三角按钮
/// （条足够长时；不可滚的一侧淡化）。
fn paint_split_hbar_full(
    window: &mut Window,
    x0: f32,
    w: f32,
    y: f32,
    h: f32,
    scroll: f64,
    max_scroll: f64,
    share: f32,
) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let arrow = if w > excel::SCROLLBAR_ARROW * 2.0 + 8.0 {
        excel::SCROLLBAR_ARROW
    } else {
        0.0
    };
    let track_x = x0 + arrow;
    let track_w = (w - arrow * 2.0).max(0.0);
    if track_w > 0.5 {
        paint_split_hbar(
            Bounds {
                origin: point(px(track_x), px(y)),
                size: size(px(track_w), px(h)),
            },
            scroll,
            max_scroll,
            share,
            window,
        );
    }
    if arrow > 0.0 {
        let cy = y + h / 2.0;
        super::scrollbar::paint_h_triangle(window, x0 + arrow / 2.0, cy, -1, scroll > 0.5);
        super::scrollbar::paint_h_triangle(
            window,
            x0 + w - arrow / 2.0,
            cy,
            1,
            scroll < max_scroll - 0.5,
        );
    }
}

/// 拆分横向滚动条的一行：整条画成圆角胶囊轨道 + 细滑块 + ◀▶ 三角（条太短时没有三角），
/// 与标签行里的拆分横条同一套绘制；点击/拖动按 `split_hbar_mouse_down` 判定轨道、滑块与三角。
fn split_hbar_row(
    index: usize,
    bar: excel::SplitHBar,
    share: f32,
    cx: &mut Context<Peekpad>,
) -> AnyElement {
    let right = bar.right;
    let (bar_scroll, max_scroll) = (bar.scroll, bar.max_scroll);
    let row_canvas = canvas(
        |_, _, _| {},
        move |bounds, _, window, _cx| {
            paint_split_hbar_full(
                window,
                bounds.origin.x.as_f32(),
                bounds.size.width.as_f32(),
                bounds.origin.y.as_f32(),
                bounds.size.height.as_f32(),
                bar_scroll,
                max_scroll,
                share,
            );
        },
    )
    .size_full();
    div()
        .id(("split-hbar-row", index))
        .relative()
        .flex()
        .items_stretch()
        .w_full()
        .h_full()
        .child(row_canvas)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.split_hbar_mouse_down(right, ev.position.x.as_f32(), cx);
            }),
        )
        .into_any_element()
}

/// 拆分的横向滚动条（标签行 / 标签隐藏时网格底部的 16px 条）：与 `render_sheet_horizontal`
/// 同款——不铺轨道底色，只在垂直方向居中画一条 6px 高的圆角滑块（#c1c1c1）。
fn paint_split_hbar(
    bounds: Bounds<gpui::Pixels>,
    scroll: f64,
    max_scroll: f64,
    share: f32,
    window: &mut Window,
) {
    let x = bounds.origin.x.as_f32();
    let y = bounds.origin.y.as_f32();
    let w = bounds.size.width.as_f32();
    let h = bounds.size.height.as_f32();
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let thumb = (w * share).max(24.0).min(w);
    let ratio = if max_scroll > 0.0 {
        (scroll / max_scroll).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let left = x + (w - thumb) * ratio;
    let thumb_h = 6.0f32.min(h);
    window.paint_quad(quad(
        Bounds {
            origin: point(px(left), px(y + (h - thumb_h) / 2.0)),
            size: size(px(thumb), px(thumb_h)),
        },
        px(3.0),
        theme::scrollbar_thumb(),
        px(0.0),
        transparent_black(),
        Default::default(),
    ));
}

/// 工作表标签隐藏且处于拆分状态时，网格底部的横向拆分滚动条行（同 SheetLens：标签条隐藏时
/// 拆分的两条水平滚动条移到网格底部 16px 的条里；网格画布因此少 16px 高，窗格几何随之缩短）。
pub(crate) fn render_split_hbar_footer(
    app: &Peekpad,
    cx: &mut Context<Peekpad>,
) -> AnyElement {
    let bars: Vec<(excel::SplitHBar, f32)> = app
        .active_doc()
        .and_then(|doc| {
            let state = doc.excel.as_ref()?;
            let m = state.metrics.as_ref()?;
            if state.split.is_none() {
                return None;
            }
            Some(
                excel::split_hbars(state, m, state.viewport_size())
                    .into_iter()
                    .map(|bar| {
                        let share =
                            (bar.view_doc / m.grid_width().max(1.0)).clamp(0.04, 1.0) as f32;
                        (bar, share)
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .unwrap_or_default();
    if bars.is_empty() {
        return div().into_any_element();
    }
    let mut footer = div()
        .id("split-hbar-footer")
        .relative()
        .flex_shrink_0()
        .w_full()
        .h(px(16.0))
        .border_t_1()
        .border_color(theme::border())
        .bg(theme::muted().alpha(0.4));
    for (ix, (bar, share)) in bars.iter().enumerate() {
        footer = footer.child(
            div()
                .id(("split-hbar-footer-bar", ix))
                .absolute()
                .left(px(bar.x))
                .bottom_0()
                .w(px(bar.w))
                .h(px(16.0))
                .child(split_hbar_row(ix + 1, *bar, *share, cx)),
        );
    }
    footer.into_any_element()
}

fn is_dark(color: gpui::Rgba) -> bool {
    let (r, g, b) = (color.r, color.g, color.b);
    0.299 * r + 0.587 * g + 0.114 * b < 0.55
}

/// 颜色与白色按比例混合：`keep` 是颜色占比（SheetLens activeWash 的 2% → 45%）。
fn mix_white(color: gpui::Rgba, keep: f32) -> gpui::Rgba {
    let r = ((color.r * keep + (1.0 - keep)) * 255.0).round().clamp(0.0, 255.0) as u32;
    let g = ((color.g * keep + (1.0 - keep)) * 255.0).round().clamp(0.0, 255.0) as u32;
    let b = ((color.b * keep + (1.0 - keep)) * 255.0).round().clamp(0.0, 255.0) as u32;
    rgb((r << 16) | (g << 8) | b)
}
