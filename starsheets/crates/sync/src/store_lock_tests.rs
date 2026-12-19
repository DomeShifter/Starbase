//! Card 328 slice 2a: locking tests for the cell store before slice 2b keeps formatting-only
//! cells as style runs per row. Everything here passes on today's per-cell store and must still
//! pass after 2b, unchanged (the meter's byte figure aside, which 2b is meant to lower):
//! - the meter counts a known change exactly and undo brings it back;
//! - a GridCraft JSON workbook keeps the per-cell form a file carries today, and reads back the same;
//! - inserting and deleting cells across part of a row (shift right / left) moves exactly the
//!   cells to the right of the range, in those rows only, and undo restores every cell;
//! - typing, clearing and pasting into formatted empty cells changes only the cells written to.
//!
//! Each check compares every cell of the sheet with a model worked out here, cell by cell.

use std::collections::BTreeMap;

use gridcraft_engine::Session;
use gridcraft_engine::core::{CellRef, Value};
use gridcraft_engine::model::{Cell, StyleId, Workbook};
use serde_json::json;

use crate::slowsheet::{Meter, meter};

/// One cell as the model sees it: value, formula text, style.
type Snap = (Value, Option<String>, StyleId);
type Model = BTreeMap<(u32, u32), Snap>;

fn snap(c: &Cell) -> Snap {
    (c.value.clone(), c.formula.as_ref().map(|f| f.text.to_string()), c.style)
}

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    s
}

fn x(s: &mut Session, cmd: &str, p: serde_json::Value) {
    s.execute(cmd, p.clone()).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"));
}

fn wb(s: &Session) -> &Workbook {
    &s.active().unwrap().wb
}

/// Every stored cell of the active sheet.
fn model(s: &Session) -> Model {
    let sh = wb(s).active().unwrap();
    sh.cells.iter().map(|(p, c)| ((p.row, p.col), snap(c))).collect()
}

fn at(s: &Session, a1: &str) -> Option<Snap> {
    let p = CellRef::parse(a1).unwrap();
    model(s).remove(&(p.row, p.col))
}

fn style_of(s: &Session, a1: &str) -> StyleId {
    at(s, a1).unwrap_or_else(|| panic!("{a1} is stored")).2
}

/// Asserts the sheet holds exactly `want`, naming the first cells that differ.
fn same(s: &Session, want: &Model, what: &str) {
    let got = model(s);
    let mut diff: Vec<String> = Vec::new();
    for (k, v) in want {
        if got.get(k) != Some(v) {
            diff.push(format!("{} want {v:?} got {:?}", CellRef::new(k.0, k.1).a1(), got.get(k)));
        }
    }
    for (k, v) in &got {
        if !want.contains_key(k) {
            diff.push(format!("{} not wanted, got {v:?}", CellRef::new(k.0, k.1).a1()));
        }
    }
    assert!(diff.is_empty(), "{what}: {} cells differ, first: {:?}", diff.len(), &diff[..diff.len().min(6)]);
    assert_eq!(wb(s).active().unwrap().cells.len(), want.len(), "{what}: stored entries");
}

/// A1:J10 yellow (formatting only), row 1 also bold, a few values and one formula.
fn formatted() -> Session {
    let mut s = session();
    x(&mut s, "home.fillColor", json!({"range": "A1:J10", "color": "#FFFF00"}));
    x(&mut s, "home.bold", json!({"range": "A1:J1", "on": true}));
    x(&mut s, "cell.set", json!({"cell": "C2", "input": "a"}));
    x(&mut s, "cell.set", json!({"cell": "F2", "input": "b"}));
    x(&mut s, "cell.set", json!({"cell": "H5", "input": "c"}));
    x(&mut s, "cell.set", json!({"cell": "E3", "input": "=C2"}));
    s
}

#[test]
fn the_meter_counts_a_known_change_exactly() {
    let mut s = session();
    let m0 = meter(wb(&s));
    x(&mut s, "home.fillColor", json!({"range": "A1:J100", "color": "#FFFF00"}));
    let m1 = meter(wb(&s));
    assert_eq!(m1.entries - m0.entries, 1000, "1000 cells formatted");
    assert_eq!(m1.formatting_only - m0.formatting_only, 1000);
    let per = (m1.bytes - m0.bytes) / 1000;
    assert!(per >= std::mem::size_of::<Cell>(), "today each formatting-only cell is a whole Cell: {per} bytes each");
    x(&mut s, "cell.set", json!({"cell": "C3", "input": "5"}));
    let m2 = meter(wb(&s));
    assert_eq!((m2.entries, m2.formatting_only), (m1.entries, m1.formatting_only - 1), "a value typed into a formatted cell");
    x(&mut s, "home.fillColor", json!({"range": "A1:J200", "color": "#FFFF00"}));
    let m3 = meter(wb(&s));
    assert_eq!(m3.entries - m2.entries, 1000);
    assert!(m3.bytes > m2.bytes, "more cells, more bytes");
    x(&mut s, "edit.undo", json!({"steps": 3}));
    assert_eq!(meter(wb(&s)), m0, "undo brings the store back");
    assert_eq!(meter(&Workbook::new()), Meter::default(), "an empty workbook holds nothing");
}

/// Every object in a JSON workbook that is a cell store (`bands` + `len`), in file order.
fn stores(v: &serde_json::Value, out: &mut Vec<serde_json::Value>) {
    match v {
        serde_json::Value::Object(o) if o.contains_key("bands") && o.contains_key("len") => out.push(v.clone()),
        serde_json::Value::Object(o) => o.values().for_each(|x| stores(x, out)),
        serde_json::Value::Array(a) => a.iter().for_each(|x| stores(x, out)),
        _ => {}
    }
}

#[test]
fn a_json_workbook_keeps_one_entry_per_formatted_cell_and_reads_back_the_same() {
    let mut s = formatted();
    x(&mut s, "home.insertSheet", json!({}));
    x(&mut s, "home.fillColor", json!({"range": "B70:D130", "color": "#00FF00"}));
    let w = wb(&s).clone();
    let bytes = gridcraft_engine::io::save_bytes(&w, "t.json").unwrap();

    // The per-cell form today's files carry: bands -> rows -> columns -> one cell object each.
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let mut found = Vec::new();
    stores(&v, &mut found);
    let lens: Vec<usize> = w.sheets.iter().map(|sh| sh.cells.len()).collect();
    assert_eq!(found.len(), lens.len(), "one cell store per sheet");
    for (st, want) in found.iter().zip(&lens) {
        assert_eq!(st["len"].as_u64(), Some(*want as u64));
        let mut n = 0;
        for band in st["bands"].as_object().unwrap().values() {
            for cols in band["rows"].as_object().unwrap().values() {
                for cell in cols.as_object().unwrap().values() {
                    assert!(cell.get("style").is_some(), "each cell carries its style: {cell}");
                    n += 1;
                }
            }
        }
        assert_eq!(n, *want, "one entry per stored cell in the file");
    }
    assert!(lens.iter().any(|&n| n >= 183), "both sheets' formatted areas are stored: {lens:?}");

    let (back, _) = gridcraft_engine::io::open_bytes("t.json", &bytes).unwrap();
    assert_eq!(back.sheets.len(), w.sheets.len());
    let mut compared = 0;
    for (a, b) in w.sheets.iter().zip(&back.sheets) {
        assert_eq!(a.cells.len(), b.cells.len(), "cells of {}", a.name);
        for ((pa, ca), (pb, cb)) in a.cells.iter().zip(b.cells.iter()) {
            assert_eq!(pa, pb);
            assert_eq!(snap(ca).0, snap(cb).0, "value of {}", pa.a1());
            assert_eq!(snap(ca).1, snap(cb).1, "formula of {}", pa.a1());
            assert_eq!(w.styles.get(ca.style), back.styles.get(cb.style), "style of {}", pa.a1());
            compared += 1;
        }
    }
    assert_eq!(compared, lens.iter().sum::<usize>());
    assert_eq!(meter(&back), meter(&w));
    // And the bytes it saves again are the same.
    assert_eq!(gridcraft_engine::io::save_bytes(&back, "t.json").unwrap(), bytes, "saved again, same bytes");
}

/// `m` with every cell in rows `r0..=r1` at or right of column `from` moved `by` columns right.
fn shifted_right(m: &Model, r0: u32, r1: u32, from: u32, by: u32) -> Model {
    m.iter().map(|(&(r, c), v)| (if (r0..=r1).contains(&r) && c >= from { (r, c + by) } else { (r, c) }, v.clone())).collect()
}

#[test]
fn inserting_and_deleting_cells_across_part_of_a_row_moves_only_those_rows() {
    let mut s = formatted();
    let m0 = model(&s);
    assert!(m0.len() >= 100, "the formatted area is stored");

    // Insert C2:D4, shift right: rows 2-4, columns C.. move two to the right. The formula
    // E3 (=C2) moves to G3 and follows its cell (C2 -> E2).
    x(&mut s, "home.insertCells", json!({"range": "C2:D4", "shift": "right"}));
    let mut want = shifted_right(&m0, 1, 3, 2, 2);
    let g3 = want.get_mut(&(2, 6)).unwrap();
    assert_eq!(g3.1.as_deref(), Some("C2"), "the formula is stored without its '='");
    g3.1 = Some("E2".into());
    same(&s, &want, "after insert C2:D4 right");
    assert_eq!(at(&s, "E2").unwrap().0, Value::Text("a".into()));
    assert_eq!(at(&s, "C2"), None, "the inserted cells hold nothing");
    assert_eq!(style_of(&s, "L3"), style_of(&s, "B3"), "the run's end moved past column J");

    x(&mut s, "home.deleteCells", json!({"range": "C2:D4", "shift": "left"}));
    same(&s, &m0, "after deleting the inserted cells again");

    // Delete B6:D7, shift left: columns E.. of rows 6-7 move three to the left, B-D are gone.
    x(&mut s, "home.deleteCells", json!({"range": "B6:D7", "shift": "left"}));
    let mut want = Model::new();
    for (&(r, c), v) in &m0 {
        match (r, c) {
            (5..=6, 1..=3) => {}
            (5..=6, c) if c >= 4 => {
                want.insert((r, c - 3), v.clone());
            }
            _ => {
                want.insert((r, c), v.clone());
            }
        }
    }
    same(&s, &want, "after delete B6:D7 left");
    assert_eq!(at(&s, "H6"), None, "columns H-J of the shortened rows are empty");
    assert!(at(&s, "H8").is_some(), "the row below keeps its formatting");

    // Insert across the run's end: H8:L9 right moves H-J of rows 8-9 to M-O.
    x(&mut s, "home.insertCells", json!({"range": "H8:L9", "shift": "right"}));
    let want2 = shifted_right(&want, 7, 8, 7, 5);
    same(&s, &want2, "after insert H8:L9 right");

    x(&mut s, "edit.undo", json!({"steps": 4}));
    same(&s, &m0, "undo restores every cell");
}

#[test]
fn typing_clearing_and_pasting_into_formatted_empty_cells_changes_only_those_cells() {
    let mut s = session();
    x(&mut s, "home.fillColor", json!({"range": "A1:J10", "color": "#FFFF00"}));
    x(&mut s, "cell.set", json!({"cell": "L1", "input": "7"}));
    let yellow = style_of(&s, "C3");
    let plain = style_of(&s, "L1");
    assert_ne!(yellow, plain);
    let mut want = model(&s);
    let put = |m: &mut Model, a1: &str, v: Option<Snap>| {
        let p = CellRef::parse(a1).unwrap();
        match v {
            Some(v) => m.insert((p.row, p.col), v),
            None => m.remove(&(p.row, p.col)),
        };
    };

    x(&mut s, "cell.set", json!({"cell": "C3", "input": "42"}));
    put(&mut want, "C3", Some((Value::Number(42.0), None, yellow)));
    same(&s, &want, "typed into a formatted empty cell");

    x(&mut s, "edit.clearContents", json!({"range": "C3"}));
    put(&mut want, "C3", Some((Value::Empty, None, yellow)));
    same(&s, &want, "cleared: formatting only again");

    x(&mut s, "edit.copy", json!({"range": "L1"}));
    x(&mut s, "edit.paste", json!({"at": "D4"}));
    put(&mut want, "D4", Some((Value::Number(7.0), None, plain)));
    same(&s, &want, "pasted (all): the source's value and format");

    x(&mut s, "edit.copy", json!({"range": "L1"}));
    x(&mut s, "edit.pasteSpecial", json!({"what": "values", "at": "E5"}));
    put(&mut want, "E5", Some((Value::Number(7.0), None, yellow)));
    same(&s, &want, "pasted values: the cell keeps its format");

    x(&mut s, "edit.copy", json!({"range": "L2"}));
    x(&mut s, "edit.pasteSpecial", json!({"what": "formats", "at": "F6"}));
    put(&mut want, "F6", None);
    same(&s, &want, "pasted an unformatted empty cell's format: nothing left to store");

    // A formatted block pasted across the formatted area's right edge (I9:K10; K is outside).
    x(&mut s, "edit.copy", json!({"range": "A1:C2"}));
    x(&mut s, "edit.paste", json!({"at": "I9"}));
    for a1 in ["I9", "J9", "K9", "I10", "J10", "K10"] {
        put(&mut want, a1, Some((Value::Empty, None, yellow)));
    }
    same(&s, &want, "pasted formatting-only cells across the edge");

    x(&mut s, "edit.undo", json!({"steps": 6}));
    let mut first = want.clone();
    for (a1, v) in [
        ("C3", Some((Value::Empty, None, yellow))),
        ("D4", Some((Value::Empty, None, yellow))),
        ("E5", Some((Value::Empty, None, yellow))),
        ("F6", Some((Value::Empty, None, yellow))),
        ("K9", None),
        ("K10", None),
    ] {
        put(&mut first, a1, v);
    }
    same(&s, &first, "undo restores every cell");
}
