//! 多窗口与跨窗口拖拽用到的原生窗口辅助。
//!
//! Windows 下通过 HWND 移动独立幽灵窗、读全局光标并命中指针下的窗口；
//! 无头测试的 TestWindow 没有原生句柄（raw-window-handle 返回 NotSupported），
//! 相关调用全部退化为 None，由调用方回落到按窗口逻辑范围判断。

use gpui::Window;

/// GPUI 窗口的原生句柄（Windows 下即 HWND）；无头测试窗口没有，返回 None。
pub fn native_handle(window: &Window) -> Option<isize> {
    #[cfg(windows)]
    {
        use raw_window_handle::RawWindowHandle;
        // `Window` 自带的 `window_handle()` 返回 GPUI 的 AnyWindowHandle，这里要的是原生句柄。
        let handle = raw_window_handle::HasWindowHandle::window_handle(window).ok()?;
        match handle.as_raw() {
            RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
            _ => None,
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        None
    }
}

/// 全局光标位置（屏幕物理像素）。
pub fn cursor_position() -> Option<(i32, i32)> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
        let mut point = POINT::default();
        GetCursorPos(&mut point).ok()?;
        Some((point.x, point.y))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// 把原生窗口移到屏幕物理坐标 (x, y)：不改尺寸、不激活、保持置顶。
pub fn move_window(handle: isize, x: i32, y: i32) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSIZE, SetWindowPos,
        };
        let _ = SetWindowPos(
            HWND(handle as *mut core::ffi::c_void),
            Some(HWND_TOPMOST),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
    #[cfg(not(windows))]
    {
        let _ = (handle, x, y);
    }
}

/// 显示窗口但不激活不抢焦点（SW_SHOWNOACTIVATE），用于复用的幽灵窗。
pub fn show_window_no_activate(handle: isize) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindow};
        let _ = ShowWindow(HWND(handle as *mut core::ffi::c_void), SW_SHOWNOACTIVATE);
    }
    #[cfg(not(windows))]
    {
        let _ = handle;
    }
}

/// 隐藏窗口（SW_HIDE），用于松手后收起复用的幽灵窗。
pub fn hide_window(handle: isize) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
        let _ = ShowWindow(HWND(handle as *mut core::ffi::c_void), SW_HIDE);
    }
    #[cfg(not(windows))]
    {
        let _ = handle;
    }
}

/// 把 GPUI 的 PopUp 窗口修成真正的无边框弹窗。
///
/// GPUI 在 Windows 上用 `dwStyle = 0` 创建 PopUp，系统把 0 当作 `WS_OVERLAPPED` 自动补上
/// 标题栏/边框：外框比内容大一圈（多出约一个标题栏高度的非客户区），内容被挤到偏右下，
/// 按外框用 `SetWindowPos` 定位时幽灵窗就偏离指针。这里去掉标题栏/边框样式、补 `WS_POPUP`，
/// 再把外框缩回请求的逻辑尺寸。
pub fn make_borderless_popup(window: &Window) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::{HWND, RECT};
        use windows::Win32::UI::WindowsAndMessaging::{
            GWL_STYLE, GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST, SWP_FRAMECHANGED,
            SWP_NOACTIVATE, SetWindowLongPtrW, SetWindowPos, WS_BORDER, WS_CAPTION,
            WS_CLIPSIBLINGS, WS_DLGFRAME, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU,
            WS_THICKFRAME,
        };
        let Some(handle) = native_handle(window) else {
            return;
        };
        let hwnd = HWND(handle as *mut core::ffi::c_void);
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return;
        }
        let scale = window.scale_factor();
        let size = window.bounds().size;
        let width = (size.width.as_f32() * scale).round() as i32;
        let height = (size.height.as_f32() * scale).round() as i32;
        let frame = WS_CAPTION.0
            | WS_THICKFRAME.0
            | WS_SYSMENU.0
            | WS_MINIMIZEBOX.0
            | WS_MAXIMIZEBOX.0
            | WS_BORDER.0
            | WS_DLGFRAME.0
            | WS_CLIPSIBLINGS.0;
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        SetWindowLongPtrW(hwnd, GWL_STYLE, ((style & !frame) | WS_POPUP.0) as isize);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            rect.left,
            rect.top,
            width,
            height,
            SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
}

/// 拖拽文件标签时用的手型光标（同 SheetLens CSS 的 `cursor: grab` / `grabbing`）。
/// 系统光标里没有抓取/握拳形状，这两个 .cur 取自 Chromium 的 `ui/resources/cursors/`
/// （Chromium BSD-3-Clause 许可；WebView2 的 grab/grabbing 显示的就是它们）。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DragCursor {
    Grab,
    Grabbing,
}

#[cfg(windows)]
const HAND_GRAB_CUR: &[u8] = include_bytes!("../assets/cursors/hand_grab.cur");
#[cfg(windows)]
const HAND_GRABBING_CUR: &[u8] = include_bytes!("../assets/cursors/hand_grabbing.cur");

/// 把系统光标设为张开的手（Grab）或抓取中的握拳（Grabbing）。
/// GPUI 在 Windows 上把 OpenHand/ClosedHand 都映射成箭头，所以在原始鼠标移动监听里
/// 每次移动后 `SetCursor` 设回（无头测试不调用，不碰系统光标）。
pub fn set_drag_cursor(kind: DragCursor) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{HCURSOR, SetCursor};
        if let Some(handle) = hand_cursor(kind) {
            unsafe {
                let _ = SetCursor(Some(HCURSOR(handle as *mut core::ffi::c_void)));
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = kind;
    }
}

/// 首次需要时加载嵌入的 .cur 并缓存：写到临时文件交给系统解析热点/位图，加载后删掉。
#[cfg(windows)]
fn hand_cursor(kind: DragCursor) -> Option<isize> {
    use std::cell::Cell;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::WindowsAndMessaging::{HCURSOR, LoadCursorFromFileW};
    thread_local! {
        static GRAB: Cell<isize> = const { Cell::new(0) };
        static GRABBING: Cell<isize> = const { Cell::new(0) };
    }
    let (bytes, cell, tag) = match kind {
        DragCursor::Grab => (HAND_GRAB_CUR, &GRAB, "grab"),
        DragCursor::Grabbing => (HAND_GRABBING_CUR, &GRABBING, "grabbing"),
    };
    cell.with(|slot| {
        let existing = slot.get();
        if existing != 0 {
            return Some(existing);
        }
        let path = std::env::temp_dir().join(format!(
            "peekpad-cursor-{}-{tag}.cur",
            std::process::id()
        ));
        if std::fs::write(&path, bytes).is_err() {
            return None;
        }
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let loaded: windows::core::Result<HCURSOR> =
            unsafe { LoadCursorFromFileW(windows::core::PCWSTR(wide.as_ptr())) };
        let _ = std::fs::remove_file(&path);
        let handle = loaded.ok()?;
        let raw = handle.0 as isize;
        slot.set(raw);
        Some(raw)
    })
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn chromium_hand_cursors_load_with_32bit_bitmaps_and_hotspots() {
        use windows::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW, HGDIOBJ};
        use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, HICON, ICONINFO};
        for kind in [DragCursor::Grab, DragCursor::Grabbing] {
            let handle = hand_cursor(kind).expect("embedded cursor loads");
            let mut info = ICONINFO::default();
            unsafe { GetIconInfo(HICON(handle as *mut core::ffi::c_void), &mut info) }
                .expect("cursor icon info");
            assert_eq!((info.xHotspot, info.yHotspot), (13, 13));
            let mut bm = BITMAP::default();
            let got = unsafe {
                GetObjectW(
                    HGDIOBJ(info.hbmColor.0),
                    std::mem::size_of::<BITMAP>() as i32,
                    Some(&mut bm as *mut _ as *mut _),
                )
            };
            assert!(got > 0, "color bitmap readable");
            assert_eq!((bm.bmWidth, bm.bmHeight, bm.bmBitsPixel), (32, 32, 32));
            unsafe {
                let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
                let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
            }
        }
    }
}

/// 指针下沿 z 序（自上而下）第一个属于 `hwnds` 的顶层窗口。
/// 幽灵窗与子窗口不在 `hwnds` 里，挡在目标窗口上面的会被跳过继续往下找。
pub fn window_under_cursor(cursor: (i32, i32), hwnds: &[isize]) -> Option<isize> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::{
            GA_ROOT, GW_HWNDNEXT, GetAncestor, GetWindow, WindowFromPoint,
        };
        let mut under = WindowFromPoint(POINT {
            x: cursor.0,
            y: cursor.1,
        });
        while !under.is_invalid() {
            let root = GetAncestor(under, GA_ROOT);
            let root = if root.is_invalid() { under } else { root };
            let raw = root.0 as isize;
            if hwnds.contains(&raw) {
                return Some(raw);
            }
            match GetWindow(root, GW_HWNDNEXT) {
                Ok(next) => under = next,
                Err(_) => break,
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        let _ = (cursor, hwnds);
        None
    }
}
