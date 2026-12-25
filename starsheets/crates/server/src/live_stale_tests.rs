//! Card 401: a whole-sheet change (a paste) made on an out-of-date copy never takes away what
//! someone else did meanwhile. A test tab hears nothing until it reads its messages, so "she has
//! not heard of his change yet" needs no waiting.
use super::*;

const OTHERS: &str = "Someone else changed this spreadsheet just as you did this, so it was undone here to keep their work. Please do it again.";
const CHANGED: &str = "This spreadsheet changed just as you did this, so it was undone here to keep those changes. Please do it again.";

/// Runs a command that is not a change to send (copying).
fn quietly(t: &mut Tab, id: &str, p: serde_json::Value) {
    t.session.sync_log = None;
    t.session.execute(id, p).unwrap();
    t.session.sync_log = Some(Vec::new());
}

/// Copies A1 and pastes it on D4: goes out as whole sheets.
fn paste(app: &Shared, file: &str, t: &mut Tab) {
    quietly(t, "edit.copy", json!({"range": "A1"}));
    let sent = t.cseq;
    edit(app, file, t, "edit.paste", json!({"at": "D4"}));
    assert_eq!(t.cseq, sent + 1, "one paste, one change");
}

/// What the server said to change `cseq` of this tab. Other people's changes on the way are not
/// applied: this tab still has its old copy.
fn answer(t: &mut Tab, cseq: u64) -> Result<(), String> {
    loop {
        match next(t) {
            ToClient::Applied { client, cseq: c, .. } if client == t.name && c == cseq => return Ok(()),
            ToClient::Rejected { cseq: c, why } if c == cseq => return Err(why),
            ToClient::NeedState { cseq: c } => panic!("asked for the state of {c}"),
            _ => {}
        }
    }
}

fn answer_last(t: &mut Tab) -> Result<(), String> {
    answer(t, t.cseq)
}

fn state(app: &Shared, file: &str, t: &Tab, cseq: u64, patch: sync::Patch) {
    let msg = ToServer::Change { cseq, base: t.seq, made: Some(t.seq), change: Change::State { patch } };
    app.rooms.send(app, file, RoomMsg::From { client: t.name.clone(), msg });
}

fn live(app: &Shared, file: &str) -> Arc<Workbook> {
    app.rooms.live_workbook(file).unwrap()
}

fn has_thread(wb: &Workbook) -> bool {
    wb.sheets[0].comments.contains_key(&gridcraft_engine::core::CellRef::parse("B2").unwrap())
}

fn cell(wb: &Workbook, at: &str) -> String {
    wb.sheets[0].value(gridcraft_engine::core::CellRef::parse(at).unwrap()).to_text().unwrap()
}

fn comment(app: &Shared, file: &str, t: &mut Tab) {
    edit(app, file, t, "review.newComment", json!({"cell": "B2", "text": "check", "author": "Ben (ben)"}));
}

#[test]
fn stale_a_late_paste_never_takes_away_a_comment() {
    let (app, file, dir) = app();
    let (mut a, mut b) = (join(&app, &file, "a"), join(&app, &file, "b"));
    comment(&app, &file, &mut b);
    paste(&app, &file, &mut a);
    assert_eq!(answer_last(&mut a), Err(OTHERS.into()));
    let wb = live(&app, &file);
    assert!(has_thread(&wb), "b's comment is still there");
    assert_eq!(cell(&wb, "D4"), "", "the late paste is not");
    // Only a hears of the refusal: b's next news is its own next change.
    assert_eq!(take_applied(&mut b), ("b".into(), 1));
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "C1", "input": "on"}));
    assert_eq!(take_applied(&mut b), ("b".into(), 2));
    // With the file as it is now, a pastes again: both are there.
    let mut a = join(&app, &file, "a2");
    paste(&app, &file, &mut a);
    assert_eq!(answer_last(&mut a), Ok(()));
    let wb = live(&app, &file);
    assert!(has_thread(&wb) && cell(&wb, "D4") == "a", "comment and paste");
    let _ = std::fs::remove_dir_all(dir);
}

/// Review M1: after b's comment arrives, a's tab lays its waiting paste over it, so a second
/// paste made before the first refusal arrives still lacks the comment, on the newest revision.
#[test]
fn stale_a_second_paste_before_the_first_refusal_is_refused_too() {
    let (app, file, dir) = app();
    let (mut a, mut b) = (join(&app, &file, "a"), join(&app, &file, "b"));
    comment(&app, &file, &mut b);
    paste(&app, &file, &mut a);
    let on_screen = a.session.active().unwrap().wb.clone();
    assert_eq!(take_applied(&mut a).0, "b");
    sync::restore_workbook(&mut a.session, &on_screen);
    paste(&app, &file, &mut a);
    assert_eq!(answer(&mut a, 1), Err(OTHERS.into()));
    assert_eq!(answer(&mut a, 2), Err(OTHERS.into()));
    assert!(has_thread(&live(&app, &file)), "b's comment is still there");
    // b, who was refused nothing, is not held back by a's refusals.
    take_applied(&mut b);
    paste(&app, &file, &mut b);
    assert_eq!(answer_last(&mut b), Ok(()));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stale_whatever_someone_else_did_stays() {
    let theirs = [
        ("cell.set", json!({"cell": "B1", "input": "ben"})),
        ("home.bold", json!({"range": "A2"})),
        ("home.insertSheet", json!({"name": "Two"})),
        ("edit.undo", json!({})),
        ("add sheets", json!({})),
    ];
    let mine = [
        ("edit.paste", json!({"at": "D4"})),
        ("edit.pasteSpecial", json!({"what": "values", "at": "D4"})),
        ("home.autofitColumnWidth", json!({"cols": "A:B"})),
    ];
    for (their, p) in &theirs {
        for (my, q) in &mine {
            let (app, file, dir) = app();
            let (mut a, mut b) = (join(&app, &file, "a"), join(&app, &file, "b"));
            edit(&app, &file, &mut b, "cell.set", json!({"cell": "C2", "input": "before"}));
            take_applied(&mut a);
            quietly(&mut a, "edit.copy", json!({"range": "A1"}));
            match *their {
                "edit.undo" => ask_undo(&app, &file, &mut b),
                "add sheets" => drop(app.rooms.add_sheets(&app, &file, "x.csv".into(), b"x\n".to_vec(), String::new()).unwrap()),
                id => edit(&app, &file, &mut b, id, p.clone()),
            }
            let before = live(&app, &file);
            edit(&app, &file, &mut a, my, q.clone());
            assert_eq!(a.cseq, 1, "{my} is a change");
            let words = if *their == "add sheets" { CHANGED } else { OTHERS };
            assert_eq!(answer_last(&mut a), Err(words.into()), "{my} after {their}");
            assert!(Arc::ptr_eq(&before, &live(&app, &file)), "{my} after {their}: the file is as they left it");
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// Your own earlier changes never make your paste late, also when you reconnected in between;
/// another tab, even your own or one with no id, does.
#[test]
fn stale_own_changes_do_not_count_as_someone_elses() {
    let (app, file, dir) = app();
    let mut a = join_as(&app, &file, "c1", "laptop", None, true);
    let start = a.seq;
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "A1", "input": "typed"}));
    paste(&app, &file, &mut a);
    assert_eq!(answer_last(&mut a), Ok(()), "typed, then pasted, both unanswered");
    leave(&app, &file, "c1");
    for (conn, tab, want) in [("c2", "laptop", Ok(())), ("c3", "phone", Err(OTHERS.to_string()))] {
        let mut t = join_as(&app, &file, conn, tab, None, true);
        t.seq = start;
        paste(&app, &file, &mut t);
        assert_eq!(answer_last(&mut t), want, "{tab}");
    }
    let (mut x, mut y) = (join_as(&app, &file, "c4", "", None, true), join_as(&app, &file, "c5", "", None, true));
    edit(&app, &file, &mut x, "cell.set", json!({"cell": "A2", "input": "x"}));
    paste(&app, &file, &mut y);
    assert_eq!(answer_last(&mut y), Err(OTHERS.into()), "no id says nothing about who it is");
    let _ = std::fs::remove_dir_all(dir);
}

/// Signed in: the box says "someone else" only when it was another person.
#[test]
fn stale_the_box_says_someone_else_only_when_it_was() {
    use crate::sharing::{Item, Role, Share};
    let (app, file, dir) = app_with(true);
    let boss = crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
    let bob = crate::auth::add(&app.store, "bob", "Bob", "a long password").unwrap();
    let share = Share { people: vec![("bob".to_string(), Role::Edit)], link: Role::None, ..Default::default() };
    crate::sharing::set(&app.store, Item::File(&file), &share).unwrap();
    let mut other = join_as(&app, &file, "c1", "tab-1", Some(boss.clone()), true);
    let mut a = join_as(&app, &file, "c2", "tab-2", Some(boss.clone()), true);
    edit(&app, &file, &mut other, "cell.set", json!({"cell": "A2", "input": "x"}));
    paste(&app, &file, &mut a);
    assert_eq!(answer_last(&mut a), Err(CHANGED.into()), "her own other tab");
    // Her own undo, and then a paste on the copy from before it.
    let mut a = join_as(&app, &file, "c3", "tab-3", Some(boss.clone()), true);
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "A2", "input": "y"}));
    ask_undo(&app, &file, &mut a);
    paste(&app, &file, &mut a);
    assert_eq!(answer_last(&mut a), Err(CHANGED.into()), "her own undo stays undone");
    // The same tab id under another account is another person.
    let mut b = join_as(&app, &file, "c4", "tab-5", Some(bob), true);
    let mut a = join_as(&app, &file, "c5", "tab-5", Some(boss), true);
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "A2", "input": "z"}));
    paste(&app, &file, &mut a);
    assert_eq!(answer_last(&mut a), Err(OTHERS.into()));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stale_a_revision_of_another_room_or_the_future_is_refused() {
    let (app1, file1, dir1) = app();
    let old = join(&app1, &file1, "a").seq;
    let (app, file, dir) = app();
    for (name, base) in [("old", Some(old)), ("zero", Some(0)), ("future", None)] {
        let mut a = join(&app, &file, name);
        assert!(a.seq > old, "a room opened later starts above every revision of an earlier one");
        a.seq = base.unwrap_or(a.seq + 5);
        paste(&app, &file, &mut a);
        assert_eq!(answer_last(&mut a), Err(CHANGED.into()), "{name}");
    }
    let mut a = join(&app, &file, "now");
    paste(&app, &file, &mut a);
    assert_eq!(answer_last(&mut a), Ok(()), "made on this room's copy");
    let _ = std::fs::remove_dir_all(dir1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stale_a_replaced_file_is_not_pasted_over() {
    let (app, file, dir) = app();
    // By the very same contents: nothing of anyone's is lost by the paste.
    let mut a = join(&app, &file, "a");
    app.rooms.send(&app, &file, RoomMsg::Replaced);
    paste(&app, &file, &mut a);
    assert_eq!(answer_last(&mut a), Ok(()));
    // By other contents.
    let mut a = join(&app, &file, "b");
    std::fs::write(dir.join("t.csv"), "other,b\n1,2\n").unwrap();
    app.rooms.send(&app, &file, RoomMsg::Replaced);
    paste(&app, &file, &mut a);
    assert_eq!(answer_last(&mut a), Err(CHANGED.into()));
    let _ = std::fs::remove_dir_all(dir);
}

/// Imported values arriving meanwhile are the server's own and it keeps them: no refusal.
#[test]
fn stale_an_import_refresh_does_not_refuse_a_paste() {
    let (app, file, dir) = app();
    let mut a = join(&app, &file, "a");
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "F1", "input": "=IMPORTRANGE(\"nosuchfile\",\"A1:A1\")"}));
    assert_eq!(take_applied(&mut a).0, "a");
    assert_eq!(take_applied(&mut a).0, "", "the import's first answer");
    let results = vec![("nosuchfile".to_string(), "A1:A1".to_string(), Ok(json!([["fresh"]])))];
    app.rooms.send(&app, &file, RoomMsg::Imports { results, asked: u64::MAX, chain: Vec::new() });
    assert_eq!(cell(&live(&app, &file), "F1"), "fresh", "it arrived before the paste");
    paste(&app, &file, &mut a);
    assert_eq!(answer_last(&mut a), Ok(()));
    let wb = live(&app, &file);
    assert_eq!((cell(&wb, "F1").as_str(), cell(&wb, "D4").as_str()), ("fresh", "a"));
    let _ = std::fs::remove_dir_all(dir);
}

/// The server asked for a change's finished state and then can't take it (late, or broken): the
/// tab's next changes are heard again.
#[test]
fn stale_a_refused_finished_state_does_not_shut_the_tab_out() {
    for late in [true, false] {
        let (app, file, dir) = app();
        let (mut a, mut b) = (join(&app, &file, "a"), join(&app, &file, "b"));
        a.session.execute("cell.set", json!({"cell": "A1", "input": "x"})).unwrap();
        let st = a.session.sync_log.replace(Vec::new()).unwrap().remove(0);
        let fp = "not the right one".into();
        let change = Change::Cmd { sheet: 0, sel: st.selection, id: st.id, params: st.params, locale: sync::InputLocale::current(), fp };
        a.cseq = 1;
        app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg: ToServer::Change { cseq: 1, base: a.seq, made: Some(a.seq), change } });
        assert!(matches!(next(&mut a), ToClient::NeedState { cseq: 1 }));
        let mut patch = sync::make_patch(&st.before, &st.after);
        if late {
            comment(&app, &file, &mut b);
        } else {
            patch.sheets.clear();
        }
        state(&app, &file, &a, 1, patch);
        assert!(answer(&mut a, 1).is_err());
        assert_eq!(has_thread(&live(&app, &file)), late);
        edit(&app, &file, &mut a, "cell.set", json!({"cell": "C2", "input": "typed after"}));
        assert_eq!(answer_last(&mut a), Ok(()), "late: {late}");
        assert_eq!(cell(&live(&app, &file), "C2"), "typed after");
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// After a refusal with nothing left to save, the tab is told so: its line must not stay on
/// "Saving" (every change it hears of sets that).
#[test]
fn stale_the_save_line_settles_after_a_refusal() {
    let (app, file, dir) = app();
    let (mut a, mut b) = (join(&app, &file, "a"), join(&app, &file, "b"));
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "B1", "input": "ben"}));
    while !matches!(next(&mut b), ToClient::Saved { .. }) {}
    paste(&app, &file, &mut a);
    assert_eq!(answer_last(&mut a), Err(OTHERS.into()));
    let ToClient::Applied { seq, client, .. } = next(&mut a) else { panic!("the revision goes up") };
    assert!(seq > a.seq + 1, "above b's change");
    assert_eq!(client, "b", "the last change shown stays b's");
    assert!(matches!(next(&mut a), ToClient::Saved { .. }));
    let _ = std::fs::remove_dir_all(dir);
}

/// What Ada typed before anything else, all heard: two rows to cut and one below them.
const HERS: [(&str, &str); 3] = [("C5", "keep-1"), ("C6", "keep-2"), ("C8", "below")];

/// Ada (tab "a") with her cells and a second sheet, and Ben (tab "b"), who heard it all.
fn ada_and_ben() -> (Shared, String, std::path::PathBuf, Tab, Tab) {
    let (app, file, dir) = app();
    let mut a = join(&app, &file, "a");
    edit(&app, &file, &mut a, "home.insertSheet", json!({"name": "Two"}));
    take_applied(&mut a);
    quietly(&mut a, "sheet.activate", json!({"sheet": 0}));
    for (at, text) in HERS {
        edit(&app, &file, &mut a, "cell.set", json!({"cell": at, "input": text}));
        take_applied(&mut a);
    }
    let b = join(&app, &file, "b");
    (app, file, dir, a, b)
}

/// Ada's commands, one after the other. Copying, cutting and changing sheet send nothing.
fn does(app: &Shared, file: &str, a: &mut Tab, steps: &[(&str, serde_json::Value)]) {
    for (id, p) in steps {
        if matches!(*id, "edit.cut" | "edit.copy" | "sheet.activate") {
            quietly(a, id, p.clone());
        } else {
            let sent = a.cseq;
            edit(app, file, a, id, p.clone());
            assert_eq!(a.cseq, sent + 1, "{id} is one change");
        }
    }
}

fn ben_types(app: &Shared, file: &str, b: &mut Tab) {
    edit(app, file, b, "cell.set", json!({"cell": "E1", "input": "ben"}));
}

/// Everything Ada had and what Ben did is in the file, each in its own place.
fn all_there(app: &Shared, file: &str, what: &str) {
    let wb = live(app, file);
    assert_eq!(wb.sheets.len(), 2, "{what}: both sheets");
    for (at, text) in HERS.into_iter().chain([("E1", "ben")]) {
        assert_eq!(cell(&wb, at), text, "{what}: {at}");
    }
}

/// The tab catches up: it reads everything up to the answer to one more typed cell and shows the
/// file as it is now. Taken or refused, that cell brings a revision: the newest one. (Asking the room
/// for its workbook first means it has dealt with all that was sent before.)
fn hears(app: &Shared, file: &str, t: &mut Tab) {
    does(app, file, t, &[("cell.set", json!({"cell": "H9", "input": "x"}))]);
    let (now, old) = (live(app, file), t.seq);
    while let Ok(m) = t.rx.try_recv() {
        if let ToClient::Applied { seq, .. } = serde_json::from_str(&m).unwrap() {
            t.seq = seq;
        }
    }
    assert!(t.seq > old, "a newer revision was heard");
    sync::restore_workbook(&mut t.session, &now);
}

/// Review of #1403: rows cut, pasted and the emptied rows deleted, all before the refusal is
/// heard. The paste is refused, so the "empty" rows still hold what was cut: the delete is too.
#[test]
fn stale_a_row_delete_after_a_refused_paste_is_refused_too() {
    let (app, file, dir, mut a, mut b) = ada_and_ben();
    ben_types(&app, &file, &mut b);
    let steps = [("edit.cut", json!({"range": "C5:C6"})), ("edit.paste", json!({"at": "C20"})), ("home.deleteRows", json!({"rows": "5:6"}))];
    does(&app, &file, &mut a, &steps);
    assert_eq!(answer(&mut a, 5), Err(OTHERS.into()), "the paste");
    assert_eq!(answer(&mut a, 6), Err(OTHERS.into()), "the row delete");
    all_there(&app, &file, "cut, paste, delete rows");
    // The same again once she has heard: all of it goes in.
    hears(&app, &file, &mut a);
    does(&app, &file, &mut a, &steps);
    let last = a.cseq;
    assert_eq!(answer(&mut a, last - 1), Ok(()));
    assert_eq!(answer(&mut a, last), Ok(()), "a tab that has heard is not held back");
    let wb = live(&app, &file);
    assert_eq!((cell(&wb, "C18").as_str(), cell(&wb, "C19").as_str(), cell(&wb, "C6").as_str()), ("keep-1", "keep-2", "below"));
    let _ = std::fs::remove_dir_all(dir);
}

/// The same shape in other orders: nothing Ada had is missing from the file afterwards. Each order
/// first runs without Ben, to show that every step of it is a change the server takes.
#[test]
fn stale_nothing_is_lost_in_any_order_after_a_refused_paste() {
    let cut = ("edit.cut", json!({"range": "C5:C6"}));
    let copy = ("edit.copy", json!({"range": "C8"}));
    let paste = ("edit.paste", json!({"at": "C20"}));
    let orders = [
        ("delete the column", vec![cut.clone(), ("edit.paste", json!({"at": "F20"})), ("home.deleteColumns", json!({"cols": "C"}))]),
        ("delete the cells", vec![cut.clone(), paste.clone(), ("home.deleteCells", json!({"range": "C5:C6", "shift": "up"}))]),
        ("move the rows", vec![cut.clone(), paste.clone(), ("sheet.moveRows", json!({"rows": "5:6", "before": 30}))]),
        ("clear", vec![cut.clone(), paste.clone(), ("edit.clearContents", json!({"range": "C5:C8"}))]),
        (
            "delete the sheet it was cut from",
            vec![
                cut.clone(),
                ("sheet.activate", json!({"sheet": 1})),
                ("edit.paste", json!({"at": "A1"})),
                ("home.deleteSheet", json!({"sheet": 0})),
            ],
        ),
        ("sort", vec![copy.clone(), paste.clone(), ("data.sortDescending", json!({"range": "C5:C8"}))]),
        ("replace", vec![copy.clone(), paste.clone(), ("edit.replace", json!({"what": "keep", "with": "gone", "all": true}))]),
        ("fill", vec![copy, paste.clone(), ("edit.fillDown", json!({"range": "C4:C6"}))]),
        ("delete rows, then delete more", vec![cut, paste, ("home.deleteRows", json!({"rows": "5:6"})), ("home.deleteRows", json!({"rows": "3:3"}))]),
    ];
    for (what, steps) in orders {
        for with_ben in [false, true] {
            let (app, file, dir, mut a, mut b) = ada_and_ben();
            if with_ben {
                ben_types(&app, &file, &mut b);
            }
            let sent = a.cseq;
            does(&app, &file, &mut a, &steps);
            for cseq in sent + 1..=a.cseq {
                let want = if with_ben { Err(OTHERS.to_string()) } else { Ok(()) };
                assert_eq!(answer(&mut a, cseq), want, "{what}: change {cseq}, with Ben: {with_ben}");
            }
            if with_ben {
                all_there(&app, &file, what);
            }
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// Cells dragged onto what Ben just typed: the server refuses the move itself (not a paste), and
/// so also the delete of the rows it seemed to have emptied.
#[test]
fn stale_a_delete_after_a_refused_move_is_refused_too() {
    let (app, file, dir, mut a, mut b) = ada_and_ben();
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "C20", "input": "in the way"}));
    ben_types(&app, &file, &mut b);
    does(&app, &file, &mut a, &[("range.move", json!({"range": "C5:C6", "to": "C20"})), ("home.deleteRows", json!({"rows": "5:6"}))]);
    assert!(answer(&mut a, 5).is_err(), "the move");
    assert!(answer(&mut a, 6).is_err(), "the row delete");
    all_there(&app, &file, "move, delete rows");
    let _ = std::fs::remove_dir_all(dir);
}

/// Typing made before the refusal is heard still goes in, unless the cell holds something in the
/// file: it may be the very cells the refused paste seemed to have emptied.
#[test]
fn stale_typing_after_a_refused_paste_lands_but_never_over_a_cut_cell() {
    let (app, file, dir, mut a, mut b) = ada_and_ben();
    ben_types(&app, &file, &mut b);
    does(&app, &file, &mut a, &[("edit.cut", json!({"range": "C5:C6"})), ("edit.paste", json!({"at": "C20"}))]);
    for (at, lands) in [("E9", true), ("C5", false), ("E10", true)] {
        does(&app, &file, &mut a, &[("cell.set", json!({"cell": at, "input": "typed"}))]);
        assert_eq!(answer_last(&mut a).is_ok(), lands, "{at}");
    }
    all_there(&app, &file, "typing");
    let wb = live(&app, &file);
    assert_eq!((cell(&wb, "E9").as_str(), cell(&wb, "E10").as_str()), ("typed", "typed"));
    // Once heard, she types where she likes.
    hears(&app, &file, &mut a);
    does(&app, &file, &mut a, &[("cell.set", json!({"cell": "C5", "input": "typed"}))]);
    assert_eq!(answer_last(&mut a), Ok(()));
    assert_eq!(cell(&live(&app, &file), "C5"), "typed");
    let _ = std::fs::remove_dir_all(dir);
}

/// Second review of #1403: a cell typed in after something else that was refused and moved places
/// (a sheet or row added or deleted) means another place in the file: that cell is refused too,
/// although it is empty there. Bold in between moves nothing, and forgets nothing.
#[test]
fn stale_typing_never_lands_on_another_sheet_or_row() {
    let add_sheet = ("home.insertSheet", json!({"name": "New"}));
    let delete_sheet = ("home.deleteSheet", json!({"sheet": 0}));
    let insert_row = ("home.insertRows", json!({"rows": "7:7"}));
    let bold = ("home.bold", json!({"range": "A1"}));
    let orders = [
        ("a new sheet", 1, "A1", vec![add_sheet]),
        ("a deleted sheet", 0, "G7", vec![delete_sheet]),
        ("a new row", 0, "D7", vec![insert_row.clone()]),
        ("a new row, then bold", 0, "D7", vec![insert_row, bold.clone()]),
        ("bold only", 0, "D7", vec![bold]),
    ];
    for (what, sheet, at, steps) in orders {
        let (app, file, dir, mut a, mut b) = ada_and_ben();
        ben_types(&app, &file, &mut b);
        let cellref = gridcraft_engine::core::CellRef::parse(at).unwrap();
        let on_each_sheet = || -> Vec<String> { live(&app, &file).sheets.iter().map(|sh| sh.value(cellref).to_text().unwrap()).collect() };
        let mut want = on_each_sheet();
        paste(&app, &file, &mut a);
        does(&app, &file, &mut a, &steps);
        assert_eq!(a.session.active().unwrap().wb.active_sheet(), sheet, "{what}: the sheet number she types on");
        does(&app, &file, &mut a, &[("cell.set", json!({"cell": at, "input": "hers"}))]);
        let lands = what == "bold only";
        assert_eq!(answer_last(&mut a), if lands { Ok(()) } else { Err(OTHERS.into()) }, "{what}");
        all_there(&app, &file, what);
        if lands {
            want[sheet] = "hers".into();
        }
        assert_eq!(on_each_sheet(), want, "{what}: {at} on each sheet");
        // Once she has heard, she types there like anyone.
        hears(&app, &file, &mut a);
        does(&app, &file, &mut a, &[("cell.set", json!({"cell": "D9", "input": "again"}))]);
        assert_eq!(answer_last(&mut a), Ok(()), "{what}: heard");
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// A tab from before this rule doesn't say which command made its finished state: it may have been
/// one that moves cells, so what is typed after it is refused with it.
#[test]
fn stale_typing_after_an_unnamed_refused_state_is_refused() {
    let (app, file, dir, mut a, mut b) = ada_and_ben();
    ben_types(&app, &file, &mut b);
    let wb = a.session.active().unwrap().wb.clone();
    a.cseq += 1;
    state(&app, &file, &a, a.cseq, sync::make_patch(&wb, &wb));
    assert_eq!(answer_last(&mut a), Err(OTHERS.into()));
    does(&app, &file, &mut a, &[("cell.set", json!({"cell": "D7", "input": "hers"}))]);
    assert_eq!(answer_last(&mut a), Err(OTHERS.into()));
    assert_eq!(cell(&live(&app, &file), "D7"), "");
    let _ = std::fs::remove_dir_all(dir);
}

/// Only the tab that was refused is held back: not the same person's other tab, and not the same
/// tab once it has reconnected (it got the file as it is now).
#[test]
fn stale_a_refusal_holds_back_only_that_tab_until_it_hears() {
    let (app, file, dir, a, mut b) = ada_and_ben();
    drop(a);
    leave(&app, &file, "a");
    let mut laptop = join_as(&app, &file, "c1", "laptop", None, true);
    ben_types(&app, &file, &mut b);
    let mut phone = join_as(&app, &file, "c2", "phone", None, true);
    paste(&app, &file, &mut laptop);
    assert_eq!(answer_last(&mut laptop), Err(OTHERS.into()));
    let delete = [("home.deleteRows", json!({"rows": "30:30"}))];
    does(&app, &file, &mut phone, &delete);
    assert_eq!(answer_last(&mut phone), Ok(()), "her phone was refused nothing");
    does(&app, &file, &mut laptop, &delete);
    assert_eq!(answer_last(&mut laptop), Err(OTHERS.into()), "the laptop has not heard yet");
    leave(&app, &file, "c1");
    let mut again = join_as(&app, &file, "c3", "laptop", None, true);
    does(&app, &file, &mut again, &delete);
    assert_eq!(answer_last(&mut again), Ok(()), "reconnected");
    all_there(&app, &file, "two tabs");
    let _ = std::fs::remove_dir_all(dir);
}

/// Every "Message" (a box) on the way to the answer of one more typed cell, which goes in.
fn messages(app: &Shared, file: &str, t: &mut Tab) -> Vec<String> {
    does(app, file, t, &[("cell.set", json!({"cell": format!("H{}", 100 + t.cseq), "input": "x"}))]);
    let mut said = Vec::new();
    loop {
        match next(t) {
            ToClient::Applied { client, cseq, .. } if client == t.name && cseq == t.cseq => return said,
            ToClient::Message { text } | ToClient::Undone { why: Some(text), .. } => said.push(text),
            _ => {}
        }
    }
}

/// Undo (or redo) pressed before the refusal is heard was meant for the paste: it never reaches
/// the step before. A new tab says itself what was not done; an old one is told once, and is not
/// stuck: its next undo counts.
#[test]
fn stale_an_undo_before_the_refusal_is_heard_undoes_nothing_else() {
    for redo in [false, true] {
        let ask = |cseq, heard| if redo { ToServer::Redo { cseq, heard } } else { ToServer::Undo { cseq, heard } };
        for old_tab in [false, true] {
            let (app, file, dir, mut a, mut b) = ada_and_ben();
            let press = |msg| app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg });
            // Her last step is the one an undo would reach: "below", or for redo a value undone.
            if redo {
                does(&app, &file, &mut a, &[("cell.set", json!({"cell": "G1", "input": "undone"}))]);
                assert_eq!(take_applied(&mut a).0, "a");
                a.cseq += 1;
                press(ToServer::Undo { cseq: a.cseq, heard: Some(a.seq) });
                assert_eq!(take_applied(&mut a).0, "");
            }
            ben_types(&app, &file, &mut b);
            does(&app, &file, &mut a, &[("edit.cut", json!({"range": "C5:C6"})), ("edit.paste", json!({"at": "C20"}))]);
            let heard = if old_tab { None } else { Some(a.seq) };
            a.cseq += 1;
            press(ask(a.cseq, heard));
            let wb = live(&app, &file);
            assert_eq!(cell(&wb, "G1"), "", "redo: {redo}, old: {old_tab}: nothing came back");
            all_there(&app, &file, "cut, paste, undo");
            // Pressed again: still early for a new tab, enough for an old one.
            a.cseq += 1;
            press(ask(a.cseq, heard));
            let wb = live(&app, &file);
            assert_eq!(
                (cell(&wb, "C8") == "below", cell(&wb, "G1") == "undone"),
                (redo || !old_tab, redo && old_tab),
                "redo: {redo}, old: {old_tab}"
            );
            let said = messages(&app, &file, &mut a);
            assert_eq!(said, if old_tab { vec![sync::UNDO_AFTER_REFUSED.to_string()] } else { Vec::new() });
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// The boxes ("Message") this tab has been sent so far, without waiting for more: asking the room for
/// its workbook first means it has dealt with everything sent before.
fn told_by_now(app: &Shared, file: &str, t: &mut Tab) -> Vec<String> {
    live(app, file);
    let mut said = Vec::new();
    while let Ok(m) = t.rx.try_recv() {
        if let ToClient::Message { text } | ToClient::Undone { why: Some(text), .. } = serde_json::from_str(&m).unwrap() {
            said.push(text);
        }
    }
    said
}

/// The old tab is told at the very press that was not done, not at the next one (which counts), and
/// only that tab: not Ben, and not her own other tab. A new tab shows its own box, so never. The
/// next press is an ordinary one: with nothing to redo it is answered so, which no tab shows.
#[test]
fn stale_a_refused_undo_is_told_at_once_and_only_to_its_tab() {
    for redo in [false, true] {
        for old_tab in [true, false] {
            let what = format!("redo: {redo}, old: {old_tab}");
            let (app, file, dir, mut a, mut b) = ada_and_ben();
            let mut phone = join(&app, &file, "phone");
            ben_types(&app, &file, &mut b);
            paste(&app, &file, &mut a);
            assert_eq!(answer_last(&mut a), Err(OTHERS.into()), "{what}");
            for t in [&mut a, &mut b, &mut phone] {
                assert_eq!(told_by_now(&app, &file, t), Vec::<String>::new(), "{what}: {} before any undo", t.name);
            }
            let heard = if old_tab { None } else { Some(a.seq) };
            for press in 1..=3 {
                a.cseq += 1;
                let cseq = a.cseq;
                let msg = if redo { ToServer::Redo { cseq, heard } } else { ToServer::Undo { cseq, heard } };
                app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg });
                let want: &[&str] = match (old_tab, press) {
                    (true, 1) => &[sync::UNDO_AFTER_REFUSED],
                    (true, _) if redo => &[sync::NOTHING_TO_REDO],
                    _ => &[],
                };
                assert_eq!(told_by_now(&app, &file, &mut a), want, "{what}: press {press}");
            }
            for t in [&mut b, &mut phone] {
                assert_eq!(told_by_now(&app, &file, t), Vec::<String>::new(), "{what}: {}", t.name);
            }
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// Paste, delete rows, both refused; the tab has heard of the first refusal only and presses undo.
/// It gave up the row delete by itself then, so this undo is meant for the step before.
#[test]
fn stale_an_undo_after_the_first_of_two_refusals_counts() {
    let (app, file, dir, mut a, mut b) = ada_and_ben();
    ben_types(&app, &file, &mut b);
    does(
        &app,
        &file,
        &mut a,
        &[("edit.copy", json!({"range": "C8"})), ("edit.paste", json!({"at": "C20"})), ("home.deleteRows", json!({"rows": "5:6"}))],
    );
    assert!(answer(&mut a, 5).is_err());
    let ToClient::Applied { seq, .. } = next(&mut a) else { panic!("the first refusal's revision") };
    assert!(answer(&mut a, 6).is_err());
    let press = |cseq, heard| app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg: ToServer::Undo { cseq, heard: Some(heard) } });
    press(a.cseq + 1, seq - 1);
    assert_eq!(cell(&live(&app, &file), "C8"), "below", "before the first was heard");
    press(a.cseq + 2, seq);
    assert_eq!(cell(&live(&app, &file), "C8"), "", "after");
    let _ = std::fs::remove_dir_all(dir);
}
