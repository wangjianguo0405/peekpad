// 以 Windows GUI 子系统启动，双击 exe 时不再附带弹出控制台窗口。
#![windows_subsystem = "windows"]

use std::path::PathBuf;

use gpui_platform::application;

fn main() {
    let initial_file = std::env::args_os().nth(1).map(PathBuf::from);
    application()
        .with_assets(peekpad::ui::icons::Assets)
        .run(move |cx| peekpad::app::run(cx, initial_file));
}
