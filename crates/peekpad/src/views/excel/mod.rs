//! Excel 网格视图：用 GPUI canvas 按 `SheetLayout` + `Book::cells` 自绘。
//!
//! 几何与配色对齐 SheetLens：列头高 26px、行头宽度随行号位数变化、单元格内边距
//! 左 3 右 2、选区墨色 #217346、网格线为 border 色 60% 透明度。
//!
//! 按职责拆分为子模块：
//! - `model`：视图状态、选区、版式度量（含末尾空白行列余量）
//! - `geometry`：坐标换算、滚动条/缩放/冻结/选区导出
//! - `style`：字体映射与单元格样式/合并区访问
//! - `prepare`：把可见区域抓成 `GridPaint` 快照
//! - `paint`：网格绘制入口与窗格绘制
//! - `decor` / `borders` / `text`：填充图案与图标、边框裁决、文字排版
//! - `input`：网格鼠标/键盘/选区/复制交互
//! - `session`：会话内格式、填充色/字体色、筛选与冻结/拆分切换

mod borders;
mod copy_html;
mod decor;
mod emf_raster;
mod geometry;
mod input;
mod model;
mod paint;
mod picture_raster;
mod prepare;
mod session;
pub(crate) mod shape_patterns;
mod sheet_rows;
pub(crate) mod shapes;
pub(crate) mod sheets;
mod style;
mod svg_raster;
mod text;

pub use geometry::{
    GoArea, GoTarget, SCROLLBAR_ARROW, SCROLLBAR_W, ScrollbarGeom, cell_reference, chars_to_px,
    clamp_scroll, col_at_point,
    column_label, ensure_selection_visible, freeze_px, h_scroll_range, h_scroll_target,
    header_dims,
    header_dims_for, index_at, merge_containing, parse_cell_ref, parse_range, parse_target,
    range_with_merges,
    row_at_point, row_header_width, selected_text, selection_rect, selection_tsv,
    set_h_scroll_target, set_zoom, snap_to_merge, split_hbars, split_layout, split_pane_views,
    split_tab_left_bar_span, split_tab_left_bar_span_with, split_tab_right_bar_span, split_vbars, HScrollTarget, SplitHBar,
    SplitLayout, SplitVBar,
    toggle_freeze, vertical_scrollbar, view_size, zoom_to_selection,
};
pub use model::{
    COL_HEADER_H, CellFormat, ExcelState, GridPaint, HoverTip, MAX_ZOOM, MIN_ZOOM, Selection,
    EffectiveOutline, LineOutline, OutlineGroup, OUTLINE_PAD, OUTLINE_STRIP_W, OUTLINE_TAIL,
    SelectionKind, SessionOutline, SessionSnapshot, SheetMetrics, SheetViewState, SplitView,
    RING_W, TextColorRun, VOID_COLS, VOID_ROWS, ViewMode, ZOOM_STEP, ZOOM_WHEEL_STEP, maintain_void,
};
pub use paint::paint;
pub use copy_html::selection_html;
pub use shapes::shape_doc_box;
pub use prepare::prepare;
pub use style::{apply_format, mapped_family, style_at};
pub use text::{cell_editor_layout, CellEditorLayout};
