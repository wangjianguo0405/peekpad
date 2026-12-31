# SheetLens 代码逐文件对齐清单

对照仓库：`E:\development\workspace\tools\sheet-lens`（只读）与 `E:\development\workspace\tools\peekpad`。
范围：SheetLens `src/` 下全部 `.ts/.tsx/.css` 与 `src-tauri/src/` 下全部 `.rs` 以及 `src-tauri/build.rs`，共 203 个源文件（不含 `Cargo.toml`、`package.json`、`tauri.conf.json`、语言 JSON 与构建产物）。

## 判定口径

- **代码完成**
  - `完成`：SheetLens 该文件承担的功能在 peekpad 已实现（直接移植或按 GPUI 等价实现）。
  - `部分`：只实现了其中一部分行为。
  - `未做`：peekpad 没有对应实现。
  - `替代`：React/Tauri/Web 专属的壳、类型或基础 UI 原语，由 GPUI/Rust 的等价结构承接，不逐项照搬。
- **效果确认**
  - `一致（测试）`：有 Rust 单测、`grid_logic` 或 `headless_ui` 无头交互测试覆盖，逻辑行为一致。
  - `部分（测试）`：已有测试覆盖主路径，但该文件有未实现分支或未覆盖路径。
  - `待目视` / `未确认`：代码已写但没有自动化或目视证据。
  - `—`：未实现或替代项，无从确认。

验证基线（2026-12-23 补齐公式栏名称框、搜索历史、欢迎页/文件树异步读取与搜索分组、拖选自动滚动、RTL 等，并修正拆分窗格及拆分滚动条三角按钮之后）：`cargo test --workspace` 全部通过 —— peekpad 46 lib + 8 grid_logic + 91 headless_ui，peekpad-excel 178（另有 7 个读取开发者本机工作簿的 `#[ignore]` 测试，与 SheetLens 相同），core 8、text 6、markdown 12、pdf 2；`cargo check --workspace --all-targets` 无警告。Windows GPUI 无法无头截图，**所有视觉样式均未做像素级目视确认**，下表“一致（测试）”只代表行为/布局算法通过自动化验证；真实 Windows 上的透明幽灵窗外观、自绘抓手光标与跨窗口鼠标捕获未自动化验证。

## 总体结论

- 解析后端（`src-tauri/src` 的 cond / drawing / excel / formula / layout / numfmt）已基本原样移植，单测同源；绘图层（形状与内嵌媒体）已接到界面。
- 第二轮已补齐第一轮列出的主要缺口：CellEditor、撤销重做、行列尺寸拖拽/自适应、拆分拖动与滚动条、分级显示、形状图层与媒体、多区域选区、悬停批注/截断提示、每表视图记忆、标签条滚动/溢出/文件列表、首页排序/列宽/多选/框选/视图档位、矢量条件图标、Tooltip、Toast、系统语言检测、系统字体枚举与字体下拉、更新偏好与发布记录等；第三轮把 CellEditor 编辑态（溢出框、字体/颜色/填充/标记/分页灰底、对齐与垂直位置、绿框、打开时全选文字）对齐 SheetLens；本轮补齐进程内多窗口、跨窗口拖拽移交、独立置顶幽灵窗、共享工作簿 Store、拖拽抓手光标与会话文件多窗口三路合并；随后补齐形状渐变/图案填充、箭头样式、旋转形状文本、旋转/竖排单元格文本，并新增外链图片（本地路径/file URL/http(s)）与内嵌 EMF/WMF 图元文件渲染，以及图片随形状旋转/翻转；再之后补齐公式栏名称框输入跳转与选区变化自动收起、搜索历史下拉、欢迎页更新入口/错误提示条/折叠栏文件树浮层、文件树异步读取与搜索分组折叠、拖选与行列尺寸拖动到视口边缘时的自动滚动、普通模式 Shift+滚轮横向滚动、批注悬停“过桥”、CellEditor 富文本与按字符着色、单元格/形状 RTL 基方向与外链图片缺失占位提示；并修正拆分窗格（窗格滚动快照、拆分线拖动吸附、A1 拆分中线对齐、聚焦窗格键盘滚动、标签行/隐藏标签时的横向拆分条、文件自带拆分的恢复）。当前共 109 个无头测试、46 个 lib 单测、9 个 peekpad-core 测试、8 个 grid_logic，peekpad-excel 178 个测试。
- **仍为部分实现/未做**：自动更新只做到检查与展示（无下载校验、替换 exe、重启安装，`自动下载更新` 只保存偏好）；收藏文件夹 `pinnedDirs` 未移植（SheetLens 端也无界面消费，仅 `recent.ts` 死代码）；搜索面板无异步 loading/错误态（本地同步搜索）；其余为视觉/真机未验证项与仅开发构建的调试面板，详见文末“补齐结果（2026-12-23 名称框、搜索历史、文件树异步、RTL 等）”。

---

## 1. 根目录（src/）

| SheetLens 文件 | 功能 | peekpad 对应 | 代码完成 | 效果确认 |
| --- | --- | --- | --- | --- |
| `App.tsx` | 应用总装：打开标签、最近文件、欢迎页、面板、网格、功能区、对话框、快捷键、搜索、更新、拖放 | `src/app.rs` 及 `src/ui/**` | 完成（同进程多窗口；更新安装例外） | 部分（测试）：71 个无头测试覆盖核心流程与多窗口/跨窗口移交；更新下载安装与像素目视未覆盖 |
| `main.tsx` | React 挂载入口、i18n 初始化 | `src/main.rs` + `app::run` + `i18n.rs` | 替代 | 一致（测试）：启动与语言切换覆盖 |
| `ghost.ts` | 拖拽文件标签时独立幽灵小窗的页面（显示文件名/活动态） | `ui/ghost.rs::DragGhost`（独立透明置顶 PopUp 窗，原生 SetWindowPos 跟随全局光标） | 完成 | 部分（测试）：拖拽中打开/松手销毁与窗口数有测试；透明背景与真实跟随未目视 |
| `index.css` | shadcn 浅/深主题变量、Tailwind 圆角/字号变量、滚动条与字体栈 | `src/theme.rs` | 完成 | 部分（测试）：颜色/圆角/字号令牌已换算对齐；未像素目视 |
| `i18next.d.ts` | i18next 类型声明 | — | 替代 | — |
| `vite-env.d.ts` | Vite 类型声明 | — | 替代 | — |

## 2. components/app（31 个）

| SheetLens 文件 | 功能 | peekpad 对应 | 代码完成 | 效果确认 |
| --- | --- | --- | --- | --- |
| `AppControls.ts` | 功能区/迷你工具栏/状态栏共享的类型：样式、字体、撤销、视图开关、缩放 | `ui/panels/ribbon.rs`、`ui/menus/*`、`app.rs` | 完成 | 一致（测试）：撤销/重做按钮、格式、缩放测试 |
| `AppMenu.tsx` | 左上角应用菜单：文件（打开/最近 10/更多/清除/关闭）、视图（文件树/工作表列表/工作表标签开关）、帮助（快捷键） | `ui/menus/actions.rs::open_app_menu` | 完成 | 一致（测试）：`app_menu_recent_view_toggles_and_shortcuts_dialog` |
| `FileTabItem.tsx` | 文件标签：图标、悬停关闭、中键关闭、右键菜单（重载/新窗口/打开方式/复制含相对路径/打开位置/关闭变体）、拖动 | `ui/panels/file_tabs.rs`、`open_file_tab_menu` | 完成 | 一致（测试）：`file_tab_context_menu_actions_and_shortcuts`、`file_tabs_drag_to_reorder_and_click_selects` |
| `FileTabs.tsx` | 文件标签条：首页伪标签、横向滚轮滚动、拖动换位、拖出撕成新窗口、幽灵窗、双击空白新建、右侧打开文件列表、“+”按钮 | `ui/panels/file_tabs.rs`、`app.rs` 原始鼠标捕获监听、`native.rs` | 完成：跨窗口拖拽经原始鼠标监听在指针移出本窗口后仍持续更新；松手在已有 peekpad 窗口上则移交标签、否则落点附近进程内开新窗口；独立幽灵窗；落回本窗口非标签条处撕成新窗口 | 部分（测试）：换位/选择/菜单与跨窗口移交、落空开新窗有测试；真实 Windows 鼠标捕获与幽灵窗观感未目视 |
| `FileTabsShared.ts` | 拖动阈值、撕出间距、中键关闭辅助、标签类型 | `file_tabs.rs` 常量与逻辑 | 完成 | 一致（测试） |
| `FormulaBar.tsx` | 公式栏：名称框可输入引用跳转（含 `Sheet!A1`）；值区展开/折叠/滚动；选区变化自动收起；拖动选区不串到名称框 | `ui/panels/formula_bar.rs`、`app.rs::{begin_formula_name_edit,apply_formula_name}`、`views/excel/geometry.rs::parse_target` | 完成：名称框点击变输入框（占位显示当前选区引用），回车按 A1/区域/整行/整列/多区域/`Sheet!A1` 跳转（与 Go To 共用 `parse_target` + `apply_go_target`；非法引用或不存在的工作表与 SheetLens 一样安静还原）；选区引用变化自动收起展开的值区；失焦/Esc 退出输入 | 一致（测试）：`formula_name_box_jumps_and_collapses_expanded_value`、`goto_target_parses_cells_areas_rows_cols_and_sheets`；像素未目视 |
| `MiniToolbar.tsx` | 右键迷你工具栏：字体族/字号、左中右对齐、垂直居中、换行、加粗/斜体/下划线、填充色、字体色；外部点击/滚动/Esc/缩放关闭 | `ui/menus/mini_toolbar.rs` | 完成 | 一致（测试）：`mini_toolbar_formats_selection_and_font_menu` |
| `OpenFilesList.tsx` | 文件标签条右侧“打开的文件”下拉（含首页、逐项关闭） | `ui/panels/file_tabs.rs` 打开文件列表 | 完成 | 部分（测试）：渲染与路径执行，无专项交互测试 |
| `Ribbon.tsx` | 功能区容器：标签切换、折叠/展开并记忆、窄窗溢出时隐藏/收紧按钮 | `ui/panels/ribbon.rs` | 完成：标签切换/折叠 + 按可用宽度估算收紧间距并从右侧分组逐组隐藏小按钮文字 | 部分（测试）：全选项卡渲染测试；窄窗自适应未目视 |
| `RibbonData.tsx` | 数据选项卡：筛选开关、分级显示“组合/取消组合”菜单 | `ribbon.rs` 数据页、`session.rs::apply_outline_command` | 完成：筛选与分级组合菜单均真实可用 | 一致（测试）：筛选开关、`outline_group_command_and_level_toggle_hides_rows`、`outline_summary_plus_button_toggles_rows_and_cols` |
| `RibbonDraw.tsx` | 绘图选项卡（全部占位按钮） | `ribbon.rs` DRAW_TAB | 完成（占位对齐） | 一致（测试）：全选项卡渲染通过 |
| `RibbonFormulas.tsx` | 公式选项卡（全部占位按钮） | `ribbon.rs` FORMULAS_TAB | 完成（占位对齐） | 一致（测试） |
| `RibbonHome.tsx` | 开始选项卡：剪贴板占位；字体族下拉、可编辑字号框、增减字号、B/I/U/S、上标占位、边框占位、填充/字体色；垂直/水平对齐、换行、合并占位；数字/样式/单元格占位；排序筛选菜单、查找选择菜单 | `ribbon.rs::home_tab` | 完成：字体族下拉、可编辑字号框、排序/筛选与查找/选择分组菜单已接通；剪贴板/上标/边框/合并等仍按 SheetLens 占位 | 部分（测试）：格式、迷你字体菜单与菜单构造有测试；功能区字体下拉交互未专项测试 |
| `RibbonInsert.tsx` | 插入选项卡（全部占位） | `INSERT_TAB` | 完成（占位对齐） | 一致（测试） |
| `RibbonPageLayout.tsx` | 页面布局：主题/页面设置占位；显示缩放比例/页数信息；工作表选项网格线/标题的“查看”开关，“打印”列禁用 | `ribbon.rs::page_layout_tab` | 部分：查看开关真实；缩放/页数只读字段；页面设置与打印列为占位 | 部分（测试） |
| `RibbonParts.tsx` | 功能区基础控件：Group/Button/Large/Split/Combo/Field/Check/Toggle、字体族下拉、可编辑字号框、填充/字体色分体按钮 | `ribbon.rs` 各 helper、`ui/menus/palette.rs` | 完成 | 部分（测试）：主要控件在选项卡渲染测试中执行 |
| `RibbonReview.tsx` | 审阅选项卡（全部占位） | `REVIEW_TAB` | 完成（占位对齐） | 一致（测试） |
| `RibbonView.tsx` | 视图选项卡：普通/分页预览、网格线/标题/焦点单元格/编辑栏/侧栏/工作表标签（两列对齐、勾选图标与标签）、缩放组（50%–200% 预设下拉 + 100% + 缩放至选区）、冻结/拆分，页面布局/标尺/新建窗口/全部重排/并排占位 | `ribbon.rs::view_tab`、`ui/menus/actions.rs::open_zoom_menu` | 部分：普通/分页预览、网格线、标题、焦点单元格、侧栏、工作表标签、缩放预设菜单/100%/缩放至选区、冻结/拆分真实可用；编辑栏、标尺、页面布局、新建窗口/重排/并排为占位 | 部分（测试）：`view_toggles_change_grid_settings`、`view_zoom_menu_sets_zoom_preset`、`view_mode_switches_and_panels_toggle`、`split_view_*`、`zoom_by_status_bar_*` |
| `SearchPanel.tsx` | 搜索面板：当前表/工作簿、大小写、整格、正则、查询历史下拉（最近 8 条）、结果列表、加载/错误态、跳转、Ctrl+F 聚焦 | `ui/panels/find_panel.rs`、`app.rs` 查找逻辑 | 完成（历史已补；无异步 loading/错误态——本地同步搜索）：跳转命中与关闭面板时记录关键词（去重、最新在前、最多 8 条），点右侧箭头展开历史下拉，点选填回搜索框并重新搜索 | 一致（测试）：`find_panel_searches_and_jumps_across_sheets`、`find_history_dropdown_keeps_recent_queries` |
| `SheetScrollBar.tsx` | 标签行末端的横向滚动条，与网格滚动位置等比双向同步 | `ui/panels/sheet_tabs.rs` 自绘滑块 + `input.rs::hscroll_*` | 完成 | 部分（测试）：`grid_scrollbars_appear_and_drag`；滚动条宽度不可拖拽 |
| `SheetTab.tsx` | 单个工作表标签：颜色/活动渐变/选中、右键菜单、双击打开只读名称框（可读可复制）、拖动 | `ui/panels/sheet_tabs.rs` | 完成：只读名称框已补 | 部分（测试）：菜单与拖动有测试；双击名称框无专项测试 |
| `SheetTabs.tsx` | 标签条：横向滚动、左右翻页箭头（步进/整段/首尾）、溢出省略菜单、活动标签自动滚入视野、拖动排序、右键菜单、标签颜色菜单、拆分条位置 | `sheet_tabs.rs`、`ui/menus/sheet.rs` | 完成：横向滚动、箭头步进/Ctrl 首尾、溢出 reveal、活动表自动滚入、拆分横条已补 | 部分（测试）：标签菜单/拖动有测试；滚动/溢出无专项测试 |
| `SheetTabsMenus.tsx` | 工作表列表下拉（标题/筛选/当前标记/空态）与标签颜色菜单 | `ui/menus/sheet.rs::render_sheet_list_menu`、`palette.rs` | 完成 | 一致（测试）：`sheet_list_menu_opens_from_arrows_and_filters` |
| `SheetTabsShared.ts` | 标签拖动状态、活动色渐变、可读前景色、锚点辅助 | `excel/sheets.rs`、`sheet_tabs.rs` | 完成 | 一致（测试） |
| `StatusBar.tsx` | 状态栏：文件名/工作表数/当前表/行列数/筛选显示行数/选区尺寸/视图按钮/缩放减-滑块-加/比例重置 | `ui/panels/status_bar.rs` | 完成：缩放滑块拖动与提示已接 | 部分（测试）：缩放按钮/重置有测试，滑块拖动未专项测试 |
| `Welcome.tsx` | 首页总装：最近/收藏/文件夹浏览、搜索、分类、视图、侧栏折叠、多选与框选、Ctrl+A/Enter、右键、刷新、宽度拖拽、更新提示 | `ui/pages/welcome.rs`、`app.rs` | 完成：多选/框选/Enter/排序/列宽/Ctrl+滚轮/9 档视图/宽度拖拽、折叠栏浮层文件树、侧栏更新入口/徽标、工具栏错误提示条（App 级错误）均已补；收藏文件夹 `pinnedDirs` 未移植（SheetLens 端也无界面消费，只是 `recent.ts` 的死代码） | 部分（测试）：`welcome_sort_views_multi_select_history_and_trailing_search`、`welcome_rail_tree_popover_update_entry_and_error_banner`；悬浮动效未目视 |
| `WelcomeCrumbs.tsx` | 文件夹面包屑 + 后退/前进/向上 | `welcome.rs::render_crumbs`、`app.rs` `welcome_trail*` | 完成 | 部分（测试）：历史回退/前进有测试，面包屑点击未专项 |
| `WelcomeFileRow.tsx` | 详情表头（点击排序、边缘拖列宽）、详情/列表/图标行渲染、选择/打开/右键、收藏/缺失态、复制/刷新/移除操作 | `welcome.rs::details_header/file_row/compact_row/tile_row` | 完成：表头排序/列宽拖拽/密度档位/多选已补 | 部分（测试）：排序/视图/多选有测试；列宽拖动无专项 |
| `WelcomeSidebar.tsx` | 首页左栏：最近/收藏计数、折叠图标栏、文件夹树（折叠态以浮层弹出）、设置/更新入口、宽度拖拽 | `welcome.rs::render_sidebar/render_rail`、`render_file_tree` | 完成：折叠图标栏悬停（或点击）在图标栏右侧弹出浮层文件树（只列文件夹，220ms 延迟关闭，选中文件夹即收起），有比当前版本新的发布时侧栏页脚/图标栏底部出现更新入口与绿点，点击打开设置“发布记录”分区 | 部分（测试）：`welcome_rail_tree_popover_update_entry_and_error_banner`；浮层观感未目视 |
| `WelcomeToolbar.tsx` | 搜索框+清除、打开按钮、错误提示、全部/表格/Markdown/HTML 分类 tab、计数、视图下拉（5 项） | `welcome.rs` 顶部区域 | 完成：5 项视图下拉、搜索框下方错误提示条（同 SheetLens `error`：红底红字）已补 | 一致（测试）：`welcome_rail_tree_popover_update_entry_and_error_banner` |
| `WelcomeViews.tsx` | 详情表、紧凑列表、图标三套视图渲染与选中/打开/右键交互 | `welcome.rs` | 完成：每套三档密度已补 | 部分（测试）：视图/密度切换有测试 |

## 3. components/dialogs（5 个）

| SheetLens 文件 | 功能 | peekpad 对应 | 代码完成 | 效果确认 |
| --- | --- | --- | --- | --- |
| `AppDialogs.tsx` | 集中挂载 Go To / Unhide / 设置 / 快捷键四个弹窗 | `app.rs` 各 overlay 渲染 | 替代 | 一致（测试） |
| `GoToDialog.tsx` | 定位对话框：`A1`/区域/整行/整列/`Sheet!A1` 解析、非法引用与不存在工作表提示、Enter 提交 | `ui/dialogs/goto.rs`、`app.rs::{apply_goto,apply_go_target}`、`views/excel/geometry.rs::parse_target` | 完成：与名称框共用 `parse_target`（`A1`、区域、`3`/`3:5`、`D`/`B:D`、`Sheet!A1`、`'Sheet name'!A1`、逗号分隔多区域，行列上限同 SheetLens），可切到其他可见工作表，不存在的工作表报 `goTo.noSheet` | 一致（测试）：`goto_selects_ranges_and_reports_invalid_refs`、`goto_target_parses_cells_areas_rows_cols_and_sheets`、`formula_name_box_jumps_and_collapses_expanded_value`；逗号多区域只测了解析 |
| `SettingsDialog.tsx` | 设置：通用（语言下拉）、更新管理（版本/更新偏好/检查下载安装/发布记录列表）、关于（版本/GitHub） | `ui/dialogs/settings.rs` | 完成（界面重做）：左侧导航 + 右侧分组卡片，7 个分类（通用/外观/首页与文件树/电子表格/更新/快捷键/关于）；更新偏好开关与间隔 Select、检查更新、发布记录与 ReleaseNotes、下载按钮打开 Releases 页已做；下载安装/重启未实现 | 部分（测试/截图）：偏好与状态栏持久化、设置页渲染与搜索过滤有测试代码；三语言离屏截图已确认；网络检查未端到端 |
| `ShortcutsDialog.tsx` | 快捷键帮助：两列键帽列表、搜索过滤、空态 | `ui/dialogs/shortcuts.rs` | 完成 | 一致（测试）：`app_menu_recent_view_toggles_and_shortcuts_dialog` 覆盖过滤与 Esc |
| `UnhideDialog.tsx` | 取消隐藏：锚点定位、初始选中最后一项、筛选框、Shift 连选、双击单项确认、确认按钮显示数量、按选择顺序最后一项成为当前表 | `ui/menus/sheet.rs::render_unhide_dialog` | 完成 | 一致（测试）：`sheet_tab_menu_hides_unhides_colors_and_list` |

## 4. components/grid（16 个）

| SheetLens 文件 | 功能 | peekpad 对应 | 代码完成 | 效果确认 |
| --- | --- | --- | --- | --- |
| `CanvasGrid.tsx` | 网格总控：绘制调度、选区、指针、键盘、编辑层、右键菜单、筛选按钮、列表验证、滚动/缩放、拆分、分级显示、形状层、批注提示、打印视图 | `views/excel/{input,paint,prepare,geometry,model,style,text,decor,borders,session,shapes}.rs` | 完成：CellEditor、悬停提示、尺寸拖拽、拆条、分级、形状/媒体、多区域、每表视图均已接 | 部分（测试）：第二轮/第三轮新增无头测试 + 既有测试；像素未目视 |
| `CanvasGridProps.ts` | 网格对外 props 契约（选区/样式/冻结/拆分/标签显示/分级显示/形状等） | `views/excel/model.rs` + `app.rs` | 替代：GridPaint 已包含 outline/shapes/media/editor 等字段 | 部分（测试） |
| `CellEditor.tsx` | 覆盖在单元格上的**只读**可选中复制文字层：溢出框、单元格字体/颜色/填充、对齐与垂直位置、绿框、富文本 run、按字符着色、双击选词、Escape/Enter/点击外部关闭 | `ui/dialogs/cell_editor.rs`、`ui/text_field.rs`（只读模式 + `CellEditorSkin`）、`views/excel/text.rs::cell_editor_layout` | 完成：双击/F2 打开并吸附合并格、与画布共用 `spill_box`（对应 `valueBox`，左/中/右向空邻居扩展，合并/有值阻挡）、沿用字体/颜色/填充/标记/分页灰底、水平对齐与换行块垂直位置、不占文字盒的 2px 内缩绿框、打开时全选文字并可见蓝底白字选中态、单击定位光标（显示光标条）、鼠标拖选（越界夹在文字盒边缘）、双击选词、三击/Ctrl+A 全选、Ctrl+C 复制选区、点击外侧暂存选区/Esc 关闭；富文本 run 颜色（带 `<rPr>` 但没写颜色的 run 用自动墨色）与会话按字符字体颜色作为有序高亮段渲染在只读文字层上（选区高亮优先于字符色；与 SheetLens 一样只应用 run 的颜色、不改字体） | 部分（测试）：`cell_editor_double_click_focus_and_outside_close`、`cell_editor_spills_box_and_matches_cell_style`、`cell_editor_mouse_selects_text_like_excel`、`undo_redo_formatting_and_cell_editor_layer`、`spill_box_matches_value_box_rules`、`cell_editor_rich_and_character_colour_highlights`；像素未目视 |
| `FilterButton.tsx` | 表头筛选下拉：阈值搜索框 + 防抖向后端重查不同值（受其它列条件影响）、复选、全选/空值、清除、应用、加载/错误态 | `ui/dialogs/filter_popup.rs`、`session.rs` 筛选逻辑 | 完成：值搜索框与过滤候选值已补（本地同步计算，loading/error 字段保留未驱动） | 部分（测试）：`hover_tip_and_filter_value_search_state` 覆盖值搜索 |
| `GridContextMenu.tsx` | 单元格/行列标题右键菜单：复制、复制引用、显示/隐藏批注、从列表选择、搜索此值、隐藏/取消隐藏行列，带字母下划线加速键 | `ui/menus/grid.rs`、`input.rs::build_cell_menu` | 完成 | 一致（测试）：`grid_right_click_menu_copies_searches_and_hides_headers` |
| `GridDebugFacts.ts` | 开发调试面板读取的网格帧信息 | 未做（仅开发构建） | 未做（开发调试） | — |
| `NoteTip.tsx` | 悬停批注框：VML 锚点尺寸、缩放字体/内边距、引线（1px 线 + 6×6 三角箭头）、超长向下撑开 | `input.rs::{update_hover_tip,clear_hover_tip}`、`ui/menus/grid.rs::render_note_preview` | 完成：550ms 延迟悬停、离开/滚动清除、引线与截断文本即时提示 | 部分（测试）：渲染路径执行；未做悬停专项测试与目视 |
| `ShapeArrows.tsx` | 形状线条箭头尺寸/尖端/标记计算 | `views/excel/shapes.rs::{paint_arrow,path_ends}` | 完成：按 sm/med/lg 与线宽下限计算尺寸，区分 triangle/stealth/diamond/oval/arrow 开放箭头，修正 headEnd 在起点、tailEnd 在终点 | 部分（测试）：`turned_cell_text_and_rich_shape_fills_paint` 覆盖加载与绘制路径；像素未目视 |
| `ShapeDebug.tsx` | 开发调试：形状几何/字体继承读数面板 | 未做（仅开发构建） | 未做（开发调试） | — |
| `ShapeLayer.tsx` | 形状覆盖层：预置/自定义路径、填充渐变/图案、图片裁剪、文本、箭头、拖拽移动、选中 | `views/excel/shapes.rs`、`shapes/preset-shapes.json`、`shape_patterns.rs`、`svg_raster.rs`、`emf_raster.rs` | 完成：路径/线性与径向多停靠点渐变/8×8 图案填充（`<pattern>` 光栅化为贴图，锚在形状左上角、恒 8 屏幕像素、随形状旋转翻转）/描边/虚线/箭头/文本/图片裁剪/拖动；图片支持内嵌（含 EMF/WMF 图元文件）与外链（本地路径、`file:` URL、http(s)），并随形状旋转/翻转（统一转 PNG data URI 合成带放置变换与裁剪的 SVG 光栅化）；外链图片缺失/抓取失败时在图片位置画虚线框 + 居中“链接图片不可用”占位提示（peekpad 自有外链能力，随形状旋转/翻转） | 部分（测试）：`shapes_and_embedded_media_are_loaded_and_painted`、`turned_cell_text_and_rich_shape_fills_paint`、`linked_and_metafile_pictures_load_and_paint`、`remote_linked_picture_fetches_and_paints`、`pattern_fill_rasterizes_eight_pixel_tiles`、`linear_and_radial_gradients_render_all_stops`、`rotated_pattern_fill_follows_placement`、`rotated_and_cropped_picture_svg_matches_placement`、`rtl_paragraph_gets_leading_mark_and_missing_picture_placeholder_rasterizes`、`missing_linked_picture_draws_placeholder_without_media`；像素未目视 |
| `ShapeLayerGeometry.ts` | 形状渲染辅助：路径框/虚线/渐变向量/描边属性/对齐/文本内缩 | `shapes.rs::{resolve_preset,resolve_custom,shape_doc_box,stroke_dash}` | 完成 | 部分（测试）：形状夹具与单测 |
| `ShapeLayerMedia.ts` | 按工作簿 + 修订号缓存图片部件，读取 Excel 内嵌媒体 | `peekpad-excel/src/media.rs`、`ExcelState::ensure_shape_media`、`views/excel/emf_raster.rs`、`picture_raster.rs`、`remote_media.rs` | 完成：内嵌部件（PNG/JPEG/GIF/BMP/WebP/TIFF/SVG/EMF/WMF 按魔数识别）、本地外链（`r:link` 的绝对/相对路径与 `file:` URL，支持 `%XX` 与 UNC）与远程 http(s) 外链（后台 curl 抓取）；EMF/WMF 经 GDI/GDI+ 光栅化缓存；旋转/翻转图片按内容 id 缓存 PNG data URI（标准位图含 EXIF 方向、SVG 经 SVG 渲染器、EMF/WMF 按目标尺寸 GDI+ 光栅化） | 部分（测试）：media 解析/读取单测、`linked_and_metafile_pictures_load_and_paint`、`remote_linked_picture_fetches_and_paints`、`rasterizes_emf_and_wmf_to_bgra_pixels`、`strips_the_placeable_wmf_header`、`fetches_a_remote_picture_from_a_local_http_server`；真实 Office 导出的 EMF+/placeable WMF 与线上 URL 未端到端 |
| `ShapeText.tsx` | 形状文本块：按锚点框排版、段落对齐/方向、字号缩放适应 | `shapes.rs::{paint_shape_text,layout_shape_lines,shape_text_svg}` | 完成：段落对齐、富文本 run、换行与显式换行、空行、椭圆内缩、字体回退、随形状旋转/翻转（旋转时经 SVG 光栅化贴图）；段落 `rtl` 基方向：该段落每行首个片段前加零宽 U+200F（RLM）强 RTL 标记，让 GPUI 排版器与 usvg 的 bidi 都按从右到左排（物理对齐不变），GPUI 直绘与 SVG 光栅化两条路径都生效 | 部分（测试）：`turned_cell_text_and_rich_shape_fills_paint`、`rotated_shape_text_svg_rasterizes_runs`、`rtl_paragraph_gets_leading_mark_and_missing_picture_placeholder_rasterizes`；混排观感未目视 |
| `SheetTabSplitBar.tsx` | 拆分状态下画在标签行的两条水平滚动条（左/右窗格各自的横向滚动带），与窗格滚动双向同步 | `geometry.rs::{split_hbars,split_pane_views,split_tab_left_bar_span,split_tab_right_bar_span,h_scroll_target}`、`sheet_tabs.rs::{split_hbar_host,render_split_hbar_footer}`、`input.rs::split_hbar_mouse_down` | 完成：两列带拆分时按 Excel 的固定布局绘制——左窗格横条位于左窗格右侧 1/3（至少 96px，右端紧贴拆分线），标签条在左条起点前收缩，右窗格横条从拆分线 +3px 画到行末留 16px 槽，拆分线以 3px 灰线贯穿标签行；横条外观与未拆分的普通横向滚动条一致（不铺轨道底色，垂直居中画 6px 高的圆角滑块 #c1c1c1，两端 ◀▶ 三角同 `scroll_triangle`），底部 16px 行复用同一套绘制；两条各驱动 `h_left` / `h_right` 带；只按行拆分时保留原横向滚动条，但驱动对象换成 `h_left` 带（`h_scroll_target` / `set_h_scroll_target`）；工作表标签隐藏时拆分的水平条移到网格底部 16px 条里绘制；拆分竖向滚动带与横向拆分条都带 ▲▼ / ◀▶ 三角步进按钮（与普通滚动条同款，点击按默认行高/列宽步进对应滚动带） | 部分（测试）：`split_panes_drag_snaps_and_bars_exist`、`split_horizontal_bar_drives_the_split_band_and_footer_renders`；像素/拖动观感未目视 |
| `SplitGrips.tsx` | 拆分线的 10px 拖拽手柄，拖动把拆分线移到新行列边界 | `input.rs::{try_start_split_drag,update_split_drag}` | 完成：拖动吸附把指针位置换算到左上窗格文档坐标（加上 `h_left` / `v_top` 滚动量，同 SheetLens `(clientX - rect.left)/z + tl.left - headerW`），窗格滚动后拖线也吸到指针下的列/行边界 | 一致（测试）：`split_panes_drag_snaps_and_bars_exist`、`split_drag_snaps_with_top_left_pane_scrolled` |
| `ValueList.tsx` | 列表数据验证下拉：选项、键盘上下/Enter/Tab/Esc、点击外部/滚动关闭 | `ui/dialogs/value_list.rs`、`input.rs`、`menus/grid.rs` | 完成 | 一致（测试）：`value_list_opens_from_menu_arrow_and_alt_down` |

## 5. components/shared（5 个）

| SheetLens 文件 | 功能 | peekpad 对应 | 代码完成 | 效果确认 |
| --- | --- | --- | --- | --- |
| `Accelerated.tsx` | 解析 `(&C)` 菜单加速键：下划线渲染、按字母触发菜单项 | `ui/menus/grid.rs::accelerated_parts`、`popup.rs::accelerator_action` | 完成 | 一致（测试）：`accelerator_labels_drop_ampersand_and_underline_the_letter`、菜单键盘路径 |
| `ColorPalette.tsx` | 颜色调色板：工作簿主题色 5 色×6 档、标准色、最近使用 10 色、当前色描边、清除项 | `ui/menus/palette.rs` | 完成 | 一致（测试）：调色板/颜色相关测试 |
| `Hint.tsx` | 自定义悬停提示（即时、可样式化、可访问性描述） | `ui/tooltip.rs::hint`，已接到状态栏/标签/侧栏/欢迎页等控件 | 完成 | 部分（测试）：工具提示组件编译并随渲染执行；未目视 |
| `OpenWithMenu.tsx` | “打开方式”子菜单：默认程序 + 注册表枚举程序 + 分隔线 + 选择其他程序 | `ui/menus/actions.rs::open_with_entries`、`ui/shell.rs` | 完成 | 部分（测试）：`program_of` 单测与菜单项构造；桌面枚举未端到端验证 |
| `ReleaseNotes.tsx` | 把 GitHub release 正文按 `### Added/Improved/Fixed` 分组渲染 | `ui/dialogs/settings.rs::render_release_notes` | 完成 | 部分（测试）：设置页更新状态渲染测试覆盖展开 |

## 6. components/sidebar（7 个）

| SheetLens 文件 | 功能 | peekpad 对应 | 代码完成 | 效果确认 |
| --- | --- | --- | --- | --- |
| `FileTree.tsx` | 根目录树：懒加载一层、顶部搜索/定位当前文件/刷新/添加根目录/“⋯”菜单（全部展开/全部折叠/自动定位）、搜索遍历根、自动定位、刷新、重命名别名、点击展开（工作簿旁）、标记当前工作簿 | `welcome.rs::render_file_tree`、`app.rs` tree_* | 完成：文件夹展开后先显示“正在读取…”占位行，后台线程读列表（`TreeNode::Loading/Ready/Error` 缓存，同 SheetLens `nodes`），读取失败显示失败行；刷新（顶栏/文件夹菜单）重新读取已展开目录并保留旧列表直到新列表到达；搜索去抖 200ms 后后台扫描，带“正在搜索…”态；⋯ 菜单、定位并滚入、自动定位、当前点标记、工作簿行与点击展开已补 | 部分（测试）：`welcome_tree_locate_expands_and_settings_update_state`、`tree_loads_asynchronously_and_search_groups_results`、`tree_rows_only_list_directories_and_respect_expansion` |
| `FileTreeMenus.tsx` | 根/文件夹/文件三类右键菜单：打开方式、新窗口、刷新、折叠该目录、复制（名称/路径/相对路径）、打开位置、在资源管理器打开、展开/折叠子树、重命名、移除根 | `ui/menus/actions.rs::open_tree_menu`、`copy_entries`、`open_with_entries` | 完成 | 一致（测试）：`tree_and_welcome_menus_actions`（菜单内容）与真实右键接线测试 |
| `FileTreeModel.ts` | 树节点模型：目录/工作簿剪枝、祖先展开、折叠键、搜索节点折叠、父目录/相对根路径 | `app.rs` tree_*、`welcome.rs::{collect_tree_*,prune_search_tree}`、`sheets.rs::relative_under_roots` | 完成：展开/折叠/搜索/相对路径、节点加载状态（`TreeNode`）、搜索结果按“根 → 文件夹 → 工作簿”归并成树并支持文件夹折叠（`tree_search_folded`；只列文件夹的树里文件行隐藏） | 一致（测试）：`search_tree_prunes_hits_into_folders`、`tree_loads_asynchronously_and_search_groups_results` |
| `FileTreeRows.tsx` | 各类型行渲染：根重命名输入、文件夹/工作簿/搜索结果/搜索根行、加载中/读取失败行、当前工作簿标记、悬停移除按钮、菜单绑定 | `welcome.rs::file_tree_row`、`search_folder_row`、`search_file_row` | 完成：加载中行（“正在读取…”）、读取失败行、当前标记、隐藏文件选项（`hideFiles`：首页侧栏树只列文件夹，工作簿旁树才列文件）、搜索结果分组行（根/文件夹/工作簿，可折叠）均已补 | 部分（测试）：`tree_rows_only_list_directories_and_respect_expansion`、`tree_loads_asynchronously_and_search_groups_results` |
| `NoteList.tsx` | 批注面板：按行列排序、数量、空态、点击跳转、悬停/聚焦在网格上预览批注 | `ui/panels/sheet_sidebar.rs::render_notes` | 完成：悬停预览已补 | 部分（测试）：渲染路径执行；悬停预览未目视 |
| `SheetList.tsx` | 左侧工作表列表：筛选、固定分组（可拖动重排）、全部表、隐藏表灰色不可选、固定/取消固定、右键（隐藏/取消隐藏/复制名/标签颜色/固定）、隐藏/取消隐藏按钮、复制提示 | `ui/panels/sheet_sidebar.rs`、`ui/menus/actions.rs::open_sheet_sidebar_menu` | 完成：固定分组拖动重排与复制 Toast 已补 | 部分（测试）：拖动排序无专项测试 |
| `SheetSidebar.tsx` | 侧栏容器：工作表 / 批注两个 tab 与标题栏 | `ui/panels/sheet_sidebar.rs` | 完成 | 一致（测试） |

## 7. components/ui（12 个，React/shadcn 基础组件）

| SheetLens 文件 | 功能 | peekpad 对应 | 代码完成 | 效果确认 |
| --- | --- | --- | --- | --- |
| `button.tsx` | 按钮原语及尺寸/变体/禁用态 | `theme.rs` + 各面板内 GPUI div 按钮 | 替代 | 部分（测试）：样式令牌对齐，未像素目视 |
| `checkbox.tsx` | 复选框原语 | `ribbon.rs` `toggle_button`、`filter_popup.rs` 自绘复选 | 替代 | 部分（测试） |
| `context-menu.tsx` | Radix 右键菜单（图标列、快捷键、子菜单、分隔线、键盘导航） | `ui/menus/popup.rs`、`grid.rs`、`actions.rs` | 替代（等价自研） | 一致（测试）：多组右键菜单测试 |
| `dialog.tsx` | Radix 模态对话框（遮罩、居中/锚点定位） | 各 dialog/overlay 手写 | 替代（等价自研） | 一致（测试） |
| `dropdown-menu.tsx` | Radix 下拉菜单（复选/单选、子菜单） | `ui/menus/popup.rs`、设置语言下拉等 | 替代（等价自研） | 一致（测试） |
| `input.tsx` | 输入框原语 | `ui/text_field.rs` | 替代（等价自研） | 一致（测试） |
| `popover.tsx` | 弹出层原语 | 手写绝对定位弹层 | 替代（等价自研） | 部分（测试） |
| `resizable.tsx` | 可拖拽分隔面板原语 | 各面板分隔条：欢迎侧栏/工作表侧栏/文件树/查找/首页四列拖拽 | 完成（按面板实现） | 部分（测试）：面板/列宽拖拽有测试 |
| `scroll-area.tsx` | 自定义滚动区域 | GPUI `overflow_y_scroll` + `id` | 替代（等价） | 部分（测试） |
| `separator.tsx` | 分隔线原语 | 各面板内 `sep()` / `border_*` | 替代 | 一致（测试） |
| `sonner.tsx` | Toast 通知（复制成功/失败、打开失败） | `app.rs::{toast,show_toast}`、`ui/menus/actions.rs` | 完成：底部轻提示 + 2.2 秒自动消失，复制/打开失败调用 | 部分（测试）：Toast 状态测试；计时消失未专项 |
| `tooltip.tsx` | Radix Tooltip 原语 | `ui/tooltip.rs::hint` 使用 GPUI tooltip | 完成 | 部分（测试）：未目视 |

## 8. hooks/app（13 个）

| SheetLens 文件 | 功能 | peekpad 对应 | 代码完成 | 效果确认 |
| --- | --- | --- | --- | --- |
| `useAppUpdater.ts` | 后台自动更新状态机：检查、下载缓存、进度、取消、安装、重启 | `app.rs::{check_for_updates,load_releases,start_update_scheduler}`、`update.rs` | 部分：检查/发布记录解析/启动与间隔调度有；无下载缓存/进度/取消/安装/重启 | 部分（测试）：JSON 解析/版本比较单测；网络未端到端 |
| `useGridNavigation.ts` | 把光标滚入视野、按名称框跳转、选区改变后导航 | `views/excel/geometry.rs::ensure_selection_visible`、`app.rs::jump_to` | 完成 | 一致（测试）：导航/定位/搜索跳转测试 |
| `useGridReports.ts` | 网格向外汇报：活动格、选区、样式、冻结、筛选、缩放、名称框/公式栏 | `app.rs` 渲染时直接读取 `ExcelState` | 替代 | 一致（测试）：状态栏/公式栏/样式测试 |
| `useHomeColumns.ts` | 首页四列列宽、拖拽调整、持久化与范围钳制 | `app.rs` `welcome_columns`、`PanelKind::HomeColumn`、`welcome.rs::details_header` | 完成 | 部分（测试）：列宽拖拽状态与持久化路径；未专项断言 |
| `useHomeEntries.ts` | 首页数据：文件夹读取/搜索遍历、文件元数据、缺失/固定、分类与搜索过滤、四列排序 | `welcome.rs::collect_entries`、`app.rs` 最近/固定 | 完成：四列排序、文件夹列全部目录与文件（2026-12-31 起不限扩展名，偏离 SheetLens 的只列工作簿）、递归搜索匹配任意文件名已补 | 部分（测试）：`welcome_sort_views_multi_select_history_and_trailing_search`、`welcome_markdown_category_filters_home_rows` |
| `useOpeners.ts` | 打开方式程序列表按扩展名缓存、失败回退空列表 | `ui/shell.rs::list_openers`（带缓存） | 完成 | 部分（测试）：解析单测 |
| `usePanels.ts` | 面板开关与宽度：工作表列表/标签、焦点单元格、文件树显示；文件树/侧栏/搜索/标签行滚动条宽度拖拽与边界 | `app.rs` 状态 + `save_session` | 完成：欢迎侧栏/工作表侧栏/文件树/查找宽度与标签行滚动条宽度（⋮ 手柄拖动，最小 120px，上限保留标签条 96px）均可拖 | 一致（测试）：`sheet_bar_grip_drag_resizes_the_scrollbar`、`split_panes_drag_snaps_and_bars_exist` 等面板宽度测试 |
| `useSearchPanel.ts` | 搜索面板打开/种子文本/聚焦信号/关闭状态 | `app.rs` find_*、`input.rs` | 完成 | 一致（测试） |
| `useSessionEdits.ts` | 会话内编辑：字体/对齐、填充标记、字体颜色、按字符文字颜色、清除、每次改动记录撤销快照 | `views/excel/session.rs` | 完成：按字符文字色与撤销快照已补 | 一致（测试）：`undo_redo_formatting_and_cell_editor_layer`、`session_formatting_*` |
| `useSheets.ts` | 工作表操作：选择/分组、隐藏/取消隐藏（切到相邻可见表）、标签颜色、重排、固定表 | `views/excel/sheets.rs` | 完成 | 一致（测试）：`sheet_tab_menu_hides_unhides_colors_and_list`、`sheet_tabs_drag_to_reorder_visible_sheets` |
| `useShortcuts.ts` | 全局快捷键：F5/Esc、Ctrl+Tab、Ctrl+Shift+Z 重做、Ctrl+Shift+L 筛选、Ctrl+Shift+E 文件树、Ctrl+O/F/G/W/R/Z/Y/B/I/U | `views/excel/input.rs::on_key_down` | 完成：Ctrl+Z/Y、Ctrl+Shift+Z、Ctrl+Shift+E、Alt+PageUp/Down、Ctrl/Shift+Space、F2 已补 | 部分（测试）：既有快捷键测试；新快捷键部分无专项 |
| `useUndo.ts` | 会话编辑撤销/重做栈：标记/格式/文字色/标签色/隐藏表/行列尺寸/隐藏行列/形状偏移快照，关闭标签清历史 | `app.rs::{record_session_edit,undo_session,redo_session}`、`model.rs::SessionSnapshot` | 完成 | 一致（测试）：`undo_redo_formatting_and_cell_editor_layer`（含关闭标签清历史） |
| `useWorkbooks.ts` | 标签与最近记录：打开对话框/拖放/启动参数、去重打开、重载、关闭（当前标签落到剩余最后）、最近 50 + 缺失列表、新窗口打开 | `app.rs`、`actions.rs`、`file_tabs.rs`、`app.rs::open_in_new_window` | 完成（同进程多窗口）：最近上限已改为 50；“新窗口”改为进程内开窗并把标签移走；会话文件多窗口三路合并 | 部分（测试）：打开/重载/关闭/最近/缺失、跨窗口与会话合并测试；50 上限未专项 |

## 9. hooks/grid（17 个）

| SheetLens 文件 | 功能 | peekpad 对应 | 代码完成 | 效果确认 |
| --- | --- | --- | --- | --- |
| `gridShared.ts` | 网格各 hook 共享的类型分组（视口/隐藏行列/度量/查询/选择命令/绘制引用/拆分状态/session setter） | `views/excel/model.rs` 等 | 替代 | — |
| `useCellBlocks.ts` | 按工作簿修订号缓存、按需分块取单元格数据，滚动前 ensureBlocks | `peekpad-excel` `Book` 整表缓存 + `prepare.rs` 视口取数 | 完成（等价：整表按需取视口，无分块协议） | 一致（测试）：打开/滚动/大表增长测试 |
| `useGridClipboard.ts` | Ctrl+C：Excel TSV 布局（跳过隐藏行列、整行/列到已用范围）、复制选框爬动虚线、Esc 清除、富文本 HTML 复制、2 万格上限 | `geometry.rs::selection_tsv`、`copy_html.rs`、`ui/clipboard.rs`、`input.rs::copy_selection` | 完成：跳过隐藏行列 + Excel HTML 富格式（Win32 CF_HTML）已补 | 一致（测试）：`multi_area_selection_formats_and_copies_visible_cells_only`、`ctrl_a_selects_all_and_ctrl_c_copies_tsv` |
| `useGridDebugReadout.ts` | 开发构建绘制耗时/统计数据采集与展示 | 未做（仅开发构建） | 未做（开发调试） | — |
| `useGridEditing.ts` | 只读单元格文字覆盖层开启/关闭（双击/F2/Enter）、合并格锚点、外部点击暂存选区（keptStretch）、数据验证列表（指针/键盘触发、外部关闭）、按字符着色回调 | `ui/dialogs/cell_editor.rs`、`ui/dialogs/value_list.rs`、`ui/text_field.rs` | 完成：只读文字层、双击/F2/外部关闭与选区暂存；按字符着色回调已接并在文字层里渲染（含富文本 run 颜色） | 部分（测试）：双击/F2/Esc/外部点击/选区暂存已测（`cell_editor_*`）；`cell_editor_rich_and_character_colour_highlights`；Enter 打开未专项 |
| `useGridFilters.ts` | 筛选应用/清除/按表记忆、文件 autoFilter 与功能区覆盖、隐藏行计算、筛选计数、筛选后滚动锚点 | `session.rs` 筛选函数、`model.rs::effective_auto_filter/filter_hidden`、`filter_popup.rs` | 完成 | 部分（测试）：筛选开关、值搜索与应用有测试 |
| `useGridHover.ts` | 指针停留 550ms 显示批注框（优先）或截断文本完整提示；离开/滚动隐藏；批注框与格子间“过桥”保持 | `input.rs::{update_hover_tip,clear_hover_tip,note_guard}`、`paint.rs::render_hover_tip` | 完成：延迟提示、截断即时提示、引线、“过桥”保持（批注框与单元格之间的带状 guard 区域，同 SheetLens `NoteTip.guard`：指针穿过邻居格也不切换/关闭批注框）已补 | 一致（测试）：`note_hover_guard_keeps_note_while_crossing_towards_the_box`、`hover_tip_and_filter_value_search_state`；像素未目视 |
| `useGridKeys.ts` | 网格键盘：方向/Shift 扩展、Ctrl+方向跳边界、Ctrl+Home/End、PageUp/Down、Alt+PageUp/Down 跨表、Ctrl/Shift+Space 整行整列、Ctrl+A、Ctrl+C、Enter/Tab/Shift+Tab、Home/End、合并格规则、F2 打开文字层 | `input.rs::on_key_down`、`move_selection/edge_jump/page_selection/row_edge` | 完成 | 部分（测试）：既有键盘测试；Alt+PageUp/Down、Ctrl/Shift+Space、F2 无专项（F2 在 CellEditor 测试覆盖） |
| `useGridMenu.ts` | 右键菜单目标（单元格/行/列标题）、批注、列表验证、搜索文本、批注预览状态 | `ui/menus/grid.rs`、`input.rs::build_cell_menu` | 完成 | 一致（测试）：`grid_right_click_menu_*` |
| `useGridPaint.ts` | 单帧命令式绘制：双画布基础/覆盖层，DOM 叠层（筛选按钮、验证箭头、CellEditor、形状层、打印区域标记），滚动/缩放坐标换算，性能计数 | `views/excel/{prepare,paint,decor,text,shapes}.rs`、`ui/dialogs/cell_editor.rs` | 完成（除调试计数）：CellEditor（溢出框/样式/背景/对齐/绿框/富文本与按字符色）、形状层（含外链缺失占位）、outline 沟槽、拆分滚动条、悬停提示、RTL 基方向已接 | 部分（测试）：无头渲染/几何测试 + `cell_editor_spills_box_and_matches_cell_style`、`cell_editor_rich_and_character_colour_highlights`；像素未目视 |
| `useGridPointer.ts` | 指针：单击/双击/右键、拖选、Ctrl 多区域选择、表头整行/整列拖选、边缘自动滚动、**拖动调整行高列宽**、双击边界自动适应、拆分线拾取、分级显示按钮命中 | `input.rs::{on_grid_mouse_down,on_grid_mouse_move,end_drag,track_grid_drag_pointer,drag_autoscroll_tick,resize_autoscroll_tick}` | 完成：行列拖拽/自适应、Ctrl 多区域、拆分线拖动、分级命中、双击打开文字层、拖选与行列尺寸拖动的边缘自动滚动均已补——窗口级鼠标监听在拖选/拖动尺寸期间持续记录指针（移出网格/窗口也能收到），指针超出网格视口时约 60fps 按越界程度滚动（最多约 40px/帧）；拖选把选区延伸到夹在边缘的格子，列宽/行高拖动只滚对应轴、滚动量计入指针位移（`ResizeDrag.start_scroll_*`），松手停止 | 一致（测试）：`resize_columns_and_rows_*`、`multi_area_*`、`split_panes_*`、`outline_group_*`、`shift_wheel_scrolls_horizontally_and_drag_autoscroll_pulls_the_selection`、`resize_drag_at_edge_autoscrolls_columns` |
| `useGridScroll.ts` | 滚动位置 ref 管理；按工作簿+工作表恢复滚动/缩放/文件自带视图；切表记忆；滚轮缩放；拆分窗格滚轮；空白区增长 | `input.rs::on_grid_scroll`、`geometry.rs::set_zoom/clamp_scroll/maintain_void`、`model.rs::sheet_views` | 完成：每表滚动/选区/缩放/视图开关/冻结/拆分恢复已补；文件 topLeftCell 偏移扣除冻结带，隐藏行列变更后夹回范围 | 部分（测试）：滚动/缩放/拆分测试 + `frozen_outline_scroll_matches_excel_initial_and_group_toggle`；切表记忆无专项 |
| `useGridSizing.ts` | 根据已读单元格内容自动列宽/行高（列宽按最长文本、行高按换行行数），只记录被用户触发的尺寸 | `input.rs::{try_start_resize,autofit_axis,estimate_text_width}` | 完成（按文本宽度估算，非完整排版度量） | 部分（测试）：`resize_columns_and_rows_by_drag_and_autofit` 覆盖拖拽，自适应未专项 |
| `useGridWheel.ts` | 滚轮：Ctrl+滚轮每次 15% 缩放；拆分窗格独立滚动；Shift 横向；指针事件转发到叠层 | `input.rs::on_grid_scroll` | 完成：Ctrl+滚轮步长 15%、拆分窗格滚动与普通模式 Shift+滚轮横向滚动（平台没换轴时把纵向滚动量当横向）均已补 | 一致（测试）：`shift_wheel_scrolls_horizontally_and_drag_autoscroll_pulls_the_selection` |
| `useSheetLayout.ts` | 按筛选/隐藏行列构造显示行索引映射，合并显示行号，处理冻结偏移 | `views/excel/model.rs`（metrics/effective_auto_filter/rebuild_hidden_metrics/row_range） | 完成：分级显示折叠隐藏已纳入 | 部分（测试）：筛选/隐藏行列/分级测试 |
| `useSheetSession.ts` | 每工作表会话：文件行列尺寸+用户覆盖、隐藏行列覆盖、形状偏移、滚动/缩放恢复、网格线/标题、筛选种子、切表保存 | `ExcelState` 的 per-sheet map + `model.rs::{capture_view,select_sheet}` | 完成：每表视图状态与尺寸/隐藏/形状偏移均已保存恢复 | 部分（测试）：`split_view_*` 等；切表记忆无专项 |
| `useSplitBars.ts` | 拆分窗格：每带独立滚动条（横条在标签行显示）、拖动拆分线换行列边界、拆分条几何与镜像同步 | `input.rs::{try_start_split_drag,update_split_drag,try_start_split_scroll,split_hbar_mouse_down}`、`paint.rs::paint_split`、`prepare.rs`（按 `split_pane_views` 抓所有窗格）、`geometry.rs::ensure_selection_visible`（按 `SplitView.focus_*` 滚动聚焦窗格） | 完成：点击网格记录焦点窗格，键盘导航/跳转只滚聚焦窗格那条带；单元格快照覆盖所有窗格可见行列（滚动过的窗格不再空白）；文件自带拆分（`state="split"` + `topLeftCell`）在打开工作表时恢复（session 覆盖优先）；A1 拆分对齐到屏幕中点所在列/行边界；标签隐藏时网格底部 16px 行画拆分水平条；拆分滚动条补齐 ▲▼ / ◀▶ 三角按钮与步进（`SplitVBar.arrow` / `SplitHBar.arrow` 统一几何与命中） | 部分（测试）：`split_panes_drag_snaps_and_bars_exist`、`split_panes_snapshot_covers_scrolled_panes`、`split_drag_snaps_with_top_left_pane_scrolled`、`split_at_a1_snaps_to_middle_column_and_row_boundaries`、`split_keyboard_reveal_scrolls_the_focused_pane_band`、`file_split_pane_is_restored_on_open`；像素未目视 |

## 10. lib/core（5 个）

| SheetLens 文件 | 功能 | peekpad 对应 | 代码完成 | 效果确认 |
| --- | --- | --- | --- | --- |
| `column.ts` | 列字母 ↔ 索引、单元格引用、`A1`/区域/`Sheet!A1` 解析、行列上下限 | `views/excel/geometry.rs`、`input.rs`、`app.rs` 定位 | 完成 | 一致（测试）：定位/引用/导航测试 |
| `geometry.ts` | Point/Rect/Size/CellRect/ScrollPos 基础几何类型 | `views/excel/model.rs`、`geometry.rs` 内类型 | 替代 | — |
| `gridMetrics.ts` | 网格度量与命中核心：列宽/行高/偏移、行列换算、cellKey、spanAt、文本宽度估算与字体装饰映射、边框加重与解析、样式按行/列覆盖、筛选转换、命中测试 | `geometry.rs`、`model.rs`、`borders.rs`、`style.rs`、`text.rs` | 完成（等价移植，函数对应） | 一致（测试）：7 个 `grid_logic` + 多组无头几何/合并/边框单测 |
| `gridSplit.ts` | 冻结与拆分模型：splitPanes 分窗格 band 几何、冻结带计算、SPLIT_BAR 常量 | `geometry.rs::{freeze_px,toggle_freeze,split_layout,split_pane_views}`、`model.rs::{SplitView,ensure_metrics}` | 完成：`SplitView` 增记焦点窗格（`focus_right`/`focus_bottom`）；`split_pane_views` 给出与 `paint_split` 一致的逐窗格 (scroll_x, scroll_y, body_w, body_h)；`ensure_metrics` 按文件 `layout.split`（twips + topLeftCell）恢复拆分 | 一致（测试）：`freeze_panes_*`、`split_view_*`、`file_split_pane_is_restored_on_open` |
| `viewMode.ts` | 视图模式（normal/pageBreak）与按打印区域决定初始视图 | `model.rs::{ViewMode,initial_view_mode}` | 完成 | 一致（测试）：`view_mode_switches_and_panels_toggle`、paging 单测 |

## 11. lib/data（7 个）

| SheetLens 文件 | 功能 | peekpad 对应 | 代码完成 | 效果确认 |
| --- | --- | --- | --- | --- |
| `excel.ts` | 前端数据契约 + Tauri IPC：打开工作簿、取格、搜索、版式、列值、筛选行、当前区域、边界格、读取区域/日期语言、读取形状媒体 | `crates/peekpad-excel`（`Book` 等、`media.rs`）+ `peekpad-core` 检测 | 完成：`read_media`/base64 已补；peekpad 额外支持文本/Markdown/PDF/图片 | 部分（测试）：后端 173 测试 + 无头测试 + 形状媒体夹具 |
| `fileInfo.ts` | 批量取文件大小/修改时间，缺失返回 null | `welcome.rs::collect_entries` 直接 `fs::metadata` | 完成 | 一致（测试）：`welcome_page_renders_*` |
| `fileTree.ts` | 树持久化与命令：根/展开/显示/别名/自动定位读写、列目录、递归搜工作簿、相对根路径 | `app.rs` 会话、`welcome.rs` 遍历 | 完成：自动定位持久化/定位命令已补；搜索预算与深度同 SheetLens（5000 目录、200 结果、深度 12） | 一致（测试）：树单测与定位测试、`tree_loads_asynchronously_and_search_groups_results` |
| `fonts.ts` | 通过后端枚举系统已装字体（GDI） | `ui/shell.rs::list_fonts`（winreg 枚举） | 完成：系统字体枚举并合并候选去重排序 | 部分（测试）：字体下拉渲染执行；枚举未单测 |
| `openers.ts` | 按扩展名缓存“打开方式”程序列表、调用 open_with | `ui/shell.rs` | 完成 | 部分（测试）：解析单测；真实注册表枚举未端到端验证 |
| `recent.ts` | 最近文件（保留 50、菜单显示 10）、缺失文件、收藏文件、收藏文件夹、路径键/文件名辅助 | `app.rs` 最近/收藏、`sheet_sidebar`、`actions.rs` | 部分：最近上限已改为 50；收藏文件夹 pinnedDirs 未做 | 部分（测试）：`session_persists_*`、`tree_and_welcome_menus_actions` |
| `update.ts` | 更新 API 封装：查询状态、列发布记录、版本比较、检查/下载/取消/安装/重启 | `src/update.rs`、`app.rs` 更新方法 | 部分：发布记录读取/版本比较/检查/偏好有；下载/取消/安装/重启未实现 | 部分（测试）：解析与版本比较单测 |

## 12. lib/model（13 个）

| SheetLens 文件 | 功能 | peekpad 对应 | 代码完成 | 效果确认 |
| --- | --- | --- | --- | --- |
| `fontColor.ts` | 字体颜色默认值与持久化 | `app.rs` `font_color` 会话字段 | 完成 | 一致（测试）：会话持久化测试 |
| `formats.ts` | 会话格式模型：字体/字号/加粗/斜体/下划线/删除线/水平垂直对齐/换行/字体色/填充、按字符颜色 runs、ActiveCellStyle、筛选类型与辅助函数 | `views/excel/model.rs::CellFormat/TextColorRun`、`session.rs`、`style.rs` | 完成：按字符文字颜色已补 | 部分（测试）：格式/迷你工具栏/文字色测试 |
| `marks.ts` | 填充标记（审查标记）默认色/持久化/按选区涂色/清除 | `session.rs::{apply_mark_fill,remember_recent_color}`、`app.rs` | 完成 | 一致（测试）：`session_formatting_changes_fill_and_font_color` |
| `outline.ts` | 分级显示：文件分组行/列 + 会话组合/取消组合/折叠展开、沟槽宽度/层级按钮几何、命中测试 | `model.rs::{EffectiveOutline,SessionOutline}`、`session.rs::apply_outline_command`、`paint.rs::paint_outline_chrome`、`input.rs::try_outline_action` | 完成：修正汇总 +/- 按钮命中表头偏移；展开/收起按 Excel 保持左上角单元格/跳到组首，嵌套组收起展开规则与 SheetLens 一致；沟槽按冻结/主窗格裁剪（小圆点不会漏到冻结列、括号线在汇总列滚出可见区时仍按可见明细列绘制、汇总按钮可见时才出现） | 一致（测试）：`outline_group_command_and_level_toggle_hides_rows`、`outline_summary_plus_button_toggles_rows_and_cols`、`frozen_outline_scroll_matches_excel_initial_and_group_toggle` |
| `pagination.ts` | 分页算法：纸张/边距/缩放/适合页数/打印标题/手动分页符/合并区域/页数计算 | `views/paging.rs` | 完成（逐函数移植） | 一致（测试）：7 个分页单测 |
| `palette.ts` | 调色板：主题色 10 基色× tints/shades、标准色、最近色持久化、合法颜色校验，工作簿主题注入 | `ui/menus/palette.rs`、`theme.rs`、`app.rs` 最近色、`excel/session.rs` 主题解析 | 完成 | 一致（测试）：调色板/颜色相关测试 |
| `presetShapes.ts` | OOXML 预置几何（`prstGeom`）公式求值与自定义几何路径解析 | `views/excel/shapes.rs`、`preset-shapes.json` | 完成 | 部分（测试）：形状夹具 + 后端 drawing 测试 |
| `selection.ts` | 选区模型：单区/行/列/整表、多区域 `areasOf`/`toggleArea`、合并格整块、保存选区、可见行过滤、复制来源、选区引用与尺寸 | `views/excel/model.rs::Selection`、`geometry.rs`、`input.rs` | 完成：多区域选区与可见行列复制过滤已补 | 一致（测试）：`multi_area_selection_formats_and_copies_visible_cells_only` 等 |
| `sheetPanels.ts` | 工作表列表/标签条两个开关的持久化 | `app.rs` `show_sheet_list`/`show_sheet_tabs` 会话 | 完成 | 一致（测试）：`view_toggles_change_grid_settings`、会话测试 |
| `sheetPins.ts` | 按工作簿固定工作表读写 | `excel/sheets.rs`、`app.rs` `sheet_pins` 会话 | 完成（含侧栏固定分组拖动排序） | 部分（测试）：固定表测试；拖动排序无专项 |
| `sheetView.ts` | 每表会话视图状态：滚动位置、筛选、缩放、网格线/标题、列宽行高、隐藏行列、形状拖拽偏移、视图锚点 | `views/excel/model.rs::SheetViewState/ExcelState::sheet_views` | 完成 | 部分（测试） |
| `tabs.ts` | 打开工作簿模型：每表光标、标记、格式、文字色、冻结、筛选覆盖、分级显示会话、拆分点、标签色、隐藏覆盖、默认视图/每表视图切换、重读修订号 | `app.rs::OpenDoc` + `views/excel/model.rs::ExcelState` | 完成：每表视图/光标/冻结/拆分/分级/文字色均已补 | 部分（测试）：标签/工作表/格式/视图/分级测试 |
| `validationList.ts` | 列表数据验证取值：内联逗号列表、单元格区域引用、定义名称、跨表前缀、去重 | `ui/dialogs/value_list.rs`、`peekpad-excel` 定义名称 | 完成 | 一致（测试）：`value_list_opens_from_menu_arrow_and_alt_down` |

## 13. lib/render（11 个）

| SheetLens 文件 | 功能 | peekpad 对应 | 代码完成 | 效果确认 |
| --- | --- | --- | --- | --- |
| `canvasPaging.ts` | 分页预览绘制：打印区域裁剪、页码水印、自动/手动分页线（蓝虚线/实线）、打印区域外灰罩 | `views/excel/paint.rs::{paint_page_watermark,paint_page_break,print_rect_doc}`、`paging.rs` | 完成 | 部分（测试）：分页单测与视图测试；像素未目视 |
| `canvasPaint.ts` | 画布绘制主流程：填充/图案/边框/合并/批注三角/选中与活动格/复制虚线/焦点十字/页码/分页线/筛选按钮/验证箭头/表头/分级沟槽/冻结拆分/旋转文本等 | `views/excel/{paint,borders,decor,text,shapes}.rs` | 完成：分级沟槽、形状层、拆分条、只读层、悬停提示、旋转/竖排单元格文本、RTL 基方向（`readingOrder=2` 在文字前加零宽 RLM）已补 | 部分（测试）：无头渲染/几何测试；像素未目视 |
| `canvasPatterns.ts` | 17 种 Excel 单元格图案的 8×8 掩码与跨格对齐铺设 | `views/excel/decor.rs::{pattern_tile,paint_pattern}` | 完成（17 种掩码逐一对应） | 部分（测试）：代码对照，无像素确认 |
| `canvasText.ts` | 文本度量：字体栈/PANOSE 回退、宽度缓存、行度量、CJK/拉丁换行、富文本 run 拆分、清缓存 | `views/excel/text.rs`、`style.rs`、`theme.rs` | 完成 | 部分（测试）：换行单测；像素未目视 |
| `canvasTextPaint.ts` | 文本绘制：对齐/缩进/换行/自动缩小/旋转/竖排/删除线/上下标/富文本 run/按字符着色/两端对齐 | `views/excel/text.rs` | 完成：按字符着色、`paintTurnedText`（±90/任意角度旋转、255 竖排、换行、垂直与水平对齐、整格裁剪）、RTL 基方向（单行/换行/缩小/旋转/富文本/竖排路径都加 U+200F 前缀，按字符颜色区间随之平移）已移植 | 部分（测试）：`turned_text_placement_matches_sheetlens_rules`、`stacked_origin_centres_and_aligns_each_character`、`rotated_cell_text_svg_rasterizes_with_system_fonts`、`turned_cell_text_and_rich_shape_fills_paint`、`rtl_prefix_shifts_character_colour_ranges`；像素未目视 |
| `canvasTheme.ts` | 读取 CSS 变量解析成画布 RGBA 主题色 | `src/theme.rs` | 替代（等价） | 部分（测试）：令牌已换算对齐；未目视 |
| `condIcons.ts` | 条件格式图标集矢量绘制：箭头/交通灯/信号/旗帜/符号/星级/四分区，按档位着色（含灰化） | `views/excel/decor.rs::paint_cond_icon` | 完成：14px 矢量箭头/红绿灯/旗帜/符号/分级条/四分区/红黑 | 部分（测试）：后端条件格式测试；矢量外形未像素目视 |
| `gridView.ts` | 纯函数生成单帧视图模型：可见行列/冻结拆分窗格/样式解析/合并/条目/打印区/选区/焦点/隐藏行列/分级/形状/文本色 | `views/excel/{prepare,model,geometry}.rs` | 完成：分级/形状/多区域/文字色已进入 GridPaint | 部分（测试） |
| `paintPrimitives.ts` | 绘制基础：fill/line/lighten/scale、表头字体、筛选按钮与批注标记常量、填充计数 | `paint.rs`、`decor.rs`、`borders.rs` | 完成（等价） | 部分（测试）：无头渲染；像素未目视 |
| `paintTimings.ts` | 开发性能采样（中位数/p95）与绘制读数文本 | 未做（仅开发构建） | 未做（开发调试） | — |
| `shapePatterns.ts` | 54 种 DrawingML 形状图案掩码（形状填充） | `views/excel/shape_patterns.rs`、`shapes.rs::pattern_defs` | 完成：54 种掩码已引入并逐像素铺进 8×8 SVG `<pattern>`，锚在形状左上角 | 部分（测试）：`pattern_fill_rasterizes_eight_pixel_tiles`、`rotated_pattern_fill_follows_placement`；像素目视未做 |

## 14. lib/ui（13 个）

| SheetLens 文件 | 功能 | peekpad 对应 | 代码完成 | 效果确认 |
| --- | --- | --- | --- | --- |
| `autoUpdate.ts` | 自动检查/自动下载偏好与检查间隔持久化 | `update.rs::UpdatePreferences`、`app.rs` 会话 `update_*` | 完成 | 部分（测试）：偏好持久化测试；自动下载偏好未驱动下载 |
| `clipboard.ts` | 纯文本复制（含旧式选区回退）与 `copyRich` 同时写 text/plain + text/html | `ui/clipboard.rs::set_rich`（Win32 CF_HTML） | 完成 | 部分（测试）：`multi_area_*` 覆盖 HTML 生成；剪贴板 CF_HTML 未端到端 |
| `copyHtml.ts` | 生成 Excel 可识别的 HTML 表格：合并 colspan/rowspan、边框/填充/字体/对齐 CSS、富文本 run、隐藏行过滤 | `views/excel/copy_html.rs::selection_html` | 完成 | 部分（测试）：`multi_area_selection_formats_and_copies_visible_cells_only` |
| `debugPanels.ts` | 开发构建形状调试面板开关与订阅（Ctrl+Shift+D） | 未做 | 未做（开发调试） | — |
| `focusCell.ts` | 焦点单元格开关默认值/持久化 | `app.rs` `focus_cell` 会话 | 完成 | 一致（测试）：`view_toggles_change_grid_settings`、会话测试 |
| `homeColumns.ts` | 首页四列宽度读写、范围钳制（最小/最大 800） | `app.rs` `welcome_columns` 会话 | 完成 | 部分（测试）：拖拽状态测试 |
| `homeSidebar.ts` | 首页侧栏折叠持久化 | `app.rs` `welcome_sidebar_collapsed` 会话 | 完成 | 一致（测试）：`welcome_page_renders_*`、会话测试 |
| `homeSort.ts` | 首页表头排序状态/切换列/升降序持久化 | `app.rs` `home_sort_key/home_sort_desc` 会话 | 完成 | 部分（测试）：`welcome_sort_views_multi_select_history_and_trailing_search` |
| `homeView.ts` | 首页 9 种视图（详情/列表/图标各三档尺寸）、视图菜单映射、持久化 | `app.rs::WelcomeView/welcome_scale` 会话、`welcome.rs` 下拉菜单 | 完成 | 部分（测试）：视图 9 档步进测试 |
| `i18n.ts` | 语言：存储优先、系统语言自动检测（ja/en/其他默认 zh-CN）、英文 key 词典与 `{}` 占位符 | `src/i18n.rs`、`locales/*.json` | 完成：会话优先、系统语言自动检测已补；`t("welcome.open")` / `t_fmt("filter.selected", ...)` 英文 key 风格，三语 JSON key/占位符数量一致 | 一致（测试）：`settings_language_switches_ui_and_persists`、`all_locales_share_keys_and_placeholder_counts` |
| `utils.ts` | `cn` 类名合并工具 | GPUI 样式 | 替代 | — |
| `welcomeSpot.ts` | 首页上次停留的列表（最近/收藏）与文件夹，持久化以返回原位 | `app.rs` `welcome_list`/`welcome_folder` 会话 | 完成 | 部分（测试）：会话持久化测试 |
| `zoom.ts` | 缩放范围 10%–400%、按钮步长 10%、Ctrl+滚轮步长 15%、默认 100% | `views/excel/model.rs::{MIN_ZOOM,MAX_ZOOM,ZOOM_STEP,ZOOM_WHEEL_STEP}` | 完成 | 部分（测试）：缩放按钮/滑块测试；Ctrl+滚轮 15% 无专项 |

## 15. src-tauri（后端与 Tauri 壳，共 42 个，含 build.rs）

说明：`peekpad-excel` 与 `src-tauri/src` 的 cond / drawing / excel / formula / layout / numfmt 逐文件对应；差异主要是 peekpad 为兼容 Rust 版本把 `let` 链改写成嵌套 `if`，以及把 `FilterScope` 展开成参数，功能等价。Tauri 命令层（commands / state / windows / update / fonts / openers）在 peekpad 中被 GPUI 应用直接调用或部分替代。

| SheetLens 文件 | 功能 | peekpad 对应 | 代码完成 | 效果确认 |
| --- | --- | --- | --- | --- |
| `build.rs` | Tauri 构建脚本 | — | 替代 | — |
| `commands.rs` | Tauri IPC 命令层：warm_layouts、open_workbook、get_cells、search_workbook、sheet_layout、set_short_date、set_reader_locale、column_values、filter_rows、current_region、edge_cell、close_workbook/release_window、list_directory、file_info、search_tree/walk_workbooks、search_directory、read_media、base64、run | `peekpad-excel` 直接调用 + `app.rs`/`welcome.rs`/`shell.rs`/`ui/shell.rs`；同进程各窗口各自持有打开的文档，关窗后随之释放 | 完成（同进程多窗口）：read_media/base64 已补 | 部分（测试）：后端 173 测试 + 无头测试；媒体夹具 |
| `cond.rs` | 条件格式模块声明 | `peekpad-excel/src/cond.rs` | 完成 | 一致（测试） |
| `cond/apply.rs` | 把条件格式规则应用到单元格（字体/填充/边框、色阶、数据条、图标、重复值/唯一值） | `peekpad-excel/src/cond/apply.rs` | 完成（等价移植） | 一致（测试） |
| `cond/model.rs` | 条件格式规则模型、比较/日期序列、区间列、颜色混合 | 同路径 | 完成（100% 同源） | 一致（测试） |
| `cond/parse.rs` | 解析工作表条件格式 XML、dxf 样式、x14 扩展数据条 | 同路径 | 完成（等价移植） | 一致（测试） |
| `cond/tests.rs` | 条件格式单测（590 行） | 同路径 | 完成（100% 同源） | 一致（测试） |
| `drawing.rs` | 绘图层模块声明 | `peekpad-excel/src/drawing.rs` | 完成 | 后端解析测试通过；界面已渲染 |
| `drawing/geometry.rs` | `Grid::reach`：只计算绘图撑开的工作表滚动范围，不再参与任何画出来的几何 | 同路径 | 完成（100% 同源） | 一致（测试） |
| `drawing/model.rs` | 形状模型：`Shape.anchor` 三选一（`twoCell`/`oneCell`/`absolute`，尺寸按文件像素 `ext` 原样携带）、填充/渐变/图案、描边/箭头、文本段落/run、图片裁剪、组合（仅 `fx/fy/fw/fh` 比例）、预置/自定义几何 | 同路径 | 完成（100% 同源，另增 `Shape.link` 保存 `r:link` 外链原始目标） | 一致（测试） |
| `drawing/parse.rs` | 解析 drawing XML：sp/pic/cxnSp/grpSp、锚点（不接触列宽、不回推单元格）、主题样式、形状/连接线文本、图片裁剪、箭头/虚线 | 同路径 | 完成（等价移植，剔除部分类型别名；`a:blip` 同时读取 `r:embed` 与 `r:link`） | 一致（测试） |
| `drawing/tests.rs` | 形状解析单测（含锚点三形式、组合/嵌套组合、`Grid::reach` 三条） | 同路径 | 完成 | 一致（测试） |
| `excel.rs` | 工作簿读取模块声明 | 同路径 | 完成 | 一致（测试） |
| `excel/filter.rs` | 筛选匹配器 | 同路径 | 完成（100% 同源） | 一致（测试） |
| `excel/model.rs` | WorkbookInfo/SheetInfo/Cell/Hit/Matcher/ValueCount 等模型 | 同路径 | 完成（98% 同源） | 一致（测试） |
| `excel/read.rs` | 工作簿加载与缓存、取格、当前区域、边界格、列值、筛选行、搜索、重算公式值、写辅助 | 同路径 | 完成（`FilterScope` 参数化改写，等价） | 一致（测试）：peekpad-excel 172 测试 |
| `excel/tests.rs` | 工作簿读取单测（含 3 个 `#[ignore]` 本机工作簿测试） | 同路径 | 完成（等价移植） | 一致（测试） |
| `fonts.rs` | 通过 GDI 枚举本机已装字体 | `ui/shell.rs::list_fonts`（winreg 枚举并剥离后缀） | 完成 | 部分（测试）：字体下拉渲染执行；枚举未单测 |
| `formula.rs` | 公式求值器：单元格/区域/名称、跨表、IF/函数分派、算术/比较/字符串、循环引用 | 同路径 | 完成（100% 同源） | 一致（测试） |
| `formula/functions.rs` | 公式函数库（SUM/AVERAGE/COUNT/IF/IFS/AND/OR/NOT/LOOKUP/INDEX/MATCH/VLOOKUP/文本/日期等） | 同路径 | 完成（99% 同源） | 一致（测试） |
| `formula/parse.rs` | 公式词法/语法分析（运算符优先级、引用、区域、跨表名、字符串、错误） | 同路径 | 完成（99% 同源） | 一致（测试） |
| `formula/tests.rs` | 公式单测 | 同路径 | 完成（100% 同源） | 一致（测试） |
| `layout.rs` | xlsx 解包读取：部件查找、主题/调色板、共享字符串、样式、版式缓存、打印 DPI/打印机 devmode 读取 | 同路径 | 完成（99% 同源） | 一致（测试） |
| `layout/drawing_link.rs` | 把 drawing 部件通过关系文件挂到工作表，读取实体文本 | 同路径 | 完成（100% 同源；另增 `part_rels_all` 区分 `TargetMode="External"` 的内部/外部关系，`r:link` 外链保留原始目标，内链解析为包内部件） | 一致（测试，后端） |
| `layout/model.rs` | 工作表版式模型：单元格/行列/合并/样式/验证/批注/条件格式/图片/分级显示/打印设置/页面视图等 | 同路径 | 完成（100% 同源） | 一致（测试） |
| `layout/notes.rs` | 读取批注/旧式 VML 批注及锚点框、字体 | 同路径 | 完成（等价移植） | 一致（测试） |
| `layout/sheet.rs` | 解析 worksheet XML：单元格值/公式/富文本/行列/合并/冻结/筛选/验证/超链接/条件格式/图片/打印区等 | 同路径 | 完成（等价移植） | 一致（测试） |
| `layout/strings.rs` | 共享字符串与富文本 run（字体/颜色/上下标） | 同路径 | 完成（等价移植） | 一致（测试） |
| `layout/style.rs` | 解析 styles.xml：numFmt/字体/填充/边框/cellXfs/主题/语言日期格式/打印样式 | 同路径 | 完成（100% 同源） | 一致（测试） |
| `layout/tests.rs` | 版式解析单测（含 2 个 `#[ignore]` 本机工作簿测试） | 同路径 | 完成（等价移植） | 一致（测试）：170+ 通过、7 个忽略为本机文件 |
| `layout/workbook.rs` | 解析 workbook.xml：sheet 列表/隐藏状态/定义名称/打印区域/打印标题/主题色/标签色/重算标志 | 同路径 | 完成（100% 同源） | 一致（测试） |
| `numfmt.rs` | 数字格式分派与读取器区域设置 | 同路径 | 完成（100% 同源） | 一致（测试） |
| `numfmt/date.rs` | 日期/时间格式渲染：区域月/星期/上下午、纪元、elapsed、串行日期边界 | 同路径 | 完成（等价移植） | 一致（测试） |
| `numfmt/number.rs` | 数字格式渲染：分节/条件、千分位、小数、百分比、科学计数、分数、货币、常规 | 同路径 | 完成（98% 同源） | 一致（测试） |
| `numfmt/tests.rs` | 数字格式单测 | 同路径 | 完成（100% 同源） | 一致（测试） |
| `openers.rs` | Windows 注册表枚举“打开方式”（App Paths + ProgID）、open_with、命令行程序解析、跳过自身 | `crates/peekpad/src/ui/shell.rs` | 完成（移植） | 部分（测试）：`program_of` 单测；注册表枚举未端到端验证 |
| `lib.rs` | Tauri 模块导出与命令注册 | `src/lib.rs` + GPUI 应用入口 | 替代 | — |
| `main.rs` | Tauri 二进制入口 | `crates/peekpad/src/main.rs` | 替代 | — |
| `state.rs` | 多窗口共享工作簿 Store（所有者在窗口集合、最后关闭释放）、启动文件、窗口文件、拖拽幽灵状态 | `app.rs::OpenDoc`/`docs` 各窗口独立内存（移交标签时在目标窗口按路径重开，等价于 SheetLens 重开时前端会话态不随窗口走）；幽灵窗状态在 `Peekpad::file_drag_ghost_window`；会话文件多窗口三路合并（`session_entries`/`merge_session_entries`） | 完成（按路径移交 + 三路合并） | 部分（测试）：多窗口移交与会话合并无头测试；真实窗口未端到端 |
| `tests.rs` | 后端集成测试：窗口框架命中、启动参数、目录/工作簿过滤、search_tree/search_directory、程序解析、图片类型、base64、file_info、关闭窗口释放工作簿 | `tests/*.rs` + 各 crate 单测 | 替代（覆盖分散） | 部分（测试）：多数有对应测试；图片类型/base64/窗口释放/拖拽幽灵无对应 |
| `update.rs` | 自动更新引擎：GitHub release 检查、通道、下载缓存/校验、部分下载、解压替换 exe、刷新文档/manifest、PowerShell 重启/替换、清理残留 | `src/update.rs`、`app.rs` 更新流程 | 部分：GitHub release 检查/版本比较/偏好/调度已补；下载缓存校验、替换 exe、重启安装未实现 | 部分（测试）：解析/版本比较单测；线上未端到端 |
| `windows.rs` | 多窗口管理：启动文件/窗口文件、指针下窗口定位、拖标签到已有窗口或新窗口、幽灵窗创建/移动/隐藏/销毁 | `app.rs::{open_peekpad_window, window_bounds_near}`、`ui/panels/file_tabs.rs`（落点判定、移交、撕出）、`ui/ghost.rs`（幽灵窗）、`native.rs`（HWND/光标/z 序命中） | 完成（同进程多窗口等价实现） | 部分（测试）：无头多窗口测试覆盖开窗、落点判定、移交、撕出与会话合并；真实 Windows 的幽灵窗移动、透明与鼠标捕获未目视 |

---

## 缺口处理状态（2026-12-23 补齐后）

第一轮列出的 10 类主要缺口（CellEditor/按字符颜色、撤销重做、行列拖拽/拆分/分级/形状/多区域/悬停提示、每表视图记忆、标签条、首页、侧栏排序与预览、隐藏行列复制/HTML/矢量条件图标、快捷键与字体下拉、更新与系统字体/Tooltip）已处理，逐文件状态见上方表格与文末“补齐结果（2026-12-22 第二轮）”；此后各轮又补齐了多窗口/共享 Store、形状填充与旋转、外链图片与 EMF/WMF、图片随形状旋转、Excel 自动行高，以及 2026-12-23 的名称框/搜索历史/欢迎页/文件树异步/网格细节/RTL/外链缺失占位。

仍存缺口：
1. **自动更新安装**：只有检查、偏好持久化、发布记录展示；无下载缓存校验、替换 exe 与重启安装，“自动下载更新”仅保存偏好。
2. **多窗口真机观感**：多窗口与跨窗口拖拽已改为进程内实现并通过无头测试，但真实 Windows 上的透明幽灵窗外观、原生 SetCapture 拖出窗口与透明置顶窗行为未目视确认。
3. **形状细节**：组合与 SVG 图片渲染效果未目视确认；形状/单元格 RTL 基方向用零宽 U+200F 前缀实现，混排（阿拉伯/希伯来 + 数字/拉丁）观感未目视确认。
4. **其它细节**：仅开发构建的调试面板（`GridDebugFacts`、`ShapeDebug`、`useGridDebugReadout`、`paintTimings`、`debugPanels`）未做；收藏文件夹 `pinnedDirs` 未移植（SheetLens 端也无界面消费）；搜索面板无异步 loading/错误态（本地同步搜索）；批注悬停的显示/隐藏延迟为 550ms 立即隐藏（SheetLens 300ms 双向）；视觉样式未像素目视。

## 已确认一致的核心部分

- 工作簿解析、公式求值、条件格式解析/应用、富文本、批注、数字/日期格式、打印分页计算：`peekpad-excel` 与 SheetLens 后端同源，172 个后端测试通过。
- 网格绘制主体与几何：合并单元格、冻结窗格、拆分窗格基本操作、分页预览/水印/分页线、18 类主题色/填充/图案/边框、字体/富文本/换行、条件格式色阶/数据条、列表验证、筛选、隐藏行列、焦点十字、爬动复制选框。
- 交互与菜单：键盘导航（主路径）、鼠标框选、右键菜单体系与加速键、迷你工具栏、颜色调色板、工作表标签菜单/列表/取消隐藏/颜色/固定/隐藏/拖动排序、文件标签菜单/拖动排序/中键关闭、文件树与首页行右键菜单、应用菜单、快捷键帮助、设置（三栏/语言切换）、多语言三语言、查找与定位、会话持久化（最近/收藏/固定表/根目录/别名/偏好/语言）。

---

## 补齐结果（2026-12-22 第二轮）

上方逐文件表是补齐前的审计记录；第二轮已把表中的主要缺口补齐，第三轮补齐 CellEditor 编辑态与 i18n 英文 key 迁移；改动后全工作区测试通过（peekpad lib 20、grid_logic 7、headless_ui 60、peekpad-excel 173 + 7 ignored、core 8、text 6、markdown 12、pdf 2）。

### 已补齐
- **只读文字层 / 颜色 / 撤销**：CellEditor（双击/F2 打开，合并格吸附，Esc/点外关闭，打开时全选文字并暂存选区、鼠标拖选/双击选词/三击全选与蓝底高亮；第三轮补齐与画布一致的溢出框、单元格字体/颜色/填充/标记/分页灰底、对齐与垂直块位置、换行、内缩绿框）；按字符字体颜色 `TextColorRun`；会话撤销/重做栈（Ctrl+Z/Y、Ribbon 按钮、关闭标签清理历史），覆盖格式、填充标记、字符色、标签色、隐藏表/行列、行列尺寸、形状偏移与分级切换。第三轮另新增 `cell_editor_spills_box_and_matches_cell_style`、`cell_editor_mouse_selects_text_like_excel` 与 `spill_box_matches_value_box_rules`。
- **网格交互**：行高列宽拖拽（表头边界命中并修复坐标偏移 bug）+ 双击自适应；拆分线拖动吸附、拆分窗格独立滚动条与标签行拆分滚动条；分级显示（Ribbon 组合/取消组合、outline 沟槽、括号、+/-、角落层级按钮、行/列折叠、撤销）；形状图层（54 种图案掩码、preset/custom 几何、填充/渐变/描边/虚线/箭头/文本/内嵌图片 `read_media`/拖动偏移）；多区域选区（Ctrl 点击/拖拽/行列头、格式作用于所有区域）；悬停批注延迟提示、截断文本提示与引线。
- **每工作表状态**：滚动、选区、缩放、网格线/标题、冻结、拆分、视图模式、行列尺寸、隐藏行列、形状偏移均按表记忆并进入快照；每表视图状态随切表保存恢复。
- **标签条**：工作表标签横向滚动、左右箭头、溢出省略 reveal、活动表自动滚入、双击只读名称框、拆分横条；文件标签滚轮横滚、双击空白、打开文件列表下拉、关闭/首页、活动标签滚入、窗口内拖拽 ghost。
- **欢迎页 / 文件树**：四列排序与持久化、列宽拖拽持久化、多选/Ctrl/Shift/Ctrl+A/Enter、框选、Ctrl+滚轮 9 档视图、视图下拉 5 项、面包屑后退/前进/向上与文件夹持久化；文件树显示工作簿、当前文件绿点、定位并滚入视图、全部展开/折叠/自动定位；目录只列文件夹+工作簿，首页递归搜索，树搜索只命中工作簿；读取失败显示“无法读取”行；首页行 ⋯ 打开操作菜单。
- **侧栏 / 复制 / 字体 / 多语言**：固定工作表拖动排序、批注悬停预览；Ctrl+C 跳过隐藏行列并写 Excel HTML 富格式剪贴板（Win32 CF_HTML）；条件格式图标集改为 SheetLens 同款 14px 矢量图标（箭头/红绿灯/旗帜/符号/分级/四分区/红黑）；系统语言自动检测（存储优先）；系统字体枚举 + 功能区字体下拉与字号输入框；功能区窄窗收紧间距与逐组隐藏小按钮文字；统一应用内 Tooltip；复制/打开失败 Toast。
- **更新**：更新偏好（自动检查/1·4·12·24 小时间隔/自动下载）持久化与设置页开关；通过系统 curl 读取 GitHub Releases，解析并展示发布记录与 ReleaseNotes 样式；检查更新、最新版本状态与版本比较；启动与间隔自动检查调度。
- **测试**：新增 9 个无头测试覆盖撤销/重做、CellEditor、行列拖拽、拆分、分级、形状与媒体、多区域与隐藏行列复制/HTML、筛选值搜索、首页排序/视图/多选/框选/历史/搜索、文件树定位与更新偏好；新增 drawing 形状夹具与 update 解析单测；清理编译 warning 与字体枚举 `Box::leak`。

### 仍为部分实现 / 未做（如实说明）
- **自动更新安装**：未实现下载缓存校验、替换 exe 与重启安装；“下载更新”按钮打开 GitHub Releases 页面；`自动下载更新` 只保存偏好，不实际后台下载。网络检查只做了 JSON 解析单测，未对线上仓库端到端验证。
- **多窗口与跨窗口拖拽**：第二轮时新窗口仍启动新进程、无独立 OS 幽灵窗；已在后续“补齐结果（多窗口与跨窗口拖拽）”中改为进程内多窗口 + 跨窗口移交 + 独立幽灵窗。
- **形状细节**：第二轮时图案填充/径向渐变/旋转文字/箭头为近似，已在后续“补齐结果（形状填充与旋转文本）”“补齐结果（图片随形状旋转）”中补齐；组合与 SVG 图片渲染效果未目视确认。
- **欢迎页文件树 loading**：目录读取是同步的，没有异步“正在读取…”过渡，只实现了读取失败行。
- **视觉确认**：Windows GPUI 无无头截图，新增界面仍只做状态/交互自动化测试，未做像素级目视对比。

---

## 补齐结果（多窗口与跨窗口拖拽）

本轮把第二轮遗留的“多窗口与跨窗口拖拽”补齐，并按 SheetLens 做法补上共享工作簿 Store 与抓取光标/幽灵窗视觉；改动后全工作区测试通过（peekpad lib 24、grid_logic 7、headless_ui 71、peekpad-excel 173 + 7 ignored、core 8、text 6、markdown 12、pdf 2），`cargo build -p peekpad --release` 成功。

### 实现内容
- **同进程多窗口**：新增 `app.rs::open_peekpad_window`（启动首窗、菜单“新窗口”、拖拽移交/撕出共用），用 `cx.open_window` 在进程内开窗并返回创建任务；`run` 改为调用它。所有窗口同进程、各自持有 `Peekpad` 与打开的文档（ExcelState 等视图状态仍按窗口分开，同 SheetLens 前端标签态）；最后一个窗口关闭自动退出。`ui/shell.rs::open_in_new_window`（启动新进程）删除。
- **共享工作簿 Store**（对应 SheetLens `state.rs` 的 `Store`/`Held`/`close_workbook`/`release_window`）：新增 `store.rs::SharedStore`（GPUI Global）按路径保存已解析工作簿的共享句柄与所有者窗口集合。`peekpad_core::Document::Excel` 改为持有 `SharedBook = Rc<RefCell<Book>>`：多窗口打开同一工作簿共用同一份解析结果（不重复解析），最后一个所有者放手时释放；打开路径登记窗口所有权，关标签 `close_tab`/`close_tabs_by_paths` 释放本窗口所有权，窗口关闭由 `on_window_closed` 观察者 `release_window` 释放全部所有权；重读标签用新解析结果替换 Store 里的工作簿并保留所有者。跨窗口移交标签时目标窗口从 Store 拿到同一份已解析工作簿（无需重新解析），源标签关闭后所有权只剩目标窗口。
- **跨窗口拖拽**：文件标签拖动期间在根视图加一块画布，在绘制阶段用 `window.on_mouse_event` 直接注册原始鼠标移动/松手监听（不走按悬停命中的 div 监听），指针移出本窗口、坐标越界时也能持续收到事件（Windows 平台在按下/抬起时做 `SetCapture`/`ReleaseCapture`）。松手在标签条之外时：
  - 指针下是本应用的其他 peekpad 窗口 → 目标窗口 `open_path` 打开（命中 Store 共享句柄）并激活，源窗口关闭标签（同 SheetLens `move_tab_to_window`）；指针下最上面是本窗口自身（拖在窗口内非标签条处松手）不算其他窗口，不穿透到后面的窗口。
  - 没有窗口接收 → 在落点附近开新窗口（`app.rs::window_bounds_near`，左上角略偏指针左上并夹在显示器可用区内，同 SheetLens `drop_point`），新窗口真正建好后源标签才移走；建窗失败保留标签并提示（同 SheetLens）。
  - 真实窗口用 `native.rs` 的 `GetCursorPos` + `WindowFromPoint` + `GetAncestor(GA_ROOT)` 沿 z 序（`GW_HWNDNEXT`）找第一个属于本应用的窗口，物理像素跨显示器 DPI 也一致；无头测试窗口没有原生句柄，落点按各窗口的屏幕逻辑范围判断。
- **独立 OS 幽灵窗**：新增 `ui/ghost.rs::DragGhost`，视觉逐项对齐 SheetLens `ghost.html`/`ghost.ts`：透明背景、无边框、置顶 `WindowKind::PopUp`、不抢焦点不激活的 260×40 小窗，内部 236×27 chip（白底 #fff、1px #d4d4d8 边框、6px 圆角、`0 4px 14px rgb(0 0 0/18%)` 阴影、12px #18181b 文字、文件名 + 12px 半透明 × 图标；活动标签文字加粗、仅底部 2px 绿色条，其余边保持灰色）。**Windows 真机诊断修正**：GPUI 用 `dwStyle=0` 创建 PopUp 时系统按 `WS_OVERLAPPED` 补上标题栏/边框，外框变成 276×79（多出标题栏高度的非客户区），内容被挤到偏右下，按外框 `SetWindowPos` 定位导致幽灵窗偏离指针约 (8,31)px——`native::make_borderless_popup` 去掉标题栏/边框样式、补 `WS_POPUP` 并把外框缩回 260×40，创建时立即以光标居中；chip 改为“圆角裁切容器 + 1px 灰边框层 + 活动时底部 2px 绿条（圆角）”还原逐边颜色。窗口生命周期同 SheetLens：建一次后复用，松手用 Win32 `ShowWindow(SW_HIDE)` 隐藏，下次拖拽更新内容、`SetWindowPos` 挪到全局光标中心并无激活显示（`SW_SHOWNOACTIVATE`），任一窗口关闭时销毁（`DragGhostWindow` 全局记录 + `on_window_closed` 观察者）；拖拽拖出阈值时异步创建，建好时若拖拽已结束按代次立即关掉。松手先隐藏幽灵窗再判断落点。窗口内幽灵标签 overlay 移除。
- **拖拽光标**：改用 Chromium 自带的 `hand_grab.cur` / `hand_grabbing.cur`（`crates/peekpad/assets/cursors/`，取自 Chromium `ui/resources/cursors/`，BSD-3-Clause，随附 README 注明来源；32×32 32 位位图、热点 13,13）——与 SheetLens 在 WebView2 里 CSS `grab`（张开的手）/ `grabbing`（握拳）显示的是同一组图。`native.rs` 用 `LoadCursorFromFileW` 加载（嵌入字节写临时文件后即删，按形状缓存）并在原始鼠标移动监听里每次 `SetCursor` 设回（GPUI Windows 把 OpenHand/ClosedHand 都映射成箭头；无头测试不碰系统光标）；单测用 `GetIconInfo` 核对两张图的热点与 32 位位图。被拖动的标签保持 `opacity-70`。
- **新窗口菜单**：文件标签右键“新窗口”与文件树/首页右键“在新窗口打开”改为进程内 `open_in_new_window`（落在指针附近；文件标签菜单把标签移走，树/首页菜单保留原标签不动）。
- **多窗口会话共享**：同进程窗口共用 `%APPDATA%\peekpad\session.txt`。`save_session` 改为三路合并（加载/上次保存的基线、本窗口当前状态、磁盘现有内容）：`recent`/`pinned`/`root`/`tree_open` 按条目增删合并（本窗口新增置前、删除生效、其他窗口新增保留）；`tree_name`/`sheet_pin` 按路径逐项合并；标量偏好本窗口改过以本窗口为准、没改过沿用磁盘上其他窗口的值；合并后把共享列表同步回本窗口，防止后续保存误删其他窗口的改动。新窗口创建时从磁盘读取最新会话。无头测试环境不启动网络更新调度。
- **依赖**：`windows = "0.62"`（与 `gpui_platform_windows` 同版本，仅启用 `Win32_Foundation`、`Win32_UI_WindowsAndMessaging`）与 `raw-window-handle = "0.6"`（取原生 HWND）。

### 测试
- 新增无头测试：`cross_window_drag_moves_file_tab_into_existing_window`（拖拽途中幽灵窗打开且多一个顶层窗口、松手移交给另一 peekpad 窗口并激活、源标签移走、幽灵窗销毁）、`file_tab_dragged_outside_windows_opens_new_window_near_drop_point`（拖出所有窗口外进程内开新窗且落在夹取后的落点位置）、`open_in_new_window_action_opens_in_process_window_and_moves_tab`、`multi_window_session_changes_merge_without_clobbering`（两个实例共用会话文件，最近文件互不覆盖）、`shared_workbook_store_shares_parsed_book_across_windows`（两窗口打开同一工作簿 `Rc::ptr_eq` 共用同一份解析结果、Store 记录两个所有者、逐个关标签到最后一个时释放）、`cross_window_drag_reuses_shared_workbook_from_store`（移交后目标窗口拿到的是同一份解析结果，所有权从源窗口转到目标窗口）、`closing_window_releases_shared_workbook_ownership`（关窗不经逐个关标签也释放所有权）；新增 3 个会话三路合并单测（列表增删、标量、按路径分组的映射项）与 1 个抓手光标位图形状单测。

### 未验证 / 限制（如实说明）
- 无头测试窗口没有原生句柄，`native.rs` 里的 `GetCursorPos`/`WindowFromPoint`/`SetWindowPos`/`ShowWindow`/`SetCursor`/`CreateIconIndirect` 与 Windows 真实 `SetCapture` 拖出窗口路径未在测试中执行。幽灵窗的真机几何/透明/内容已用临时探针（真实 GPUI 平台开窗 + 屏幕位图差分，验证后删除）核对：外框 260×40（`WS_POPUP`、`WS_EX_TOPMOST|TOOLWINDOW|NOREDIRECTIONBITMAP`）、居中于光标、窗口边角透明保持桌面、chip 顶/侧边 #d4d4d8 且底部 2px #107c41 圆角、隐藏后画面还原、复用改内容再显示位置与文字更新；光标用 `GetIconInfo` 读回热点 (13,13)/(15,15) 与 32 位带 alpha 位图朝向核对。真实鼠标拖拽时的手型切换、跨窗口 `SetCapture` 与幽灵窗是否影响捕获仍需真机操作确认。
- 共享 Store 打开已在 Store 里的工作簿时直接复用（不重新读盘，与 peekpad 单窗口内同路径去重激活一致）；显式“重读标签”用新解析结果替换 Store，其他窗口已持有的同一工作簿句柄不会跟着换新。目标窗口已打开同一路径时沿用 `open_path` 的去重激活语义，源标签随之关闭。会话偏好仍是每窗口一份内存值，跨窗口实时刷新只覆盖列表型字段（最近/收藏/根目录/展开/别名/固定表）。

---

## 补齐结果（形状填充与旋转文本）

本轮把第二轮遗留的形状近似与旋转/竖排单元格文本按 SheetLens 做法补齐；改动后全工作区测试通过（`cargo test --workspace`：peekpad lib 34、grid_logic 7、headless_ui 72，peekpad-excel 173 + 7 ignored、core 8、text 6、markdown 12、pdf 2），`cargo check --workspace --all-targets` 无警告。

### 实现内容
- **SVG 光栅化缓存**（新增 `views/excel/svg_raster.rs`）：GPUI 画布没有路径裁剪、径向渐变和旋转文字的绘制原语，因此把动态生成的 SVG 交给 GPUI 自带的 SVG 渲染器（`cx.svg_renderer()` → `parse_svg` / `render_parsed`）按 2 倍超采样光栅化成 `RenderImage`，再以 `window.paint_image` 贴回画布；线程本地 LRU 按 SVG 内容 + 像素尺寸缓存，容量 32MB，限制单图最大边长/面积。没有引入新依赖。
- **形状填充**（`shapes.rs::{fill_svg,gradient_defs,pattern_defs,placement_transform,placed_aabb}`）：
  - 渐变（含径向）改为 SVG `<linearGradient>`（全部停靠点、按角度 `linearAttrs`）或 `<radialGradient>`（`circle` 用 `userSpaceOnUse` + 半对角线半径，`rect`/`shape` 用包围盒内切椭圆，`fillToRect` 焦点换算与 SheetLens 一致）；多层停靠点与透明度保留。
  - 图案填充逐像素生成 8×8 `<pattern>`（54 种掩码、底色/图案色、默认 #FFFFFF/#000000），锚在形状几何框左上角；peekpad 坐标为缩放后的屏幕像素，因此图块恒为 8 个逻辑像素，无需 SheetLens 的 `scale(1/zoom)` 反缩放。图案随形状翻转/旋转。
  - 填充顺序与几何框/锚点框的翻转、四分之一转平移和绕中心旋转与 SheetLens `placement` 一致；纯色填充仍直接画 GPUI 路径，渐变/图案经 SVG 贴图后由 GPUI 画描边。
- **形状箭头**（`shapes.rs::{paint_arrow,path_ends}`）：按 ShapeArrows 补齐 sm/med/lg × 线宽并带 5/2.5 下限的尺寸、oval（圆点落在端点中心）、diamond、stealth、arrow（开放 V 形描边）、默认 triangle；修正 `headEnd` 画在起点、`tailEnd` 画在终点及曲线用端点控制点定切向。
- **形状文本**（`shapes.rs::{paint_shape_text,layout_shape_lines,shape_text_svg}`）：椭圆形状按 `ELLIPSE_TEXT_INSET` 内缩；段落对齐（`aligns`/`align`）、按 run 的粗体/斜体/字体族与 ea/cs 回退、显式换行与按形状宽度自动换行（CJK/词边界/长词拆分）、空行保留、`valign`、内边距；随形状旋转/翻转时把文本块经 SVG `<text>`/`<tspan>` 光栅化贴图（未旋转时仍用 GPUI 文字排版绘制），非四分之一角也能正确排布。
- **旋转与竖排单元格文本**（`text.rs::{paint_turned_text,turned_text_svg,turned_line_placement,stacked_origin}`）：移植 SheetLens `paintTurnedText`：`textRotation` ±90 的基线贴边/居中定位、任意角度（如 ±45）按行块中心放在格中心、255 竖排逐字符按字体内度量纵向堆叠（默认水平居中），支持 `wrap` 按格高折行、垂直对齐、多行间距、按整格矩形裁剪；竖排直接用 GPUI 逐字符绘制，旋转文字经 SVG 光栅化贴图（字体族回退、粗体 600、斜体、颜色与透明度）。`readingOrder`/`rtl` 的段落基方向仍未应用（GPUI 单行排版与 usvg 都不接受基方向设置）。

### 测试
- 新增 lib 单测 10 个：`placement_and_aabb_match_rotation_rules`、`pattern_fill_rasterizes_eight_pixel_tiles`（校验 8px 瓦片与 `#.#` 像素色）、`linear_and_radial_gradients_render_all_stops`、`rotated_pattern_fill_follows_placement`、`rotated_shape_text_svg_rasterizes_runs`、`turned_text_placement_matches_sheetlens_rules`、`stacked_origin_centres_and_aligns_each_character`、`rotated_cell_text_svg_rasterizes_with_system_fonts`、`svg_num_trims_and_sanitises`、`colours_and_font_lists_are_css_ready`；其中 SVG 均用 `gpui::SvgRenderer` 真实光栅化后检查像素/墨迹范围。
- 新增无头 UI 夹具与测试：`sample_turned_shapes_xlsx`（±90/45/255 单元格样式、pct50 图案矩形、circle 径向渐变椭圆、-90° 旋转文本矩形、带 oval/stealth 箭头的连接线）与 `turned_cell_text_and_rich_shape_fills_paint`，在 100% 与 150% 缩放下各绘制一遍，校验解析字段与绘制路径执行。

### 未验证 / 限制（如实说明）
- Windows GPUI 仍无无头截图，SVG 贴图的最终屏幕观感（字体光栅化与 GPUI DirectWrite 文字在旋转/缩放时的细微差异、渐变/图案在高 DPI 下的清晰度）只做了光栅化像素测试与无头绘制路径测试，未做像素级目视对比。
- 单元格/形状的 `readingOrder`/`rtl` 段落基方向尚未实现；`Fill` 停靠点颜色只接受解析后的 `#RRGGBB`。

---

## 补齐结果（外链图片与 EMF/WMF）

本轮在 SheetLens 之外的图片能力上补齐外链图片与 EMF/WMF 图元文件渲染；`cargo test --workspace` 全部通过（peekpad lib 38、grid_logic 7、headless_ui 74、peekpad-excel 178 + 7 ignored、core 8、text 6、markdown 12、pdf 2），`cargo check --workspace --all-targets` 无警告。

### 实现内容
- **外链解析**：`drawing/parse.rs` 读取 `<a:blip r:link>` 到 `Shape.link`；`layout/drawing_link.rs` 新增 `RelTarget`/`part_rels_all`（`TargetMode="External"` 保留原始 Target，内部关系仍按部件目录解析），`r:embed` 与 `r:link` 同时存在时渲染优先用已加载的内嵌图，内链 `r:link` 也归并为内嵌部件。
- **本地外链读取**（`peekpad-excel/src/media.rs`）：`resolve_external_link` 识别 http(s) URL、`file:` URL（`file:///C:/...`、`localhost`、UNC `file://server/share/...`、反斜杠、`%XX` 百分号解码）与绝对/相对路径；相对路径按工作簿所在目录解析，找不到时再尝试 `xl/drawings` 基目录。`read_linked_media` 读取本地外链字节并用 `image_mime` 嗅探格式，跳过缺失、空文件、超过 64MB 或非图片文件；`ExcelState::ensure_shape_media` 按链接只尝试一次。
- **远程外链抓取**（新增 `src/remote_media.rs`）：仅接受 `http://`/`https://`，在后台线程用系统 curl（`-fsSL --max-time 15 --max-filesize 52428800`，无控制台窗口）抓取到内存并嗅探格式；`app.rs::render` 取走新请求后经 `cx.spawn` + `background_spawn` 抓取，完成后写回对应文档的 `shape_media` 并 `cx.notify()` 重绘。失败静默跳过、不重试；不落盘缓存。
- **EMF/WMF 识别与光栅化**：`image_mime` 识别 EMF（`EMR_HEADER` + 偏移 40 的 `" EMF"` 签名）与 WMF（placeable 的 `0x9AC6CDD7` 头或标准 `METAHEADER` 魔数）；新增 `views/excel/emf_raster.rs`（`#[cfg(windows)]`，非 Windows 为空操作）用 GDI `SetEnhMetaFileBits` / `SetMetaFileBitsEx`（placeable WMF 先剥 22 字节 Aldus 头）建立图元文件句柄，再经 GDI+ `GdipCreateMetafileFromEmf` / `GdipCreateMetafileFromWmf` 画入 32bpp ARGB 位图（透明底、抗锯齿、支持 EMF+ 记录），按字节内容 + 像素尺寸 + 2 倍超采样（大图限 4096 边长/400 万像素）在 32MB 线程本地 LRU 中缓存 `RenderImage`；`shapes.rs` 的图片分支按 裁剪后的 `image_bounds` 光栅化并通过 `window.paint_image` 贴图，外链与内嵌图片共用同一路径。`Cargo.toml` 为已有 `windows` 依赖启用 `Win32_Graphics_GdiPlus` feature（未引入新 crate）。

### 测试
- `peekpad-excel`：`sniffs_metafile_headers`、`resolves_external_link_targets`、`reads_local_linked_images_and_skips_remote_or_missing`、`reads_embedded_and_linked_picture_relationships`、`keeps_external_image_targets_raw_and_resolves_internal_parts`。
- `peekpad`：`rasterizes_emf_and_wmf_to_bgra_pixels`、`strips_the_placeable_wmf_header`、`metafile_image_caches_and_rejects_bad_bytes`（用 GDI 现场录制合成 EMF/WMF，校验 GDI+ 光栅化的 BGRA 像素与缓存）、`only_http_urls_are_fetched`、`fetches_a_remote_picture_from_a_local_http_server`（本地回环 HTTP 服务验证 curl 抓取）；无头 UI 夹具 `sample_linked_metafile_xlsx` 与 `sample_remote_link_xlsx` 对应 `linked_and_metafile_pictures_load_and_paint`（内嵌 PNG/EMF/WMF + 相对路径外链 PNG，含 150% 缩放重绘）与 `remote_linked_picture_fetches_and_paints`（渲染中触发后台抓取、完成后写入 `shape_media` 并重绘）。

### 未验证 / 限制（如实说明）
- 未拿到真实 Excel 导出的 EMF+ 双模/仅 EMF+ 文件与 placeable WMF 做像素对照；合成 EMF/WMF 与真实设备的 DPI/映射模式差异（如 `MM_ANISOTROPIC`、非零原点、裁剪区域）未逐一覆盖，EMF+ 仅依赖 GDI+ 播放能力。复杂 EMF（渐变/透明度/文字字体回退）的实际观感未目视。
- 外链相对路径按“工作簿目录优先、`xl/drawings` 兜底”启发式解析，未覆盖 Excel 所有相对目标写法；远程 URL 抓取每个文档会话只尝试一次、失败无提示/占位且不跟随重定向限制之外的特殊协议（仅 http/https）；抓取依赖系统 `curl`，离线或证书错误时图片不显示。安全上打开工作簿会读取其引用的本地路径并访问 http(s) URL，与 Excel 外链行为一致但无沙箱隔离。


---

## 补齐结果（图片随形状旋转）

本轮补齐图片（内嵌 PNG/JPEG/GIF/BMP/WebP/TIFF/SVG、EMF/WMF 与外链图片）随形状 `rot`/`flipH`/`flipV` 旋转与翻转；`cargo test --workspace` 全部通过（peekpad lib 41、grid_logic 7、headless_ui 74、peekpad-excel 178 + 7 ignored、core 8、text 6、markdown 12、pdf 2），`cargo check --workspace --all-targets` 无警告。

### 实现内容
- **图片 SVG 合成**（`shapes.rs::{picture_svg,picture_cache_salt}`）：旋转/翻转的图片按 SheetLens ShapeLayer 的图片分支生成 SVG：`placement`（翻转 → 四分之一转平移 → 绕中心旋转）包住 `crop` 裁切区域（`clipPath` 裁到几何框 `gw×gh`）与 `<image preserveAspectRatio="none">`，坐标/裁剪偏移与未旋转路径一致；按 `placed_aabb` 取旋转后包围盒贴图，裁切越界部分由 SVG viewport/裁剪处理。
- **任意图片转 PNG data URI**（新增 `views/excel/picture_raster.rs`）：用 `MediaImage.id`（加载时分配的进程内唯一 id，克隆保持不变）+ 目标尺寸做缓存键（32MB 线程本地 LRU），避免每帧哈希大图或重复解码：标准位图经 `image` 解码并应用 EXIF 方向后编码 PNG；SVG 经 GPUI `SvgRenderer` 光栅化后转 RGBA 编码 PNG；EMF/WMF 按目标像素尺寸经 GDI+ 光栅化（`emf_raster::raster_size`/`render_rgba`）后编码 PNG；`MediaImage` 新增 `id` 字段与 `MediaImage::new`。
- **缓存与贴图**：`svg_raster::paint_svg_image_keyed` 允许调用方传入 salt 作为缓存键（由图片 id、旋转/翻转/裁剪、几何框与锚点尺寸、EMF 目标像素尺寸哈希得到），避免对含大段 base64 的 SVG 反复全量哈希；未旋转/未翻转图片仍走原有 GPUI 图片/元文件直绘路径，不影响常规性能。

### 测试
- 单测 `rotated_and_cropped_picture_svg_matches_placement`：用 2×2 四色图与 4×4 蓝边红心图验证 90° 旋转后颜色方位、水平翻转、裁剪 `clipPath` 生效（SVG 光栅化后逐像素检查）。
- 无头测试夹具更新：`sample_shapes_xlsx` 的内嵌图片加 `rot="2700000"`（标准位图旋转路径）；`sample_linked_metafile_xlsx` 的 EMF 图片加 `rot="5400000"`、外链 PNG 加 `rot="-5400000"`，由 `shapes_and_embedded_media_are_loaded_and_painted` 与 `linked_and_metafile_pictures_load_and_paint` 绘制执行并断言旋转角。
- `sample/feature-tour.xlsx` Media 表新增 “Rotated EMF (-90°)”“Rotated linked PNG (45°)” 两张旋转图片（仍通过隐藏 Excel COM 打开校验）。

### 未验证 / 限制（如实说明）
- Windows GPUI 无无头截图，旋转图片的最终屏幕观感（旋转后抗锯齿、透明边、缩放清晰度）只做了 SVG 光栅化像素测试与无头绘制路径测试，未做像素级目视对比；`sample/feature-tour.xlsx` 可用于目视核对。
- 旋转 GIF 仅取首帧；旋转图片的转换缓存与 `svg_raster` 缓存各自 32MB 上限，超大图片按上限降采样；EXIF 方向在旋转路径已应用（与未旋转 GPUI 路径一致），但未覆盖所有格式的多帧/色彩配置。


---

## 补齐结果（Excel 自动行高对齐）

本轮把行高语义严格对齐 Excel（而不是沿用 SheetLens 直接读取声明值）；`cargo test --workspace` 全部通过（peekpad lib 43、grid_logic 7、headless_ui 75、peekpad-excel 178 + 7 ignored、core 8、text 6、markdown 12、pdf 2），`cargo check --workspace --all-targets` 无警告。

### 实现内容
- **customHeight 语义**（`peekpad-excel/src/layout/{model,sheet}.rs`）：`SheetLayout` 新增 `default_row_height_custom`（来自 `<sheetFormatPr customHeight>`）、`custom_row_heights`（来自 `<row customHeight>`）与 `font_bold`；解析时记录哪些默认/行高是手动固定的。`Book::occupied_rows` 提供有值单元格所在行，供自动行高区分“有内容的行”和“没人动过的行”。
- **Excel 自动行高**（新增 `views/excel/sheet_rows.rs`，在 `ExcelState::ensure_metrics` 中调用）：
  - 默认行高：`sheetFormatPr customHeight="1"` 时用声明值；否则用 Normal 字体的行高（GDI `GetTextMetricsW` + Excel 的 2px/3px/4px 留白规律，实测匹配 Calibri 8–48pt 全部默认行高）。
  - 行高：`row customHeight="1"` 时用声明 `ht`；否则 Excel 会忽略缓存 `ht` 重新自动适配——有值/有格式的行以 Normal 字体行高为底，取各行单元格样式的字体行高与换行行数的最大值（自动换行用 GDI 测宽：列宽像素减 5px 内边距，按空格/连字符/CJK 断行，长词拆字；合并区域忽略换行；未换行时忽略换行符；上限 Excel 最大行高 409.5pt = 546px）；没有任何单元格/行格式的行保留工作表默认行高（即使 `customHeight="1"` 的默认值高于 Normal 字体行高，有内容的行仍按内容字体适配，实测与 Excel 一致）。
  - 真实 Excel 文件容错：非 custom 的声明/缓存值与本机字体度量相差 ≤2px 时保留声明值（真实 Excel 保存的缓存就是 Excel 的计算结果，可避免不同机器字体度量 1px 的舍入差异，例如 MS PGothic 11pt）；差距很大（手写或损坏的声明，如样例里 `defaultRowHeight="28"` 配 Calibri 11）才按字体重算。
- **自动换行文字裁剪**（`views/excel/text.rs`）：自动换行分支逐行绘制前用 `ContentMask` 把整段文字裁到单元格矩形（合并格为整个合并区域 `x..x+w`、`y..y+h`）内。之前换行文字不裁剪，行高小于文字总高时（如合并格 A7:C7 不自动撑高、20pt 换行文本撑到 546px 上限后仍有剩余行）会溢出覆盖下面的行；现在与 Excel 一致，只显示行高内放得下的行。
- **测试夹具**：`common::sample_row_heights_xlsx()`（Auto 表：无 customHeight 的默认/行高、20pt 字体、自动换行、合并换行、换行符、空的有格式单元格、546px 上限；Custom 表：customHeight 默认行高与行高）和 [sample/row-heights.xlsx](sample/row-heights.xlsx)；无头测试 `excel_auto_row_heights_and_custom_height` 逐行断言像素高度，夹具已用隐藏 Excel COM 实测核对（Auto 20/35/200/53.33/20/35/20/20/40/546px，Custom 行 20/16px、未触碰行 37.33px；Peekpad 自定义行按既有 `points_to_px` 取整为 53px/37px）。
- 单测 `calibri_line_heights_match_excel_defaults`（Calibri 8–48pt 对应 Excel 默认行高）与 `wrapping_matches_excel_line_counts`（GDI 测宽下行数：短句 2 行、长句 10 行、显式换行与长词拆分）。

### 未验证 / 限制（如实说明）
- 字体行高由 Windows GDI 近似 Excel 的内部字体度量；本机实测 Calibri 全部尺寸、Meiryo UI/Yu Gothic UI/Arial/Consolas/YaHei 11pt 等一致，个别字体或大字号可能差 1px，此时真实 Excel 文件仍会优先使用文件里保存的缓存值。
- 自动换行的断行用 GDI 宽度和 Peekpad 的断词/拆字规则，极端排版可能与 Excel 差一行；富文本 run 中更大的字号只按整串样式字体计，未逐个 run 求最大行高；旋转/竖排文本的行高仍按字体度量处理。
- 鼠标拖动/会话内修改列宽后不会重新触发自动行高（与当前会话列宽覆盖一致）；`drawing` 中依赖原始行高换算的一格锚点/组合形状位置在损坏文件里可能与自动行高略有偏差。

---

## 补齐结果（2026-12-23 名称框、搜索历史、文件树异步、RTL 等）

本轮补齐缺口列表的 2~7 项（自动更新安装仍留给后续）；`cargo test --workspace` 全部通过（peekpad lib 46、grid_logic 8、headless_ui 85，peekpad-excel 178 + 7 ignored、core 8、text 6、markdown 12、pdf 2），`cargo check --workspace --all-targets` 无警告。

### 实现内容
- **公式栏名称框（FormulaBar）**：点击名称框换成输入框（占位显示当前选区引用并清空待输入），回车提交、Esc/失焦还原；`views/excel/geometry.rs::parse_target` 解析 `A1`、`A1:B2`、`3`、`3:5`、`D`、`B:D`、`Sheet!A1`、`'Sheet Name'!A1` 与逗号分隔多区域（行列上限 1048576×16384）；`app.rs::apply_go_target` 是名称框与 Go To 共用落地（校验可见工作表：不存在时 Go To 报 `goTo.noSheet`、名称框安静还原；切表；整行/整列/多区域选区，多区域进 `extra_selections`；同表越界夹取；滚动到可见）。渲染时选区引用变化即收起展开的值区（同 SheetLens `useEffect [reference]`）；名称框失焦自动退出输入。Go To 对话框因此也获得了 `Sheet!A1` 跨表与整行/整列/多区域支持。
- **搜索历史**：`Peekpad::find_history`（去重、最新在前、最多 8 条，进程内记忆，同 SheetLens `recentQueries`），跳到命中（Enter/箭头/点击结果）与关闭面板时记录；点搜索框右侧箭头展开历史下拉（空态 `search.historyEmpty`），点选一条填回搜索框并重新搜索；点击别处关闭下拉。
- **欢迎页**：折叠图标栏的文件夹树按钮悬停/点击在图标栏右侧弹出浮层文件树（288×448、只列文件夹、220ms 延迟关闭且回到按钮/浮层会取消、选中文件夹即收起）；侧栏页脚与图标栏底部在有比当前版本新的发布时显示下载图标 + 绿点，点击打开设置“发布记录”分区；搜索框下方显示 App 级 `error` 提示条（红底红字）。`pinnedDirs` 未移植：SheetLens 端 `readPinnedDirs`/`pinDir` 没有任何界面调用，只是 `recent.ts` 里的死代码（`unpinDir` 仅在忘记文件夹时调用）。
- **文件树异步与搜索**：新增 `TreeNode`（Loading/Error/Ready(Vec<TreeEntry>)）、`TreeEntry`、`TreeSearchHit`、`list_tree_directory`/`read_tree_node`；`tree_nodes` 缓存各文件夹读取状态；`tree_toggle`/`tree_locate_active` 展开时立刻标 Loading 并后台线程读（首帧就画“正在读取…”行），`tree_ensure_loaded` 让会话恢复后已展开却没读的文件夹在首次绘制时自动补读；顶栏/文件夹菜单的刷新重读已展开目录并保留旧列表直到新结果到达；`tree_expand_subtree` 同步遍历时顺手填充缓存。搜索输入去抖 200ms 后后台扫描（`tree_search_busy` → “正在搜索…”），结果按“根 → 文件夹 → 工作簿”归并成树（`prune_search_tree`），文件夹可折叠（`tree_search_folded`；新查询清空，同查询刷新保留），首页侧栏只列文件夹的树在搜索结果里隐藏文件行；预算/深度对齐 SheetLens（5000 目录、200 结果、深度 12）；搜索状态下刷新文件夹/根目录同时重扫查询。定位到只列文件夹的侧栏树时滚到其所在文件夹。
- **网格交互**：普通（非拆分）模式 Shift+滚轮把纵向滚动量当横向滚动；拖选到视口边缘外与拖拽列宽/行高到视口边缘外都会启动约 60fps 的自动滚动循环（越远越快，上限 40px/帧；拖选用窗口级鼠标监听在指针离开网格/窗口后继续跟踪，并把选区延伸到夹在网格边缘的格子；列宽/行高拖动只滚对应轴、把滚动量计入指针位移并在每次滚动后重算尺寸）。批注悬停“过桥”guard（`note_guard`：批注框 + 框与单元格之间的带状区域，穿过邻居格也保持批注框不切换/关闭）；CellEditor 只读文字层渲染富文本 run 颜色（带 `<rPr>` 未写颜色的 run 用自动墨色）与会话按字符字体颜色（`CellEditorSkin.color_highlights`，选区高亮优先）；`text.rs` 与 `shapes.rs` 应用 RTL 基方向：`readingOrder=2` 的单元格（单行/换行/缩小/旋转/竖排/富文本路径，按字符颜色区间随前缀平移）与 `rtl` 段落（GPUI 直绘与 SVG 光栅化两条路径，每行首个片段前加 U+200F）用零宽 RLM 前缀让 bidi 按从右到左排；标签行滚动条宽度拖拽（此前已实现）补了无头测试。
- **外链图片缺失占位**：外链形状没有加载到图片（本地缺失、远程抓取失败）时，在图片几何框内画虚线框 + 居中“链接图片不可用”文字（新 i18n 键 `image.linkedMissing`，三语言同键），随形状旋转/翻转/四分之一转变换；内嵌图片缺失仍与 SheetLens 一样不画。
- **测试**：lib 新增/更新 `search_tree_prunes_hits_into_folders`、`rtl_prefix_shifts_character_colour_ranges`、`rtl_paragraph_gets_leading_mark_and_missing_picture_placeholder_rasterizes` 与树行单测（Loading 行、错误行、全路径根）；grid_logic 新增 `goto_target_parses_cells_areas_rows_cols_and_sheets`；headless_ui 新增 10 个（`formula_name_box_jumps_and_collapses_expanded_value`、`find_history_dropdown_keeps_recent_queries`、`welcome_rail_tree_popover_update_entry_and_error_banner`、`tree_loads_asynchronously_and_search_groups_results`、`cell_editor_rich_and_character_colour_highlights`、`shift_wheel_scrolls_horizontally_and_drag_autoscroll_pulls_the_selection`、`note_hover_guard_keeps_note_while_crossing_towards_the_box`、`sheet_bar_grip_drag_resizes_the_scrollbar`、`missing_linked_picture_draws_placeholder_without_media`、`resize_drag_at_edge_autoscrolls_columns`），夹具新增 `sample_missing_link_xlsx`。

### 未验证 / 限制（如实说明）
- RTL 基方向用零宽 U+200F 前缀让 GPUI 的 DirectWrite 与 usvg 的 unicode-bidi 按 RTL 排；单测只验证前缀与颜色区间平移，混排（阿拉伯/希伯来文 + 数字/拉丁）的实际视觉顺序、居中/分散对齐与旋转 RTL 文本未目视确认；富文本 RTL 按“片段逆序 + 每段各自 RLM”近似。
- 文件树异步读取/搜索只在短目录的无头测试验证了状态机；超大目录、慢盘、网络盘的耗时与“正在读取…”停留观感未目视；悬浮浮层、更新徽标与错误提示条的观感未目视。
- 拖选/拖尺寸的边缘自动滚动以 16ms 定时器在 GPUI 后台执行器上跑，无头测试用推进时钟验证；真实指针移出窗口被系统捕获时的节奏未真机操作确认。
- 外链缺失占位对仍在抓取的远程 URL 会先显示占位，抓取成功后再换成图片。

---

## 补齐结果（2026-12-23 拆分窗格修正）

用户反馈“拆分功能不对”后逐项对照 SheetLens 的拆分实现修正；`cargo test --workspace` 全部通过（peekpad lib 48、grid_logic 8、headless_ui 100，peekpad-excel 178 + 7 ignored、core 8、text 6、markdown 12、pdf 2），`cargo check --workspace --all-targets` 无警告。

### 修正内容
- **窗格滚动后内容空白**：`prepare` 原来只按主滚动位置 `scroll_x/scroll_y` 抓取单元格快照（`cells` / `merges` / `notes` / `data_bars` / `icons` / `rich` / `formats` / `marks` / `text_colors`），拆分窗格滚动的滚动带（`h_left` / `h_right` / `v_top` / `v_bottom`）不改变主滚动位置，滚过的窗格会超出快照范围而显示空白。新增 `geometry.rs::split_pane_views`（与 `paint_split` 同样的四窗格切分），`prepare` 把抓取范围取所有窗格可见行列的并集（多抓 `OVERFLOW_COLUMNS` 的左侧列按最小窗格滚动量判断）。
- **拖动拆分线吸附偏移**：`update_split_drag` 把指针换算成文档坐标时漏了左上窗格的滚动量，左上窗格滚动后拖线会吸附到错误的列/行边界；补上 `+ split.h_left` / `+ split.v_top`（同 SheetLens `useSplitBars` 的 `x = (clientX - rect.left)/z + tl.left - headerW`）。
- **A1 处拆分不落边界**：原来在 A1 拆分把 `x_doc/y_doc` 设为视口一半（文档像素），拆分线可能切在列/行中间。改为同 SheetLens：取屏幕中点所在列/行（`index_at`），拆分线落在该格左上边界；若两侧都没有可劈出的列/行则不建立拆分。
- **键盘导航滚错窗格**：`SplitView` 增加 `focus_right`/`focus_bottom`（同 SheetLens `splitFocus`），左键点击网格（含表头）时按指针所在窗格更新；`ensure_selection_visible` 在拆分模式下滚动聚焦窗格对应的滚动带，不再按“单元格偏移是否超过 `v_bottom`/`h_right`”猜。
- **标签行拆分横向滚动条（按 Excel 截图对齐）**：两列带拆分时照 Excel 的固定布局绘制：左条的几何由 `split_tab_left_bar_span` 给出（左窗格 `0..split_x` 的右侧 1/3，至少 96px，右端紧贴拆分线），右条由 `split_tab_right_bar_span` 给出（拆分线 +3px 到 `cw - 16px`）；拆分线在标签行里以 3px 灰线贯穿。横条外观与未拆分的普通横向滚动条（`render_sheet_horizontal`）一致：不铺轨道底色，只在垂直方向居中画一条 6px 高圆角滑块（#c1c1c1，`paint_split_hbar`），两端 ◀▶ 三角与普通横条同款（`paint_h_triangle` 用 `muted_foreground`），之前滑块占满整行高度（约 23px）显胖的问题已修正；标签隐藏时的底部 16px 拆分横条行（`split_hbar_row`）复用同一套绘制。标签滚动区固定占宽到左条前：宽度 = 左条起点减去翻页箭头/省略号占位（54px，溢出时再加 46px）再减去 ⋮ 手柄 16px，标签少时手柄和横条也不会缩到左边；点击/拖动按同一组 span 换算（`split_tab_hbar_mouse_down`、`split_hbar_press`，拖动 `SplitScrollDrag` 记下按下时的轨道几何）。只按行拆分（单列带）时保留普通横向滚动条但驱动 `h_left` 带；工作表标签隐藏时仍用网格底部 16px 行的 `render_split_hbar_footer`（同 SheetLens `SPLIT_BAR_SPACE`）。
- **文件自带拆分未恢复**：`layout.split`（ECMA-376 §18.3.1.66 的 `state="split"`，twips 位置 + `topLeftCell`）之前只解析没应用；`ensure_metrics` 首次进入没有会话视图的工作表时按 SheetLens `fileSplitSeed` 恢复：twips/15 换算成列/行边界，各带从 0 开始、右下窗格从 `topLeftCell` 开始，焦点窗格按选区所在象限设置；用户关掉拆分后切表回来不会重新套用。

- **拆分滚动条没有三角步进按钮**：拆分模式下纵向滚动带（`paint_split_vertical`）与横向拆分条（`paint_split_hbar`）都是自绘的轨道+滑块，没有沿用普通滚动条的 ▲▼ / ◀▶ 三角；现在 `SplitVBar` / `SplitHBar` 增加 `arrow` 字段（带足够长时为 14px），`paint_split_vertical` 与拆分横条行（`split_hbar_row`：◀ + 轨道 + ▶）画出与普通滚动条同款三角（不可滚时淡化），点击三角按 `default_row_h.max(16)` / `default_col_px.max(32)` 步进 `v_top` / `v_bottom` / `h_left` / `h_right`，滑块轨道与拖动/点击换算统一扣掉两端三角（`try_start_split_scroll`、`split_hbar_mouse_down`、`update_split_scroll_drag`）。
- **单轴拆分的另一轴滚不动**：只有行拆分（无列拆分）时所有窗格共用 `h_left` 带、只有列拆分时共用 `v_top` 带（同 SheetLens `useGridWheel` 的 `hKey = hasX && right ? hRight : hLeft`、`vKey = hasY && bottom ? vBottom : vTop`）。原来 `on_grid_scroll` 把横向/纵向更新分别包在 `if layout.has_x` / `if layout.has_y` 里，导致行拆分时横向滚轮 / Shift+滚轮被整个忽略、列拆分时纵向滚轮被忽略；`ensure_selection_visible` 同样只在对应轴拆分时滚动，键盘向右/向下走也不会滚共用带。两处都改为：拆分的轴按聚焦/指针所在窗格选带，没拆分的轴一律滚共用带（`h_left` / `v_top`）。
- **拆分后滚到空白区尽头就滚不动**：空白行/列的追加（`model.rs::maintain_void`）原来只用主滚动位置 `scroll_y/scroll_x + view_h/view_w` 算最远可见边；拆分期间滚的是各窗格带，主滚动位置不动，于是下/右窗格滚过已有数据和 64 行/列空白余量后底部就没了新行/列、再滚被夹住（普通模式会持续追加）。改为拆分时取各带最远可见边：竖向 `max(v_top + 上窗格体高, v_bottom + 下窗格体高)`（无行拆分时 `v_top + 整格体高`），横向同理 `h_left/h_right`，再交给原来的 `top_up_void_count` 追加/回收。
- **单元格拆分时滚动条不对**：两处修正。(1) 远端滚动带的可见体尺寸算错：下带（bl/br）与右带（tr/br）没有表头区，`split_vbars` / `split_hbars` / `paint_split` 的竖向/横向拆分滚动条却仍减去表头高/宽，导致下带竖条与右带横条的滑块长度偏短、`max_scroll` 比滚轮/键盘实际可滚范围大（拖到底会多滚出几十像素）；改为下带 `view_doc = (ch - bottom_y)/z`、右带 `view_doc = (cw - right_x)/z`，左带/上带与单带仍扣表头，滚动条与窗格实际可见体一致。(2) 标签行缺失左带横向拆分条：已改为按 Excel 布局的固定 spans（见上一条）。
- **拆分时缺少滚动条宽度手柄（⋮）**：未拆分的横向滚动条左侧有竖排三点 ⋮（`sheet-bar-grip`，拖动调滚动条宽度），拆分后整个 trailing 换成拆分横条宿主，这个手柄漏了（只剩标签溢出按钮横向 ⋯，点它会按 SheetLens reveal 选中相邻工作表，容易误认成手柄）。现在拆分（两条列带）时也在标签行左条左侧画同一个 ⋮ 手柄（复用 `scrollbar::sheet_bar_grip`），标签区固定宽度止于手柄前；拖动调的是左窗格横条宽（`sheet_bar_width`，`split_tab_left_bar_span_with`），默认仍为左窗格右侧 1/3（至少 96px），限制在 96px 到 `split_x - 96px` 之间（左窗格标签至少留 96px 或 `start_panel_resize` 下限 120px 取大），点击/拖动不切换工作表；左条宽度变化后 `split_tab_hbar_mouse_down` 的命中区间同步跟着变。测试：`split_mode_shows_sheet_bar_grip_that_resizes_left_bar_without_switching_sheets`。功能区“拆分”按钮图标从 Lucide `Split`（分叉箭头，语义是分列）换成 `split-panes` → Lucide `Grid2x2`（田字四窗格，贴近 Excel 的拆分图标）；“分列”按钮仍用 `split`。“窗口”组里此前无图标的占位按钮（禁用态，同 SheetLens）补上图标：新建窗口 `plus`、全部重排 `layout-grid`、并排查看 `columns-3`。功能区大按钮标签 `button_label` 内层文字改为占满 44px 宽度并允许换行、裁剪到 36px 高（同 SheetLens `RibbonLarge` 的 `w-11` + `line-clamp-3` + `whitespace-normal`），“编辑数据透视表”等长标签折行显示，不再溢出盖住相邻按钮文字。
### 测试
- headless_ui 新增 6 个：`split_panes_snapshot_covers_scrolled_panes`（右下窗格滚轮滚动后快照覆盖滚动后的行列且首列文字正确）、`split_drag_snaps_with_top_left_pane_scrolled`（左上窗格滚动 40/30 后竖线与横线仍吸到指针下的列/行边界）、`split_at_a1_snaps_to_middle_column_and_row_boundaries`、`split_keyboard_reveal_scrolls_the_focused_pane_band`（点击左下/左上窗格后向下走只滚对应滚动带）、`split_horizontal_bar_drives_the_split_band_and_footer_renders`（行拆分的普通横向滚动条驱动 `h_left`、两列带拆分时普通滚动条让位且标签隐藏时底部条照常渲染）、`file_split_pane_is_restored_on_open`；夹具新增 `sample_file_split_xlsx`。

### 未验证 / 限制（如实说明）
- 仍无 Windows GPUI 像素级目视：拆分线的视觉位置、各窗格表头裁切、标签行/底部拆分横条与三角按钮的观感只通过几何/状态与无头绘制测试验证。
- 标签行在标签很少时也按 Excel 布局显示左条（左窗格右侧 1/3），不再依赖标签宽度；与 Excel 截图的差异：Excel 的滚动条滑块长度/位置基于实际已用行列范围，peekpad/SheetLens 的滚动范围含空白增长区（`VOID_ROWS`/`VOID_COLS`），所以滑块会显得更短、更靠前；聚焦单元格的绿色十字底色也是 SheetLens 的行为。
- 文件拆分的 `topLeftCell` 换算未处理隐藏行的显示行映射（直接按 `row_offsets` 索引）；行/列拆分只来自文件时文件树等布局不受影响。

## 补齐结果（2026-12-23 首页 Markdown 分类与功能区细节）
### 实现内容
- **首页分类追加 Markdown / HTML**：`WelcomeCategory` 新增 `Markdown`（持久化 `markdown`）与 `Html`（持久化 `html`），工具栏分类标签为 全部 / 表格 / Markdown / HTML（`welcome-cat-markdown` / `welcome-cat-html`，`welcome.markdown`、`welcome.html` 三种语言）；`collect_entries` 按分类过滤：表格只留工作簿扩展名，Markdown 只留 `.md / .markdown / .mdown / .mkd / .mkdn`，HTML 只留 `.html / .htm / .xhtml`，目录始终保留；文件夹浏览与递归搜索也允许列出 Markdown 与 HTML 文件，首页详情/列表/图标视图里 Markdown/HTML 文件用 `file-text` 图标。HTML 文件的打开最初是纯文本源码视图，现已改用 gpui-component 的 `TextView::html` 渲染（见后续第 2 步补充）。空状态文案按分类区分：`welcome.emptyFolder`（全部：可查看的文件）、`emptyFolderSheets` / `emptyFolderMarkdown` / `emptyFolderHtml`（对应分类），搜索无结果与最近/收藏为空也改为通用“文件”措辞而不是“工作簿”；`sample/html-guide.html` 为合成 HTML 示例页。
- **功能区图标与标签**：视图→窗口组的占位按钮补图标（新建窗口 `plus`、全部重排 `layout-grid`、并排查看 `columns-3`，仍为禁用态）；“拆分”按钮改用 `split-panes` → `Grid2x2`（田字四窗格），分列仍用 `split`；功能区大按钮标签 `button_label` 内层改为占满 44px 且允许换行（同 SheetLens `RibbonLarge` 的 `w-11` + `line-clamp-3` + `whitespace-normal`），“编辑数据透视表”等长标签不再溢出压邻。
- **拆分时滚动条宽度手柄**：拆分（两条列带）时标签行左条左侧也画 ⋮ 手柄，见上一节拆分窗格修正。

### 测试
- headless_ui 新增 `welcome_markdown_category_filters_home_rows`（隔离临时目录：全部显示工作簿、`.md` 与 `.html`、隐藏其他文本；Markdown 只留 `.md`；HTML 只留 `.html`；表格只留工作簿；切回全部恢复）。

### 未验证 / 限制（如实说明）
- 首页分类/标签换行的实际像素观感未目视，仅通过无头渲染与状态断言。

### 通用界面强调色去绿（2026-12-23）
- Excel 绿（`#107C41` / `#217346`）只保留在工作簿视图内（网格选区/焦点十字/工作表标签/工作表侧栏/状态栏视图与缩放/单元格编辑器）；文件标签、首页、文件树、功能区等通用外壳改用中性主题（`primary` `#171717`、`foreground`、`accent` 灰）。
- `file_tabs.rs`：活动文件标签/首页标签下划线由绿色改为 `theme::primary()`；标签图标按格式区分（Excel `file-spreadsheet`、文本/Markdown/PDF `file-text`、图片 `image`、其他 `file`），活动用 `foreground`、非活动用 `muted_foreground`。
- `welcome.rs`：文件树与搜索结果选中行按 Windows 资源管理器配色改为浅蓝 `#CCE8FF` 底 + `#99D1FF` 边框（`theme::explorer_selection` / `explorer_selection_border`），首页详情/列表/图标选中行与侧栏最近/收藏选中项同样使用该浅蓝；当前工作簿（未选中）圆点/底色保持中性灰；首页文件名不再整体绿色（统一 `foreground`，缺失 `muted_foreground`），收藏星标、侧栏 Logo 圆底与更新图标/圆点改为 `primary`/`foreground`；首页文件图标按格式区分并统一 `muted_foreground`（不再绿色）；侧栏宽度拖拽手柄悬停改中性。
- `scrollbar.rs`、`app.rs`：滚动条 ⋮ 手柄/三角与各面板宽度拖拽手柄悬停由绿色改为中性（`foreground().alpha(0.08/0.15)`）。
- `settings.rs`（开关、NEW 徽标）、`ghost.rs`（拖拽幽灵活动条）、`text_field.rs`（只读文本选区高亮）改用 `primary`。
- 编译警告清零；headless_ui 98 个测试仍全部通过。

### Markdown 渲染补齐（2026-12-23）
- `views/text.rs` 的 Markdown 视图从「先把文字显出来」升级为正式排版：`Block::Table` 渲染成真正网格表格（外框圆角边框、列/行分隔线、表头浅灰底加粗、按各列内容显示宽度分配列宽、按解析出的左/中/右对齐方式对齐、单元格可换行）；标题按级别字号并给 H1/H2 加底部分隔线；引用为左侧竖线 + 灰字；行内文本改用 GPUI `StyledText` 高亮保留粗体、斜体、删除线、行内代码底色（`muted`）、链接蓝色下划线（`#0969da`）；任务列表项不再重复画圆点（渲染 ☑/☐）；图片显示替代文字（灰）；分隔线、代码块（等宽字体、浅灰圆角底、语言标签）保持并加宽行距。
- 测试：lib 新增 `markdown_inline_runs_keep_styles_and_offsets`、`markdown_table_parses_alignments_and_rows`（lib 共 48）；headless_ui 新增 `markdown_view_renders_gfm_tables_and_inline_styles`（打开含表格/行内样式/任务列表的合成 md 并渲染，共 99）。
- 修正：文档超出一屏时表格不显示。`md-view` 是定高滚动容器里的 flex 列，GPUI 默认 `flex-shrink: 1`，带 `overflow_hidden` 的表格最小高为 0，会被压成 0 高度（只有短文档能正常显示）；`render_markdown` 给每个块外包一层 `flex_shrink_0` 后表格保持内容高度。headless_ui 新增 `markdown_table_keeps_height_when_document_overflows`（表格 + 80 段长文，断言首屏仍画出表头/行背景 quad），共 100 个。
- 限制：表格列宽为按内容宽度单位（CJK 记 2）的比例分配、不渲染单元格内块级元素；图片不显示实际图像只显示 alt 文本；整体像素观感未目视。

## 状态栏视图按钮仅工作簿显示（2026-12-23）
- `ui/panels/status_bar.rs` 右侧的“普通视图 / 分页预览”按钮只在当前文档是工作簿（`zoom` 来自 Excel state）时加入；首页、文本、Markdown、HTML、PDF、图片等不再在状态栏右下角露出这两个图标。

## gpui-component 接入第 1 步：初始化与主题/字体对齐（2026-12-24）
- 依赖：workspace 增加 `gpui-component = "1.1.0"`（钉 gpui 0.3.0）与 `gpui-kit-assets = { version = "1.1.0", features = ["bundled"] }`；`main.rs` 用 `application().with_assets(Assets)` 提供组件 SVG 资产。
- 初始化：`app::init_components(cx)` 幂等调用 `gpui_component::init(cx)`；真实入口 `app::run` 与无头测试 `open_app` 都在开窗前调用。
- 主题取值按约定对齐：通用色/`secondary`/`destructive`/`success`/`info`/`warning`/滚动条滑块/状态栏底色/链接色/字体回退/深色模式/代码高亮/阴影采用 gpui-component 的值（`theme.rs` 里 `secondary`→`#e5e5e5`、`destructive`→`#ef4444`，新增 `success #22c55e`/`info #06b6d4`/`warning #eab308`、`scrollbar_thumb #a3a3a3e6`、`status_bar #f8f8f8`、`text_selection #55a0fc4d`、`link #0a0a0a`，`file_tabs_bg`→`#f5f5f5`，自定义滚动条滑块/文件标签栏/状态栏/Markdown 链接/只读文本选区改用这些值）；圆角采用其档位（3 / 6 / 6 / 6 / 8 / 12）；界面字体改为 `.SystemUIFont` 且去掉自有 CJK 回退列表（回退交给系统）；基础字号与 mono 保持其默认 16 / 13（现有界面显式 px 字号不批量改，迁移到 gpui-component 组件时按 size 档位）。
- 保留自有特有色：Excel 绿 `#107c41`、选区墨绿 `#217346`、焦点十字淡绿、资源管理器选中蓝 `#cce8ff` / `#99d1ff`（列表/表格选中按资源管理器）。
- 验证：`cargo check --workspace --all-targets` 无警告，`cargo test --workspace` 全部通过（lib 46、grid_logic 8、headless_ui 100 等）。

## gpui-component 接入第 2 步：Markdown 视图换 TextView（2026-12-24）
- `peekpad-markdown::MarkdownDoc` 增加 `source: String`（`parse` 时保存原始源文本），`peekpad-core` 打开 Markdown 时随之保留；原有 `blocks` 解析与测试不变。
- `views/text.rs::render_markdown` 不再自绘：删除自写的块/表格/行内样式排版与两个单测（`markdown_inline_runs_keep_styles_and_offsets`、`markdown_table_parses_alignments_and_rows`，lib 48→46），改为 `gpui_component::text::TextView::markdown("md-view", doc.source.clone()).size_full().bg(background).px(40).py(28).scrollable(true).selectable(true)`。表格、标题、行内样式、任务列表、引用、代码块与语法高亮（启用 gpui-component 的 `syntect` feature）、链接色、文本选中复制、深色主题全部交给 `TextView`。
- 测试：headless_ui 的 `markdown_table_keeps_height_when_document_overflows` 改为 `markdown_view_keeps_source_for_text_view_and_renders_tables`（验证源文本保留与表格块解析，并实际渲染）；`markdown_view_renders_gfm_tables_and_inline_styles` 继续通过。headless_ui 仍 100 个，全部 workspace 测试通过。
- **相对路径图片**：`views/text.rs::resolve_image_source` 作为 `TextView::image_source` 解析器，把 Markdown/HTML 里的相对路径（如 `linked-pic.png`）按文档所在目录解析成本地文件（存在时），带协议/绝对路径/`data:` 的保持原样，不存在的相对路径退回原值。单测 `image_source_resolves_relative_paths_against_document_dir`。
- **HTML 视图**：`peekpad-core` 新增 `Format::Html`（`html/htm/xhtml`）与 `Document::Html(HtmlDoc { source })`，打开时按文本解码保留源文本；`views/text.rs::render_html` 用 `TextView::html("html-view", source)` 渲染（同样接入相对图片解析、滚动与选中复制）；文件标签/状态栏/首页分类均已识别 HTML。headless_ui 新增 `html_view_renders_through_text_view_and_keeps_source`；peekpad-core 新增 `opens_html_by_extension`。lib 47、peekpad-core 9、headless_ui 101。
- 限制：`data:` 图片在挂载 `image_source` 后走 GPUI URI 加载（默认解码路径被覆盖）；Markdown 内相对图片是否显示 PNG/JPG 未做像素级目视。

## gpui-component 接入第 3 步（一）：首页工具栏控件（2026-12-24）
- 首页搜索框：`Peekpad::welcome_search` 由自绘 `TextField` 换成 `gpui_component::input::InputState`，界面用 `Input::new(&state).cleanable(true).prefix(search 图标)`；通过 `InputEvent::Change` 订阅刷新首页；占位符随语言切换在下一帧用 window 调 `set_placeholder` 刷新；`welcome_clear_search` 删除（清空交给 Input 的 cleanable 按钮）；焦点判断用 `Focusable::focus_handle`。
- 首页“打开”按钮：换成 `gpui_component::button::Button`（primary，高 28px，图标沿用自有 icon）。
- 首页分类标签：全部/表格/Markdown/HTML 换成 `gpui_component::tab::TabBar`（pill、small、`selected_index` + `on_click` 经 WeakEntity 调 `welcome_set_category`）。
- 首页视图切换按钮：换成 `Button` ghost 图标按钮（24px），下拉菜单仍是自绘弹出层（依赖 Root 的 Popover/Menu 留到后续）。
- 未迁移（首页下一小步）：侧栏/折叠图标栏按钮、最近/收藏列表项、文件行（详情/列表/图标）与行内操作按钮、面包屑、右键菜单/下拉菜单、tooltip（这些需要 Root 包裹或 gpui-component List/Table，分开做）。全部测试通过（lib 47、core 9、headless_ui 101）。

## welcome.rs 拆分（2026-12-24）
- 原 `ui/pages/welcome.rs`（约 2750 行）拆为目录 `ui/pages/welcome/`：`mod.rs`（首页主渲染 `render`，对外 re-export `render_file_tree`）、`file_tree.rs`（原 `tree_view.rs`，文件树/搜索树行渲染、菜单与刷新）、`sidebar.rs`（侧栏、折叠图标栏、浮层树、面包屑、更新入口）、`rows.rs`（详情表头、三种文件视图行与选择/打开/右键交互）。与界面无关的数据模型放到非 UI 层 `crates/peekpad/src/home/`：`entries.rs`（文件条目收集/分类过滤/排序/标签格式化）与 `tree.rs`（文件树模型、目录读取、展开行、递归搜索、搜索树归并与 3 个单测），`app.rs`/UI 从 `crate::home::*` 引用。纯拆分不改行为。

## gpui-component 接入第 3 步（二）：首页侧栏换 Sidebar（2026-12-24）
- 资产源：`ui/icons.rs` 新增 `Assets`（实现 `gpui::AssetSource`），把 gpui-component 的 `icons/<name>.svg` 请求直接映射到已内嵌的 `lucide-static-svg` 数据（其余回退 gpui-kit-assets）；`main.rs` 改挂这个资产源，组件可用完整 Lucide 图标而不额外打包图标。
- `welcome/sidebar.rs` 的展开侧栏改用 `gpui_component::sidebar::{Sidebar, SidebarHeader, SidebarFooter, SidebarMenu, SidebarMenuItem, SidebarToggleButton}`：品牌行 + 收起按钮（`SidebarToggleButton`）、最近/收藏（`SidebarMenuItem`，Clock/Star 图标、计数 suffix、active 选中、点击回调），页脚品牌/更新/设置按钮用 gpui-component `Button`；文件树通过自定义 `WelcomeSidebarItem`/`WelcomeTreeItem`（实现 `SidebarItem + Collapsible`）按计算出的剩余高度嵌入 Sidebar 列表。折叠状态仍用原自绘 48px 图标栏与文件树浮层（图标栏内有悬停浮层交互，Sidebar 的 Icon 折叠模式放不下文件树）。`welcome::render` 增加 `window` 参数以计算侧栏高度；移除 `side_item`。
- 验证：全部测试通过（lib 47、core 9、headless_ui 101）；侧栏位置/尺寸用无头 debug_bounds 校准（头部/菜单/文件树/页脚依次紧贴，无留白）。

## 文件树滚动条（2026-12-24）
- `welcome/file_tree.rs::render_file_tree` 的树列表（侧栏文件树/工作簿旁文件树/折叠浮层文件树共用）挂上 gpui-component 的 `ScrollableElement::vertical_scrollbar(&app.tree_scroll)`；侧栏里文件树高度按 `sidebar_h - 186` 计算，恰好填满 Sidebar 内容区，避免外层 Sidebar 列表因多出几像素也显示一条滚动条；滚动条沿用 gpui-component/系统的自动隐藏模式（悬停或滚动时显现，不常驻），复用其滑块颜色/圆角主题。`WelcomeTreeItem` 的容器改成定高 flex 列（`.flex().flex_col().h(px(tree_h)).min_h_0()`），文件树根 `flex_1` 才有确定高度，展开多行后树内部 `overflow_y_scroll` 生效；滚动条浮层 `.vertical_scrollbar(&app.tree_scroll)` 挂在滚动列表**外面**的相对定位框上（与 gpui-component `Scrollable` 同构），否则浮层在 `overflow_y_scroll` 容器内会随内容一起滚走、滑块不跟手。headless_ui 的 `file_tree_expanded_rows_scroll_inside_sidebar` 用 80 个目录展开后滚轮滚动，断言树内部滚动柄移动且滚动条滑块 y 随之下移。

## 面板拖拽光标（2026-12-24）
- 首页侧栏、首页列宽、工作表侧栏、查找面板、文件树这些宽度拖拽手柄加 `.cursor_col_resize()`（悬停显示左右拖动光标）；`app.rs` 在 `panel_resize_drag` 激活时通过 paint 阶段 `window.set_window_cursor_style(CursorStyle::ResizeColumn)` 让指针离开 4px 手柄后仍保持左右拖动光标。

## 首页工具栏布局调整（2026-12-24）
- 搜索框（含清空按钮）移到分类标签（全部/表格/Markdown/HTML）同一行右侧，与“打开”按钮并排在同一行；原独立的搜索/打开行移除，错误提示条仍在工具栏下方。
- 文件/项目个数与视图切换按钮（含 5 项视图下拉，改为向上弹出）移到底部状态栏：无打开文档（首页）时 `status_bar::render` 左侧显示 `welcome.fileCount_other` / `welcome.itemCount_other`（按 `welcome_visible_paths` 计数与是否在文件夹中），右侧显示视图切换按钮；有文档时状态栏行为不变。
- 无头测试 `tree_and_welcome_menus_actions` 的首页行右键从硬编码坐标改为读取 `welcome_row_rects` 的实际行矩形中心，避免布局调整导致测试坐标失效。全部测试通过。

## 首页工具栏/状态栏再调整（2026-12-24）
- 侧边栏切换按钮（`SidebarToggleButton`，PanelLeftClose/Open）从 Sidebar 头部移到首页工具栏“全部”标签左侧，折叠/展开都从这里切换；折叠图标栏顶部原来的展开按钮移除，侧栏头部只保留品牌图标+名称。
- 状态栏首页（无文档）时文件/项目个数与视图切换按钮都靠右显示（前面用 `flex_1` 占位推开）。

## 首页侧栏页脚样式对齐 gpui-component（2026-12-24）
- 侧栏页脚改为 gpui-component Sidebar 示例样式：`SidebarFooter` 里一行（`welcome-footer-brand`），左侧 `IconName::CircleUser` 头像图标 + 登录用户名（`USERNAME`，取不到时回退 “Peekpad”），右侧 `ChevronsUpDown`（上下箭头），点击打开设置“通用”；有更新时名称旁显示小圆点（折叠图标栏仍保留更新入口）。悬浮高亮只由 `SidebarFooter` 自己提供（去掉额外 ghost Button 的双重 hover/阴影），页脚高度保持 28px，侧栏文件树高度公式不变。

## 首页“打开”按钮文案（2026-12-24）
- `welcome.open` 三种语言从“打开工作簿 / Open workbook / ブックを開く”改为“打开文件 / Open file / ファイルを開く”（首页支持工作簿、Markdown、HTML 等多种文件）；对应语言测试断言同步更新。

## 首页侧栏宽度拖动改用 gpui-component ResizablePanelGroup（2026-12-24）
- 展开状态首页布局从“侧栏 + 4px 自绘手柄 + 主区域”换成 `gpui_component::resizable::h_resizable("welcome-sidebar-resizable")`：侧栏面板 `resizable_panel().size(px(welcome_sidebar_width)).size_range(px(180)..px(420)).fixed()`，主区域为弹性面板；分隔条使用 gpui-component 自带外观（悬停/拖动时出现加粗的竖向 pill 与光标）。
- 侧栏 `Sidebar` 自身宽度改为 `.w_full()` 跟随 ResizablePanel 面板宽度（之前固定 `.w(px(welcome_sidebar_width))`，拖动时主区域动了但侧栏本身宽度不变）。
- `on_resize` 在拖动结束后把面板 0 的尺寸写回 `welcome_sidebar_width`（`app::welcome_set_sidebar_width`，夹在 180..420 并保存会话）；窗口缩放时侧栏因 `.fixed()` 保持宽度。折叠状态仍使用原 48px 图标栏与浮层文件树，不走 ResizablePanelGroup。
- 移除旧的 `PanelKind::WelcomeSidebar` 面板拖拽分支与自绘 `welcome-sidebar-resize` 手柄；无头测试新增 `welcome_sidebar_drag_uses_resizable_panel_and_persists_width`（在分隔条位置模拟向左拖 40px，断言侧栏宽度 280 → 240）。全部测试通过（headless 103）。

## 首页侧栏页脚分隔线（2026-12-24）
- 侧栏页脚 `SidebarFooter` 外面包一层 `div().w_full().border_t_1().border_color(theme::border())`，在文件树和页脚之间加一条横线（底部高度不变，文件树高度仍恰好填满 Sidebar 内容区）。

## 状态栏首页信息靠右修正（2026-12-24）
- 状态栏根 `bar` 之前没有 `.w_full()`，首页的文件/项目个数与视图切换按钮实际贴在左侧（`flex_1` 没有可分配空间）；现在状态栏撑满窗口宽度，首页只用一个 `flex_1` 占位把“个数 + 视图切换”推到最右侧（不再叠加原有 `right` 前的那一个占位导致居中）。

## 状态栏换用 gpui-component StatusBar（2026-12-24）
- `ui/panels/status_bar.rs` 根容器改为 `gpui_component::status_bar::StatusBar`（left/right 两端区域）：有文档时左侧文件信息行、右侧选区/视图模式/缩放控件；首页时右侧为“文件/项目个数 + 视图切换”。分隔线改用 `gpui_component::separator::Separator::vertical()`；状态栏高度保持 24px、左右内边距 12px、字号 11px；主题 token 自带的状态栏底色/上边框继续对齐（#f8f8f8 / #e5e5e5）。
- 内部的视图模式小按钮、缩放 −/滑轨/+/百分比仍为自绘控件（首页视图切换为 gpui-component Button）；测试坐标（缩放 + / 复位）保持不变，103 个无头测试通过。

## 状态栏视图切换菜单崩溃修复（2026-12-24）
- 两处问题：(1) 菜单项点击在 `cx.listener` 里又用 `WeakEntity::update` 更新 Peekpad，导致 “cannot update Peekpad while it is already being updated” panic；(2) gpui-component StatusBar 的右区域带 `overflow_hidden`，放在状态栏内的向上弹出菜单会被裁剪。现在视图切换按钮只负责切换 `welcome_view_menu_open`，下拉菜单移到窗口根部浮层（`welcome::render_view_menu`，`absolute right 12 / bottom 24`）绘制，菜单项直接 `this.welcome_set_view(...)`。新增无头测试 `welcome_view_menu_opens_from_status_bar_and_selects_view`。

## gpui-component 接入第 3 步（三）：首页详情列表换 DataTable（2026-12-24）
- 首页详情视图（`WelcomeView::Details`）的文件列表从自绘 `details_header` + `file_row` 换成 gpui-component `DataTable`（`TableState<WelcomeTableDelegate>` + `TableDelegate`）：
  - 新文件 `ui/pages/welcome/table.rs`：`WelcomeTableDelegate` 实现 5 列（名称/位置/修改时间/大小/操作，前 4 列可排序可调宽，操作列不可排序/拖动/调宽，宽度填满行内剩余空间（最小 88px），内容 `justify_end()` 靠右对齐）；`column()` 返回组件 `Column`（标题取自 `i18n`，排序列带 `ColumnSort`，最小列宽 120/100/90/60，操作列最小 88）；`render_td` 渲染图标+名称、位置、时间、大小与行内星标/移除/更多按钮；`render_tr` 挂原来的左键单击/多选/Shift 区间/双击打开、右键菜单与选中底色浮层、行矩形捕获（继续供框选使用）。表头文字点击经 `WeakEntity` 调回 `welcome_sort_by`（保留旧行为：点表头文字即可切换排序，右侧排序图标由组件渲染与响应）。
  - `Peekpad::new` 创建 `welcome_table: Entity<TableState<WelcomeTableDelegate>>`（`sortable(true)`、`col_resizable(true)`、`col_movable(false)`、行/单元格/列选择关闭，选择状态仍由 Peekpad 自己的 `welcome_selected`/`welcome_multi` 管理）；订阅 `TableEvent::ColumnWidthsChanged` 把列宽写回 `welcome_columns` 并保存会话，因此列宽会话持久化与原来一致。`welcome::render` 在渲染前把当前行、选中、排序、列宽、视图密度同步给 delegate（`sync_table`），变化时 `refresh()`；行高用 `DataTable::with_size(Size::Size(px(row_h)))` 随视图密度档位（小/中/大）变化，表头高 30px。
  - 单元格左右内边距 8px、上下 0（由列 `paddings` 统一覆盖），内容在行内垂直居中；行高仍按原密度公式 `py*2 + max(图标, 字高) + 1` 计算。框选起点仍挂在详情列表外层容器（Ctrl+滚轮切换视图档位也保留）；`PanelKind::HomeColumn` 旧拖拽分支与 `rows.rs` 的旧 `details_header`/`file_row` 已移除。
- 验证：新增无头测试 `welcome_details_uses_gpui_component_table_sort_resize_and_scroll`（40 个文件：断言行高/行宽、点表头按大小升序/降序切换、拖动第一列边界 340→约 360px 并写回 `welcome_columns`，并断言操作列宽度等于行宽减前四列、滚轮滚动后首行变化）；原有多选/双击/右键/框选/排序测试全部通过。`cargo check --workspace --all-targets` 无警告，`cargo test --workspace` 全部通过（headless_ui 105、lib 47、core 9、grid_logic 8、peekpad-excel 178 等；之后新增空白点击测试，headless_ui 106）。
- 限制：数据表默认主题色取自 gpui-component 浅色主题（表头 #fafafa / #737373、行边框 #e5e5e5b3、hover #f5f5f5），与现有主题一致；组件的右键菜单/弹层尚未迁移（仍用 Peekpad 自绘菜单）；像素级观感未目视。

## 首页详情列表操作列自适应与空白处取消选中（2026-12-24）
- 详情表最后一列（操作列）宽度改为自适应填满行内剩余空间（最小 88px）：`welcome::render` 按窗口视口宽 - 侧栏宽（折叠为 48）- 主区左右各 24px 计算表格宽，再减前四列宽得到 `TableSyncData::actions_width` 传给 delegate；`column()` 用它作为操作列宽度，`sync()` 检测其变化触发 `refresh()`。操作单元格内容保持 `justify_end()` 靠右，因此更多按钮贴表格最右侧，不再出现操作列右边单独的空列/一大片空白（同 SheetLens `minmax(3.5rem, 1fr)` 的最后一列）；列宽拖动、窗口/侧栏宽度变化后自动重算。撤销误加的 `.fixed_right()`，大小列恢复左对齐。
- 首页列表空白处单击取消选中：新增 `Peekpad::welcome_blank_mouse_down(x, y, additive, cx)`，按 `welcome_row_rects` 判断是否点中某行；未点中且非 Ctrl 加选时清空 `welcome_multi`/`welcome_selected`/`welcome_anchor`/`welcome_collapsed`，随后照常进入框选逻辑（点中行时由行自身处理选择，不清空）。详情外层容器与紧凑/图标列表共用该入口；无头测试新增 `welcome_blank_click_clears_selection`（headless_ui 106），`welcome_details_uses_gpui_component_table_sort_resize_and_scroll` 增加操作列宽度 = 行宽 - 前四列的断言。

## 首页详情行内操作按钮换 gpui-component Button/Icon（2026-12-24）
- `WelcomeTableDelegate::render_actions` 的星标（置顶/取消）、垃圾桶（从列表移除）、三个点（行菜单）从自绘 `div` + `icon()` 换成 `gpui_component::button::Button`（`ghost().xsmall().icon(LucideIcon(...))`，图标复用内嵌 lucide-static-svg 资产，经 `Assets` 映射）；`LucideIcon` 从 `welcome/sidebar.rs` 提到 `ui/icons.rs` 供侧栏与详情表共用。悬浮高亮/圆角/点击态走组件样式；星标常显（未置顶为 muted 色、置顶为前景色）；垃圾桶也改为常显（muted 色）；三个点仍在 MouseDown 左键打开自绘行菜单（并阻止冒泡）；三个点的 tooltip 改用 `Button::tooltip(...)`（gpui-component managed tooltip，见下节 Root 接入）。
- 无头测试新增 `welcome_row_action_buttons_use_component_and_respond`（点星标按钮置顶、点三个点按钮打开行菜单）；headless_ui 107，workspace 测试全部通过。

## 首页 Ctrl+滚轮方向修正（2026-12-25）
- 首页 Ctrl+滚轮切换视图档位方向反了：GPUI 的 ScrollEvent 向上滚 delta.y 为正，此前映射成负步进导致向上变小。现在 delta.y > 0 时步进 +1（变大），delta.y < 0 时 -1（变小）；详情/列表/图标三视图循环顺序不变。无头测试新增 `welcome_ctrl_wheel_up_enlarges_view`（headless_ui 108）。

## 接入 gpui-component Root 与三个点 managed tooltip（2026-12-25）
- 窗口根视图用 `gpui_component::Root::new(Peekpad, window, cx)` 包住（`app::open_peekpad_window` 返回 `WindowHandle<gpui_component::Root>`），Root 挂载 gpui-component 的 `WindowStateHost` 插件与窗口级覆层（TooltipOverlay / Dialog / Sheet 等）；`ui/panels/file_tabs.rs` 跨窗口拖拽目标与无头测试改为按 `Root` 定位窗口、经 `root.view().downcast::<Peekpad>()` 取应用实体。
- 三个点按钮的 tooltip 改为组件自带的 `.tooltip(t("toolbar.more"))`（managed tooltip，经 Root 的 TooltipOverlay 显示），去掉自绘 `hint` 附加。
- Root 默认在 `Root` 上下文绑定 Tab/Shift+Tab 做焦点导航，会拦截表格 Tab 移动选区：应用根 div 加 `key_context("Peekpad")` 并绑定同按键到 `GridTabForward`/`GridTabBackward` 动作，编辑表格且非文本输入时转发给原 `on_key_down`（移动选区），首页/输入框/设置/快捷键/取消隐藏对话框时仍走 `window.focus_next/prev` 焦点导航。
- 验证：`cargo check --workspace --all-targets` 无警告；headless_ui 108 个测试全部通过（含多窗口、跨窗口拖拽、Tab 键导航、首页按钮测试）。

## 文件树换 gpui-component Tree / TreeState / TreeItem / TreeEntry（2026-12-25）
- `ui/pages/welcome/file_tree.rs` 重写为基于 `gpui_component::tree::{tree, TreeItem, TreeEntry, TreeState}`：`Peekpad` 新增 `tree_state: Entity<TreeState>`（`TreeState::new`）与 `tree_scroll: UniformListScrollHandle`（取 `TreeState::scroll_handle()` 克隆，替换原 `ScrollHandle`）；每次渲染按当前根目录/展开集合/异步节点缓存/搜索结果/折叠集合构建 `TreeItem` 嵌套树（文件夹 `folder(true).expanded(...)`，Loading/Error 作为 disabled 子项，workbook 模式附带文件项，搜索树按 `prune_search_tree` 构建），结构哈希变化时 `set_items`，行元数据（路径、显示名、别名、选中/当前/重命名/菜单类型等）放在 `Rc<HashMap<SharedString, RowMeta>>` 供 `render_item` 闭包取用；列表滚动条、虚拟滚动、键盘/焦点上下文由组件提供（`Tree` 自带 `vertical_scrollbar`）。
- 行仍保留原有交互：侧栏单击文件夹导航、双击/箭头展开、工作簿模式单击展开、文件单击打开、右键自绘菜单（阻止冒泡）、根目录移除按钮/别名（别名原第二行原文改为同一行 muted 后缀，因 `Tree` 的 `uniform_list` 要求统一行高，统一 `ROW_H = 32px`）、内联重命名输入、搜索框/头部工具栏保持原自绘；所有行点击在 MouseDown 阶段 `stop_propagation` 并聚焦 Peekpad，避免触发 `Tree` 自带点击展开/抢焦点。
- 清理 `home/tree.rs` 不再使用的旧 `TreeRow`/`collect_tree_rows*` 模型与对应单测（lib 47→46）；`tree_locate` 改用 `TreeState::entry` 遍历 + `UniformListScrollHandle::scroll_to_item(_, ScrollStrategy::Nearest)`。
- 测试：无头测试新增 `file_tree_uses_component_tree_state_and_click_behavior`（断言 `TreeState` 根/子项、单击导航不展开、双击展开异步加载、箭头折叠）；原 `file_tree_expanded_rows_scroll_inside_sidebar` 改读 `tree_scroll.0.borrow().base_handle` 并继续验证滚轮与滚动条滑块。headless_ui 109，workspace 测试全部通过。

## 移除文件树头部“定位当前工作簿”按钮（2026-12-25）
- 文件树头部工具栏去掉 `tree-locate`（准星）图标按钮；`tree_locate_active` 方法保留给自动定位设置/其它调用使用，测试不变。

## 首页侧栏文件树右侧对齐（2026-12-25，已被下方“恢复左右对称”方案取代）
- ~~cpui-component `Sidebar` 内容区固定左右 12px 内边距且列表裁剪溢出，子项负边距会裁掉内容：改为外层 `w_full().h_full().overflow_hidden()` 容器（画右边框/底色），内部 `Sidebar` 用 `w_auto().mr(-12px)` 在 flex 列里拉伸成“可见宽度 + 12px”~~（该方案左右不对称，已撤销；见下方“首页侧栏恢复左右对称与滚动条右侧留白”）。折叠图标栏浮层与工作簿侧文件树面板保持原有内边距。

## 形状文本框竖排文字（2026-12-25）
- 解析：`drawing::parse` 读取 `<a:bodyPr vert="...">` 写入 `Text::vert`（`horz`/缺省记空串）；`wordArtVertRtl` / `wordArtVert` / `eaVert` / `mongolianVert` 表示逐字竖排。
- 渲染：`views/excel/shapes.rs::paint_shape_text` 遇到这些方向走竖排：每个字符按原 run 字体独立 shape 后正立逐字向下排；`wordArtVertRtl` / `eaVert` 列从右往左排（首列贴内框右缘），`wordArtVert` / `mongolianVert` 从左往右；`wrap` 时超过内高换列，`vertOverflow` 暂不裁剪；`anchor`（top/middle/bottom）作用于整块列的垂直位置。旋转/翻转形状走 SVG 分支逐字 `<text text-anchor="middle">` 输出，其余走 GPUI `ShapedLine::paint` 快速路径；段落各自起新列，`\n`（`<a:br/>`）列内换列。
- 测试：peekpad-excel 新增解析单测 `reads_vertical_text_direction`（合成 XML，验证 `wordArtVertRtl` 与 `horz`）；按用户要求未运行 cargo test，仅跑 `cargo check --workspace --all-targets` 确认编译。

## 形状整圆弧丢失修复（2026-12-25）
- 预设形状（笑脸 smileyFace、太阳 sun 等）用一条 `sweep=21600000`（360°）的椭圆弧画整圆；之前转成单条 SVG/PathBuilder `Arc` 时起点与终点重合，弧退化成不绘制，导致笑脸脸/眼睛、太阳中心圆等整块填充丢失。现在 `resolve_preset` 与 `resolve_custom` 的弧命令经 `push_arc_commands` 处理：整圆拆成两段 180° 弧，其余弧保持单段。按用户要求未跑 cargo test，`cargo check --workspace --all-targets` 通过。

## 形状主题填充、路径填充模式与颜色变换（2026-12-25）
- 主题填充样式：`layout/style.rs` 新增 `ThemeFillStyle`/`ThemeGradientStop` 与 `read_theme_fill_styles`，读取 `theme1.xml` 的 `fillStyleLst`（solidFill/gradFill 的 stops、角度与 lumMod/satMod/tint/shade/alpha 等修饰）；`layout::Cache` 缓存后由 `drawing_link` 传给 `drawing::parse_with_theme`。`fillRef idx` 现在按 1 起始映射到 `fillStyleLst`：渐变色按每个 `gs` 的修饰从 `fillRef` 指定的主题色生成 stops（笑脸的 theme gradient 因此正确显示）。
- DrawingML 颜色修饰：`<a:shade>` 与 `<a:tint>` 按线性光通道计算（sRGB ↔ 线性光，shade 乘系数、tint 为 `lin * val + (1 - val)`），`lumMod`/`lumOff` 走 HSL 亮度，`satMod`/`satOff` 允许饱和度超过 1（不截断到 1）；修正后笑脸渐变三个停靠点与 Excel COM 读到的 `#FFDD9C/#FFD78E/#FFD479` 完全一致，太阳线 `#172C51` 等也一致。绘图测试 `falls_back_to_the_style_refs_and_the_theme` 的 50% shade 期望从 `#223962`（sRGB 直乘）改为线性光结果 `#2F528F`。
- 路径填充模式：`ShapePath.fill_mode` 解析 `fill` 属性（norm/none/lighten/lightenLess/darken/darkenLess）；`shade_fill` 按模式对渐变/纯色/图案生成明暗版本（lightenLess=0.8 原色+0.2 白，darkenLess=0.8 原色），笑脸眼睛、立方体各面明暗与 Excel 一致。
- 列宽数字宽（MDW）：`views/excel/style.rs` 的 `measure_digit_width` 对映射后的 MS PGothic/MS Gothic 返回 `ceil(size*0.5)`（11pt→8px），与 Excel 计算列宽的 MDW 一致；test2 列宽恢复为 25px，锚定在单元格上的形状宽度随之与 Excel 对齐。

## 形状文字行距、折行与竖排间距（2026-12-25）
- 恢复并实现 DrawingML 段落间距（`TextSpacing`：`spcPct`/`spcPts`，分别 `spcBef`/`spcAft`/`lnSpc`）。横排单行基准行高按 Excel 行为取 `max(size_px * 1.3, font natural_h * 1.137)`；`lnSpc 150%` 的 Text Box 83 行距实测为 31px 左右，与 Excel CopyPicture 的 31–32px 一致（之前临时禁用 lnSpc 导致行距退回自然行高，已修正）。
- 折行：闭合标点（，。、；：！？）等允许挂在行尾超出右边界，不再掉到下一行单独成行；Text Box 83 的折行位置与行数（21 行）与 Excel 完全一致。
- 竖排（wordArtVertRtl 等）：字形沿列方向间距约 `1.18 * size_px`（不低于字体自然行高），列间距为 `1.3 * size_px`（并按 lnSpc 缩放）而非字形宽度；STHupo 14pt 的竖排背景框列距/字距与 Excel 一致（列间距 24px、字距约 22px）。
- 注：按用户要求未运行 cargo test，只做 `cargo check --workspace --all-targets` 与 PrintWindow 截图像素对比验证。

## 形状线条/连接线与箭头修复（2026-12-25）
- 精确水平/竖直的连接线（锚点宽或高为 0）之前因 `resolve_preset` 中 `0/0` 缩放产生 NaN，导致整条线被 PathBuilder 丢弃（test2 中多条直接连接符、箭头连接符不显示）；现在当路径宽/高为 0 时缩放取 1（`resolve_custom` 同样处理），所有连接线正常显示。
- 线宽下限：描边宽度不足 1px 时按 1px 绘制（Excel 将 0.5pt 细线画成实心 1px），单段水平/竖直连接线把垂直方向坐标吸附到像素中心，结果与 Excel 一样是实心黑 1px 线（不再是两条半透明灰线）。
- 箭头下限放大：`paint_arrow` 的最小长度/半宽从 5/2.5 调为 8/4（z 倍缩放），中等三角箭头尺寸与 Excel 截图一致。

## 单元格内部超链接跳转（2026-12-25）
- `layout/hyperlinks.rs` 新增 `<hyperlinks>` 读取：按 `ref` 解析矩形，`r:id` 关系目标（`Target="#'Sheet'!A4"`、`TargetMode="External"`）或 `location` 属性解析跳转目标；工作簿内部位置（支持带引号/单引号转义/含 `!` 的表名、`$A$1` 与范围）解析为 `HyperlinkCell { row, col, rows, cols, external, target, sheet, toRow, toCol }`，外部链接保留原始 URL。`SheetLayout` 增加 `hyperlinks` 字段与 `hyperlink_at(row, col)` 查询。
- 前端点击：`views/excel/input.rs` 左键单击超链接单元格（不按 Ctrl/Shift、非双击）时调用 `Peekpad::follow_hyperlink`：内部链接按表名（忽略大小写匹配）调用既有 `jump_to` 切表/选中目标格/滚动可见；外部链接经 `cx.open_url` 交给系统打开。
- 验证：对目标工作簿用只读解析确认 はじめに 9 个链接、機能別対応一覧 10 个链接均解析到正确 sheet/row/col；按用户要求未跑 cargo test，`cargo check --workspace --all-targets` 通过并重建 release。

## 首页最近文件顺序修正（2026-12-25）
- 首页 `最近`/`收藏` 列表不再套用列排序（之前默认按名称 A-Z 重排，看起来没有规律），直接保持 `recents`（最后打开的在最上）/ `pinned_files`（最后收藏的在最上）的顺序；文件夹浏览仍按列排序。最近/收藏列表的表头不再显示排序箭头、点击表头也不改变顺序。
- 修复会话合并 `merge_session_list` 的顺序问题：保存时以本窗口列表顺序为准，只追加另一窗口在基线之后新增的条目、并保留本窗口的删除，因此重新打开一个已在最近列表里的文件也会把它移到最上面。

## 首页侧栏恢复左右对称与滚动条右侧留白（2026-12-25）
- 撤销之前 Sidebar `w_auto + mr(-12)` 的负边距方案（它导致左侧 12px、右侧 0 的不对称，菜单计数贴右边框）；Sidebar 恢复 `w_full()` 正常宽度与组件自带左右各 12px 内边距，外层不再额外包 `overflow_hidden` 容器/重复边框。
- 文件树滚动条：最初尝试把树容器 `mr(-12px)` 伸进右侧留白，但 Sidebar 内容 Scrollable 会横向裁剪（树自带滚动条仍看不到/落在内容区里）。最终改为：
  - `file_tree.rs` 的 `tree_view` 不再用会套 Scrollable 的 `gpui_component::tree::tree()`，改用其底层 `gpui_base::Tree`（新增直接依赖 `gpui-base = "1.1.0"`，同一份 `TreeState`/`TreeItem`/`ListItem`，保留选中/disabled 状态修饰），底层 `uniform_list` 自带滚动；`row_shell` 恢复对称 `px(4)`。
  - `render_sidebar` 外层包一层 `relative` 容器，在侧栏右侧 12px 留白叠一个常显 `gpui_component::scroll::Scrollbar::vertical(&app.tree_scroll)`（`top=149px` 对齐文件树行区、`bottom=70px` 避开页脚，`right=0`，宽 12px）。实测溢出 40 项时只在右侧留白出现滑块（x278..283，位于内容右缘 276 与侧栏边框 288 之间），内容区无重复滚动条。
- 全局 gpui-component 滚动条在 `init_components` 设为 `ScrollbarMode::Always`，需要滚动时常显，不跟随 Windows 自动隐藏设置。
- 验证方式：为避免抢占前台，用临时 `APPDATA` 会话 + `Start-Process -WindowStyle Minimized`，再用 `ShowWindow(SW_SHOWNOACTIVATE)` + `SetWindowPos(..., SWP_NOACTIVATE)` 移到屏幕外后 `PrintWindow` 截图。

## 状态栏首页视图切换菜单换 DropdownMenu（2026-12-25）
- 首页状态栏视图切换按钮从“自绘按钮 + 根部绝对定位浮层 `welcome::render_view_menu`”换成 gpui-component `DropdownMenu`：`Button::dropdown_menu_with_anchor(Anchor::BottomRight, ...)`，触发按钮即状态栏里的 22x22 图标按钮，菜单从状态栏向上、右对齐弹出（不再需要窗口根部 overlay）；菜单项用 `PopupMenuItem::new(t(label)).checked(...)`，`check_side(Side::Right)` 保持勾在右侧，点击调用 `welcome_set_view`。
- `on_open_change` 同步 `welcome_view_menu_open`（供无头测试断言）；移除 `welcome::render_view_menu`、app root 的 `welcome_view_overlay` 以及手写 Escape 关闭分支（Esc/点外部/选项点击由 PopupMenu/Popover 自己关闭）。
- 无头测试 `welcome_view_menu_opens_from_status_bar_and_selects_view` 的选项点击坐标按 PopupMenu（项高 26、内边距 4、间距 2、offset 4）从 y=688 调整为 y=672。按用户要求未运行 cargo test，`cargo check --workspace --all-targets` 通过；release 后台启动截图确认首页正常。

## 形状文字忽略 flipH/flipV（2026-12-25）
- test3.xlsx 中多个文本框带 `flipH="1"`/`flipV="1"`（文本框56、Text Box 83、文本框2、文本框7），之前 `paint_shape_text` 把翻转也应用到文字 SVG 变换，导致文字左右镜像/上下颠倒；Excel 的翻转只作用于形状几何，文字保持正向可读。
- 现在竖排/横排文字只在 `rot != 0` 时走旋转 SVG 路径，`placed_aabb`/`placement_transform` 传 `flip_h=false, flip_v=false`；形状几何/填充/图片的翻转逻辑不变（flipH+flipV 的立方体仍与 Excel 一致）。后台截图对比 Excel `CopyPicture`：新增竖排文本框列序/字符、横排文本框、备注/背景文本框均恢复正常方向。

## 文件树头部功能按钮换组件 Button/Icon（2026-12-25）
- `file_tree.rs::tree_action` 从自绘 `div + icon()` 改为 gpui-component `Button`（`ghost().xsmall().icon(LucideIcon(name))` + `text_color(muted)`），搜索/刷新/添加根目录/更多/关闭搜索五个按钮统一组件外观与 hover，tooltip 改为 `Button::tooltip(t(...))` managed tooltip（依赖已有的 Root/TooltipOverlay），移除 `hint` 自绘 tooltip。
- 修复组件图标别名缺失：`Assets::load` 对 `icons/<name>.svg` 先走 `alias(name)`（与旧 `icon()` 的 `resolve` 映射一致），再按 Lucide 原文件名加载；所以 `refresh`（映射 `RefreshCw`）等别名在 gpui-component Button/Icon 中也能正常显示（之前刷新按钮图标为空）。新增单测 `component_icon_assets_follow_project_aliases`。后台离屏截图确认搜索/刷新/添加/更多四个图标都显示、按钮仍为 20x20，侧栏对称间距与右侧滚动条位置不变；未跑 cargo test，`cargo check --workspace --all-targets` 通过并重建 release。

## 首页列表视图与图标视图组件化（2026-12-25）
- `rows.rs` 的 `compact_row` 与 `tile_row` 从自绘 `div + icon()` 改为 gpui-component `ListItem` + `Icon`：`glyph_for`（详情表/列表/图标共用）改用 `Icon::new(LucideIcon(name))` 渲染；`compact_row` 用 `ListItem` 做行容器（hover 交给组件），`tile_row` 用 `ListItem` 加 `.flex_col()` 做卡片容器；选中态沿用资源管理器蓝色 `.bg(explorer_selection())` + `.secondary_selected(true)`（既禁用组件默认 hover/active 配色，又画选中描边并保持原选中蓝底）；左键/右键/双击/多选/框选/行矩形捕获逻辑保持不变。
- 后台离屏截图确认列表视图（4 列 224px 行）与图标视图（104px 卡片）尺寸、间距、文件图标显示正常；按用户要求未跑 cargo test，`cargo check --workspace --all-targets` 通过并重建 release。

## 首页详情表“位置”列改为“种类”列（2026-12-25）
- 详情表列顺序从 名称/位置/修改时间/大小/操作 改为 名称/修改时间/种类/大小/操作：移除 `EntryRow.location` 与 `location_of`，新增 `EntryRow.kind`（`kind_label` 按 文件夹 / Excel 工作簿 / Markdown / HTML / PDF / 图片 / 文件 本地化显示，`zh-CN 种类 / en Type / ja 種類`）；`HomeSortKey::Location` 改为 `HomeSortKey::Kind`（按种类文本排序），表头/单元格/排序键顺序同步调整。
- 默认列宽改为 340/130/130/90；会话列宽写入新键 `welcome_columns_v2`，旧 `welcome_columns`（名称/位置/修改时间/大小）加载时映射为 名称/修改时间/种类(默认130)/大小，避免顺序错位。
- 同步更新 `welcome_details_uses_gpui_component_table_sort_resize_and_scroll` 的“大小”表头点击坐标与操作列宽度断言；后台离屏截图确认详情表显示 名称/修改时间/种类/大小/操作，种类值显示为“Excel 工作簿”。

## 首页面包屑换 gpui-component 组件（2026-12-25）
- `sidebar.rs::render_crumbs` 的 后退/前进/上一级 从自绘 `div + icon() + hint` 改为 gpui-component `Button`（`ghost().with_size(Size::Small).icon(LucideIcon(...))` + `disabled` + managed `tooltip`）；路径段从自绘 `div + chevron icon` 改为 `Breadcrumb` / `BreadcrumbItem`（非末级可点击跳转，末级 disabled，分隔符由组件绘制），保留原 `mt(8)`、12px 字号和紧凑间距。
- 文件树头部右侧按钮（搜索/刷新/添加根目录/更多/关闭搜索）此前已换为 `Button + LucideIcon + managed tooltip`；头部目前仍为自绘输入框的只有搜索框本体（`TextField`，非按钮）。后台离屏截图确认面包屑三按钮与路径分隔/文字显示正常；未跑 cargo test，`cargo check --workspace --all-targets` 通过并重建 release。

## 最近/收藏列表列排序恢复（2026-12-25，已于下方“取消最近/收藏列排序”撤销）
- 首页面包屑前进按钮图标由 `chevron-right` 改为 `arrow-right`（新增 `arrow-right` 图标别名并加入图标测试列表），与后退的 `arrow-left` 成对；后台截图确认显示为 ← → ↑。
- 最近/收藏列表原先关闭列排序，现在使用独立的 `listed_sort_key: Option<HomeSortKey>` / `listed_sort_desc`：默认 `None` 仍保持“最后打开/最后收藏在最上”，点击表头开始按该列排序（再点切换升降序），文件夹浏览仍用原来的 `home_sort_key`/`home_sort_desc`；两者都不再互相影响。
- 会话新增 `welcome_listed_sort`（`none` 或 `key:asc|desc`）；`TableSyncData`/`WelcomeTableDelegate` 的 `sort_key` 改为 `Option<HomeSortKey>`，表头排序生效于所有列表。
- 后台截图用临时会话验证 `welcome_listed_sort=size:desc`：最近列表按大小降序显示（sample-design.xlsx 363KB 在最前、linked-pic.png 227B 在最后），“大小”表头显示降序箭头，种类列正确显示 Excel ブック / Markdown / HTML / 画像。未跑 cargo test，`cargo check --workspace --all-targets` 通过并重建 release。

## 取消最近/收藏列排序与收藏按钮点击修复（2026-12-25）
- 按用户要求，最近/收藏列表再次关闭列排序：移除 `listed_sort_key`/`listed_sort_desc` 与 `welcome_listed_sort` 持久化，`welcome_sort_by` 只作用于文件夹浏览，`TableSyncData.sortable = !listed`，`entries.rs` 对最近/收藏保持自身顺序（最后打开/最后收藏在最上）；文件夹列排序不变。
- 修复最近列表点击星标收藏后移动鼠标变成框选：详情表操作列的星标/垃圾桶 `Button` 只在 `on_click` 里 `stop_propagation`，MouseDown 仍冒泡到 `welcome-details` 外层触发 `start_welcome_marquee`；现在两个按钮也加 `on_mouse_down(Left, stop_propagation)`（与三个点按钮一致），点击收藏不再启动框选。
- release 已重建；按用户要求未跑 cargo test，`cargo check --workspace --all-targets` 通过。

## 已收藏星标改为实心金色（2026-12-25）
- 详情表行内收藏按钮：已收藏时改用实心星标 `star-filled`（`Assets::load` 将 Lucide `star` 的 `fill="none"` 替换为 `fill="currentColor"`）并着 `theme::favorite_star()`（#F59E0B amber-500；首页是通用视图，不用 SheetLens 的 Excel 绿）；未收藏仍为灰色描边 `star`。后台截图确认已收藏行显示实心星、其余行灰色描边星，release 已重建，临时实例已关闭。

## 文件树搜索框换 gpui-component Input 与主区域横向滚动条修复（2026-12-25）
- `Peekpad.tree_search` 从自绘 `TextField` 换成 gpui-component `InputState`；文件树搜索状态下的头部用 `Input::new(&app.tree_search).with_size(Size::XSmall).prefix(icon("search"))` 渲染，组件自带边框/清空/焦点；`tree_set_searching(true)` 调 `InputState::focus`，`tree_close_search(window, cx)` 调 `InputState::clean` 并清空搜索结果；`InputEvent::Change` 驱动去抖搜索，外层容器 `on_key_down` 处理 Escape 关闭搜索；其他 `tree_search` 焦点/占位符逻辑改用 `Focusable::focus_handle(&*...)` / `set_placeholder`，`tree_search_changed` 改为公开供测试调用；无头测试的 `set_value`/`tree_close_search` 调用同步补 `window` 参数。
- 首页主区域出现多余横向滚动条原因：gpui-component `DataTable` 默认在最后一列后渲染 `render_last_empty_col()`（`w_3` = 12px 空列），而操作列已按视口宽度填满，导致横向内容多 12px；在 `WelcomeTableDelegate` 重写 `render_last_empty_col()` 返回零宽 `div()` 后，截图确认详情表底部横向滚动条消失。
- release 已重建并后台截图确认；按用户要求未跑 cargo test，`cargo check --workspace --all-targets` 通过。

## 文件树行内图标与根目录移除按钮换组件（2026-12-25）
- `file_tree.rs` 行内剩余自绘 `icon()` 全部迁到 gpui-component `Icon`（新增 `row_icon` helper）：错误行 `circle-exclamation`、文件夹/文件图标、输入框搜索前缀；折叠箭头从自绘 `div + icon` 改为 `Button`（`ghost + Size::XSmall`，16x16，`LucideIcon(chevron)`，保留 MouseDown 阻止冒泡和展开逻辑）；根目录移除 `×` 改为 `Button`（ghost xsmall + `LucideIcon("x")`），外层保留 `group_hover("tree-line")` 控制悬停显示，on_click/on_mouse_down 继续阻止冒泡。
- 后台截图确认文件树行图标、折叠箭头、头部按钮显示正常；release 已重建，临时实例已关闭；未跑 cargo test，`cargo check --workspace --all-targets` 通过。

## 首页列表/图标视图补齐行内操作按钮（2026-12-25）
- 抽出共用 `rows::row_action_buttons(index, row, pinned, listed, weak)`：星标（已收藏金黄色实心 `star-filled`、未收藏灰色 `star`）、列表视图/收藏列表的移除（垃圾桶）、更多（`ellipsis` + managed tooltip）统一为 gpui-component ghost xsmall Button，`on_mouse_down(Left)` 均阻止冒泡避免触发行选择/框选；更多菜单仍走现有 `open_welcome_row_menu`（未迁 ContextMenu：全站自定义菜单共用同一套 PopupMenuState，且“更多”按钮需要主动在鼠标位置弹出）。
- 详情表 `render_actions` 改调同一 helper；紧凑列表行右侧显示操作按钮、名称 flex_1 截断；图标视图在名称下方居中显示操作按钮（卡片高度随内容增加）。
- 后台截图确认列表视图每行显示 星标/垃圾桶/更多，图标视图卡片下方显示同样三按钮且布局不溢出；按用户要求未跑 cargo test，`cargo check --workspace --all-targets` 通过并重建 release。

## 首页折叠图标栏按钮换组件（2026-12-25）
- `sidebar.rs` 的 `rail_button`、文件树浮层触发按钮、`welcome_update_button` 从自绘 `div + icon() + hint` 改为 gpui-component `Button`（ghost + `Size::Medium` 32x32，更新按钮 28x28）+ `LucideIcon` + managed tooltip；最近/收藏/Settings 按钮全部加了 tooltip，active 用 `Selectable::selected` 显示选中态；文件树按钮外层保留 on_hover 控制浮层开关。移除 sidebar.rs 中旧 `icon`/`hint` 导入。
- 后台截图（临时会话 `welcome_sidebar=collapsed`）确认图标栏按钮尺寸、选中态、图标与底部设置按钮位置正常；release 已重建，临时实例已关闭；未跑 cargo test，`cargo check --workspace --all-targets` 通过。

## 设置页重做（2026-12-25）
- **布局与分类**：`ui/dialogs/settings.rs` 重写为“左侧导航（搜索设置 + 7 个分类）+ 右侧内容（面包屑标题 + 关闭按钮 + 可滚动分组卡片）”的固定模态面板（840×580，居中，50% 黑遮罩，点遮罩/Esc/关闭按钮退出；保留欢迎页齿轮、侧栏页脚、折叠图标栏与更新入口）。分类只保留只读查看器真实可用的项：
  - 通用：界面语言（`locale`）。
  - 外观：显示状态栏（新会话键 `status_bar`，默认显示）、收起功能区（`ribbon`）、主题只读显示“浅色”（不放假开关）。
  - 首页与文件树：首页显示方式（`welcome_view` + `welcome_view_scale` 5 档 Select）、显示首页侧栏（`welcome_sidebar`）、自动定位当前文件（`tree_auto_locate`，开启时立即定位）、显示文件树面板（`file_tree`）、最近文件与收藏文件计数及“清除”按钮（新增 `clear_recents` / `clear_pinned`，写入 `recent` / `pinned` 会话键）。
  - 电子表格：焦点单元格十字（`focus_cell`）、显示工作表列表（`sheet_list`）、显示工作表标签（`sheet_tabs`）；没有实现的默认项不放占位控件。
  - 更新：自动检查即可（`update_check`）、检查间隔（`update_interval` 1/4/12/24 小时 Select，关闭自动检查时禁用）、自动下载（`update_download`）；版本状态行（检查中/发现新版本/已是最新/未检查/错误 + 当前版本）与检查更新、发现新版本时下载按钮、在 GitHub 查看、刷新发布记录（managed tooltip）；发布记录列表与可展开 ReleaseNotes 样式保留（`opened_release` 仍由 `UpdateState` 管理）。
  - 快捷键：把原快捷键对话框的列表与搜索搬入设置（共享 `shortcuts::render_shortcuts_grid` 与 `shortcut_search`），键帽换 gpui-component `Kbd`；设置页顶部搜索也会同时过滤快捷键；内容超出时右侧显示 gpui-component 垂直滚动条。
  - 关于：版本与简介、开源仓库地址、“去 GitHub 点 Star”。
- **统一排版 token**：`settings.rs` 定义并统一使用页面标题 16/24 semibold、分组标题 12/18 medium muted、行标题 13/20 medium、说明 12/18 muted、控件/按钮 13/20、辅助信息 11/16、徽标 10/14；卡片圆角 12、行内边距 16×10、行间 1px 分隔线、分组间距 20、左侧导航项高 32、控件高 30。去掉了自绘下拉弹层与 `settings_language_open` / `settings_update_interval_open` 临时状态字段。
- **控件组件化**：语言/检查间隔/首页显示方式换 gpui-component `Select`（`SelectState` + `SearchableVec`，自定义项类型 `LocaleOption` / `HoursOption` / `WelcomeViewOption`，`SelectEvent::Confirm` 订阅回写状态，打开设置时按当前会话值同步选中项）；开关换 `Switch`；按钮（检查更新/下载/在 GitHub 查看/刷新发布记录/清除/Star/清除搜索/关闭）换 `Button`（outline/primary/ghost）+ `LucideIcon` + managed tooltip；图标换 `Icon`；设置搜索框与快捷键搜索文案用 `Input`；导航仍为带图标的列表行（精确控制选中底色与 13/20 字号）；搜索支持按标题/说明/关键词过滤行与分类，当前分类无命中时自动显示第一个命中分类并给出无结果空态与“清除搜索”按钮。
- **持久化与 i18n**：`status_bar` 已加入会话读取、写回与 `is_session_key` 三路合并白名单（旧会话缺省时默认显示）；其余设置沿用既有会话键。zh-CN / en / ja 三份 `locales/*.json` 新增设置相关词条，脚本核对 610 个 key 与占位符数量完全一致。
- **验证**：`cargo check --workspace --all-targets` 无警告；关闭运行中实例后 `cargo build --release -p peekpad` 成功。按项目约定未跑 `cargo test`（相关无头测试已同步更新：导航 7 分类坐标、关闭按钮、Select 同步、`status_bar` 会话、新设置测试）。用临时 APPDATA 会话 + 后台最小化 + `ShowWindow(SW_SHOWNOACTIVATE)` 移到屏幕外 `PrintWindow` 截图确认：zh-CN 7 个分类页面、搜索“状态栏”时侧栏只剩“外观”且面包屑/内容只显示匹配行、en/ja 的更新/首页/快捷键页面排版正常、快捷键页可见右侧滚动条、普通启动且会话 `status_bar=hidden` 时底部状态栏确实隐藏。临时截图环境变量钩子与临时文件已删除。
- **未验证/限制**：Select 弹层的实际展开/点击路径未在截图中操作验证（无输入自动化；依赖 gpui-component Select 的 Confirm 事件订阅），无头测试按约定未运行；“自动下载更新”仍只保存偏好，不实际后台下载（沿用既有缺口）。

## 外观 › 字体与字号设置（2026-12-25）
- 外观页新增“字体”分组（置于“界面”分组之前）：
  - **字体**（`settings.font`）：gpui-component 可搜索 `Select`（`SelectState<SearchableVec<FontOption>>`，`searchable(true)` + `search_placeholder`“搜索字体”），选项为“系统默认”+ 系统已安装字体（复用 `ui::shell::list_fonts` 与功能区字体候选）；选择后立即应用到 Peekpad 根节点 `theme::ui_font()` 与 gpui-component `Theme.font_family`（含工具提示/下拉弹层/文件树等），并写入会话 `ui_font`（`system` 或字体族名）。
  - **字号**（`settings.fontSize`）：gpui-component ghost 图标按钮 `−` / `+` + 当前数值的步进器（11–16，默认 13，按钮带 managed tooltip“减小字号/增大字号”并在边界禁用）；写入会话 `ui_font_size`。
  - 字重仍由原有界面层级（normal/medium/semibold）决定，未提供全局字重开关。
- **实际生效范围**：`theme.rs` 新增线程内界面偏好（`set_ui_font_family` / `set_ui_font_size` / `ui_font` / `ui_scale` / `ui_px`）；`Peekpad::render` 在偏好变化时把 `Theme.font_family` 与 `Theme.font_size = 16 * ui_scale`（`rem` 基准，gpui-component 的字号/间距/控件高度随之缩放）同步到 gpui-component 并刷新窗口；界面字号以 13 为 1.0，按 `字号 / 13` 等比缩放根节点默认字号、`TextTokens`（`type_xs/type_sm`）、设置页全部字号/行高 token、UI 中约 100 处显式 `text_size`/`line_height`（`theme::ui_px`）、首页文件行密度与行高、欢迎侧栏文件树高度、快捷键键帽与键位列宽；工作簿单元格/批注/批注预览/单元格只读文字层等文档内容字体保持不动。
- **会话与 i18n**：`ui_font`、`ui_font_size` 加入会话读取、写回与三路合并白名单（旧会话缺省为系统默认字体 + 字号 13，旧外观不变）；zh-CN / en / ja 新增“字体/字号/系统默认/搜索字体/减小字号/增大字号”等 9 个词条（共 610 个 key，占位符数量一致）；字体范围之外/非法值读取时夹回 11–16。
- **验证**：`cargo check --workspace --all-targets` 无警告；`cargo build --release -p peekpad` 成功。离屏截图确认：外观页默认 13、11、16 与 Arial + 15 四组（字体选择与字号数值同步、文字整体等比缩放、字体分组布局正常），en/ja 外观页文案单行显示不挤压，首页与工作簿在字号 16 下侧栏/功能区/标签/状态栏无裁切，快捷键页字号 16 下键位列宽随缩放且按钮/滚动条正常；临时 APPDATA 会话启动 `ui_font_size=11` 时修复了欢迎侧栏文件树高度公式导致的多余滚动条。无头测试同步补充字体/字号会话持久化与 Select 同步断言；按约定未运行 `cargo test`，字体下拉弹层的实际展开/搜索未做输入自动化验证。

## 字体统一方案 A 与正文 13 排版（2026-12-25）
- **根因**：默认 `.SystemUIFont` 在 ja-JP Windows 上解析为 Yu Gothic UI，而它缺少约 123 个简体中文字符（时、树、显、设、选、键、页等），DirectWrite 只能逐字回退到中文字体，再加上各区域 11/12/13/14 与 400/500/600 混用，导致侧栏/工具栏/面包屑/文件树/详情表看起来像用了不同字体。
- **方案 A（按界面语言选默认字体 + 显式回退链）**：
  - `theme.rs` 新增 `resolved_ui_font_family()` / `resolved_ui_font_fallbacks()`：未选择自定义字体时按界面语言取第一个已安装字体——zh-CN → `Microsoft YaHei UI`（覆盖简体中文 + 日文假名/汉字），ja → `Yu Gothic UI`，en → `Segoe UI`；`ui_font()` 携带 `FontFallbacks`（zh: YaHei UI → Yu Gothic UI → Segoe UI；ja: Yu Gothic UI → YaHei UI → Segoe UI；en: Segoe UI → YaHei UI → Yu Gothic UI），用户选自定义字体时同样附带当前语言的 CJK 回退链。
  - `app.rs::apply_ui_preferences` 将解析后的主字体写入 gpui-component `Theme.font_family`（供 Root 浮层/弹层/提示）并把界面语言加入应用键，切换语言时默认字体随之更新；`Peekpad::new` 把字体列表传给 `theme::set_ui_font_available` 用于候选过滤与回退过滤。
  - 设置 › 外观 › 字体 的默认项文案由“系统默认”改为“跟随界面语言 / Match interface language / 表示言語に合わせる”，说明改为“默认跟随界面语言，缺字自动回退”；会话键 `ui_font`（`system` = 自动）与 `ui_font_size` 不变。
  - `ui/shell.rs::list_fonts` 修复注册表合并项解析：把 `Microsoft YaHei & Microsoft YaHei UI`、`Yu Gothic Bold & Yu Gothic UI Semibold & Yu Gothic UI Bold` 等按 `&` 拆成各自族名再剥字重后缀，避免字体列表出现合并串、并确保默认字体名可被识别与选择（功能区字体下拉同样受益）。
- **正文 13 统一排版**：`theme.rs` 新增 `BODY_SIZE/LINE = 13/20`、`SECONDARY_SIZE/LINE = 12/18`、`AUX_SIZE/LINE = 11/16` 与 `TextTokens::{ui_body, ui_secondary, ui_aux}`，根节点默认字号由 12 改为正文 13；设置页 token 改为引用同一组常量。各区域统一：
  - 欢迎侧栏：品牌“Peekpad”13/20 semibold；最近/收藏菜单 13/20 regular（`SidebarMenuItem::label_style` 覆盖 gpui-component 的 14px 与 active 加粗，选中只保留底色）；计数 11/16；页脚用户名 13/20。
  - 首页工具栏：分类 TabBar 通过子元素统一为 13/20（覆盖 `text_sm` 14）；搜索框 `Input` 13/20；打开文件按钮文案 13/20；空态文字 13/20。
  - 面包屑：次要档 12/18；导航按钮图标不变。
  - 文件树：行文字 13/20（搜索文件行 12/18），选中/当前行去掉 Medium 只保留蓝底/浅灰底与前景色；“文件树”标题 11/16 medium。
  - 详情表：表头 12/18 medium，内容单元格 13/20（图标视图档位密度逻辑保留）。
  - 列表/图标视图：紧凑列表 13/20；状态栏、文件标签栏/首页标签、打开文件列表、自绘输入框（TextField，含快捷键搜索/筛选/名称框）、快捷键列表标签统一 13/20；选中/激活标签去掉加粗，仅标题/品牌使用 Medium/Semibold。
- **验证**：`cargo check --workspace --all-targets` 无警告；`cargo build --release -p peekpad` 成功。用合成中/日/英混排目录（复制 `sample/feature-tour.xlsx` 并生成「2026_見本資料」「ER図.xlsx」「設定ファイル_例.xlsx」等假目录名，验证后删除）离屏截图确认：zh-CN 下侧栏/工具栏/面包屑/文件树/详情表/状态栏统一为 Microsoft YaHei UI（含日文文件名），ja 下统一为 Yu Gothic UI，en 下英文为 Segoe UI、CJK 文件名走统一回退字体，三语言不再出现逐字混排；外观页字体项显示“跟随界面语言”。临时预览钩子与临时文件已清理；按约定未运行 `cargo test`，字体下拉弹层未实机展开。限制：用户自选拉丁字体时 Root 浮层（tooltip/Select 弹层）只吃 `Theme.font_family` 不带 `FontFallbacks`，默认“跟随界面语言”不受影响。

## 形状锚点单一模型重构（2026-12-30）
- **根因**：解析器把 OOXML 锚点的 EMU 尺寸换算成「单元格 + 偏移」时只能用近似列宽（`chars * 7 + 5`），前端/画布又用实测列宽（按字体数字宽 MDW）还原为像素；两边不是一套数，跨列边界的 `oneCellAnchor` / `absoluteAnchor` 和 `grpSp` 组合内形状会被拉伸（同类问题第三次出现）。
- **模型**：`Shape.anchor` 改为 `Anchor` 三选一——`TwoCell`（两角单元格 + 偏移）、`OneCell`（单元格 + 偏移 + `ext` 像素）、`Absolute`（`pos` 像素 + `ext` 像素）；组合内形状的 `anchor` 是组合的锚点，`GroupFrame` 只保留 `fx/fy/fw/fh` 相对比例，删除 `fromCol/toCol/size/anchorSize` 等字段。
- **解析器**：`drawing::parse` / `parse_with_theme` 不再接 `Grid`、不接触列宽；删除 `resolve_box` 等把 EMU 反推为单元格的逻辑；`drawing_link` 只用 `Grid::reach` 撑开 `layout.cols/rows`。
- **渲染端**：`views/excel/shapes.rs` 的 `shape_doc_box` 与 `paint_shapes` 用自己实测的 `col_offsets/row_offsets` 解析锚点；`absoluteAnchor` 直接以 `col_x(0)/row_y(0)` + 像素坐标定位，按窗格滚动/冻结裁剪；`Grid` 不再参与任何画出来的几何。
- **验证**：`cargo check -p peekpad --all-targets` 无警告；`cargo test -p peekpad-excel --lib drawing::` 31 通过（含 `anchors_a_sized_shape_to_its_cell_and_ext`、`an_absolute_anchor_carries_pixels_from_the_sheet_origin`、`a_two_cell_anchor_is_its_two_cells`、`a_grouped_shape_carries_the_groups_sized_anchor`、`a_nested_group_keeps_the_outer_sized_anchor` 及 `Grid::reach` 三条）。用 `dump_drawings` 忽略测试读取本机一份 17 张图片（全部为 `oneCellAnchor` + `grpSp`）的工作簿，解析结果为精确 `OneCell`（如 1202×801）；按 UI 实测列宽（col A=24px）与行偏移计算，其位置与 Excel COM 一致（如 1202×801 @ 24,2058）。未运行 `cargo test --workspace` 与 `cargo build --release`（按项目约定），未对该工作簿做实机目视截图。

## 首页“全部”列出全部文件（2026-12-31）
- **变更**：首页文件夹浏览（`home::entries::collect_entries`）与文件树（`home::tree::list_tree_directory`）不再按扩展名过滤，目录内的文件夹与文件全部列出；删除 `is_home_file`。分类 tab（表格/Markdown/HTML）仍按扩展名过滤，PDF/图片/文本/二进制只在“全部”下出现，种类列沿用 `kind_label`（工作簿/Markdown/HTML/PDF/图片/文件），点击后走 `peekpad-core` 的格式识别（文本、PDF、图片、未知二进制十六进制预览）。
- **搜索口径统一**：文件夹内递归搜索（`walk_entries`）与文件树搜索（`walk_for_files`）由“只命中工作簿扩展名”改为命中名称包含关键字的任意文件，与列表口径一致；隐藏文件（`.notes.md` 等）现在也能搜到，但隐藏目录（`.git` 等）不递归，避免占满搜索预算；预算/深度/结果条数上限不变。
- **测试**：`welcome_markdown_category_filters_home_rows` 改为断言 `.txt` 出现在“全部”，并新增文件夹内搜索 `note` 命中 `note.txt` 与 `notes.md`；`tree_search_finds_files_under_roots_with_relative_folder` 改为断言 `.txt` 可被文件树搜索命中。
- **未验证**：本次未执行 `cargo check` / `cargo test`——当前环境 rustc 上限 1.94.1，而 `Cargo.lock` 中 `oo7@0.7.3` 要求 rustc 1.95（1.95 尚未发布到 rustup 镜像），且项目目标平台为 Windows；需在 Windows 开发机复核编译与上述无头测试。打开 PDF/图片/文本等“非三类”文件的实机点击路径亦未目视验证。
