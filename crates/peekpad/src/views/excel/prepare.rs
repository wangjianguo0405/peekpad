use std::collections::{HashMap, HashSet};

use peekpad_core::excel::{Book, DataBarCell, IconCell, MergeRect, RichRun};

use crate::views::paging;

use super::geometry::{index_at, view_size};
use super::model::{
    CellFormat, ExcelState, GridPaint, OVERFLOW_COLUMNS, OVERSCAN_COLS, OVERSCAN_ROWS, ViewMode,
};

/// 抓取当前可见区域（含冻结带与少量预取）的单元格与装饰数据。
pub fn prepare(book: &mut Book, state: &ExcelState, viewport: (f64, f64)) -> Option<GridPaint> {
    let metrics = state.metrics.clone()?;
    let z = state.zoom;
    let (view_w, view_h, _) = view_size(state, &metrics, viewport);
    let frz_r = state.frozen_rows(&metrics);
    let frz_c = state.frozen_cols(&metrics);

    let mut first_scroll_row = index_at(&metrics.row_offsets, state.scroll_y.max(0.0)) as u32;
    let mut last_scroll_row = index_at(&metrics.row_offsets, state.scroll_y + view_h - 0.001) as u32;
    let mut first_scroll_col = index_at(&metrics.col_offsets, state.scroll_x.max(0.0)) as u32;
    let mut last_scroll_col = index_at(&metrics.col_offsets, state.scroll_x + view_w - 0.001) as u32;
    let mut min_scroll_x = state.scroll_x;
    // 拆分窗格：四个窗格各有自己的滚动带，快照要覆盖所有窗格可见的行列范围；
    // 只按主滚动位置抓取会让滚动过的窗格显示空白。
    if state.split.is_some() {
        for (sx, sy, bw, bh) in super::geometry::split_pane_views(state, &metrics, viewport) {
            let r_first = index_at(&metrics.row_offsets, sy.max(0.0)) as u32;
            let r_last = index_at(&metrics.row_offsets, sy + bh - 0.001) as u32;
            let c_first = index_at(&metrics.col_offsets, sx.max(0.0)) as u32;
            let c_last = index_at(&metrics.col_offsets, sx + bw - 0.001) as u32;
            first_scroll_row = first_scroll_row.min(r_first);
            last_scroll_row = last_scroll_row.max(r_last);
            first_scroll_col = first_scroll_col.min(c_first);
            last_scroll_col = last_scroll_col.max(c_last);
            min_scroll_x = min_scroll_x.min(sx);
        }
    }

    let rows = metrics.rows();
    let cols = metrics.cols();
    let r0 = if frz_r > 0 {
        0
    } else {
        first_scroll_row.min(rows - 1)
    };
    let r1 = (last_scroll_row
        .max(frz_r.saturating_sub(1))
        .saturating_add(OVERSCAN_ROWS))
    .min(rows - 1);
    let c0 = if frz_c > 0 {
        0
    } else {
        first_scroll_col.min(cols - 1)
    };
    let c1 = (last_scroll_col
        .max(frz_c.saturating_sub(1))
        .saturating_add(OVERSCAN_COLS))
    .min(cols - 1);

    let layout = &metrics.layout;
    let merges: Vec<MergeRect> = layout
        .merges
        .iter()
        // 锚点行被隐藏时整个合并区不参与绘制与覆盖（对应 SheetLens addMerges 的 displayOfRow<0）
        .filter(|m| !metrics.hidden_rows.contains(&m.row))
        .filter(|m| m.row <= r1 && m.col <= c1 && m.row + m.rows > r0 && m.col + m.cols > c0)
        .cloned()
        .collect();
    // 合并区域被滚动切到时，锚点可能在可视窗口外；把抓取范围扩到锚点，文字/富文本才读得到
    let mut fetch_r0 = r0;
    let mut fetch_c0 = c0;
    for mr in &merges {
        fetch_r0 = fetch_r0.min(mr.row);
        fetch_c0 = fetch_c0.min(mr.col);
    }
    // 横向滚动时多抓一段左侧列：滚出视口的左对齐长文本仍要把尾段画进窗口
    if frz_c == 0 && min_scroll_x > 0.0 {
        fetch_c0 = fetch_c0.min(c0.saturating_sub(OVERFLOW_COLUMNS));
    }
    let cells = book
        .cells(
            &metrics.sheet,
            fetch_r0,
            fetch_c0,
            r1 - fetch_r0 + 1,
            c1 - fetch_c0 + 1,
        )
        .unwrap_or_default();
    let (r0, c0) = (fetch_r0, fetch_c0);
    let in_view = |row: u32, col: u32| row >= r0 && row <= r1 && col >= c0 && col <= c1;
    let notes: HashSet<(u32, u32)> = layout
        .notes
        .iter()
        .filter(|n| in_view(n.row, n.col))
        .map(|n| (n.row, n.col))
        .collect();
    let data_bars: HashMap<(u32, u32), DataBarCell> = layout
        .data_bars
        .iter()
        .filter(|bar| in_view(bar.row, bar.col))
        .map(|bar| ((bar.row, bar.col), bar.clone()))
        .collect();
    let icons: HashMap<(u32, u32), IconCell> = layout
        .icons
        .iter()
        .filter(|icon| in_view(icon.row, icon.col))
        .map(|icon| ((icon.row, icon.col), icon.clone()))
        .collect();
    let rich: HashMap<(u32, u32), Vec<RichRun>> = layout
        .rich_cells
        .iter()
        .filter(|rc| in_view(rc.row, rc.col))
        .map(|rc| ((rc.row, rc.col), rc.runs.clone()))
        .collect();

    let formats: HashMap<(u32, u32), CellFormat> = state
        .formats
        .get(&metrics.sheet)
        .map(|map| {
            map.iter()
                .filter(|((r, c), _)| in_view(*r, *c))
                .map(|(k, v)| (*k, v.clone()))
                .collect()
        })
        .unwrap_or_default();
    let marks: HashMap<(u32, u32), String> = state
        .marks
        .get(&metrics.sheet)
        .map(|map| {
            map.iter()
                .filter(|((r, c), _)| in_view(*r, *c))
                .map(|(k, v)| (*k, v.clone()))
                .collect()
        })
        .unwrap_or_default();

    let text_colors: HashMap<(u32, u32), Vec<super::model::TextColorRun>> = state
        .text_colors
        .get(&metrics.sheet)
        .map(|map| {
            map.iter()
                .filter(|((r, c), _)| in_view(*r, *c))
                .map(|(k, v)| (*k, v.clone()))
                .collect()
        })
        .unwrap_or_default();

    let auto_filter = state.effective_auto_filter(&metrics);
    let filtering = auto_filter
        .as_ref()
        .is_some_and(|f| !f.applied.is_empty() || !f.custom.is_empty());
    Some(GridPaint {
        metrics: metrics.clone(),
        scroll_x: state.scroll_x,
        scroll_y: state.scroll_y,
        selection: state.selection,
        cells,
        cells_origin: (r0, c0),
        merges,
        zoom: z,
        show_grid_lines: state.grid_lines(&metrics),
        show_headings: state.headings(&metrics),
        frozen_rows: frz_r,
        frozen_cols: frz_c,
        notes,
        data_bars,
        icons,
        rich,
        view_mode: state.view_mode,
        pagination: if state.view_mode == ViewMode::PageBreak {
            paging::paginate(&metrics)
        } else {
            None
        },
        focus_cell: false,
        focus_at: state.focus_at,
        copied: state.copied,
        split: state.split,
        formats,
        marks,
        text_colors,
        extra_selections: state.extra_selections.clone(),
        auto_filter,
        filtering,
        outline: state.outline(&metrics.layout),
        shapes: metrics.layout.drawings.clone(),
        shape_media: state.shape_media.clone(),
        shape_offsets: state
            .shape_offsets
            .get(&metrics.sheet)
            .cloned()
            .unwrap_or_default(),
        ants: state
            .copied_since
            .map(|since| (since.elapsed().as_millis() / 60) as u32 as f32 * 2.0)
            .unwrap_or(0.0),
    })
}
