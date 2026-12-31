# 架构与目录结构

Peekpad 是一个 Rust / GPUI 桌面应用（仅 Windows）：工作簿与各类文档的解析都在 Rust 端，界面直接用 GPUI 绘制，Excel 网格在 GPUI 画布上自绘。文件永远只读，数据单向流入界面；读者加的格式、标记、隐藏等只活在会话里，不会写回文件。

行为按文件逐项对齐 SheetLens（Tauri + React 版）；对照清单见 [`SHEETLENS_ALIGNMENT.md`](SHEETLENS_ALIGNMENT.md)。

## 顶层

```
peekpad/
├── crates/
│   ├── peekpad/                 # 应用本体（GPUI 界面与窗口）
│   ├── peekpad-core/            # 格式识别与 Document 分发
│   ├── peekpad-excel/           # Excel 解析核心（移植自 SheetLens）
│   ├── peekpad-markdown/        # Markdown 解析
│   ├── peekpad-pdf/             # PDF 解析与光栅化
│   └── peekpad-text/            # 纯文本解码与行索引
├── docs/
│   ├── architecture.md          # 本文件
│   ├── README.zh-CN.md / README.ja.md          # 用户说明译文（英文在根目录）
│   ├── DEVELOPMENT.zh-CN.md                    # 开发说明译文（英文在根目录）
│   ├── AGENTS.zh-CN.md                         # 项目约定译文（英文在根目录）
│   ├── RELEASING.zh-CN.md                      # 发版步骤译文（英文在根目录）
│   ├── CHANGELOG.zh-CN.md / CHANGELOG.ja.md    # 更新日志译文（英文在根目录）
│   └── SHEETLENS_ALIGNMENT.md                  # SheetLens 逐文件对齐清单
├── sample/                      # 合成示例工作簿（目视核对用，不含真实文档内容）
├── Cargo.toml / Cargo.lock      # workspace 清单与锁定
├── README.md                    # 用户说明（英文）
├── DEVELOPMENT.md               # 构建、测试与视觉核对（英文）
├── AGENTS.md                    # 项目约定（英文）
├── RELEASING.md                 # 发版步骤（英文）
├── CHANGELOG.md                 # 更新日志（英文）
└── .gitignore
```

## crates/peekpad — 应用本体

`app.rs` 持有整个窗口视图与状态，界面部件按职责放在 `ui/`，网格与各文档视图在 `views/`，跨窗口/跨进程的原生窗口辅助在 `native.rs`，多窗口共享的工作簿在 `store.rs`。

```
crates/peekpad/
├── Cargo.toml
├── assets/cursors/              # hand_grab.cur / hand_grabbing.cur（Chromium，BSD-3-Clause，见 README.md）
├── locales/                     # 三语界面词条：en.json / zh-CN.json / ja.json
├── tests/
│   ├── common/mod.rs            # 合成测试夹具（临时目录写 xlsx / 文本 / PDF / 图片，不含真实文档内容）
│   ├── grid_logic.rs            # 网格几何纯逻辑测试
│   └── headless_ui.rs           # 无头界面测试（GPUI TestAppContext，不建真实窗口、不碰系统鼠标键盘）
└── src/
    ├── main.rs                  # 入口：GPUI application().run，首个命令行参数作为启动文件
    ├── lib.rs                   # 库入口（模块导出，测试通过库驱动界面）
    ├── app.rs                   # Peekpad 视图与状态：开/关文档、标签、会话读写、撤销重做、查找、定位、更新、菜单与浮层、渲染根节点；open_peekpad_window 同进程开窗
    ├── store.rs                 # 共享工作簿 Store：按路径持有已解析工作簿 SharedBook 与所有者窗口集合；关标签/关窗释放
    ├── native.rs                # Win32 辅助：HWND、全局光标、移动/显示/隐藏窗口、PopUp 无边框修正、指针下窗口命中、Chromium grab/grabbing 光标加载
    ├── theme.rs                 # 设计令牌：颜色、圆角、字号、行高、字栈（对应 SheetLens index.css）
    ├── i18n.rs                  # 界面多语言：三语词典、系统语言检测、{} 占位符
    ├── update.rs                # 更新偏好、GitHub Releases 读取与版本比较
    ├── remote_media.rs          # 远程外链图片：后台调用 curl 下载 http(s) 图片并嗅探格式
    ├── ui/                      # 界面层
    │   ├── mod.rs
    │   ├── ghost.rs             # 独立置顶拖拽幽灵窗（透明 PopUp 小窗、chip 样式、全局记录与窗口关闭销毁）
    │   ├── icons.rs             # Lucide 图标（SVG 光栅化并按色着色）
    │   ├── shell.rs             # 系统外壳动作：打开方式、打开位置、程序枚举
    │   ├── clipboard.rs         # 剪贴板：CF_UNICODETEXT + CF_HTML 富格式
    │   ├── text_field.rs        # 单行输入框（输入法、退格/回车/Esc、只读模式与选区）
    │   ├── tooltip.rs           # 统一应用内悬停提示
    │   ├── panels/
    │   │   ├── ribbon.rs        # 功能区：标签切换、折叠、窄窗收紧、Home/Insert/Draw/PageLayout/Formulas/Data/Review/View 各页
    │   │   ├── file_tabs.rs     # 文件标签条：切换、关闭、排序、跨窗口拖拽、幽灵窗、右键菜单
    │   │   ├── sheet_tabs.rs    # 工作表标签条：滚动、翻页箭头、拖动排序、名称框、拆分横条
    │   │   ├── sheet_sidebar.rs # 左侧工作表列表与批注列表（固定分组、筛选、悬停预览）
    │   │   ├── formula_bar.rs   # 名称框与公式/值栏
    │   │   ├── status_bar.rs    # 状态栏：文件名、工作表数、选区尺寸、筛选计数、视图与缩放
    │   │   ├── find_panel.rs    # 查找面板
    │   │   └── scrollbar.rs     # 横向工作表滚动条与纵向网格滚动条
    │   ├── pages/welcome.rs     # 首页：侧栏、工具栏、面包屑、文件树、列表/详情/图标视图
    │   ├── menus/
    │   │   ├── popup.rs         # 通用右键菜单渲染与键盘加速键
    │   │   ├── actions.rs       # 各菜单条目构建与动作分发、关闭标签、重读、新窗口等
    │   │   ├── grid.rs          # 网格右键菜单与批注预览
    │   │   ├── mini_toolbar.rs  # 单元格右键迷你工具栏
    │   │   ├── palette.rs       # 颜色调色板（主题色、标准色、最近色）
    │   │   └── sheet.rs         # 工作表列表菜单与取消隐藏对话框
    │   └── dialogs/
    │       ├── cell_editor.rs   # 只读单元格文字层
    │       ├── value_list.rs    # 列表数据验证下拉
    │       ├── filter_popup.rs  # 列筛选弹层
    │       ├── goto.rs          # 定位对话框
    │       ├── settings.rs      # 设置对话框（通用 / 更新管理 / 关于）
    │       └── shortcuts.rs     # 快捷键参考
    └── views/                   # 文档视图
        ├── mod.rs
        ├── text.rs              # 纯文本 / Markdown / 二进制十六进制预览
        ├── pdf.rs               # PDF 翻页与缩放（hayro 光栅化）
        ├── image.rs             # 图片视图（适应窗口缩放）
        ├── paging.rs            # 分页计算（对应 SheetLens pagination.ts）
        └── excel/               # Excel 画布网格
            ├── mod.rs           # 模块说明与导出
            ├── model.rs         # ExcelState：选区、版式度量、每表视图、会话编辑、筛选、冻结/拆分、形状偏移
            ├── geometry.rs      # 坐标换算、滚动/缩放/冻结/拆分几何、选区导出
            ├── style.rs         # 字体映射与样式/合并区访问
            ├── prepare.rs       # 把可见区域抓成 GridPaint 快照
            ├── sheet_rows.rs    # Excel customHeight 语义与自动行高（GDI 字体度量/换行折行）
            ├── paint.rs         # 网格绘制入口与各窗格绘制
            ├── decor.rs         # 填充图案、条件格式图标、数据条、分页水印
            ├── borders.rs       # 边框裁决与绘制
            ├── text.rs          # 单元格文字度量、换行、溢出框、富文本、按字符着色、旋转/竖排文字
            ├── shapes.rs        # 形状与内嵌/外链图片层（预置/自定义几何、渐变/图案填充、描边、箭头、文本、图片旋转/裁剪、拖动）
            ├── shape_patterns.rs# DrawingML 形状图案掩码
            ├── svg_raster.rs    # 动态 SVG 光栅化与缓存（形状填充/旋转文字/旋转图片贴图）
            ├── picture_raster.rs# 图片转 PNG data URI 缓存（旋转图片 SVG 合成用）
            ├── emf_raster.rs    # EMF/WMF 图元文件光栅化与缓存（Windows GDI/GDI+）
            ├── session.rs       # 会话内格式、填充/字体色、筛选、冻结/拆分切换
            ├── sheets.rs        # 工作表多选、隐藏/取消隐藏、标签颜色、固定
            ├── input.rs         # 网格鼠标/键盘/选区/复制/右键交互
            └── copy_html.rs     # 选区 HTML 富格式
```

## crates/peekpad-core — 文档模型

```
crates/peekpad-core/src/
├── lib.rs         # Document 枚举（Text/Markdown/Excel/Pdf/Image/Binary）、SharedBook、open() 分发
└── detect.rs      # 按扩展名/魔数/文本启发式识别格式
```

## crates/peekpad-excel — Excel 解析核心

移植自 SheetLens `src-tauri/src` 的纯 Rust 模块，保留原模块划分与单测：

```
crates/peekpad-excel/src/
├── lib.rs
├── excel.rs / excel/        # 工作簿读取与缓存、取格、检索、筛选、当前区域、边界格、列值
├── layout.rs / layout/      # xlsx 解包与版式模型：workbook / sheet / style / strings / notes / drawing_link
├── numfmt.rs / numfmt/      # 数字与日期格式
├── formula.rs / formula/    # 公式解析与函数库求值
├── cond.rs / cond/          # 条件格式规则模型、解析与应用
├── drawing.rs / drawing/    # 形状模型、XML 解析与锚点几何
└── media.rs                 # 形状引用的内嵌图片读取
```

## crates/peekpad-text / peekpad-markdown / peekpad-pdf

- `peekpad-text`：字节流编码检测与解码、行索引（视图按行取用）。
- `peekpad-markdown`：pulldown-cmark 事件流 → 块/行内两级模型。
- `peekpad-pdf`：基于 hayro 的 PDF 解析与页面光栅化。

## 多窗口与共享状态

- **窗口**：每个窗口一个 `Peekpad` 根视图（`open_peekpad_window` 同进程开窗）；最后一个窗口关闭时应用退出。
- **共享工作簿**：`store::SharedStore`（GPUI Global）按路径保存 `SharedBook = Rc<RefCell<Book>>` 与所有者窗口集合；窗口打开同名工作簿共用一份解析结果，关标签/关窗释放所有权，最后一个所有者放手才释放。
- **会话**：`%APPDATA%\peekpad\session.txt`；`save_session` 以加载基线 / 本窗口当前 / 磁盘现有做三路合并，使多窗口的列表增删与偏好互不覆盖。
- **跨窗口拖拽**：文件标签拖动时在根视图画布上注册原始鼠标监听（越界仍可收到事件）；松手在标签条外则按指针下的 Peekpad 窗口移交标签，否则在落点附近开新窗口；幽灵窗由 `ui::ghost` 与 `native.rs` 维护。
