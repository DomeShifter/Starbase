use super::*;
use serde_json::json;

/// A session with a blank workbook and the sync log on.
fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    s.sync_log = Some(Vec::new());
    s
}

/// A second session holding a copy of `a`'s workbook, as a tab gets it from the server.
fn copy_of(a: &Session) -> Session {
    let mut b = Session::new();
    b.execute("file.new", json!({})).unwrap();
    let wb = workbook_from_json(&workbook_json(&a.active().unwrap().wb), None).unwrap();
    set_workbook(&mut b, wb);
    b
}

fn wb(s: &Session) -> Arc<Workbook> {
    s.active().unwrap().wb.clone()
}

/// What a tab sends for each step its session logged.
fn changes(a: &mut Session) -> Vec<Change> {
    let locale = InputLocale::current();
    a.sync_log
        .replace(Vec::new())
        .unwrap()
        .into_iter()
        .map(|st| {
            if replayable(&st.id) {
                let fp = change_fingerprint(&st.before, &st.after);
                Change::Cmd { sheet: st.sheet, sel: st.selection, id: st.id, params: st.params, locale: locale.clone(), fp }
            } else {
                Change::State { patch: make_patch(&st.before, &st.after) }
            }
        })
        .collect()
}

/// Replays `a`'s changes in `b` and checks every one gives the same result.
fn replay(a: &mut Session, b: &mut Session) -> usize {
    let cs = changes(a);
    let n = cs.len();
    for c in cs {
        let before = wb(b);
        apply(b, &c).unwrap();
        if let Change::Cmd { fp, id, .. } = &c {
            assert_eq!(&change_fingerprint(&before, &wb(b)), fp, "replaying {id} gave a different result");
        }
    }
    assert_eq!(fingerprint(&wb(a)), fingerprint(&wb(b)));
    n
}

#[test]
fn commands_replay_to_the_same_workbook() {
    let mut a = session();
    let mut b = copy_of(&a);
    for (id, p) in [
        ("cell.set", json!({"cell": "A1", "input": "Item"})),
        ("cell.set", json!({"cell": "B1", "input": "12.5"})),
        ("cell.set", json!({"cell": "B2", "input": "=B1*2"})),
        ("cell.set", json!({"cell": "C3", "input": "=NOW()"})),
        ("home.bold", json!({"range": "A1:B1"})),
        ("home.insertRows", json!({"range": "A1"})),
        ("home.mergeCells", json!({"range": "D1:E2"})),
        ("sheet.rename", json!({"name": "Budget"})),
        ("home.insertSheet", json!({})),
    ] {
        a.execute(id, p).unwrap();
    }
    assert_eq!(replay(&mut a, &mut b), 9);
}

#[test]
fn a_change_uses_its_own_selection_not_the_tabs() {
    let mut a = session();
    let mut b = copy_of(&a);
    a.execute("selection.set", json!({"range": "B2:C3"})).unwrap();
    a.execute("home.bold", json!({})).unwrap();
    b.execute("selection.set", json!({"range": "F9"})).unwrap();
    assert_eq!(replay(&mut a, &mut b), 1);
    assert_eq!(b.active().unwrap().selection.active, b.active().unwrap().selection.ranges[0].start, "b keeps its own place");
}

#[test]
fn a_paste_travels_as_its_finished_state() {
    let mut a = session();
    a.execute("cell.set", json!({"cell": "A1", "input": "copy me"})).unwrap();
    let mut b = copy_of(&a);
    a.sync_log = Some(Vec::new());
    a.execute("selection.set", json!({"range": "A1"})).unwrap();
    a.execute("edit.copy", json!({})).unwrap();
    a.execute("selection.set", json!({"range": "C5"})).unwrap();
    a.execute("edit.paste", json!({})).unwrap();
    let cs = changes(&mut a);
    assert!(cs.iter().any(|c| matches!(c, Change::State { .. })), "{cs:?}");
    for c in &cs {
        apply(&mut b, c).unwrap();
    }
    assert_eq!(fingerprint(&wb(&a)), fingerprint(&wb(&b)));
}

#[test]
fn replaying_leaves_history_and_log_alone() {
    let mut a = session();
    let mut b = copy_of(&a);
    b.execute("cell.set", json!({"cell": "Z1", "input": "mine"})).unwrap();
    b.sync_log = Some(Vec::new());
    let undo = b.active().unwrap().undo.len();
    a.execute("cell.set", json!({"cell": "A1", "input": "theirs"})).unwrap();
    for c in changes(&mut a) {
        apply(&mut b, &c).unwrap();
    }
    assert_eq!(b.active().unwrap().undo.len(), undo);
    assert!(b.sync_log.as_ref().unwrap().is_empty());
}

#[test]
fn the_server_runs_only_editing_commands() {
    for id in ["cell.set", "home.bold", "home.insertRows", "edit.fillDown"] {
        assert!(server_allows(id), "{id}");
    }
    for id in ["file.saveAs", "file.open", "macro.run", "automate.runScript", "no.such.command", "selection.set"] {
        assert!(!server_allows(id), "{id}");
    }
}

#[test]
fn messages_round_trip() {
    let m = ToServer::Change {
        cseq: 3,
        base: 9,
        change: Change::State {
            patch: Patch { rest: serde_json::value::to_raw_value(&json!({})).unwrap(), sheets: vec![], spills: vec![], by: String::new() },
        },
        made: Some(8),
    };
    let t = serde_json::to_string(&m).unwrap();
    let made = |t: &str| match serde_json::from_str::<ToServer>(t).unwrap() {
        ToServer::Change { cseq: 3, base: 9, made, .. } => made,
        m => panic!("{m:?}"),
    };
    assert_eq!(made(&t), Some(8));
    // Card 529: a tab from before it says nothing; what can't be read is no revision at all.
    assert_eq!(made(&t.replace("\"made\":8,", "")), None);
    for odd in ["null", "\"8\"", "-1", "8.5", "{}"] {
        assert_eq!(made(&t.replace("\"made\":8", &format!("\"made\":{odd}"))), Some(0), "{odd}");
    }
}

/// Card 529: never on another sheet because its own is gone.
#[test]
fn a_command_for_a_sheet_that_is_gone_fails() {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    let params = json!({"cell": "A1", "input": "t"});
    let set = |sheet| Change::Cmd {
        sheet,
        sel: Selection::default(),
        id: "cell.set".into(),
        params: params.clone(),
        locale: InputLocale::default(),
        fp: String::new(),
    };
    let before = s.active().unwrap().wb.clone();
    assert_eq!(apply(&mut s, &set(1)), Err(NO_SHEET.into()));
    assert!(Arc::ptr_eq(&before, &s.active().unwrap().wb));
    assert_eq!(apply(&mut s, &set(0)), Ok(()));
}

/// Card 529: every command that is said to leave the cells in place does, with the parameters it runs
/// with on its own. Those that need more are looked at one by one.
#[test]
fn stay_put_commands_leave_every_cell_in_its_place() {
    let mut start = Session::new();
    start.execute("file.new", json!({})).unwrap();
    for (cell, input) in [("A1", "name"), ("B1", "n"), ("A2", "c"), ("B2", "3"), ("A3", "a"), ("B3", "1"), ("A4", "b"), ("B4", "2")] {
        start.execute("cell.set", json!({"cell": cell, "input": input})).unwrap();
    }
    let shown = |s: &Session| {
        let wb = s.active().unwrap().wb.clone();
        ["A1", "B1", "A2", "B2", "A3", "B3", "A4", "B4"].map(|c| wb.sheets[0].value(CellRef::parse(c).unwrap()).to_text().unwrap())
    };
    let wb = start.active().unwrap().wb.clone();
    let (mut ran, mut left) = (0, Vec::new());
    for id in STAY_PUT.iter().filter(|id| ["home.", "data.", "view.", "review.", "sheet."].iter().any(|a| id.starts_with(a))) {
        assert!(gridcraft_engine::find_command(id).is_some(), "{id} is a command");
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        restore_workbook(&mut s, &wb);
        s.execute("selection.set", json!({"range": "A1:B4"})).unwrap();
        let more = match *id {
            "data.filterBy" => json!({"column": 0, "values": ["a"]}),
            _ => json!({"cell": "A3", "text": "t"}),
        };
        if *id == "data.filterBy" || *id == "data.reapply" || *id == "data.clearFilter" {
            s.execute("data.filter", json!({"range": "A1:B4"})).unwrap();
        }
        if s.execute(id, json!({})).is_ok() || s.execute(id, more).is_ok() {
            ran += 1;
            assert_eq!(shown(&s), shown(&start), "{id}");
        } else {
            left.push(*id);
        }
    }
    assert!(ran >= 40, "{ran} ran; not: {left:?}");
}

/// Random command runs replay to identical workbooks (seeds 1-8, 150 steps each).
#[test]
fn random_runs_replay_exactly() {
    for seed in 1..=8u64 {
        let mut r = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut next = |n: u64| {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            r % n
        };
        let mut a = session();
        let mut b = copy_of(&a);
        for _ in 0..150 {
            let cell = format!("{}{}", (b'A' + next(8) as u8) as char, 1 + next(12));
            let range = format!("{cell}:{}{}", (b'A' + 8 + next(3) as u8) as char, 13 + next(5));
            let (id, p) = match next(11) {
                0..=2 => ("cell.set", json!({"cell": cell, "input": format!("{}", next(1000))})),
                3 => ("cell.set", json!({"cell": cell, "input": format!("=SUM(A1:A{})+{}", 1 + next(9), next(9))})),
                4 => ("home.bold", json!({"range": range})),
                5 => ("home.insertRows", json!({"range": cell})),
                6 => ("home.deleteRows", json!({"range": cell})),
                7 => ("home.insertColumns", json!({"range": cell})),
                8 => ("edit.clearContents", json!({"range": range})),
                9 => ("edit.fillDown", json!({"range": range})),
                _ => ("home.fillColor", json!({"range": range, "color": "#FFCC00"})),
            };
            let _ = a.execute(id, p);
        }
        let n = replay(&mut a, &mut b);
        assert!(n > 100, "seed {seed}: only {n} of 150 commands changed the workbook");
    }
}

/// One step's before and after, made in `a`.
fn step(a: &mut Session, id: &str, p: serde_json::Value) -> (Arc<Workbook>, Arc<Workbook>) {
    let before = wb(a);
    a.execute(id, p).unwrap();
    (before, wb(a))
}

fn text_at(s: &Session, cell: &str) -> String {
    let c = gridcraft_engine::core::CellRef::parse(cell).unwrap();
    format!("{:?}", s.active().unwrap().wb.sheets[0].value(c))
}

#[test]
fn undo_your_change_keeps_later_changes_by_others() {
    let mut s = session();
    let (b1, a1) = step(&mut s, "cell.set", json!({"cell": "A1", "input": "mine"}));
    step(&mut s, "cell.set", json!({"cell": "B1", "input": "theirs"}));
    step(&mut s, "cell.set", json!({"cell": "C1", "input": "=LEN(A1)"}));
    let undone = undo_cells(&b1, &a1, &wb(&s)).unwrap();
    set_workbook_recalc(&mut s, undone);
    assert_eq!(text_at(&s, "A1"), "Empty");
    assert!(text_at(&s, "B1").contains("theirs"));
    assert!(text_at(&s, "C1").contains('0'), "follows A1: {}", text_at(&s, "C1"));
    // Redo puts it back.
    let redone = undo_cells(&a1, &b1, &wb(&s)).unwrap();
    set_workbook_recalc(&mut s, redone);
    assert!(text_at(&s, "A1").contains("mine"));
}

#[test]
fn undo_is_refused_when_someone_changed_those_cells_or_the_layout() {
    let mut s = session();
    let (b1, a1) = step(&mut s, "cell.set", json!({"cell": "A1", "input": "mine"}));
    step(&mut s, "cell.set", json!({"cell": "A1", "input": "overwritten"}));
    assert_eq!(undo_cells(&b1, &a1, &wb(&s)).unwrap_err(), UNDO_CHANGED);
    let (b2, a2) = step(&mut s, "home.columnWidth", json!({"range": "B1", "width": 30}));
    assert!(!Arc::ptr_eq(&b2, &a2), "the width changed");
    assert_eq!(undo_cells(&b2, &a2, &wb(&s)).unwrap_err(), UNDO_LAYOUT);
    // Formatting is cells too.
    let (b3, a3) = step(&mut s, "home.bold", json!({"range": "D4"}));
    step(&mut s, "cell.set", json!({"cell": "E5", "input": "later"}));
    assert!(undo_cells(&b3, &a3, &wb(&s)).is_ok());
}

/// Card 668: how a .csv writes a number stays in that file; in another one it would stand in front of a word.
#[test]
fn a_sheet_copied_out_of_a_csv_leaves_its_spellings_there() {
    let src = gridcraft_engine::io::open_bytes("t.csv", b"a,b\r\n- 5,1.50\r\n").unwrap().0;
    let mut s = gridcraft_engine::Session::new();
    s.execute("file.new", serde_json::json!({})).unwrap();
    let mut dst = (*s.active().unwrap().wb).clone();
    crate::copy_sheet_into(&src, 0, &mut dst).unwrap();
    let copied = dst.sheets.last().unwrap();
    let code = |col| dst.styles.get(copied.style_id(gridcraft_engine::core::CellRef { row: 1, col })).num_fmt.as_str().to_string();
    assert_eq!((code(0), code(1)), ("General".into(), "0.00".into()));
}

#[test]
fn a_sheet_copied_to_another_workbook_keeps_its_look() {
    use gridcraft_engine::Session;
    let mut a = Session::new();
    a.execute("file.new", serde_json::json!({})).unwrap();
    a.execute("cell.set", serde_json::json!({"cell": "A1", "input": "Bold one"})).unwrap();
    a.execute("selection.set", serde_json::json!({"range": "A1"})).unwrap();
    a.execute("home.bold", serde_json::json!({})).unwrap();
    let src = a.active().unwrap().wb.clone();
    let mut b = Session::new();
    b.execute("file.new", serde_json::json!({})).unwrap();
    // Give the target a few styles of its own first, so ids differ.
    b.execute("selection.set", serde_json::json!({"range": "C3"})).unwrap();
    b.execute("home.italic", serde_json::json!({})).unwrap();
    let mut dst = (*b.active().unwrap().wb).clone();
    let name = crate::copy_sheet_into(&src, 0, &mut dst).unwrap();
    assert_eq!(name, format!("{} (2)", src.sheets[0].name), "same name gets a number");
    let copied = dst.sheets.last().unwrap();
    let c = gridcraft_engine::core::CellRef { row: 0, col: 0 };
    assert!(dst.styles.get(copied.style_id(c)).font.bold, "bold survives the move");
    assert!(!dst.styles.get(copied.style_id(c)).font.italic);
    assert_ne!(copied.uid.get(), src.sheets[0].uid.get(), "a new identity");
}

/// Whole workbooks and sheets travel as raw JSON text (protocol 3): they survive the round trip
/// through the tagged messages without a `serde_json::Value` tree.
#[test]
fn whole_workbooks_and_patches_round_trip_as_raw_text() {
    let mut a = Session::new();
    a.execute("file.new", json!({})).unwrap();
    a.execute("cell.set", json!({"cell": "B2", "input": "=1+2"})).unwrap();
    let before = a.active().unwrap().wb.clone();
    let m = ToClient::Welcome {
        seq: 4,
        workbook: Some(workbook_json(&before)),
        spills: Vec::new(),
        hash: None,
        can_edit: true,
        last_edit: None,
        you: "c1".into(),
        done: Default::default(),
        dirty: false,
        save_problem: None,
        saved_at: None,
        binned: false,
        since: None,
    };
    let t = serde_json::to_string(&m).unwrap();
    let ToClient::Welcome { workbook, .. } = serde_json::from_str::<ToClient>(&t).unwrap() else { panic!("{t}") };
    assert_eq!(fingerprint(&workbook_from_json(&workbook.unwrap(), None).unwrap()), fingerprint(&before));
    a.execute("cell.set", json!({"cell": "C3", "input": "x"})).unwrap();
    let after = a.active().unwrap().wb.clone();
    let m = ToClient::Applied { seq: 5, client: String::new(), cseq: 0, change: Change::State { patch: make_patch(&before, &after) }, undo: None };
    let t = serde_json::to_string(&m).unwrap();
    let ToClient::Applied { change: Change::State { patch }, .. } = serde_json::from_str::<ToClient>(&t).unwrap() else { panic!("{t}") };
    assert_eq!(fingerprint(&apply_patch(&before, &patch).unwrap()), fingerprint(&after));
}

#[test]
fn clip_goes_into_the_section_and_comes_back() {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    s.execute("range.setValues", json!({"range": "A1", "values": [["a", "b"], ["c", "d"], ["e", "f"]]})).unwrap();
    s.execute("home.wrapText", json!({"range": "A1:B2", "on": false, "clip": true})).unwrap();
    s.execute("workbook.setHostData", json!({"data": "{\"v\":1,\"dv\":[]}"})).unwrap();
    let mut wb = (*s.active().unwrap().wb).clone();
    clip_into_host(&mut wb);
    let host: Json = serde_json::from_str(wb.host_data.as_deref().unwrap()).unwrap();
    assert_eq!(host["clip"], json!([{"sheet": "Sheet1", "ranges": "A1:B2"}]));
    assert_eq!(host["dv"], json!([]), "other parts kept");
    // Read back into a workbook without the style.
    let mut t = Session::new();
    t.execute("file.new", json!({})).unwrap();
    t.execute("range.setValues", json!({"range": "A1", "values": [["a", "b"], ["c", "d"], ["e", "f"]]})).unwrap();
    let mut back = (*t.active().unwrap().wb).clone();
    back.host_data = wb.host_data.clone();
    clip_from_host(&mut back);
    let clip = |w: &gridcraft_engine::model::Workbook, a: &str| {
        w.styles.get(w.sheets[0].style_id(gridcraft_engine::core::CellRef::parse(a).unwrap())).align.clip
    };
    assert!(clip(&back, "A1") && clip(&back, "B2") && !clip(&back, "A3"));
    assert!(!back.host_data.as_deref().unwrap_or("").contains("clip"));
}

/// A tab that gets the whole file from the server shows what array formulas spill, not only
/// their first cell (James's to-do: `={A2:C2;SORTN(SORT(A3:C,2,0),9^9,2,1,TRUE)}` showed "Item").
#[test]
fn whole_workbook_from_the_server_shows_spilled_values() {
    let mut a = session();
    for (cell, input) in [("A1", "Item"), ("B1", "Cost"), ("A2", "Pears"), ("B2", "2"), ("A3", "Apples"), ("B3", "1")] {
        a.execute("cell.set", json!({"cell": cell, "input": input})).unwrap();
    }
    a.execute("cell.set", json!({"cell": "D1", "input": "={A1:B1;SORT(A2:B3,1,TRUE)}"})).unwrap();
    let shown = |w: &Workbook, at: &str| w.sheet(0).unwrap().value(gridcraft_engine::core::CellRef::parse(at).unwrap());
    assert_eq!(format!("{:?}", shown(&wb(&a), "D2")), format!("{:?}", shown(&wb(&a), "A3")));
    let plain = workbook_from_json(&workbook_json(&wb(&a)), None).unwrap();
    // Protocol 5: what spills travels beside the JSON, so nothing is recalculated.
    let fixed = workbook_from_parts(&workbook_json(&wb(&a)), &workbook_spills(&wb(&a)), None).unwrap();
    assert_ne!(format!("{:?}", shown(&plain, "D2")), format!("{:?}", shown(&wb(&a), "A3")), "JSON drops spills");
    for at in ["D1", "E1", "D2", "E2", "D3", "E3"] {
        assert_eq!(format!("{:?}", shown(&fixed, at)), format!("{:?}", shown(&wb(&a), at)), "{at}");
    }
}

/// "Last edit by … at …" rides on Welcome as an optional field: a server without it (or a tab
/// that doesn't know it) still understands the message, so no protocol bump or reload is needed.
#[test]
fn welcome_carries_the_last_edit_and_old_welcomes_still_read() {
    let old = r#"{"t":"welcome","c":{"seq":1,"workbook":null,"can_edit":true}}"#;
    let ToClient::Welcome { last_edit, .. } = serde_json::from_str::<ToClient>(old).unwrap() else { panic!() };
    assert_eq!(last_edit, None);
    let raw = serde_json::value::to_raw_value(&serde_json::Value::Null).unwrap();
    let edit = crate::LastEdit { by: "Ada".into(), at: 1_795_000_000 };
    let t = serde_json::to_string(&ToClient::Welcome {
        seq: 2,
        workbook: Some(raw),
        spills: Vec::new(),
        hash: None,
        can_edit: true,
        last_edit: Some(edit.clone()),
        you: "c1".into(),
        done: Default::default(),
        dirty: true,
        save_problem: Some("disk full".into()),
        saved_at: Some(5),
        binned: false,
        since: None,
    })
    .unwrap();
    let ToClient::Welcome { last_edit, dirty, save_problem, .. } = serde_json::from_str::<ToClient>(&t).unwrap() else { panic!("{t}") };
    assert_eq!(last_edit, Some(edit));
    assert_eq!((dirty, save_problem.as_deref()), (true, Some("disk full")));
}

/// Card 706: `last` and `since` are optional, so older tabs and servers go on with newer ones.
#[test]
fn what_moved_since_is_asked_and_said_only_by_who_knows_it() {
    let old = r#"{"t":"hello","c":{"file":"f","build":"b","client":"t","protocol":13}}"#;
    let ToServer::Hello { last: None, .. } = serde_json::from_str::<ToServer>(old).unwrap() else { panic!("an older tab says nothing") };
    let hello = |last| ToServer::Hello { file: "f".into(), build: "b".into(), client: "t".into(), protocol: 13, have: None, page: None, last };
    assert_eq!(serde_json::to_string(&hello(None)).unwrap(), old, "nor does a new one that isn't sure");
    let text = serde_json::to_string(&hello(Some(7))).unwrap();
    assert!(matches!(serde_json::from_str(&text).unwrap(), ToServer::Hello { last: Some(7), .. }), "{text}");
    let welcome = r#"{"t":"welcome","c":{"seq":1,"workbook":null}}"#;
    assert!(matches!(serde_json::from_str(welcome).unwrap(), ToClient::Welcome { since: None, .. }), "an older server");
    let welcome = r#"{"t":"welcome","c":{"seq":1,"workbook":null,"since":"nothing_moved"}}"#;
    assert!(matches!(serde_json::from_str(welcome).unwrap(), ToClient::Welcome { since: Some(Since::NothingMoved), .. }));
}

#[test]
fn an_edit_fingerprint_tells_different_results_apart() {
    use gridcraft_engine::core::{CellRef, Value};
    use gridcraft_engine::model::Cell;
    let base = wb(&session());
    let edited = |row: u32, v: f64| {
        let mut w = (*base).clone();
        w.sheet_mut(0).unwrap().cells.set(CellRef::new(row, 0), Cell::value(Value::Number(v)));
        w
    };
    let a = change_fingerprint(&base, &edited(5, 1.0));
    assert_eq!(a, change_fingerprint(&base, &edited(5, 1.0)), "the same change, the same fingerprint");
    assert_ne!(a, change_fingerprint(&base, &edited(5, 2.0)), "another value");
    assert_ne!(a, change_fingerprint(&base, &edited(6, 1.0)), "another cell");
    let mut taller = edited(5, 1.0);
    taller.sheet_mut(0).unwrap().rows.insert(5, Default::default());
    assert_ne!(a, change_fingerprint(&base, &taller), "a row size changed too");
}

/// A sheet that comes whole in a change keeps what JSON doesn't carry (unmodelled file content,
/// the file's sheet id), so the server's next save doesn't drop it; and what it spills comes too.
#[test]
fn a_sheet_sent_whole_keeps_its_unmodelled_parts_and_spills() {
    let mut a = session();
    a.execute("cell.set", json!({"cell": "A1", "input": "1"})).unwrap();
    a.execute("cell.set", json!({"cell": "A2", "input": "2"})).unwrap();
    let mut before = (*wb(&a)).clone();
    before.sheet_mut(0).unwrap().file_id = 7;
    let before = Arc::new(before);
    set_workbook(&mut a, (*before).clone());
    a.execute("cell.set", json!({"cell": "C1", "input": "=SORT(A1:A2,1,FALSE)"})).unwrap();
    let after = wb(&a);
    let patch = make_patch(&before, &after);
    assert!(!patch.spills.is_empty(), "the SORT spill travels with the sheet");
    let got = apply_patch(&before, &patch).unwrap();
    assert_eq!(got.sheets[0].file_id, 7);
    assert_eq!(got.sheets[0].spill, after.sheets[0].spill);
}

/// A formula whose result alone changed (NOW() a moment later) doesn't change an edit's
/// fingerprint: the tab and the server calculate it at different times.
#[test]
fn a_formula_result_moving_on_its_own_is_not_part_of_the_change() {
    use gridcraft_engine::core::{CellRef, Value};
    use gridcraft_engine::model::{Cell, Formula};
    let mut base = (*wb(&session())).clone();
    let mut now = Cell::formula(Formula::new("=NOW()"));
    now.value = Value::Number(1.0);
    base.sheet_mut(0).unwrap().cells.set(CellRef::new(2, 2), now.clone());
    let base = Arc::new(base);
    let edited = |later: f64| {
        let mut w = (*base).clone();
        let sh = w.sheet_mut(0).unwrap();
        sh.cells.set(CellRef::new(0, 0), Cell::value(Value::Number(5.0)));
        let mut n = now.clone();
        n.value = Value::Number(later);
        sh.cells.set(CellRef::new(2, 2), n);
        w
    };
    assert_eq!(change_fingerprint(&base, &edited(1.0)), change_fingerprint(&base, &edited(2.0)));
}

/// Big messages travel compressed and come back exactly; small ones aren't packed.
#[test]
fn big_messages_pack_and_unpack() {
    assert!(pack("{\"t\":\"undo\"}").is_none());
    let big = format!("[{}]", vec!["{\"v\":1.5,\"style\":0}"; 20_000].join(","));
    let packed = pack(&big).expect("big enough");
    assert!(packed.len() * 10 < big.len(), "repetitive JSON shrinks a lot");
    assert_eq!(unpack(&packed).unwrap(), big);
    assert!(unpack(b"not deflate").is_err());
}

/// A small frame that would unpack to a huge message (a deflate bomb) is refused once it passes
/// the limit, without unpacking the rest. (Shown with a 1 MB limit and 64 MB of spaces, which
/// pack to about 64 KB; `unpack` uses the same code with MAX_UNPACKED.)
#[test]
fn a_deflate_bomb_is_refused() {
    use std::io::Write as _;
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    let spaces = vec![b' '; 1024 * 1024];
    for _ in 0..64 {
        e.write_all(&spaces).unwrap();
    }
    let bomb = e.finish().unwrap();
    assert!(bomb.len() < 1024 * 1024, "a small frame: {}", bomb.len());
    let err = unpack_at_most(&bomb, 1024 * 1024).unwrap_err();
    assert!(err.contains("too big"), "{err}");
    // Right at the limit is fine; one byte over is not.
    let at = pack(&"x".repeat(PACK_FROM * 2)).unwrap();
    assert!(unpack_at_most(&at, PACK_FROM * 2).is_ok());
    assert!(unpack_at_most(&at, PACK_FROM * 2 - 1).is_err());
    assert!(fits("{}", None));
    assert!(!fits("{}", Some(&vec![0; MAX_FRAME + 1])));
}

/// A file saved while someone else was on Sheet2 reopens on Sheet1 for the person who was last on
/// Sheet1 (the web app remembers it per file): by the sheet's id, else its name, else the first.
#[test]
fn reopen_goes_to_the_remembered_sheet() {
    let mut s = session();
    s.execute("home.insertSheet", json!({})).unwrap();
    s.execute("sheet.activate", json!({ "sheet": 1 })).unwrap();
    let bytes = gridcraft_engine::io::save_bytes(&wb(&s), "t.xlsx").unwrap();
    let (back, _) = gridcraft_engine::io::open_bytes("t.xlsx", &bytes).unwrap();
    assert_eq!(back.active_sheet(), 1, "the file itself opens where it was saved");
    let first = back.sheets[0].clone();
    assert_ne!(first.file_id, 0);
    assert_eq!(pick_sheet(&back, first.file_id, "renamed since"), 0);
    assert_eq!(pick_sheet(&back, 0, &first.name), 0);
    assert_eq!(pick_sheet(&back, 0, &back.sheets[1].name), 1);
    assert_eq!(pick_sheet(&back, 999, "gone"), 0);
    let mut hidden = back.clone();
    Arc::make_mut(&mut hidden.sheets[0]).visibility = gridcraft_engine::model::Visibility::Hidden;
    assert_eq!(pick_sheet(&hidden, first.file_id, &first.name), 1, "a hidden sheet isn't opened on");
}

/// To-do 3 row 20: a new sheet goes right after the open one (Google Sheets), for everyone: the
/// replay puts it in the same place, and someone on a later sheet stays on that sheet.
#[test]
fn a_new_sheet_goes_right_of_the_open_one_for_everyone() {
    let mut a = session();
    a.execute("home.insertSheet", json!({"name": "Two"})).unwrap();
    a.execute("home.insertSheet", json!({"name": "Three"})).unwrap();
    let mut b = copy_of(&a);
    a.sync_log = Some(Vec::new());
    b.execute("sheet.activate", json!({"sheet": "Three"})).unwrap();
    a.execute("sheet.activate", json!({"sheet": 0})).unwrap();
    a.execute("home.insertSheet", json!({})).unwrap();
    let names = |s: &Session| wb(s).sheets.iter().map(|sh| sh.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&a)[0], "Sheet1");
    assert_eq!(names(&a)[2..], ["Two".to_string(), "Three".to_string()], "the new sheet is second: {:?}", names(&a));
    assert_eq!(wb(&a).active_sheet(), 1, "and it is opened");
    replay(&mut a, &mut b);
    assert_eq!(names(&b), names(&a));
    assert_eq!(wb(&b).active().unwrap().name, "Three", "b stays on its own sheet");
    // Undo takes it away again; a formula on another sheet that names a sheet keeps working.
    a.execute("sheet.activate", json!({"sheet": "Two"})).unwrap();
    a.execute("cell.set", json!({"cell": "A1", "input": "=Three!A1+1"})).unwrap();
    a.execute("edit.undo", json!({})).unwrap();
    a.execute("edit.undo", json!({})).unwrap();
    assert_eq!(names(&a), ["Sheet1", "Two", "Three"]);
}

/// To-do 3 row 18: deleting the last rows (or columns) makes the sheet smaller, as in Google
/// Sheets; the size survives a save and reopen of the .xlsx, and Add rows grows it again.
#[test]
fn deleting_the_last_rows_makes_a_smaller_sheet_that_survives_xlsx() {
    let mut a = session();
    let mut b = copy_of(&a);
    let sh = |s: &Session| wb(s).active().map(|sh| (sh.row_count(), sh.col_count())).unwrap();
    assert_eq!(sh(&a), (1000, 26), "a new sheet is Google's 1000 x 26");
    a.execute("cell.set", json!({"cell": "A50", "input": "last"})).unwrap();
    a.execute("home.deleteRows", json!({"rows": "51:1000"})).unwrap();
    a.execute("home.deleteColumns", json!({"cols": "F:Z"})).unwrap();
    assert_eq!(sh(&a), (50, 5));
    replay(&mut a, &mut b);
    assert_eq!(sh(&b), (50, 5), "everyone sees the smaller sheet");
    // Arrows and Ctrl+arrows stop at the end of the grid.
    a.execute("selection.set", json!({"range": "A1"})).unwrap();
    a.execute("selection.move", json!({"dr": 1, "jump": true})).unwrap();
    a.execute("selection.move", json!({"dr": 1, "jump": true})).unwrap();
    a.execute("selection.move", json!({"dr": 1})).unwrap();
    assert_eq!(a.active().unwrap().selection.active.a1(), "A50");
    let bytes = gridcraft_engine::io::save_bytes(&wb(&a), "t.xlsx").unwrap();
    let (back, _) = gridcraft_engine::io::open_bytes("t.xlsx", &bytes).unwrap();
    assert_eq!(back.active().map(|s| (s.row_count(), s.col_count())), Some((50, 5)), "the size is in the file");
    // You can't delete every row; Add rows and inserted rows make it bigger; undo goes back.
    assert!(a.execute("home.deleteRows", json!({"rows": "1:50"})).is_err());
    a.execute("sheet.addRows", json!({"count": 1000})).unwrap();
    assert_eq!(sh(&a), (1050, 5));
    a.execute("home.insertRows", json!({"rows": "2:3"})).unwrap();
    assert_eq!(sh(&a), (1052, 5));
    a.execute("edit.undo", json!({})).unwrap();
    a.execute("edit.undo", json!({})).unwrap();
    assert_eq!(sh(&a), (50, 5));
    // Writing past the end grows the grid (a paste or fill that runs over it).
    a.execute("cell.set", json!({"cell": "H60", "input": "x"})).unwrap();
    assert_eq!(sh(&a), (60, 8));
    a.sync_log = Some(Vec::new());
    let mut c = copy_of(&a);
    a.execute("sheet.addRows", json!({"count": 5})).unwrap();
    replay(&mut a, &mut c);
    assert_eq!(sh(&c), (65, 8));
}

/// A file from Excel keeps Excel's full grid; deleting rows that reach its end makes it sized.
#[test]
fn excels_full_grid_becomes_sized_when_a_delete_reaches_its_end() {
    let mut s = session();
    let mut wb0 = (*wb(&s)).clone();
    let first = Arc::make_mut(&mut wb0.sheets[0]);
    first.grid_rows = None;
    first.grid_cols = None;
    set_workbook(&mut s, wb0);
    let size = |s: &Session| wb(s).active().map(|sh| (sh.grid_rows, sh.grid_cols)).unwrap();
    s.execute("home.deleteRows", json!({"rows": "5:9"})).unwrap();
    assert_eq!(size(&s), (None, None), "a delete in the middle keeps the full grid");
    s.execute("home.deleteRows", json!({"rows": "101:1048576"})).unwrap();
    assert_eq!(size(&s), (Some(100), None));
}

/// Review of PR #69, 1: a change that only resizes the grid is part of its fingerprint, so a
/// tab whose replay sized it differently is caught.
#[test]
fn a_resize_alone_changes_the_fingerprint() {
    let mut a = session();
    let before = wb(&a);
    a.execute("sheet.addRows", json!({"count": 10})).unwrap();
    let after = wb(&a);
    let mut other = (*after).clone();
    Arc::make_mut(&mut other.sheets[0]).grid_rows = Some(1005);
    assert_ne!(change_fingerprint(&before, &after), change_fingerprint(&before, &other));
    assert_ne!(change_fingerprint(&before, &after), change_fingerprint(&before, &before));
}

/// Review of PR #69, 2: protocol 9 carries grid sizes; a tab on protocol 8 must reload rather
/// than drop them.
#[test]
fn the_protocol_says_grid_sizes_travel() {
    const _: () = assert!(PROTOCOL >= 10);
    let hello: ToServer = serde_json::from_str(r#"{"t":"hello","c":{"file":"f","build":"old","client":"t","protocol":8}}"#).unwrap();
    assert!(matches!(hello, ToServer::Hello { protocol: 8, .. }), "an old tab's hello still reads, so the server can tell it to reload");
}

/// Review of PR #69, 3: a sheet that arrives with a grid too small for what it holds (another
/// tab's state, the server's copy) grows to show everything; a broken size is brought into range.
#[test]
fn an_arriving_sheet_never_hides_data() {
    let mut a = session();
    a.execute("cell.set", json!({"cell": "C60", "input": "below"})).unwrap();
    let before = wb(&a);
    let mut small = (*before).clone();
    Arc::make_mut(&mut small.sheets[0]).grid_rows = Some(1);
    let patch = make_patch(&before, &small);
    let got = apply_patch(&before, &patch).unwrap();
    assert_eq!(got.sheets[0].row_count(), 60, "the state patch can't hide C60");
    let mut broken = (*before).clone();
    let sh = Arc::make_mut(&mut broken.sheets[0]);
    sh.grid_rows = Some(0);
    sh.grid_cols = Some(u32::MAX);
    let back = workbook_from_json(&workbook_json(&broken), None).unwrap();
    assert_eq!((back.sheets[0].grid_rows, back.sheets[0].grid_cols), (Some(60), Some(gridcraft_engine::core::MAX_COLS)));
}

/// Review of PR #69, 4: what a formula spills past the end grows the grid (Google shows #REF!
/// there; growing keeps one rule: a sheet's size never hides what it holds), the same in a replay.
#[test]
fn a_spill_past_the_end_grows_the_grid() {
    let mut a = session();
    let mut b = copy_of(&a);
    a.execute("cell.set", json!({"cell": "A1", "input": "=SEQUENCE(2000)"})).unwrap();
    assert_eq!(wb(&a).sheets[0].row_count(), 2000);
    replay(&mut a, &mut b);
    assert_eq!(wb(&b).sheets[0].row_count(), 2000);
}

/// A new spreadsheet goes to the server as it was before the first edit, and the edits follow as
/// changes (so the server can undo them).
#[test]
fn a_new_file_is_uploaded_as_it_was_before_its_first_edits() {
    let mut s = session();
    let doc = s.active().unwrap().uid;
    let blank = wb(&s);
    assert!(new_file_plan(s.sync_log.as_ref().unwrap(), doc).is_none(), "nothing done yet");
    s.execute("cell.set", json!({"cell": "A1", "input": "first"})).unwrap();
    s.execute("cell.set", json!({"cell": "A2", "input": "=SUM(1,2)"})).unwrap();
    let (base, steps) = new_file_plan(s.sync_log.as_ref().unwrap(), doc).unwrap();
    assert!(Arc::ptr_eq(&base, &blank));
    assert_eq!(steps.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["cell.set", "cell.set"]);
    assert!(new_file_plan(s.sync_log.as_ref().unwrap(), doc + 1).is_none(), "another document's steps don't count");
    // Asked again (the upload failed and is tried again), the answer is the same.
    s.sync_log = Some(steps);
    assert!(Arc::ptr_eq(&new_file_plan(s.sync_log.as_ref().unwrap(), doc).unwrap().0, &blank));
    // With an undo among them the steps travel as one finished state.
    s.execute("edit.undo", json!({})).unwrap();
    let (base, steps) = new_file_plan(s.sync_log.as_ref().unwrap(), doc).unwrap();
    assert!(Arc::ptr_eq(&base, &blank));
    assert_eq!(steps.len(), 1);
    assert!(!replayable(&steps[0].id));
    assert!(Arc::ptr_eq(&steps[0].after, &wb(&s)));
    // Everything undone: the blank file, and nothing to send.
    s.execute("edit.undo", json!({})).unwrap();
    let (base, steps) = new_file_plan(s.sync_log.as_ref().unwrap(), doc).unwrap();
    assert!(Arc::ptr_eq(&base, &blank) && steps.is_empty());
}

/// IMPORTRANGE (protocol 10): the imports a workbook holds count in its fingerprint, a change
/// names the cells where it wrote the formula, and imports survive a workbook being put back.
#[test]
fn imports_are_fingerprinted_named_and_kept() {
    use gridcraft_engine::core::{CellError, CellRef, Value};
    let at = |s: &Session, cell: &str| s.active().unwrap().wb.sheets[0].value(CellRef::parse(cell).unwrap());
    let mut a = session();
    let (before, after) = step(&mut a, "cell.set", json!({"cell": "B2", "input": "=IMPORTRANGE(\"abc\",\"A1:B2\")"}));
    assert_eq!(importrange_written(&before, &after), vec!["Sheet1!B2".to_string()]);
    // A change somewhere else writes no IMPORTRANGE formula, though one is in the sheet.
    let (before, after) = step(&mut a, "cell.set", json!({"cell": "H9", "input": "7"}));
    assert!(importrange_written(&before, &after).is_empty());

    let (wanted, forgot) = wanted_imports(&mut a);
    assert!(!forgot);
    assert_eq!(wanted, vec![WantedImport { source: "abc".into(), range: "A1:B2".into(), cells: vec!["Sheet1!B2".into()], ready: false }]);

    let waiting = wb(&a);
    assert_eq!(set_import(&mut a, "abc", "A1:B2", &Ok(json!([[1, "x"], [true, null]]))), Ok(true));
    assert_eq!(at(&a, "C2"), Value::text("x"), "the snapshot spills from the formula's cell");
    assert!(wanted_imports(&mut a).0[0].ready);
    let ready = wb(&a);
    assert_ne!(fingerprint(&waiting), fingerprint(&ready), "the fingerprint covers the imports");
    assert!(importrange_written(&waiting, &ready).is_empty(), "a result that moved is not a formula written");

    // An earlier workbook comes back (undo): it gets the imports the file has now.
    restore_workbook(&mut a, &waiting);
    assert!(keep_imports(&mut a, &ready));
    assert_eq!(at(&a, "C2"), Value::text("x"));
    assert_eq!(fingerprint(&wb(&a)), fingerprint(&ready));
    assert!(!keep_imports(&mut a, &ready));

    // An error instead of values, by name; then the formula goes and its import is forgotten.
    assert_eq!(set_import(&mut a, "abc", "A1:B2", &Err("notFound".into())), Ok(true));
    assert_eq!(at(&a, "B2"), Value::Error(CellError::Ref));
    a.execute("cell.set", json!({"cell": "B2", "input": ""})).unwrap();
    assert_eq!(wanted_imports(&mut a), (Vec::new(), true));
    assert!(wb(&a).imports.is_empty());
}

/// IMPORTRANGE snapshots go into StarSheets' section of the .xlsx and come back on opening
/// (the live room closed in between): the formula and its dependents show the values again,
/// with nothing fetched, and both readers of the file (server, tab) get the same fingerprint.
#[test]
fn imports_survive_saving_and_opening_the_file() {
    use gridcraft_engine::core::{CellRef, Value};
    let at = |s: &Session, cell: &str| s.active().unwrap().wb.sheets[0].value(CellRef::parse(cell).unwrap());
    let mut a = session();
    a.execute("cell.set", json!({"cell": "B2", "input": "=IMPORTRANGE(\"abc\",\"A1:B2\")"})).unwrap();
    a.execute("cell.set", json!({"cell": "E1", "input": "=B2+10"})).unwrap();
    assert_eq!(set_import(&mut a, "abc", "A1:B2", &Ok(json!([[1, "x"], [true, null]]))), Ok(true));
    assert_eq!(set_import(&mut a, "gone", "A1", &Err("notFound".into())), Ok(true));
    assert_eq!(at(&a, "E1"), Value::Number(11.0));
    let mut out = (*wb(&a)).clone();
    out.host_data = Some("{\"v\":1,\"dv\":[]}".into());
    into_host(&mut out);
    let bytes = gridcraft_engine::io::save_bytes(&out, "t.xlsx").unwrap();
    let open = |bytes: &[u8]| {
        let mut s = Session::new();
        let b64 = gridcraft_engine::io::base64_encode(bytes);
        s.execute("file.open", json!({"name": "t.xlsx", "base64": b64})).unwrap();
        s
    };
    // Opened without the section read: what the room did before E2.
    let plain = open(&bytes);
    assert!(matches!(at(&plain, "E1"), Value::Error(_)));
    let mut b = open(&bytes);
    from_host_recalc(&mut b);
    assert_eq!(at(&b, "C2"), Value::text("x"));
    assert_eq!(at(&b, "E1"), Value::Number(11.0), "dependents are recalculated");
    assert_eq!(wb(&b).imports, wb(&a).imports);
    let host: Json = serde_json::from_str(wb(&b).host_data.as_deref().unwrap()).unwrap();
    assert_eq!(host, json!({"v": 1, "dv": []}), "the list leaves the section while open, other parts stay");
    let mut c = open(&bytes);
    from_host_recalc(&mut c);
    assert_eq!(fingerprint(&wb(&b)), fingerprint(&wb(&c)));
    // Saving again without imports takes the list out of the section.
    let mut none = (*wb(&b)).clone();
    none.imports = Default::default();
    none.host_data = None;
    let mut with = none.clone();
    with.host_data = Some(json!({"v": 1, "imports": []}).to_string());
    into_host(&mut with);
    assert_eq!(with.host_data, None);
}

/// A slow sheet's open: the file was calculated in full on reading, then calculated in full a
/// second time only to fill its few IMPORTRANGE cells (1.6 s of a 6 s open). The imports coming
/// back recalculate those cells and what reads them, nothing else. Same shape as the slow file:
/// a sheet of style-only empty cells A1:AJ50500, eight imports, ~2k TODAY formulas.
#[test]
fn imports_coming_back_recalculate_only_their_cells() {
    use gridcraft_engine::core::{CellRef, Value};
    use gridcraft_engine::model::{Sheet, Style};
    let at = |s: &Session, cell: &str| s.active().unwrap().wb.sheets[0].value(CellRef::parse(cell).unwrap());
    let mut a = session();
    for i in 0..8 {
        a.execute("cell.set", json!({"cell": format!("B{}", i * 3 + 1), "input": format!("=IMPORTRANGE(\"src{i}\",\"A1\")")})).unwrap();
    }
    a.execute("cell.set", json!({"cell": "E1", "input": "=B1+10"})).unwrap();
    for r in 1..=2000 {
        a.execute("cell.set", json!({"cell": format!("G{r}"), "input": "=TODAY()+1"})).unwrap();
    }
    a.execute("cell.set", json!({"cell": "H1", "input": "=1+1"})).unwrap();
    {
        let d = a.active_mut().unwrap();
        let wb = Arc::make_mut(&mut d.wb);
        let mut st = Style::default();
        st.font.bold = true;
        let id = wb.styles.intern(st);
        let mut big = Sheet::new("Styled");
        for row in 0..50_500 {
            for col in 0..36 {
                big.set_style(CellRef::new(row, col), id);
            }
        }
        wb.sheets.push(Arc::new(big));
    }
    for i in 0..8 {
        assert_eq!(set_import(&mut a, &format!("src{i}"), "A1", &Ok(json!([[i + 1]]))), Ok(true));
    }
    let mut out = (*wb(&a)).clone();
    into_host(&mut out);
    let bytes = gridcraft_engine::io::save_bytes(&out, "t.xlsx").unwrap();
    let mut b = Session::new();
    b.execute("file.open", json!({"name": "t.xlsx", "base64": gridcraft_engine::io::base64_encode(&bytes)})).unwrap();
    assert!(matches!(at(&b, "E1"), Value::Error(_)), "opened without the imports");
    // Marks: H1 reads no import, so a full recalculation would overwrite its mark and a partial
    // one must not. TODAY cells are always recalculated (volatile), so theirs are overwritten.
    {
        let d = b.active_mut().unwrap();
        let sheet = Arc::make_mut(&mut d.wb).sheet_mut(0).unwrap();
        for c in ["G1", "G2000", "H1"] {
            sheet.cells.get_mut(CellRef::parse(c).unwrap()).unwrap().value = Value::text("untouched");
        }
    }
    from_host_recalc(&mut b);
    assert_eq!(at(&b, "B1"), Value::Number(1.0));
    assert_eq!(at(&b, "B22"), Value::Number(8.0));
    assert_eq!(at(&b, "E1"), Value::Number(11.0), "dependents are recalculated");
    for c in ["G1", "G2000"] {
        assert!(matches!(at(&b, c), Value::Number(_)), "{c} is volatile: always recalculated");
    }
    assert_eq!(at(&b, "H1"), Value::text("untouched"), "H1 reads no import: not recalculated");
    // Fewer evaluations than the full pass it replaces (volatile cells and spill re-passes count in both).
    let mut c = Session::new();
    c.execute("file.open", json!({"name": "t.xlsx", "base64": gridcraft_engine::io::base64_encode(&bytes)})).unwrap();
    let full = {
        let d = c.active_mut().unwrap();
        assert!(from_host(Arc::make_mut(&mut d.wb)));
        let (wb, calc) = (&mut d.wb, &mut d.calc);
        calc.recalc_all(Arc::make_mut(wb));
        calc.last_recalc_cells
    };
    let partial = b.active().unwrap().calc.last_recalc_cells;
    assert!(partial < full, "{partial} evaluations, a full recalculation makes {full}");
}

/// Manual calculation mode: Calc::cells_changed evaluates only the cells it is given there, so the
/// imports' dependents need the full pass the open always did, or they keep their #REF!.
#[test]
fn imports_in_manual_mode_still_fill_their_dependents() {
    use gridcraft_engine::core::{CellRef, Value};
    use gridcraft_engine::model::CalcMode;
    let mut a = session();
    let set = |a: &mut Session, sheet: &str, cell: &str, input: &str| {
        a.execute("cell.set", json!({"sheet": sheet, "cell": cell, "input": input})).unwrap();
    };
    a.execute("home.insertSheet", json!({"name": "Two"})).unwrap();
    set(&mut a, "Sheet1", "B1", "=IMPORTRANGE(\"src\",\"A1:B2\")");
    set(&mut a, "Sheet1", "E1", "=B1+C1*0+1");
    set(&mut a, "Two", "A1", "=Sheet1!B1*2");
    assert_eq!(set_import(&mut a, "src", "A1:B2", &Ok(json!([[5, 3], [7, null]]))), Ok(true));
    let mut out = (*wb(&a)).clone();
    out.calc.mode = CalcMode::Manual;
    into_host(&mut out);
    let bytes = gridcraft_engine::io::save_bytes(&out, "t.xlsx").unwrap();
    let mut b = Session::new();
    b.execute("file.open", json!({"name": "t.xlsx", "base64": gridcraft_engine::io::base64_encode(&bytes)})).unwrap();
    assert_eq!(wb(&b).calc.mode, CalcMode::Manual, "the file keeps its manual mode");
    from_host_recalc(&mut b);
    let at = |s: &Session, sheet: &str, c: &str| {
        let wb = &s.active().unwrap().wb;
        wb.sheets[wb.sheet_index(sheet).unwrap()].value(CellRef::parse(c).unwrap())
    };
    assert_eq!(at(&b, "Sheet1", "B1"), Value::Number(5.0));
    assert_eq!(at(&b, "Sheet1", "E1"), Value::Number(6.0), "a dependent on the same sheet");
    assert_eq!(at(&b, "Two", "A1"), Value::Number(10.0), "a dependent on another sheet");
}

/// The partial recalculation on opening gives what a full one does, for every way a cell can read
/// an import: on another sheet, through a defined name, through INDIRECT, a chain of two, and a
/// TODAY formula reading it. Server and tab both open this way, so their fingerprints agree too.
#[test]
fn imports_partial_recalc_matches_a_full_one() {
    use gridcraft_engine::core::{CellRef, Value};
    let mut a = session();
    let set = |a: &mut Session, sheet: &str, cell: &str, input: &str| {
        a.execute("cell.set", json!({"sheet": sheet, "cell": cell, "input": input})).unwrap();
    };
    a.execute("home.insertSheet", json!({"name": "Two"})).unwrap();
    set(&mut a, "Sheet1", "B1", "=IMPORTRANGE(\"src\",\"A1:B2\")");
    set(&mut a, "Sheet1", "E1", "=B1+C1*0+1");
    set(&mut a, "Two", "A1", "=Sheet1!B1*2");
    set(&mut a, "Two", "A2", "=A1+Sheet1!E1");
    a.execute("formulas.defineName", json!({"name": "imp", "refersTo": "=Sheet1!$B$1:$B$2"})).unwrap();
    set(&mut a, "Two", "B1", "=SUM(imp)");
    set(&mut a, "Two", "C1", "=INDIRECT(\"Sheet1!B1\")+100");
    set(&mut a, "Two", "D1", "=TODAY()+Sheet1!B1");
    set(&mut a, "Sheet1", "H1", "=1+1");
    assert_eq!(set_import(&mut a, "src", "A1:B2", &Ok(json!([[5, 3], [7, null]]))), Ok(true));
    let mut out = (*wb(&a)).clone();
    into_host(&mut out);
    let bytes = gridcraft_engine::io::save_bytes(&out, "t.xlsx").unwrap();
    let open = || {
        let mut s = Session::new();
        s.execute("file.open", json!({"name": "t.xlsx", "base64": gridcraft_engine::io::base64_encode(&bytes)})).unwrap();
        s
    };
    let mut partial = open();
    from_host_recalc(&mut partial);
    let mut full = open();
    {
        let d = full.active_mut().unwrap();
        assert!(from_host(Arc::make_mut(&mut d.wb)));
        let (wb, calc) = (&mut d.wb, &mut d.calc);
        calc.recalc_all(Arc::make_mut(wb));
    }
    let two = |s: &Session, c: &str| {
        let wb = &s.active().unwrap().wb;
        wb.sheets[wb.sheet_index("Two").unwrap()].value(CellRef::parse(c).unwrap())
    };
    assert_eq!(two(&partial, "A1"), Value::Number(10.0), "another sheet reads the import");
    assert_eq!(two(&partial, "A2"), Value::Number(16.0), "a chain across sheets");
    assert_eq!(two(&partial, "B1"), Value::Number(12.0), "a defined name");
    assert_eq!(two(&partial, "C1"), Value::Number(105.0), "INDIRECT");
    for c in ["A1", "A2", "B1", "C1", "D1"] {
        assert_eq!(two(&partial, c), two(&full, c), "Two!{c} as a full recalculation gives it");
    }
    assert_eq!(fingerprint(&wb(&partial)), fingerprint(&wb(&full)));
}

/// A section from an edited copy may hold anything: bad keys, oversized snapshots and more
/// than 50 imports are left out, the rest comes back.
#[test]
fn imports_from_an_edited_section_are_checked() {
    let mut list = vec![
        json!({"source": "ok", "range": "A1", "state": {"error": "notFound"}}),
        json!({"source": "bad", "range": "not a range", "state": {"error": "notFound"}}),
        json!({"source": "", "range": "A1", "state": {"error": "notFound"}}),
        json!({"nonsense": true}),
    ];
    for i in 0..80 {
        list.push(json!({"source": format!("f{i}"), "range": "A1", "state": {"error": "notFound"}}));
    }
    let mut wb = (*wb(&session())).clone();
    wb.host_data = Some(json!({"v": 1, "imports": list}).to_string());
    assert!(from_host(&mut wb));
    assert!(wb.imports.len() <= gridcraft_engine::model::IMPORT_MAX_COUNT);
    assert!(wb.imports.iter().any(|i| i.key.source == "ok"));
    assert!(!wb.imports.iter().any(|i| i.key.source.is_empty() || i.key.source == "bad"));
    assert_eq!(wb.host_data, None);
}

// ---------------------------------------------------------------- r897 differential: partial pass == full pass (permanent guard)

/// Opens `bytes` twice: (a) the PR's partial recalculation, (b) the old full pass. Same fixed
/// clock for both. Returns (partial, full).
fn r897_open_both(bytes: &[u8]) -> (Session, Session) {
    let open = || {
        let mut s = Session::new();
        s.execute("file.open", json!({"name": "t.xlsx", "base64": gridcraft_engine::io::base64_encode(bytes)})).unwrap();
        s.active_mut().unwrap().calc.fixed_now = Some(46_000.5);
        s
    };
    let mut p = open();
    from_host_recalc(&mut p);
    let mut f = open();
    {
        let d = f.active_mut().unwrap();
        if from_host(Arc::make_mut(&mut d.wb)) {
            let (wb, calc) = (&mut d.wb, &mut d.calc);
            calc.recalc_all(Arc::make_mut(wb));
        }
    }
    (p, f)
}

/// Every stored value, spill, spill range, circular list, CF look and DV verdict equal.
fn r897_compare(tag: &str, p: &mut Session, f: &mut Session, dv_cells: &[(&str, &str)]) -> Vec<String> {
    use gridcraft_engine::core::CellRef;
    let mut bad = Vec::new();
    let (pw, fw) = (wb(&*p), wb(&*f));
    assert_eq!(pw.sheets.len(), fw.sheets.len());
    let mut cf_p = gridcraft_engine::cf::CfCache::new();
    let mut cf_f = gridcraft_engine::cf::CfCache::new();
    for i in 0..pw.sheets.len() {
        let (ps, fs) = (&pw.sheets[i], &fw.sheets[i]);
        let pc: std::collections::BTreeMap<_, _> = ps.cells.iter().map(|(c, x)| (c, x.value.clone())).collect();
        let fc: std::collections::BTreeMap<_, _> = fs.cells.iter().map(|(c, x)| (c, x.value.clone())).collect();
        for (c, v) in &fc {
            if pc.get(c) != Some(v) {
                bad.push(format!("{tag} {}!{c:?} partial {:?} full {v:?}", ps.name, pc.get(c)));
            }
        }
        for c in pc.keys() {
            if !fc.contains_key(c) {
                bad.push(format!("{tag} {}!{c:?} only in partial", ps.name));
            }
        }
        if ps.spill != fs.spill {
            bad.push(format!("{tag} {} spill partial {:?} full {:?}", ps.name, ps.spill, fs.spill));
        }
        if ps.spill_ranges != fs.spill_ranges {
            bad.push(format!("{tag} {} spill_ranges partial {:?} full {:?}", ps.name, ps.spill_ranges, fs.spill_ranges));
        }
        for r in 0..30 {
            for col in 0..12 {
                let c = CellRef::new(r, col);
                if ps.value(c) != fs.value(c) {
                    bad.push(format!("{tag} {}!{c:?} shown partial {:?} full {:?}", ps.name, ps.value(c), fs.value(c)));
                }
                let (a, b) = (cf_p.look(&pw, i, c), cf_f.look(&fw, i, c));
                if a != b {
                    bad.push(format!("{tag} {}!{c:?} CF partial {a:?} full {b:?}", ps.name));
                }
            }
        }
    }
    let mut pcirc = p.active().unwrap().calc.circular.clone();
    let mut fcirc = f.active().unwrap().calc.circular.clone();
    pcirc.sort();
    fcirc.sort();
    if pcirc != fcirc {
        bad.push(format!("{tag} circular partial {pcirc:?} full {fcirc:?}"));
    }
    for (cell, input) in dv_cells {
        let q = json!({"cell": cell, "input": input});
        let a = p.execute("data.validate", q.clone()).map(|v| v.to_string()).unwrap_or_else(|e| e.to_string());
        let b = f.execute("data.validate", q).map(|v| v.to_string()).unwrap_or_else(|e| e.to_string());
        if a != b {
            bad.push(format!("{tag} DV {cell} {input}: partial {a} full {b}"));
        }
    }
    bad
}

fn r897_save(a: &Session, edit: impl FnOnce(&mut Workbook)) -> Vec<u8> {
    let mut out = (*wb(a)).clone();
    edit(&mut out);
    into_host(&mut out);
    gridcraft_engine::io::save_bytes(&out, "t.xlsx").unwrap()
}

fn r897_set(a: &mut Session, sheet: &str, cell: &str, input: &str) {
    a.execute("cell.set", json!({"sheet": sheet, "cell": cell, "input": input})).unwrap_or_else(|e| panic!("{sheet}!{cell} {input}: {e}"));
}

/// The fixed scenario: every reference kind the review brief names, reading the imports.
fn r897_fixed(a: &mut Session) {
    a.execute("home.insertSheet", json!({"name": "Two"})).unwrap();
    a.execute("home.insertSheet", json!({"name": "Three"})).unwrap();
    let s = |a: &mut Session, sh: &str, c: &str, i: &str| r897_set(a, sh, c, i);
    s(a, "Sheet1", "B1", "=IMPORTRANGE(\"src\",\"A1:B2\")");
    s(a, "Sheet1", "B5", "=IFERROR(IMPORTRANGE(\"src2\",\"A1:C1\"),\"none\")");
    s(a, "Sheet1", "B8", "=IMPORTRANGE(\"bad\",\"A1\")");
    s(a, "Sheet1", "E1", "=B1+C1*0+1");
    s(a, "Sheet1", "E2", "=COUNTA(B1:C2)");
    s(a, "Sheet1", "E3", "=SUM(B1#)");
    s(a, "Sheet1", "E4", "=ROWS(B5#)+COLUMNS(B5#)");
    s(a, "Sheet1", "E5", "=OFFSET(B1,1,1)+1");
    s(a, "Sheet1", "E6", "=INDIRECT(\"C\"&1)*3");
    s(a, "Sheet1", "E7", "=SEQUENCE(2,2)+B1");
    s(a, "Sheet1", "E10", "=NOW()+B1");
    s(a, "Sheet1", "E11", "=TODAY()+C2");
    s(a, "Sheet1", "E12", "=IFERROR(B8,\"err\")");
    s(a, "Sheet1", "E13", "=ISERROR(B8)");
    s(a, "Sheet1", "E14", "=LET(x,B1,x*x)");
    s(a, "Sheet1", "E15", "=SUM(Sheet1:Three!B1)");
    s(a, "Sheet1", "E16", "=XLOOKUP(7,B1:B2,C1:C2,\"no\")");
    s(a, "Sheet1", "E17", "=FILTER(B1:C2,B1:B2>5,\"none\")");
    s(a, "Sheet1", "H1", "=1+1");
    s(a, "Sheet1", "H2", "=RAND()*0+H1");
    a.execute("formulas.defineName", json!({"name": "imp", "refersTo": "=Sheet1!$B$1:$C$2"})).unwrap();
    a.execute("formulas.defineName", json!({"name": "one", "refersTo": "=Sheet1!$H$1"})).unwrap();
    s(a, "Two", "A1", "=SUM(imp)");
    s(a, "Two", "A2", "=Sheet1!E1*2");
    s(a, "Two", "A3", "=A2+Sheet1!E3");
    s(a, "Two", "A4", "=one*10");
    s(a, "Two", "A5", "=INDEX(imp,2,1)");
    s(a, "Two", "A6", "=Sheet1!E7#");
    s(a, "Two", "C1", "=SUM(Sheet1!B:B)");
    s(a, "Three", "B1", "=Two!A1+1");
    s(a, "Three", "A1", "=MMULT(Sheet1!B1:C2,{1;1})");
    // A CSE array formula reading the import.
    let _ = a.execute("cell.set", json!({"sheet": "Three", "cell": "D1:E2", "input": "=Sheet1!B1:C2*2", "array": true}));
    // Conditional format and data validation formulas reading the import.
    a.execute(
        "home.conditionalFormat",
        json!({"range": "Sheet1!E1:E17", "rule": {"type": "expression", "formula": "=E1>Sheet1!$B$1", "preset": "lightRedFill"}}),
    )
    .unwrap();
    a.execute(
        "home.conditionalFormat",
        json!({"range": "Sheet1!B1:C2", "rule": {"type": "colorScale", "colors": ["#63BE7B", "#FFEB84", "#F8696B"]}}),
    )
    .unwrap();
    a.execute("data.validation", json!({"range": "Sheet1!J1:J5", "type": "custom", "formula1": "=J1<Sheet1!$B$1"})).unwrap();
    a.execute("data.validation", json!({"range": "Sheet1!K1", "type": "list", "formula1": "=Sheet1!$B$1:$B$2"})).unwrap();
    assert_eq!(set_import(a, "src", "A1:B2", &Ok(json!([[5, 3], [7, "t"]]))), Ok(true));
    assert_eq!(set_import(a, "src2", "A1:C1", &Ok(json!([[1, 2, 3]]))), Ok(true));
    let _ = set_import(a, "bad", "A1", &Err("notFound".into()));
}

const R897_DV: &[(&str, &str)] = &[("Sheet1!J1", "4"), ("Sheet1!J2", "6"), ("Sheet1!K1", "5"), ("Sheet1!K1", "8")];

#[test]
fn r897_partial_equals_full_fixed_scenarios() {
    let mut all = Vec::new();
    for (tag, mode) in [("auto", 0), ("manual", 1), ("iterative", 2)] {
        let mut a = session();
        r897_fixed(&mut a);
        // Loops: one through an import, one that never reads one.
        r897_set(&mut a, "Sheet1", "G1", "=B1+G2");
        r897_set(&mut a, "Sheet1", "G2", "=G1*0.5");
        r897_set(&mut a, "Sheet1", "G4", "=G5/2+1");
        r897_set(&mut a, "Sheet1", "G5", "=G4");
        let bytes = r897_save(&a, |w| match mode {
            1 => w.calc.mode = gridcraft_engine::model::CalcMode::Manual,
            2 => {
                w.calc.iterative = true;
                w.calc.max_iterations = 100;
                w.calc.max_change = 0.000001;
            }
            _ => {}
        });
        let (mut p, mut f) = r897_open_both(&bytes);
        all.extend(r897_compare(tag, &mut p, &mut f, R897_DV));
    }
    assert!(all.is_empty(), "{} mismatches:\n{}", all.len(), all.join("\n"));
}

/// A counter loop (never converges) is the one place a second full pass changes values: report.
#[test]
fn r897_iterative_counter_loop() {
    let mut a = session();
    r897_fixed(&mut a);
    r897_set(&mut a, "Sheet1", "G7", "=G7+1");
    r897_set(&mut a, "Sheet1", "G8", "=G8+B1");
    let bytes = r897_save(&a, |w| {
        w.calc.iterative = true;
        w.calc.max_iterations = 10;
    });
    let (mut p, mut f) = r897_open_both(&bytes);
    let bad = r897_compare("counter", &mut p, &mut f, &[]);
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}

/// Spill conflicts with the import's spill area.
#[test]
fn r897_partial_equals_full_spill_conflicts() {
    let mut all = Vec::new();
    for v in 0..4 {
        let mut a = session();
        r897_set(&mut a, "Sheet1", "B1", "=IMPORTRANGE(\"src\",\"A1:B2\")");
        match v {
            0 => r897_set(&mut a, "Sheet1", "A2", "=SEQUENCE(1,3)"),
            1 => r897_set(&mut a, "Sheet1", "C2", "block"),
            2 => r897_set(&mut a, "Sheet1", "C1", "=SEQUENCE(2,1)*10"),
            _ => {
                r897_set(&mut a, "Sheet1", "A1", "=SEQUENCE(1,3)");
                r897_set(&mut a, "Sheet1", "B3", "=IMPORTRANGE(\"src\",\"A1:B2\")");
            }
        }
        r897_set(&mut a, "Sheet1", "F1", "=COUNTA(A1:D4)");
        r897_set(&mut a, "Sheet1", "F2", "=IFERROR(SUM(B1#),-1)");
        r897_set(&mut a, "Sheet1", "F3", "=C2");
        let _ = set_import(&mut a, "src", "A1:B2", &Ok(json!([[1, 2], [3, 4]])));
        let bytes = r897_save(&a, |_| {});
        let (mut p, mut f) = r897_open_both(&bytes);
        all.extend(r897_compare(&format!("spill{v}"), &mut p, &mut f, &[]));
    }
    assert!(all.is_empty(), "{} mismatches:\n{}", all.len(), all.join("\n"));
}

/// Random workbooks: 3 sheets, formulas reading imports, each other (any direction, so loops
/// happen), names, INDIRECT/OFFSET, volatile; iteration on and off.
#[test]
fn r897_partial_equals_full_random() {
    let mut all = Vec::new();
    let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut rnd = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let sheets = ["Sheet1", "Two", "Three"];
    for round in 0..80 {
        // Rounds 40+: single-cell imports, the case the partial pass keeps (a spilling import
        // always takes the full pass).
        let scalar = round >= 40;
        let (r1, r2) = if scalar { ("A1", "A1") } else { ("A1:B3", "A1:A2") };
        let mut a = session();
        a.execute("home.insertSheet", json!({"name": "Two"})).unwrap();
        a.execute("home.insertSheet", json!({"name": "Three"})).unwrap();
        r897_set(&mut a, "Sheet1", "A1", &format!("=IMPORTRANGE(\"s1\",\"{r1}\")"));
        r897_set(&mut a, "Two", "D5", &format!("=IMPORTRANGE(\"s2\",\"{r2}\")"));
        a.execute("formulas.defineName", json!({"name": "nm", "refersTo": "=Sheet1!$A$1:$B$3"})).unwrap();
        let cell = |r: u64, c: u64| format!("{}{}", (b'A' + c as u8) as char, r + 1);
        for _ in 0..60 {
            let sh = sheets[rnd(3) as usize];
            let (r, c) = (rnd(12), rnd(8));
            let at = cell(r, c);
            if (sh == "Sheet1" && r < 3 && c < 2) || (sh == "Two" && (r == 4 || r == 5) && c == 3) || (sh == "Sheet1" && at == "A1") {
                continue;
            }
            let other = sheets[rnd(3) as usize];
            let x = format!("{other}!{}", cell(rnd(12), rnd(8)));
            let y = cell(rnd(12), rnd(8));
            let f = match rnd(12) {
                0 => format!("={x}+1"),
                1 => format!("=SUM({other}!A1:C6)+{y}"),
                2 => format!("=INDIRECT(\"{x}\")*2"),
                3 => format!("=OFFSET({y},1,0)+0"),
                4 => "=SUM(nm)".to_string(),
                5 => format!("=TODAY()*0+{y}"),
                6 => format!("=IFERROR({x},0)+IFERROR({y},0)"),
                7 => format!("=SEQUENCE(2,1)+IFERROR({y},0)"),
                8 => format!("=COUNTA({other}!A1:B3)"),
                9 => format!("={}", rnd(100)),
                10 => format!("=IFERROR(Sheet1!A1#,0)*0+{}", rnd(5)),
                _ => format!("=IFERROR({x},1)*IFERROR({y},1)"),
            };
            r897_set(&mut a, sh, &at, &f);
        }
        if scalar {
            let _ = set_import(&mut a, "s1", r1, &Ok(json!([[4]])));
            let _ = set_import(&mut a, "s2", r2, &Ok(json!([["x"]])));
        } else {
            let _ = set_import(&mut a, "s1", r1, &Ok(json!([[1, 2], [3, "x"], [5, 6]])));
            let _ = set_import(&mut a, "s2", r2, &Ok(json!([[9], [10]])));
        }
        let iterative = round % 2 == 1;
        let bytes = r897_save(&a, |w| {
            if iterative {
                w.calc.iterative = true;
            }
        });
        let (mut p, mut f) = r897_open_both(&bytes);
        all.extend(r897_compare(&format!("rnd{round}{}", if iterative { "i" } else { "" }), &mut p, &mut f, &[]));
    }
    assert!(all.is_empty(), "{} mismatches:\n{}", all.len(), all.join("\n"));
}

/// Single-cell imports (the partial pass runs): dynamic arrays and volatile functions reading
/// them, spills next to the import cell, a CF and DV reading it.
#[test]
fn r897_partial_equals_full_scalar_imports() {
    let mut all = Vec::new();
    for (tag, ok) in [("value", true), ("error", false)] {
        let mut a = session();
        a.execute("home.insertSheet", json!({"name": "Two"})).unwrap();
        let s = |a: &mut Session, sh: &str, c: &str, i: &str| r897_set(a, sh, c, i);
        s(&mut a, "Sheet1", "B1", "=IMPORTRANGE(\"src\",\"A1\")");
        s(&mut a, "Sheet1", "C1", "=SEQUENCE(IFERROR(B1,1),2)");
        s(&mut a, "Sheet1", "E1", "=SEQUENCE(3,1)*IFERROR(B1,0)+RAND()*0");
        s(&mut a, "Sheet1", "F1", "=IFERROR(B1,0)+NOW()*0");
        s(&mut a, "Sheet1", "F2", "=SUM(C1#)");
        s(&mut a, "Sheet1", "F3", "=COUNTA(E1#)");
        s(&mut a, "Sheet1", "A3", "=SEQUENCE(1,4)");
        s(&mut a, "Sheet1", "G1", "=FILTER(E1#,E1#>1,\"none\")");
        s(&mut a, "Two", "A1", "=Sheet1!C1#");
        s(&mut a, "Two", "D1", "=IFERROR(Sheet1!B1*2,\"e\")");
        a.execute(
            "home.conditionalFormat",
            json!({"range": "Sheet1!C1:D9", "rule": {"type": "expression", "formula": "=C1>Sheet1!$F$1", "preset": "lightRedFill"}}),
        )
        .unwrap();
        a.execute("data.validation", json!({"range": "Sheet1!J1", "type": "custom", "formula1": "=J1<Sheet1!$B$1"})).unwrap();
        let r = if ok { Ok(json!([[3]])) } else { Err("notFound".into()) };
        let _ = set_import(&mut a, "src", "A1", &r);
        let bytes = r897_save(&a, |_| {});
        let (mut p, mut f) = r897_open_both(&bytes);
        all.extend(r897_compare(tag, &mut p, &mut f, &[("Sheet1!J1", "2"), ("Sheet1!J1", "5")]));
    }
    assert!(all.is_empty(), "{} mismatches:\n{}", all.len(), all.join("\n"));
}

/// The fall-backs take the full pass: a cell that reads no import is recalculated too when an
/// import spills, and when iterative calculation is on.
#[test]
fn r897_spilling_import_or_iteration_takes_the_full_pass() {
    use gridcraft_engine::core::{CellRef, Value};
    for (range, data, iterative) in [("A1:B2", json!([[1, 2], [3, 4]]), false), ("A1", json!([[1]]), true)] {
        let mut a = session();
        r897_set(&mut a, "Sheet1", "B1", &format!("=IMPORTRANGE(\"src\",\"{range}\")"));
        r897_set(&mut a, "Sheet1", "H1", "=1+1");
        let _ = set_import(&mut a, "src", range, &Ok(data));
        let bytes = r897_save(&a, |w| w.calc.iterative = iterative);
        let mut b = Session::new();
        b.execute("file.open", json!({"name": "t.xlsx", "base64": gridcraft_engine::io::base64_encode(&bytes)})).unwrap();
        {
            let d = b.active_mut().unwrap();
            let sheet = Arc::make_mut(&mut d.wb).sheet_mut(0).unwrap();
            sheet.cells.get_mut(CellRef::parse("H1").unwrap()).unwrap().value = Value::text("untouched");
        }
        from_host_recalc(&mut b);
        let h1 = b.active().unwrap().wb.sheets[0].value(CellRef::parse("H1").unwrap());
        assert_eq!(h1, Value::Number(2.0), "{range} iterative={iterative}: the full pass ran");
    }
}

/// Card 401: a late Calculate now is dropped without a box; any other late change, and any other
/// reason, is said.
#[test]
fn say_refusal_is_quiet_only_for_a_late_calculate_now() {
    for id in ["formulas.calculateNow", "formulas.calculateSheet"] {
        assert!(gridcraft_engine::find_command(id).is_some(), "{id}");
        assert!(!say_refusal(id, LATE) && !say_refusal(id, LATE_OTHERS));
        assert!(say_refusal(id, "The disk is full."));
    }
    assert!(say_refusal("edit.paste", LATE) && say_refusal("edit.paste", LATE_OTHERS));
}

/// Card 401: what still goes in after an earlier change of the same tab was refused.
#[test]
fn only_adds_is_typing_into_an_empty_cell() {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    s.execute("cell.set", json!({"cell": "A1", "input": "x"})).unwrap();
    s.execute("cell.set", json!({"cell": "A2", "input": "=1+1"})).unwrap();
    s.execute("home.bold", json!({"range": "A3"})).unwrap();
    let wb = s.active().unwrap().wb.clone();
    let cmd = |sheet: usize, id: &str, params: Json| Change::Cmd {
        sheet,
        sel: Selection::default(),
        id: id.into(),
        params,
        locale: InputLocale::default(),
        fp: String::new(),
    };
    for cell in ["B1", "A3"] {
        assert!(only_adds(&wb, &cmd(0, "cell.set", json!({"cell": cell, "input": "t", "array": false, "keepBroken": true})), false), "{cell}");
        assert!(!only_adds(&wb, &cmd(0, "cell.set", json!({"cell": cell, "input": "t"})), true), "{cell}: another place");
    }
    let not = [
        cmd(0, "cell.set", json!({"cell": "A1", "input": "t"})),
        cmd(0, "cell.set", json!({"cell": "A2", "input": "t"})),
        cmd(0, "cell.set", json!({"input": "t"})),
        cmd(0, "cell.set", json!({"cell": "nonsense", "input": "t"})),
        cmd(0, "cell.set", json!({"cell": "B1", "input": "t", "sheet": 0})),
        cmd(0, "cell.set", json!({"cell": "B1", "input": "=A1:A2", "array": true})),
        cmd(9, "cell.set", json!({"cell": "B1", "input": "t"})),
        cmd(0, "range.fill", json!({"input": "t"})),
        cmd(0, "home.deleteRows", json!({"rows": "5:6"})),
        cmd(0, "home.bold", json!({"range": "B1"})),
        Change::State { patch: make_patch(&wb, &wb) },
    ];
    for c in not {
        assert!(!only_adds(&wb, &c, false), "{c:?}");
    }
    for id in ["cell.set", "home.bold", "edit.clearContents", "home.alignCenter", "data.filter", "data.validation", "view.freezePanes"] {
        assert!(!could_move(&cmd(0, id, json!({}))), "{id}");
    }
    for id in [
        "home.insertSheet",
        "home.deleteSheet",
        "sheet.move",
        "home.insertRows",
        "home.deleteCells",
        "range.move",
        "data.sort",
        "home.mergeCells",
        "new.command",
        "",
    ] {
        assert!(could_move(&cmd(0, id, json!({}))), "{id}");
    }
    assert!(!could_move(&state_change("edit.paste", &wb, &wb)));
    assert!(could_move(&state_change("home.insertCopiedCells", &wb, &wb)));
    assert!(could_move(&Change::State { patch: make_patch(&wb, &wb) }), "a tab that doesn't say what made it");
}

/// Card 401: one box for a refused paste and all that went with it.
#[test]
fn refusal_box_is_said_once_and_names_what_followed() {
    assert_eq!(refusal_box(Some("edit.paste"), LATE_OTHERS, false, true).as_deref(), Some(LATE_OTHERS));
    let both = refusal_box(Some("edit.paste"), LATE_OTHERS, true, false).unwrap();
    assert!(both.starts_with(LATE_OTHERS) && both.ends_with("What you did right after it was not done either."), "{both}");
    let some = refusal_box(Some("edit.paste"), LATE_OTHERS, true, true).unwrap();
    assert!(some.ends_with(" Some of what you did right after it was not done either."), "{some}");
    for followed in [false, true] {
        assert_eq!(refusal_box(None, LATE_OTHERS, followed, false), None, "said with the paste");
    }
    // Calculate now says nothing of itself, but what was undone with it is said.
    assert_eq!(refusal_box(Some("formulas.calculateNow"), LATE, false, false), None);
    assert!(refusal_box(Some("formulas.calculateNow"), LATE, true, false).is_some());
}

/// Card 401: a second Calculate now given up with a refused one is no lost work; anything else is.
#[test]
fn is_recalculation_is_only_calculate_now_and_calculate_sheet() {
    assert!(is_recalculation("formulas.calculateNow") && is_recalculation("formulas.calculateSheet"));
    for id in ["formulas.calculationOptions", "edit.paste", "cell.set", ""] {
        assert!(!is_recalculation(id), "{id}");
    }
}

/// Card 401: a cell being typed in when a refusal arrives closes if Enter would type over something
/// the person never saw, or in another place.
#[test]
fn draft_stays_only_where_enter_types_over_nothing_unseen() {
    use gridcraft_engine::{core::Value, model::Cell};
    let (cut, other) = (Cell::value(Value::Text("cut".into())), Cell::value(Value::Text("other".into())));
    let blank = Cell::default();
    for (shown, now, stays) in [
        (None, None, true),
        (None, Some(&blank), true),
        (None, Some(&cut), false),
        (Some(&blank), Some(&cut), false),
        (Some(&other), Some(&cut), false),
        (Some(&cut), Some(&cut), true),
        (Some(&cut), None, true),
    ] {
        assert_eq!(draft_stays(shown, now, false), stays, "{shown:?} -> {now:?}");
        assert!(!draft_stays(shown, now, true), "moved: {shown:?} -> {now:?}");
    }
    // A formula being edited stays open when only its result changed, not when the formula did.
    let result_of = |formula: &str, d1: &str| {
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.execute("cell.set", json!({"cell": "D1", "input": d1})).unwrap();
        s.execute("cell.set", json!({"cell": "A1", "input": formula})).unwrap();
        s.active().unwrap().wb.sheets[0].cell(gridcraft_engine::core::CellRef::parse("A1").unwrap()).unwrap().clone()
    };
    let (one, none) = (result_of("=COUNTA(D1:D9)", "x"), result_of("=COUNTA(D1:D9)", ""));
    assert_ne!(one.value, none.value);
    assert!(draft_stays(Some(&one), Some(&none), false));
    assert!(!draft_stays(Some(&one), Some(&result_of("=COUNTA(D1:D8)", "")), false));
}

/// What the server compares before it trusts an old copy's style numbers and sheet list.
#[test]
fn look_tells_sheet_names_and_the_number_of_every_style() {
    let made = |steps: &[(&str, Json)]| {
        let mut s = session();
        for (id, p) in steps {
            s.execute(id, p.clone()).unwrap();
        }
        look(&wb(&s))
    };
    let (bold, italic) = (("home.bold", json!({"range": "A1"})), ("home.italic", json!({"range": "B1"})));
    let one = made(&[bold.clone(), italic.clone()]);
    assert_eq!(one, made(&[bold.clone(), italic.clone(), ("cell.set", json!({"cell": "C1", "input": "x"}))]));
    assert_ne!(one, made(&[italic, bold.clone()]), "the same styles in another order");
    assert_ne!(one, made(std::slice::from_ref(&bold)));
    let two = |name: &str| made(&[bold.clone(), ("home.insertSheet", json!({"name": name}))]);
    assert_ne!(two("Two"), two("Three"));
}

/// Card 661: the page and the server can be of different ages. Who is here still shows when the server doesn't say yet
/// what they may do, and when it says more than this page knows.
#[test]
fn who_is_here_is_read_from_an_older_and_a_newer_server() {
    let read = |person: &str| match serde_json::from_str(&format!(r#"{{"t":"people","c":{{"people":[{person}],"you":"c1"}}}}"#)) {
        Ok(crate::ToClient::People { people, .. }) => people,
        other => panic!("{other:?}"),
    };
    let old = read(r##"{"client":"c2","username":"ada","name":"Ada","colour":"#123456"}"##);
    assert_eq!((old[0].name.as_str(), old[0].can.as_str()), ("Ada", ""));
    let new = read(r##"{"client":"c2","username":"ada","name":"Ada","colour":"#123456","can":"suggest","since":[1,2]}"##);
    assert_eq!((new[0].name.as_str(), new[0].can.as_str()), ("Ada", "suggest"));
}
