//! Excel 解析与排版核心：xlsx / xlsm / xlsb / xls / ods → 工作簿模型。
//!
//! 移植自 SheetLens（wangjianguo0405/sheet-lens）`src-tauri/src` 中的纯 Rust 模块，
//! 保留原模块划分：`excel`（读取、检索、筛选）、`layout`（版式模型）、`numfmt`（数字/日期格式）、
//! `formula`（公式求值）、`cond`（条件格式）、`drawing`（图形、批注）。

mod cond;
mod drawing;
mod excel;
mod formula;
mod layout;
mod media;
mod numfmt;

pub use excel::{
    Block, Book, Cell, CellPos, Hit, Matcher, Sheet, SheetInfo, ValueCount, WorkbookInfo, load,
};
pub use drawing::{
    Anchor, Arrow, CustomCommand, CustomGeometry, CustomGuide, CustomPath, Fill, GroupFrame,
    PatternFill, RadialPath, Run, Shape, Stop, Stroke, Text, TextSpacing,
};
pub use layout::{
    AutoFilter, BorderEdge, CellBorder, CellPattern, CellStyle, ColumnStyle, DataBarCell,
    DataValidation, HyperlinkCell, IconCell,
    MergeRect, NoteCell, PageSetup, RichCell, RichFont, RichRun, SheetLayout, SheetState,
    set_short_date,
};
pub use media::{
    ExternalLink, MediaImage, base64, image_mime, read_linked_media, read_media,
    resolve_external_link,
};

/// 按区域设置标签（如 `ja-JP`）切换内置日期格式的解释方式，启动时调一次即可。
pub fn apply_reader_locale(tag: &str) {
    let locale = layout::reader_locale_from_tag(tag);
    layout::set_reader_locale(locale);
    numfmt::set_reader_locale(locale);
}
