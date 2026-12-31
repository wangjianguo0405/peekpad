//! 网格几何 / 选区模型的纯逻辑单测，不需要 GPUI 窗口。

use peekpad::theme;
use peekpad::views::excel::{
    Selection, SelectionKind, SheetMetrics, cell_reference, chars_to_px, column_label, index_at,
    range_with_merges, row_header_width, snap_to_merge,
};
use peekpad_core::excel::{MergeRect, SheetLayout};

#[test]
fn column_labels_follow_excel() {
    assert_eq!(column_label(0), "A");
    assert_eq!(column_label(25), "Z");
    assert_eq!(column_label(26), "AA");
    assert_eq!(column_label(27), "AB");
    assert_eq!(column_label(701), "ZZ");
    assert_eq!(column_label(702), "AAA");
    assert_eq!(cell_reference(0, 0), "A1");
    assert_eq!(cell_reference(11, 2), "C12");
}

#[test]
fn column_width_conversion_matches_excel_formula() {
    // (chars * 256 + floor(128 / mdw)) / 256 * mdw，向下取整
    assert_eq!(chars_to_px(8.43, 7.0), 59.0);
    assert_eq!(chars_to_px(8.43, 8.0), 67.0);
    assert_eq!(chars_to_px(2.664, 7.0), 19.0);
}

#[test]
fn row_header_width_tracks_digit_count() {
    assert_eq!(row_header_width(1), 28.0);
    assert_eq!(row_header_width(99), 28.0);
    assert_eq!(row_header_width(100), 28.0);
    assert_eq!(row_header_width(1000), 36.0);
    assert_eq!(row_header_width(10000), 44.0);
    assert_eq!(row_header_width(1_048_576), 60.0);
}

#[test]
fn index_at_hits_the_right_row_or_column() {
    let offsets = [0.0, 10.0, 20.0, 30.0];
    assert_eq!(index_at(&offsets, -5.0), 0);
    assert_eq!(index_at(&offsets, 0.0), 0);
    assert_eq!(index_at(&offsets, 9.9), 0);
    assert_eq!(index_at(&offsets, 10.0), 1);
    assert_eq!(index_at(&offsets, 25.0), 2);
    assert_eq!(index_at(&offsets, 1000.0), 2);

    // 开头隐藏列（0 宽）不挡路
    let hidden_first = [0.0, 0.0, 50.0];
    assert_eq!(index_at(&hidden_first, 0.0), 1);
    assert_eq!(index_at(&hidden_first, 10.0), 1);
}

#[test]
fn selection_reference_and_span() {
    let single = Selection::cell(1, 2);
    assert_eq!(single.reference(10), "C2");
    assert_eq!(single.span_text(10, 5), None);

    let range = Selection {
        kind: SelectionKind::Cells,
        anchor: (0, 0),
        focus: (2, 1),
        bounds: None,
    };
    assert_eq!(range.reference(10), "A1:B3");
    assert_eq!(range.span_text(10, 5).as_deref(), Some("已选 3 行 × 2 列"));

    // 反向拖拽（focus 在 anchor 左上）给出的引用按左上到右下
    let reversed = Selection {
        kind: SelectionKind::Cells,
        anchor: (2, 1),
        focus: (0, 0),
        bounds: None,
    };
    assert_eq!(reversed.reference(10), "A1:B3");

    let rows = Selection {
        kind: SelectionKind::Rows,
        anchor: (1, 3),
        focus: (3, 3),
        bounds: None,
    };
    assert_eq!(rows.reference(10), "2:4");
    assert_eq!(rows.span_text(10, 5).as_deref(), Some("已选 3 行"));

    let cols = Selection {
        kind: SelectionKind::Cols,
        anchor: (4, 1),
        focus: (4, 2),
        bounds: None,
    };
    assert_eq!(cols.reference(10), "B:C");
    assert_eq!(cols.span_text(10, 5).as_deref(), Some("已选 2 列"));

    let all = Selection {
        kind: SelectionKind::All,
        anchor: (0, 0),
        focus: (9, 4),
        bounds: None,
    };
    assert_eq!(all.reference(10), "1:10");
    assert_eq!(all.span_text(10, 5), None);
}

#[test]
fn parse_hex_reads_rgb_and_rgba() {
    let color = theme::parse_hex("#1A2B3C").expect("valid hex");
    assert_eq!((color.r, color.g, color.b, color.a), (0x1A as f32 / 255.0, 0x2B as f32 / 255.0, 0x3C as f32 / 255.0, 1.0));
    let with_alpha = theme::parse_hex("#11223380").expect("valid rgba");
    assert!((with_alpha.a - 128.0 / 255.0).abs() < 1e-3);
    assert!(theme::parse_hex("not a color").is_none());
}

fn metrics_with_merges() -> SheetMetrics {
    let mut layout = SheetLayout::empty();
    layout.rows = 10;
    layout.cols = 10;
    layout.merges.push(MergeRect { row: 1, col: 1, rows: 2, cols: 2 });
    layout.merges.push(MergeRect { row: 4, col: 4, rows: 2, cols: 2 });
    SheetMetrics {
        sheet: "S".into(),
        layout,
        col_offsets: (0..=16).map(|i| i as f64 * 20.0).collect(),
        row_offsets: (0..=16).map(|i| i as f64 * 15.0).collect(),
        hidden_rows: Default::default(),
        hidden_cols: Default::default(),
        mdw: 7.0,
        default_row_h: 15.0,
        default_col_px: 20.0,
        col_width_overrides: Default::default(),
        row_height_overrides: Default::default(),
    }
}

#[test]
fn merged_cells_snap_and_expand_selection() {
    let m = metrics_with_merges();
    // 点击合并格内部落在锚点 B2
    assert_eq!(snap_to_merge(&m, 2, 2), (1, 1));
    assert_eq!(snap_to_merge(&m, 0, 0), (0, 0));

    // 合并格自身的单格选区
    let single = range_with_merges(&m, (1, 1), (1, 1));
    assert!(single.is_single_cell());
    assert_eq!(single.reference(10), "B2");

    // 反向选到合并格内部：锚点留在源格，矩形撑大到覆盖整个合并区
    let back = range_with_merges(&m, (1, 1), (0, 0));
    assert_eq!(back.anchor, (1, 1));
    assert_eq!(back.reference(10), "A1:C3");
    assert_eq!(back.span_text(10, 10).as_deref(), Some("已选 3 行 × 3 列"));

    // 从右上往左下拖进合并格，矩形同样撑大
    let into_merge = range_with_merges(&m, (3, 3), (2, 2));
    assert_eq!(into_merge.anchor, (3, 3));
    assert_eq!(into_merge.reference(10), "B2:D4");
    assert_eq!(into_merge.focus, (1, 1));
}

#[test]
fn goto_target_parses_cells_areas_rows_cols_and_sheets() {
    use peekpad::views::excel::{GoArea, parse_target};
    let cell = parse_target("C16").expect("cell");
    assert_eq!(cell.sheet, None);
    assert_eq!(
        cell.areas,
        vec![GoArea::Cells {
            anchor: (15, 2),
            focus: (15, 2)
        }]
    );
    let range = parse_target("$B$2:C4").expect("range");
    assert_eq!(
        range.areas,
        vec![GoArea::Cells {
            anchor: (1, 1),
            focus: (3, 2)
        }]
    );
    let sheet = parse_target("'My Sheet'!D5").expect("sheet cell");
    assert_eq!(sheet.sheet.as_deref(), Some("My Sheet"));
    assert_eq!(
        sheet.areas,
        vec![GoArea::Cells {
            anchor: (4, 3),
            focus: (4, 3)
        }]
    );
    assert_eq!(
        parse_target("3").unwrap().areas,
        vec![GoArea::Rows { from: 2, to: 2 }]
    );
    assert_eq!(
        parse_target("3:5").unwrap().areas,
        vec![GoArea::Rows { from: 2, to: 4 }]
    );
    assert_eq!(
        parse_target("5:3").unwrap().areas,
        vec![GoArea::Rows { from: 2, to: 4 }]
    );
    assert_eq!(
        parse_target("D").unwrap().areas,
        vec![GoArea::Cols { from: 3, to: 3 }]
    );
    assert_eq!(
        parse_target("B:D").unwrap().areas,
        vec![GoArea::Cols { from: 1, to: 3 }]
    );
    let areas = parse_target("A1,B2:C3").unwrap();
    assert_eq!(areas.areas.len(), 2);
    assert_eq!(areas.sheet, None);
    // 没有表名前缀的 `!A1` 与 SheetLens 一样按无表名处理
    assert_eq!(parse_target("!A1").unwrap().sheet, None);
    // 非法引用、空串、越界行列、两个不同的表名
    assert!(parse_target("nope").is_none());
    assert!(parse_target("  ").is_none());
    assert!(parse_target("0").is_none());
    assert!(parse_target("1048577").is_none());
    assert!(parse_target("S1!A1,S2!B2").is_none());
}
