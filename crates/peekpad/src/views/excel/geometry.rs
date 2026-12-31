use peekpad_core::excel::{Book, MergeRect};

use super::model::*;
use super::style::snapshot_cell;

/// 包含 (row, col) 的合并区域（整张表，不管是否在视口里）。
pub fn merge_containing(m: &SheetMetrics, row: u32, col: u32) -> Option<MergeRect> {
    m.layout
        .merges
        .iter()
        .find(|mr| {
            row >= mr.row
                && row < mr.row + mr.rows
                && col >= mr.col
                && col < mr.col + mr.cols
        })
        .copied()
}

/// 选区落进合并格时总是落到它的左上锚点（对应 SheetLens `select` 的 mergeAt 吸附）。
pub fn snap_to_merge(m: &SheetMetrics, row: u32, col: u32) -> (u32, u32) {
    merge_containing(m, row, col)
        .map(|mr| (mr.row, mr.col))
        .unwrap_or((row, col))
}

/// 两点描述的矩形，并按 Excel 规则撑大到完整覆盖它碰到的所有合并区域；
/// `from` 所在的合并格是选区锚点，整块恰好等于这一个合并区时返回单格选区。
/// 对应 SheetLens `rangeWithMerges`。
pub fn range_with_merges(m: &SheetMetrics, from: (u32, u32), to: (u32, u32)) -> Selection {
    let start = merge_containing(m, from.0, from.1);
    let mut top = from.0.min(to.0);
    let mut left = from.1.min(to.1);
    let mut bottom = from.0.max(to.0);
    let mut right = from.1.max(to.1);
    if let Some(s) = start {
        top = top.min(s.row);
        left = left.min(s.col);
        bottom = bottom.max(s.row + s.rows - 1);
        right = right.max(s.col + s.cols - 1);
    }
    let mut grew = true;
    while grew {
        grew = false;
        for mr in &m.layout.merges {
            let merge_bottom = mr.row + mr.rows - 1;
            let merge_right = mr.col + mr.cols - 1;
            if merge_bottom < top || mr.row > bottom {
                continue;
            }
            if merge_right < left || mr.col > right {
                continue;
            }
            if mr.row >= top && mr.col >= left && merge_bottom <= bottom && merge_right <= right {
                continue;
            }
            top = top.min(mr.row);
            left = left.min(mr.col);
            bottom = bottom.max(merge_bottom);
            right = right.max(merge_right);
            grew = true;
        }
    }
    if let Some(s) = start {
        if s.row == top
            && s.col == left
            && s.rows == bottom - top + 1
            && s.cols == right - left + 1
        {
            return Selection::cell(s.row, s.col);
        }
    }
    if top == bottom && left == right {
        return Selection::cell(top, left);
    }
    let anchor = start.map(|s| (s.row, s.col)).unwrap_or(from);
    let edge = (
        if to.0 >= from.0 { bottom } else { top },
        if to.1 >= from.1 { right } else { left },
    );
    Selection {
        kind: SelectionKind::Cells,
        anchor,
        focus: edge,
        bounds: Some((top, left, bottom, right)),
    }
}

/// 行头宽、列头高（均已按缩放倍率放大）。
pub fn header_dims_for(state: &ExcelState, m: &SheetMetrics, viewport: (f64, f64)) -> (f64, f64) {
    if !state.headings(m) {
        return (0.0, 0.0);
    }
    let z = state.zoom;
    let outline = state.outline(&m.layout);
    let col_gutter = outline.col_gutter() as f64 * z;
    let row_gutter = outline.row_gutter() as f64 * z;
    let header_h = COL_HEADER_H * z + col_gutter;
    let visible_h = ((viewport.1 - header_h) / z).max(1.0);
    let last_row = index_at(&m.row_offsets, state.scroll_y + visible_h - 0.001) as u32;
    let last_row = last_row.max(state.frozen_rows(m).saturating_sub(1));
    let header_w = row_header_width(last_row + 1) * z + row_gutter;
    (header_w, header_h)
}

pub fn header_dims(state: &ExcelState, m: &SheetMetrics) -> (f64, f64) {
    header_dims_for(state, m, state.viewport_size())
}

/// 冻结带占用的像素（宽, 高），已按缩放放大。
pub fn freeze_px(state: &ExcelState, m: &SheetMetrics) -> (f32, f32) {
    let z = state.zoom as f32;
    let fr = state.frozen_rows(m).min(m.rows()) as usize;
    let fc = state.frozen_cols(m).min(m.cols()) as usize;
    let h = if fr > 0 {
        (m.row_offsets[fr] * z as f64) as f32
    } else {
        0.0
    };
    let w = if fc > 0 {
        (m.col_offsets[fc] * z as f64) as f32
    } else {
        0.0
    };
    (w, h)
}

/// 竖向滚动条宽度（像素，不随缩放变化）。
pub const SCROLLBAR_W: f64 = 14.0;

/// 主滚动区的可见尺寸（未缩放文档像素）以及竖向滚动条是否出现。
pub fn view_size(state: &ExcelState, m: &SheetMetrics, viewport: (f64, f64)) -> (f64, f64, bool) {
    let z = state.zoom;
    let (header_w, header_h) = header_dims_for(state, m, viewport);
    // 冻结带只是遮在滚动内容上方的裁切区，不缩小可滚动的文档高度/宽度；
    // 滚动偏移是文档绝对坐标，滚动区起点被冻结带盖住（SheetLens 同）。
    let view_h = ((viewport.1 - header_h) / z).max(1.0);
    let vbar = m.grid_height() - view_h > 0.5;
    let reserve = if vbar { SCROLLBAR_W } else { 0.0 };
    let view_w = ((viewport.0 - header_w - reserve) / z).max(1.0);
    (view_w, view_h, vbar)
}

/// 竖向滚动条顶部/底部三角按钮占用的高度（像素）。
pub const SCROLLBAR_ARROW: f32 = 14.0;

/// 竖向滚动条几何（像素，相对画布左上角）。
#[derive(Clone, Copy, Debug)]
pub struct ScrollbarGeom {
    pub visible: bool,
    pub track_top: f32,
    pub track_h: f32,
    pub thumb_top: f32,
    pub thumb_h: f32,
}

/// 竖向滚动条：轨道从画布顶部延伸到底部，滑块长度/位置按主滚动区比例。
pub fn vertical_scrollbar(
    state: &ExcelState,
    m: &SheetMetrics,
    viewport: (f64, f64),
) -> ScrollbarGeom {
    if state.split.is_some() {
        return ScrollbarGeom {
            visible: false,
            track_top: 0.0,
            track_h: 0.0,
            thumb_top: 0.0,
            thumb_h: 0.0,
        };
    }
    let z = state.zoom;
    let (_, header_h) = header_dims_for(state, m, viewport);
    // 顶端/底端各留出三角按钮高度，滑块只在中间的轨道里走（与 paint_vertical 一致）。
    let arrow = if (viewport.1 as f32) > SCROLLBAR_ARROW * 2.0 + 8.0 {
        SCROLLBAR_ARROW
    } else {
        0.0
    };
    let track_top = arrow;
    let track_h = (viewport.1 as f32 - arrow * 2.0).max(1.0);
    let view_h = ((viewport.1 - header_h) / z).max(1.0);
    let max_scroll = (m.grid_height() - view_h).max(0.0);
    if max_scroll <= 0.5 {
        return ScrollbarGeom {
            visible: false,
            track_top,
            track_h,
            thumb_top: track_top,
            thumb_h: 0.0,
        };
    }
    let ratio = (state.scroll_y / max_scroll).clamp(0.0, 1.0) as f32;
    let share = (view_h / m.grid_height()).clamp(0.04, 1.0) as f32;
    let thumb_h = (track_h * share).max(24.0).min(track_h);
    let thumb_top = track_top + (track_h - thumb_h) * ratio;
    ScrollbarGeom {
        visible: true,
        track_top,
        track_h,
        thumb_top,
        thumb_h,
    }
}

/// 横向滚动条范围：(总宽, 可视宽, 最大滚动)（未缩放文档像素）。
pub fn h_scroll_range(state: &ExcelState, m: &SheetMetrics) -> Option<(f64, f64, f64)> {
    if state.split.is_some() {
        return None;
    }
    let vp = state.viewport_size();
    let (view_w, _, _) = view_size(state, m, vp);
    let max_scroll = (m.grid_width() - view_w).max(0.0);
    if max_scroll <= 0.5 {
        None
    } else {
        Some((m.grid_width(), view_w, max_scroll))
    }
}

/// 工作表横向滚动条要驱动的目标：普通模式是主滚动位置 `scroll_x`；只按行拆分（单一列带）
/// 时是拆分带 `h_left`（同 SheetLens：只有驱动对象从 view 换成 band，滚动条位置不变）。
#[derive(Clone, Copy, Debug)]
pub struct HScrollTarget {
    pub total: f64,
    pub view: f64,
    pub max_scroll: f64,
    pub scroll: f64,
    /// true 表示滚的是拆分带 `split.h_left` 而不是 `state.scroll_x`。
    pub split_band: bool,
}

pub fn h_scroll_target(state: &ExcelState, m: &SheetMetrics) -> Option<HScrollTarget> {
    if let Some(split) = state.split {
        // 有列拆分（左右两条带）时标签行画的是两条分开的拆分条，不走这个滚动条。
        if split.x_doc > 0.001 {
            return None;
        }
        let vp = state.viewport_size();
        let layout = split_layout(state, m, vp)?;
        let view = ((layout.cw as f64 - layout.header_w as f64).max(1.0)
            / state.zoom.max(0.01))
        .max(1.0);
        let total = m.grid_width();
        let max_scroll = (total - view).max(0.0);
        if max_scroll <= 0.5 {
            return None;
        }
        return Some(HScrollTarget {
            total,
            view,
            max_scroll,
            scroll: split.h_left,
            split_band: true,
        });
    }
    let vp = state.viewport_size();
    let (view_w, _, _) = view_size(state, m, vp);
    let max_scroll = (m.grid_width() - view_w).max(0.0);
    if max_scroll <= 0.5 {
        return None;
    }
    Some(HScrollTarget {
        total: m.grid_width(),
        view: view_w,
        max_scroll,
        scroll: state.scroll_x,
        split_band: false,
    })
}

/// 把横向滚动位置写到 `h_scroll_target` 对应的目标（普通模式 `scroll_x` 或行拆分带 `h_left`）。
pub fn set_h_scroll_target(state: &mut ExcelState, m: &SheetMetrics, value: f64) {
    let Some(target) = h_scroll_target(state, m) else {
        return;
    };
    let value = value.clamp(0.0, target.max_scroll);
    if target.split_band {
        if let Some(mut split) = state.split {
            split.h_left = value;
            state.split = Some(split);
        }
    } else {
        state.scroll_x = value;
        clamp_scroll(state, m);
    }
}

// ── 几何换算（照搬 sheet-lens `lib/core/gridMetrics.ts`） ────────────────────

/// Excel 列宽：文件里的字符数换算成像素。
pub fn chars_to_px(chars: f64, mdw: f64) -> f64 {
    (((chars * 256.0 + (128.0 / mdw).floor()) / 256.0) * mdw).floor()
}

/// 行头宽度随最大行号位数变化：28px 起，每多一位加 8px。
pub fn row_header_width(last_row_number: u32) -> f64 {
    let digits = last_row_number.max(1).to_string().len() as f64;
    (4.0 + 8.0 * digits).max(28.0)
}

/// 列号转字母：0 → A，25 → Z，26 → AA。
pub fn column_label(mut col: u32) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, (b'A' + (col % 26) as u8) as char);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    out
}

/// 像素位置落在哪一列/行：最大的 i 满足 offsets[i] <= pos；跳过 0 尺寸的隐藏行列。
pub fn index_at(offsets: &[f64], pos: f64) -> usize {
    let count = offsets.len().saturating_sub(1);
    if count <= 1 {
        return 0;
    }
    let passed = offsets[..count].partition_point(|&offset| offset <= pos);
    let mut i = passed.saturating_sub(1).min(count - 1);
    while i + 1 < count && offsets[i + 1] <= offsets[i] {
        i += 1;
    }
    i
}

/// 鼠标在网格内的 x（已减去行头宽度）落在哪一列（考虑冻结列）。
pub fn col_at_point(m: &SheetMetrics, scroll_x: f64, zoom: f64, frozen_cols: u32, gx: f64) -> u32 {
    let cols = m.cols();
    let frz_c = frozen_cols.min(cols) as usize;
    let frz_w = if frz_c > 0 {
        m.col_offsets[frz_c] * zoom
    } else {
        0.0
    };
    let index = if frz_c > 0 && gx < frz_w {
        index_at(&m.col_offsets, (gx / zoom).max(0.0)).min(frz_c.saturating_sub(1))
    } else {
        // 冻结与滚动窗格共用单元格原点；滚动列的偏移直接叠加滚动量（gx 已含冻结宽）
        index_at(&m.col_offsets, scroll_x + (gx / zoom).max(0.0))
    };
    index.min(cols as usize - 1) as u32
}

/// 鼠标在网格内的 y（已减去列头高度）落在哪一行（考虑冻结行）。
pub fn row_at_point(m: &SheetMetrics, scroll_y: f64, zoom: f64, frozen_rows: u32, gy: f64) -> u32 {
    let rows = m.rows();
    let frz_r = frozen_rows.min(rows) as usize;
    let frz_h = if frz_r > 0 {
        m.row_offsets[frz_r] * zoom
    } else {
        0.0
    };
    let index = if frz_r > 0 && gy < frz_h {
        index_at(&m.row_offsets, (gy / zoom).max(0.0)).min(frz_r.saturating_sub(1))
    } else {
        index_at(&m.row_offsets, scroll_y + (gy / zoom).max(0.0))
    };
    index.min(rows as usize - 1) as u32
}

/// 解析单元格引用（`A1`、`$B$12`）。
pub fn parse_cell_ref(text: &str) -> Option<(u32, u32)> {
    let s = text.trim().replace('$', "");
    let letters_end = s.find(|c: char| c.is_ascii_digit())?;
    if letters_end == 0 {
        return None;
    }
    let col_part = &s[..letters_end];
    let row_part = &s[letters_end..];
    if !col_part.chars().all(|c| c.is_ascii_alphabetic())
        || row_part.is_empty()
        || !row_part.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let mut col: u64 = 0;
    for ch in col_part.chars() {
        col = col * 26 + (ch.to_ascii_uppercase() as u64 - b'A' as u64 + 1);
        if col > u32::MAX as u64 {
            return None;
        }
    }
    let row: u64 = row_part.parse().ok()?;
    if row == 0 || row > u32::MAX as u64 {
        return None;
    }
    Some(((row - 1) as u32, (col - 1) as u32))
}

/// 解析 `A1` 或 `A1:B3`，返回 (anchor, focus)。
pub fn parse_range(text: &str) -> Option<((u32, u32), (u32, u32))> {
    let text = text.trim();
    if let Some((first, last)) = text.split_once(':') {
        Some((parse_cell_ref(first)?, parse_cell_ref(last)?))
    } else {
        let cell = parse_cell_ref(text)?;
        Some((cell, cell))
    }
}

/// 定位目标里的一块区域（对应 SheetLens `Target` 的单个 area）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoArea {
    Cells {
        anchor: (u32, u32),
        focus: (u32, u32),
    },
    Rows {
        from: u32,
        to: u32,
    },
    Cols {
        from: u32,
        to: u32,
    },
}

/// 名称框 / 定位对话框解析出的目标：可选的工作表名，加一个或多个逗号分隔的区域
/// （同 SheetLens `parseTarget`：`A1`、`A1:B2`、`3`、`3:5`、`D`、`B:D`、
/// `Sheet1!A1`、`'My Sheet'!A1:B2`、`A1,B2:C3`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoTarget {
    pub sheet: Option<String>,
    pub areas: Vec<GoArea>,
}

/// 定位目标解析用到的 Excel 行列上限（同 SheetLens `MAX_ROW` / `MAX_COL`）。
const GO_MAX_ROW: u64 = 1_048_576;
const GO_MAX_COL: u32 = 16_384;

fn parse_go_area(reference: &str) -> Option<GoArea> {
    let reference = reference.trim();
    if reference.is_empty() {
        return None;
    }
    if let Some((anchor, focus)) = parse_range(reference) {
        return Some(GoArea::Cells { anchor, focus });
    }
    let plain = reference.replace('$', "");
    let row_of = |text: &str| -> Option<u32> {
        if text.is_empty() || !text.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let row: u64 = text.parse().ok()?;
        if row == 0 || row > GO_MAX_ROW {
            return None;
        }
        Some((row - 1) as u32)
    };
    let col_of = |text: &str| -> Option<u32> {
        let text = text.trim();
        if text.is_empty() || text.len() > 3 || !text.chars().all(|c| c.is_ascii_alphabetic()) {
            return None;
        }
        parse_cell_ref(&format!("{text}1"))
            .map(|(_, col)| col)
            .filter(|col| *col < GO_MAX_COL)
    };
    if let Some((first, last)) = plain.split_once(':') {
        if let (Some(a), Some(b)) = (row_of(first.trim()), row_of(last.trim())) {
            return Some(GoArea::Rows {
                from: a.min(b),
                to: a.max(b),
            });
        }
        if let (Some(a), Some(b)) = (col_of(first), col_of(last)) {
            return Some(GoArea::Cols {
                from: a.min(b),
                to: a.max(b),
            });
        }
        return None;
    }
    if let Some(row) = row_of(&plain) {
        return Some(GoArea::Rows { from: row, to: row });
    }
    if let Some(col) = col_of(&plain) {
        return Some(GoArea::Cols { from: col, to: col });
    }
    None
}

/// 解析名称框/定位对话框输入（对应 SheetLens `parseTarget`）。
pub fn parse_target(text: &str) -> Option<GoTarget> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut sheet: Option<String> = None;
    let mut areas = Vec::new();
    for part in trimmed.split(',') {
        let piece = part.trim();
        if piece.is_empty() {
            return None;
        }
        let (part_sheet, reference) = match piece.rfind('!') {
            Some(bang) => {
                let raw = piece[..bang].trim();
                let unquoted = raw
                    .strip_prefix('\'')
                    .and_then(|rest| rest.strip_suffix('\''))
                    .unwrap_or(raw)
                    .trim();
                let name = (!unquoted.is_empty()).then(|| unquoted.to_owned());
                (name, &piece[bang + 1..])
            }
            None => (None, piece),
        };
        if let Some(name) = part_sheet {
            if sheet.as_deref().is_some_and(|existing| existing != name) {
                return None;
            }
            sheet = Some(name);
        }
        areas.push(parse_go_area(reference)?);
    }
    if areas.is_empty() {
        return None;
    }
    Some(GoTarget { sheet, areas })
}

// ── 滚动与缩放辅助 ──────────────────────────────────────────────────────────

/// 限制滚动偏移在内容范围内（考虑冻结带、缩放与竖向滚动条）。
pub fn clamp_scroll(state: &mut ExcelState, m: &SheetMetrics) {
    let (view_w, view_h, _) = view_size(state, m, state.viewport_size());
    state.scroll_x = state.scroll_x.clamp(0.0, (m.grid_width() - view_w).max(0.0));
    state.scroll_y = state.scroll_y.clamp(0.0, (m.grid_height() - view_h).max(0.0));
}

/// 键盘移动选区后，保证聚焦的格子留在视口里（冻结带里的格子总是可见）。
pub fn ensure_selection_visible(state: &mut ExcelState, m: &SheetMetrics) {
    if let Some(mut split) = state.split {
        // 拆分窗格：只滚动选区所在窗格的那条滚动带（不改变其它窗格）
        let vp = state.viewport_size();
        let (hw, hh) = header_dims_for(state, m, vp);
        let z = state.zoom;
        let has_x = split.x_doc > 0.001;
        let has_y = split.y_doc > 0.001;
        let split_x = if has_x {
            (hw + split.x_doc * z)
                .clamp(hw + 1.0, (vp.0 - 3.0).max(hw + 1.0))
        } else {
            0.0
        };
        let split_y = if has_y {
            (hh + split.y_doc * z)
                .clamp(hh + 1.0, (vp.1 - 3.0).max(hh + 1.0))
        } else {
            0.0
        };
        let right_x = split_x + 3.0;
        let bottom_y = split_y + 3.0;
        let (row, col) = state.selection.focus;
        let row_off = m.row_offsets.get(row as usize).copied().unwrap_or(0.0);
        let col_off = m.col_offsets.get(col as usize).copied().unwrap_or(0.0);
        // 滚动聚焦窗格（最近一次点击所在的上下/左右窗格）的那条滚动带，同 SheetLens
        // useGridNavigation 用 splitFocus 选窗格；没有拆分的那个轴所有窗格共用一条带
        // （v_top / h_left），键盘导航同样要把它滚到选区可见。
        let bottom = has_y && split.focus_bottom;
        let body_h = if bottom {
            ((vp.1 - bottom_y) / z).max(1.0)
        } else if has_y {
            ((split_y - hh) / z).max(1.0)
        } else {
            ((vp.1 - hh) / z).max(1.0)
        };
        let band = if bottom {
            &mut split.v_bottom
        } else {
            &mut split.v_top
        };
        let y1 = row_off + m.row_h(row);
        if row_off < *band {
            *band = row_off;
        } else if y1 > *band + body_h {
            *band = y1 - body_h;
        }
        *band = band.clamp(0.0, (m.grid_height() - body_h).max(0.0));
        let right = has_x && split.focus_right;
        let body_w = if right {
            ((vp.0 - right_x) / z).max(1.0)
        } else if has_x {
            ((split_x - hw) / z).max(1.0)
        } else {
            ((vp.0 - hw) / z).max(1.0)
        };
        let band = if right {
            &mut split.h_right
        } else {
            &mut split.h_left
        };
        let x1 = col_off + m.col_w(col);
        if col_off < *band {
            *band = col_off;
        } else if x1 > *band + body_w {
            *band = x1 - body_w;
        }
        *band = band.clamp(0.0, (m.grid_width() - body_w).max(0.0));
        state.split = Some(split);
        return;
    }
    let (view_w, view_h, _) = view_size(state, m, state.viewport_size());
    let frz_r = state.frozen_rows(m);
    let frz_c = state.frozen_cols(m);
    let (row, col) = state.selection.focus;
    if row >= frz_r && (row as usize) < m.rows() as usize {
        let y0 = m.row_offsets[row as usize];
        let y1 = m.row_offsets[row as usize + 1];
        // 滚动区可见文档范围从「滚动偏移 + 冻结行高」开始（冻结带盖住上方）
        let frozen_h = if frz_r > 0 {
            m.row_offsets[frz_r.min(m.rows()) as usize]
        } else {
            0.0
        };
        let top = state.scroll_y + frozen_h;
        if y0 < top {
            state.scroll_y = (y0 - frozen_h).max(0.0);
        } else if y1 > state.scroll_y + view_h {
            state.scroll_y = y1 - view_h;
        }
    }
    if col >= frz_c && (col as usize) < m.cols() as usize {
        let x0 = m.col_offsets[col as usize];
        let x1 = m.col_offsets[col as usize + 1];
        let frozen_w = if frz_c > 0 {
            m.col_offsets[frz_c.min(m.cols()) as usize]
        } else {
            0.0
        };
        let left = state.scroll_x + frozen_w;
        if x0 < left {
            state.scroll_x = (x0 - frozen_w).max(0.0);
        } else if x1 > state.scroll_x + view_w {
            state.scroll_x = x1 - view_w;
        }
    }
    state.scroll_x = state.scroll_x.clamp(0.0, (m.grid_width() - view_w).max(0.0));
    state.scroll_y = state.scroll_y.clamp(0.0, (m.grid_height() - view_h).max(0.0));
}

/// 改变缩放；`anchor_local` 是画布内要保持在原文档位置的锚点（默认取视口中心）。
pub fn set_zoom(
    state: &mut ExcelState,
    m: &SheetMetrics,
    new_zoom: f64,
    anchor_local: Option<(f64, f64)>,
) {
    let new_zoom = ((new_zoom * 100.0).round() / 100.0).clamp(MIN_ZOOM, MAX_ZOOM);
    let old_zoom = state.zoom;
    if (new_zoom - old_zoom).abs() < 1e-9 {
        return;
    }
    let vp = state.viewport_size();
    let (hw_old, hh_old) = header_dims(state, m);
    let anchor = anchor_local.unwrap_or(((vp.0 + hw_old) / 2.0, (vp.1 + hh_old) / 2.0));
    let doc_x = state.scroll_x + ((anchor.0 - hw_old) / old_zoom).max(0.0);
    let doc_y = state.scroll_y + ((anchor.1 - hh_old) / old_zoom).max(0.0);
    state.zoom = new_zoom;
    let (hw_new, hh_new) = header_dims_for(state, m, vp);
    state.scroll_x = (doc_x - ((anchor.0 - hw_new) / new_zoom).max(0.0)).max(0.0);
    state.scroll_y = (doc_y - ((anchor.1 - hh_new) / new_zoom).max(0.0)).max(0.0);
    clamp_scroll(state, m);
}

/// 缩放至选定区域（把选区外框放进视口）。
pub fn zoom_to_selection(state: &mut ExcelState, m: &SheetMetrics) {
    let rows = m.rows();
    let cols = m.cols();
    let (r0, r1) = state.selection.row_range(rows);
    let (c0, c1) = state.selection.col_range(cols);
    let (hw, hh) = header_dims(state, m);
    let vp = state.viewport_size();
    let avail_w = (vp.0 - hw).max(50.0);
    let avail_h = (vp.1 - hh).max(50.0);
    let sel_w =
        (m.col_offsets[(c1 + 1).min(cols) as usize] - m.col_offsets[c0 as usize]).max(1.0);
    let sel_h =
        (m.row_offsets[(r1 + 1).min(rows) as usize] - m.row_offsets[r0 as usize]).max(1.0);
    let zoom = ((avail_w / sel_w).min(avail_h / sel_h) * 0.92).clamp(MIN_ZOOM, MAX_ZOOM);
    state.zoom = ((zoom * 100.0).round() / 100.0).clamp(MIN_ZOOM, MAX_ZOOM);
    let frz_r = state.frozen_rows(m) as usize;
    let frz_c = state.frozen_cols(m) as usize;
    let frozen_h = if (r0 as usize) >= frz_r {
        m.row_offsets.get(frz_r).copied().unwrap_or(0.0)
    } else {
        0.0
    };
    let frozen_w = if (c0 as usize) >= frz_c {
        m.col_offsets.get(frz_c).copied().unwrap_or(0.0)
    } else {
        0.0
    };
    state.scroll_x = (m.col_offsets[c0 as usize] - frozen_w).max(0.0);
    state.scroll_y = (m.row_offsets[r0 as usize] - frozen_h).max(0.0);
    clamp_scroll(state, m);
}

/// 切换冻结窗格：已冻结则取消；未冻结则在当前活动单元格上方/左侧冻结。
pub fn toggle_freeze(state: &mut ExcelState, m: &SheetMetrics) {
    if state.is_frozen(m) {
        state.freeze = Some((0, 0));
    } else {
        let (row, col) = state.selection.anchor;
        state.freeze = Some((
            row.min(m.rows().saturating_sub(1)),
            col.min(m.cols().saturating_sub(1)),
        ));
        // 冻结与拆分互斥（Excel / SheetLens 同）
        state.split = None;
    }
    clamp_scroll(state, m);
}

/// 拆分窗格的屏幕几何（相对画布左上角；对应 SheetLens `splitPanes` 的 splitX/splitY）。
#[derive(Clone, Copy, Debug)]
pub struct SplitLayout {
    pub has_x: bool,
    pub has_y: bool,
    pub split_x: f32,
    pub split_y: f32,
    pub right_x: f32,
    pub bottom_y: f32,
    pub header_w: f32,
    pub header_h: f32,
    pub cw: f32,
    pub ch: f32,
}

impl SplitLayout {
    /// 给定画布局部坐标，判断落在右侧 / 下侧窗格。
    pub fn pane_at(&self, x: f32, y: f32) -> (bool, bool) {
        let right = self.has_x && x >= self.right_x;
        let bottom = self.has_y && y >= self.bottom_y;
        (right, bottom)
    }
    pub fn cell_origin(&self, right: bool, bottom: bool) -> (f32, f32) {
        (
            if right { self.right_x } else { self.header_w },
            if bottom { self.bottom_y } else { self.header_h },
        )
    }
}

pub fn split_layout(state: &ExcelState, m: &SheetMetrics, viewport: (f64, f64)) -> Option<SplitLayout> {
    let s = state.split?;
    let z = state.zoom as f32;
    let show = state.headings(m);
    let outline = state.outline(&m.layout);
    let col_gutter = if show { outline.col_gutter() * z } else { 0.0 };
    let row_gutter = if show { outline.row_gutter() * z } else { 0.0 };
    let header_h = if show { COL_HEADER_H as f32 * z + col_gutter } else { 0.0 };
    let cw = viewport.0 as f32;
    let ch = viewport.1 as f32;
    let has_x = s.x_doc > 0.001;
    let has_y = s.y_doc > 0.001;
    let body_h_doc = ((ch - header_h) / z).max(1.0) as f64;
    let last_est = index_at(&m.row_offsets, s.v_bottom.max(s.v_top) + body_h_doc) as u32;
    let header_w = if show {
        row_header_width((last_est + 1).min(m.sheet_rows())) as f32 * z + row_gutter
    } else {
        0.0
    };
    let split_x = if has_x {
        (header_w + (s.x_doc * state.zoom) as f32)
            .clamp(header_w + 1.0, (cw - 3.0).max(header_w + 1.0))
    } else {
        0.0
    };
    let split_y = if has_y {
        (header_h + (s.y_doc * state.zoom) as f32)
            .clamp(header_h + 1.0, (ch - 3.0).max(header_h + 1.0))
    } else {
        0.0
    };
    Some(SplitLayout {
        has_x,
        has_y,
        split_x,
        split_y,
        right_x: split_x + 3.0,
        bottom_y: split_y + 3.0,
        header_w,
        header_h,
        cw,
        ch,
    })
}

/// 拆分窗格里每个窗格的 (scroll_x, scroll_y, body_w, body_h)（文档像素单位），
/// 切分方式与 `paint.rs::paint_split` 一致；`prepare` 用它把单元格快照范围扩到所有窗格的
/// 可见区域，否则只有主视口 (scroll_x, scroll_y) 范围内的窗格有内容。
pub fn split_pane_views(
    state: &ExcelState,
    m: &SheetMetrics,
    viewport: (f64, f64),
) -> Vec<(f64, f64, f64, f64)> {
    let Some(layout) = split_layout(state, m, viewport) else {
        return Vec::new();
    };
    let Some(split) = state.split else {
        return Vec::new();
    };
    let z = state.zoom.max(0.01);
    let cw = layout.cw as f64;
    let ch = layout.ch as f64;
    let hw = layout.header_w as f64;
    let hh = layout.header_h as f64;
    let split_x = layout.split_x as f64;
    let split_y = layout.split_y as f64;
    let right_x = layout.right_x as f64;
    let bottom_y = layout.bottom_y as f64;
    let body = |x1: f64, ox: f64, y1: f64, oy: f64| -> (f64, f64) {
        (((x1 - ox).max(1.0)) / z, ((y1 - oy).max(1.0)) / z)
    };
    let mut out = Vec::new();
    match (layout.has_x, layout.has_y) {
        (true, true) => {
            let (lw, th) = body(split_x, hw, split_y, hh);
            let (rw, _) = body(cw, right_x, split_y, hh);
            let (_, bh) = body(cw, right_x, ch, bottom_y);
            out.push((split.h_left, split.v_top, lw, th));
            out.push((split.h_right, split.v_top, rw, th));
            out.push((split.h_left, split.v_bottom, lw, bh));
            out.push((split.h_right, split.v_bottom, rw, bh));
        }
        (true, false) => {
            let (lw, bh) = body(split_x, hw, ch, hh);
            let (rw, _) = body(cw, right_x, ch, hh);
            out.push((split.h_left, split.v_top, lw, bh));
            out.push((split.h_right, split.v_top, rw, bh));
        }
        (false, true) => {
            let (bw, th) = body(cw, hw, split_y, hh);
            let (_, bh) = body(cw, hw, ch, bottom_y);
            out.push((split.h_left, split.v_top, bw, th));
            out.push((split.h_left, split.v_bottom, bw, bh));
        }
        (false, false) => {}
    }
    out
}

/// 标签行里列拆分左带横向滚动条在网格局部坐标的区间 `(x0, x1)`：占左窗格（`0..split_x`）
/// 右侧的 1/3（至少 96px），右端紧贴拆分线（同 Excel 拆分的左条胶囊轨道）。
pub fn split_tab_left_bar_span(layout: &SplitLayout) -> (f32, f32) {
    split_tab_left_bar_span_with(layout, None)
}

/// 同上，但可用 `bar_width`（标签行 `⋮` 手柄拖出的宽度，`sheet_bar_width`）覆盖默认的 1/3 宽；
/// 宽度限制在 96px 到 `split_x - 96px` 之间（左窗格剩余部分留给标签条）。
pub fn split_tab_left_bar_span_with(
    layout: &SplitLayout,
    bar_width: Option<f32>,
) -> (f32, f32) {
    let split_x = layout.split_x;
    let region = match bar_width {
        Some(w) => w.clamp(96.0, (split_x - 96.0).max(96.0)),
        None => (split_x / 3.0).max(96.0),
    }
    .min(split_x);
    let x0 = (split_x - region).max(0.0);
    (x0, split_x.max(x0))
}

/// 标签行里列拆分右带横向滚动条的区间 `(x0, x1)`：从拆分线 + 3px 到行末前 16px
/// （留出竖向滚动条槽，与 SheetLens 的 SPLIT_BAR_SPACE 一致）。
pub fn split_tab_right_bar_span(layout: &SplitLayout) -> (f32, f32) {
    let x0 = layout.split_x + 3.0;
    let x1 = (layout.cw - 16.0).max(x0);
    (x0, x1)
}

/// 拆分窗格的竖向滚动条几何（相对画布左上角，宽 14px）。
/// `arrow` 是顶部/底部三角步进按钮的高度（带太短时为 0，与普通竖向滚动条一致）。
#[derive(Clone, Copy, Debug)]
pub struct SplitVBar {
    pub bottom: bool,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub scroll: f64,
    pub max_scroll: f64,
    pub view_doc: f64,
    pub arrow: f32,
}

pub fn split_vbars(state: &ExcelState, m: &SheetMetrics, viewport: (f64, f64)) -> Vec<SplitVBar> {
    let Some(layout) = split_layout(state, m, viewport) else {
        return Vec::new();
    };
    let Some(split) = state.split else {
        return Vec::new();
    };
    let z = state.zoom;
    let bar_w = 14.0f32;
    let mut out = Vec::new();
    let make = |bottom: bool, y: f32, h: f32, scroll: f64| -> SplitVBar {
        // 下带（bl/br）没有表头，可见体高是 ch - bottom_y；上带与单带才是 h - 表头高。
        let body_px = if bottom {
            layout.ch as f64 - layout.bottom_y as f64
        } else {
            h as f64 - layout.header_h as f64
        };
        let view_doc = (body_px.max(1.0) / z).max(1.0);
        let max_scroll = (m.grid_height() - view_doc).max(0.0);
        let arrow = if h > SCROLLBAR_ARROW * 2.0 + 8.0 {
            SCROLLBAR_ARROW
        } else {
            0.0
        };
        SplitVBar {
            bottom,
            x: layout.cw - bar_w,
            y,
            w: bar_w,
            h,
            scroll,
            max_scroll,
            view_doc,
            arrow,
        }
    };
    if layout.has_y {
        out.push(make(false, 0.0, layout.split_y, split.v_top));
        out.push(make(true, layout.split_y, layout.ch - layout.split_y, split.v_bottom));
    } else {
        out.push(make(false, 0.0, layout.ch, split.v_top));
    }
    out
}

/// 拆分窗格横向滚动条在标签行/底部行里的几何（相对网格左缘 x 像素）。
/// `arrow` 是左右三角步进按钮的宽度（条太短时为 0，与普通横向滚动条组件一致）。
#[derive(Clone, Copy, Debug)]
pub struct SplitHBar {
    pub right: bool,
    pub x: f32,
    pub w: f32,
    pub scroll: f64,
    pub max_scroll: f64,
    pub view_doc: f64,
    pub arrow: f32,
}

pub fn split_hbars(state: &ExcelState, m: &SheetMetrics, viewport: (f64, f64)) -> Vec<SplitHBar> {
    let Some(layout) = split_layout(state, m, viewport) else {
        return Vec::new();
    };
    let Some(split) = state.split else {
        return Vec::new();
    };
    let z = state.zoom;
    let make = |right: bool, x: f32, w: f32, scroll: f64| -> SplitHBar {
        // 右带（tr/br）没有行头，可见体宽就是这一整段（cw - right_x）；左带与单带要减去行头宽。
        let body_px = if right {
            w as f64
        } else {
            w as f64 - layout.header_w as f64
        };
        let view_doc = (body_px.max(1.0) / z).max(1.0);
        let max_scroll = (m.grid_width() - view_doc).max(0.0);
        let arrow = if w > SCROLLBAR_ARROW * 2.0 + 8.0 {
            SCROLLBAR_ARROW
        } else {
            0.0
        };
        SplitHBar {
            right,
            x,
            w,
            scroll,
            max_scroll,
            view_doc,
            arrow,
        }
    };
    let mut out = Vec::new();
    if layout.has_x {
        out.push(make(false, 0.0, layout.split_x, split.h_left));
        out.push(make(true, layout.right_x, (layout.cw - layout.right_x).max(0.0), split.h_right));
    } else {
        out.push(make(false, 0.0, layout.cw, split.h_left));
    }
    out
}

/// 选区引用文本，如 `A1`、`C12`。
pub fn cell_reference(row: u32, col: u32) -> String {
    format!("{}{}", column_label(col), row + 1)
}

/// 快照里某个格子的显示文本（供公式栏使用）。
pub fn selected_text(g: &GridPaint, row: u32, col: u32) -> String {
    snapshot_cell(g, row, col)
        .map(|cell| cell.text.clone())
        .unwrap_or_default()
}

/// 选区覆盖的矩形范围（行列/整表换算成绝对行列，含两端）。
pub fn selection_rect(selection: &Selection, m: &SheetMetrics) -> (u32, u32, u32, u32) {
    let (rows, cols) = (m.rows(), m.cols());
    let (sheet_rows, sheet_cols) = (m.sheet_rows(), m.sheet_cols());
    match selection.kind {
        SelectionKind::Cells => {
            let (r0, r1) = selection.row_range(rows);
            let (c0, c1) = selection.col_range(cols);
            (r0, c0, r1, c1)
        }
        SelectionKind::Rows => {
            let (r0, r1) = selection.row_range(rows);
            (r0, 0, r1, sheet_cols.saturating_sub(1))
        }
        SelectionKind::Cols => {
            let (c0, c1) = selection.col_range(cols);
            (0, c0, sheet_rows.saturating_sub(1), c1)
        }
        SelectionKind::All => (
            0,
            0,
            sheet_rows.saturating_sub(1),
            sheet_cols.saturating_sub(1),
        ),
    }
}

/// 把选区内的单元格导出成 TSV 文本（Ctrl+C）；隐藏行/列像 SheetLens 一样不复制。
pub fn selection_tsv(book: &mut Book, state: &ExcelState) -> Option<String> {
    let m = state.metrics.clone()?;
    let (r0, c0, r1, c1) = selection_rect(&state.selection, &m);
    let visible_rows: Vec<u32> = (r0..=r1)
        .filter(|r| !m.hidden_rows.contains(r))
        .collect();
    let visible_cols: Vec<u32> = (c0..=c1)
        .filter(|c| !m.hidden_cols.contains(c))
        .collect();
    if visible_rows.is_empty() || visible_cols.is_empty() {
        return Some(String::new());
    }
    let row_span = r1 - r0 + 1;
    let col_span = c1 - c0 + 1;
    if visible_rows.len() as u64 * visible_cols.len() as u64 > 200_000 {
        return None;
    }
    let grid = book
        .cells(&m.sheet, r0, c0, row_span, col_span)
        .unwrap_or_default();
    let mut out = String::new();
    for (ri, &r) in visible_rows.iter().enumerate() {
        if ri > 0 {
            out.push('\n');
        }
        for (ci, &c) in visible_cols.iter().enumerate() {
            if ci > 0 {
                out.push('\t');
            }
            if let Some(text) = grid
                .get((r - r0) as usize)
                .and_then(|row| row.get((c - c0) as usize))
            {
                out.push_str(&text.text);
            }
        }
    }
    Some(out)
}
