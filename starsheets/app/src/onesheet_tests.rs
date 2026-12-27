//! Card 667: a .csv or .tsv holds one sheet, in the page and in its own save.

use crate::onesheet::{OneSheet, Save, copied, copy_name, made, save_as, words};
use gridcraft_engine::Session;
use serde_json::{Value as Json, json};
use starsheets_sync as sync;

const TEXT: &str = "Item,Cost\r\nRent,850\r\n";

fn run(s: &mut Session, id: &str, p: Json) {
    s.execute(id, p).unwrap();
}

/// `name` open, as the page has it, with live editing listening.
fn open(name: &str, text: &str) -> (Session, u64) {
    let mut s = Session::new();
    let text = if name.ends_with("tsv") { text.replace(',', "\t") } else { text.to_string() };
    run(&mut s, "file.open", json!({"name": name, "base64": gridcraft_engine::io::base64_encode(text.as_bytes())}));
    let d = s.active_mut().unwrap();
    d.saved = d.wb.clone();
    let doc = d.uid;
    s.sync_log = Some(Vec::new());
    (s, doc)
}

fn cell(s: &Session, at: &str) -> String {
    s.active().unwrap().wb.sheets[0].value(gridcraft_engine::core::CellRef::parse(at).unwrap()).to_text().unwrap()
}

fn sheets(s: &Session) -> usize {
    s.active().unwrap().wb.sheets.len()
}

/// Every command there is that makes a sheet; one that comes later is caught in the same way.
#[test]
fn nothing_adds_a_sheet_to_a_csv() {
    for file in ["Budget.csv", "Budget.CSV", "Budget.tsv"] {
        for (id, p) in [
            ("home.insertSheet", json!({})),
            ("home.insertSheet", json!({"before": 0})),
            ("sheet.move", json!({"sheet": 0, "to": 1, "copy": true})),
            ("insert.pivotTable", json!({"range": "A1:B2", "rows": ["Item"], "values": [{"field": "Cost"}]})),
        ] {
            let (mut s, doc) = open(file, TEXT);
            let mut one = OneSheet::default();
            assert!(!one.take_back(&mut s, Some((doc, file))));
            one.note(&s);
            // Typed in the same frame, before it: that stays, and is sent.
            run(&mut s, "cell.set", json!({"cell": "A3", "input": "kept"}));
            run(&mut s, id, p.clone());
            assert_eq!(sheets(&s), 2, "{id} makes a sheet");
            assert!(one.take_back(&mut s, Some((doc, file))), "{file}: {id}");
            assert_eq!((sheets(&s), cell(&s, "A2"), cell(&s, "A3")), (1, "Rent".into(), "kept".into()), "{file}: {id}");
            let sent: Vec<_> = s.sync_log.as_ref().unwrap().iter().map(|st| st.id.as_str()).collect();
            assert_eq!(sent, ["cell.set"], "{file}: {id}: nobody else hears of the sheet");
            // Neither redo nor undo brings it back, and undo still takes back what was typed.
            assert!(s.active().unwrap().redo.is_empty(), "{id}");
            run(&mut s, "edit.undo", json!({}));
            assert_eq!((sheets(&s), cell(&s, "A3")), (1, String::new()), "{id}");
            one.note(&s);
            assert!(!one.take_back(&mut s, Some((doc, file))), "{id}: said once");
        }
    }
}

/// An old .csv can hold a workbook of two sheets. The sheet that Ctrl+Z brings back is no new one: the undo goes to the
/// server like any other, and nothing else is undone.
#[test]
fn an_undo_that_brings_a_sheet_back_is_left_alone() {
    // `others`: the second sheet came from somebody else, after this person had typed.
    for (typed, others) in [(false, false), (true, false), (true, true)] {
        let at = format!("typed: {typed}, others: {others}");
        let (mut s, doc) = open("Budget.csv", TEXT);
        let file = Some((doc, "Budget.csv"));
        let mut one = OneSheet::default();
        let add = |s: &mut Session| {
            let (mut o, _) = open("Budget.csv", TEXT);
            sync::restore_workbook(&mut o, &s.active().unwrap().wb.clone());
            run(&mut o, "home.insertSheet", json!({"name": "Two"}));
            let st = o.sync_log.unwrap().remove(0);
            sync::apply(s, &sync::state_change(&st.id, &st.before, &st.after)).unwrap();
        };
        if !others {
            add(&mut s);
        }
        one.note(&s);
        if typed {
            run(&mut s, "cell.set", json!({"cell": "A3", "input": "typed"}));
            assert!(!one.take_back(&mut s, file), "{at}");
        }
        if others {
            add(&mut s);
        }
        one.note(&s);
        assert_eq!(sheets(&s), 2, "{at}");
        run(&mut s, "home.deleteSheet", json!({"sheet": 1}));
        assert!(!one.take_back(&mut s, file), "{at}");
        one.note(&s);
        s.sync_log = Some(Vec::new()); // sent
        run(&mut s, "edit.undo", json!({}));
        assert!(!one.take_back(&mut s, file), "{at}");
        let sent: Vec<_> = s.sync_log.as_ref().unwrap().iter().map(|st| st.id.as_str()).collect();
        assert_eq!(sent, ["edit.undo"], "{at}: the server hears of it");
        assert_eq!((sheets(&s), cell(&s, "A3").as_str()), (2, if typed { "typed" } else { "" }), "{at}");
        assert_eq!(s.active().unwrap().redo.len(), 1, "{at}: it can be redone");
        // A new sheet is still taken back.
        one.note(&s);
        run(&mut s, "home.insertSheet", json!({}));
        assert!(one.take_back(&mut s, file), "{at}");
        assert_eq!((sheets(&s), cell(&s, "A3").as_str()), (2, if typed { "typed" } else { "" }), "{at}");
    }
}

/// The same without live editing: nobody listens, and the page's own save makes the copy.
#[test]
fn an_undo_that_brings_a_sheet_back_without_live_editing() {
    let (mut s, doc) = open("Budget.csv", TEXT);
    run(&mut s, "home.insertSheet", json!({"name": "Two"}));
    let d = s.active_mut().unwrap();
    d.undo.clear();
    d.saved = d.wb.clone();
    s.sync_log = None;
    let mut one = OneSheet::default();
    one.note(&s);
    run(&mut s, "sheet.activate", json!({"sheet": 0}));
    run(&mut s, "cell.set", json!({"cell": "A3", "input": "typed"}));
    run(&mut s, "home.deleteSheet", json!({"sheet": 1}));
    one.note(&s);
    run(&mut s, "edit.undo", json!({}));
    assert!(!one.take_back(&mut s, Some((doc, "Budget.csv"))));
    assert_eq!((sheets(&s), cell(&s, "A3").as_str(), s.active().unwrap().redo.len()), (2, "typed", 1));
    assert_eq!(save_as(s.active().unwrap(), Some("Budget.csv")), Ok(Save::Copy));
}

#[test]
fn other_files_and_other_peoples_sheets_are_left_alone() {
    // An .xlsx, a new spreadsheet, and a file that is open beside the .csv.
    for file in [Some("Budget.xlsx"), None] {
        let (mut s, doc) = open("Budget.csv", TEXT);
        let mut one = OneSheet::default();
        one.note(&s);
        run(&mut s, "home.insertSheet", json!({}));
        assert!(!one.take_back(&mut s, file.map(|f| (doc, f))), "{file:?}");
        assert_eq!(sheets(&s), 2);
    }
    // A sheet that came from the server (somebody on an older page) while this person had typed something.
    let (mut s, doc) = open("Budget.csv", TEXT);
    let mut one = OneSheet::default();
    run(&mut s, "cell.set", json!({"cell": "A3", "input": "kept"}));
    run(&mut s, "home.insertSheet", json!({}));
    one.note(&s);
    assert!(!one.take_back(&mut s, Some((doc, "Budget.csv"))));
    run(&mut s, "cell.set", json!({"cell": "A1", "input": "there"}));
    assert!(!one.take_back(&mut s, Some((doc, "Budget.csv"))));
    assert_eq!((sheets(&s), cell(&s, "A3")), (2, "kept".into()));
}

/// The net under it: whatever added the sheet, the page's own save never writes such a workbook as text.
#[test]
fn a_page_saves_several_sheets_as_a_copy() {
    for typed in [false, true] {
        let (mut s, _) = open("Budget.csv", TEXT);
        run(&mut s, "home.insertSheet", json!({"name": "Two"}));
        if typed {
            run(&mut s, "cell.set", json!({"cell": "A1", "input": "second"}));
        }
        for file in ["Budget.csv", "Budget.CSV", "Budget.tsv", "Budget.txt", "Budget.html"] {
            assert_eq!(save_as(s.active().unwrap(), Some(file)), Ok(Save::Copy), "{file}, typed: {typed}");
        }
        for file in [Some("Budget.xlsx"), None] {
            assert!(matches!(save_as(s.active().unwrap(), file), Ok(Save::File(b)) if b.starts_with(b"PK")), "{file:?}");
        }
    }
}

/// Nothing at all goes over a .csv that held something only when a person emptied its one sheet.
#[test]
fn an_empty_csv_is_only_saved_when_a_person_emptied_it() {
    let empty = |s: &Session| matches!(save_as(s.active().unwrap(), Some("Budget.csv")), Ok(Save::File(b)) if b.iter().all(|c| b",\r\n".contains(c)));
    let (mut s, _) = open("Budget.csv", TEXT);
    run(&mut s, "edit.clearContents", json!({"range": "A1:B2"}));
    assert!(empty(&s), "emptied by hand");
    // A blank sheet that took the first one's place.
    let (mut s, _) = open("Budget.csv", TEXT);
    run(&mut s, "home.insertSheet", json!({"name": "Two"}));
    run(&mut s, "home.deleteSheet", json!({"sheet": 0}));
    assert_eq!(sheets(&s), 1);
    assert_eq!(save_as(s.active().unwrap(), Some("Budget.csv")), Ok(Save::Copy));
    // It held nothing: there is nothing to lose.
    let (s, _) = open("Budget.csv", "");
    assert!(empty(&s));
}

#[test]
fn the_words() {
    assert_eq!(words("My.Budget.CSV"), "A .csv file holds one sheet. To add more, continue in an .xlsx copy.");
    assert_eq!(copy_name("Budget.csv"), "Budget (all sheets)");
    let said = copied("Budget.csv", "Budget (all sheets) (2).xlsx", true);
    assert!(said.contains("\"Budget (all sheets) (2).xlsx\", next to it") && said.contains("\"Budget.csv\" stays as it was"), "{said}");
    assert!(copied("Budget.csv", "x.xlsx", false).contains("in your own files"));
}

/// A refused new file is not "Saved" (the server says 409 for "no free name" and for a folder being moved).
#[test]
fn only_a_file_that_was_made_counts_as_saved() {
    assert_eq!(made(201, &json!({"id": "f1", "name": "a.xlsx"})), Ok(()));
    assert_eq!(made(409, &json!({"error": "no free name"})), Err("no free name".into()));
    assert_eq!(made(409, &json!({"id": "f1", "error": "being moved"})), Err("being moved".into()));
    assert_eq!(made(201, &json!({"name": "a.xlsx"})), Err("server said 201".into()), "no id: nothing to go on with");
    assert_eq!(made(500, &Json::Null), Err("server said 500".into()));
}
