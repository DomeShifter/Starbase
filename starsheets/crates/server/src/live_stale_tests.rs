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
    let msg = ToServer::Change { cseq, base: t.seq, change: Change::State { patch } };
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
                "edit.undo" => app.rooms.send(&app, &file, RoomMsg::From { client: "b".into(), msg: ToServer::Undo }),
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
    app.rooms.send(&app, &file, RoomMsg::From { client: "c3".into(), msg: ToServer::Undo });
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
    let mut a = join(&app, &file, "a");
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
        app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg: ToServer::Change { cseq: 1, base: a.seq, change } });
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
