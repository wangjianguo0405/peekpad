# 开发说明

[English](../DEVELOPMENT.md) | **简体中文**

Peekpad 是用 Rust（edition 2024）与 GPUI 0.3（`gpui` / `gpui_platform`）写的 Windows 原生桌面应用，按 Cargo workspace 组织。Excel 解析核心从 SheetLens 移植（`peekpad-excel`），外壳不是：界面用 GPUI 而非 React/Tauri，网格在 GPUI 画布上自绘。

## Workspace 结构

- `crates/peekpad` — 应用本体：窗口外壳、GPUI 视图与对话框、功能区与各面板、多窗口与共享工作簿 Store、更新检查
- `crates/peekpad-core` — 格式识别与 `Document` 分发（Excel / PDF / Markdown / 纯文本 / 图片 / 二进制）
- `crates/peekpad-excel` — 工作簿读取、版式解析、数字/日期格式、公式求值、条件格式、图形与媒体
- `crates/peekpad-text`、`crates/peekpad-markdown`、`crates/peekpad-pdf` — 其他文档模型

## 构建

```bash
cargo run -p peekpad                  # 调试运行
cargo build -p peekpad --release      # 生成 target/release/peekpad.exe
cargo check --workspace --all-targets
```

## 测试

```bash
cargo test --workspace
```

- `crates/peekpad` lib 单测 —— 会话三路合并、分页与文本换行辅助、图标光栅化、嵌入的拖拽光标加载（`GetIconInfo` 核对热点与 32 位位图）、i18n 键一致性
- `tests/grid_logic.rs` —— 网格几何逻辑
- `tests/headless_ui.rs` —— 基于 GPUI `TestAppContext` / `VisualTestContext` 的无头界面测试：进程内打开文档、模拟鼠标与键盘事件并断言应用状态，不创建真实窗口，不碰系统鼠标与焦点。覆盖导航与选区、只读单元格文字层、冻结与拆分窗格、分级显示、形状与媒体、首页、文件树、标签条、多窗口与跨窗口拖标签、共享工作簿 Store、会话持久化与更新偏好
- `crates/peekpad-excel` —— 读取、公式、数字格式、条件格式、图形解析单测；另有 7 个 `#[ignore]` 测试通过 `SHEETLENS_XLSX` 读取开发者本机工作簿（转储与性能采样），需要时才运行：

```bash
SHEETLENS_XLSX="C:\path\to\book.xlsx" SHEETLENS_SHEET="Sheet1" \
  cargo test -p peekpad-excel profile_switch -- --ignored --nocapture
```

- `peekpad-core`、`peekpad-text`、`peekpad-markdown`、`peekpad-pdf` —— 小型单测（格式识别、编码与行索引、Markdown 块模型、PDF 光栅化）

## 视觉核对

Windows GPUI 没有无头截图后端，视觉样式靠无头测试里的状态与布局断言验证；浮动拖拽幽灵窗与光标资源另用针对真实 Windows 平台的临时探针（Win32 读窗口几何/样式、显示前后屏幕位图差分、`GetIconInfo` 读光标热点与位图）核对。像素级目视对比仍是手工步骤。

## 接下来看

- [`docs/architecture.md`](architecture.md) —— 按目录与文件的代码结构图
- [`AGENTS.md`](../AGENTS.md) —— 项目约定
- [`RELEASING.md`](../RELEASING.md) —— 发版步骤
- [`docs/SHEETLENS_ALIGNMENT.md`](SHEETLENS_ALIGNMENT.md) —— SheetLens 对齐清单
