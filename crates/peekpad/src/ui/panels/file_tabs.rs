use std::path::PathBuf;

use gpui::{
    AnyElement, AnyWindowHandle, Bounds, ClickEvent, Context, Div, MouseButton,
    MouseDownEvent, PathBuilder, ScrollEvent, Window, WindowHandle, canvas, div, point,
    prelude::*, px, size,
};

use peekpad_core::Format;

use crate::app::Peekpad;
use crate::i18n::t;
use crate::theme::{self, TextTokens};
use crate::ui::ghost::{GHOST_HEIGHT, GHOST_WIDTH};
use crate::ui::icons::icon;
use crate::ui::tooltip::hint;

/// 拖动阈值与撕成新窗口的纵向容差（同 SheetLens DRAG_SLOP / TEAR_OFF_GAP）。
const DRAG_SLOP: f32 = 4.0;
const TEAR_OFF_GAP: f32 = 12.0;

#[derive(Clone, Debug)]
pub struct FileTabDragState {
    pub path: PathBuf,
    pub name: String,
    /// 按下时是否显示中的标签（幽灵窗活动态描边，同 SheetLens show_drag_ghost 的 active）。
    pub active: bool,
    /// 当前在下标（拖动过程中边拖边换位）。
    pub index: usize,
    pub start_x: f32,
    pub start_y: f32,
    pub last_x: f32,
    pub last_y: f32,
    pub moved: bool,
}

impl Peekpad {
    pub(crate) fn on_file_tab_press(
        &mut self,
        path: &PathBuf,
        name: &str,
        active: bool,
        index: usize,
        x: f32,
        y: f32,
    ) {
        self.file_tab_drag = Some(FileTabDragState {
            path: path.clone(),
            name: name.to_owned(),
            active,
            index,
            start_x: x,
            start_y: y,
            last_x: x,
            last_y: y,
            moved: false,
        });
    }

    /// 指针在文件标签上显示张开的手（同 SheetLens `cursor: grab`），拖动开始后显示
    /// 抓取中的握拳（`cursor: grabbing`）。GPUI 在 Windows 上把 OpenHand/ClosedHand
    /// 都映射成箭头，所以用 Win32 SetCursor 设 Chromium 的 .cur 光标（无头测试不碰系统光标）。
    pub(crate) fn update_file_cursor(
        &mut self,
        position: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        if cx.is_test() {
            return;
        }
        if self
            .file_tab_drag
            .as_ref()
            .is_some_and(|drag| drag.moved)
        {
            crate::native::set_drag_cursor(crate::native::DragCursor::Grabbing);
            return;
        }
        let x = position.x.as_f32();
        let y = position.y.as_f32();
        let over_tab = self
            .file_tab_rects
            .borrow()
            .iter()
            .any(|(_, left, top, width, height)| {
                x >= *left && x <= left + width && y >= *top && y <= top + height
            });
        if over_tab {
            crate::native::set_drag_cursor(crate::native::DragCursor::Grab);
        }
    }

    pub(crate) fn reorder_docs(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if from == to || from >= self.docs.len() || to >= self.docs.len() {
            return;
        }
        let active_path = self.active_doc().map(|doc| doc.path.clone());
        let doc = self.docs.remove(from);
        self.docs.insert(to, doc);
        if let Some(path) = active_path {
            self.active = self.docs.iter().position(|doc| doc.path == path);
        }
        cx.notify();
    }

    pub(crate) fn update_file_tab_drag(
        &mut self,
        x: f32,
        y: f32,
        _viewport: (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.file_tab_drag.as_mut() else {
            return;
        };
        drag.last_x = x;
        drag.last_y = y;
        if !drag.moved
            && (x - drag.start_x).abs() < DRAG_SLOP
            && (y - drag.start_y).abs() < DRAG_SLOP
        {
            return;
        }
        let starting = !drag.moved;
        drag.moved = true;
        let (name, active) = (drag.name.clone(), drag.active);
        // 指针离开按下点：显示独立置顶幽灵窗（同 SheetLens show_drag_ghost），
        // 之后每次移动只挪它的位置（同 move_drag_ghost）。
        if starting {
            self.start_file_drag_ghost(&name, active, window, cx);
        } else {
            self.move_file_drag_ghost(window, cx, false);
        }
        // 指针离开标签条上下容差：不换位，松手即撕成新窗口
        let strip = *self.file_tabs_strip_rect.borrow();
        if let Some((_, top, _, height)) = strip {
            if y < top - TEAR_OFF_GAP || y > top + height + TEAR_OFF_GAP {
                cx.notify();
                return;
            }
        }
        let rects = self.file_tab_rects.borrow();
        if rects.is_empty() {
            return;
        }
        let mut place = 0usize;
        for (ix, rect) in rects.iter().enumerate() {
            if x >= rect.1 + rect.3 / 2.0 {
                place = ix;
            }
        }
        let from = self.file_tab_drag.as_ref().map_or(0, |drag| drag.index);
        if place != from {
            if let Some(drag) = self.file_tab_drag.as_mut() {
                drag.index = place;
            }
            drop(rects);
            self.reorder_docs(from, place, cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn end_file_tab_drag(
        &mut self,
        x: f32,
        y: f32,
        viewport: (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.file_tab_drag.take() else {
            return;
        };
        self.file_tab_rects.borrow_mut().clear();
        // 幽灵窗先收起再判断落点（同 SheetLens 先隐藏 ghost 再 move_tab_to_window）。
        self.close_file_drag_ghost(cx);
        if drag.moved {
            let strip = *self.file_tabs_strip_rect.borrow();
            let outside_window = x < 0.0 || y < 0.0 || x >= viewport.0 || y >= viewport.1;
            let away = outside_window
                || strip.is_some_and(|(_, top, _, height)| {
                    y < top - TEAR_OFF_GAP || y > top + height + TEAR_OFF_GAP
                });
            if away {
                self.drop_file_tab(&drag, x, y, window, cx);
            }
        }
        cx.notify();
    }

    /// 松手在标签条之外：指针下有本应用的其他窗口就移交给它（同 SheetLens
    /// move_tab_to_window），否则在落点附近开新窗口（同 SheetLens open_in_new_window）。
    fn drop_file_tab(
        &mut self,
        drag: &FileTabDragState,
        x: f32,
        y: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(target) = self.peekpad_window_at(window, x, y, cx) {
            let moved = target.update(cx, |root, target_window, target_cx| {
                if let Ok(view) = root.view().clone().downcast::<Peekpad>() {
                    view.update(target_cx, |target, cx| {
                        target.open_path(drag.path.clone(), cx);
                    });
                }
                target_window.activate_window();
            });
            if moved.is_ok() {
                self.close_tabs_by_paths(&[drag.path.clone()], None, cx);
                return;
            }
        }
        let screen = window.bounds().origin + point(px(x), px(y));
        let bounds = crate::app::window_bounds_near(cx, screen);
        self.open_in_new_window_at(&drag.path, bounds, true, cx);
    }

    /// 显示跟随指针的独立置顶幽灵窗（同 SheetLens show_drag_ghost）：幽灵窗建一次复用，
    /// 已有就更新内容、挪到光标并重新显示；第一次拖拽才异步创建窗口。
    /// 创建是异步的：建好时这次拖拽还在就按当前全局光标挪到位，否则立即关掉。
    fn start_file_drag_ghost(
        &mut self,
        name: &str,
        active: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = crate::ui::ghost::DragGhostState {
            name: name.to_owned(),
            active,
        };
        if let Some(ghost) = crate::ui::ghost::ghost_window(cx) {
            let updated = ghost
                .downcast::<crate::ui::ghost::DragGhost>()
                .is_some_and(|typed| {
                    typed
                        .update(cx, |ghost: &mut crate::ui::ghost::DragGhost, _window, cx| {
                            ghost.state = state.clone();
                            cx.notify();
                        })
                        .is_ok()
                });
            if updated {
                self.move_file_drag_ghost(window, cx, true);
                return;
            }
            // 记录还在但窗口已经没了：清掉，下面重新建。
            cx.global_mut::<crate::ui::ghost::DragGhostWindow>().window = None;
        }
        self.file_drag_gen = self.file_drag_gen.wrapping_add(1);
        let generation = self.file_drag_gen;
        let (lx, ly) = self
            .file_tab_drag
            .as_ref()
            .map(|drag| (drag.last_x, drag.last_y))
            .unwrap_or((0.0, 0.0));
        let cursor = window.bounds().origin + point(px(lx), px(ly));
        let bounds = Bounds::new(
            point(
                cursor.x - px(GHOST_WIDTH / 2.0),
                cursor.y - px(GHOST_HEIGHT / 2.0),
            ),
            size(px(GHOST_WIDTH), px(GHOST_HEIGHT)),
        );
        let opened = crate::ui::ghost::open_drag_ghost(cx, bounds, state);
        let weak = cx.entity().downgrade();
        cx.spawn(async move |_this, cx| {
            let Ok(ghost) = opened.await else {
                return;
            };
            let keep = weak
                .update(cx, |this, _| {
                    this.file_drag_gen == generation
                        && this.file_tab_drag.as_ref().is_some_and(|drag| drag.moved)
                })
                .unwrap_or(false);
            if !keep {
                let _ = ghost.update(cx, |_, window, _| window.remove_window());
                return;
            }
            if let Some((hwnd, scale)) = ghost_frame(&ghost, cx) {
                if let Some(cursor) = crate::native::cursor_position() {
                    let (half_w, half_h) = ghost_half_extent(scale);
                    crate::native::move_window(hwnd, cursor.0 - half_w, cursor.1 - half_h);
                }
            }
            let handle: AnyWindowHandle = ghost.into();
            let _ = cx.update(|cx| {
                if cx.has_global::<crate::ui::ghost::DragGhostWindow>() {
                    cx.global_mut::<crate::ui::ghost::DragGhostWindow>().window = Some(handle);
                }
            });
        })
        .detach();
    }

    /// 幽灵窗跟着全局光标走（同 SheetLens move_drag_ghost）；`show` 为真时同时
    /// 不激活地把复用的隐藏窗口重新显示出来。
    fn move_file_drag_ghost(&mut self, _window: &mut Window, cx: &mut Context<Self>, show: bool) {
        let Some(ghost) = crate::ui::ghost::ghost_window(cx) else {
            return;
        };
        let Some(typed) = ghost.downcast::<crate::ui::ghost::DragGhost>() else {
            return;
        };
        let Some((hwnd, scale)) = ghost_frame(&typed, cx) else {
            return;
        };
        if let Some((cursor_x, cursor_y)) = crate::native::cursor_position() {
            let (half_w, half_h) = ghost_half_extent(scale);
            crate::native::move_window(hwnd, cursor_x - half_w, cursor_y - half_h);
        }
        if show {
            crate::native::show_window_no_activate(hwnd);
        }
    }

    /// 收起幽灵窗（同 SheetLens hide_drag_ghost）：真实窗口隐藏后留待下次拖拽复用；
    /// 无头测试窗口没有原生句柄，直接销毁并清掉记录（下次拖拽重建）。
    pub(crate) fn close_file_drag_ghost(&mut self, cx: &mut Context<Self>) {
        self.file_drag_gen = self.file_drag_gen.wrapping_add(1);
        let Some(ghost) = crate::ui::ghost::ghost_window(cx) else {
            return;
        };
        let hwnd = ghost
            .update(cx, |_, window, _| crate::native::native_handle(window))
            .ok()
            .flatten();
        match hwnd {
            Some(hwnd) => crate::native::hide_window(hwnd),
            None => {
                let _ = ghost.update(cx, |_, window, _| window.remove_window());
                if cx.has_global::<crate::ui::ghost::DragGhostWindow>() {
                    cx.global_mut::<crate::ui::ghost::DragGhostWindow>().window = None;
                }
            }
        }
    }

    /// 指针下本应用的其他 peekpad 窗口（跨窗口拖拽的落点）。
    /// 真实窗口按原生句柄做 z 序命中（跨显示器 DPI 也用系统物理坐标）；
    /// 无头测试窗口没有原生句柄，按各窗口的屏幕逻辑范围判断。
    fn peekpad_window_at(
        &mut self,
        window: &mut Window,
        x: f32,
        y: f32,
        cx: &mut Context<Self>,
    ) -> Option<WindowHandle<gpui_component::Root>> {
        let source = window.window_handle();
        let source_bounds = window.bounds();
        let native = crate::native::native_handle(window).is_some();
        let candidates: Vec<(AnyWindowHandle, WindowHandle<gpui_component::Root>)> = cx
            .windows()
            .into_iter()
            .filter(|handle| *handle != source)
            .filter_map(|handle| {
                handle
                    .downcast::<gpui_component::Root>()
                    .map(|typed| (handle, typed))
            })
            .collect();
        if candidates.is_empty() {
            return None;
        }
        if native {
            let cursor = crate::native::cursor_position()?;
            // 源窗口也放进候选（类型记为 None）：指针下最上面是本窗口时（拖在本窗口
            // 非标签条的地方松手）不算其他窗口，同 SheetLens 落回自己身上即撕成新窗口，
            // 不穿透到后面的窗口。
            let mut pairs: Vec<(isize, Option<WindowHandle<gpui_component::Root>>)> = Vec::new();
            if let Some(hwnd) = crate::native::native_handle(window) {
                pairs.push((hwnd, None));
            }
            for (handle, typed) in candidates {
                if let Ok(Some(hwnd)) =
                    handle.update(cx, |_, window, _| crate::native::native_handle(window))
                {
                    pairs.push((hwnd, Some(typed)));
                }
            }
            let hwnds: Vec<isize> = pairs.iter().map(|(hwnd, _)| *hwnd).collect();
            let hit = crate::native::window_under_cursor(cursor, &hwnds)?;
            return pairs
                .into_iter()
                .find(|(hwnd, _)| *hwnd == hit)
                .and_then(|(_, typed)| typed);
        }
        let screen = source_bounds.origin + point(px(x), px(y));
        for (handle, typed) in candidates {
            let hit = handle
                .update(cx, |_, window, _| window.bounds().contains(&screen))
                .unwrap_or(false);
            if hit {
                return Some(typed);
            }
        }
        None
    }
}

/// 幽灵窗半宽半高（物理像素，按幽灵窗所在显示器的缩放，把窗口中心对准光标）。
fn ghost_half_extent(scale: f32) -> (i32, i32) {
    (
        (GHOST_WIDTH * scale / 2.0).round() as i32,
        (GHOST_HEIGHT * scale / 2.0).round() as i32,
    )
}

/// 幽灵窗的原生句柄与所在显示器缩放（无头测试窗口没有原生句柄，返回 None）。
fn ghost_frame(
    ghost: &WindowHandle<crate::ui::ghost::DragGhost>,
    cx: &mut impl gpui::AppContext,
) -> Option<(isize, f32)> {
    ghost
        .update(cx, |_, window, _| {
            crate::native::native_handle(window).map(|hwnd| (hwnd, window.scale_factor()))
        })
        .ok()
        .flatten()
}

/// 活动标签底部的 Chrome 式凹弧“脚”：10×10 方块内画圆外区域（对应 SheetLens
/// `radial-gradient(circle at 0 0, transparent 9.5px, var(--background) 10px)`）。
fn tab_foot(left: bool) -> AnyElement {
    let size = 10.0f32;
    let k = 0.552_284_8f32 * size;
    let mut canvas_el = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let x = bounds.origin.x.as_f32();
            let y = bounds.origin.y.as_f32();
            let mut pb = PathBuilder::fill();
            if left {
                pb.move_to(point(px(x), px(y + size)));
                pb.cubic_bezier_to(
                    point(px(x + size), px(y)),
                    point(px(x + k), px(y + size)),
                    point(px(x + size), px(y + size - k)),
                );
                pb.line_to(point(px(x + size), px(y + size)));
                pb.close();
            } else {
                pb.move_to(point(px(x + size), px(y + size)));
                pb.cubic_bezier_to(
                    point(px(x), px(y)),
                    point(px(x + size - k), px(y + size)),
                    point(px(x), px(y + size - k)),
                );
                pb.line_to(point(px(x), px(y + size)));
                pb.close();
            }
            if let Ok(path) = pb.build() {
                window.paint_path(path, theme::background());
            }
        },
    )
    .absolute()
    .bottom(px(-2.0))
    .size(px(size));
    canvas_el = if left {
        canvas_el.left(px(-size))
    } else {
        canvas_el.right(px(-size))
    };
    canvas_el.into_any_element()
}

/// 顶部文件标签栏，对应 SheetLens FileTabs：菜单按钮 + 首页 + 可滚动文件标签 + 打开的文件列表 + “+”。
pub fn render(app: &Peekpad, cx: &mut Context<Peekpad>) -> Div {
    app.file_tab_rects.borrow_mut().clear();
    let strip_capture = app.file_tabs_strip_rect.clone();
    let strip_bounds = canvas(
        move |bounds, _window, _cx| {
            *strip_capture.borrow_mut() = Some((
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
    let mut row = div()
        .relative()
        .flex()
        .items_stretch()
        .h(px(40.0))
        .flex_shrink_0()
        .border_b_1()
        .border_color(theme::border())
        .bg(theme::file_tabs_bg());

    // 应用菜单按钮
    row = row.child(
        div()
            .id("app-menu")
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .px(px(8.0))
            .border_r_1()
            .border_color(theme::border())
            .text_color(theme::muted_foreground())
            .tooltip(hint(t("toolbar.menu")))
            .hover(|style| style.bg(theme::accent().alpha(0.4)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.focus_handle, cx);
                    let vp = window.viewport_size();
                    this.open_app_menu(
                        0.0,
                        44.0,
                        (vp.width.as_f32(), vp.height.as_f32()),
                        cx,
                    );
                }),
            )
            .child(icon("menu", 14.0, theme::muted_foreground())),
    );

    // 首页标签
    let at_home = app.active.is_none();
    let mut home = div()
        .id("home-tab")
        .relative()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(6.0))
        .mt(px(6.0))
        .rounded_t(px(theme::RADIUS_LG))
        .border_b_2()
        .px(px(12.0))
        .ui_body()
        .tooltip(hint(t("tabs.home")))
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.active = None;
            cx.notify();
        }))
        .child(icon(
            "home",
            14.0,
            if at_home {
                theme::foreground()
            } else {
                theme::muted_foreground()
            },
        ))
        .child(div().min_w_0().truncate().child(t("tabs.home")));
    home = if at_home {
        home.child(tab_foot(true))
            .child(tab_foot(false))
            .border_color(theme::primary())
            .bg(theme::background())
            .text_color(theme::foreground())
    } else {
        home.border_color(gpui::transparent_black())
            .text_color(theme::muted_foreground())
            .hover(|style| style.bg(theme::accent().alpha(0.4)))
    };
    row = row.child(home);

    // 可横向滚动的文件标签条
    let mut scroller = div()
        .id("file-tabs-scroll")
        .flex()
        .items_stretch()
        .flex_1()
        .min_w_0()
        .h_full()
        .px(px(10.0))
        .overflow_x_scroll()
        .track_scroll(&app.file_tabs_scroll)
        .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| {
            let delta = ev.delta.pixel_delta(px(24.0));
            let dx = if delta.x.as_f32().abs() > 0.01 {
                delta.x.as_f32()
            } else {
                delta.y.as_f32()
            };
            if dx.abs() < 0.01 {
                return;
            }
            let max = this.file_tabs_scroll.max_offset().x.as_f32();
            if max <= 0.5 {
                return;
            }
            // ScrollHandle 的 offset 是内容平移量（向已滚动方向为负）。
            let cur = -this.file_tabs_scroll.offset().x.as_f32();
            let next = (cur - dx).clamp(0.0, max);
            this.file_tabs_scroll
                .set_offset(point(px(-next), px(0.0)));
            cx.notify();
        }))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                if ev.click_count < 2 {
                    return;
                }
                let x = ev.position.x.as_f32();
                let y = ev.position.y.as_f32();
                let on_tab = this.file_tab_rects.borrow().iter().any(|rect| {
                    x >= rect.1 && x <= rect.1 + rect.3 && y >= rect.2 && y <= rect.2 + rect.4
                });
                if !on_tab {
                    this.open_dialog(window, cx);
                }
            }),
        );

    for (index, doc) in app.docs.iter().enumerate() {
        let is_active = app.active == Some(index);
        let rects_capture = app.file_tab_rects.clone();
        let capture_path = doc.path.clone();
        let bounds_canvas = canvas(
            move |bounds, _window, _cx| {
                rects_capture.borrow_mut().push((
                    capture_path.clone(),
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
        let tab_path = doc.path.clone();
        let tab_name = doc.name.clone();
        let close_color = if is_active {
            theme::foreground()
        } else {
            theme::muted_foreground()
        };
        let mut tab = div()
            .id(("file-tab", index))
            .group("file-tab")
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(6.0))
            .mt(px(6.0))
            .max_w(px(256.0))
            .rounded_t(px(theme::RADIUS_LG))
            .border_b_2()
            .px(px(12.0))
            .py(px(4.0))
            .ui_body()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    this.on_file_tab_press(
                        &tab_path,
                        &tab_name,
                        is_active,
                        index,
                        ev.position.x.as_f32(),
                        ev.position.y.as_f32(),
                    );
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.active = Some(index);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener({
                    let path = doc.path.clone();
                    move |this, ev: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        let vp = window.viewport_size();
                        this.open_file_tab_menu(
                            &path,
                            ev.position.x.as_f32(),
                            ev.position.y.as_f32(),
                            (vp.width.as_f32(), vp.height.as_f32()),
                            cx,
                        );
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.close_tab(index, cx);
                    cx.notify();
                }),
            )
            .child(icon(
                match doc.doc.format() {
                    Format::Excel => "file-spreadsheet",
                    Format::Image => "image",
                    Format::Pdf | Format::Text | Format::Markdown | Format::Html => "file-text",
                    Format::Binary => "file",
                },
                14.0,
                if is_active {
                    theme::foreground()
                } else {
                    theme::muted_foreground()
                },
            ));
        if is_active {
            tab = tab.child(tab_foot(true)).child(tab_foot(false));
        }
        let mut close_btn = div()
            .id(("file-tab-close", index))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .rounded_full()
            .opacity(if is_active { 0.6 } else { 0.35 })
            .hover(|style| style.bg(theme::accent()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.close_tab(index, cx);
                cx.notify();
            }))
            .child(icon("x", 12.0, close_color));
        if !is_active {
            close_btn = close_btn
                .group_hover("file-tab", |style| style.opacity(0.7));
        }
        tab = tab
            .child(
                div()
                    .id(("file-tab-name", index))
                    .min_w_0()
                    .flex_shrink(1.0)
                    .truncate()
                    .tooltip(hint(doc.path.display().to_string()))
                    .child(doc.name.clone()),
            )
            .child(close_btn);
        tab = if is_active {
            tab.border_color(theme::primary())
                .bg(theme::background())
                .text_color(theme::foreground())
        } else {
            tab.border_color(gpui::transparent_black())
                .text_color(theme::muted_foreground())
                .hover(|style| {
                    style
                        .bg(theme::accent().alpha(0.4))
                        .text_color(theme::foreground())
                })
        };
        tab = tab.child(bounds_canvas);
        if app
            .file_tab_drag
            .as_ref()
            .is_some_and(|drag| drag.moved && drag.path == doc.path)
        {
            // 被拖动的标签半透明（同 SheetLens `opacity-70`；手型光标由 update_file_cursor 设）
            tab = tab.opacity(0.7);
        }
        scroller = scroller.child(tab);
    }
    // 活动文件标签变化时滚入视野。
    if let Some(active) = app.active {
        let active_path = app.docs.get(active).map(|doc| doc.path.clone());
        if let Some(path) = active_path {
            let mut last = app.last_file_tab.borrow_mut();
            if last.as_ref() != Some(&path) {
                *last = Some(path);
                app.file_tabs_scroll.scroll_to_item(active);
            }
        }
    }
    row = row.child(scroller);

    // “已打开的文件”下拉按钮与菜单：只在标签条溢出时出现（同 SheetLens）
    let overflowing = app.file_tabs_scroll.max_offset().x.as_f32() > 0.5;
    if overflowing || app.file_list_open {
        row = row.child(
            div()
                .id("open-files-list")
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .border_l_1()
                .border_color(theme::border())
                .px(px(8.0))
                .text_color(theme::muted_foreground())
                .tooltip(hint(t("tabs.list")))
                .hover(|style| style.bg(theme::accent().alpha(0.4)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.file_list_open = !this.file_list_open;
                        cx.notify();
                    }),
                )
                .child(icon("chevron-down", 14.0, theme::muted_foreground())),
        );
    }

    // “打开另一个文件”
    row = row.child(
        div()
            .id("open-another")
            .flex()
            .flex_shrink_0()
            .items_center()
            .border_l_1()
            .border_color(theme::border())
            .px(px(8.0))
            .text_color(theme::muted_foreground())
            .tooltip(hint(t("tabs.openAnother")))
            .hover(|style| style.bg(theme::accent().alpha(0.4)))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_dialog(window, cx)))
            .child(icon("plus", 14.0, theme::muted_foreground())),
    );
    row = row.child(strip_bounds);

    if app.file_list_open {
        let mut panel = div()
            .id("open-files-panel")
            .occlude()
            .absolute()
            .right(px(30.0))
            .top(px(38.0))
            .w(px(224.0))
            .max_h(px(320.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(px(4.0))
            .rounded(px(theme::RADIUS_LG))
            .border_1()
            .border_color(theme::foreground().alpha(0.10))
            .bg(theme::popover())
            .shadow_md()
            .ui_body()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
            )
            .child(
                div()
                    .px(px(6.0))
                    .py(px(4.0))
                    .ui_aux()
                    .text_color(theme::muted_foreground())
                    .child(t("tabs.list")),
            );
        for (index, doc) in app.docs.iter().enumerate() {
            let is_active = app.active == Some(index);
            let mut item = div()
                .id(("open-files-item", index))
                .flex()
                .items_center()
                .gap(px(6.0))
                .h(px(26.0))
                .px(px(6.0))
                .rounded(px(theme::RADIUS_MD))
                .hover(|style| style.bg(theme::accent()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.active = Some(index);
                        this.file_list_open = false;
                        cx.notify();
                    }),
                )
                .child(if is_active {
                    icon("check", 14.0, theme::foreground())
                } else {
                    div().size(px(14.0)).into_any_element()
                })
                .child(div().flex_1().min_w_0().truncate().child(doc.name.clone()))
                .child(
                    div()
                        .id(("open-files-close", index))
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .size(px(18.0))
                        .rounded_full()
                        .hover(|style| style.bg(theme::accent()))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.close_tab(index, cx);
                                cx.notify();
                            }),
                        )
                        .child(icon("x", 12.0, theme::muted_foreground())),
                );
            if is_active {
                item = item.bg(theme::accent());
            }
            panel = panel.child(item);
        }
        // 首页永远排在最后一行，没有关闭按钮（同 SheetLens OpenFilesList）。
        panel = panel.child(
            div()
                .id("open-files-home")
                .flex()
                .items_center()
                .gap(px(6.0))
                .h(px(26.0))
                .px(px(6.0))
                .rounded(px(theme::RADIUS_MD))
                .hover(|style| style.bg(theme::accent()))
                .when(at_home, |row| row.bg(theme::accent()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.active = None;
                        this.file_list_open = false;
                        cx.notify();
                    }),
                )
                .child(if at_home {
                    icon("check", 14.0, theme::foreground())
                } else {
                    div().size(px(14.0)).into_any_element()
                })
                .child(t("tabs.home")),
        );
        // 延迟到主界面之后绘制，否则下方功能区会盖住标签条的下拉列表
        row = row.child(gpui::deferred(panel));
    }
    row
}
