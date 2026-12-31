use std::cell::Cell as StdCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::Window;
use peekpad_core::excel::{
    AutoFilter, Book, Cell, DataBarCell, IconCell, MergeRect, RichRun, SheetInfo, SheetLayout,
};

use crate::i18n::t_fmt;
use crate::views::paging::Pagination;

use super::geometry::{
    cell_reference, chars_to_px, clamp_scroll, column_label, index_at, split_layout, view_size,
};
use super::style::measure_digit_width;

/// 网格视图模式：普通视图 / 分页预览。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewMode {
    Normal,
    PageBreak,
}

pub const COL_HEADER_H: f64 = 26.0;
pub(super) const GUTTER_FONT_PX: f32 = 11.0;
pub(super) const LINE_HEIGHT: f64 = 1.269;
pub(super) const FALLBACK_FONT_PX: f64 = 12.0;
pub(super) const FALLBACK_ROW_H: f64 = 24.0;
pub(super) const FALLBACK_COL_CHARS: f64 = 8.43;
pub(super) const CELL_PAD_LEFT: f64 = 3.0;
pub(super) const CELL_PAD_RIGHT: f64 = 2.0;
pub(super) const OVERSCAN_ROWS: u32 = 8;
pub(super) const OVERSCAN_COLS: u32 = 2;
pub(super) const OVERFLOW_COLUMNS: u32 = 40;
pub const RING_W: f32 = 2.0;
pub const MIN_ZOOM: f64 = 0.1;
pub const MAX_ZOOM: f64 = 4.0;
pub const ZOOM_STEP: f64 = 0.1;
pub const ZOOM_WHEEL_STEP: f64 = 0.15;

// ── 选区模型 ────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SelectionKind {
    /// 普通单元格 / 矩形区域
    Cells,
    /// 整行（点行号 / 拖行号）
    Rows,
    /// 整列（点列标 / 拖列标）
    Cols,
    /// 全选（左上角）
    All,
}

#[derive(Clone, Copy, Debug)]
pub struct Selection {
    pub kind: SelectionKind,
    /// 活动单元格（公式栏显示、键盘移动的起点）；落进合并格时总是合并区的左上锚点。
    pub anchor: (u32, u32),
    /// 选区另一端（拖拽 / Shift 扩选的角，对应 SheetLens 的 edge）
    pub focus: (u32, u32),
    /// Cells 选区被合并格撑大后的实际矩形 (r0, c0, r1, c1)；为 None 时由 anchor/focus 推出。
    pub bounds: Option<(u32, u32, u32, u32)>,
}

impl Selection {
    pub fn cell(row: u32, col: u32) -> Self {
        Self {
            kind: SelectionKind::Cells,
            anchor: (row, col),
            focus: (row, col),
            bounds: None,
        }
    }

    pub fn is_single_cell(&self) -> bool {
        self.kind == SelectionKind::Cells
            && self.anchor == self.focus
            && self.bounds.is_none()
    }

    /// 选区覆盖的行范围（含两端）。
    pub fn row_range(&self, rows: u32) -> (u32, u32) {
        let last = rows.saturating_sub(1);
        match self.kind {
            SelectionKind::All => (0, last),
            SelectionKind::Cells => {
                if let Some((r0, _, r1, _)) = self.bounds {
                    (r0.min(last), r1.min(last))
                } else {
                    (
                        self.anchor.0.min(self.focus.0).min(last),
                        self.anchor.0.max(self.focus.0).min(last),
                    )
                }
            }
            _ => (
                self.anchor.0.min(self.focus.0).min(last),
                self.anchor.0.max(self.focus.0).min(last),
            ),
        }
    }

    /// 选区覆盖的列范围（含两端）。
    pub fn col_range(&self, cols: u32) -> (u32, u32) {
        let last = cols.saturating_sub(1);
        match self.kind {
            SelectionKind::All => (0, last),
            SelectionKind::Cells => {
                if let Some((_, c0, _, c1)) = self.bounds {
                    (c0.min(last), c1.min(last))
                } else {
                    (
                        self.anchor.1.min(self.focus.1).min(last),
                        self.anchor.1.max(self.focus.1).min(last),
                    )
                }
            }
            _ => (
                self.anchor.1.min(self.focus.1).min(last),
                self.anchor.1.max(self.focus.1).min(last),
            ),
        }
    }

    /// 名称框里的引用文本，格式同 Excel：`A1`、`A1:B3`、`2:5`、`B:D`。
    pub fn reference(&self, rows: u32) -> String {
        match self.kind {
            SelectionKind::Rows => {
                let (r0, r1) = self.row_range(rows);
                format!("{}:{}", r0 + 1, r1 + 1)
            }
            SelectionKind::Cols => {
                let (c0, c1) = self.col_range(u32::MAX);
                format!("{}:{}", column_label(c0), column_label(c1))
            }
            SelectionKind::All => format!("1:{}", rows.max(1)),
            SelectionKind::Cells => {
                let (r0, c0, r1, c1) = match self.bounds {
                    Some(b) => b,
                    None => (
                        self.anchor.0.min(self.focus.0),
                        self.anchor.1.min(self.focus.1),
                        self.anchor.0.max(self.focus.0),
                        self.anchor.1.max(self.focus.1),
                    ),
                };
                let first = cell_reference(r0, c0);
                if r0 == r1 && c0 == c1 {
                    first
                } else {
                    format!("{first}:{}", cell_reference(r1, c1))
                }
            }
        }
    }

    /// 状态栏右侧的选区大小文案（单个单元格不显示）。
    pub fn span_text(&self, rows: u32, cols: u32) -> Option<String> {
        match self.kind {
            SelectionKind::All => None,
            SelectionKind::Rows => {
                let (r0, r1) = self.row_range(rows);
                Some(t_fmt("status.spanRows", &[&(r1 - r0 + 1).to_string()]))
            }
            SelectionKind::Cols => {
                let (c0, c1) = self.col_range(cols);
                Some(t_fmt("status.spanCols", &[&(c1 - c0 + 1).to_string()]))
            }
            SelectionKind::Cells => {
                if self.is_single_cell() {
                    return None;
                }
                let (r0, r1) = self.row_range(rows);
                let (c0, c1) = self.col_range(cols);
                Some(t_fmt(
                    "status.spanBlock",
                    &[&(r1 - r0 + 1).to_string(), &(c1 - c0 + 1).to_string()],
                ))
            }
        }
    }
}

/// 会话内单元格格式覆盖（首页功能区的字体/对齐/颜色修改，对应 SheetLens CellFormat）。
/// 只在当前标签页内生效，不写回文件。
#[derive(Clone, Default, Debug, PartialEq)]
pub struct CellFormat {
    pub family: Option<String>,
    pub size_px: Option<f64>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub strike: Option<bool>,
    pub wrap: Option<bool>,
    pub horizontal: Option<&'static str>,
    pub vertical: Option<&'static str>,
    /// 外层 Some 表示这次修改了该字段；内层 None 表示清除（取消下划线 / 恢复自动颜色）。
    pub underline: Option<Option<&'static str>>,
    pub color: Option<Option<String>>,
}

impl CellFormat {
    pub fn merge_from(&mut self, patch: &CellFormat) {
        if patch.family.is_some() { self.family = patch.family.clone(); }
        if patch.size_px.is_some() { self.size_px = patch.size_px; }
        if patch.bold.is_some() { self.bold = patch.bold; }
        if patch.italic.is_some() { self.italic = patch.italic; }
        if patch.strike.is_some() { self.strike = patch.strike; }
        if patch.wrap.is_some() { self.wrap = patch.wrap; }
        if patch.horizontal.is_some() { self.horizontal = patch.horizontal; }
        if patch.vertical.is_some() { self.vertical = patch.vertical; }
        if patch.underline.is_some() { self.underline = patch.underline; }
        if patch.color.is_some() { self.color = patch.color.clone(); }
    }
}

/// 拆分窗格（View > 拆分）：横竖两条拆分隔线 + 四个窗格各自的滚动带。
/// `x_doc` / `y_doc` 是拆分隔线相对格子区域左上角的位置（文档像素，<=0 表示该轴不拆）。
/// `focus_right` / `focus_bottom` 标记当前聚焦的窗格（同 SheetLens `splitFocus`）：键盘导航
/// 把选区滚入视野时只滚动聚焦窗格所在的滚动带。
#[derive(Clone, Copy, Debug)]
pub struct SplitView {
    pub x_doc: f64,
    pub y_doc: f64,
    pub v_top: f64,
    pub v_bottom: f64,
    pub h_left: f64,
    pub h_right: f64,
    pub focus_right: bool,
    pub focus_bottom: bool,
}

/// 会话内按字符的字体颜色（字节范围 + 颜色；None 表示清除该段的自定义颜色）。
#[derive(Clone, Debug, PartialEq)]
pub struct TextColorRun {
    pub start: usize,
    pub end: usize,
    pub color: Option<String>,
}

/// 每张工作表自己的视图位置与会话开关（SheetLens SheetView / Tab 每表状态）。
#[derive(Clone, Copy, Debug)]
pub struct SheetViewState {
    pub scroll_x: f64,
    pub scroll_y: f64,
    pub selection: Selection,
    pub zoom: f64,
    pub show_grid_lines: Option<bool>,
    pub show_headings: Option<bool>,
    pub view_mode: ViewMode,
    pub freeze: Option<(u32, u32)>,
    pub split: Option<SplitView>,
}

/// 网格悬停提示：批注框（延迟出现并带引线）或截断文本提示（立即出现）。
#[derive(Clone, Debug)]
pub enum HoverTip {
    Note {
        sheet: String,
        row: u32,
        col: u32,
    },
    Text {
        sheet: String,
        text: String,
        x: f32,
        y: f32,
    },
}

/// 会话内添加/移除的分级显示分组（SheetLens SessionOutline）。
#[derive(Clone, Debug, Default)]
pub struct SessionOutline {
    pub added_rows: Vec<(u32, u32)>,
    pub added_cols: Vec<(u32, u32)>,
    pub removed_rows: Vec<(u32, u32)>,
    pub removed_cols: Vec<(u32, u32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutlineGroup {
    pub level: u32,
    pub from: u32,
    pub to: u32,
    pub summary: u32,
}

/// 一组行/列的 outline 括号与 +/- 按钮信息。
#[derive(Clone, Debug, Default)]
pub struct LineOutline {
    pub groups: Vec<OutlineGroup>,
    pub levels: HashMap<u32, u32>,
    pub strips: u32,
    pub summary_after: bool,
}

/// 文件自带 outline 叠加会话增删后的有效分级显示。
#[derive(Clone, Debug, Default)]
pub struct EffectiveOutline {
    pub rows: Option<LineOutline>,
    pub cols: Option<LineOutline>,
}

pub const OUTLINE_STRIP_W: f32 = 16.0;
pub const OUTLINE_PAD: f32 = 2.0;
pub const OUTLINE_TAIL: f32 = 2.0;

impl EffectiveOutline {
    pub fn row_strips(&self) -> u32 {
        self.rows.as_ref().map(|r| r.strips).unwrap_or(0)
    }
    pub fn col_strips(&self) -> u32 {
        self.cols.as_ref().map(|c| c.strips).unwrap_or(0)
    }
    pub fn row_gutter(&self) -> f32 {
        let strips = self.row_strips();
        if strips == 0 {
            0.0
        } else {
            OUTLINE_PAD + strips as f32 * OUTLINE_STRIP_W + OUTLINE_TAIL
        }
    }
    pub fn col_gutter(&self) -> f32 {
        let strips = self.col_strips();
        if strips == 0 {
            0.0
        } else {
            OUTLINE_PAD + strips as f32 * OUTLINE_STRIP_W + OUTLINE_TAIL
        }
    }
}

/// 撤销/重做一步所需的会话编辑状态快照（SheetLens SessionSnapshot）。
#[derive(Clone, Debug, Default)]
pub struct SessionSnapshot {
    pub sheet: String,
    pub formats: HashMap<String, HashMap<(u32, u32), CellFormat>>,
    pub marks: HashMap<String, HashMap<(u32, u32), String>>,
    pub text_colors: HashMap<String, HashMap<(u32, u32), Vec<TextColorRun>>>,
    pub sheet_colors: HashMap<String, String>,
    pub sheet_hidden_overrides: HashMap<String, bool>,
    pub hidden_row_overrides: HashMap<String, HashMap<u32, bool>>,
    pub hidden_col_overrides: HashMap<String, HashMap<u32, bool>>,
    pub col_widths: HashMap<String, HashMap<u32, f64>>,
    pub row_heights: HashMap<String, HashMap<u32, f64>>,
    pub shape_offsets: HashMap<String, HashMap<usize, (f64, f64)>>,
}

/// 当前打开工作簿的 Excel 视图状态（每个文档一份）。
pub struct ExcelState {
    pub sheet: String,
    pub metrics: Option<Rc<SheetMetrics>>,
    pub layout_error: Option<String>,
    pub scroll_x: f64,
    pub scroll_y: f64,
    pub selection: Selection,
    /// 正在拖拽选区（鼠标按住移动时更新 focus）。
    pub dragging: bool,
    /// 缩放倍率，1.0 = 100%。
    pub zoom: f64,
    /// 会话内的网格线 / 标题开关（None 表示用文件设置）。
    pub show_grid_lines: Option<bool>,
    pub show_headings: Option<bool>,
    /// 视图模式（普通 / 分页预览）；按文件的 sheetView 与打印区域决定初值。
    pub view_mode: ViewMode,
    /// 会话内的冻结窗格（冻结行数, 冻结列数）；None 用文件里的。
    pub freeze: Option<(u32, u32)>,
    /// 会话内拆分窗格；与冻结互斥。
    pub split: Option<SplitView>,
    /// 下次渲染（版式加载后）把选区滚到可见位置。
    pub reveal_pending: bool,
    /// 搜索/定位跳转刚落在的格子：即使关闭“焦点单元格”也画一次十字（SheetLens focusAt）。
    pub focus_at: Option<(u32, u32)>,
    /// 右键隐藏/取消隐藏的行列：工作表名 -> (索引 -> true 隐藏 / false 显示)，覆盖文件里的 hidden。
    pub hidden_row_overrides: HashMap<String, HashMap<u32, bool>>,
    pub hidden_col_overrides: HashMap<String, HashMap<u32, bool>>,
    /// 会话筛选状态：每个工作表是否被关闭筛选、会话添加的筛选区域、各列选中值、计算出的隐藏行。
    pub filter_off: HashMap<String, bool>,
    pub filter_area: HashMap<String, AutoFilter>,
    pub filter_values: HashMap<String, HashMap<u32, Vec<String>>>,
    pub filter_hidden: HashMap<String, HashSet<u32>>,
    /// 工作表标签的会话颜色（覆盖文件里的 tabColor）；None/缺失用文件颜色。
    pub sheet_colors: HashMap<String, String>,
    /// 工作表隐藏/取消隐藏的会话覆盖（true 隐藏 / false 显示），覆盖文件里的 hidden。
    pub sheet_hidden_overrides: HashMap<String, bool>,
    /// 标签条上的多选组（Ctrl/Shift 点击）：(选中工作表名, Shift 锚点)。
    pub sheet_group: Option<(Vec<String>, String)>,
    /// 会话内格式覆盖：工作表名 -> (单元格 -> 补丁)。
    pub formats: HashMap<String, HashMap<(u32, u32), CellFormat>>,
    /// Ctrl+点击/拖拽追加的多块选区（SheetLens 多区域 selection）。
    pub extra_selections: Vec<Selection>,
    /// 会话内“填充颜色”标记：工作表名 -> (单元格 -> #RRGGBB)。
    pub marks: HashMap<String, HashMap<(u32, u32), String>>,
    /// 会话内按字符字体颜色：工作表名 -> (单元格 -> 字符区间颜色列表)。
    pub text_colors: HashMap<String, HashMap<(u32, u32), Vec<TextColorRun>>>,
    /// 会话内拖拽/双击自适应的列宽（像素）与行高（像素），按工作表保存。
    pub col_widths: HashMap<String, HashMap<u32, f64>>,
    pub row_heights: HashMap<String, HashMap<u32, f64>>,
    /// 会话内分级显示组合/取消组合（SheetLens sessionOutline）。
    pub session_outline: HashMap<String, SessionOutline>,
    /// 会话内形状拖动偏移：工作表 -> (形状下标 -> (dx, dy) 文档像素)。
    pub shape_offsets: HashMap<String, HashMap<usize, (f64, f64)>>,
    /// 已读取的形状内嵌图片与外链图片（键为部件名或外链原始目标）。
    pub shape_media: Rc<HashMap<String, peekpad_core::excel::MediaImage>>,
    shape_media_tried: HashSet<String>,
    /// 待后台抓取的远程外链图片：(写入 shape_media 的键, URL)。
    remote_media_requests: Vec<(String, String)>,
    /// 每张表离开时的视图位置/缩放/选区/开关，切回来时恢复。
    pub sheet_views: HashMap<String, SheetViewState>,
    restore_view: Option<SheetViewState>,
    /// Ctrl+C 复制的区域 (r0, c0, r1, c1)：画爬动虚线选框（SheetLens copied）。
    pub copied: Option<(u32, u32, u32, u32)>,
    pub copied_since: Option<std::time::Instant>,
    /// 画布实际尺寸（px），由 prepaint 写入。
    pub viewport: Rc<StdCell<(f32, f32)>>,
    /// 画布在窗口中的左上角，由 prepaint 写入。
    pub origin: Rc<StdCell<(f32, f32)>>,
}

impl ExcelState {
    pub fn new(book: &Book) -> Self {
        // 打开文件时落在它保存的那张工作表与光标上（没有则第一张可见表、A1）。
        let opening = book
            .info
            .sheets
            .iter()
            .find(|s| s.state.selected)
            .or_else(|| book.info.sheets.iter().find(|s| !s.hidden))
            .or_else(|| book.info.sheets.first());
        let sheet = opening.map(|s| s.name.clone()).unwrap_or_default();
        let selection = opening
            .and_then(|s| s.state.selection.as_ref())
            .map(|saved| Selection::cell(saved.active[0], saved.active[1]))
            .unwrap_or_else(|| Selection::cell(0, 0));
        let view_mode = initial_view_mode(book, &sheet);
        Self {
            sheet,
            metrics: None,
            layout_error: None,
            scroll_x: 0.0,
            scroll_y: 0.0,
            selection,
            dragging: false,
            zoom: 1.0,
            show_grid_lines: None,
            show_headings: None,
            view_mode,
            freeze: None,
            split: None,
            reveal_pending: false,
            focus_at: None,
            hidden_row_overrides: HashMap::new(),
            hidden_col_overrides: HashMap::new(),
            filter_off: HashMap::new(),
            filter_area: HashMap::new(),
            filter_values: HashMap::new(),
            filter_hidden: HashMap::new(),
            sheet_colors: HashMap::new(),
            sheet_hidden_overrides: HashMap::new(),
            sheet_group: None,
            formats: HashMap::new(),
            extra_selections: Vec::new(),
            marks: HashMap::new(),
            text_colors: HashMap::new(),
            col_widths: HashMap::new(),
            row_heights: HashMap::new(),
            session_outline: HashMap::new(),
            shape_offsets: HashMap::new(),
            shape_media: Rc::new(HashMap::new()),
            shape_media_tried: HashSet::new(),
            remote_media_requests: Vec::new(),
            sheet_views: HashMap::new(),
            restore_view: None,
            copied: None,
            copied_since: None,
            viewport: Rc::new(StdCell::new((0.0, 0.0))),
            origin: Rc::new(StdCell::new((0.0, 0.0))),
        }
    }

    pub fn capture_view(&self) -> SheetViewState {
        SheetViewState {
            scroll_x: self.scroll_x,
            scroll_y: self.scroll_y,
            selection: self.selection,
            zoom: self.zoom,
            show_grid_lines: self.show_grid_lines,
            show_headings: self.show_headings,
            view_mode: self.view_mode,
            freeze: self.freeze,
            split: self.split,
        }
    }

    pub fn select_sheet(&mut self, sheet: &str) {
        if self.sheet == sheet {
            return;
        }
        let previous = self.capture_view();
        self.sheet_views.insert(self.sheet.clone(), previous);
        let saved = self.sheet_views.get(sheet).copied();
        self.sheet = sheet.to_owned();
        self.metrics = None;
        self.layout_error = None;
        self.dragging = false;
        self.reveal_pending = false;
        self.focus_at = None;
        self.copied = None;
        self.copied_since = None;
        self.extra_selections.clear();
        if let Some(view) = saved {
            self.scroll_x = view.scroll_x;
            self.scroll_y = view.scroll_y;
            self.selection = view.selection;
            self.zoom = view.zoom;
            self.show_grid_lines = view.show_grid_lines;
            self.show_headings = view.show_headings;
            self.view_mode = view.view_mode;
            self.freeze = view.freeze;
            self.split = view.split;
            self.restore_view = Some(view);
        } else {
            self.scroll_x = 0.0;
            self.scroll_y = 0.0;
            self.selection = Selection::cell(0, 0);
            self.zoom = 1.0;
            self.show_grid_lines = None;
            self.show_headings = None;
            self.freeze = None;
            self.split = None;
            self.restore_view = None;
        }
    }

    /// 撤销/重做用的会话编辑快照（不含滚动/缩放/筛选等视图决定）。
    pub fn session_snapshot(&self) -> SessionSnapshot {
        SessionSnapshot {
            sheet: self.sheet.clone(),
            formats: self.formats.clone(),
            marks: self.marks.clone(),
            text_colors: self.text_colors.clone(),
            sheet_colors: self.sheet_colors.clone(),
            sheet_hidden_overrides: self.sheet_hidden_overrides.clone(),
            hidden_row_overrides: self.hidden_row_overrides.clone(),
            hidden_col_overrides: self.hidden_col_overrides.clone(),
            col_widths: self.col_widths.clone(),
            row_heights: self.row_heights.clone(),
            shape_offsets: self.shape_offsets.clone(),
        }
    }

    /// 把一步快照写回当前状态；若目标工作表不同则切到该表。
    pub fn apply_session_snapshot(&mut self, snapshot: SessionSnapshot) {
        if self.sheet != snapshot.sheet {
            self.select_sheet(&snapshot.sheet);
        }
        self.formats = snapshot.formats;
        self.marks = snapshot.marks;
        self.text_colors = snapshot.text_colors;
        self.sheet_colors = snapshot.sheet_colors;
        self.sheet_hidden_overrides = snapshot.sheet_hidden_overrides;
        self.hidden_row_overrides = snapshot.hidden_row_overrides;
        self.hidden_col_overrides = snapshot.hidden_col_overrides;
        self.col_widths = snapshot.col_widths;
        self.row_heights = snapshot.row_heights;
        self.shape_offsets = snapshot.shape_offsets;
        if self.metrics.is_some() {
            self.rebuild_hidden_metrics();
        }
    }

    /// 工作表在会话里是否隐藏（会话覆盖优先于文件）。
    pub fn is_sheet_hidden(&self, sheet: &SheetInfo) -> bool {
        self.sheet_hidden_overrides
            .get(&sheet.name)
            .copied()
            .unwrap_or(sheet.hidden)
    }

    /// 工作表标签的有效颜色（会话颜色优先于文件里的 tabColor）。
    pub fn sheet_color(&self, sheet: &SheetInfo) -> Option<String> {
        self.sheet_colors
            .get(&sheet.name)
            .cloned()
            .or_else(|| sheet.tab_color.clone())
    }

    /// 标签条上当前可见的工作表名（文件顺序，跳过隐藏）。
    pub fn visible_sheet_names(&self, book: &Book) -> Vec<String> {
        book.info
            .sheets
            .iter()
            .filter(|sheet| !self.is_sheet_hidden(sheet))
            .map(|sheet| sheet.name.clone())
            .collect()
    }

    /// 标签条上处于多选组里的工作表名（总是包含当前表）。
    pub fn selected_sheet_names(&self, book: &Book) -> Vec<String> {
        let visible: Vec<String> = self.visible_sheet_names(book);
        let mut selected: Vec<String> = self
            .sheet_group
            .as_ref()
            .map(|(names, _)| {
                names
                    .iter()
                    .filter(|name| visible.contains(name))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if visible.contains(&self.sheet) && !selected.contains(&self.sheet) {
            selected.push(self.sheet.clone());
        }
        selected
    }

    /// 懒加载当前工作表的版式与行列尺寸。
    pub fn ensure_metrics(&mut self, book: &mut Book, window: &Window) {
        let needs = self
            .metrics
            .as_ref()
            .is_none_or(|m| m.sheet != self.sheet);
        if !needs {
            return;
        }
        match book.layout(&self.sheet) {
            Ok(mut layout) => {
                let mdw = measure_digit_width(window, &layout);
                super::sheet_rows::apply_excel_row_heights(
                    book,
                    &self.sheet,
                    &mut layout,
                    mdw,
                );
                let default_zoom = layout
                    .zoom_scale
                    .map(|scale| scale as f64 / 100.0)
                    .filter(|zoom| (MIN_ZOOM..=MAX_ZOOM).contains(zoom))
                    .unwrap_or(1.0);
                let top_left = layout.view_top_left;
                let mut metrics = build_metrics(&self.sheet, layout, mdw);
                let sheet_name = self.sheet.clone();
                if self.filter_hidden.contains_key(&sheet_name) {
                    // 已有会话筛选隐藏行：下面统一重建
                } else if !self.filter_area.contains_key(&sheet_name)
                    && !*self.filter_off.get(&sheet_name).unwrap_or(&false)
                {
                    if let Some(filter) = metrics.layout.auto_filter.clone() {
                        if !filter.applied.is_empty() {
                            let criteria: Vec<(u32, Vec<String>)> = filter
                                .applied
                                .iter()
                                .map(|(col, values)| (*col, values.clone()))
                                .collect();
                            let first = filter.row + 1;
                            let last = filter.row + filter.rows.saturating_sub(1);
                            if first <= last {
                                if let Ok(shown) = book.filter_rows(
                                    &sheet_name,
                                    first,
                                    last,
                                    &criteria,
                                    2_000_000,
                                ) {
                                    let shown_set: HashSet<u32> = shown.into_iter().collect();
                                    let hidden: HashSet<u32> = (first..=last)
                                        .filter(|r| !shown_set.contains(r))
                                        .collect();
                                    self.filter_hidden.insert(sheet_name.clone(), hidden);
                                    self.filter_values
                                        .insert(sheet_name.clone(), filter.applied.clone());
                                }
                            }
                        }
                    }
                }
                let row_over = self
                    .hidden_row_overrides
                    .get(&sheet_name)
                    .cloned()
                    .unwrap_or_default();
                let col_over = self
                    .hidden_col_overrides
                    .get(&sheet_name)
                    .cloned()
                    .unwrap_or_default();
                let filter_hidden = self
                    .filter_hidden
                    .get(&sheet_name)
                    .cloned()
                    .unwrap_or_default();
                let row_sizes = self
                    .row_heights
                    .get(&sheet_name)
                    .cloned()
                    .unwrap_or_default();
                let col_sizes = self
                    .col_widths
                    .get(&sheet_name)
                    .cloned()
                    .unwrap_or_default();
                if !row_over.is_empty()
                    || !col_over.is_empty()
                    || !filter_hidden.is_empty()
                    || !row_sizes.is_empty()
                    || !col_sizes.is_empty()
                {
                    metrics.rebuild_hidden_lines(
                        &row_over,
                        &col_over,
                        &filter_hidden,
                        &row_sizes,
                        &col_sizes,
                    );
                }
                let (rows, cols) = (metrics.sheet_rows(), metrics.sheet_cols());
                self.selection.anchor.0 = self.selection.anchor.0.min(rows.saturating_sub(1));
                self.selection.anchor.1 = self.selection.anchor.1.min(cols.saturating_sub(1));
                self.selection.focus.0 = self.selection.focus.0.min(rows.saturating_sub(1));
                self.selection.focus.1 = self.selection.focus.1.min(cols.saturating_sub(1));
                let restored = self.restore_view.take();
                if restored.is_none() {
                    if let Some([row, col]) = top_left {
                        // 与 SheetLens useGridScroll 的 pendingView 一致：顶层
                        // topLeftCell 是滚动窗格首格，滚动偏移要扣掉冻结带。
                        let frz_r = self.frozen_rows(&metrics) as usize;
                        let frz_c = self.frozen_cols(&metrics) as usize;
                        let frozen_h = metrics.row_offsets.get(frz_r).copied().unwrap_or(0.0);
                        let frozen_w = metrics.col_offsets.get(frz_c).copied().unwrap_or(0.0);
                        self.scroll_y = (metrics
                            .row_offsets
                            .get(row as usize)
                            .copied()
                            .unwrap_or(0.0)
                            - frozen_h)
                            .max(0.0);
                        self.scroll_x = (metrics
                            .col_offsets
                            .get(col as usize)
                            .copied()
                            .unwrap_or(0.0)
                            - frozen_w)
                            .max(0.0);
                    }
                    self.zoom = default_zoom;
                    // 文件自带的 View > 拆分（ECMA-376 §18.3.1.66）：twips 位置换算成列/行边界，
                    // 各带从 0 开始、右下窗格从 topLeftCell 开始（同 SheetLens CanvasGrid 的
                    // fileSplitSeed；拆分线位置不受滚动影响）。
                    if self.split.is_none() {
                        if let Some(saved) = metrics.layout.split.clone() {
                            if saved.x_twips > 0.0 || saved.y_twips > 0.0 {
                                let col = if saved.x_twips > 0.0 {
                                    index_at(&metrics.col_offsets, saved.x_twips / 15.0)
                                        .clamp(1, (metrics.cols() as usize).saturating_sub(1))
                                        as u32
                                } else {
                                    0
                                };
                                let row = if saved.y_twips > 0.0 {
                                    index_at(&metrics.row_offsets, saved.y_twips / 15.0)
                                        .clamp(1, (metrics.rows() as usize).saturating_sub(1))
                                        as u32
                                } else {
                                    0
                                };
                                if row > 0 || col > 0 {
                                    let (mut first_left, mut first_top) = (0.0, 0.0);
                                    if let Some([trow, tcol]) = saved.top_left {
                                        first_top = metrics
                                            .row_offsets
                                            .get(trow as usize)
                                            .copied()
                                            .unwrap_or(0.0);
                                        first_left = metrics
                                            .col_offsets
                                            .get(tcol as usize)
                                            .copied()
                                            .unwrap_or(0.0);
                                    }
                                    let split_x = if col > 0 {
                                        metrics.col_offsets[col as usize]
                                    } else {
                                        0.0
                                    };
                                    let split_y = if row > 0 {
                                        metrics.row_offsets[row as usize]
                                    } else {
                                        0.0
                                    };
                                    let (ar, ac) = self.selection.anchor;
                                    self.scroll_x = first_left;
                                    self.scroll_y = first_top;
                                    self.split = Some(SplitView {
                                        x_doc: split_x,
                                        y_doc: split_y,
                                        v_top: 0.0,
                                        v_bottom: first_top,
                                        h_left: 0.0,
                                        h_right: first_left,
                                        focus_right: col > 0 && ac >= col,
                                        focus_bottom: row > 0 && ar >= row,
                                    });
                                }
                            }
                        }
                    }
                }
                let metrics = Rc::new(metrics);
                self.metrics = Some(metrics.clone());
                clamp_scroll(self, &metrics);
                self.layout_error = None;
            }
            Err(err) => {
                self.metrics = None;
                self.layout_error = Some(err);
            }
        }
    }

    /// 读取当前工作表形状引用的内嵌图片与本地外链图片（按部件名/链接只尝试一次）；
    /// 远程外链排进队列，由渲染层交给后台线程抓取。
    pub fn ensure_shape_media(&mut self, path: &std::path::Path) {
        let Some(m) = self.metrics.as_ref() else {
            return;
        };
        let mut missing_parts: Vec<String> = Vec::new();
        let mut missing_links: Vec<String> = Vec::new();
        for shape in &m.layout.drawings {
            if let Some(part) = &shape.media {
                if !self.shape_media_tried.contains(part) {
                    self.shape_media_tried.insert(part.clone());
                    missing_parts.push(part.clone());
                }
            }
            if let Some(link) = &shape.link {
                if !self.shape_media_tried.contains(link) {
                    self.shape_media_tried.insert(link.clone());
                    missing_links.push(link.clone());
                }
            }
        }
        if !missing_parts.is_empty() {
            if let Ok(found) = peekpad_core::excel::read_media(path, &missing_parts) {
                if !found.is_empty() {
                    let map = Rc::make_mut(&mut self.shape_media);
                    for (key, image) in found {
                        map.insert(key, image);
                    }
                }
            }
        }
        if !missing_links.is_empty() {
            let local = peekpad_core::excel::read_linked_media(path, &missing_links);
            if !local.is_empty() {
                let map = Rc::make_mut(&mut self.shape_media);
                for (key, image) in local {
                    map.insert(key, image);
                }
            }
            for link in missing_links {
                if let Some(peekpad_core::excel::ExternalLink::Remote(url)) =
                    peekpad_core::excel::resolve_external_link(path, &link)
                {
                    self.remote_media_requests.push((link, url));
                }
            }
        }
    }

    /// 取走本轮新发现的远程图片请求（由渲染层在后台抓取）。
    pub fn take_remote_media_requests(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.remote_media_requests)
    }

    pub fn headings(&self, m: &SheetMetrics) -> bool {
        self.show_headings.unwrap_or(m.layout.show_headings)
    }

    pub fn grid_lines(&self, m: &SheetMetrics) -> bool {
        self.show_grid_lines.unwrap_or(m.layout.show_grid_lines)
    }

    /// 按当前隐藏覆盖与筛选隐藏行重建 metrics 的隐藏行列偏移。
    pub fn rebuild_hidden_metrics(&mut self) {
        let Some(m) = self.metrics.clone() else {
            return;
        };
        let row_over = self
            .hidden_row_overrides
            .get(&self.sheet)
            .cloned()
            .unwrap_or_default();
        let col_over = self
            .hidden_col_overrides
            .get(&self.sheet)
            .cloned()
            .unwrap_or_default();
        let filter_hidden = self
            .filter_hidden
            .get(&self.sheet)
            .cloned()
            .unwrap_or_default();
        let row_sizes = self
            .row_heights
            .get(&self.sheet)
            .cloned()
            .unwrap_or_default();
        let col_sizes = self
            .col_widths
            .get(&self.sheet)
            .cloned()
            .unwrap_or_default();
        let mut new_m = (*m).clone();
        new_m.rebuild_hidden_lines(
            &row_over,
            &col_over,
            &filter_hidden,
            &row_sizes,
            &col_sizes,
        );
        let new_m = Rc::new(new_m);
        self.metrics = Some(new_m.clone());
        // 折叠/展开隐藏行列后总宽高会变：像 SheetLens 的滚动容器一样把偏移夹回范围内。
        clamp_scroll(self, &new_m);
    }

    /// 当前工作表实际生效的自动筛选（会话关闭 / 会话添加区域 / 文件自带）。
    pub fn effective_auto_filter(&self, m: &SheetMetrics) -> Option<AutoFilter> {
        if *self.filter_off.get(&self.sheet).unwrap_or(&false) {
            return None;
        }
        self.filter_area
            .get(&self.sheet)
            .cloned()
            .or_else(|| m.layout.auto_filter.clone())
    }

    /// 文件 outline 叠加会话增删后的有效分组（SheetLens withSessionOutline / buildLineOutline）。
    pub fn outline(&self, layout: &SheetLayout) -> EffectiveOutline {
        let session = self.session_outline.get(&self.sheet);
        let base = layout.outline.as_ref();
        if base.is_none() && session.is_none() {
            return EffectiveOutline::default();
        }
        let mut row_facts: HashMap<u32, (u8, bool)> = HashMap::new();
        if let Some(base) = base {
            for row in &base.rows {
                row_facts.insert(row.row, (row.level, row.collapsed));
            }
        }
        let mut col_facts: HashMap<u32, (u8, bool)> = HashMap::new();
        if let Some(base) = base {
            for run in &base.cols {
                for col in run.from..=run.to {
                    col_facts.insert(col, (run.level, run.collapsed));
                }
            }
        }
        let set_range = |facts: &mut HashMap<u32, (u8, bool)>,
                         (from, to): (u32, u32),
                         apply: &dyn Fn((u8, bool)) -> (u8, bool)| {
            let (lo, hi) = if from <= to { (from, to) } else { (to, from) };
            for line in lo..=hi {
                let current = facts.get(&line).copied().unwrap_or((0, false));
                let next = apply(current);
                if next.0 == 0 && !next.1 {
                    facts.remove(&line);
                } else {
                    facts.insert(line, next);
                }
            }
        };
        if let Some(session) = session {
            for range in &session.removed_rows {
                set_range(&mut row_facts, *range, &|_| (0, false));
            }
            for range in &session.removed_cols {
                set_range(&mut col_facts, *range, &|_| (0, false));
            }
            for range in &session.added_rows {
                set_range(&mut row_facts, *range, &|current| (current.0.max(1), current.1));
            }
            for range in &session.added_cols {
                set_range(&mut col_facts, *range, &|current| (current.0.max(1), current.1));
            }
        }
        let summary_rows = base.map(|o| o.summary_below).unwrap_or(true);
        let summary_cols = base.map(|o| o.summary_right).unwrap_or(true);
        let row_lines: Vec<(u32, u32)> = row_facts
            .iter()
            .filter(|(_, (level, collapsed))| *level > 0 || *collapsed)
            .map(|(line, (level, _))| (*line, *level as u32))
            .collect();
        let col_lines: Vec<(u32, u32)> = col_facts
            .iter()
            .map(|(line, (level, _))| (*line, *level as u32))
            .collect();
        let rows = build_line_outline(row_lines, summary_rows);
        let cols = build_line_outline(col_lines, summary_cols);
        EffectiveOutline {
            rows: rows.filter(|line| !line.groups.is_empty()),
            cols: cols.filter(|line| !line.groups.is_empty()),
        }
    }

    /// 实际生效的冻结行数（会话覆盖优先）。
    pub fn frozen_rows(&self, m: &SheetMetrics) -> u32 {
        self.freeze
            .map(|f| f.0)
            .unwrap_or(m.layout.frozen_rows)
            .min(m.rows())
    }

    /// 实际生效的冻结列数。
    pub fn frozen_cols(&self, m: &SheetMetrics) -> u32 {
        self.freeze
            .map(|f| f.1)
            .unwrap_or(m.layout.frozen_cols)
            .min(m.cols())
    }

    pub fn is_frozen(&self, m: &SheetMetrics) -> bool {
        self.frozen_rows(m) > 0 || self.frozen_cols(m) > 0
    }

    pub fn viewport_size(&self) -> (f64, f64) {
        let (w, h) = self.viewport.get();
        if w > 0.0 && h > 0.0 {
            (w as f64, h as f64)
        } else {
            (800.0, 600.0)
        }
    }

    /// 鼠标 / 定位跳转后，下次版式就绪时把 foci 滚进视口。
    pub fn reveal(&mut self) {
        self.reveal_pending = true;
    }
}

/// 行列尺寸与偏移：`col_offsets[i]` 是第 i 列的起始 x，`row_offsets[i]` 是第 i 行的起始 y。
#[derive(Clone)]
pub struct SheetMetrics {
    pub sheet: String,
    pub layout: SheetLayout,
    pub col_offsets: Vec<f64>,
    pub row_offsets: Vec<f64>,
    pub hidden_rows: HashSet<u32>,
    pub hidden_cols: HashSet<u32>,
    /// 换算列宽用的基准数字宽度（像素）与默认行高/列宽（像素），供滚动时追加空白行列。
    pub mdw: f64,
    pub default_row_h: f64,
    pub default_col_px: f64,
    /// 会话内拖拽/自适应后的列宽、行高覆盖（像素）。
    pub col_width_overrides: HashMap<u32, f64>,
    pub row_height_overrides: HashMap<u32, f64>,
}

impl SheetMetrics {
    /// 含末尾空白余量在内的总行数（决定网格和滚动条的范围）。
    pub fn rows(&self) -> u32 {
        (self.row_offsets.len() - 1) as u32
    }

    /// 含末尾空白余量在内的总列数。
    pub fn cols(&self) -> u32 {
        (self.col_offsets.len() - 1) as u32
    }

    /// 工作表自身的行数（不含空白余量）。
    pub fn sheet_rows(&self) -> u32 {
        self.layout.rows.max(1)
    }

    /// 工作表自身的列数（不含空白余量）。
    pub fn sheet_cols(&self) -> u32 {
        self.layout.cols.max(1)
    }

    /// 把末尾空白余量调整到 `void_rows` 行 / `void_cols` 列（滚动到边缘时追加、离远后回收）。
    pub fn resize_void(&mut self, void_rows: u32, void_cols: u32) {
        let target_rows = self.sheet_rows() + void_rows;
        let target_cols = self.sheet_cols() + void_cols;
        if target_rows != self.rows() {
            let target_len = target_rows as usize + 1;
            self.row_offsets.truncate(target_len);
            while self.row_offsets.len() < target_len {
                let row = (self.row_offsets.len() - 1) as u32;
                let prev = *self.row_offsets.last().unwrap_or(&0.0);
                let h = if self.hidden_rows.contains(&row) {
                    0.0
                } else {
                    self.row_height_overrides
                        .get(&row)
                        .copied()
                        .or_else(|| self.layout.row_heights_px.get(&row).copied())
                        .unwrap_or(self.default_row_h)
                        .max(0.0)
                };
                self.row_offsets.push(prev + h);
            }
        }
        if target_cols != self.cols() {
            let target_len = target_cols as usize + 1;
            self.col_offsets.truncate(target_len);
            while self.col_offsets.len() < target_len {
                let col = (self.col_offsets.len() - 1) as u32;
                let prev = *self.col_offsets.last().unwrap_or(&0.0);
                let w = if self.hidden_cols.contains(&col) {
                    0.0
                } else {
                    self.col_width_overrides
                        .get(&col)
                        .copied()
                        .or_else(|| {
                            self.layout
                                .col_widths_chars
                                .get(&col)
                                .copied()
                                .map(|chars| chars_to_px(chars, self.mdw))
                        })
                        .unwrap_or(self.default_col_px)
                        .max(0.0)
                };
                self.col_offsets.push(prev + w);
            }
        }
    }

    pub fn row_h(&self, row: u32) -> f64 {
        self.row_offsets[row as usize + 1] - self.row_offsets[row as usize]
    }

    pub fn col_w(&self, col: u32) -> f64 {
        self.col_offsets[col as usize + 1] - self.col_offsets[col as usize]
    }

    /// 重新计算隐藏行列：文件 hidden + 会话右键覆盖 + 筛选隐藏行，并重建 0 宽高偏移。
    pub fn rebuild_hidden_lines(
        &mut self,
        row_overrides: &HashMap<u32, bool>,
        col_overrides: &HashMap<u32, bool>,
        filter_hidden: &HashSet<u32>,
        row_sizes: &HashMap<u32, f64>,
        col_sizes: &HashMap<u32, f64>,
    ) {
        self.row_height_overrides = row_sizes.clone();
        self.col_width_overrides = col_sizes.clone();
        let total_rows = self.row_offsets.len().saturating_sub(1);
        let mut hidden_rows: HashSet<u32> = self.layout.hidden_rows.iter().copied().collect();
        for (row, hidden) in row_overrides {
            if *hidden {
                hidden_rows.insert(*row);
            } else {
                hidden_rows.remove(row);
            }
        }
        hidden_rows.extend(filter_hidden.iter().copied());
        self.hidden_rows = hidden_rows;
        let mut row_offsets = Vec::with_capacity(total_rows + 1);
        let mut acc = 0.0;
        for r in 0..total_rows as u32 {
            row_offsets.push(acc);
            if self.hidden_rows.contains(&r) {
                continue;
            }
            let h = self
                .row_height_overrides
                .get(&r)
                .copied()
                .or_else(|| self.layout.row_heights_px.get(&r).copied())
                .unwrap_or(self.default_row_h);
            acc += h.max(0.0);
        }
        row_offsets.push(acc);
        self.row_offsets = row_offsets;

        let total_cols = self.col_offsets.len().saturating_sub(1);
        let mut hidden_cols: HashSet<u32> = self.layout.hidden_cols.iter().copied().collect();
        for (col, hidden) in col_overrides {
            if *hidden {
                hidden_cols.insert(*col);
            } else {
                hidden_cols.remove(col);
            }
        }
        self.hidden_cols = hidden_cols;
        let default_chars = if self.layout.default_col_width_chars > 0.0 {
            self.layout.default_col_width_chars
        } else {
            FALLBACK_COL_CHARS
        };
        let mut col_offsets = Vec::with_capacity(total_cols + 1);
        let mut acc = 0.0;
        for c in 0..total_cols as u32 {
            col_offsets.push(acc);
            if self.hidden_cols.contains(&c) {
                continue;
            }
            let w = self
                .col_width_overrides
                .get(&c)
                .copied()
                .or_else(|| {
                    self.layout
                        .col_widths_chars
                        .get(&c)
                        .copied()
                        .map(|chars| chars_to_px(chars, self.mdw))
                })
                .unwrap_or_else(|| chars_to_px(default_chars, self.mdw));
            acc += w.max(0.0);
        }
        col_offsets.push(acc);
        self.col_offsets = col_offsets;
    }

    pub fn grid_width(&self) -> f64 {
        *self.col_offsets.last().unwrap_or(&0.0)
    }

    pub fn grid_height(&self) -> f64 {
        *self.row_offsets.last().unwrap_or(&0.0)
    }
}

/// 交给 canvas 绘制的一帧快照。
pub struct GridPaint {
    pub metrics: Rc<SheetMetrics>,
    pub scroll_x: f64,
    pub scroll_y: f64,
    pub selection: Selection,
    pub cells: Vec<Vec<Cell>>,
    pub cells_origin: (u32, u32),
    pub merges: Vec<MergeRect>,
    pub zoom: f64,
    pub show_grid_lines: bool,
    pub show_headings: bool,
    pub frozen_rows: u32,
    pub frozen_cols: u32,
    /// 可见范围内有批注的格子（画右上角红三角）。
    pub notes: HashSet<(u32, u32)>,
    pub data_bars: HashMap<(u32, u32), DataBarCell>,
    pub icons: HashMap<(u32, u32), IconCell>,
    pub rich: HashMap<(u32, u32), Vec<RichRun>>,
    pub view_mode: ViewMode,
    pub pagination: Option<Pagination>,
    /// “焦点单元格”开关：给活动格所在行/列铺淡绿十字。
    pub focus_cell: bool,
    /// 搜索/定位跳转落点（优先于开关，画一次十字）。
    pub focus_at: Option<(u32, u32)>,
    /// Ctrl+C 复制区域 (r0, c0, r1, c1) 与爬动相位（屏幕像素）。
    pub copied: Option<(u32, u32, u32, u32)>,
    pub ants: f32,
    /// 拆分窗格视图。
    pub split: Option<SplitView>,
    /// 可见范围内的会话格式覆盖与填充标记。
    pub formats: HashMap<(u32, u32), CellFormat>,
    pub marks: HashMap<(u32, u32), String>,
    /// 可见范围内按字符的字体颜色覆盖。
    pub text_colors: HashMap<(u32, u32), Vec<TextColorRun>>,
    /// Ctrl 追加的多块选区快照。
    pub extra_selections: Vec<Selection>,
    /// 当前工作表生效的自动筛选与筛选是否正在生效（行号变蓝等）。
    pub auto_filter: Option<AutoFilter>,
    pub filtering: bool,
    /// 当前工作表有效分级显示（文件 outline + 会话增删）。
    pub outline: EffectiveOutline,
    /// 当前工作表形状与内嵌图片、拖动偏移（SheetLens ShapeLayer）。
    pub shapes: Vec<peekpad_core::excel::Shape>,
    pub shape_media: Rc<HashMap<String, peekpad_core::excel::MediaImage>>,
    pub shape_offsets: HashMap<usize, (f64, f64)>,
}

/// 新建工作簿时的视图：文件自己写了分页预览，或任一工作表设了打印区域，就从分页预览打开
/// （对应 SheetLens `initialView`）。
pub(super) fn initial_view_mode(book: &Book, sheet: &str) -> ViewMode {
    let opening = book.info.sheets.iter().find(|info| info.name == sheet);
    if opening.and_then(|info| info.state.view.as_deref()) == Some("pageBreakPreview") {
        return ViewMode::PageBreak;
    }
    if book.info.sheets.iter().any(|info| info.print_area) {
        ViewMode::PageBreak
    } else {
        ViewMode::Normal
    }
}

/// 工作表范围之外补出的空白行列（对应 SheetLens 的 VOID_MIN_ROWS / VOID_MIN_COLS），
/// 让网格和滚动条一直铺满视口，行列表头也跟着延续。
pub const VOID_ROWS: u32 = 64;
pub const VOID_COLS: u32 = 16;

fn build_line_outline(mut facts: Vec<(u32, u32)>, summary_after: bool) -> Option<LineOutline> {
    facts.retain(|(_, level)| *level > 0);
    if facts.is_empty() {
        return None;
    }
    facts.sort_by_key(|(line, _)| *line);
    let levels: HashMap<u32, u32> = facts.iter().copied().collect();
    let max_level = facts.iter().map(|(_, l)| *l).max().unwrap_or(0);
    let mut groups = Vec::new();
    for level in 1..=max_level {
        let mut from: Option<u32> = None;
        let mut to: u32 = 0;
        let close = |from: &mut Option<u32>, to: u32, groups: &mut Vec<OutlineGroup>| {
            if let Some(start) = from.take() {
                groups.push(OutlineGroup {
                    level,
                    from: start,
                    to,
                    summary: if summary_after { to + 1 } else { start.saturating_sub(1) },
                });
            }
        };
        for &(line, own) in &facts {
            if own < level {
                close(&mut from, to, &mut groups);
                continue;
            }
            match from {
                None => {
                    from = Some(line);
                    to = line;
                }
                Some(_) if line == to + 1 => {
                    to = line;
                }
                Some(_) => {
                    close(&mut from, to, &mut groups);
                    from = Some(line);
                    to = line;
                }
            }
        }
        close(&mut from, to, &mut groups);
    }
    Some(LineOutline {
        groups,
        levels,
        strips: max_level + 1,
        summary_after,
    })
}

pub(super) fn build_metrics(sheet: &str, layout: SheetLayout, mdw: f64) -> SheetMetrics {
    let sheet_rows = layout.rows.max(1);
    let sheet_cols = layout.cols.max(1);
    let rows = sheet_rows + VOID_ROWS;
    let cols = sheet_cols + VOID_COLS;
    let hidden_rows: HashSet<u32> = layout.hidden_rows.iter().copied().collect();
    let hidden_cols: HashSet<u32> = layout.hidden_cols.iter().copied().collect();

    let default_row_h = if layout.default_row_height_px > 0.0 {
        layout.default_row_height_px
    } else {
        FALLBACK_ROW_H
    };
    let mut row_offsets = Vec::with_capacity(rows as usize + 1);
    let mut acc = 0.0;
    for r in 0..rows {
        row_offsets.push(acc);
        if hidden_rows.contains(&r) {
            continue;
        }
        let h = layout
            .row_heights_px
            .get(&r)
            .copied()
            .unwrap_or(default_row_h);
        acc += h.max(0.0);
    }
    row_offsets.push(acc);

    let default_chars = if layout.default_col_width_chars > 0.0 {
        layout.default_col_width_chars
    } else {
        FALLBACK_COL_CHARS
    };
    let default_col_px = chars_to_px(default_chars, mdw);
    let mut col_offsets = Vec::with_capacity(cols as usize + 1);
    let mut acc = 0.0;
    for c in 0..cols {
        col_offsets.push(acc);
        if hidden_cols.contains(&c) {
            continue;
        }
        let w = layout
            .col_widths_chars
            .get(&c)
            .copied()
            .map(|chars| chars_to_px(chars, mdw))
            .unwrap_or_else(|| chars_to_px(default_chars, mdw));
        acc += w.max(0.0);
    }
    col_offsets.push(acc);

    SheetMetrics {
        sheet: sheet.to_owned(),
        layout,
        col_offsets,
        row_offsets,
        hidden_rows,
        hidden_cols,
        mdw,
        default_row_h,
        default_col_px,
        col_width_overrides: HashMap::new(),
        row_height_overrides: HashMap::new(),
    }
}

/// 滚动靠近末尾时按 SheetLens `resizeVoid` 的规则追加/回收空白行列：
/// 快滚到已持有范围末端时按半个屏幕一步补齐；离末端超过两个保留区时回收。
pub(super) fn top_up_void_count(
    current: f64,
    edge: f64,
    used: f64,
    size: f64,
    keep: f64,
    step: f64,
) -> f64 {
    if size <= 0.0 || !edge.is_finite() {
        return current;
    }
    let mut next = current;
    let held = used + next * size;
    if edge >= held {
        let steps = ((edge - held) / (step * size)).ceil().max(1.0);
        next += steps * step;
    }
    let reached = used + next * size;
    if reached - edge > 2.0 * keep * size {
        next = keep.max(((edge + keep * size - used) / size).ceil()).max(0.0);
    }
    next.round()
}

/// 每次渲染前调用：根据当前滚动位置维护网格末尾空白行列的数量。
pub fn maintain_void(state: &mut ExcelState, fallback_vp: (f64, f64)) {
    let Some(mut metrics) = state.metrics.clone() else {
        return;
    };
    let (cw, ch) = state.viewport.get();
    let vp = if cw > 0.0 && ch > 0.0 {
        (cw as f64, ch as f64)
    } else {
        fallback_vp
    };
    let (view_w, view_h, _) = view_size(state, &metrics, vp);
    if view_w <= 0.0 || view_h <= 0.0 {
        return;
    }
    let base_row_h = metrics.default_row_h.max(1.0);
    let base_col_w = metrics.default_col_px.max(1.0);
    let screen_rows = (view_h / base_row_h).ceil().max(1.0);
    let screen_cols = (view_w / base_col_w).ceil().max(1.0);
    let keep_rows = (VOID_ROWS as f64).max(screen_rows);
    let keep_cols = (VOID_COLS as f64).max(screen_cols);
    let step_rows = (screen_rows / 2.0).ceil().max(1.0);
    let step_cols = (screen_cols / 2.0).ceil().max(1.0);
    let used_rows = metrics.row_offsets[metrics.sheet_rows() as usize];
    let used_cols = metrics.col_offsets[metrics.sheet_cols() as usize];
    let cur_void_rows = (metrics.rows() - metrics.sheet_rows()) as f64;
    let cur_void_cols = (metrics.cols() - metrics.sheet_cols()) as f64;
    // 拆分窗格滚的是各窗格的滚动带（v_top / v_bottom / h_left / h_right），主滚动位置
    // scroll_x / scroll_y 在拆分期间不动——空白行/列要按各带最远的可见边来补，否则拆开后
    // 滚到已有空白区尽头就滚不动了。窗格体高/宽与 paint_split / split_pane_views 一致。
    let (edge_y, edge_x) = match state.split.zip(split_layout(state, &metrics, vp)) {
        Some((split, layout)) => {
            let z = state.zoom.max(0.01);
            let bw_left = ((layout.split_x - layout.header_w).max(0.0) as f64 / z).max(1.0);
            let bw_right = ((layout.cw - layout.right_x).max(0.0) as f64 / z).max(1.0);
            let bw_full = ((layout.cw - layout.header_w).max(0.0) as f64 / z).max(1.0);
            let bh_top = ((layout.split_y - layout.header_h).max(0.0) as f64 / z).max(1.0);
            let bh_bottom = ((layout.ch - layout.bottom_y).max(0.0) as f64 / z).max(1.0);
            let bh_full = ((layout.ch - layout.header_h).max(0.0) as f64 / z).max(1.0);
            let edge_y = if layout.has_y {
                (split.v_top + bh_top).max(split.v_bottom + bh_bottom)
            } else {
                split.v_top + bh_full
            };
            let edge_x = if layout.has_x {
                (split.h_left + bw_left).max(split.h_right + bw_right)
            } else {
                split.h_left + bw_full
            };
            (edge_y, edge_x)
        }
        None => (state.scroll_y + view_h, state.scroll_x + view_w),
    };
    let next_rows = top_up_void_count(
        cur_void_rows,
        edge_y,
        used_rows,
        base_row_h,
        keep_rows,
        step_rows,
    );
    let next_cols = top_up_void_count(
        cur_void_cols,
        edge_x,
        used_cols,
        base_col_w,
        keep_cols,
        step_cols,
    );
    let new_void_rows = next_rows.max(0.0) as u32;
    let new_void_cols = next_cols.max(0.0) as u32;
    if new_void_rows == cur_void_rows as u32 && new_void_cols == cur_void_cols as u32 {
        return;
    }
    let m = Rc::make_mut(&mut metrics);
    m.resize_void(new_void_rows, new_void_cols);
    state.metrics = Some(metrics);
}

#[cfg(test)]
mod void_tests {
    use super::*;

    #[test]
    fn void_top_up_grows_past_the_end_and_releases_far_away() {
        // 使用 100px 的默认尺寸：used=500，初始余量 16（共 2100）
        let used = 500.0;
        let size = 100.0;
        let keep = 16.0;
        let step = 8.0;
        // 还没到末尾：不动
        assert_eq!(top_up_void_count(16.0, 2000.0, used, size, keep, step), 16.0);
        // 滚到已持有范围末端：按半个屏幕一步追加
        let grown = top_up_void_count(16.0, 2200.0, used, size, keep, step);
        assert!(grown >= 24.0, "grew={grown}");
        let held = used + grown * size;
        assert!(held > 2200.0);
        // 离末端超过两个保留区：回收到 keep 左右
        let released = top_up_void_count(200.0, 600.0, used, size, keep, step);
        assert!(released <= keep + 1.0, "released={released}");
        // 中等距离：保持 hysteresis 不回收
        let stayed = top_up_void_count(30.0, 1500.0, used, size, keep, step);
        assert_eq!(stayed, 30.0);
    }
}
