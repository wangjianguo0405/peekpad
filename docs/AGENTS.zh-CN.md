# AGENTS.md

[English](../AGENTS.md) | **简体中文**

## 项目

**Peekpad** —— 本地优先、只读的 Windows 多格式查看器（Rust edition 2024 + GPUI 0.3，Cargo workspace）。它是 SheetLens 的原生 Rust/GPUI 版本：工作簿行为按文件逐项与 SheetLens 对齐，Excel 解析核心（`peekpad-excel`）从 SheetLens 移植，行为一致。

- 工作簿（`xlsx`、`xlsm`、`xls`、`xlsb`、`ods`）按 Excel 的呈现方式渲染版式、合并、边框、填充、字体、数字格式、条件格式、批注、数据验证、分级显示、冻结/拆分窗格、打印区域分页，以及浮在单元格上的形状与内嵌图片。
- 其他格式：纯文本、Markdown、PDF、图片，以及未知二进制文件的十六进制预览。
- 文档只读：格式、标记、隐藏行列、工作表颜色、形状偏移、筛选等只活在会话里，从不写回文件。

## 命令

```bash
cargo run -p peekpad                # 调试运行
cargo build -p peekpad --release    # 生成 target/release/peekpad.exe
cargo check --workspace --all-targets
cargo test --workspace
```

## 测试

- `cargo test --workspace` 运行全部测试：lib 单测、`grid_logic`、无头界面测试（`crates/peekpad/tests/headless_ui.rs`）以及各解析 crate。
- 无头界面测试用 GPUI `TestAppContext` / `VisualTestContext`，不得创建真实窗口，也不得碰系统鼠标、键盘或前台焦点。验证界面时不要模拟真实键鼠——用无头测试，或只读 Win32 状态/屏幕位图差分的探针。
- 测试夹具由 `crates/peekpad/tests/common` 在临时目录生成合成文件；不要把真实文档内容（表名、编号、单元格原文、本机路径）写进代码、测试、样本或文档。
- `peekpad-excel` 里的 `#[ignore]` 测试通过 `SHEETLENS_XLSX` 读取开发者本机工作簿，只在显式请求时运行。

## 技术栈

- Rust 2024、GPUI 0.3（`gpui`、`gpui_platform`），仅 Windows 11
- Windows API 经 `windows = "0.62"`（`Win32_Foundation`、`Win32_Graphics_Gdi`、`Win32_UI_WindowsAndMessaging`）、`winreg`、`raw-window-handle`
- `peekpad-excel`：calamine、quick-xml、zip、chrono、regex；`peekpad-pdf`：hayro；`peekpad-markdown`：pulldown-cmark；`peekpad-text`：encoding_rs、chardetng

## 目录

- `crates/peekpad/src/app.rs` —— `Peekpad` 窗口视图与应用状态：打开的文档、标签、会话持久化、撤销/重做、查找、更新检查、菜单与浮层；`open_peekpad_window` 负责同进程开窗
- `crates/peekpad/src/store.rs` —— 共享工作簿 Store（同一路径的各窗口共用已解析工作簿、所有者窗口集合、最后一个所有者放手时释放）
- `crates/peekpad/src/native.rs` —— Win32 辅助：HWND、全局光标、移动/显示拖拽幽灵窗、PopUp 无边框修正、指针下窗口命中、Chromium grab/grabbing 光标
- `crates/peekpad/src/ui/` —— `panels/`（功能区、文件/工作表标签、侧栏、公式栏、状态栏、查找、滚动条）、`pages/welcome/`（`mod`/`file_tree`/`sidebar`/`rows`/`table`，首页数据模型在非 UI 层 `src/home/{entries,tree}`）、`menus/`、`dialogs/`、`ghost.rs`（独立置顶幽灵窗）、`shell.rs`、`icons.rs`、`text_field.rs`、`tooltip.rs`、`clipboard.rs`
- `crates/peekpad/src/views/excel/` —— 画布网格：`model`、`geometry`、`style`、`prepare`、`paint`、`decor`、`borders`、`text`、`shapes`、`session`、`sheets`、`input`、`copy_html`、`paging`
- `crates/peekpad/src/views/` —— 纯文本/Markdown、PDF、图片视图
- `crates/peekpad/locales/` —— 三种界面语言（`en.json`、`zh-CN.json`、`ja.json`）；`crates/peekpad/assets/cursors/` —— Chromium 的 `hand_grab.cur` / `hand_grabbing.cur` 及许可说明
- `crates/peekpad-core/src/` —— 格式识别与 `Document`
- `crates/peekpad-excel/src/` —— 移植自 SheetLens 的模块：`excel/`（读取、检索、筛选）、`layout/`、`numfmt/`、`formula/`、`cond/`、`drawing/`、`media.rs`
- `docs/` —— 结构图、顶层文档的译文，以及 `SHEETLENS_ALIGNMENT.md`

按目录与文件的详细结构见 [`docs/architecture.md`](architecture.md)；构建、测试与视觉核对见 [`DEVELOPMENT.md`](../DEVELOPMENT.md)；发版见 [`RELEASING.md`](../RELEASING.md)。

## 约定

- 遵循项目现有做法，与相邻代码保持一致。
- 改动尽量少而集中；非必要不引入新依赖。
- 界面文案三语同步新增、键名一致（`crates/peekpad/locales/en.json`、`zh-CN.json`、`ja.json`）；i18n 测试校验键与占位符数量一致。
- 右键菜单共用一套固定分类顺序（条目自身动作 → 树展开/折叠 → 复制 → 位置/打开 → 固定/重命名 → 关闭等破坏性操作在前置分隔线之后）。
- Windows 专属代码放在 `#[cfg(windows)]` 下并保留空实现回退；无头测试窗口没有原生句柄（`native_handle` 返回 `None`），Win32 路径自然退化为无操作。
- 多窗口状态：每个窗口各自持有 `Peekpad` 与视图状态（选区、会话编辑、每表视图）；工作簿经 `store::SharedStore` 共享；会话列表/偏好由 `save_session` 三路合并；拖拽幽灵窗记录在 `ui::ghost::DragGhostWindow`，任一窗口关闭时销毁。
- `docs/SHEETLENS_ALIGNMENT.md` 是 SheetLens 对齐清单，功能变化时更新对应行并补充实现与未验证项说明。
- 不把真实文档内容（表名、编号、单元格原文、本机路径）写进代码、测试、样本或文档；不把密钥写进仓库。
