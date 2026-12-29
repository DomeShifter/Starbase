//! Card 401 S2b-2: undo and redo have a number like a change: always answered, never done twice,
//! never on the step before the one that was meant. And what is said when the file can't be saved.
use super::*;

/// The tab asks for an undo or redo, as the web app does; the message, to send it again.
fn press(app: &Shared, file: &str, t: &mut Tab, redo: bool) -> ToServer {
    t.cseq += 1;
    let (cseq, heard) = (t.cseq, Some(t.seq));
    let m = if redo { ToServer::Redo { cseq, heard } } else { ToServer::Undo { cseq, heard } };
    says(app, file, t, &m);
    m
}

fn says(app: &Shared, file: &str, t: &Tab, m: &ToServer) {
    app.rooms.send(app, file, RoomMsg::From { client: t.name.clone(), msg: m.clone() });
}

/// The answer to the last press: why it could not be done. Changes on the way are applied.
fn answer(t: &mut Tab) -> Option<String> {
    loop {
        match next(t) {
            ToClient::Undone { cseq, why } => {
                assert_eq!(cseq, t.cseq);
                return why;
            }
            ToClient::Applied { seq, client, change, .. } => {
                if client != t.name {
                    sync::apply(&mut t.session, &change).unwrap();
                }
                t.seq = seq;
            }
            _ => {}
        }
    }
}

fn typed(app: &Shared, file: &str, t: &mut Tab, cell: &str, text: &str) {
    edit(app, file, t, "cell.set", json!({"cell": cell, "input": text}));
}

fn at(app: &Shared, file: &str, cell: &str) -> String {
    let wb = app.rooms.live_workbook(file).unwrap();
    wb.sheets[0].value(gridcraft_engine::core::CellRef::parse(cell).unwrap()).to_text().unwrap()
}

#[test]
fn undo_is_always_answered() {
    let (app, file, _) = app();
    let (mut a, mut b) = (join(&app, &file, "a"), join(&app, &file, "b"));
    typed(&app, &file, &mut a, "C1", "one");
    press(&app, &file, &mut a, false);
    assert_eq!(answer(&mut a), None);
    assert_eq!(at(&app, &file, "C1"), "");
    press(&app, &file, &mut a, true);
    assert_eq!(answer(&mut a), None);
    assert_eq!(at(&app, &file, "C1"), "one");
    press(&app, &file, &mut b, false);
    assert_eq!(answer(&mut b).as_deref(), Some(sync::NOTHING_TO_UNDO));
    press(&app, &file, &mut b, true);
    assert_eq!(answer(&mut b).as_deref(), Some(sync::NOTHING_TO_REDO));
    typed(&app, &file, &mut b, "C1", "ben");
    press(&app, &file, &mut a, false);
    assert_eq!(answer(&mut a).as_deref(), Some(sync::UNDO_CHANGED));
    assert_eq!(at(&app, &file, "C1"), "ben");
}

/// Someone who may only view gets an answer too, and nothing is undone for them.
#[test]
fn undo_of_a_viewer_is_answered() {
    let (app, file, _) = app();
    let mut a = join_as(&app, &file, "c1", "tab", None, true);
    typed(&app, &file, &mut a, "C1", "one");
    take_applied(&mut a);
    let mut v = join_as(&app, &file, "c2", "tab", None, false);
    press(&app, &file, &mut v, false);
    assert_eq!(answer(&mut v).as_deref(), Some(gridcraft_engine::VIEW_ONLY));
    assert_eq!(at(&app, &file, "C1"), "one");
}

/// Sent again on the same connection, and on the next one after its answer was lost.
#[test]
fn undo_sent_again_is_done_once() {
    let (app, file, _) = app();
    let mut a = join_as(&app, &file, "c1", "tab", None, true);
    typed(&app, &file, &mut a, "C1", "one");
    typed(&app, &file, &mut a, "C2", "two");
    let m = press(&app, &file, &mut a, false);
    says(&app, &file, &a, &m);
    assert_eq!((at(&app, &file, "C1"), at(&app, &file, "C2")), ("one".into(), String::new()));
    let again = join_as(&app, &file, "c2", "tab", None, true);
    assert_eq!(again.done.upto, 3, "the tab hears that its undo was done");
    says(&app, &file, &again, &m);
    assert_eq!(at(&app, &file, "C1"), "one");
}

/// An undo refused and never heard of: the tab hears why on joining.
#[test]
fn undo_that_could_not_be_done_is_said_on_joining() {
    let (app, file, _) = app();
    let mut a = join_as(&app, &file, "c1", "tab", None, true);
    let mut b = join(&app, &file, "b");
    typed(&app, &file, &mut a, "C1", "one");
    typed(&app, &file, &mut b, "C1", "ben");
    press(&app, &file, &mut a, false);
    let again = join_as(&app, &file, "c2", "tab", None, true);
    assert_eq!(again.done.refused, [(2, sync::UNDO_CHANGED.to_string())]);
}

/// Whoever undoes has heard everything up to the revision it names: an earlier refusal is not told
/// again on joining.
#[test]
fn undo_says_what_its_tab_has_heard() {
    let (app, file, _) = app();
    let mut a = join_as(&app, &file, "c1", "tab", None, true);
    let mut b = join(&app, &file, "b");
    // An undo that is refused is over: the next one is for the change before it.
    for cell in ["C1", "C2"] {
        typed(&app, &file, &mut a, cell, "one");
        typed(&app, &file, &mut b, cell, "ben");
    }
    press(&app, &file, &mut a, false);
    assert_eq!(answer(&mut a).as_deref(), Some(sync::UNDO_CHANGED));
    typed(&app, &file, &mut b, "C3", "ben");
    take_applied(&mut a);
    press(&app, &file, &mut a, false);
    let again = join_as(&app, &file, "c2", "tab", None, true);
    assert_eq!(again.done.refused, [(4, sync::UNDO_CHANGED.to_string())]);
}

/// Ctrl+Z on its way while the server waits for the finished state of the change before it: it is
/// not done on the step before that. The tab sends both again.
#[test]
fn undo_while_a_finished_state_is_awaited_leaves_the_step_before() {
    let (app, file, _) = app();
    let mut a = join(&app, &file, "a");
    typed(&app, &file, &mut a, "C1", "below");
    take_applied(&mut a);
    a.session.execute("cell.set", json!({"cell": "C2", "input": "two"})).unwrap();
    let st = a.session.sync_log.replace(Vec::new()).unwrap().pop().unwrap();
    let locale = sync::InputLocale::current();
    let cmd = Change::Cmd { sheet: st.sheet, sel: st.selection.clone(), id: st.id.clone(), params: st.params.clone(), locale, fp: "other".into() };
    a.cseq += 1;
    let (cseq, base) = (a.cseq, a.seq);
    says(&app, &file, &a, &ToServer::Change { cseq, base, made: Some(base), change: cmd });
    let undo = press(&app, &file, &mut a, false);
    assert!(matches!(next(&mut a), ToClient::NeedState { .. }));
    assert_eq!(at(&app, &file, "C1"), "below");
    says(&app, &file, &a, &ToServer::Change { cseq, base, made: Some(base), change: sync::state_change(&st.id, &st.before, &st.after) });
    assert_eq!(at(&app, &file, "C2"), "two");
    says(&app, &file, &a, &undo);
    assert_eq!(answer(&mut a), None);
    assert_eq!((at(&app, &file, "C1"), at(&app, &file, "C2")), ("below".into(), String::new()));
}

#[test]
fn undo_redo_still_works_after_a_reconnect() {
    let (app, file, _) = app();
    let mut a = join_as(&app, &file, "c1", "tab", None, true);
    typed(&app, &file, &mut a, "C1", "one");
    press(&app, &file, &mut a, false);
    assert_eq!(answer(&mut a), None);
    leave(&app, &file, "c1");
    // Another tab has nothing to redo; this one has.
    let mut other = join_as(&app, &file, "c2", "other", None, true);
    press(&app, &file, &mut other, true);
    assert_eq!(answer(&mut other).as_deref(), Some(sync::NOTHING_TO_REDO));
    let mut again = join_as(&app, &file, "c3", "tab", None, true);
    press(&app, &file, &mut again, true);
    assert_eq!(answer(&mut again), None);
    assert_eq!(at(&app, &file, "C1"), "one");
    // A new change ends it.
    press(&app, &file, &mut again, false);
    assert_eq!(answer(&mut again), None);
    typed(&app, &file, &mut again, "C2", "two");
    press(&app, &file, &mut again, true);
    assert_eq!(answer(&mut again).as_deref(), Some(sync::NOTHING_TO_REDO));
    assert_eq!(at(&app, &file, "C1"), "");
}

/// A save that works again while someone types on: "Not saved" goes, though newer changes wait.
#[test]
fn save_problem_ends_while_typing_goes_on() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let (app, file, dir) = app();
    let (tries, typed_on) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (n, go) = (tries.clone(), typed_on.clone());
    set_on_save(&dir, move || {
        if n.fetch_add(1, Ordering::SeqCst) == 0 {
            return Err("disk full".into());
        }
        wait_until(|| go.load(Ordering::SeqCst) == 1);
        Ok(())
    });
    let mut a = join(&app, &file, "a");
    typed(&app, &file, &mut a, "C1", "one");
    while !matches!(next(&mut a), ToClient::NotSaved { .. }) {}
    let end = Instant::now() + Duration::from_secs(60);
    while tries.load(Ordering::SeqCst) < 2 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    typed(&app, &file, &mut a, "C2", "typing on");
    assert_eq!(at(&app, &file, "C2"), "typing on");
    typed_on.store(1, Ordering::SeqCst);
    let end = Instant::now() + Duration::from_secs(60);
    let mut said = String::new();
    while Instant::now() < end && !said.contains("save_works") && !said.contains("\"saved\"") {
        said = a.rx.try_recv().unwrap_or_default();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(said.contains("save_works"), "before any Saved: {said}");
    assert_eq!(join(&app, &file, "b").dirty.1, None);
}

/// "Couldn't be saved as a copy" names no folder of someone else to a person who only has a share.
#[test]
fn save_problem_of_the_copy_names_no_folder_of_someone_else() {
    use crate::sharing::{Item, Role, Share, set};
    let dir = crate::testapp::temp_folder("starsheets-copy-reason");
    std::fs::create_dir_all(dir.join("ada/Private")).unwrap();
    std::fs::write(dir.join("ada/Private/t.csv"), "a,b\n").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let file = store.synced_index().unwrap().keys().next().unwrap().clone();
    let app = Arc::new(App::for_test(store).base(dir.clone()).location(String::new()).auth(true).build());
    let person = |name: &str| crate::auth::add(&app.store, name, name, "a long password").unwrap();
    let (_, ada, bob) = (person("boss"), person("ada"), person("bob"));
    let people = vec![("ada".to_string(), Role::Edit), ("bob".to_string(), Role::Edit)];
    set(&app.store, Item::File(&file), &Share { people, link: Role::None, ..Default::default() }).unwrap();
    let mut a = join_as(&app, &file, "c1", "a", Some(ada), true);
    let mut b = join_as(&app, &file, "c2", "b", Some(bob), true);
    COPY_FAILS.lock().unwrap().push(dir.join("ada"));
    typed(&app, &file, &mut b, "C1", "1");
    take_applied(&mut b);
    std::fs::write(dir.join("ada/Private/t.csv"), "theirs,9\n").unwrap();
    let copy = |t: &mut Tab| loop {
        if let ToClient::Message { text } = next(t) {
            break text;
        }
    };
    let (adas, bobs) = (copy(&mut a), copy(&mut b));
    COPY_FAILS.lock().unwrap().retain(|d| *d != dir.join("ada"));
    assert!(adas.contains("ada/Private"), "whose folder it is reads it: {adas}");
    assert!(bobs.contains("couldn't be saved as a copy") && !bobs.contains("Private"), "{bobs}");
}

/// The system's own words ("Not a directory (os error 20)") are for the log.
#[test]
fn save_problem_is_said_in_plain_words() {
    let (app, file, dir) = app();
    let mut a = join(&app, &file, "a");
    // Earlier versions are kept in a folder: with a file in its place nothing can be saved.
    let hidden = dir.join(".starsheets");
    std::fs::create_dir_all(&hidden).unwrap();
    let _ = std::fs::remove_dir_all(hidden.join("versions"));
    std::fs::write(hidden.join("versions"), "x").unwrap();
    typed(&app, &file, &mut a, "C1", "1");
    let why = loop {
        if let ToClient::NotSaved { why } = next(&mut a) {
            break why;
        }
    };
    assert!(!why.contains("os error") && !why.contains("directory"), "{why}");
    assert_eq!(join(&app, &file, "b").dirty, (true, Some(why)));
}

// ---- card 580: notes and comments of two people, one of whom has not heard of the other's yet

/// The entries on a cell of the file, "who: what".
fn entries(app: &Shared, file: &str, cell: &str) -> Vec<String> {
    let wb = app.rooms.live_workbook(file).unwrap();
    let Some(c) = wb.sheets[0].comments.get(&gridcraft_engine::core::CellRef::parse(cell).unwrap()) else { return vec![] };
    std::iter::once((&c.author, &c.text)).chain(c.replies.iter().map(|(a, t)| (a, t))).map(|(a, t)| format!("{a}: {t}")).collect()
}

/// Does it in the tab and sends it; why the server refused it, if it did.
fn does(app: &Shared, file: &str, t: &mut Tab, id: &str, p: serde_json::Value) -> Option<String> {
    edit(app, file, t, id, p);
    loop {
        match next(t) {
            ToClient::Rejected { cseq, why } if cseq == t.cseq => return Some(why),
            ToClient::Applied { seq, client, cseq, change, .. } => {
                t.seq = seq;
                if client != t.name {
                    // This tab puts its own change on first and has no queue to take it back: a reply
                    // to what it just deleted can't be put there. Only the server's copy is looked at.
                    let _ = sync::apply(&mut t.session, &change);
                } else if cseq == t.cseq {
                    return None;
                }
            }
            _ => {}
        }
    }
}

fn thread_id(t: &Tab, cell: &str) -> String {
    t.session.active().unwrap().wb.sheets[0].comments[&gridcraft_engine::core::CellRef::parse(cell).unwrap()].id.clone()
}

/// Deleted from the card, the ribbon or the pane (`seen` is the engine's then): not with a reply
/// that the person never saw.
#[test]
fn note_and_comment_delete_against_an_unseen_reply() {
    let (app, file, _) = app();
    let mut a = join(&app, &file, "a");
    let comment = json!({"cell": "A1", "text": "a's", "author": "A", "new": true});
    assert_eq!(does(&app, &file, &mut a, "review.newComment", comment), None);
    assert_eq!(does(&app, &file, &mut a, "cell.set", json!({"cell": "C1", "input": "before it"})), None);
    let mut b = join(&app, &file, "b");
    assert_eq!(does(&app, &file, &mut b, "review.replyComment", json!({"cell": "A1", "text": "b's", "author": "B"})), None);
    assert_eq!(does(&app, &file, &mut a, "review.deleteComment", json!({"cell": "A1"})), None);
    assert_eq!(entries(&app, &file, "A1"), ["A: a's", "B: b's"]);
    // Nothing went, so Undo is for what a did before.
    press(&app, &file, &mut a, false);
    assert_eq!(answer(&mut a), None);
    assert_eq!(at(&app, &file, "C1"), "");
    assert_eq!(entries(&app, &file, "A1").len(), 2);
    // b has seen both.
    assert_eq!(does(&app, &file, &mut b, "review.deleteComment", json!({"cell": "A1"})), None);
    assert!(entries(&app, &file, "A1").is_empty());
}

/// Every way to delete (right-click and ribbon name no cell, or a range), while b wrote on two of the
/// three notes and put a new one in the range: those stay, the third goes. Seen, a second one takes them.
#[test]
fn note_and_comment_delete_against_unseen_words() {
    for id in ["review.deleteComment", "edit.clearAll", "edit.clearComments"] {
        let (app, file, _) = app();
        let mut a = join(&app, &file, "a");
        for cell in ["A1", "A2", "A3"] {
            assert_eq!(does(&app, &file, &mut a, "review.newNote", json!({"cell": cell, "text": "a's note", "was": ""})), None);
        }
        let mut b = join(&app, &file, "b");
        for (cmd, p) in [
            ("review.newNote", json!({"cell": "A1", "text": "b's words", "was": "a's note"})),
            ("review.newComment", json!({"cell": "A2", "text": "b's comment", "author": "B", "new": true})),
            ("review.newNote", json!({"cell": "A4", "text": "b's own", "was": ""})),
        ] {
            assert_eq!(does(&app, &file, &mut b, cmd, p), None);
        }
        let all = || ["A1", "A2", "A3", "A4"].map(|c| entries(&app, &file, c).len());
        assert_eq!(all(), [1, 2, 1, 1]);
        a.session.execute("selection.set", json!({"range": "A1:A4"})).unwrap();
        assert_eq!(does(&app, &file, &mut a, id, json!({})), None);
        assert_eq!(all(), [1, 2, 0, 1], "{id}: what a never saw stays");
        assert!(entries(&app, &file, "A1")[0].ends_with("b's words"));
        // Undo gives back what went, words and all.
        press(&app, &file, &mut a, false);
        assert_eq!(answer(&mut a), None);
        assert_eq!(all(), [1, 2, 1, 1], "{id}: undone");
        let mut again = join(&app, &file, "again");
        again.session.execute("selection.set", json!({"range": "A1:A4"})).unwrap();
        assert_eq!(does(&app, &file, &mut again, id, json!({})), None);
        assert_eq!(all(), [0, 0, 0, 0], "{id}: as they were seen");
    }
}

/// Resolved by one while the other replies: both are kept, in either order.
#[test]
fn note_and_comment_resolve_against_a_reply() {
    for reply_first in [false, true] {
        let (app, file, _) = app();
        let mut a = join(&app, &file, "a");
        does(&app, &file, &mut a, "review.newComment", json!({"cell": "A1", "text": "a's", "author": "A", "new": true}));
        let mut b = join(&app, &file, "b");
        let of = thread_id(&b, "A1");
        assert_eq!(of, thread_id(&a, "A1"), "the same id in every tab");
        let mut both = [
            ("review.resolveComment", json!({"cell": "A1", "resolved": true, "of": of}), &mut a),
            ("review.replyComment", json!({"cell": "A1", "text": "b's", "author": "B", "of": of}), &mut b),
        ];
        if reply_first {
            both.reverse();
        }
        for (id, p, t) in both {
            assert_eq!(does(&app, &file, t, id, p), None, "{id}");
        }
        assert_eq!(entries(&app, &file, "A1"), ["A: a's", "B: b's"]);
    }
}

/// A reply to a thread that was deleted in another tab, with one that looks the same in its place.
#[test]
fn note_and_comment_a_late_reply_never_reaches_the_next_thread() {
    let (app, file, _) = app();
    let mut a = join(&app, &file, "a");
    for cell in ["A1", "A2"] {
        does(&app, &file, &mut a, "review.newNote", json!({"cell": cell, "text": "check", "was": ""}));
        does(&app, &file, &mut a, "review.newComment", json!({"cell": cell, "text": "why?", "author": "A", "new": true}));
    }
    let mut late = join(&app, &file, "late");
    let (one, two) = (thread_id(&late, "A1"), thread_id(&late, "A2"));
    assert_ne!(one, two);
    does(&app, &file, &mut a, "review.deleteComment", json!({"cell": "A1"}));
    a.session.execute("edit.cut", json!({"range": "A2"})).unwrap();
    does(&app, &file, &mut a, "edit.paste", json!({"at": "A1"}));
    let before = entries(&app, &file, "A1");
    assert_eq!(before.len(), 2, "control: the other thread is there now: {before:?}");
    let why = does(&app, &file, &mut late, "review.replyComment", json!({"cell": "A1", "text": "late", "author": "A", "of": one}));
    assert!(why.is_some(), "said");
    assert_eq!(entries(&app, &file, "A1"), before);
}

/// The next change that reaches the tab, in the server's own words; it is on the tab's screen then.
fn change_as_sent(t: &mut Tab) -> String {
    let end = Instant::now() + Duration::from_secs(60);
    while Instant::now() < end {
        let Ok(raw) = t.rx.try_recv() else {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        if let ToClient::Applied { seq, client, change, .. } = serde_json::from_str(&raw).unwrap() {
            if client != t.name {
                sync::apply(&mut t.session, &change).unwrap();
            }
            t.seq = seq;
            return raw;
        }
    }
    panic!("{}: no change came", t.name);
}

/// Card 706: what a page hears of an undo, hers and somebody else's. The page's own tests play these
/// answers (`undo_answers.json`, place_tests.rs of the app), so the file must hold what this server really
/// says; only the sheets and numbers in it may be older.
#[test]
fn undo_answers_are_the_ones_the_page_is_tested_with() {
    let (app, file, _) = app();
    let mut ben = join(&app, &file, "ben");
    for row in 3..=6 {
        typed(&app, &file, &mut ben, &format!("A{row}"), &format!("n{row}"));
        change_as_sent(&mut ben);
    }
    let mut ada = join(&app, &file, "ada");
    let start: serde_json::Value = serde_json::from_str(sync::workbook_json(&ada.session.active().unwrap().wb).get()).unwrap();
    let mut said = serde_json::Map::new();
    let sort = json!({"range": "A1:B6", "header": true, "keys": [{"column": "A", "order": "desc"}]});
    for (what, hers, id, p) in [
        ("her own value", true, "cell.set", json!({"cell": "A7", "input": "x"})),
        ("a value of somebody else", false, "cell.set", json!({"cell": "A7", "input": "x"})),
        ("a row put in", false, "home.insertRows", json!({"rows": "2:2"})),
        ("a row taken out", false, "home.deleteRows", json!({"rows": "3:3"})),
        ("a sort", false, "data.sort", sort),
    ] {
        let mut heard = Vec::new();
        for step in ["do", "undo", "redo", "undo"] {
            let t = if hers { &mut ada } else { &mut ben };
            match step {
                "do" => edit(&app, &file, t, id, p.clone()),
                _ => drop(press(&app, &file, t, step == "redo")),
            }
            change_as_sent(&mut ben);
            heard.push(change_as_sent(&mut ada));
        }
        said.insert(what.into(), heard.into());
    }
    let now = json!({"start": start, "said": said});
    let recorded: serde_json::Value = serde_json::from_str(include_str!("../../sync/src/undo_answers.json")).unwrap();
    let without_sheets = |all: &serde_json::Value| {
        let mut said = all["said"].clone();
        for m in said.as_object_mut().into_iter().flat_map(|o| o.values_mut()).flat_map(|v| v.as_array_mut().unwrap()) {
            *m = serde_json::from_str(m.as_str().unwrap()).unwrap();
            // Differ from run to run, and with the engine.
            for part in ["/c/seq", "/c/change/c/fp"] {
                m.pointer_mut(part).map(serde_json::Value::take);
            }
            if let Some(patch) = m.pointer_mut("/c/change/c/patch") {
                *patch = json!({"by": patch["by"]});
            }
        }
        said
    };
    assert!(without_sheets(&now) == without_sheets(&recorded), "undo_answers.json should be:\n{now}\n");
}

#[path = "live_undo_moved_tests.rs"]
mod moved;
