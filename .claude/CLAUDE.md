# 项目约定（本机）

- 编译 debug/release 时如果 `peekpad.exe` 正在运行占用了 `target/debug/peekpad.exe` 或 `target/release/peekpad.exe`，可以直接先关闭正在运行的 `peekpad.exe`，等编译完成后再重新启动对应版本的 `peekpad.exe`，不需要等用户手动关闭。
