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
    typed(&app, &file, &mut a, "C1", "one");
    typed(&app, &file, &mut b, "C1", "ben");
    press(&app, &file, &mut a, false);
    assert_eq!(answer(&mut a).as_deref(), Some(sync::UNDO_CHANGED));
    typed(&app, &file, &mut b, "C3", "ben");
    take_applied(&mut a);
    press(&app, &file, &mut a, false);
    let again = join_as(&app, &file, "c2", "tab", None, true);
    assert_eq!(again.done.refused, [(3, sync::UNDO_CHANGED.to_string())]);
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
