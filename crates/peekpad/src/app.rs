use std::cell::Cell as StdCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, DispatchPhase, ExternalPaths,
    FocusHandle, FontWeight, KeyBinding, KeyDownEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathPromptOptions, Pixels, Point, Render,
    ScrollEvent, Task, TitlebarOptions, Window, CursorStyle, WindowBounds, WindowHandle,
    WindowOptions, actions, canvas, div, point, prelude::*, px, relative, rgb, size,
    transparent_black,
};

actions!(peekpad, [GridTabForward, GridTabBackward]);
use peekpad_core::Document;
use peekpad_core::excel::{Hit, Matcher};

use crate::i18n::{t, t_fmt};
use crate::theme;
use crate::ui;
use crate::ui::icons::icon;
use crate::home::tree::{TreeSearchHit, TreeNode};
use crate::ui::text_field::{TextField, TextFieldEvent};
use crate::views::excel::{self, ExcelState, Selection, SelectionKind, SessionSnapshot};
use crate::views::image::{self, ImageState};
use crate::views::pdf::{self, PdfState};
use crate::views::text as text_views;
use gpui_component::input::{InputEvent, InputState};
use gpui_component::select::{SelectEvent, SelectState, SearchableVec};
use gpui_component::table::{TableEvent, TableState};
use gpui_component::IndexPath;
use crate::ui::pages::welcome::WelcomeTableDelegate;

pub use crate::ui::menus::palette::{PaletteKind, PalettePopup};
pub use crate::ui::menus::grid::{GridMenuState, MenuTarget};
pub use crate::ui::dialogs::filter_popup::FilterPopup;
pub use crate::ui::menus::mini_toolbar::MiniToolbarState;
pub use crate::ui::dialogs::settings::{
    FontOption, HoursOption, LocaleOption, SettingsSection, WelcomeViewOption,
};
pub use crate::ui::dialogs::value_list::ValueListPopup;

pub const APP_NAME: &str = "Peekpad";

/// 新窗口的默认尺寸（同 SheetLens WINDOW_WIDTH / WINDOW_HEIGHT）。
pub const WINDOW_WIDTH: f32 = 1400.0;
pub const WINDOW_HEIGHT: f32 = 900.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RibbonTab {
    Home,
    Insert,
    Draw,
    PageLayout,
    Formulas,
    Data,
    Review,
    View,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Sheets,
    Notes,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WelcomeList {
    Recent,
    Pinned,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WelcomeCategory {
    All,
    Sheets,
    Markdown,
    Html,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WelcomeView {
    Details,
    List,
    Tiles,
}

/// 首页详情表排序键。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HomeSortKey {
    Name,
    Modified,
    Kind,
    Size,
}

/// 可拖拽宽度的面板类型。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PanelKind {
    SheetSidebar,
    FileTree,
    Find,
    /// 标签行右端工作表横向滚动条左侧的拖拽手柄（对应 SheetLens sheetBar）。
    SheetBar,
}

#[derive(Clone)]
pub struct PanelResizeDrag {
    pub kind: PanelKind,
    pub start_x: f32,
    pub start_width: f32,
    pub limit: f32,
}

#[derive(Clone)]
pub struct WelcomeMarquee {
    pub start_x: f32,
    pub start_y: f32,
    pub cur_x: f32,
    pub cur_y: f32,
    pub additive: bool,
    pub base: std::collections::HashSet<PathBuf>,
    pub moved: bool,
}

/// 查找面板的搜索范围：当前工作表 / 整个工作簿。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FindScope {
    Sheet,
    Workbook,
}

pub struct OpenDoc {
    pub path: PathBuf,
    pub name: String,
    pub doc: Document,
    pub excel: Option<ExcelState>,
    pub pdf: Option<PdfState>,
    pub image: Option<ImageState>,
}

/// 正在拖拽的形状：下标、指针起点、起始偏移与工作表名。
#[derive(Clone)]
pub struct ShapeDragState {
    pub index: usize,
    pub sheet: String,
    pub start_x: f32,
    pub start_y: f32,
    pub start_offset: (f64, f64),
}

/// 拆分窗格滚动条可拖拽的四个滚动带。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SplitScrollBand {
    VTop,
    VBottom,
    HLeft,
    HRight,
}

/// 正在拖动的拆分滚动条：滚动带、按下滑块内的偏移、轨道起点/长度（网格局部像素）与
/// 滚动范围。按下时记下轨道几何，拖动全程用它换算，保证与画出来的滚动条一致
/// （标签行拆分横条的视觉宽度和 `split_hbars` 的几何不完全相同）。
#[derive(Clone, Copy)]
pub struct SplitScrollDrag {
    pub band: SplitScrollBand,
    pub grab: f32,
    pub track_start: f32,
    pub track_len: f32,
    pub max_scroll: f64,
    pub view_doc: f64,
    pub content: f64,
}

/// 正在拖拽调整的列宽/行高。`start_scroll_*` 是按下时的滚动位置：拖动中视图滚动也会
/// 计入指针位移，边界才能跟着指针走（同 SheetLens 拖拽列宽/行高的边缘自动滚动）。
#[derive(Clone)]
pub struct ResizeDrag {
    pub col: bool,
    pub index: u32,
    pub start: f32,
    pub start_size: f64,
    pub sheet: String,
    pub start_scroll_x: f64,
    pub start_scroll_y: f64,
}

/// 拖拽尺寸时贯穿网格的黑线 + 宽度/高度读数框。
#[derive(Clone, Copy)]
pub struct ResizeGuide {
    pub col: bool,
    pub at: f32,
    pub from: f32,
    pub to: f32,
    pub size: f64,
    pub x: f32,
    pub y: f32,
}

/// 撤销/重做栈的一步：所属工作簿路径 + 编辑状态快照。
#[derive(Clone)]
pub struct UndoStep {
    pub path: PathBuf,
    pub snapshot: SessionSnapshot,
}

pub struct Peekpad {
    pub focus_handle: FocusHandle,
    /// 本窗口的 GPUI WindowId：共享工作簿 Store 用它记录所有权（对应 SheetLens 窗口 label）。
    pub window_id: gpui::WindowId,
    pub docs: Vec<OpenDoc>,
    pub active: Option<usize>,
    pub ribbon_tab: RibbonTab,
    pub sidebar_tab: SidebarTab,
    pub error: Option<String>,
    /// 底部短暂通知：(文本, 是否错误)。复制成功/失败、打开失败等轻提示。
    pub toast: Option<(String, bool)>,
    pub toast_gen: u64,
    // 查找面板
    pub find_open: bool,
    pub find_input: gpui::Entity<TextField>,
    pub find_hits: Vec<Hit>,
    pub find_index: Option<usize>,
    pub find_scope: FindScope,
    pub find_case_sensitive: bool,
    pub find_whole_cell: bool,
    pub find_regex: bool,
    /// 本会话搜过的关键词（最新在前，最多 8 条，同 SheetLens SearchPanel recentQueries）。
    pub find_history: Vec<String>,
    pub find_history_open: bool,
    // 定位对话框
    pub goto_open: bool,
    pub goto_input: gpui::Entity<TextField>,
    pub goto_error: Option<String>,
    /// 公式栏名称框（可输入引用跳转：A1 / A1:B2 / 3:5 / B:D / Sheet1!A1）。
    pub formula_name_input: gpui::Entity<TextField>,
    pub formula_name_editing: bool,
    /// 上一帧的选区引用：变化时收起展开的公式栏值区（同 SheetLens FormulaBar）。
    formula_last_reference: String,
    // 关闭输入框后把键盘焦点还给主视图
    pub(crate) refocus_pending: bool,
    // 滚动条拖动状态（抓住滑块时的偏移量）与横向滚动条的窗口坐标/宽度
    pub vscroll_grab: Option<f64>,
    pub hscroll_grab: Option<f64>,
    pub hbar_geom: Rc<StdCell<(f32, f32)>>,
    /// 状态栏缩放滑块轨道矩形：(left, top, width, height)。
    pub zoom_track_rect: Rc<StdCell<(f32, f32, f32, f32)>>,
    // 会话状态（最近/收藏文件、欢迎页与功能区偏好）；正式启动时读写 %APPDATA%\peekpad\session.txt
    pub recents: Vec<PathBuf>,
    pub pinned_files: Vec<PathBuf>,
    pub welcome_search: gpui::Entity<InputState>,
    /// 首页详情视图表格状态（gpui-component TableState）。
    pub welcome_table: gpui::Entity<TableState<WelcomeTableDelegate>>,
    pub welcome_list: WelcomeList,
    pub welcome_category: WelcomeCategory,
    pub welcome_view: WelcomeView,
    pub welcome_folder: Option<PathBuf>,
    pub welcome_selected: Option<PathBuf>,
    /// 首页多选集合与 Shift 锚点、当前可见行顺序（Shift 范围选择用）。
    pub welcome_multi: std::collections::HashSet<PathBuf>,
    pub welcome_anchor: Option<PathBuf>,
    pub welcome_visible_paths: std::cell::RefCell<Vec<PathBuf>>,
    /// 双击多选行时：第一次点击收起的多选集合，供第二次点击恢复并打开全部所选。
    pub welcome_collapsed: Option<(PathBuf, std::collections::HashSet<PathBuf>)>,
    /// 文件标签条布局输入（标签数、视口宽度、树面板开关/宽度），变化后补一帧刷新溢出按钮。
    pub file_tabs_layout_key: std::cell::Cell<(usize, i32, bool, i32)>,
    /// 首页文件夹浏览历史（后退/前进）。
    pub welcome_trail: Vec<PathBuf>,
    pub welcome_trail_at: usize,
    /// 首页排序、列宽、视图尺寸档位与视图菜单开关。
    pub home_sort_key: HomeSortKey,
    pub home_sort_desc: bool,
    pub welcome_columns: [f32; 4],
    pub welcome_scale: u8,
    pub welcome_view_menu_open: bool,
    /// 折叠图标栏悬停弹出的浮层文件树（SheetLens WelcomeSidebar Popover）与延时关闭代次。
    pub welcome_rail_tree_open: bool,
    pub welcome_rail_tree_gen: u64,
    /// 首页框选状态、可见行矩形与拖动面板宽度状态。
    pub welcome_marquee: Option<WelcomeMarquee>,
    pub welcome_row_rects:
        Rc<std::cell::RefCell<Vec<(PathBuf, f32, f32, f32, f32)>>>,
    pub welcome_entries_error: std::cell::Cell<bool>,
    pub panel_resize_drag: Option<PanelResizeDrag>,
    pub welcome_sidebar_width: f32,
    pub sheet_sidebar_width: f32,
    pub file_tree_width: f32,
    pub find_width: f32,
    /// 工作表横向滚动条宽度（None = 默认占标签行 1/3，同 SheetLens sheetBarWidth）。
    pub sheet_bar_width: Option<f32>,
    /// 文件树自动定位当前工作簿（SheetLens treeAutoLocate）。
    pub tree_auto_locate: bool,
    pub welcome_sidebar_collapsed: bool,
    pub ribbon_collapsed: bool,
    /// 工作表侧栏 / 工作表标签条是否显示（View 选项卡的“侧栏”“工作表标签”开关）。
    pub show_sheet_list: bool,
    pub show_sheet_tabs: bool,
    /// 窗口底部状态栏是否显示（设置 › 外观）。
    pub show_status_bar: bool,
    /// View 选项卡“焦点单元格”：给活动格所在行列铺淡绿十字（默认开，同 SheetLens）。
    pub focus_cell: bool,
    /// 填充颜色（审查标记）与字体颜色按钮当前持有的颜色（同 SheetLens 持久化偏好）。
    pub mark_color: String,
    pub font_color: String,
    pub recent_colors: Vec<String>,
    pub palette: Option<PalettePopup>,
    pub filter_popup: Option<FilterPopup>,
    pub filter_search: gpui::Entity<TextField>,
    /// 网格右键菜单、迷你工具栏与批注预览。
    pub context_menu: Option<GridMenuState>,
    pub note_preview: Option<(String, u32, u32)>,
    /// 指针悬停的单元格（用于批注/截断文本提示延迟与去重）。
    pub hover_cell: Option<(String, u32, u32)>,
    pub hover_tip: Option<excel::HoverTip>,
    pub hover_gen: u64,
    /// 列宽/行高拖拽状态与参考线读数。
    pub resize_drag: Option<ResizeDrag>,
    pub resize_guide: Option<ResizeGuide>,
    /// 拖拽拆分隔线：Some(true) 竖线（x 轴），Some(false) 横线（y 轴）。
    pub split_drag_axis: Option<bool>,
    /// 拖拽拆分窗格滚动条的状态（滚动带、滑块偏移与按下时的轨道几何）。
    pub split_scroll_drag: Option<SplitScrollDrag>,
    /// 标签行布局键（拆分线位置、标签条最大滚动量），变化后补一帧刷新省略号/箭头状态。
    pub sheet_tabs_layout_key: StdCell<(i64, i64)>,
    /// 拖拽形状移动状态。
    pub shape_drag: Option<ShapeDragState>,
    /// 侧栏固定工作表拖动排序：(表名, 按下 y) 与固定行矩形。
    pub pinned_sheet_drag: Option<(String, f32)>,
    pub pinned_sheet_rects:
        Rc<std::cell::RefCell<Vec<(String, f32, f32, f32, f32)>>>,
    pub mini_toolbar: Option<MiniToolbarState>,
    pub font_menu_open: bool,
    pub mini_size_input: gpui::Entity<TextField>,
    /// 功能区字体下拉菜单（锚点坐标）、字号输入框与系统字体族候选。
    pub ribbon_font_menu: Option<(f32, f32)>,
    pub ribbon_size_input: gpui::Entity<TextField>,
    pub font_families: Vec<String>,
    /// 只读单元格文字层（CellEditor）状态与输入框实体。
    pub cell_editor: Option<crate::ui::dialogs::cell_editor::CellEditorState>,
    pub cell_editor_input: gpui::Entity<TextField>,
    /// 关闭只读文字层前暂存的选区（path, sheet, row, col, 字节范围），供字体颜色沿用。
    pub cell_editor_kept_selection:
        Option<(PathBuf, String, u32, u32, std::ops::Range<usize>)>,
    /// 双击刚在本轮鼠标事件里打开文字层：根节点不要抢走焦点或关闭它。
    pub(crate) cell_editor_opened_by_click: bool,
    /// 打开文字层后下一帧把焦点放回只读输入框（同 SheetLens 延迟聚焦，避免被鼠标事件冒泡抢走）。
    pub(crate) cell_editor_focus_pending: bool,
    /// 最近一帧只读文字层的实际边框与底色快照（供无头测试断言）。
    pub cell_editor_box: Rc<StdCell<Option<crate::ui::dialogs::cell_editor::CellEditorBox>>>,
    /// 列表验证下拉。
    pub value_list: Option<ValueListPopup>,
    /// 设置对话框状态：当前分区、侧栏搜索框与 gpui-component Select 实体。
    pub settings_open: bool,
    pub settings_section: SettingsSection,
    pub settings_search: gpui::Entity<InputState>,
    pub settings_language_select: gpui::Entity<SelectState<SearchableVec<LocaleOption>>>,
    pub settings_font_select: gpui::Entity<SelectState<SearchableVec<FontOption>>>,
    pub settings_update_interval_select: gpui::Entity<SelectState<SearchableVec<HoursOption>>>,
    pub settings_welcome_view_select: gpui::Entity<SelectState<SearchableVec<WelcomeViewOption>>>,
    /// 打开设置时清空上一次的搜索词（InputState 清空需要 window，放到渲染阶段执行）。
    pub(crate) settings_search_reset: bool,
    /// 界面字体（None = 系统默认）与界面字号（11–16，默认 13），随会话持久化。
    pub ui_font_family: Option<String>,
    pub ui_font_size: u32,
    /// 已应用到全局 Theme / theme 模块的界面字体、字号与界面语言，变化时同步一次。
    ui_font_applied: Option<(Option<String>, u32, crate::i18n::Locale)>,
    pub update_prefs: crate::update::UpdatePreferences,
    pub update_state: crate::update::UpdateState,
    /// 快捷键参考对话框与搜索框。
    pub shortcuts_open: bool,
    pub shortcut_search: gpui::Entity<TextField>,
    /// 工作簿旁的文件树面板（SheetLens treeShown）。
    pub show_file_tree: bool,
    /// 界面语言（简体中文 / English / 日本語），随会话持久化。
    pub locale: crate::i18n::Locale,
    placeholders_locale: crate::i18n::Locale,
    /// 通用右键菜单（文件标签 / 工作表标签 / 文件树 / 首页文件行）与子菜单。
    pub popup_menu: Option<crate::ui::menus::popup::PopupMenuState>,
    /// 标签条翻页箭头右键的“工作表列表”菜单及其筛选框。
    pub sheet_list_menu: Option<crate::ui::menus::sheet::SheetListMenuState>,
    pub sheet_list_filter: gpui::Entity<TextField>,
    /// “取消隐藏工作表”对话框及其筛选框。
    pub unhide_dialog: Option<crate::ui::menus::sheet::UnhideDialogState>,
    pub unhide_filter: gpui::Entity<TextField>,
    /// 工作表标签拖动排序状态与每帧记录下来的标签矩形。
    pub sheet_tab_drag: Option<crate::ui::panels::sheet_tabs::SheetTabDragState>,
    pub sheet_tab_rects:
        Rc<std::cell::RefCell<Vec<(String, f32, f32, f32, f32)>>>,
    /// 工作表标签条横向滚动句柄、可视区域矩形与上次活动表（用于自动滚入视野）。
    pub sheet_tab_scroll: gpui::ScrollHandle,
    pub sheet_tab_viewport_rect: Rc<StdCell<(f32, f32, f32, f32)>>,
    pub last_tab_sheet: std::cell::RefCell<Option<String>>,
    /// 双击工作表标签打开的只读名称框。
    pub sheet_name_editing: Option<String>,
    pub sheet_name_input: gpui::Entity<TextField>,
    /// 文件标签条横向滚动句柄与“已打开的文件”下拉开关。
    pub file_tabs_scroll: gpui::ScrollHandle,
    pub last_file_tab: std::cell::RefCell<Option<PathBuf>>,
    pub file_list_open: bool,
    /// 拖拽文件标签的独立置顶幽灵小窗（SheetLens ghost.ts）当前在全局记录里
    /// （`ui::ghost::DragGhostWindow`）；这里是拖拽代次：松手后才建好的幽灵窗按代次立即关掉。
    pub(crate) file_drag_gen: u64,
    /// 文件标签拖动排序状态、标签与标签条的每帧矩形（拖动出标签条可撕成新窗口）。
    pub file_tab_drag: Option<crate::ui::panels::file_tabs::FileTabDragState>,
    pub file_tab_rects:
        Rc<std::cell::RefCell<Vec<(std::path::PathBuf, f32, f32, f32, f32)>>>,
    pub file_tabs_strip_rect: Rc<std::cell::RefCell<Option<(f32, f32, f32, f32)>>>,
    /// 文件树根目录重命名（会话别名）状态。
    pub tree_renaming: Option<PathBuf>,
    pub tree_rename_input: gpui::Entity<TextField>,
    pub tree_names: std::collections::HashMap<String, String>,
    /// 左侧工作表列表的固定工作表（按工作簿路径，会话持久化）。
    pub sheet_pins: std::collections::HashMap<String, Vec<String>>,
    /// 会话编辑的撤销/重做栈（SheetLens useUndo）。
    pub undo_stack: Vec<UndoStep>,
    pub redo_stack: Vec<UndoStep>,
    /// 拖选到视口边缘时的自动滚动：最近一次拖选指针位置（窗口坐标）、循环代次与是否在跑
    /// （同 SheetLens useGridPointer `runAutoScroll`）。
    pub(crate) drag_pointer: Option<(f32, f32)>,
    pub(crate) drag_scroll_gen: u64,
    pub(crate) drag_scroll_running: bool,
    /// 拖拽列宽/行高到视口边缘时的自动滚动（同 SheetLens resize 边缘滚动）。
    pub(crate) resize_pointer: Option<(f32, f32)>,
    pub(crate) resize_scroll_gen: u64,
    pub(crate) resize_scroll_running: bool,
    /// 公式栏值区是否展开（长文本/多行）。
    pub formula_expanded: bool,
    /// 侧栏工作表筛选框。
    pub sheet_filter: gpui::Entity<TextField>,
    // 首页文件树：根目录、已展开的文件夹、树内搜索
    pub tree_roots: Vec<PathBuf>,
    pub tree_expanded: std::collections::HashSet<PathBuf>,
    pub tree_search: gpui::Entity<InputState>,
    pub tree_searching: bool,
    /// gpui-component TreeState（文件树虚拟列表与滚动状态）及其滚动句柄。
    pub tree_state: gpui::Entity<gpui_component::tree::TreeState>,
    pub tree_scroll: gpui::UniformListScrollHandle,
    /// 上次同步给 TreeState 的行结构哈希，避免重复 set_items。
    pub tree_sync_hash: std::cell::Cell<u64>,
    pub tree_locate_pending: std::cell::Cell<bool>,
    /// 文件树每个文件夹的异步读取状态（同 SheetLens FileTree 的 nodes）。
    pub tree_nodes: std::cell::RefCell<std::collections::HashMap<PathBuf, TreeNode>>,
    /// 文件树搜索命中（后台扫描后落地）、扫描中标记、去抖代次与折叠的搜索结果文件夹。
    pub tree_search_results: Vec<TreeSearchHit>,
    pub tree_search_busy: bool,
    tree_search_gen: u64,
    pub tree_search_folded: std::collections::HashSet<PathBuf>,
    tree_search_searched: String,
    session_path: Option<PathBuf>,
    /// 会话持久化基线：加载/上次保存时的会话条目，用于多窗口共用会话文件时的三路合并。
    session_base: Vec<(String, String)>,
    _subscriptions: Vec<gpui::Subscription>,
}


impl Peekpad {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        crate::store::ensure_store(cx);
        crate::ui::ghost::ensure_ghost(cx);
        let window_id = window.window_handle().window_id();
        let initial_locale = crate::i18n::Locale::system();
        crate::i18n::set_locale(initial_locale);
        let find_input =
            cx.new(|cx| TextField::new(t("search.placeholder"), cx).with_trailing_pad(24.0));
        let goto_input = cx.new(|cx| TextField::new(t("formulaBar.referencePlaceholder"), cx));
        let formula_name_input =
            cx.new(|cx| TextField::new(t("formulaBar.referencePlaceholder"), cx).frameless());
        let welcome_search = cx.new(|cx| InputState::new(window, cx).placeholder(t("welcome.searchFiles")));
        let weak_self = cx.entity().downgrade();
        let welcome_table = cx.new(|cx| {
            TableState::new(WelcomeTableDelegate::new(weak_self), window, cx)
                .row_selectable(false)
                .cell_selectable(false)
                .col_selectable(false)
                .sortable(true)
                .col_movable(false)
                .col_resizable(true)
        });
        let tree_state = cx.new(|cx| gpui_component::tree::TreeState::new(cx));
        let tree_scroll = tree_state.read(cx).scroll_handle().clone();
        let tree_search =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("tree.search")));
        let settings_search =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("settings.searchPlaceholder")));
        let settings_language_select = cx.new(|cx| {
            let items: Vec<LocaleOption> = crate::i18n::LOCALES
                .iter()
                .map(|&locale| LocaleOption(locale))
                .collect();
            let selected = crate::i18n::LOCALES
                .iter()
                .position(|locale| *locale == initial_locale)
                .unwrap_or(0);
            SelectState::new(
                SearchableVec::new(items),
                Some(IndexPath::new(selected)),
                window,
                cx,
            )
        });
        let settings_update_interval_select = cx.new(|cx| {
            let items: Vec<HoursOption> = crate::update::UPDATE_INTERVAL_HOURS
                .iter()
                .map(|&hours| HoursOption(hours))
                .collect();
            let selected = crate::update::UPDATE_INTERVAL_HOURS
                .iter()
                .position(|&hours| hours == crate::update::DEFAULT_UPDATE_INTERVAL_HOURS)
                .unwrap_or(0);
            SelectState::new(
                SearchableVec::new(items),
                Some(IndexPath::new(selected)),
                window,
                cx,
            )
        });
        let settings_welcome_view_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(WelcomeViewOption::all()),
                Some(IndexPath::new(0)),
                window,
                cx,
            )
        });
        let sheet_filter = cx.new(|cx| TextField::new(t("sheets.filter"), cx).frameless());
        let mini_size_input = cx.new(|cx| TextField::new("", cx).mini_box());
        let ribbon_size_input = cx.new(|cx| TextField::new("", cx).frameless());
        let mut font_families = crate::ui::shell::list_fonts();
        for fallback in crate::ui::menus::mini_toolbar::FONT_FAMILIES {
            if !font_families
                .iter()
                .any(|name| name.eq_ignore_ascii_case(fallback))
            {
                font_families.push(fallback.to_owned());
            }
        }
        font_families.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
        font_families.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        crate::theme::set_ui_font_available(&font_families);
        let settings_font_select = cx.new(|cx| {
            let mut items = vec![FontOption(None)];
            items.extend(
                font_families
                    .iter()
                    .map(|name| FontOption(Some(name.clone()))),
            );
            SelectState::new(SearchableVec::new(items), Some(IndexPath::new(0)), window, cx)
                .searchable(true)
        });
        let cell_editor_input =
            cx.new(|cx| TextField::new("", cx).frameless().read_only());
        let sheet_name_input =
            cx.new(|cx| TextField::new("", cx).frameless().read_only());
        let filter_search = cx.new(|cx| TextField::new(t("filter.searchValues"), cx).frameless());
        let sheet_list_filter = cx.new(|cx| TextField::new(t("sheets.filter"), cx).frameless());
        let unhide_filter = cx.new(|cx| TextField::new(t("sheets.filter"), cx).mini_box());
        let tree_rename_input = cx.new(|cx| TextField::new("", cx).frameless());
        let shortcut_search =
            cx.new(|cx| TextField::new(t("shortcuts.searchShortcuts"), cx).with_leading_icon("search"));
        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe(
            &settings_search,
            |_this: &mut Peekpad,
             _: gpui::Entity<InputState>,
             event: &InputEvent,
             cx: &mut Context<Peekpad>| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &settings_language_select,
            |this: &mut Peekpad,
             _: gpui::Entity<SelectState<SearchableVec<LocaleOption>>>,
             event: &SelectEvent<SearchableVec<LocaleOption>>,
             cx: &mut Context<Peekpad>| {
                if let SelectEvent::Confirm(Some(locale)) = event {
                    this.set_locale(*locale, cx);
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &settings_font_select,
            |this: &mut Peekpad,
             _: gpui::Entity<SelectState<SearchableVec<FontOption>>>,
             event: &SelectEvent<SearchableVec<FontOption>>,
             cx: &mut Context<Peekpad>| {
                if let SelectEvent::Confirm(Some(family)) = event {
                    this.set_ui_font_family(family.clone(), cx);
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &settings_update_interval_select,
            |this: &mut Peekpad,
             _: gpui::Entity<SelectState<SearchableVec<HoursOption>>>,
             event: &SelectEvent<SearchableVec<HoursOption>>,
             cx: &mut Context<Peekpad>| {
                if let SelectEvent::Confirm(Some(hours)) = event {
                    let mut prefs = this.update_prefs;
                    prefs.interval_hours = *hours;
                    this.set_update_preferences(prefs, cx);
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &settings_welcome_view_select,
            |this: &mut Peekpad,
             _: gpui::Entity<SelectState<SearchableVec<WelcomeViewOption>>>,
             event: &SelectEvent<SearchableVec<WelcomeViewOption>>,
             cx: &mut Context<Peekpad>| {
                if let SelectEvent::Confirm(Some((view, scale))) = event {
                    this.welcome_set_view(*view, *scale, cx);
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &welcome_search,
            |_this: &mut Peekpad,
             _state: gpui::Entity<InputState>,
             event: &InputEvent,
             cx: &mut Context<Peekpad>| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &welcome_table,
            |this: &mut Peekpad,
             _state: gpui::Entity<TableState<WelcomeTableDelegate>>,
             event: &TableEvent,
             cx: &mut Context<Peekpad>| {
                if let TableEvent::ColumnWidthsChanged(widths) = event {
                    let mins = [140.0, 100.0, 90.0, 60.0];
                    let mut changed = false;
                    for i in 0..4 {
                        if let Some(width) = widths.get(i) {
                            let w = width.as_f32().clamp(mins[i], 800.0);
                            if (this.welcome_columns[i] - w).abs() > 0.01 {
                                this.welcome_columns[i] = w;
                                changed = true;
                            }
                        }
                    }
                    if changed {
                        this.save_session();
                        cx.notify();
                    }
                }
            },
        ));
        subscriptions.push(cx.observe(
            &sheet_filter,
            |_this: &mut Peekpad, _field: gpui::Entity<TextField>, cx: &mut Context<Peekpad>| {
                cx.notify();
            },
        ));
        subscriptions.push(cx.observe(
            &filter_search,
            |this: &mut Peekpad, _field: gpui::Entity<TextField>, cx: &mut Context<Peekpad>| {
                this.refresh_filter_popup_values(cx);
            },
        ));
        subscriptions.push(cx.observe(
            &find_input,
            |this: &mut Peekpad, field: gpui::Entity<TextField>, cx: &mut Context<Peekpad>| {
                let query = field.read(cx).text();
                this.run_find(&query, cx);
            },
        ));
        subscriptions.push(cx.subscribe(
            &find_input,
            |this: &mut Peekpad,
             _: gpui::Entity<TextField>,
             event: &TextFieldEvent,
             cx: &mut Context<Peekpad>| match event {
                TextFieldEvent::Submitted => this.find_step(1, cx),
                TextFieldEvent::Cancelled => this.close_find(cx),
            },
        ));
        subscriptions.push(cx.subscribe(
            &goto_input,
            |this: &mut Peekpad,
             _: gpui::Entity<TextField>,
             event: &TextFieldEvent,
             cx: &mut Context<Peekpad>| match event {
                TextFieldEvent::Submitted => this.apply_goto(cx),
                TextFieldEvent::Cancelled => this.close_goto(cx),
            },
        ));
        subscriptions.push(cx.subscribe(
            &formula_name_input,
            |this: &mut Peekpad,
             _: gpui::Entity<TextField>,
             event: &TextFieldEvent,
             cx: &mut Context<Peekpad>| match event {
                TextFieldEvent::Submitted => this.apply_formula_name(cx),
                TextFieldEvent::Cancelled => this.cancel_formula_name(cx),
            },
        ));
        subscriptions.push(cx.subscribe(
            &tree_search,
            |this: &mut Peekpad,
             _: gpui::Entity<InputState>,
             event: &InputEvent,
             cx: &mut Context<Peekpad>| {
                if matches!(event, InputEvent::Change) {
                    this.tree_search_changed(cx);
                }
            },
        ));
        subscriptions.push(cx.observe(
            &sheet_list_filter,
            |_this: &mut Peekpad, _field: gpui::Entity<TextField>, cx: &mut Context<Peekpad>| {
                cx.notify();
            },
        ));
        subscriptions.push(cx.subscribe(
            &sheet_list_filter,
            |this: &mut Peekpad,
             _: gpui::Entity<TextField>,
             event: &TextFieldEvent,
             cx: &mut Context<Peekpad>| match event {
                TextFieldEvent::Submitted => this.sheet_list_submit(cx),
                TextFieldEvent::Cancelled => this.close_sheet_list_menu(cx),
            },
        ));
        subscriptions.push(cx.observe(
            &unhide_filter,
            |_this: &mut Peekpad, _field: gpui::Entity<TextField>, cx: &mut Context<Peekpad>| {
                cx.notify();
            },
        ));
        subscriptions.push(cx.subscribe(
            &unhide_filter,
            |this: &mut Peekpad,
             _: gpui::Entity<TextField>,
             event: &TextFieldEvent,
             cx: &mut Context<Peekpad>| match event {
                TextFieldEvent::Submitted => this.unhide_confirm(cx),
                TextFieldEvent::Cancelled => this.close_unhide_dialog(cx),
            },
        ));
        subscriptions.push(cx.observe(
            &shortcut_search,
            |_this: &mut Peekpad, _field: gpui::Entity<TextField>, cx: &mut Context<Peekpad>| {
                cx.notify();
            },
        ));
        subscriptions.push(cx.subscribe(
            &shortcut_search,
            |this: &mut Peekpad,
             _: gpui::Entity<TextField>,
             event: &TextFieldEvent,
             cx: &mut Context<Peekpad>| {
                if matches!(event, TextFieldEvent::Cancelled) {
                    this.close_shortcuts(cx);
                }
            },
        ));
        subscriptions.push(cx.observe(
            &tree_rename_input,
            |_this: &mut Peekpad, _field: gpui::Entity<TextField>, cx: &mut Context<Peekpad>| {
                cx.notify();
            },
        ));
        subscriptions.push(cx.subscribe(
            &tree_rename_input,
            |this: &mut Peekpad,
             _: gpui::Entity<TextField>,
             event: &TextFieldEvent,
             cx: &mut Context<Peekpad>| match event {
                TextFieldEvent::Submitted => this.commit_tree_rename(cx),
                TextFieldEvent::Cancelled => this.cancel_tree_rename(cx),
            },
        ));
        subscriptions.push(cx.subscribe(
            &mini_size_input,
            |this: &mut Peekpad,
             _: gpui::Entity<TextField>,
             event: &TextFieldEvent,
             cx: &mut Context<Peekpad>| match event {
                TextFieldEvent::Submitted => {
                    this.commit_size_text(cx);
                    this.refocus_pending = true;
                    cx.notify();
                }
                TextFieldEvent::Cancelled => {
                    this.refocus_pending = true;
                    cx.notify();
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &ribbon_size_input,
            |this: &mut Peekpad,
             _: gpui::Entity<TextField>,
             event: &TextFieldEvent,
             cx: &mut Context<Peekpad>| match event {
                TextFieldEvent::Submitted => {
                    this.commit_ribbon_size_text(cx);
                    this.refocus_pending = true;
                    cx.notify();
                }
                TextFieldEvent::Cancelled => {
                    this.refocus_pending = true;
                    cx.notify();
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &sheet_name_input,
            |this: &mut Peekpad,
             _: gpui::Entity<TextField>,
             event: &TextFieldEvent,
             cx: &mut Context<Peekpad>| {
                if matches!(
                    event,
                    TextFieldEvent::Submitted | TextFieldEvent::Cancelled
                ) {
                    this.close_sheet_name_edit(cx);
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &cell_editor_input,
            |this: &mut Peekpad,
             _: gpui::Entity<TextField>,
             event: &TextFieldEvent,
             cx: &mut Context<Peekpad>| {
                if matches!(
                    event,
                    TextFieldEvent::Submitted | TextFieldEvent::Cancelled
                ) {
                    this.close_cell_editor(true, cx);
                }
            },
        ));
        Self {
            focus_handle,
            window_id,
            docs: Vec::new(),
            active: None,
            ribbon_tab: RibbonTab::Home,
            sidebar_tab: SidebarTab::Sheets,
            error: None,
            toast: None,
            toast_gen: 0,
            find_open: false,
            find_input,
            find_hits: Vec::new(),
            find_index: None,
            find_scope: FindScope::Sheet,
            find_case_sensitive: false,
            find_whole_cell: false,
            find_regex: false,
            find_history: Vec::new(),
            find_history_open: false,
            goto_open: false,
            goto_input,
            goto_error: None,
            formula_name_input,
            formula_name_editing: false,
            formula_last_reference: String::new(),
            refocus_pending: false,
            vscroll_grab: None,
            hscroll_grab: None,
            hbar_geom: Rc::new(StdCell::new((0.0, 0.0))),
            zoom_track_rect: Rc::new(StdCell::new((0.0, 0.0, 0.0, 0.0))),
            recents: Vec::new(),
            pinned_files: Vec::new(),
            welcome_search,
            welcome_table,
            welcome_list: WelcomeList::Recent,
            welcome_category: WelcomeCategory::All,
            welcome_view: WelcomeView::Details,
            welcome_folder: None,
            welcome_selected: None,
            welcome_multi: std::collections::HashSet::new(),
            welcome_anchor: None,
            welcome_visible_paths: std::cell::RefCell::new(Vec::new()),
            welcome_collapsed: None,
            file_tabs_layout_key: std::cell::Cell::new((usize::MAX, 0, false, 0)),
            welcome_trail: Vec::new(),
            welcome_trail_at: 0,
            home_sort_key: HomeSortKey::Name,
            home_sort_desc: false,
            welcome_columns: [340.0, 130.0, 130.0, 90.0],
            welcome_scale: 1,
            welcome_view_menu_open: false,
            welcome_rail_tree_open: false,
            welcome_rail_tree_gen: 0,
            welcome_marquee: None,
            welcome_row_rects: Rc::new(std::cell::RefCell::new(Vec::new())),
            welcome_entries_error: std::cell::Cell::new(false),
            panel_resize_drag: None,
            welcome_sidebar_width: 280.0,
            sheet_sidebar_width: 240.0,
            file_tree_width: 280.0,
            find_width: 288.0,
            sheet_bar_width: None,
            tree_auto_locate: false,
            welcome_sidebar_collapsed: false,
            ribbon_collapsed: false,
            show_sheet_list: true,
            show_sheet_tabs: true,
            show_status_bar: true,
            focus_cell: true,
            mark_color: "#FFE699".to_owned(),
            font_color: "#C00000".to_owned(),
            recent_colors: Vec::new(),
            palette: None,
            filter_popup: None,
            filter_search,
            context_menu: None,
            note_preview: None,
            hover_cell: None,
            hover_tip: None,
            hover_gen: 0,
            resize_drag: None,
            resize_guide: None,
            split_drag_axis: None,
            split_scroll_drag: None,
            sheet_tabs_layout_key: StdCell::new((i64::MIN, i64::MIN)),
            shape_drag: None,
            pinned_sheet_drag: None,
            pinned_sheet_rects: Rc::new(std::cell::RefCell::new(Vec::new())),
            mini_toolbar: None,
            font_menu_open: false,
            mini_size_input,
            ribbon_font_menu: None,
            ribbon_size_input,
            font_families,
            cell_editor: None,
            cell_editor_input,
            cell_editor_kept_selection: None,
            cell_editor_opened_by_click: false,
            cell_editor_focus_pending: false,
            cell_editor_box: Rc::new(StdCell::new(None)),
            value_list: None,
            settings_open: false,
            settings_section: SettingsSection::General,
            settings_search,
            settings_language_select,
            settings_font_select,
            settings_update_interval_select,
            settings_welcome_view_select,
            settings_search_reset: false,
            ui_font_family: None,
            ui_font_size: crate::theme::DEFAULT_UI_FONT_SIZE,
            ui_font_applied: None,
            update_prefs: crate::update::UpdatePreferences::default(),
            update_state: crate::update::UpdateState::default(),
            shortcuts_open: false,
            shortcut_search,
            show_file_tree: false,
            locale: initial_locale,
            placeholders_locale: initial_locale,
            popup_menu: None,
            sheet_list_menu: None,
            sheet_list_filter,
            unhide_dialog: None,
            unhide_filter,
            sheet_tab_drag: None,
            sheet_tab_rects: Rc::new(std::cell::RefCell::new(Vec::new())),
            sheet_tab_scroll: gpui::ScrollHandle::new(),
            sheet_tab_viewport_rect: Rc::new(StdCell::new((0.0, 0.0, 0.0, 0.0))),
            last_tab_sheet: std::cell::RefCell::new(None),
            sheet_name_editing: None,
            sheet_name_input,
            file_tabs_scroll: gpui::ScrollHandle::new(),
            last_file_tab: std::cell::RefCell::new(None),
            file_list_open: false,
            file_drag_gen: 0,
            file_tab_drag: None,
            file_tab_rects: Rc::new(std::cell::RefCell::new(Vec::new())),
            file_tabs_strip_rect: Rc::new(std::cell::RefCell::new(None)),
            tree_renaming: None,
            tree_rename_input,
            tree_names: std::collections::HashMap::new(),
            sheet_pins: std::collections::HashMap::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            drag_pointer: None,
            drag_scroll_gen: 0,
            drag_scroll_running: false,
            resize_pointer: None,
            resize_scroll_gen: 0,
            resize_scroll_running: false,
            formula_expanded: false,
            sheet_filter,
            tree_roots: Vec::new(),
            tree_expanded: std::collections::HashSet::new(),
            tree_search,
            tree_searching: false,
            tree_state,
            tree_scroll,
            tree_sync_hash: std::cell::Cell::new(0),
            tree_locate_pending: std::cell::Cell::new(false),
            tree_nodes: std::cell::RefCell::new(std::collections::HashMap::new()),
            tree_search_results: Vec::new(),
            tree_search_busy: false,
            tree_search_gen: 0,
            tree_search_folded: std::collections::HashSet::new(),
            tree_search_searched: String::new(),
            session_path: None,
            session_base: Vec::new(),
            _subscriptions: subscriptions,
        }
    }

    /// 正式启动时调用：从 %APPDATA%\peekpad\session.txt 读取会话状态。
    pub fn enable_session_persistence(&mut self) {
        if let Some(path) = default_session_path() {
            // 旧版本只存过 recent-files.txt，第一次升级时迁移过来
            if !path.exists() {
                if let Some(old) = path.parent().map(|dir| dir.join("recent-files.txt")) {
                    if let Ok(body) = std::fs::read_to_string(old) {
                        for line in body.lines().filter(|line| !line.trim().is_empty()).take(50) {
                            self.recents.push(PathBuf::from(line));
                        }
                    }
                }
            }
            self.enable_session_persistence_at(path);
        }
    }

    /// 从指定文件恢复会话状态（测试可传入临时路径）。
    pub fn enable_session_persistence_at(&mut self, path: PathBuf) {
        self.session_path = Some(path.clone());
        let Ok(body) = std::fs::read_to_string(&path) else {
            self.session_base = self.session_entries();
            return;
        };
        let mut legacy_columns: Option<Vec<f32>> = None;
        let mut new_columns: Option<Vec<f32>> = None;
        for line in body.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key {
                "recent" => self.recents.push(PathBuf::from(value)),
                "locale" => {
                    if let Some(locale) = crate::i18n::Locale::from_code(value) {
                        self.locale = locale;
                        crate::i18n::set_locale(locale);
                    }
                }
                "update_check" => self.update_prefs.check = value != "0",
                "update_interval" => {
                    if let Ok(hours) = value.parse::<u32>() {
                        if crate::update::UPDATE_INTERVAL_HOURS.contains(&hours) {
                            self.update_prefs.interval_hours = hours;
                        }
                    }
                }
                "update_download" => self.update_prefs.download = value != "0",
                "pinned" => self.pinned_files.push(PathBuf::from(value)),
                "root" => self.tree_roots.push(PathBuf::from(value)),
                "tree_open" => {
                    self.tree_expanded.insert(PathBuf::from(value));
                }
                "tree_name" => {
                    if let Some((path, name)) = value.split_once('\t') {
                        self.tree_names.insert(
                            excel::sheets::workbook_key(Path::new(path)),
                            name.to_owned(),
                        );
                    }
                }
                "sheet_pin" => {
                    if let Some((path, name)) = value.split_once('\t') {
                        self.sheet_pins
                            .entry(excel::sheets::workbook_key(Path::new(path)))
                            .or_default()
                            .push(name.to_owned());
                    }
                }
                "welcome_list" => {
                    self.welcome_list = if value == "pinned" {
                        WelcomeList::Pinned
                    } else {
                        WelcomeList::Recent
                    }
                }
                "welcome_category" => {
                    self.welcome_category = match value {
                        "sheets" => WelcomeCategory::Sheets,
                        "markdown" => WelcomeCategory::Markdown,
                        "html" => WelcomeCategory::Html,
                        _ => WelcomeCategory::All,
                    }
                }
                "welcome_view" => {
                    self.welcome_view = match value {
                        "list" => WelcomeView::List,
                        "tiles" => WelcomeView::Tiles,
                        _ => WelcomeView::Details,
                    }
                }
                "welcome_view_scale" => {
                    self.welcome_scale = value.parse::<u8>().unwrap_or(1).min(2);
                }
                "welcome_view_menu" => {}
                "welcome_folder" => {
                    if !value.is_empty() {
                        let folder = PathBuf::from(value);
                        if folder.exists() {
                            self.welcome_trail = vec![folder.clone()];
                            self.welcome_trail_at = 0;
                            self.welcome_folder = Some(folder);
                        }
                    }
                }
                "welcome_sort" => {
                    if let Some((key, desc)) = value.split_once(':') {
                        self.home_sort_key = match key {
                            "kind" | "location" => HomeSortKey::Kind,
                            "modified" => HomeSortKey::Modified,
                            "size" => HomeSortKey::Size,
                            _ => HomeSortKey::Name,
                        };
                        self.home_sort_desc = desc == "desc";
                    }
                }
                "welcome_listed_sort" => {}
                "welcome_columns" => {
                    let parts: Vec<f32> = value
                        .split(',')
                        .filter_map(|part| part.parse::<f32>().ok())
                        .collect();
                    if parts.len() == 4 {
                        legacy_columns = Some(parts);
                    }
                }
                "welcome_columns_v2" => {
                    let parts: Vec<f32> = value
                        .split(',')
                        .filter_map(|part| part.parse::<f32>().ok())
                        .collect();
                    if parts.len() == 4 {
                        new_columns = Some(parts);
                    }
                }
                "tree_auto_locate" => self.tree_auto_locate = value == "on",
                "welcome_sidebar" => self.welcome_sidebar_collapsed = value == "collapsed",
                "ribbon" => self.ribbon_collapsed = value == "collapsed",
                "sheet_list" => self.show_sheet_list = value != "hidden",
                "sheet_tabs" => self.show_sheet_tabs = value != "hidden",
                "file_tree" => self.show_file_tree = value == "shown",
                "status_bar" => self.show_status_bar = value != "hidden",
                "ui_font" => {
                    let family = value.trim();
                    self.ui_font_family = if family.is_empty() || family == "system" {
                        None
                    } else {
                        Some(family.to_owned())
                    };
                }
                "ui_font_size" => {
                    if let Ok(size) = value.parse::<u32>() {
                        self.ui_font_size = size.clamp(
                            crate::theme::MIN_UI_FONT_SIZE,
                            crate::theme::MAX_UI_FONT_SIZE,
                        );
                    }
                }
                "focus_cell" => self.focus_cell = value != "off",
                "mark_color" if theme::parse_hex(value).is_some() => {
                    self.mark_color = value.to_owned()
                }
                "font_color" if theme::parse_hex(value).is_some() => {
                    self.font_color = value.to_owned()
                }
                "recent_colors" => {
                    self.recent_colors = value
                        .split(',')
                        .filter(|c| theme::parse_hex(c).is_some())
                        .take(10)
                        .map(str::to_owned)
                        .collect();
                }
                _ => {}
            }
        }
        // 列宽：新顺序为 名称/修改时间/种类/大小；旧会话的 名称/位置/修改时间/大小
        // 映射成新顺序（丢弃已移除的位置列宽，种类列用默认宽）。
        let mins = [140.0, 90.0, 100.0, 60.0];
        if let Some(parts) = new_columns.or_else(|| {
            legacy_columns.map(|old| vec![old[0], old[2], 130.0, old[3]])
        }) {
            for i in 0..4 {
                self.welcome_columns[i] = parts[i].clamp(mins[i], 800.0);
            }
        }
        self.recents.truncate(50);
        self.pinned_files.truncate(24);
        self.session_base = self.session_entries();
    }

    /// 当前窗口的会话状态条目（顺序即会话文件行序；保存与多窗口三路合并共用）。
    fn session_entries(&self) -> Vec<(String, String)> {
        let mut entries: Vec<(String, String)> = Vec::new();
        let mut push = |key: &str, value: String| entries.push((key.to_owned(), value));
        for recent in &self.recents {
            push("recent", recent.display().to_string());
        }
        for pinned in &self.pinned_files {
            push("pinned", pinned.display().to_string());
        }
        for root in &self.tree_roots {
            push("root", root.display().to_string());
        }
        for open in &self.tree_expanded {
            push("tree_open", open.display().to_string());
        }
        for (path, name) in &self.tree_names {
            push("tree_name", format!("{path}\t{name}"));
        }
        for (path, names) in &self.sheet_pins {
            for name in names {
                push("sheet_pin", format!("{path}\t{name}"));
            }
        }
        push(
            "welcome_list",
            if self.welcome_list == WelcomeList::Pinned {
                "pinned"
            } else {
                "recent"
            }
            .to_owned(),
        );
        push(
            "welcome_category",
            match self.welcome_category {
                WelcomeCategory::Sheets => "sheets",
                WelcomeCategory::Markdown => "markdown",
                WelcomeCategory::Html => "html",
                WelcomeCategory::All => "all",
            }
            .to_owned(),
        );
        push(
            "welcome_view",
            match self.welcome_view {
                WelcomeView::Details => "details",
                WelcomeView::List => "list",
                WelcomeView::Tiles => "tiles",
            }
            .to_owned(),
        );
        if let Some(folder) = &self.welcome_folder {
            push("welcome_folder", folder.display().to_string());
        }
        push("welcome_view_scale", self.welcome_scale.to_string());
        push(
            "welcome_sort",
            format!(
                "{}:{}",
                match self.home_sort_key {
                    HomeSortKey::Name => "name",
                    HomeSortKey::Modified => "modified",
                    HomeSortKey::Kind => "kind",
                    HomeSortKey::Size => "size",
                },
                if self.home_sort_desc { "desc" } else { "asc" }
            ),
        );
        push(
            "welcome_columns_v2",
            format!(
                "{},{},{},{}",
                self.welcome_columns[0],
                self.welcome_columns[1],
                self.welcome_columns[2],
                self.welcome_columns[3]
            ),
        );
        push(
            "tree_auto_locate",
            if self.tree_auto_locate { "on" } else { "off" }.to_owned(),
        );
        push(
            "welcome_sidebar",
            if self.welcome_sidebar_collapsed {
                "collapsed"
            } else {
                "expanded"
            }
            .to_owned(),
        );
        push(
            "ribbon",
            if self.ribbon_collapsed {
                "collapsed"
            } else {
                "expanded"
            }
            .to_owned(),
        );
        push(
            "sheet_list",
            if self.show_sheet_list { "shown" } else { "hidden" }.to_owned(),
        );
        push(
            "sheet_tabs",
            if self.show_sheet_tabs { "shown" } else { "hidden" }.to_owned(),
        );
        push(
            "file_tree",
            if self.show_file_tree { "shown" } else { "hidden" }.to_owned(),
        );
        push(
            "status_bar",
            if self.show_status_bar { "shown" } else { "hidden" }.to_owned(),
        );
        push(
            "focus_cell",
            if self.focus_cell { "on" } else { "off" }.to_owned(),
        );
        push("locale", self.locale.code().to_owned());
        push(
            "ui_font",
            self.ui_font_family
                .clone()
                .unwrap_or_else(|| "system".to_owned()),
        );
        push("ui_font_size", self.ui_font_size.to_string());
        push(
            "update_check",
            if self.update_prefs.check { "1" } else { "0" }.to_owned(),
        );
        push(
            "update_interval",
            self.update_prefs.interval_hours.to_string(),
        );
        push(
            "update_download",
            if self.update_prefs.download { "1" } else { "0" }.to_owned(),
        );
        push("mark_color", self.mark_color.clone());
        push("font_color", self.font_color.clone());
        if !self.recent_colors.is_empty() {
            push("recent_colors", self.recent_colors.join(","));
        }
        entries
    }

    /// 把合并结果里的共享列表同步回本窗口（其他窗口的增删立即在本窗口可见，下次保存
    /// 也以它为基线）；标量偏好保持本窗口当前值不动。
    fn apply_merged_session_lists(&mut self, merged: &[(String, String)]) {
        let mut recents = Vec::new();
        let mut pinned = Vec::new();
        let mut roots = Vec::new();
        let mut expanded = std::collections::HashSet::new();
        let mut names = std::collections::HashMap::new();
        let mut pins: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();
        for (key, value) in merged {
            match key.as_str() {
                "recent" => recents.push(PathBuf::from(value)),
                "pinned" => pinned.push(PathBuf::from(value)),
                "root" => roots.push(PathBuf::from(value)),
                "tree_open" => {
                    expanded.insert(PathBuf::from(value));
                }
                "tree_name" => {
                    if let Some((path, name)) = value.split_once('\t') {
                        names.insert(
                            excel::sheets::workbook_key(Path::new(path)),
                            name.to_owned(),
                        );
                    }
                }
                "sheet_pin" => {
                    if let Some((path, name)) = value.split_once('\t') {
                        pins.entry(excel::sheets::workbook_key(Path::new(path)))
                            .or_default()
                            .push(name.to_owned());
                    }
                }
                _ => {}
            }
        }
        recents.truncate(50);
        pinned.truncate(24);
        self.recents = recents;
        self.pinned_files = pinned;
        self.tree_roots = roots;
        self.tree_expanded = expanded;
        self.tree_names = names;
        self.sheet_pins = pins;
    }

    /// 把会话状态写回 session.txt（未启用持久化时什么也不做）。
    /// 多窗口共用同一个会话文件：与加载时的基线和磁盘上的现有内容做三路合并，
    /// 其他窗口刚记下的列表项/偏好不会被覆盖，本窗口的删除与修改也会生效。
    pub fn save_session(&mut self) {
        let Some(path) = self.session_path.clone() else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let theirs = std::fs::read_to_string(&path)
            .map(|body| parse_session_entries(&body))
            .unwrap_or_default();
        let mine = self.session_entries();
        let merged = merge_session_entries(&self.session_base, &mine, &theirs);
        let mut out = String::new();
        for (key, value) in &merged {
            out.push_str(&format!("{key}={value}\n"));
        }
        let _ = std::fs::write(&path, out);
        self.apply_merged_session_lists(&merged);
        self.session_base = self.session_entries();
    }

    fn remember_recent(&mut self, path: &Path) {
        self.recents.retain(|existing| existing != path);
        self.recents.insert(0, path.to_path_buf());
        self.recents.truncate(50);
        self.save_session();
    }

    pub fn active_doc(&self) -> Option<&OpenDoc> {
        self.active.and_then(|index| self.docs.get(index))
    }

    pub fn active_doc_mut(&mut self) -> Option<&mut OpenDoc> {
        self.active.and_then(|index| self.docs.get_mut(index))
    }

    /// 打开一个文件；已在标签里就切过去，否则解析后新建标签。
    pub fn open_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let Some(index) = self.docs.iter().position(|doc| doc.path == path) {
            if self.active != Some(index) {
                self.reset_cell_editor(true, cx);
            }
            self.active = Some(index);
            // 从首页/文件树再次打开已在标签里的文件，也算最近打开，置顶。
            self.remember_recent(&path);
            self.error = None;
            cx.notify();
            return;
        }
        // 工作簿经共享 Store 打开：别的窗口已打开同一工作簿时共用同一份解析结果，
        // 否则解析后登记本窗口为所有者（同 SheetLens open_workbook）。
        let loaded = cx
            .global_mut::<crate::store::SharedStore>()
            .open(&path, self.window_id);
        match loaded {
            Ok(doc) => {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                let excel = match &doc {
                    Document::Excel(book) => Some(ExcelState::new(&book.borrow())),
                    _ => None,
                };
                let pdf = match &doc {
                    Document::Pdf(_) => Some(PdfState::default()),
                    _ => None,
                };
                let image = match &doc {
                    Document::Image(_) => Some(ImageState::default()),
                    _ => None,
                };
                self.remember_recent(&path);
                self.docs.push(OpenDoc {
                    path,
                    name,
                    doc,
                    excel,
                    pdf,
                    image,
                });
                self.reset_cell_editor(true, cx);
                self.active = Some(self.docs.len() - 1);
                if self.tree_auto_locate {
                    self.tree_locate_active(cx);
                }
                self.error = None;
            }
            Err(err) => {
                self.error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    pub fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.docs.len() {
            return;
        }
        let removed = self.docs.remove(index);
        cx.global_mut::<crate::store::SharedStore>()
            .close(&removed.path, self.window_id);
        self.forget_history_path(&removed.path);
        self.active = match self.active {
            // 同 SheetLens closeTab：被关的是当前标签时落到剩下的最后一个标签
            Some(active) if active == index => {
                if self.docs.is_empty() {
                    None
                } else {
                    Some(self.docs.len() - 1)
                }
            }
            Some(active) if active > index => Some(active - 1),
            other => other,
        };
    }

    pub(crate) fn record_session_edit(&mut self) {
        let Some(doc) = self.active_doc() else {
            return;
        };
        let Some(state) = doc.excel.as_ref() else {
            return;
        };
        let step = UndoStep {
            path: doc.path.clone(),
            snapshot: state.session_snapshot(),
        };
        self.undo_stack.push(step);
        self.redo_stack.clear();
    }

    pub(crate) fn forget_history_path(&mut self, path: &Path) {
        self.undo_stack.retain(|step| step.path != path);
        self.redo_stack.retain(|step| step.path != path);
    }

    pub fn undo_session(&mut self, cx: &mut Context<Self>) {
        let Some(step) = self.undo_stack.pop() else {
            return;
        };
        let Some(index) = self.docs.iter().position(|doc| doc.path == step.path) else {
            return;
        };
        if self.active != Some(index) {
            self.reset_cell_editor(true, cx);
        }
        self.active = Some(index);
        if let Some(state) = self.docs[index].excel.as_mut() {
            let current = state.session_snapshot();
            self.redo_stack.push(UndoStep {
                path: step.path.clone(),
                snapshot: current,
            });
            state.apply_session_snapshot(step.snapshot);
        }
        cx.notify();
    }

    pub fn redo_session(&mut self, cx: &mut Context<Self>) {
        let Some(step) = self.redo_stack.pop() else {
            return;
        };
        let Some(index) = self.docs.iter().position(|doc| doc.path == step.path) else {
            return;
        };
        if self.active != Some(index) {
            self.reset_cell_editor(true, cx);
        }
        self.active = Some(index);
        if let Some(state) = self.docs[index].excel.as_mut() {
            let current = state.session_snapshot();
            self.undo_stack.push(UndoStep {
                path: step.path.clone(),
                snapshot: current,
            });
            state.apply_session_snapshot(step.snapshot);
        }
        cx.notify();
    }

    /// 当前焦点是否在任意输入框里（根节点点击时避免把输入框刚拿到的焦点抢走）。
    fn any_text_field_focused(&self, window: &Window, cx: &Context<Self>) -> bool {
        let fields = [
            &self.goto_input,
            &self.find_input,
            &self.formula_name_input,
            &self.shortcut_search,
            &self.mini_size_input,
            &self.sheet_list_filter,
            &self.unhide_filter,
            &self.tree_rename_input,
            &self.sheet_filter,
            &self.sheet_name_input,
            &self.ribbon_size_input,
            &self.filter_search,
        ];
        if self.cell_editor.is_some()
            && self.cell_editor_input.read(cx).focus_handle.is_focused(window)
        {
            return true;
        }
        if gpui::Focusable::focus_handle(&*self.welcome_search.read(cx), cx).is_focused(window)
            || gpui::Focusable::focus_handle(&*self.tree_search.read(cx), cx).is_focused(window)
            || gpui::Focusable::focus_handle(&*self.settings_search.read(cx), cx)
                .is_focused(window)
        {
            return true;
        }
        fields
            .iter()
            .any(|field| field.read(cx).focus_handle.is_focused(window))
    }

    /// 显示底部轻提示，2.2 秒后自动消失。
    pub fn show_toast(&mut self, text: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        self.toast_gen = self.toast_gen.wrapping_add(1);
        let generation = self.toast_gen;
        self.toast = Some((text.into(), error));
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(2200))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.toast_gen == generation {
                    this.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// 更新偏好改动：保存会话；首次打开自动检查时立即检查一次。
    pub fn set_update_preferences(
        &mut self,
        prefs: crate::update::UpdatePreferences,
        cx: &mut Context<Self>,
    ) {
        let was_check = self.update_prefs.check;
        self.update_prefs = prefs;
        self.save_session();
        if prefs.check && !was_check {
            self.check_for_updates(cx);
        }
        cx.notify();
    }

    /// 手动/自动检查更新：拉取 Releases 列表并找出比当前版本新的最新发布。
    pub fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        if self.update_state.phase == crate::update::UpdatePhase::Checking {
            return;
        }
        self.update_state.phase = crate::update::UpdatePhase::Checking;
        self.update_state.error = None;
        self.update_state.loading_releases = true;
        self.update_state.releases_error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async { crate::update::fetch_releases_blocking() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.apply_update_result(result, true, cx);
            });
        })
        .detach();
    }

    /// 仅刷新发布记录列表（设置页的刷新按钮）。
    pub fn load_releases(&mut self, cx: &mut Context<Self>) {
        if self.update_state.loading_releases {
            return;
        }
        self.update_state.loading_releases = true;
        self.update_state.releases_error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async { crate::update::fetch_releases_blocking() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.apply_update_result(result, false, cx);
            });
        })
        .detach();
    }

    fn apply_update_result(
        &mut self,
        result: Result<Vec<crate::update::ReleaseNote>, String>,
        checked: bool,
        cx: &mut Context<Self>,
    ) {
        self.update_state.phase = crate::update::UpdatePhase::Idle;
        self.update_state.loading_releases = false;
        match result {
            Ok(releases) => {
                if self.update_state.opened_release.is_none() {
                    self.update_state.opened_release =
                        releases.first().map(|release| release.version.clone());
                }
                if checked {
                    let current = env!("CARGO_PKG_VERSION");
                    self.update_state.latest = releases
                        .iter()
                        .find(|release| {
                            crate::update::is_newer_version(&release.version, current)
                        })
                        .cloned();
                    self.update_state.checked = true;
                }
                self.update_state.releases = Some(releases);
                self.update_state.error = None;
                self.update_state.releases_error = None;
            }
            Err(error) => {
                if checked {
                    self.update_state.error = Some(error.clone());
                }
                self.update_state.releases_error = Some(error);
            }
        }
        cx.notify();
    }

    /// 正式启动时调用：启动时检查一次，并按偏好间隔在后台复查。
    pub fn start_update_scheduler(&mut self, cx: &mut Context<Self>) {
        if self.update_prefs.check {
            self.check_for_updates(cx);
        }
        cx.spawn(async move |this, cx| loop {
            let Ok(hours) = this.update(cx, |this, _| this.update_prefs.interval_hours) else {
                break;
            };
            cx.background_executor()
                .timer(std::time::Duration::from_secs(u64::from(hours.max(1)) * 3600))
                .await;
            let enabled = this.update(cx, |this, cx| {
                if this.update_prefs.check {
                    this.check_for_updates(cx);
                }
            });
            if enabled.is_err() {
                break;
            }
        })
        .detach();
    }

    pub fn open_dialog(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t("toolbar.open").into()),
        });
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        this.open_path(path, cx);
                    }
                }
                Ok(Ok(None)) => {}
                Ok(Err(err)) => {
                    this.error = Some(t_fmt("welcome.fileDialogFailed", &[&err.to_string()]));
                    cx.notify();
                }
                Err(_) => {}
            });
        })
        .detach();
    }

    pub fn select_sheet(&mut self, sheet: &str, cx: &mut Context<Self>) {
        self.reset_cell_editor(true, cx);
        if let Some(doc) = self.active_doc_mut() {
            if let Some(excel) = doc.excel.as_mut() {
                excel.sheet_group = None;
                excel.select_sheet(sheet);
            }
        }
        cx.notify();
    }

    pub fn set_sidebar_tab(&mut self, tab: SidebarTab, cx: &mut Context<Self>) {
        self.sidebar_tab = tab;
        cx.notify();
    }

    // ── 首页（欢迎页）交互 ──────────────────────────────────────────────────

    /// 松开固定工作表：按指针所在行重排固定表顺序（SheetLens moveFixed）。
    pub fn finish_pinned_sheet_drag(&mut self, y: f32, cx: &mut Context<Self>) {
        let Some((name, start_y)) = self.pinned_sheet_drag.take() else {
            return;
        };
        if (y - start_y).abs() < 4.0 {
            return;
        }
        let rects = self.pinned_sheet_rects.borrow().clone();
        let mut target: Option<(String, bool)> = None;
        for (other, _rx, ry, _rw, rh) in &rects {
            if y >= *ry && y <= ry + rh {
                target = Some((other.clone(), y > ry + rh / 2.0));
                break;
            }
        }
        if target.is_none() {
            if let Some((other, _rx, ry, _rw, rh)) = rects.last() {
                if y > ry + rh {
                    target = Some((other.clone(), true));
                }
            }
        }
        let Some((to, after)) = target else {
            return;
        };
        if to == name {
            return;
        }
        let Some(path) = self.active_doc().map(|doc| doc.path.clone()) else {
            return;
        };
        let pins = self.pinned_sheets_for(&path);
        if !pins.contains(&name) || !pins.contains(&to) {
            return;
        }
        let mut order: Vec<String> = pins.into_iter().filter(|one| one != &name).collect();
        let Some(at) = order.iter().position(|one| one == &to) else {
            return;
        };
        order.insert(if after { at + 1 } else { at }, name);
        self.set_pinned_sheets_for(&path, order);
        cx.notify();
    }

    pub fn welcome_show_list(&mut self, list: WelcomeList, cx: &mut Context<Self>) {
        self.welcome_folder = None;
        self.welcome_list = list;
        self.welcome_selected = None;
        self.welcome_multi.clear();
        self.welcome_anchor = None;
        self.save_session();
        cx.notify();
    }

    pub fn welcome_set_category(&mut self, category: WelcomeCategory, cx: &mut Context<Self>) {
        self.welcome_category = category;
        self.save_session();
        cx.notify();
    }

    pub fn welcome_cycle_view(&mut self, cx: &mut Context<Self>) {
        self.welcome_view = match self.welcome_view {
            WelcomeView::Details => WelcomeView::List,
            WelcomeView::List => WelcomeView::Tiles,
            WelcomeView::Tiles => WelcomeView::Details,
        };
        self.welcome_scale = 1;
        self.save_session();
        cx.notify();
    }

    /// 首页视图菜单：五种入口（详细信息 / 列表 / 小 / 中 / 大图标）。
    pub fn welcome_set_view(&mut self, view: WelcomeView, scale: u8, cx: &mut Context<Self>) {
        self.welcome_view = view;
        self.welcome_scale = scale.min(2);
        self.welcome_view_menu_open = false;
        self.save_session();
        cx.notify();
    }

    /// Ctrl+滚轮在九种视图/尺寸档位之间切换（SheetLens HOME_VIEWS）。
    pub fn welcome_step_view(&mut self, delta: i32, cx: &mut Context<Self>) {
        let base = match self.welcome_view {
            WelcomeView::Details => 0,
            WelcomeView::List => 3,
            WelcomeView::Tiles => 6,
        };
        let index = (base + self.welcome_scale as i32 + delta).rem_euclid(9);
        self.welcome_view = match index / 3 {
            0 => WelcomeView::Details,
            1 => WelcomeView::List,
            _ => WelcomeView::Tiles,
        };
        self.welcome_scale = (index % 3) as u8;
        self.save_session();
        cx.notify();
    }

    pub fn welcome_sort_by(&mut self, key: HomeSortKey, cx: &mut Context<Self>) {
        if self.home_sort_key == key {
            self.home_sort_desc = !self.home_sort_desc;
        } else {
            self.home_sort_key = key;
            self.home_sort_desc = false;
        }
        self.save_session();
        cx.notify();
    }

    pub fn welcome_toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.welcome_sidebar_collapsed = !self.welcome_sidebar_collapsed;
        self.welcome_rail_tree_open = false;
        self.welcome_rail_tree_gen = self.welcome_rail_tree_gen.wrapping_add(1);
        self.save_session();
        cx.notify();
    }

    /// 图标栏浮层文件树：指针移到按钮或浮层上立刻打开并取消待执行的延迟关闭
    /// （同 SheetLens WelcomeSidebar `openTree`）。
    pub fn welcome_rail_tree_enter(&mut self, cx: &mut Context<Self>) {
        self.welcome_rail_tree_gen = self.welcome_rail_tree_gen.wrapping_add(1);
        if !self.welcome_rail_tree_open {
            self.welcome_rail_tree_open = true;
            cx.notify();
        }
    }

    /// 指针离开按钮或浮层：220ms 后关闭；期间回到按钮/浮层则被 enter 取消
    /// （同 SheetLens `scheduleTreeClose`）。
    pub fn welcome_rail_tree_leave(&mut self, cx: &mut Context<Self>) {
        self.welcome_rail_tree_gen = self.welcome_rail_tree_gen.wrapping_add(1);
        let generation = self.welcome_rail_tree_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(220))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.welcome_rail_tree_gen == generation && this.welcome_rail_tree_open {
                    this.welcome_rail_tree_open = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// 是否有比当前版本新的发布（更新入口与更新徽标，同 SheetLens `updateAvailable`）。
    pub fn update_available(&self) -> bool {
        self.update_state.latest.is_some()
    }

    /// 打开设置页的更新/发布记录分区（首页的更新入口）。
    pub fn open_updates(&mut self, cx: &mut Context<Self>) {
        self.open_settings(SettingsSection::Updates, cx);
    }

    /// 在首页表格里进入某个文件夹（None = 回到最近/收藏列表）。
    pub fn welcome_navigate(&mut self, folder: Option<PathBuf>, cx: &mut Context<Self>) {
        self.welcome_folder = folder.clone();
        if let Some(folder) = folder {
            if self.welcome_trail_at + 1 < self.welcome_trail.len() {
                self.welcome_trail.truncate(self.welcome_trail_at + 1);
            }
            if self.welcome_trail.get(self.welcome_trail_at) != Some(&folder) {
                self.welcome_trail.push(folder);
                self.welcome_trail_at = self.welcome_trail.len() - 1;
            }
        }
        self.welcome_selected = None;
        self.welcome_multi.clear();
        self.welcome_anchor = None;
        self.welcome_collapsed = None;
        self.welcome_rail_tree_open = false;
        self.save_session();
        cx.notify();
    }

    pub fn welcome_trail_step(&mut self, delta: i32, cx: &mut Context<Self>) {
        let next = self.welcome_trail_at as i32 + delta;
        if next < 0 || next as usize >= self.welcome_trail.len() {
            return;
        }
        self.welcome_trail_at = next as usize;
        self.welcome_folder = Some(self.welcome_trail[self.welcome_trail_at].clone());
        self.welcome_selected = None;
        self.welcome_multi.clear();
        self.welcome_anchor = None;
        self.welcome_collapsed = None;
        self.save_session();
        cx.notify();
    }

    pub fn welcome_up(&mut self, cx: &mut Context<Self>) {
        let Some(parent) = self
            .welcome_folder
            .as_ref()
            .and_then(|folder| folder.parent())
            .map(Path::to_path_buf)
        else {
            return;
        };
        self.welcome_navigate(Some(parent), cx);
    }

    pub fn welcome_select(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        // 单击多选中的某一行时先收起多选，但记住它：双击同一行要打开整个所选集合。
        if self.welcome_multi.len() > 1 && self.welcome_multi.contains(&path) {
            self.welcome_collapsed = Some((path.clone(), self.welcome_multi.clone()));
        } else {
            self.welcome_collapsed = None;
        }
        self.welcome_multi.clear();
        self.welcome_multi.insert(path.clone());
        self.welcome_anchor = Some(path.clone());
        self.welcome_selected = Some(path);
        cx.notify();
    }

    pub fn welcome_toggle_multi(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.welcome_collapsed = None;
        if !self.welcome_multi.remove(&path) {
            self.welcome_multi.insert(path.clone());
            self.welcome_selected = Some(path);
        } else if self.welcome_selected.as_ref() == Some(&path) {
            self.welcome_selected = self.welcome_multi.iter().next().cloned();
        }
        cx.notify();
    }

    pub fn welcome_extend_multi(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.welcome_collapsed = None;
        let visible = self.welcome_visible_paths.borrow().clone();
        let Some(to) = visible.iter().position(|p| p == &path) else {
            self.welcome_select(path, cx);
            return;
        };
        let anchor = self
            .welcome_anchor
            .clone()
            .or_else(|| self.welcome_selected.clone())
            .unwrap_or_else(|| path.clone());
        let Some(from) = visible.iter().position(|p| p == &anchor) else {
            self.welcome_select(path, cx);
            return;
        };
        let (lo, hi) = if from <= to { (from, to) } else { (to, from) };
        self.welcome_multi = visible[lo..=hi].iter().cloned().collect();
        self.welcome_selected = Some(path);
        cx.notify();
    }

    pub fn welcome_select_all_visible(&mut self, cx: &mut Context<Self>) {
        self.welcome_collapsed = None;
        let visible = self.welcome_visible_paths.borrow().clone();
        self.welcome_multi = visible.iter().cloned().collect();
        self.welcome_anchor = visible.first().cloned();
        self.welcome_selected = visible.first().cloned();
        cx.notify();
    }

    pub fn welcome_open_selected_files(&mut self, cx: &mut Context<Self>) {
        let visible = self.welcome_visible_paths.borrow().clone();
        let paths: Vec<PathBuf> = visible
            .into_iter()
            .filter(|path| {
                self.welcome_multi.contains(path)
                    && !std::fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
            })
            .collect();
        for path in paths {
            self.open_path(path, cx);
        }
    }

    /// 双击行：第一次点击收起的多选在这里恢复并打开全部所选；否则按单行打开。
    pub fn welcome_open_row_or_selection(
        &mut self,
        path: PathBuf,
        is_dir: bool,
        cx: &mut Context<Self>,
    ) {
        if !is_dir {
            if let Some((collapsed_path, selection)) = self.welcome_collapsed.take() {
                if collapsed_path == path {
                    self.welcome_multi = selection;
                    self.welcome_anchor = Some(path);
                    self.welcome_open_selected_files(cx);
                    return;
                }
            }
        }
        if !is_dir && self.welcome_multi.contains(&path) && self.welcome_multi.len() > 1 {
            self.welcome_open_selected_files(cx);
        } else {
            self.welcome_open_entry(path, is_dir, cx);
        }
    }

    pub fn start_panel_resize(&mut self, kind: PanelKind, x: f32) {
        let (start_width, limit) = match kind {
            PanelKind::SheetSidebar => (self.sheet_sidebar_width, f32::INFINITY),
            PanelKind::FileTree => (self.file_tree_width, f32::INFINITY),
            PanelKind::Find => (self.find_width, f32::INFINITY),
            PanelKind::SheetBar => {
                // 拆分（两条列带）时手柄调的是左窗格横条宽：默认 1/3 左窗格，上限给标签留 96px。
                let split = self.active_doc().and_then(|doc| {
                    let state = doc.excel.as_ref()?;
                    let m = state.metrics.as_ref()?;
                    let layout = excel::split_layout(state, m, state.viewport_size())?;
                    (layout.split_x > 0.001).then_some(layout)
                });
                if let Some(layout) = split {
                    let (x0, x1) =
                        excel::split_tab_left_bar_span_with(&layout, self.sheet_bar_width);
                    let room = (layout.split_x - 96.0).max(96.0);
                    ((x1 - x0).max(1.0), room.max(120.0))
                } else {
                    // 起点取当前实际宽度（默认 1/3 行宽，未必等于常量）；
                    // 上限 = 当前条宽 + 标签条最多还能让出的宽度（标签条至少留 96px）。
                    let measured = self.hbar_geom.get().1;
                    let start = if measured > 1.0 {
                        measured
                    } else {
                        self.sheet_bar_width.unwrap_or(160.0)
                    };
                    let strip_w = self.sheet_tab_viewport_rect.get().2;
                    let room = start + (strip_w - 96.0).max(0.0);
                    (start, room.max(120.0))
                }
            }
        };
        self.panel_resize_drag = Some(PanelResizeDrag {
            kind,
            start_x: x,
            start_width,
            limit,
        });
    }

    pub fn update_panel_resize(&mut self, x: f32, cx: &mut Context<Self>) {
        let Some(drag) = self.panel_resize_drag.clone() else {
            return;
        };
        let dx = x - drag.start_x;
        match drag.kind {
            PanelKind::SheetSidebar => {
                self.sheet_sidebar_width = (drag.start_width + dx).clamp(160.0, 480.0);
            }
            PanelKind::FileTree => {
                self.file_tree_width = (drag.start_width + dx).clamp(160.0, 420.0);
            }
            PanelKind::Find => {
                self.find_width = (drag.start_width - dx).clamp(200.0, 640.0);
            }
            PanelKind::SheetBar => {
                // 手柄在滚动条左侧：向左拖变宽，向右拖变窄（同 SheetLens direction -1）。
                let width = (drag.start_width - dx).clamp(120.0, drag.limit.max(120.0));
                self.sheet_bar_width = Some(width);
            }
        }
        cx.notify();
    }

    /// 首页列表空白处按下：未点中任何行时取消选中（Ctrl 加选时保留），并开始框选。
    pub fn welcome_blank_mouse_down(
        &mut self,
        x: f32,
        y: f32,
        additive: bool,
        cx: &mut Context<Self>,
    ) {
        let on_row = self.welcome_row_rects.borrow().iter().any(|(_, rx, ry, rw, rh)| {
            x >= *rx && x <= rx + rw && y >= *ry && y <= ry + rh
        });
        if !on_row
            && !additive
            && (!self.welcome_multi.is_empty()
                || self.welcome_selected.is_some()
                || self.welcome_anchor.is_some()
                || self.welcome_collapsed.is_some())
        {
            self.welcome_multi.clear();
            self.welcome_selected = None;
            self.welcome_anchor = None;
            self.welcome_collapsed = None;
            cx.notify();
        }
        self.start_welcome_marquee(x, y, additive, cx);
    }

    pub fn start_welcome_marquee(
        &mut self,
        x: f32,
        y: f32,
        additive: bool,
        cx: &mut Context<Self>,
    ) {
        let base = if additive {
            self.welcome_multi.clone()
        } else {
            std::collections::HashSet::new()
        };
        self.welcome_marquee = Some(WelcomeMarquee {
            start_x: x,
            start_y: y,
            cur_x: x,
            cur_y: y,
            additive,
            base,
            moved: false,
        });
        cx.notify();
    }

    pub fn update_welcome_marquee(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let rects = self.welcome_row_rects.borrow().clone();
        let Some(marquee) = self.welcome_marquee.as_mut() else {
            return;
        };
        marquee.cur_x = x;
        marquee.cur_y = y;
        if !marquee.moved
            && (x - marquee.start_x).abs() < 4.0
            && (y - marquee.start_y).abs() < 4.0
        {
            return;
        }
        marquee.moved = true;
        self.welcome_collapsed = None;
        let left = marquee.start_x.min(x);
        let right = marquee.start_x.max(x);
        let top = marquee.start_y.min(y);
        let bottom = marquee.start_y.max(y);
        let mut selected = marquee.base.clone();
        let mut last: Option<PathBuf> = None;
        for (path, rx, ry, rw, rh) in &rects {
            if *rx < right && rx + rw > left && *ry < bottom && ry + rh > top {
                selected.insert(path.clone());
                last = Some(path.clone());
            }
        }
        self.welcome_multi = selected;
        self.welcome_selected = last.or_else(|| self.welcome_multi.iter().next().cloned());
        cx.notify();
    }

    pub fn tree_toggle_auto_locate(&mut self, cx: &mut Context<Self>) {
        self.tree_auto_locate = !self.tree_auto_locate;
        if self.tree_auto_locate {
            self.tree_locate_active(cx);
        }
        self.save_session();
        cx.notify();
    }

    /// 展开当前工作簿所在路径的祖先文件夹，使其在文件树中可见（沿途未读取的文件夹后台读取）。
    pub fn tree_locate_active(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.active_doc().map(|doc| doc.path.clone()) else {
            return;
        };
        let Some(root) = self
            .tree_roots
            .iter()
            .find(|root| path.starts_with(root))
            .cloned()
        else {
            return;
        };
        let mut chain = vec![root.clone()];
        let mut current = path.parent().map(Path::to_path_buf);
        while let Some(dir) = current {
            if !dir.starts_with(&root) || dir == root {
                break;
            }
            chain.push(dir.clone());
            current = dir.parent().map(Path::to_path_buf);
        }
        for dir in &chain {
            self.tree_expanded.insert(dir.clone());
        }
        for dir in &chain {
            self.tree_request_load(dir, cx);
        }
        self.tree_locate_pending.set(true);
        self.save_session();
        cx.notify();
    }

    pub fn tree_expand_all(&mut self, cx: &mut Context<Self>) {
        let roots = self.tree_roots.clone();
        for root in roots {
            self.tree_expand_subtree(&root, cx);
        }
        cx.notify();
    }

    /// 打开首页的一行：文件夹则进入浏览，文件则用对应查看器打开。
    pub fn welcome_open_entry(&mut self, path: PathBuf, is_dir: bool, cx: &mut Context<Self>) {
        if is_dir {
            self.welcome_navigate(Some(path), cx);
        } else {
            self.open_path(path, cx);
        }
    }

    pub fn welcome_forget(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.recents.retain(|existing| existing != path);
        self.pinned_files.retain(|existing| existing != path);
        if self.welcome_selected.as_deref() == Some(path) {
            self.welcome_selected = None;
        }
        self.welcome_multi.remove(path);
        if self.welcome_anchor.as_deref() == Some(path) {
            self.welcome_anchor = None;
        }
        self.save_session();
        cx.notify();
    }

    pub fn welcome_toggle_pin(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Some(index) = self.pinned_files.iter().position(|pinned| pinned == path) {
            self.pinned_files.remove(index);
        } else {
            self.pinned_files.insert(0, path.to_path_buf());
            self.pinned_files.truncate(24);
        }
        self.save_session();
        cx.notify();
    }

    /// ResizablePanelGroup 拖完分隔条后的侧栏宽度写回并持久化。
    pub fn welcome_set_sidebar_width(&mut self, width: f32, cx: &mut Context<Self>) {
        let width = width.clamp(180.0, 420.0);
        if (self.welcome_sidebar_width - width).abs() > 0.5 {
            self.welcome_sidebar_width = width;
            self.save_session();
            cx.notify();
        }
    }

    pub fn toggle_ribbon_collapsed(&mut self, cx: &mut Context<Self>) {
        self.ribbon_collapsed = !self.ribbon_collapsed;
        self.save_session();
        cx.notify();
    }

    pub fn toggle_sheet_list(&mut self, cx: &mut Context<Self>) {
        self.show_sheet_list = !self.show_sheet_list;
        self.save_session();
        cx.notify();
    }

    pub fn toggle_file_tree(&mut self, cx: &mut Context<Self>) {
        self.show_file_tree = !self.show_file_tree;
        self.save_session();
        cx.notify();
    }

    pub fn toggle_focus_cell(&mut self, cx: &mut Context<Self>) {
        self.focus_cell = !self.focus_cell;
        self.save_session();
        cx.notify();
    }

    pub fn toggle_sheet_tabs(&mut self, cx: &mut Context<Self>) {
        self.show_sheet_tabs = !self.show_sheet_tabs;
        self.save_session();
        cx.notify();
    }

    /// 显示或隐藏窗口底部状态栏（设置 › 外观），立即生效并写入会话。
    pub fn set_show_status_bar(&mut self, show: bool, cx: &mut Context<Self>) {
        if self.show_status_bar != show {
            self.show_status_bar = show;
            self.save_session();
            cx.notify();
        }
    }

    /// 清除最近文件记录（设置 › 首页与文件树、应用菜单“清除最近记录”）。
    pub fn clear_recents(&mut self, cx: &mut Context<Self>) {
        if !self.recents.is_empty() {
            self.recents.clear();
            self.save_session();
            cx.notify();
        }
    }

    /// 清除收藏文件（设置 › 首页与文件树）。
    pub fn clear_pinned(&mut self, cx: &mut Context<Self>) {
        if !self.pinned_files.is_empty() {
            self.pinned_files.clear();
            self.save_session();
            cx.notify();
        }
    }

    /// 切换界面字体（None = 系统默认，设置 › 外观 › 字体），立即生效并写入会话。
    pub fn set_ui_font_family(&mut self, family: Option<String>, cx: &mut Context<Self>) {
        let family = family
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty() && name != "system");
        if self.ui_font_family != family {
            self.ui_font_family = family;
            self.save_session();
            cx.notify();
        }
    }

    /// 调整界面字号（11–16，默认 13），界面文字按 `字号 / 13` 等比缩放并写入会话。
    pub fn set_ui_font_size(&mut self, size: u32, cx: &mut Context<Self>) {
        let size = size.clamp(theme::MIN_UI_FONT_SIZE, theme::MAX_UI_FONT_SIZE);
        if self.ui_font_size != size {
            self.ui_font_size = size;
            self.save_session();
            cx.notify();
        }
    }

    /// 把界面字体/字号同步到全局 theme 与 gpui-component Theme（Rem 基准字号 / 根字体）。
    fn apply_ui_preferences(&mut self, cx: &mut Context<Self>) {
        let locale = crate::i18n::current_locale();
        let key = (self.ui_font_family.clone(), self.ui_font_size, locale);
        if self.ui_font_applied.as_ref() == Some(&key) {
            return;
        }
        self.ui_font_applied = Some(key.clone());
        theme::set_ui_font_family(key.0.clone());
        theme::set_ui_font_size(key.1);
        if cx.has_global::<gpui_component::Theme>() {
            let scale = theme::ui_scale();
            let family = theme::resolved_ui_font_family();
            let font_size = px(16.0 * scale);
            let mut changed = false;
            {
                let global = gpui_component::Theme::global_mut(cx);
                if global.font_family != family {
                    global.font_family = family;
                    changed = true;
                }
                if global.font_size != font_size {
                    global.font_size = font_size;
                    changed = true;
                }
            }
            if changed {
                cx.refresh_windows();
            }
        }
    }

    /// 切换当前工作簿的网格视图（普通 / 分页预览）。
    pub fn set_view_mode(&mut self, mode: excel::ViewMode, cx: &mut Context<Self>) {
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.excel.as_mut() {
                state.view_mode = mode;
                cx.notify();
            }
        }
    }

    pub fn active_view_mode(&self) -> excel::ViewMode {
        self.active_doc()
            .and_then(|doc| doc.excel.as_ref())
            .map(|state| state.view_mode)
            .unwrap_or(excel::ViewMode::Normal)
    }

    // ── 首页文件树 ──────────────────────────────────────────────────────────

    pub fn tree_toggle(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !self.tree_expanded.remove(path) {
            self.tree_expanded.insert(path.to_path_buf());
            self.tree_request_load(path, cx);
        }
        self.save_session();
        cx.notify();
    }

    /// 展开某文件夹及它下面所有子文件夹（SheetLens expandUnder）。同步遍历并顺手把读到的
    /// 列表填进缓存，展开后的行立刻可见；单个文件夹的异步读取见 `tree_request_load`。
    pub fn tree_expand_subtree(&mut self, path: &Path, cx: &mut Context<Self>) {
        fn walk(
            dir: &Path,
            expanded: &mut std::collections::HashSet<PathBuf>,
            nodes: &mut std::collections::HashMap<PathBuf, TreeNode>,
            budget: &mut usize,
        ) {
            if *budget == 0 {
                return;
            }
            *budget -= 1;
            let Ok(entries) = crate::home::tree::list_tree_directory(dir) else {
                nodes.insert(dir.to_path_buf(), TreeNode::Error);
                return;
            };
            let mut dirs: Vec<PathBuf> = entries
                .iter()
                .filter(|entry| entry.is_dir)
                .map(|entry| entry.path.clone())
                .collect();
            nodes.insert(dir.to_path_buf(), TreeNode::Ready(entries));
            dirs.sort();
            for child in dirs {
                if *budget == 0 {
                    break;
                }
                if expanded.insert(child.clone()) {
                    walk(&child, expanded, nodes, budget);
                }
            }
        }
        let mut budget = 2000usize;
        self.tree_expanded.insert(path.to_path_buf());
        let mut expanded = std::mem::take(&mut self.tree_expanded);
        let mut nodes = std::mem::take(&mut *self.tree_nodes.borrow_mut());
        walk(path, &mut expanded, &mut nodes, &mut budget);
        self.tree_expanded = expanded;
        *self.tree_nodes.borrow_mut() = nodes;
        self.save_session();
        cx.notify();
    }

    /// 读取一个文件夹并写入缓存（`TreeNode::Loading` → `Ready` / `Error`）。已有列表或正在读取时跳过；
    /// 同 SheetLens FileTree `load`：失败过的（Error）再展开会重读。
    pub(crate) fn tree_request_load(&mut self, path: &Path, cx: &mut Context<Self>) {
        if matches!(
            self.tree_nodes.borrow().get(path),
            Some(TreeNode::Ready(_)) | Some(TreeNode::Loading)
        ) {
            return;
        }
        self.tree_nodes
            .borrow_mut()
            .insert(path.to_path_buf(), TreeNode::Loading);
        self.tree_reload(path, cx);
        cx.notify();
    }

    /// 后台重新读取一个文件夹并覆盖缓存；旧列表在新列表到达前保留（同 SheetLens `load(path, keep)`）。
    pub(crate) fn tree_reload(&mut self, path: &Path, cx: &mut Context<Self>) {
        let target = path.to_path_buf();
        let for_read = target.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    crate::home::tree::read_tree_node(&for_read)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.tree_nodes.borrow_mut().insert(target.clone(), result);
                cx.notify();
            });
        })
        .detach();
    }

    /// 渲染期间发现已展开、但还没有读取记录的文件夹（会话恢复后第一次绘制）：立刻标成
    /// `Loading`（于是这一帧就画出“正在读取…”）并后台读取，每帧调用也只会发起一次。
    pub(crate) fn tree_ensure_loaded(&self, cx: &mut Context<Self>) {
        let missing: Vec<PathBuf> = {
            let nodes = self.tree_nodes.borrow();
            self.tree_expanded
                .iter()
                .filter(|path| !nodes.contains_key(*path))
                .cloned()
                .collect()
        };
        if missing.is_empty() {
            return;
        }
        {
            let mut nodes = self.tree_nodes.borrow_mut();
            for path in &missing {
                nodes.insert(path.clone(), TreeNode::Loading);
            }
        }
        for path in missing {
            let for_read = path.clone();
            cx.spawn(async move |this, cx| {
                let result = cx
                    .background_spawn(async move {
                        crate::home::tree::read_tree_node(&for_read)
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.tree_nodes.borrow_mut().insert(path.clone(), result);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// 文件树刷新：重新读取所有已展开的文件夹（保留旧列表直到新列表到达），搜索时重扫查询
    /// （同 SheetLens FileTree `refresh` / `refreshSearch`）。
    pub fn tree_refresh(&mut self, cx: &mut Context<Self>) {
        let open: Vec<PathBuf> = self.tree_expanded.iter().cloned().collect();
        for path in open {
            self.tree_reload(&path, cx);
        }
        if self.tree_searching && !self.tree_search.read(cx).value().trim().is_empty() {
            self.tree_search_changed(cx);
        }
        cx.notify();
    }

    /// 刷新一个文件夹及其下已展开的文件夹（行菜单的刷新，不折叠树；同 SheetLens `refreshFolder`），
    /// 搜索状态下一并重扫查询。
    pub fn tree_refresh_folder(&mut self, path: &Path, cx: &mut Context<Self>) {
        let open: Vec<PathBuf> = self
            .tree_expanded
            .iter()
            .filter(|other| other.as_path() == path || other.starts_with(path))
            .cloned()
            .collect();
        for folder in open {
            self.tree_reload(&folder, cx);
        }
        self.tree_reload(path, cx);
        self.rerun_tree_search_if_active(cx);
        cx.notify();
    }

    /// 文件树搜索框内容变化：去抖 200ms 后在后台扫描（同 SheetLens FileTree 的 query effect），
    /// 新查询清空折叠状态，同一查询重扫保留折叠。
    pub fn tree_search_changed(&mut self, cx: &mut Context<Self>) {
        let query = self.tree_search.read(cx).value().to_string();
        let text = query.trim().to_owned();
        self.tree_search_gen = self.tree_search_gen.wrapping_add(1);
        let generation = self.tree_search_gen;
        if text.is_empty() {
            self.tree_search_results.clear();
            self.tree_search_folded.clear();
            self.tree_search_searched.clear();
            self.tree_search_busy = false;
            cx.notify();
            return;
        }
        self.tree_search_busy = true;
        if self.tree_search_searched != text {
            self.tree_search_searched = text.clone();
            self.tree_search_folded.clear();
        }
        let roots = self.tree_roots.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(200))
                .await;
            let results = cx
                .background_spawn(async move {
                    crate::home::tree::tree_search_results(&roots, &text)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.tree_search_gen != generation {
                    return;
                }
                this.tree_search_results = results;
                this.tree_search_busy = false;
                cx.notify();
            });
        })
        .detach();
    }

    /// 折叠/展开搜索结果里的一个文件夹（不碰真实文件树的展开状态）。
    pub fn tree_search_toggle_fold(&mut self, key: &Path, cx: &mut Context<Self>) {
        if !self.tree_search_folded.remove(key) {
            self.tree_search_folded.insert(key.to_path_buf());
        }
        cx.notify();
    }

    fn rerun_tree_search_if_active(&mut self, cx: &mut Context<Self>) {
        if self.tree_searching && !self.tree_search.read(cx).value().trim().is_empty() {
            self.tree_search_changed(cx);
        }
    }

    /// 折叠某文件夹及它下面所有已展开的子文件夹（SheetLens collapseUnder）。
    pub fn tree_collapse_subtree(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.tree_expanded.remove(path) {
            self.tree_expanded
                .retain(|open| !open.starts_with(path));
            self.save_session();
        }
        cx.notify();
    }

    pub fn tree_collapse_all(&mut self, cx: &mut Context<Self>) {
        self.tree_expanded.clear();
        self.save_session();
        cx.notify();
    }

    pub fn tree_add_root(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !self.tree_roots.contains(&path) {
            self.tree_roots.push(path);
        }
        self.rerun_tree_search_if_active(cx);
        self.save_session();
        cx.notify();
    }

    pub fn tree_remove_root(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.tree_roots.retain(|root| root != path);
        self.tree_expanded
            .retain(|open| open != path && !open.starts_with(path));
        self.tree_nodes
            .borrow_mut()
            .retain(|key, _| key != path && !key.starts_with(path));
        if self
            .welcome_folder
            .as_ref()
            .is_some_and(|folder| folder.starts_with(path))
        {
            self.welcome_folder = None;
        }
        self.rerun_tree_search_if_active(cx);
        self.save_session();
        cx.notify();
    }

    pub fn tree_add_root_dialog(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t("welcome.chooseFolder").into()),
        });
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        this.tree_add_root(path, cx);
                    }
                }
                Ok(Err(err)) => {
                    this.error = Some(t_fmt("welcome.folderDialogFailed", &[&err.to_string()]));
                    cx.notify();
                }
                _ => {}
            });
        })
        .detach();
    }

    pub fn tree_set_searching(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if on {
            self.tree_searching = true;
            self.tree_search
                .update(cx, |state, cx| state.focus(window, cx));
            cx.notify();
        } else {
            self.tree_close_search(window, cx);
        }
    }

    pub fn tree_close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tree_searching = false;
        self.tree_search
            .update(cx, |state, cx| state.clean(window, cx));
        // clean() 可能不再触发 Change；显式清空搜索结果/去抖状态。
        self.tree_search_changed(cx);
        self.refocus_pending = true;
        cx.notify();
    }

    pub fn tree_open_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.open_path(path, cx);
    }

    /// 跳到某工作表的某个单元格并确保其可见（批注、查找结果共用）。
    pub fn jump_to(&mut self, sheet: &str, row: u32, col: u32, cx: &mut Context<Self>) {
        self.reset_cell_editor(true, cx);
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.excel.as_mut() {
                state.sheet_group = None;
                state.select_sheet(sheet);
                state.selection = Selection::cell(row, col);
                state.focus_at = Some((row, col));
                state.reveal();
            }
        }
        cx.notify();
    }

    /// Follows a cell hyperlink: a workbook location jumps like Find/notes do,
    /// an external target is handed to the system browser/opener.
    pub fn follow_hyperlink(&mut self, link: &peekpad_core::excel::HyperlinkCell, cx: &mut Context<Self>) {
        if let (Some(sheet), Some(row), Some(col)) = (link.sheet.as_deref(), link.to_row, link.to_col) {
            let resolved = self.active_doc().and_then(|doc| {
                let Document::Excel(book) = &doc.doc else {
                    return None;
                };
                let book = book.borrow();
                book.info
                    .sheets
                    .iter()
                    .find(|one| one.name.eq_ignore_ascii_case(sheet))
                    .map(|one| one.name.clone())
            });
            if let Some(name) = resolved {
                self.jump_to(&name, row, col, cx);
            }
            return;
        }
        if link.external && !link.target.trim().is_empty() {
            cx.open_url(link.target.trim());
        }
    }

    pub(crate) fn cycle_sheet(&mut self, dir: i32, cx: &mut Context<Self>) {
        self.reset_cell_editor(true, cx);
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let OpenDoc { doc, excel, .. } = doc;
        let (Document::Excel(book), Some(state)) = (&mut *doc, excel.as_mut()) else {
            return;
        };
        let book = book.borrow();
        // 同 SheetLens handleSheetStep：只走标签条上可见的表，两端停住不回绕
        let visible = state.visible_sheet_names(&book);
        let Some(at) = visible.iter().position(|name| name == &state.sheet) else {
            return;
        };
        let next = at as i32 + dir;
        if next < 0 || next >= visible.len() as i32 {
            return;
        }
        let name = visible[next as usize].clone();
        state.sheet_group = None;
        state.select_sheet(&name);
        cx.notify();
    }

    // ── 查找与定位 ──────────────────────────────────────────────────────────

    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_find(cx);
        let handle = self.find_input.read(cx).focus_handle.clone();
        window.focus(&handle, cx);
    }

    /// 打开查找面板并按当前输入重跑一次查找（不抢焦点，测试与菜单共用）。
    pub fn show_find(&mut self, cx: &mut Context<Self>) {
        self.find_open = true;
        let query = self.find_input.read(cx).text();
        self.run_find(&query, cx);
        cx.notify();
    }

    pub fn close_find(&mut self, cx: &mut Context<Self>) {
        if self.find_open {
            let query = self.find_input.read(cx).text();
            self.remember_find_query(&query);
            self.find_open = false;
            self.find_history_open = false;
            self.refocus_pending = true;
            cx.notify();
        }
    }

    /// 记住一次搜索关键词（最新在前、去重、最多 8 条，同 SheetLens `remember`）。
    fn remember_find_query(&mut self, query: &str) {
        let text = query.trim();
        if text.is_empty() || self.find_history.first().is_some_and(|first| first == text) {
            return;
        }
        if let Some(at) = self.find_history.iter().position(|item| item == text) {
            self.find_history.remove(at);
        }
        self.find_history.insert(0, text.to_owned());
        self.find_history.truncate(8);
    }

    pub fn toggle_find_history(&mut self, cx: &mut Context<Self>) {
        self.find_history_open = !self.find_history_open;
        cx.notify();
    }

    /// 从历史下拉选一条：填回搜索框并重新搜索。
    pub fn pick_find_history(&mut self, query: String, cx: &mut Context<Self>) {
        self.find_history_open = false;
        self.find_input
            .update(cx, |field, cx| field.set_value(query, cx));
        cx.notify();
    }

    fn run_find(&mut self, query: &str, cx: &mut Context<Self>) {
        let query = query.trim();
        self.find_hits.clear();
        self.find_index = None;
        if !query.is_empty() {
            let hits = if let Some(doc) = self.active_doc() {
                if let Document::Excel(book) = &doc.doc {
                    let book = book.borrow();
                    let matcher = Matcher::new(
                        query,
                        self.find_case_sensitive,
                        self.find_whole_cell,
                        self.find_regex,
                    );
                    let scope = match self.find_scope {
                        FindScope::Sheet => doc
                            .excel
                            .as_ref()
                            .map(|state| state.sheet.clone()),
                        FindScope::Workbook => None,
                    };
                    Some(book.search(scope.as_deref(), &matcher))
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(hits) = hits {
                self.find_hits = hits;
            }
        }
        cx.notify();
    }

    fn rerun_find(&mut self, cx: &mut Context<Self>) {
        let query = self.find_input.read(cx).text();
        self.run_find(&query, cx);
    }

    pub fn find_set_scope(&mut self, scope: FindScope, cx: &mut Context<Self>) {
        self.find_scope = scope;
        self.rerun_find(cx);
    }

    pub fn find_toggle_case(&mut self, cx: &mut Context<Self>) {
        self.find_case_sensitive = !self.find_case_sensitive;
        self.rerun_find(cx);
    }

    pub fn find_toggle_whole_cell(&mut self, cx: &mut Context<Self>) {
        self.find_whole_cell = !self.find_whole_cell;
        self.rerun_find(cx);
    }

    pub fn find_toggle_regex(&mut self, cx: &mut Context<Self>) {
        self.find_regex = !self.find_regex;
        self.rerun_find(cx);
    }

    pub fn find_step(&mut self, dir: i32, cx: &mut Context<Self>) {
        let count = self.find_hits.len();
        if count == 0 {
            return;
        }
        let next = match self.find_index {
            Some(index) => (index as i32 + dir).clamp(0, count as i32 - 1) as usize,
            None => {
                if dir >= 0 {
                    0
                } else {
                    count - 1
                }
            }
        };
        if Some(next) == self.find_index {
            return;
        }
        self.find_index = Some(next);
        if let Some(hit) = self.find_hits.get(next).cloned() {
            let query = self.find_input.read(cx).text();
            self.remember_find_query(&query);
            self.jump_to(&hit.sheet, hit.row, hit.col, cx);
        }
    }

    pub(crate) fn find_pick(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.find_hits.len() {
            return;
        }
        self.find_index = Some(index);
        let query = self.find_input.read(cx).text();
        self.remember_find_query(&query);
        self.find_history_open = false;
        let hit = self.find_hits[index].clone();
        self.jump_to(&hit.sheet, hit.row, hit.col, cx);
    }

    pub fn open_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.begin_goto(cx) {
            let handle = self.goto_input.read(cx).focus_handle.clone();
            window.focus(&handle, cx);
        }
    }

    /// 打开定位对话框（不抢焦点，返回是否成功打开：仅 Excel 标签可用）。
    pub fn begin_goto(&mut self, cx: &mut Context<Self>) -> bool {
        let is_excel = self
            .active_doc()
            .map(|doc| doc.excel.is_some())
            .unwrap_or(false);
        if !is_excel {
            return false;
        }
        self.goto_open = true;
        self.goto_error = None;
        self.goto_input.update(cx, |field, cx| field.clear(cx));
        cx.notify();
        true
    }

    pub(crate) fn close_goto(&mut self, cx: &mut Context<Self>) {
        if self.goto_open {
            self.goto_open = false;
            self.goto_error = None;
            self.refocus_pending = true;
            cx.notify();
        }
    }

    pub fn apply_goto(&mut self, cx: &mut Context<Self>) {
        let text = self.goto_input.read(cx).text();
        let text = text.trim().to_owned();
        if text.is_empty() {
            self.close_goto(cx);
            return;
        }
        let Some(target) = excel::parse_target(&text) else {
            self.goto_error = Some(t("goTo.invalidRef"));
            cx.notify();
            return;
        };
        match self.apply_go_target(&target, cx) {
            Ok(()) => {
                self.goto_open = false;
                self.goto_error = None;
                self.refocus_pending = true;
                cx.notify();
            }
            Err(name) => {
                self.goto_error = Some(t_fmt("goTo.noSheet", &[&name]));
                cx.notify();
            }
        }
    }

    /// 把解析出的定位目标应用到当前工作簿（定位对话框与名称框共用，同 SheetLens
    /// `handleGoTarget`）：可切到另一个可见工作表；支持单元格/区域/整行/整列与逗号分隔多区域。
    /// 工作表不存在时返回 Err(表名)。
    pub(crate) fn apply_go_target(
        &mut self,
        target: &excel::GoTarget,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let target_sheet = {
            let Some(doc) = self.active_doc() else {
                return Ok(());
            };
            let (Document::Excel(book), Some(state)) = (&doc.doc, doc.excel.as_ref()) else {
                return Ok(());
            };
            match &target.sheet {
                Some(name) => {
                    let book_ref = book.borrow();
                    let found = state
                        .visible_sheet_names(&book_ref)
                        .into_iter()
                        .find(|sheet| sheet == name);
                    match found {
                        Some(sheet) => Some(sheet),
                        None => return Err(name.clone()),
                    }
                }
                None => None,
            }
        };
        let switching = target_sheet.as_deref().is_some_and(|sheet| {
            self.active_doc()
                .and_then(|doc| doc.excel.as_ref())
                .is_some_and(|state| state.sheet != sheet)
        });
        if switching {
            self.reset_cell_editor(true, cx);
        }
        let Some(doc) = self.active_doc_mut() else {
            return Ok(());
        };
        let Some(state) = doc.excel.as_mut() else {
            return Ok(());
        };
        if let Some(sheet) = target_sheet {
            if state.sheet != sheet {
                state.sheet_group = None;
                state.select_sheet(&sheet);
            }
        }
        let (rows, cols) = match state.metrics.as_ref() {
            Some(m) if !switching => (m.sheet_rows(), m.sheet_cols()),
            _ => (u32::MAX, u32::MAX),
        };
        let clamp_row = |row: u32| row.min(rows.saturating_sub(1));
        let clamp_col = |col: u32| col.min(cols.saturating_sub(1));
        let current = state.selection.clone();
        let build = |area: &excel::GoArea| -> Selection {
            match *area {
                excel::GoArea::Cells { anchor, focus } => Selection {
                    kind: SelectionKind::Cells,
                    anchor: (clamp_row(anchor.0), clamp_col(anchor.1)),
                    focus: (clamp_row(focus.0), clamp_col(focus.1)),
                    bounds: None,
                },
                excel::GoArea::Rows { from, to } => Selection {
                    kind: SelectionKind::Rows,
                    anchor: (clamp_row(from), current.anchor.1),
                    focus: (clamp_row(to), current.anchor.1),
                    bounds: None,
                },
                excel::GoArea::Cols { from, to } => Selection {
                    kind: SelectionKind::Cols,
                    anchor: (current.anchor.0, clamp_col(from)),
                    focus: (current.anchor.0, clamp_col(to)),
                    bounds: None,
                },
            }
        };
        let mut areas = target.areas.iter();
        if let Some(first) = areas.next() {
            state.selection = build(first);
            state.focus_at = Some(state.selection.anchor);
            state.extra_selections = areas.map(build).collect();
            state.reveal();
        }
        cx.notify();
        Ok(())
    }

    /// 公式栏名称框当前应显示的选区引用。
    pub(crate) fn selection_reference(&self) -> Option<String> {
        let state = self.active_doc()?.excel.as_ref()?;
        let (row, col) = state.selection.anchor;
        Some(
            state
                .metrics
                .as_ref()
                .map(|m| match state.selection.kind {
                    SelectionKind::All => state.selection.reference(m.sheet_rows()),
                    _ => state.selection.reference(m.rows()),
                })
                .unwrap_or_else(|| excel::cell_reference(row, col)),
        )
    }

    /// 点击名称框进入输入（同 SheetLens FormulaBar：聚焦后输入 A1 / Sheet1!A1 跳转）。
    pub fn begin_formula_name_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(reference) = self.selection_reference() else {
            return;
        };
        self.formula_name_editing = true;
        self.formula_name_input.update(cx, |field, cx| {
            field.placeholder = reference.into();
            field.clear(cx);
        });
        let handle = self.formula_name_input.read(cx).focus_handle.clone();
        window.focus(&handle, cx);
        cx.notify();
    }

    /// 退出名称框输入并还原成当前选区引用（Esc、失焦或解析失败）。
    pub fn cancel_formula_name(&mut self, cx: &mut Context<Self>) {
        if self.formula_name_editing {
            self.formula_name_editing = false;
            self.formula_name_input.update(cx, |field, cx| field.clear(cx));
            self.refocus_pending = true;
            cx.notify();
        }
    }

    /// 名称框回车：可解析的引用跳转过去；非法引用或不存在的工作表安静还原（同 SheetLens）。
    pub fn apply_formula_name(&mut self, cx: &mut Context<Self>) {
        let text = self.formula_name_input.read(cx).text();
        let text = text.trim().to_owned();
        let jumped = match excel::parse_target(&text) {
            Some(target) => self.apply_go_target(&target, cx).is_ok(),
            None => false,
        };
        if jumped {
            self.formula_name_editing = false;
            self.formula_name_input.update(cx, |field, cx| field.clear(cx));
            self.refocus_pending = true;
            cx.notify();
        } else {
            self.cancel_formula_name(cx);
        }
    }

    pub fn zoom_by(&mut self, delta: f64, cx: &mut Context<Self>) {
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.excel.as_mut() {
                if let Some(m) = state.metrics.clone() {
                    let next = state.zoom + delta;
                    excel::set_zoom(state, &m, next, None);
                    cx.notify();
                }
            }
        }
    }

    /// 拖拽列宽/行高时的贯穿黑线与尺寸读数框。
    pub(crate) fn render_resize_guide(&self, _cx: &mut Context<Self>) -> Option<AnyElement> {
        let guide = self.resize_guide?;
        let m = self.active_doc()?.excel.as_ref()?.metrics.as_ref()?;
        let label = if guide.col {
            let chars = ((guide.size + 0.5) / m.mdw - (128.0 / m.mdw).floor() / 256.0).max(0.0);
            t_fmt(
                "grid.resizeColumnWidth",
                &[&format!("{chars:.2}"), &format!("{:.0}", guide.size)],
            )
        } else {
            let points = guide.size * 0.75;
            t_fmt(
                "grid.resizeRowHeight",
                &[&format!("{points:.2}"), &format!("{:.0}", guide.size)],
            )
        };
        let line = if guide.col {
            div()
                .absolute()
                .left(px(guide.at))
                .top(px(guide.from))
                .w(px(1.0))
                .h(px((guide.to - guide.from).max(0.0)))
                .bg(rgb(0x000000))
        } else {
            div()
                .absolute()
                .left(px(guide.from))
                .top(px(guide.at))
                .w(px((guide.to - guide.from).max(0.0)))
                .h(px(1.0))
                .bg(rgb(0x000000))
        };
        let readout = div()
            .id("resize-readout")
            .absolute()
            .left(px(guide.x))
            .top(px(guide.y))
            .border_1()
            .border_color(rgb(0x000000))
            .bg(rgb(0xffffe1))
            .px(px(6.0))
            .py(px(4.0))
            .text_size(theme::ui_px(11.0))
            .line_height(relative(1.25))
            .text_color(rgb(0x000000))
            .whitespace_nowrap()
            .child(label);
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .child(line)
                .child(readout)
                .into_any_element(),
        )
    }

    /// 状态栏缩放滑块：按指针在轨道上的比例设置缩放。
    pub fn zoom_slider_to(&mut self, x: f32, cx: &mut Context<Self>) {
        let (left, _, width, _) = self.zoom_track_rect.get();
        if width <= 1.0 {
            return;
        }
        let ratio = ((x - left) / width).clamp(0.0, 1.0) as f64;
        let zoom = excel::MIN_ZOOM + ratio * (excel::MAX_ZOOM - excel::MIN_ZOOM);
        let zoom = (zoom * 100.0).round() / 100.0;
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.excel.as_mut() {
                if let Some(m) = state.metrics.clone() {
                    excel::set_zoom(state, &m, zoom, None);
                    cx.notify();
                }
            }
        }
    }

    /// 视图选项卡百分比预设（50/75/100/125/150/200）。
    pub fn zoom_to_percent(&mut self, percent: u32, cx: &mut Context<Self>) {
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.excel.as_mut() {
                if let Some(m) = state.metrics.clone() {
                    excel::set_zoom(state, &m, percent as f64 / 100.0, None);
                    cx.notify();
                }
            }
        }
    }

    pub fn zoom_reset(&mut self, cx: &mut Context<Self>) {
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.excel.as_mut() {
                if let Some(m) = state.metrics.clone() {
                    excel::set_zoom(state, &m, 1.0, None);
                    cx.notify();
                }
            }
        }
    }

    pub fn zoom_to_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.excel.as_mut() {
                if let Some(m) = state.metrics.clone() {
                    excel::zoom_to_selection(state, &m);
                    cx.notify();
                }
            }
        }
    }

    // ── PDF / 图片 ──────────────────────────────────────────────────────────

    pub fn pdf_page_by(&mut self, delta: i32, cx: &mut Context<Self>) {
        if let Some(doc) = self.active_doc_mut() {
            let count = match &doc.doc {
                Document::Pdf(pdf) => pdf.page_count(),
                _ => return,
            };
            if let Some(state) = doc.pdf.as_mut() {
                let next = state.page as i32 + delta;
                state.page = next.clamp(0, count.saturating_sub(1) as i32) as usize;
                cx.notify();
            }
        }
    }

    pub fn pdf_zoom_by(&mut self, delta: f32, cx: &mut Context<Self>) {
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.pdf.as_mut() {
                state.zoom =
                    (state.zoom + delta).clamp(pdf::MIN_PDF_ZOOM, pdf::MAX_PDF_ZOOM);
                state.zoom = (state.zoom * 100.0).round() / 100.0;
                cx.notify();
            }
        }
    }

    pub fn pdf_zoom_reset(&mut self, cx: &mut Context<Self>) {
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.pdf.as_mut() {
                state.zoom = 1.0;
                cx.notify();
            }
        }
    }

    pub fn image_fit(&mut self, cx: &mut Context<Self>) {
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.image.as_mut() {
                state.zoom = None;
                cx.notify();
            }
        }
    }

    fn image_natural(&self, window: &Window) -> (Option<(u32, u32)>, (f32, f32)) {
        let viewport = window.viewport_size();
        let viewport = (viewport.width.as_f32(), viewport.height.as_f32());
        let natural = self
            .active_doc()
            .and_then(|doc| match &doc.doc {
                Document::Image(image) => Some((image.width, image.height)),
                _ => None,
            })
            .unwrap_or((None, None));
        let natural = match natural {
            (Some(w), Some(h)) => Some((w, h)),
            _ => None,
        };
        (natural, viewport)
    }

    pub fn image_zoom_by(&mut self, delta: f32, window: &mut Window, cx: &mut Context<Self>) {
        let (natural, viewport) = self.image_natural(window);
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.image.as_mut() {
                let current = state.effective_zoom(natural, viewport);
                let next = (current + delta)
                    .clamp(image::MIN_IMAGE_ZOOM, image::MAX_IMAGE_ZOOM);
                state.zoom = Some((next * 100.0).round() / 100.0);
                cx.notify();
            }
        }
    }

    pub fn image_zoom_to(&mut self, scale: f32, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.image.as_mut() {
                state.zoom = Some(scale.clamp(image::MIN_IMAGE_ZOOM, image::MAX_IMAGE_ZOOM));
                cx.notify();
            }
        }
    }

    // ── 渲染 ────────────────────────────────────────────────────────────────

    /// 切换界面语言：更新线程局部语言、刷新输入框占位符并写入会话。
    pub fn set_locale(&mut self, locale: crate::i18n::Locale, cx: &mut Context<Self>) {
        self.locale = locale;
        crate::i18n::set_locale(locale);
        // 占位符在下一帧渲染时用 window 刷新（gpui-component InputState 需要 window）。
        self.save_session();
        cx.notify();
    }

    pub(crate) fn refresh_placeholders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::i18n::t;
        let find = t("search.placeholder");
        self.find_input.update(cx, |field, cx| {
            field.placeholder = find.into();
            cx.notify();
        });
        let goto = t("formulaBar.referencePlaceholder");
        self.goto_input.update(cx, |field, cx| {
            field.placeholder = goto.clone().into();
            cx.notify();
        });
        if !self.formula_name_editing {
            self.formula_name_input.update(cx, |field, cx| {
                field.placeholder = goto.clone().into();
                cx.notify();
            });
        }
        let search = t("welcome.searchFiles");
        self.welcome_search.update(cx, |state, cx| {
            state.set_placeholder(search, window, cx);
        });
        let tree_search = t("tree.search");
        self.tree_search.update(cx, |state, cx| {
            state.set_placeholder(tree_search, window, cx);
        });
        let settings_search = t("settings.searchPlaceholder");
        self.settings_search.update(cx, |state, cx| {
            state.set_placeholder(settings_search, window, cx);
        });
        let shortcut_placeholder = t("shortcuts.searchShortcuts");
        self.shortcut_search.update(cx, |field, cx| {
            field.placeholder = shortcut_placeholder.into();
            cx.notify();
        });
        let filter = t("sheets.filter");
        self.sheet_filter.update(cx, |field, cx| {
            field.placeholder = filter.clone().into();
            cx.notify();
        });
        self.sheet_list_filter.update(cx, |field, cx| {
            field.placeholder = filter.clone().into();
            cx.notify();
        });
        self.unhide_filter.update(cx, |field, cx| {
            field.placeholder = filter.clone().into();
            cx.notify();
        });
        let filter_values = t("filter.searchValues");
        self.filter_search.update(cx, |field, cx| {
            field.placeholder = filter_values.into();
            cx.notify();
        });
        if self.tree_renaming.is_none() {
            self.tree_rename_input.update(cx, |field, cx| {
                field.placeholder = "".into();
                cx.notify();
            });
        }
    }

    fn render_excel_body(
        &mut self,
        grid_paint: Option<excel::GridPaint>,
        grid_viewport: Rc<StdCell<(f32, f32)>>,
        grid_origin: Rc<StdCell<(f32, f32)>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let reference = self.selection_reference().unwrap_or_default();
        // 选区 (引用) 一变就收起展开的公式栏值区（同 SheetLens FormulaBar useEffect [reference]）。
        if reference != self.formula_last_reference {
            self.formula_last_reference = reference.clone();
            self.formula_expanded = false;
        }
        // 名称框失焦（点击别处）时退出输入并还原成当前引用。
        if self.formula_name_editing
            && !self
                .formula_name_input
                .read(cx)
                .focus_handle
                .is_focused(window)
        {
            self.formula_name_editing = false;
            self.formula_name_input.update(cx, |field, cx| field.clear(cx));
        }
        let value = self
            .active_doc()
            .and_then(|doc| doc.excel.as_ref())
            .zip(grid_paint.as_ref())
            .map(|(state, g)| {
                let (row, col) = state.selection.anchor;
                excel::selected_text(g, row, col)
            })
            .unwrap_or_default();

        let grid_canvas = canvas(
            move |bounds, _window, _cx| {
                grid_origin.set((bounds.origin.x.as_f32(), bounds.origin.y.as_f32()));
                grid_viewport.set((bounds.size.width.as_f32(), bounds.size.height.as_f32()));
            },
            move |bounds, _state, window, cx| {
                if let Some(paint_data) = &grid_paint {
                    excel::paint(bounds, paint_data, window, cx);
                }
            },
        )
        .size_full();

        let mut grid_area = div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(grid_canvas);
        if let Some(vertical_bar) = ui::panels::scrollbar::render_grid_vertical(self, cx) {
            grid_area = grid_area.child(vertical_bar);
        }
        let grid_area = grid_area
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    this.on_grid_mouse_down(ev, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    this.commit_size_box_if_focused(window, cx);
                    window.focus(&this.focus_handle, cx);
                    this.on_grid_right_click(ev, cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                this.on_grid_mouse_move(ev, window, cx)
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _window, cx| this.end_drag(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _window, cx| this.end_drag(cx)),
            )
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _window, cx| {
                this.on_grid_scroll(ev, cx)
            }));

        let mut row = div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .child(if self.show_sheet_list {
                div()
                    .flex()
                    .flex_shrink_0()
                    .h_full()
                    .child(
                        div()
                            .w(px(self.sheet_sidebar_width))
                            .h_full()
                            .flex_shrink_0()
                            .child(ui::panels::sheet_sidebar::render(self, cx)),
                    )
                    .child(
                        div()
                            .id("sheet-sidebar-resize")
                            .w(px(4.0))
                            .h_full()
                            .flex_shrink_0()
                            .bg(transparent_black())
                            .cursor_col_resize()
                            .hover(|style| style.bg(theme::foreground().alpha(0.15)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    this.start_panel_resize(
                                        PanelKind::SheetSidebar,
                                        ev.position.x.as_f32(),
                                    );
                                    cx.notify();
                                }),
                            ),
                    )
            } else {
                div()
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(grid_area)
                    .child(if self.show_sheet_tabs {
                        ui::panels::sheet_tabs::render(self, window, cx).into_any_element()
                    } else if self
                        .active_doc()
                        .and_then(|doc| doc.excel.as_ref())
                        .is_some_and(|state| state.split.is_some())
                    {
                        // 标签隐藏时拆分的横向滚动条移到网格底部 16px 的条里（同 SheetLens）。
                        ui::panels::sheet_tabs::render_split_hbar_footer(self, cx)
                    } else {
                        div().into_any_element()
                    }),
            );
        if self.find_open {
            row = row.child(
                div()
                    .id("find-panel-resize")
                    .w(px(4.0))
                    .h_full()
                    .flex_shrink_0()
                    .bg(transparent_black())
                    .cursor_col_resize()
                    .hover(|style| style.bg(theme::foreground().alpha(0.15)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.start_panel_resize(PanelKind::Find, ev.position.x.as_f32());
                            cx.notify();
                        }),
                    ),
            );
            row = row.child(self.render_find_panel(cx));
        }

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(ui::panels::ribbon::render(self, window, cx))
            .child(ui::panels::formula_bar::render(
                if self.formula_name_editing {
                    Some(self.formula_name_input.clone())
                } else {
                    None
                },
                &reference,
                &value,
                self.formula_expanded,
                cx,
            ))
            .child(row)
    }
}

/// 会话文件里按条目增删合并的列表键（最近文件、收藏、文件树根目录、展开项）。
const SESSION_LIST_KEYS: [&str; 4] = ["recent", "pinned", "root", "tree_open"];
/// 会话文件里按主题（值中第一个 '\t' 之前的部分）分组的映射键（树别名、固定工作表）。
const SESSION_MAP_KEYS: [&str; 2] = ["tree_name", "sheet_pin"];

/// 会话文件认识的键（未知/旧版残留键不参与合并，也不再写回）。
fn is_session_key(key: &str) -> bool {
    matches!(
        key,
        "recent" | "pinned" | "root" | "tree_open" | "tree_name" | "sheet_pin"
            | "welcome_list" | "welcome_category" | "welcome_view" | "welcome_folder"
            | "welcome_view_scale" | "welcome_sort" | "welcome_listed_sort" | "welcome_columns"
            | "welcome_columns_v2" | "tree_auto_locate"
            | "welcome_sidebar" | "ribbon" | "sheet_list" | "sheet_tabs" | "file_tree"
            | "status_bar" | "focus_cell" | "locale" | "ui_font" | "ui_font_size"
            | "update_check" | "update_interval"
            | "update_download" | "mark_color" | "font_color" | "recent_colors"
    )
}

fn parse_session_entries(body: &str) -> Vec<(String, String)> {
    body.lines()
        .filter_map(|line| line.split_once('='))
        .filter(|(key, _)| is_session_key(key))
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

/// 三路合并会话条目：`base` 是本窗口加载/上次保存时的基线，`mine` 是当前状态，
/// `theirs` 是磁盘现有内容。同进程多个窗口共用一个会话文件时，彼此的改动都能保留，
/// 本窗口的删除与修改也生效。
fn merge_session_entries(
    base: &[(String, String)],
    mine: &[(String, String)],
    theirs: &[(String, String)],
) -> Vec<(String, String)> {
    type Group = (String, Vec<(String, String)>);
    fn group_id(key: &str, value: &str) -> String {
        if SESSION_MAP_KEYS.contains(&key) {
            let subject = value.split_once('\t').map_or(value, |(path, _)| path);
            format!("{key}\t{subject}")
        } else {
            key.to_owned()
        }
    }
    fn groups(entries: &[(String, String)]) -> Vec<Group> {
        let mut out: Vec<Group> = Vec::new();
        for (key, value) in entries {
            let id = group_id(key, value);
            match out.iter_mut().find(|(existing, _)| *existing == id) {
                Some((_, lines)) => lines.push((key.clone(), value.clone())),
                None => out.push((id, vec![(key.clone(), value.clone())])),
            }
        }
        out
    }
    fn find<'a>(groups: &'a [Group], id: &str) -> Option<&'a [(String, String)]> {
        groups
            .iter()
            .find(|(existing, _)| existing == id)
            .map(|(_, lines)| lines.as_slice())
    }
    let base_groups = groups(base);
    let theirs_groups = groups(theirs);
    let mine_groups = groups(mine);
    let mut out: Vec<(String, String)> = Vec::new();
    for (id, mine_lines) in &mine_groups {
        let key = mine_lines[0].0.as_str();
        let base_lines = find(&base_groups, id).unwrap_or(&[]);
        let theirs_lines = find(&theirs_groups, id).unwrap_or(&[]);
        if SESSION_LIST_KEYS.contains(&key) {
            out.extend(merge_session_list(base_lines, mine_lines, theirs_lines));
        } else if mine_lines.as_slice() == base_lines {
            // 本窗口没动过这一项：沿用磁盘上的值（可能被另一个窗口改过或删掉）
            out.extend(theirs_lines.iter().cloned());
        } else {
            out.extend(mine_lines.iter().cloned());
        }
    }
    // 另一个窗口新增的映射项/键：本窗口与基线都没有时并入
    for (id, theirs_lines) in &theirs_groups {
        if mine_groups.iter().any(|(group, _)| group == id)
            || base_groups.iter().any(|(group, _)| group == id)
        {
            continue;
        }
        if theirs_lines
            .first()
            .is_some_and(|(key, _)| is_session_key(key))
        {
            out.extend(theirs_lines.iter().cloned());
        }
    }
    out
}

/// 列表型键的合并：本窗口新增的条目放在最前（最近/收藏/根目录保持“新的在前”），
/// 本窗口删除的条目去掉，其余（含其他窗口新增的）保留。
fn merge_session_list(
    base: &[(String, String)],
    mine: &[(String, String)],
    theirs: &[(String, String)],
) -> Vec<(String, String)> {
    // Keep this window's order (reopening a recent file moves it to the top),
    // then append only entries another window added since the shared baseline;
    // entries this window removed stay removed.
    let mut out: Vec<(String, String)> = mine.to_vec();
    for line in theirs {
        if !out.contains(line) && !base.contains(line) {
            out.push(line.clone());
        }
    }
    out
}

fn default_session_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("LOCALAPPDATA"))?;
    Some(PathBuf::from(base).join("peekpad").join("session.txt"))
}

fn estimate_grid_viewport(window: &Window, sidebar: bool) -> (f64, f64) {
    let viewport = window.viewport_size();
    let side = if sidebar { 240.0 + 1.0 } else { 0.0 };
    let width = viewport.width.as_f32() as f64 - side;
    let height = viewport.height.as_f32() as f64 - (40.0 + 142.0 + 28.0 + 26.0 + 24.0);
    (width.max(200.0), height.max(120.0))
}

impl Render for Peekpad {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.apply_ui_preferences(cx);
        self.cell_editor_opened_by_click = false;
        self.cell_editor_box.set(None);
        if self.cell_editor_focus_pending {
            self.cell_editor_focus_pending = false;
            if self.cell_editor.is_some() {
                let handle = self.cell_editor_input.read(cx).focus_handle.clone();
                window.focus(&handle, cx);
            }
        }
        if let Some(editor) = self.cell_editor.as_ref() {
            let valid = self.active_doc().is_some_and(|doc| {
                doc.path == editor.path
                    && doc
                        .excel
                        .as_ref()
                        .is_some_and(|state| state.sheet == editor.sheet)
            });
            if !valid {
                self.cell_editor = None;
                self.cell_editor_kept_selection = None;
                self.refocus_pending = true;
            }
        }
        // 标签条布局变化后补一帧：滚动条 max_offset 在 prepaint 才更新，
        // 下一帧才能正确决定是否显示“已打开的文件”溢出按钮。
        let layout_key = (
            self.docs.len(),
            window.viewport_size().width.as_f32() as i32,
            self.show_file_tree,
            self.file_tree_width as i32,
        );
        if self.file_tabs_layout_key.get() != layout_key {
            self.file_tabs_layout_key.set(layout_key);
            window.on_next_frame(|window, _| window.refresh());
        }
        // 拆分时标签行的宽度约束取决于拆分线位置与标签条 max_offset（决定省略号/箭头按钮
        // 是否出现），两者都在 prepaint 才更新；变化后补一帧让标签区与拆分横条对齐。
        let split_x_key = self
            .active_doc()
            .and_then(|doc| doc.excel.as_ref())
            .and_then(|state| {
                let m = state.metrics.as_ref()?;
                let split = state.split?;
                if split.x_doc <= 0.001 {
                    return None;
                }
                excel::split_layout(state, m, state.viewport_size())
            })
            .map(|layout| (layout.split_x * 100.0) as i64)
            .unwrap_or(-1);
        let sheet_tabs_key = (
            split_x_key,
            (self.sheet_tab_scroll.max_offset().x.as_f32() * 100.0) as i64,
        );
        if self.sheet_tabs_layout_key.get() != sheet_tabs_key {
            self.sheet_tabs_layout_key.set(sheet_tabs_key);
            window.on_next_frame(|window, _| window.refresh());
        }
        if self.refocus_pending {
            window.focus(&self.focus_handle, cx);
            self.refocus_pending = false;
        }
        if self.placeholders_locale != crate::i18n::current_locale() {
            self.refresh_placeholders(window, cx);
            self.placeholders_locale = crate::i18n::current_locale();
        }
        self.sync_ribbon_size_input(window, cx);
        let title = match self.active_doc() {
            Some(doc) => format!("{} — {}", doc.name, APP_NAME),
            None => APP_NAME.to_owned(),
        };
        window.set_window_title(&title);

        let viewport_est = estimate_grid_viewport(window, self.show_sheet_list);

        // 当前 Excel 文档：懒加载版式并抓取可见单元格快照
        let mut grid_paint: Option<excel::GridPaint> = None;
        let mut grid_viewport: Option<Rc<StdCell<(f32, f32)>>> = None;
        let mut grid_origin: Option<Rc<StdCell<(f32, f32)>>> = None;
        let mut remote_media_requests: Vec<(PathBuf, String, String)> = Vec::new();
        if let Some(index) = self.active {
            if let Some(OpenDoc {
                path,
                doc,
                excel,
                pdf,
                ..
            }) = self.docs.get_mut(index)
            {
                if let (Document::Excel(book), Some(state)) = (&mut *doc, excel.as_mut()) {
                    let mut book = book.borrow_mut();
                    state.ensure_metrics(&mut book, window);
                    if state.focus_at.is_some_and(|at| at != state.selection.anchor) {
                        state.focus_at = None;
                    }
                    state.ensure_shape_media(path);
                    for (key, url) in state.take_remote_media_requests() {
                        remote_media_requests.push((path.clone(), key, url));
                    }
                    excel::maintain_void(state, viewport_est);
                    if state.reveal_pending {
                        if let Some(m) = state.metrics.clone() {
                            excel::ensure_selection_visible(state, &m);
                            state.reveal_pending = false;
                        }
                    }
                    let viewport = {
                        let (w, h) = state.viewport.get();
                        if w > 0.0 && h > 0.0 {
                            (w as f64, h as f64)
                        } else {
                            viewport_est
                        }
                    };
                    grid_paint = excel::prepare(&mut book, state, viewport);
                    if let Some(g) = grid_paint.as_mut() {
                        g.focus_cell = self.focus_cell;
                    }
                    grid_viewport = Some(state.viewport.clone());
                    grid_origin = Some(state.origin.clone());
                }
                if let (Document::Pdf(pdf_doc), Some(state)) = (&*doc, pdf.as_mut()) {
                    state.ensure_rendered(pdf_doc);
                }
            }
        }
        // 远程外链图片在后台抓取，完成后写回对应文档并触发重绘。
        for (doc_path, key, url) in remote_media_requests {
            cx.spawn(async move |this, cx| {
                let fetched = cx
                    .background_spawn(async move {
                        crate::remote_media::fetch_image_blocking(&url)
                    })
                    .await;
                let Some(image) = fetched else {
                    return;
                };
                let _ = this.update(cx, |this, cx| {
                    let Some(doc) = this.docs.iter_mut().find(|doc| doc.path == doc_path)
                    else {
                        return;
                    };
                    let Some(state) = doc.excel.as_mut() else {
                        return;
                    };
                    let map = Rc::make_mut(&mut state.shape_media);
                    map.insert(key, image);
                    cx.notify();
                });
            })
            .detach();
        }

        let mut main_col = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(ui::panels::file_tabs::render(self, cx));

        if let Some(error) = self.error.clone() {
            main_col = main_col.child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .border_b_1()
                    .border_color(theme::border())
                    .bg(theme::destructive().alpha(0.1))
                    .px(px(12.0))
                    .py(px(4.0))
                    .text_size(theme::ui_px(11.0))
                    .text_color(theme::destructive())
                    .child(div().min_w_0().truncate().child(error))
                    .child(
                        div()
                            .id("error-dismiss")
                            .flex_shrink_0()
                            .underline()
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.error = None;
                                cx.notify();
                            }))
                            .child(t("toolbar.close")),
                    ),
            );
        }

        let cell_editor_overlay = self.render_cell_editor(grid_paint.as_ref(), window, cx);
        let body: AnyElement = match self.active {
            Some(index) => {
                let is_excel = self
                    .docs
                    .get(index)
                    .map(|doc| doc.excel.is_some())
                    .unwrap_or(false);
                if is_excel {
                    self.render_excel_body(
                        grid_paint,
                        grid_viewport.expect("grid viewport cell"),
                        grid_origin.expect("grid origin cell"),
                        window,
                        cx,
                    )
                    .into_any_element()
                } else {
                    let base_dir = self.docs[index].path.parent().map(std::path::Path::to_path_buf);
                    let content = match &self.docs[index].doc {
                        Document::Text(text) => text_views::render_text(text),
                        Document::Markdown(markdown) => {
                            text_views::render_markdown(markdown, base_dir.as_deref())
                        }
                        Document::Html(html) => {
                            text_views::render_html(html, base_dir.as_deref())
                        }
                        Document::Binary(binary) => text_views::render_binary(binary),
                        Document::Pdf(_) => pdf::render(self, cx),
                        Document::Image(_) => image::render(self, window, cx),
                        Document::Excel(_) => unreachable!(),
                    };
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .child(div().flex().flex_1().min_h_0().child(content))
                        .into_any_element()
                }
            }
            None => ui::pages::welcome::render(self, window, cx).into_any_element(),
        };
        main_col = main_col.child(body);

        let goto_overlay = if self.goto_open {
            Some(self.render_goto_overlay(cx))
        } else {
            None
        };
        let context_overlay = self
            .context_menu
            .clone()
            .map(|menu| self.render_grid_context_menu(&menu, window, cx));
        let note_overlay = self.render_note_preview(window, cx);
        let hover_overlay = self.render_hover_tip(window, cx);
        let resize_overlay = self.render_resize_guide(cx);
        let mini_overlay = self.render_mini_toolbar(window, cx);
        let font_menu_overlay = self.render_font_menu(window, cx);
        let ribbon_font_overlay = self.render_ribbon_font_menu(window, cx);
        let value_list_overlay = self
            .value_list
            .clone()
            .map(|popup| self.render_value_list(&popup, window, cx));
        let palette_overlay = self
            .palette
            .map(|popup| self.render_color_palette(popup, window, cx));
        let filter_overlay = self
            .filter_popup
            .clone()
            .map(|popup| self.render_filter_popup(popup, window, cx));
        let sheet_drop_overlay = self.render_sheet_tab_drop();
        let popup_overlays = self.render_popup_menu(window, cx);
        let sheet_list_overlay = self.render_sheet_list_menu(window, cx);
        let unhide_overlay = self.render_unhide_dialog(window, cx);
        let shortcuts_overlay = self.render_shortcuts_dialog(window, cx);
        let tree_panel = if self.show_file_tree
            && self
                .active_doc()
                .is_some_and(|doc| doc.excel.is_some())
        {
            div()
                .flex()
                .flex_shrink_0()
                .h_full()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w(px(self.file_tree_width))
                        .h_full()
                        .flex_shrink_0()
                        .bg(theme::sidebar())
                        .border_r_1()
                        .border_color(theme::border())
                        .child(ui::pages::welcome::render_file_tree(self, true, cx)),
                )
                .child(
                    div()
                        .id("file-tree-resize")
                        .w(px(4.0))
                        .h_full()
                        .flex_shrink_0()
                        .bg(transparent_black())
                        .cursor_col_resize()
                        .hover(|style| style.bg(theme::foreground().alpha(0.15)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.start_panel_resize(
                                    PanelKind::FileTree,
                                    ev.position.x.as_f32(),
                                );
                                cx.notify();
                            }),
                        ),
                )
        } else {
            div()
        };
        let settings_overlay = if self.settings_open {
            if self.settings_search_reset {
                self.settings_search_reset = false;
                self.settings_search
                    .update(cx, |state, cx| state.set_value("", window, cx));
            }
            Some(self.render_settings_dialog(window, cx))
        } else {
            None
        };

        // 文件标签跨窗口拖拽：指针移出本窗口后，按悬停命中的 div 鼠标监听不再触发，
        // 这里在画布绘制阶段直接注册原始鼠标监听，持续收到捕获期间的移动与松手
        //（越界时坐标可为负或超出视口）。
        let drag_move = cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
            this.update_file_cursor(ev.position, cx);
            if this.file_tab_drag.is_none() {
                return;
            }
            let vp = window.viewport_size();
            this.update_file_tab_drag(
                ev.position.x.as_f32(),
                ev.position.y.as_f32(),
                (vp.width.as_f32(), vp.height.as_f32()),
                window,
                cx,
            );
        });
        let drag_up = cx.listener(|this, ev: &MouseUpEvent, window, cx| {
            if this.file_tab_drag.is_none() {
                return;
            }
            let vp = window.viewport_size();
            this.end_file_tab_drag(
                ev.position.x.as_f32(),
                ev.position.y.as_f32(),
                (vp.width.as_f32(), vp.height.as_f32()),
                window,
                cx,
            );
        });
        // 网格拖选期间在窗口级跟踪指针位置：即使指针移出网格区域/窗口，边缘自动滚动仍能读到。
        let grid_drag_move = cx.listener(|this, ev: &MouseMoveEvent, _window, cx| {
            this.track_grid_drag_pointer(ev.position.x.as_f32(), ev.position.y.as_f32(), cx);
        });
        let drag_tracker = canvas(
            |_, _, _| {},
            move |_, _, window, _cx| {
                let mut on_move = Some(drag_move);
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        if let Some(listener) = on_move.take() {
                            listener(event, window, cx);
                        }
                    }
                });
                let mut on_up = Some(drag_up);
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        if let Some(listener) = on_up.take() {
                            listener(event, window, cx);
                        }
                    }
                });
                let mut on_grid_move = Some(grid_drag_move);
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        if let Some(listener) = on_grid_move.take() {
                            listener(event, window, cx);
                        }
                    }
                });
            },
        );

        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme::background())
            .text_color(theme::foreground())
            .font(theme::ui_font(FontWeight::NORMAL))
            .line_height(relative(theme::LEADING_NORMAL))
            .text_size(theme::ui_px(theme::BODY_SIZE))
            .track_focus(&self.focus_handle)
            .key_context("Peekpad")
            .on_action(cx.listener(Self::on_grid_tab_forward))
            .on_action(cx.listener(Self::on_grid_tab_backward))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    if this.tree_renaming.is_some() {
                        this.commit_tree_rename(cx);
                    }
                    this.commit_size_box_if_focused(window, cx);
                    // 编辑层内的点击自己 stop_propagation；能冒泡到这里的点击都在编辑层外。
                    // 双击刚打开编辑层的那次鼠标事件保留它和焦点；其余情况关闭编辑层
                    //（像 SheetLens 一样先记住文字选区，供字体颜色继续使用）。
                    let editor_just_opened =
                        this.cell_editor_opened_by_click && this.cell_editor.is_some();
                    this.cell_editor_opened_by_click = false;
                    if !editor_just_opened && this.cell_editor.is_some() {
                        this.remember_cell_editor_selection(cx);
                        this.cell_editor = None;
                        cx.notify();
                    }
                    if !editor_just_opened && !this.any_text_field_focused(window, cx) {
                        window.focus(&this.focus_handle, cx);
                    }
                    let popup_closed = this.popup_menu.take().is_some();
                    if this.sheet_name_editing.take().is_some() {
                        cx.notify();
                    }
                    if this.file_list_open {
                        this.file_list_open = false;
                        cx.notify();
                    }
                    if this.ribbon_font_menu.take().is_some() {
                        cx.notify();
                    }
                    if this.sheet_list_menu.is_some() {
                        this.close_sheet_list_menu(cx);
                    }
                    let menu_closed = this.context_menu.take().is_some();
                    let note_closed = this.note_preview.take().is_some();
                    let mini_closed = this.mini_toolbar.take().is_some();
                    let font_closed = std::mem::replace(&mut this.font_menu_open, false);
                    let list_closed = this.value_list.take().is_some();
                    if this.find_history_open {
                        this.find_history_open = false;
                        cx.notify();
                    }
                    if this.palette.take().is_some()
                        || this.filter_popup.take().is_some()
                        || popup_closed
                        || menu_closed
                        || note_closed
                        || mini_closed
                        || font_closed
                        || list_closed
                    {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(
                |this, ev: &MouseMoveEvent, _window, cx| {
                    if this.split_drag_axis.is_some() {
                        this.update_split_drag(ev.position.x.as_f32(), ev.position.y.as_f32(), cx);
                    }
                    if this.split_scroll_drag.is_some() {
                        this.update_split_scroll_drag(ev.position.x.as_f32(), ev.position.y.as_f32(), cx);
                    }
                    if this.resize_drag.is_some() {
                        this.update_resize_drag(ev.position.x.as_f32(), ev.position.y.as_f32(), cx);
                    }
                    if this.shape_drag.is_some() {
                        this.update_shape_drag(ev.position.x.as_f32(), ev.position.y.as_f32(), cx);
                    }
                    if this.panel_resize_drag.is_some() {
                        this.update_panel_resize(ev.position.x.as_f32(), cx);
                    }
                    if this.welcome_marquee.is_some() {
                        this.update_welcome_marquee(
                            ev.position.x.as_f32(),
                            ev.position.y.as_f32(),
                            cx,
                        );
                    }
                    if this.sheet_tab_drag.is_some() {
                        this.update_sheet_tab_drag(ev.position.x.as_f32(), cx);
                    }
                },
            ))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, _window, cx| {
                    this.end_drag(cx);
                    this.end_sheet_tab_drag(cx);
                    this.finish_pinned_sheet_drag(ev.position.y.as_f32(), cx);
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, _window, cx| {
                    this.end_drag(cx);
                    this.end_sheet_tab_drag(cx);
                    this.finish_pinned_sheet_drag(ev.position.y.as_f32(), cx);
                }),
            )
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
                let dropped = paths.paths().to_vec();
                for path in dropped {
                    this.open_path(path, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .child(tree_panel)
                    .child(main_col),
            );
        if self.show_status_bar {
            root = root.child(ui::panels::status_bar::render(self, cx));
        }
        if self.panel_resize_drag.is_some() {
            // 拖动面板宽度时鼠标可能离开 4px 手柄：整窗强制显示左右拖动光标。
            root = root.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size(px(1.0))
                    .child(canvas(
                        |_, _, _| {},
                        |_, _, window, _| {
                            window.set_window_cursor_style(CursorStyle::ResizeColumn);
                        },
                    )),
            );
        }
        root = root.child(drag_tracker.absolute().top_0().left_0().size_full());
        if let Some(overlay) = goto_overlay {
            root = root.child(overlay);
        }
        if let Some(overlay) = filter_overlay {
            root = root.child(overlay);
        }
        if let Some(overlay) = context_overlay {
            root = root.child(overlay);
        }
        if let Some(overlay) = note_overlay {
            root = root.child(overlay);
        }
        if let Some(overlay) = hover_overlay {
            root = root.child(overlay);
        }
        if let Some(overlay) = resize_overlay {
            root = root.child(overlay);
        }
        if let Some(marquee) = self.welcome_marquee.as_ref().filter(|m| m.moved) {
            let left = marquee.start_x.min(marquee.cur_x);
            let top = marquee.start_y.min(marquee.cur_y);
            let width = (marquee.cur_x - marquee.start_x).abs();
            let height = (marquee.cur_y - marquee.start_y).abs();
            root = root.child(
                div()
                    .id("welcome-marquee")
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(width))
                    .h(px(height))
                    .border_1()
                    .border_color(rgb(0x0f6cbd))
                    .bg(rgb(0x0f6cbd).alpha(0.12)),
            );
        }
        if let Some(overlay) = cell_editor_overlay {
            root = root.child(overlay);
        }
        if let Some(overlay) = mini_overlay {
            root = root.child(overlay);
        }
        if let Some(overlay) = font_menu_overlay {
            root = root.child(overlay);
        }
        if let Some(overlay) = ribbon_font_overlay {
            root = root.child(overlay);
        }
        if let Some(overlay) = value_list_overlay {
            root = root.child(overlay);
        }
        if let Some(overlay) = sheet_drop_overlay {
            root = root.child(overlay);
        }
        for overlay in popup_overlays {
            root = root.child(overlay);
        }
        if let Some(overlay) = palette_overlay {
            root = root.child(overlay);
        }
        if let Some(overlay) = sheet_list_overlay {
            root = root.child(overlay);
        }
        if let Some(overlay) = unhide_overlay {
            root = root.child(overlay);
        }
        if let Some(overlay) = settings_overlay {
            root = root.child(overlay);
        }
        if let Some(overlay) = shortcuts_overlay {
            root = root.child(overlay);
        }
        if let Some((text, is_error)) = self.toast.clone() {
            root = root.child(
                div()
                    .id("toast")
                    .absolute()
                    .bottom(px(40.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .max_w(px(420.0))
                            .px(px(14.0))
                            .py(px(8.0))
                            .rounded(px(theme::RADIUS_LG))
                            .bg(if is_error {
                                rgb(0xdc2626)
                            } else {
                                theme::foreground()
                            })
                            .text_color(theme::background())
                            .text_size(theme::ui_px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .shadow_md()
                            .child(icon(
                                if is_error { "x" } else { "check" },
                                14.0,
                                theme::background(),
                            ))
                            .child(div().min_w_0().truncate().child(text)),
                    ),
            );
        }
        root
    }
}

impl Peekpad {
    /// 在进程内的新窗口打开文件：文件标签菜单“新窗口”把标签移过去（`close_tab`），
    /// 文件树/首页菜单只是另开一个窗口（`close_tab == false`）。新窗口落在指针附近
    /// （同 SheetLens `open_in_new_window` 的 `drop_point`）。
    pub fn open_in_new_window(
        &mut self,
        path: &Path,
        close_tab: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let screen = window.bounds().origin + window.mouse_position();
        let bounds = window_bounds_near(cx, screen);
        self.open_in_new_window_at(path, bounds, close_tab, cx);
    }

    /// 在给定位置开新窗口并打开 `path`；新窗口真正建好后，`close_tab` 为真时把本窗口的
    /// 标签移走（同 SheetLens “标签等到对面起来才走”）；建窗失败保留标签并提示。
    pub(crate) fn open_in_new_window_at(
        &mut self,
        path: &Path,
        bounds: Bounds<Pixels>,
        close_tab: bool,
        cx: &mut Context<Self>,
    ) {
        let opened = open_peekpad_window(
            cx,
            Some(bounds),
            Some(path.to_path_buf()),
            self.session_path.is_some(),
        );
        let weak = cx.entity().downgrade();
        let path = path.to_path_buf();
        cx.spawn(async move |_this, cx| {
            let result = opened.await;
            let _ = weak.update(cx, |this, cx| match result {
                Ok(_) => {
                    if close_tab {
                        this.close_tabs_by_paths(&[path.clone()], None, cx);
                        cx.notify();
                    }
                }
                Err(_) => {
                    this.error = Some(t("toast.openFailed"));
                    this.show_toast(t("toast.openFailed"), true, cx);
                }
            });
        })
        .detach();
    }
}

/// 在屏幕逻辑坐标 `screen` 附近打开新窗口的位置：让新窗口的文件标签条落在指针附近
/// （窗口左上角略偏指针左上），并夹在显示器可用区内（同 SheetLens `drop_point`）。
pub(crate) fn window_bounds_near(cx: &App, screen: Point<Pixels>) -> Bounds<Pixels> {
    let fallback = Bounds::new(
        point(screen.x - px(48.0), screen.y - px(14.0)),
        size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)),
    );
    let displays = cx.displays();
    let Some(display) = displays
        .iter()
        .find(|display| display.bounds().contains(&screen))
        .or_else(|| displays.first())
    else {
        return fallback;
    };
    let area = display.visible_bounds();
    let left = area.origin.x.as_f32();
    let top = area.origin.y.as_f32();
    let right = left + area.size.width.as_f32();
    let bottom = top + area.size.height.as_f32();
    let x = (screen.x.as_f32() - 48.0).clamp(left, (right - WINDOW_WIDTH).max(left));
    let y = (screen.y.as_f32() - 14.0).clamp(top, (bottom - WINDOW_HEIGHT).max(top));
    Bounds::new(
        point(px(x), px(y)),
        size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)),
    )
}

/// 打开一个 peekpad 窗口（启动首窗、菜单“新窗口”、跨窗口拖拽移交/撕出共用）。
/// `bounds` 为 None 时居中；`persist_session` 为真时从会话文件读取并在改动时写回。
/// 返回创建任务：调用方可以等窗口真正建立后再关源标签。
pub fn open_peekpad_window(
    cx: &mut App,
    bounds: Option<Bounds<Pixels>>,
    initial_file: Option<PathBuf>,
    persist_session: bool,
) -> Task<gpui::Result<WindowHandle<gpui_component::Root>>> {
    let bounds = bounds.unwrap_or_else(|| {
        Bounds::centered(None, size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)), cx)
    });
    // 按落点所在显示器开窗（GPUI 未指定显示器时会把落在非主显示器上的窗口摆回主显示器）。
    let display_id = cx
        .displays()
        .into_iter()
        .find(|display| display.bounds().contains(&bounds.origin))
        .map(|display| display.id());
    cx.open_window(
        WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some(APP_NAME.into()),
                ..Default::default()
            }),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            display_id,
            ..Default::default()
        },
        move |window, cx| {
            let view = cx.new(|cx| Peekpad::new(window, cx));
            view.update(cx, |this, cx| {
                if persist_session {
                    this.enable_session_persistence();
                }
                if let Some(path) = initial_file {
                    this.open_path(path, cx);
                }
                // 无头测试环境不发起网络更新检查。
                if !cx.is_test() {
                    this.start_update_scheduler(cx);
                }
            });
            // 用 gpui-component Root 包住应用根视图：提供 Tooltip/Dialog/Sheet 等窗口级覆层。
            cx.new(|cx| gpui_component::Root::new(view, window, cx))
        },
    )
}

impl Peekpad {
    fn on_grid_tab_forward(
        &mut self,
        _: &GridTabForward,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_tab_shortcut(false, window, cx);
    }

    fn on_grid_tab_backward(
        &mut self,
        _: &GridTabBackward,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_tab_shortcut(true, window, cx);
    }

    /// 接管 Root 的 Tab/Shift+Tab 焦点切换：编辑表格时用于移动选区，其余情况交回焦点导航。
    fn handle_tab_shortcut(&mut self, shift: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.active.is_none()
            || self.any_text_field_focused(window, cx)
            || self.settings_open
            || self.shortcuts_open
            || self.unhide_dialog.is_some()
        {
            if shift {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
            return;
        }
        let ev = KeyDownEvent {
            keystroke: Keystroke {
                modifiers: Modifiers {
                    shift,
                    ..Default::default()
                },
                key: "tab".to_owned(),
                key_char: None,
            },
            is_held: false,
            prefer_character_input: false,
        };
        self.on_key_down(&ev, window, cx);
    }
}

/// 初始化 gpui-component 的全局状态（主题、Root、对话框/菜单/输入等注册）。
/// 真实入口与无头测试都走这里，保证组件访问全局 Theme 前已初始化；重复调用安全。
pub fn init_components(cx: &mut App) {
    if !cx.has_global::<gpui_component::Theme>() {
        gpui_component::init(cx);
    }
    // 文件树等 gpui-component 滚动区域：内容需要滚动时就常显滚动条，
    // 不跟随 Windows 的“自动隐藏滚动条”设置。
    gpui_component::Theme::set_scrollbar_mode(gpui_component::scroll::ScrollbarMode::Always, cx);
    cx.bind_keys([
        KeyBinding::new("tab", GridTabForward, Some("Peekpad")),
        KeyBinding::new("shift-tab", GridTabBackward, Some("Peekpad")),
    ]);
}

pub fn run(cx: &mut App, initial_file: Option<PathBuf>) {
    init_components(cx);
    open_peekpad_window(cx, None, initial_file, true).detach_and_log_err(cx);
    cx.activate(true);
}

#[cfg(test)]
mod session_merge_tests {
    use super::*;

    fn entry(key: &str, value: &str) -> (String, String) {
        (key.to_owned(), value.to_owned())
    }

    fn values<'a>(entries: &'a [(String, String)], key: &str) -> Vec<&'a str> {
        entries
            .iter()
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .collect()
    }

    #[test]
    fn session_merge_keeps_both_windows_additions_and_applies_removals() {
        let base = vec![entry("recent", "old.txt")];
        let mine = vec![entry("recent", "a.txt"), entry("recent", "old.txt")];
        let theirs = vec![entry("recent", "b.txt"), entry("recent", "old.txt")];
        let merged = merge_session_entries(&base, &mine, &theirs);
        let recents = values(&merged, "recent");
        assert!(recents.contains(&"a.txt"));
        assert!(recents.contains(&"b.txt"));
        assert!(recents.contains(&"old.txt"));

        // 本窗口删掉 old.txt：即使磁盘上仍有它，合并后也去掉，另一窗口新增的 b.txt 保留
        let mine = vec![entry("recent", "a.txt")];
        let merged = merge_session_entries(&base, &mine, &theirs);
        let recents = values(&merged, "recent");
        assert!(!recents.contains(&"old.txt"));
        assert!(recents.contains(&"b.txt"));
        assert!(recents.contains(&"a.txt"));
    }

    #[test]
    fn session_merge_keeps_this_windows_recent_order() {
        // 本窗口重新打开 b.txt 把它挪到最前：保存后不能被磁盘上的旧顺序覆盖回去。
        let base = vec![entry("recent", "a.txt"), entry("recent", "b.txt")];
        let mine = vec![entry("recent", "b.txt"), entry("recent", "a.txt")];
        let theirs = base.clone();
        let merged = merge_session_entries(&base, &mine, &theirs);
        assert_eq!(values(&merged, "recent"), vec!["b.txt", "a.txt"]);
    }

    #[test]
    fn session_merge_scalars_follow_changed_side() {
        // 本窗口没改的偏好沿用磁盘上另一窗口的值；本窗口改过的以本窗口为准
        let base = vec![entry("locale", "zh-CN"), entry("ribbon", "expanded")];
        let mine = vec![entry("locale", "zh-CN"), entry("ribbon", "collapsed")];
        let theirs = vec![entry("locale", "en"), entry("ribbon", "expanded")];
        let merged = merge_session_entries(&base, &mine, &theirs);
        assert!(merged.contains(&entry("locale", "en")));
        assert!(merged.contains(&entry("ribbon", "collapsed")));
    }

    #[test]
    fn session_merge_map_entries_merge_per_subject() {
        let base = vec![entry("tree_name", "p1\told")];
        let mine = vec![entry("tree_name", "p1\tnew")];
        let theirs = vec![entry("tree_name", "p1\told"), entry("tree_name", "p2\tsecond")];
        let merged = merge_session_entries(&base, &mine, &theirs);
        assert!(merged.contains(&entry("tree_name", "p1\tnew")));
        assert!(merged.contains(&entry("tree_name", "p2\tsecond")));
        assert!(!merged.contains(&entry("tree_name", "p1\told")));
    }
}
