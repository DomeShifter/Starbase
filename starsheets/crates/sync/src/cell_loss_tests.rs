//! Cards 413 and 414 with two people in the file: a merge or a split gives everybody the same
//! sheet, one Undo brings it all back for everybody, and one made before somebody else's typing
//! arrived is refused by the server instead of taking that typing away.

use std::sync::Arc;

use gridcraft_engine::Session;
use gridcraft_engine::core::CellRef;
use gridcraft_engine::model::Workbook;
use serde_json::{Value as Json, json};

use super::*;

/// A tab's session: the sync log on, and what the cells hold (text as it is, tabs too).
fn tab(cells: &[(&str, &str)]) -> Session {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    for (cell, text) in cells {
        s.execute("range.setValues", json!({"range": cell, "values": [[text]], "parse": false})).unwrap();
    }
    s.execute("review.newNote", json!({"cell": "A2", "text": "a note", "author": "Ed"})).unwrap();
    s.sync_log = Some(Vec::new());
    s
}

/// The server's (or another tab's) copy of it.
fn copy_of(a: &Session) -> Session {
    let mut b = Session::new();
    b.execute("file.new", json!({})).unwrap();
    set_workbook(&mut b, workbook_from_json(&workbook_json(&wb(a)), None).unwrap());
    b
}

fn wb(s: &Session) -> Arc<Workbook> {
    s.active().unwrap().wb.clone()
}

/// Runs a command with `range` selected, as the menu does, and gives what the tab sends for it.
fn sent(s: &mut Session, range: &str, id: &str, p: Json) -> Change {
    s.execute("selection.set", json!({"range": range})).unwrap();
    s.sync_log = Some(Vec::new());
    s.execute(id, p).unwrap();
    let mut log = s.sync_log.replace(Vec::new()).unwrap();
    assert_eq!(log.len(), 1, "{id} travels as one change, so it is one Undo");
    let st = log.remove(0);
    assert!(replayable(&st.id) && server_allows(&st.id));
    let fp = change_fingerprint(&st.before, &st.after);
    Change::Cmd { sheet: st.sheet, sel: st.selection, id: st.id, params: st.params, locale: InputLocale::current(), fp }
}

const CASES: [(&str, &str); 4] =
    [("home.mergeCells", "A1:B3"), ("home.mergeDown", "A1:B3"), ("home.mergeAcross", "A1:B3"), ("data.textToColumns", "A1:A3")];

#[test]
fn the_other_person_gets_the_same_sheet_and_the_same_undo() {
    for (id, range) in CASES {
        // A2 (with the note) is the only filled cell; then with more filled, after a yes.
        for (cells, overwrite) in [(vec![("A2", "x\ty")], false), (vec![("A2", "x\ty"), ("B2", "mine"), ("A3", "p\tq")], true)] {
            let mut me = tab(&cells);
            let mut other = copy_of(&me);
            let start = fingerprint(&wb(&other));
            let before = wb(&other);
            let change = sent(&mut me, range, id, json!({"overwrite": overwrite}));
            apply(&mut other, &change).unwrap();
            assert!(fingerprint(&wb(&other)) != start, "{id}: it arrived");
            assert_eq!(fingerprint(&wb(&other)), fingerprint(&wb(&me)), "{id}: both see the same");
            let after = wb(&other);
            if id == "data.textToColumns" {
                // Only cells changed: the server's Undo works after someone else's typing too, and keeps it.
                other.execute("cell.set", json!({"cell": "H9", "input": "later"})).unwrap();
                let back = undo_cells(&before, &after, &wb(&other)).unwrap();
                set_workbook_recalc(&mut other, back);
                assert_eq!(wb(&other).sheets[0].input_text(CellRef::parse("H9").unwrap()), "later");
                other.execute("cell.set", json!({"cell": "H9", "input": ""})).unwrap();
            } else {
                // Merged cells are layout: the server's Undo puts back the sheet from before the merge.
                restore_workbook(&mut other, &before);
            }
            assert_eq!(fingerprint(&wb(&other)), start, "{id}: Undo brings everything back, the note too");
            assert!(wb(&other).sheets[0].comments.contains_key(&CellRef::parse("A2").unwrap()));
        }
    }
}

#[test]
fn typing_that_arrived_first_is_never_taken_away_without_asking() {
    for (id, range) in CASES {
        let mut me = tab(&[("A2", "x\ty")]);
        let mut server = copy_of(&me);
        let change = sent(&mut me, range, id, json!({"overwrite": false}));
        // Positive control: on the sheet as I saw it, the server does it.
        apply(&mut copy_of(&server), &change).unwrap();
        // The server has their typing already when mine arrives; for "down" it is in A's own column.
        let theirs = if id == "home.mergeDown" { "A3" } else { "B2" };
        server.execute("cell.set", json!({"cell": theirs, "input": "theirs"})).unwrap();
        let before = fingerprint(&wb(&server));
        // These are the words the person reads.
        let done = if id == "data.textToColumns" { "split" } else { "merged" };
        let why = format!("Someone changed these cells first, so nothing was {done}. Please try again.");
        assert_eq!(apply(&mut server, &change), Err(why), "{id}: refused");
        assert_eq!(fingerprint(&wb(&server)), before, "{id}: a refusal changes nothing");
    }
}

/// After a yes too: the change says what the yes was about, and the server refuses to lose anything
/// else that arrived before it.
#[test]
fn a_yes_covers_only_what_the_question_was_about() {
    use gridcraft_engine::cmd::{data::split_plan, format::merge_plan};
    use gridcraft_engine::core::RangeRef;
    for (id, range, theirs) in [
        ("home.mergeCells", "A1:B3", "B3"),
        ("home.mergeDown", "A1:B3", "B3"),
        ("home.mergeAcross", "A1:B3", "B3"),
        ("data.textToColumns", "A1:A3", "B3"),
    ] {
        let cells = [("A2", "x\ty"), ("B2", "mine"), ("A1", "a"), ("B1", "b"), ("A3", "p\tq")];
        let mut me = tab(&cells);
        let (wb_, r) = (wb(&me), RangeRef::parse(range).unwrap());
        let lost = match id {
            "home.mergeCells" => merge_plan(&wb_.sheets[0], &[r], "cells").lost,
            "home.mergeDown" => merge_plan(&wb_.sheets[0], &[r], "down").lost,
            "home.mergeAcross" => merge_plan(&wb_.sheets[0], &[r], "across").lost,
            _ => split_plan(&wb_.sheets[0], r, &['\t'], false).lost,
        };
        let server = copy_of(&me);
        let change = sent(&mut me, range, id, json!({"overwrite": true, "agreed": lost}));
        let mut same = copy_of(&server);
        apply(&mut same, &change).unwrap_or_else(|e| panic!("{id}: the server works out the same sum: {e}"));
        for (cell, input) in [(theirs, "theirs"), ("B2", "theirs")] {
            let mut server = copy_of(&server);
            server.execute("cell.set", json!({"cell": cell, "input": input})).unwrap();
            let before = fingerprint(&wb(&server));
            assert!(apply(&mut server, &change).is_err(), "{id} {cell}: refused");
            assert_eq!(fingerprint(&wb(&server)), before, "{id} {cell}: a refusal changes nothing");
        }
    }
}
