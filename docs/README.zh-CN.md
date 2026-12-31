# Peekpad

[English](../README.md) | **简体中文** | [日本語](README.ja.md)

一个本地优先的轻量多格式查看器，用 Rust 与 GPUI 为 Windows 编写。打开工作簿即可看到 Excel 呈现的内容——不用等 Excel 启动——纯文本、Markdown、PDF 和图片也都在同一个带标签的窗口里查看。

`xlsx`、`xlsm`、`xls`、`xlsb`、`ods` 与 SheetLens 共用同一套解析与版式核心；老格式没有 zip 结构可读，回退为纯默认样式。

## 能做什么

- 同时打开多个文件标签：拖动换位，拖出标签条撕成新窗口或移入另一个 Peekpad 窗口，中键或标签菜单关闭，也可把标签单独开成新窗口
- 同进程多窗口：同一工作簿在多个窗口打开时只解析一份并共享，最后一个窗口关掉标签才释放
- 首页：最近与收藏文件、文件夹浏览、搜索、多选、详情/列表/图标三套视图共九档尺寸，以及网格旁的文件夹树
- 工作簿的工作表列表：隐藏与固定工作表、标签颜色、隐藏/取消隐藏、可滚动的工作表标签条与溢出菜单、冻结与拆分窗格
- 工作簿搜索、定位、列筛选、列表数据验证与公式栏
- 单元格、整行整列与多区域选区；Ctrl+C 输出 Excel 文本格式及 HTML 富格式；会话内格式（字体、字号、加粗、斜体、下划线、对齐、换行、填充、字体色、按字符颜色）与撤销/重做，从不写回文件
- 条件格式、批注、分级显示、浮在单元格上的形状与内嵌/外链图片（PNG、JPEG、GIF、BMP、WebP、TIFF、SVG、EMF/WMF），以及打印区域的分页预览
- 只读单元格文字层（双击或 F2）：与单元格一致的排版，可选中复制
- 纯文本、Markdown、PDF、图片（含适应窗口缩放）与未知二进制文件的十六进制预览
- 简体中文、English、日本語三种界面语言，首次跟随系统，可在设置中切换
- 通过 GitHub Releases 检查更新，设置页展示发布记录

## 构建与运行

需要 Windows 11 以及支持 edition 2024 的 Rust 工具链。

```bash
cargo run -p peekpad                # 调试运行
cargo build -p peekpad --release    # 生成 target/release/peekpad.exe
```

绿色便携，无需安装。测试与无头测试说明见 [DEVELOPMENT.zh-CN.md](DEVELOPMENT.zh-CN.md)。

## 尚未实现

- 自动下载与原地安装更新：目前只检查 GitHub Releases 并展示发布记录，下载按钮打开 Releases 页面
- 文件树同步读取文件夹（没有加载中过渡）；首页折叠栏的文件树不是浮层、没有更新徽标

与 SheetLens 的逐文件对齐状态见 [docs/SHEETLENS_ALIGNMENT.md](SHEETLENS_ALIGNMENT.md)。

## 文档

- [DEVELOPMENT.zh-CN.md](DEVELOPMENT.zh-CN.md) — 构建、测试与无头界面测试（[English](../DEVELOPMENT.md)）
- [architecture.md](architecture.md) — 按目录与文件的代码结构图
- [AGENTS.zh-CN.md](AGENTS.zh-CN.md) — 项目约定（[English](../AGENTS.md)）
- [RELEASING.zh-CN.md](RELEASING.zh-CN.md) — 发版步骤（[English](../RELEASING.md)）
- [CHANGELOG.zh-CN.md](CHANGELOG.zh-CN.md) — 更新日志（[English](../CHANGELOG.md)、[日本語](CHANGELOG.ja.md)）
- [SHEETLENS_ALIGNMENT.md](SHEETLENS_ALIGNMENT.md) — SheetLens 对齐清单
