//! 分页计算：对应 SheetLens `src/lib/model/pagination.ts`。
//!
//! 纸张和页边距给出可打印区域，打印缩放把它换算回工作表像素，行列整列/整行地排到下一页放不下为止。
//! Excel 只在文件里存手动分页符，自动分页每次显示时按页面设置重新算，所以读取端也必须算一遍。

use std::collections::HashSet;

use peekpad_core::excel::{MergeRect, PageSetup};

use super::excel::SheetMetrics;

const PT_PER_IN: f64 = 72.0;
const PX_PER_IN: f64 = 96.0;
/// Excel 的版面比“纸面减页边距”略高一点（见 SheetLens 注释）。
const PAGE_SLACK: f64 = 6.0;
const EPSILON: f64 = 0.01;

/// 一条分页线（工作表像素坐标）以及是不是手动放的。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageLine {
    pub at: f64,
    pub manual: bool,
}

/// 一页的矩形（工作表像素坐标）和页码。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageRect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub number: u32,
}

/// 整张表的分页结果：列分页线、行分页线、各页矩形。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pagination {
    pub cols: Vec<PageLine>,
    pub rows: Vec<PageLine>,
    pub pages: Vec<PageRect>,
}

/// 纸张尺寸（点，纵向），对应 ECMA-376 的 `ST_PaperSize`；未知值回退到 Letter。
fn paper_pt(size: u16) -> (f64, f64) {
    match size {
        1 => (612.0, 792.0),
        3 => (792.0, 1224.0),
        4 => (1224.0, 792.0),
        5 => (612.0, 1008.0),
        6 => (396.0, 612.0),
        7 => (522.0, 756.0),
        8 => (842.0, 1191.0),
        9 | 10 => (595.0, 842.0),
        11 => (420.0, 595.0),
        12 => (729.0, 1032.0),
        13 => (516.0, 729.0),
        14 => (612.0, 936.0),
        27 => (842.0, 1191.0),
        _ => (612.0, 792.0),
    }
}

/// 工作簿默认字体的网格缩放：ＭＳ Ｐゴシック 的网格比存储尺寸小 10%。
fn grid_print_factor(font_family: Option<&str>) -> f64 {
    let family: String = font_family
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if family == "ＭＳＰゴシック" { 0.9 } else { 1.0 }
}

/// 一页可打印区域的宽高（工作表像素，给定缩放和网格系数）。
fn printable(setup: &PageSetup, scale: f64, grid: f64) -> (f64, f64) {
    let (w, h) = paper_pt(setup.paper_size);
    let width = (if setup.landscape { h } else { w }) * PX_PER_IN / PT_PER_IN;
    let height = (if setup.landscape { w } else { h }) * PX_PER_IN / PT_PER_IN;
    let m = &setup.margins;
    (
        (width - (m.left + m.right) * PX_PER_IN) / scale / grid,
        (height - (m.top + m.bottom) * PX_PER_IN + PAGE_SLACK) / scale / grid,
    )
}

fn offset_at(offsets: &[f64], index: usize) -> f64 {
    offsets[index.min(offsets.len().saturating_sub(1))]
}

/// 打印标题列/行的总宽度（或高度）。
fn title_size(titles: Option<[u32; 2]>, size: &dyn Fn(u32) -> f64) -> f64 {
    let Some([from, to]) = titles else {
        return 0.0;
    };
    if to < from {
        return 0.0;
    }
    (from..=to).map(size).sum()
}

/// Fit to 约束的轴上，Excel 会忽略手动分页符。
fn kept_breaks(breaks: &[u32], fitted: bool) -> HashSet<u32> {
    if fitted {
        HashSet::new()
    } else {
        breaks.iter().copied().collect()
    }
}

fn add_line(lines: &mut Vec<PageLine>, at: f64, placed: bool) {
    if let Some(existing) = lines.iter_mut().find(|line| line.at == at) {
        existing.manual = existing.manual || placed;
    } else {
        lines.push(PageLine { at, manual: placed });
    }
}

/// 列整列断开，不留余量。
fn cut_columns(
    setup: &PageSetup,
    area: MergeRect,
    offsets: &[f64],
    content: f64,
) -> Vec<PageLine> {
    let mut lines = Vec::new();
    if area.cols == 0 {
        return lines;
    }
    let last = area.col + area.cols - 1;
    let manual = kept_breaks(&setup.col_breaks, setup.fit_to_page && setup.fit_to_width > 0);
    let title = title_size(setup.print_titles.as_ref().and_then(|t| t.cols), &|index| {
        offset_at(offsets, index as usize + 1) - offset_at(offsets, index as usize)
    });
    let mut used = 0.0;
    for col in area.col..=last {
        let width =
            offset_at(offsets, col as usize + 1) - offset_at(offsets, col as usize);
        if used > 0.0 && used + width > content + EPSILON {
            add_line(&mut lines, offset_at(offsets, col as usize), false);
            used = title;
        }
        used += width;
        if manual.contains(&col) && col < last {
            add_line(&mut lines, offset_at(offsets, col as usize + 1), true);
            used = title;
        }
    }
    lines
}

/// 行断开时留四分之一行高的余量。
fn cut_rows(setup: &PageSetup, area: MergeRect, metrics: &SheetMetrics, content: f64) -> Vec<PageLine> {
    let mut lines = Vec::new();
    if area.rows == 0 {
        return lines;
    }
    let last = area.row + area.rows - 1;
    let offsets = &metrics.row_offsets;
    let displays = offsets.len().saturating_sub(1);
    let manual = kept_breaks(&setup.row_breaks, setup.fit_to_page && setup.fit_to_height > 0);
    let title = title_size(setup.print_titles.as_ref().and_then(|t| t.rows), &|row| {
        if metrics.hidden_rows.contains(&row) || row as usize >= displays {
            return 0.0;
        }
        offset_at(offsets, row as usize + 1) - offset_at(offsets, row as usize)
    });
    let mut used = 0.0;
    for row in area.row..=last {
        if metrics.hidden_rows.contains(&row) || row as usize >= displays {
            continue;
        }
        let height =
            offset_at(offsets, row as usize + 1) - offset_at(offsets, row as usize);
        if used > 0.0 && used + height > content + height / 4.0 + EPSILON {
            add_line(&mut lines, offset_at(offsets, row as usize), false);
            used = title;
        }
        used += height;
        if manual.contains(&row) && row < last {
            add_line(&mut lines, offset_at(offsets, row as usize + 1), true);
            used = title;
        }
    }
    lines
}

fn page_count(scale: f64, metrics: &SheetMetrics, area: MergeRect, grid: f64) -> (usize, usize) {
    let setup = &metrics.layout.page_setup;
    let (width, height) = printable(setup, scale, grid);
    (
        cut_columns(setup, area, &metrics.col_offsets, width).len() + 1,
        cut_rows(setup, area, metrics, height).len() + 1,
    )
}

fn content_width(area: MergeRect, offsets: &[f64]) -> f64 {
    offset_at(offsets, area.col as usize + area.cols as usize) - offset_at(offsets, area.col as usize)
}

/// 固定百分比缩放时，内容比纸宽会再缩到放得下的最大整数百分比。
fn width_fit(scale: f64, metrics: &SheetMetrics, area: MergeRect, grid: f64) -> f64 {
    let setup = &metrics.layout.page_setup;
    let width = content_width(area, &metrics.col_offsets);
    if width <= 0.0 {
        return scale;
    }
    let page_width = printable(setup, 1.0, grid).0;
    if width * scale <= page_width + EPSILON {
        return scale;
    }
    let fit = ((page_width / width) * 100.0).floor() / 100.0;
    scale * fit.max(0.1)
}

fn resolve_scale(metrics: &SheetMetrics, area: MergeRect, grid: f64) -> f64 {
    let setup = &metrics.layout.page_setup;
    let fixed = ((setup.scale.max(10) as f64) / 100.0).min(4.0).max(0.1);
    if !setup.fit_to_page {
        return (width_fit(fixed, metrics, area, grid) * 100.0).floor() / 100.0;
    }
    if setup.fit_to_width == 0 && setup.fit_to_height == 0 {
        return 1.0;
    }
    for percent in (10..=400).rev() {
        let scale = percent as f64 / 100.0;
        let (wide, tall) = page_count(scale, metrics, area, grid);
        let fits_wide = setup.fit_to_width == 0 || wide <= setup.fit_to_width as usize;
        let fits_tall = setup.fit_to_height == 0 || tall <= setup.fit_to_height as usize;
        if fits_wide && fits_tall {
            return scale;
        }
    }
    0.1
}

/// 按当前工作表的打印区域与页面设置算分页；没有打印区域时返回 `None`。
pub fn paginate(metrics: &SheetMetrics) -> Option<Pagination> {
    let layout = &metrics.layout;
    let area = layout.print_area?;
    if area.rows == 0 || area.cols == 0 {
        return Some(Pagination::default());
    }
    let setup = &layout.page_setup;
    let grid = grid_print_factor(layout.font_family.as_deref());
    let scale = resolve_scale(metrics, area, grid);
    let (sheet_w, sheet_h) = printable(setup, scale, grid);
    let col_lines = cut_columns(setup, area, &metrics.col_offsets, sheet_w);
    let row_lines = cut_rows(setup, area, metrics, sheet_h);

    let mut xs: Vec<f64> = vec![offset_at(&metrics.col_offsets, area.col as usize)];
    xs.extend(col_lines.iter().map(|line| line.at));
    xs.push(offset_at(
        &metrics.col_offsets,
        area.col as usize + area.cols as usize,
    ));

    let displays = metrics.row_offsets.len().saturating_sub(1);
    let mut first_display: Option<u32> = None;
    let mut last_display: Option<u32> = None;
    for row in area.row..area.row + area.rows {
        if metrics.hidden_rows.contains(&row) || row as usize >= displays {
            continue;
        }
        if first_display.is_none() {
            first_display = Some(row);
        }
        last_display = Some(row);
    }
    let y0 = first_display
        .map(|row| offset_at(&metrics.row_offsets, row as usize))
        .unwrap_or(0.0);
    let y1 = last_display
        .map(|row| offset_at(&metrics.row_offsets, row as usize + 1))
        .unwrap_or(0.0);
    let mut ys: Vec<f64> = vec![y0];
    ys.extend(row_lines.iter().map(|line| line.at));
    ys.push(y1);

    let mut pages = Vec::new();
    for i in 0..xs.len().saturating_sub(1) {
        for j in 0..ys.len().saturating_sub(1) {
            if xs[i + 1] <= xs[i] || ys[j + 1] <= ys[j] {
                continue;
            }
            let cols_pages = xs.len() - 1;
            let rows_pages = ys.len() - 1;
            let number = if setup.page_order_over_then_down {
                (j * cols_pages + i + 1) as u32
            } else {
                (i * rows_pages + j + 1) as u32
            };
            pages.push(PageRect {
                x0: xs[i],
                y0: ys[j],
                x1: xs[i + 1],
                y1: ys[j + 1],
                number,
            });
        }
    }
    Some(Pagination {
        cols: col_lines,
        rows: row_lines,
        pages,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use peekpad_core::excel::SheetLayout;
    use std::collections::{HashMap, HashSet};

    fn metrics_with(
        cols: u32,
        rows: u32,
        col_w: f64,
        row_h: f64,
        setup: PageSetup,
        area: MergeRect,
    ) -> SheetMetrics {
        let mut layout = SheetLayout::empty();
        layout.rows = rows;
        layout.cols = cols;
        layout.default_col_width_chars = 0.0;
        layout.default_row_height_px = row_h;
        layout.print_area = Some(area);
        layout.page_setup = setup;
        layout.col_widths_chars = HashMap::new();
        layout.row_heights_px = HashMap::new();
        layout.hidden_rows = Vec::new();
        layout.hidden_cols = Vec::new();
        let col_offsets = (0..=cols as usize).map(|i| i as f64 * col_w).collect();
        let row_offsets = (0..=rows as usize).map(|i| i as f64 * row_h).collect();
        SheetMetrics {
            sheet: "Sheet1".to_owned(),
            layout,
            col_offsets,
            row_offsets,
            hidden_rows: HashSet::new(),
            hidden_cols: HashSet::new(),
            mdw: 7.0,
            default_row_h: row_h,
            default_col_px: col_w,
            col_width_overrides: HashMap::new(),
            row_height_overrides: HashMap::new(),
        }
    }

    fn a4_portrait() -> PageSetup {
        let mut setup = PageSetup::default();
        setup.paper_size = 9;
        setup
    }

    fn a4_portrait_at_100() -> PageSetup {
        // fitToPage 且宽高都自动 → 缩放保持 100%，正好用来验证按纸边断开。
        let mut setup = a4_portrait();
        setup.fit_to_page = true;
        setup.fit_to_width = 0;
        setup.fit_to_height = 0;
        setup
    }

    #[test]
    fn a4_portrait_breaks_columns_and_rows_at_paper_edges() {
        // A4 纵向：纸宽 793.3px，左右各 0.75in(96px) 边距 → 可打印宽 649.3px。
        // 每列 100px：6 列 600 放得下，第 7 列换页。
        // 纸高 1122.7px，上下各 1in(96px) 减 6px 余量 → 可打印高 936.7px；
        // 每行 50px 且允许 1/4 行余量：18 行 900 放得下，第 19 行（950 > 936.7+12.5）换页。
        let area = MergeRect {
            row: 0,
            col: 0,
            rows: 40,
            cols: 10,
        };
        let m = metrics_with(10, 40, 100.0, 50.0, a4_portrait_at_100(), area);
        let p = paginate(&m).expect("pagination");
        let col_breaks: Vec<f64> = p.cols.iter().map(|line| line.at).collect();
        assert_eq!(col_breaks, vec![600.0]);
        let row_breaks: Vec<f64> = p.rows.iter().map(|line| line.at).collect();
        assert_eq!(row_breaks, vec![900.0, 1800.0]);
        assert!(p.cols.iter().all(|line| !line.manual));
        // 2 列页 × 3 行页 = 6 页
        assert_eq!(p.pages.len(), 6);
        // 先向下编号
        assert_eq!(
            p.pages[0],
            PageRect {
                x0: 0.0,
                y0: 0.0,
                x1: 600.0,
                y1: 900.0,
                number: 1
            }
        );
        assert_eq!(
            p.pages[1],
            PageRect {
                x0: 0.0,
                y0: 900.0,
                x1: 600.0,
                y1: 1800.0,
                number: 2
            }
        );
        assert_eq!(
            p.pages[2],
            PageRect {
                x0: 0.0,
                y0: 1800.0,
                x1: 600.0,
                y1: 2000.0,
                number: 3
            }
        );
        assert_eq!(
            p.pages[3],
            PageRect {
                x0: 600.0,
                y0: 0.0,
                x1: 1000.0,
                y1: 900.0,
                number: 4
            }
        );
    }

    #[test]
    fn manual_breaks_and_over_then_down_ordering_are_honoured() {
        let mut setup = a4_portrait();
        setup.row_breaks = vec![9]; // 第 10 行之后
        let area = MergeRect {
            row: 0,
            col: 0,
            rows: 20,
            cols: 4,
        };
        let m = metrics_with(4, 20, 100.0, 50.0, setup, area);
        let p = paginate(&m).unwrap();
        assert_eq!(
            p.rows,
            vec![PageLine {
                at: 500.0,
                manual: true
            }]
        );

        let mut setup = a4_portrait_at_100();
        setup.page_order_over_then_down = true;
        let area = MergeRect {
            row: 0,
            col: 0,
            rows: 40,
            cols: 10,
        };
        let m = metrics_with(10, 40, 100.0, 50.0, setup, area);
        let p = paginate(&m).unwrap();
        // 横向编号：先跨列再向下，所以 (600,0) 是第 2 页、(0,900) 是第 3 页
        let number_at = |x0: f64, y0: f64| {
            p.pages
                .iter()
                .find(|page| page.x0 == x0 && page.y0 == y0)
                .map(|page| page.number)
        };
        assert_eq!(number_at(0.0, 0.0), Some(1));
        assert_eq!(number_at(600.0, 0.0), Some(2));
        assert_eq!(number_at(0.0, 900.0), Some(3));
        assert_eq!(number_at(600.0, 900.0), Some(4));
    }

    #[test]
    fn fit_to_page_scales_down_and_fixed_scale_wider_than_paper_shrinks() {
        // 10 列 × 100px = 1000px 宽，A4 纵向可打印宽 601px；fit 1×1 时缩放应让整块放进一页。
        let mut setup = a4_portrait();
        setup.fit_to_page = true;
        setup.fit_to_width = 1;
        setup.fit_to_height = 1;
        let area = MergeRect {
            row: 0,
            col: 0,
            rows: 4,
            cols: 10,
        };
        let m = metrics_with(10, 4, 100.0, 50.0, setup, area);
        let p = paginate(&m).unwrap();
        assert!(p.cols.is_empty() && p.rows.is_empty());
        assert_eq!(p.pages.len(), 1);
        assert_eq!((p.pages[0].x0, p.pages[0].x1), (0.0, 1000.0));

        // 固定 100% 但内容比纸宽：缩到放得下的整数百分比（floor(0.6013*100)=60%）。
        let area = MergeRect {
            row: 0,
            col: 0,
            rows: 4,
            cols: 10,
        };
        let m = metrics_with(10, 4, 100.0, 50.0, a4_portrait(), area);
        let p = paginate(&m).unwrap();
        assert!(p.cols.is_empty());
        assert_eq!(p.pages.len(), 1);
    }

    #[test]
    fn no_print_area_yields_no_pagination() {
        let mut m = metrics_with(
            4,
            4,
            100.0,
            50.0,
            a4_portrait(),
            MergeRect {
                row: 0,
                col: 0,
                rows: 4,
                cols: 4,
            },
        );
        m.layout.print_area = None;
        assert!(paginate(&m).is_none());
    }

    #[test]
    fn ms_pgothic_workbooks_get_the_ten_percent_grid_factor() {
        assert_eq!(grid_print_factor(Some("ＭＳ Ｐゴシック")), 0.9);
        assert_eq!(grid_print_factor(Some("游ゴシック")), 1.0);
        assert_eq!(grid_print_factor(None), 1.0);
    }
}
