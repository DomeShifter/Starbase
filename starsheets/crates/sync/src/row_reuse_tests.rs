//! Card 328 slice 2c-A follow-up: the xlsx reader's row reuse (one list for every row's children,
//! each stored row made at the size of its cells: GridCraft fork StarSheets 0142) against the
//! reader that makes a fresh list for every row and gives no size hint (`read_xlsx_fresh_rows`).
//! Every test workbook, the full-size slow sheet among them, must give the same workbook cell for
//! cell (value, formula, style), the same row heights, merged cells and warnings. Synthetic files and the repo's templates only.

use gridcraft_engine::model::Workbook;

use crate::bare_cells_tests::{mixed, same_cells, slow_shape, templates};

pub(crate) fn read(bytes: &[u8], reuse: bool) -> (Workbook, Vec<String>) {
    let known = &gridcraft_engine::calc::is_known_function as &dyn Fn(&str) -> bool;
    let opts = (gridcraft_engine::io::XLSX_FUNCTIONS, known);
    let (wb, report) = if reuse { gridcraft_xlsx::read_xlsx_with(bytes, opts) } else { gridcraft_xlsx::read_xlsx_fresh_rows(bytes, opts) }
        .expect("readable workbook");
    (wb, report.warnings)
}

/// Reads `bytes` with and without row reuse; asserts equal warnings, cells (one by one), row
/// heights, merged cells and whole workbooks; returns (cells compared, rows with a height or
/// format compared, merged ranges compared).
pub(crate) fn old_vs_new(bytes: &[u8]) -> (usize, usize, usize) {
    let (a, wa) = read(bytes, true);
    let (b, wb) = read(bytes, false);
    assert_eq!(wa, wb, "warnings");
    let cells = same_cells(&a, &b);
    let (mut rows, mut merges) = (0, 0);
    for (sa, sb) in a.sheets.iter().zip(&b.sheets) {
        assert_eq!(sa.rows, sb.rows, "row heights and formats of {}", sa.name);
        assert_eq!(sa.merges, sb.merges, "merged cells of {}", sa.name);
        rows += sa.rows.len();
        merges += sa.merges.len();
    }
    (cells, rows, merges)
}

#[test]
fn every_test_workbook_reads_the_same_with_and_without_row_reuse() {
    let mut files: Vec<Vec<u8>> = templates().iter().map(|b| b.to_vec()).collect();
    files.push(mixed());
    files.push(slow_shape(2_000));
    let (mut cells, mut rows, mut merges) = (0, 0, 0);
    for f in &files {
        let (c, r, m) = old_vs_new(f);
        cells += c;
        rows += r;
        merges += m;
    }
    // Something of each kind was compared (positive controls): mixed() has a merge and hidden rows.
    assert!(cells > 2_000 * 36, "compared {cells} cells");
    assert!(rows >= 3, "compared {rows} row entries");
    assert!(merges >= 1, "compared {merges} merged ranges");
}

#[test]
fn the_full_size_slow_sheet_reads_the_same_with_and_without_row_reuse() {
    let (cells, _, _) = old_vs_new(&slow_shape(50_500));
    assert_eq!(cells, 50_500 * 36 + 200);
}
