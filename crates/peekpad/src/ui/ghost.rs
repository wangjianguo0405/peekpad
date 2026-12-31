//! 拖拽文件标签时跟随指针的独立置顶幽灵小窗（对应 SheetLens `ghost.ts` / `ghost.html`）。
//! 窗口是透明、无边框、不抢焦点的置顶 PopUp 小窗，内容是一枚文件标签样式的 chip；
//! 与 SheetLens 一样窗口建一次后复用：松手用 Win32 `ShowWindow` 隐藏，下次拖拽挪到
//! 当前全局光标再显示；任一窗口关闭时销毁（下次需要再建）。

use gpui::{
    AnyWindowHandle, App, Bounds, BoxShadow, Context, FontWeight, Global, Pixels, Render,
    Subscription, Task, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind,
    WindowOptions, div, hsla, prelude::*, px, rgb,
};

use crate::theme;
use crate::ui::icons::icon;

/// 幽灵窗的逻辑尺寸（同 SheetLens GHOST_WIDTH / GHOST_HEIGHT）。
pub const GHOST_WIDTH: f32 = 260.0;
pub const GHOST_HEIGHT: f32 = 40.0;

/// 幽灵窗当前内容：文件名与是否活动标签（同 SheetLens `DragGhostState`）。
#[derive(Clone, Default)]
pub struct DragGhostState {
    pub name: String,
    pub active: bool,
}

pub struct DragGhost {
    pub state: DragGhostState,
}

impl DragGhost {
    pub fn new(state: DragGhostState) -> Self {
        Self { state }
    }
}

/// 幽灵窗的全局记录（同 SheetLens 后端的 `drag_ghost_window` / `destroy_drag_ghost`）：
/// 所有窗口共用一扇幽灵窗，任一窗口关闭时销毁（隐藏的幽灵窗不能把应用留住）。
#[derive(Default)]
pub struct DragGhostWindow {
    pub window: Option<AnyWindowHandle>,
    _window_closed: Option<Subscription>,
}

impl Global for DragGhostWindow {}

/// 确保幽灵窗全局状态与窗口关闭观察者已注册（Peekpad::new 调用）。
pub fn ensure_ghost(cx: &mut App) {
    if cx.has_global::<DragGhostWindow>() {
        return;
    }
    cx.set_global(DragGhostWindow::default());
    let subscription = cx.on_window_closed(|cx, closed| {
        if !cx.has_global::<DragGhostWindow>() {
            return;
        }
        let ghost = cx.global_mut::<DragGhostWindow>().window.take();
        if let Some(ghost) = ghost {
            if ghost.window_id() != closed {
                let _ = ghost.update(cx, |_, window, _| window.remove_window());
            }
        }
    });
    cx.global_mut::<DragGhostWindow>()._window_closed = Some(subscription);
}

/// 当前的幽灵窗句柄（已建且未销毁时）。
pub fn ghost_window(cx: &App) -> Option<AnyWindowHandle> {
    if !cx.has_global::<DragGhostWindow>() {
        return None;
    }
    cx.global::<DragGhostWindow>().window
}

/// 打开幽灵窗：透明背景、置顶、不激活不抢焦点、固定尺寸（同 SheetLens drag_ghost_window）。
pub fn open_drag_ghost(
    cx: &mut App,
    bounds: Bounds<Pixels>,
    state: DragGhostState,
) -> Task<gpui::Result<WindowHandle<DragGhost>>> {
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            kind: WindowKind::PopUp,
            focus: false,
            show: true,
            is_resizable: false,
            is_minimizable: false,
            is_movable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            ..Default::default()
        },
        move |window, cx| {
            // GPUI 用 dwStyle=0 建的 PopUp 会被 Windows 补成带标题栏的窗口，这里改成真正无边框；
            // 无边框后立即把窗口中心放到当前光标上，避免首帧偏一下再被异步任务挪正。
            crate::native::make_borderless_popup(window);
            if let (Some(hwnd), Some((cursor_x, cursor_y))) = (
                crate::native::native_handle(window),
                crate::native::cursor_position(),
            ) {
                let scale = window.scale_factor();
                let half_w = (GHOST_WIDTH * scale / 2.0).round() as i32;
                let half_h = (GHOST_HEIGHT * scale / 2.0).round() as i32;
                crate::native::move_window(hwnd, cursor_x - half_w, cursor_y - half_h);
            }
            cx.new(|_cx| DragGhost::new(state))
        },
    )
}

impl Render for DragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        // chip 样式对齐 SheetLens ghost.html：白底、1px #d4d4d8 边框、6px 圆角、
        // 0 4px 14px rgb(0 0 0 / 18%) 阴影、12px #18181b 文字；活动标签只在底部
        // 画 2px 绿色条（border-bottom 2px #107c41）并加粗，其余边保持灰色边框。
        // GPUI 不支持逐边边框颜色：外边一层圆角裁切，里面叠 1px 灰色边框层，
        // 活动时再在底部叠 2px 绿条盖住底部边框。
        let mut chip = div()
            .relative()
            .overflow_hidden()
            .flex()
            .items_center()
            .gap(px(4.0))
            .max_w(px(236.0))
            .h(px(27.0))
            .px(px(8.0))
            .rounded(px(6.0))
            .bg(rgb(0xffffff))
            .shadow(vec![
                BoxShadow::new(px(0.0), px(4.0), hsla(0.0, 0.0, 0.0, 0.18)).blur_radius(px(14.0))
            ])
            .text_size(theme::ui_px(12.0))
            .text_color(rgb(0x18181b))
            .font(theme::ui_font(if self.state.active {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            }))
            .whitespace_nowrap()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(rgb(0xd4d4d8)),
            )
            .child(div().min_w_0().truncate().child(self.state.name.clone()))
            .child(icon("x", 12.0, rgb(0x18181b).alpha(0.5)));
        if self.state.active {
            chip = chip.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(2.0))
                    .rounded_b(px(6.0))
                    .bg(theme::primary()),
            );
        }
        div()
            .id("drag-ghost")
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(chip)
    }
}
