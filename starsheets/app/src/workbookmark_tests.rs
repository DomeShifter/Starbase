use std::sync::Arc;

use gridcraft_engine::{DocState, Session};
use serde_json::json;

use super::WorkbookMark;

fn doc(s: &Session) -> &DocState {
    s.active().unwrap()
}

#[test]
fn a_mark_matches_until_the_workbook_changes() {
    let mut s = Session::new();
    s.new_workbook();
    let mark = WorkbookMark::of(doc(&s));
    assert!(mark.matches(doc(&s)));
    s.execute("cell.set", json!({"cell": "A1", "input": "1"})).unwrap();
    assert!(!mark.matches(doc(&s)), "an ordinary change");

    // A workbook put in place of this one, with the engine's change count left as it was.
    let (mark, at) = (WorkbookMark::of(doc(&s)), doc(&s).revision);
    let d = s.active_mut().unwrap();
    d.wb = Arc::new((*d.wb).clone());
    assert_eq!(doc(&s).revision, at);
    assert!(!mark.matches(doc(&s)), "a workbook put in place");
}

/// Two open files may hold the very same workbook: a mark is for one of them.
#[test]
fn a_mark_is_for_one_file() {
    let mut s = Session::new();
    s.new_workbook();
    let mark = WorkbookMark::of(doc(&s));
    let shared = doc(&s).wb.clone();
    s.new_workbook();
    s.active_mut().unwrap().wb = shared;
    assert!(!mark.matches(doc(&s)));
}
