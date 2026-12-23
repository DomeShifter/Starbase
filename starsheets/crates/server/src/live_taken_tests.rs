//! Card 401 S2b: a change sent again because its answer was lost is never done twice, also when the
//! server restarted in between, and a tab is told what became of what it sent.
use std::path::Path;

use super::*;

/// A server on this folder (another one: as after a restart) and the id of its file.
fn serve(dir: &Path) -> (Shared, String) {
    let store = Store { root: dir.to_path_buf(), keep: 3, spaces: false };
    let id = store.synced_index().unwrap().keys().next().unwrap().clone();
    let app = Arc::new(App::for_test(store).base(dir.to_path_buf()).location(String::new()).auth(false).build());
    (app, id)
}

/// A folder with one spreadsheet, "x" in A1.
fn folder() -> std::path::PathBuf {
    let dir = crate::testapp::temp_folder("starsheets-taken");
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    s.execute("cell.set", json!({"cell": "A1", "input": "x"})).unwrap();
    let wb = s.active().unwrap().wb.clone();
    std::fs::write(dir.join("t.xlsx"), gridcraft_engine::io::save_bytes(&wb, "t.xlsx").unwrap()).unwrap();
    dir
}

/// The folder as it is this moment, on a disk of its own: the server was killed.
fn killed(dir: &Path) -> std::path::PathBuf {
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap().flatten() {
            let to = to.join(e.file_name());
            if e.path().is_dir() { copy(&e.path(), &to) } else { std::fs::copy(e.path(), &to).map(|_| ()).unwrap() }
        }
    }
    let to = crate::testapp::temp_folder("starsheets-killed");
    copy(dir, &to);
    to
}

/// The change this command makes, not sent.
fn made(t: &mut Tab, id: &str, p: serde_json::Value) -> ToServer {
    t.session.execute(id, p).unwrap();
    let st = t.session.sync_log.replace(Vec::new()).unwrap().pop().unwrap();
    let fp = sync::change_fingerprint(&st.before, &st.after);
    let change = Change::Cmd { sheet: st.sheet, sel: st.selection, id: st.id, params: st.params, locale: sync::InputLocale::current(), fp };
    t.cseq += 1;
    ToServer::Change { cseq: t.cseq, base: t.seq, change }
}

fn row(t: &mut Tab) -> ToServer {
    made(t, "home.insertRows", json!({"rows": "1:1"}))
}

fn says(app: &Shared, file: &str, conn: &str, msg: &ToServer) {
    app.rooms.send(app, file, RoomMsg::From { client: conn.into(), msg: msg.clone() });
}

/// In which row "x" is now: one lower for each row put in.
fn x_at(app: &Shared, file: &str) -> usize {
    let wb = app.rooms.live_workbook(file).unwrap();
    (1..20).find(|r| wb.sheets[0].value(gridcraft_engine::core::CellRef::parse(&format!("A{r}")).unwrap()).to_text().unwrap() == "x").unwrap()
}

fn saved(t: &mut Tab) {
    while !matches!(next(t), ToClient::Saved { .. }) {}
}

/// Everything the tab was sent, up to the answer to `cseq`.
fn until(t: &mut Tab, cseq: u64) -> Vec<ToClient> {
    let mut all = Vec::new();
    loop {
        let m = next(t);
        let last = matches!(&m, ToClient::Applied { cseq: c, .. } if *c == cseq);
        all.push(m);
        if last {
            return all;
        }
    }
}

fn unsure(done: &sync::taken::Done, cseq: u64) -> bool {
    cseq <= done.unsure_to && done.upto >= done.unsure_to
}

#[test]
fn taken_ten_repeats_on_one_connection_do_nothing_and_bring_no_welcome() {
    let (app, file) = serve(&folder());
    let mut a = join(&app, &file, "a");
    let m = row(&mut a);
    for _ in 0..11 {
        says(&app, &file, "a", &m);
    }
    let end = made(&mut a, "cell.set", json!({"cell": "C1", "input": "end"}));
    says(&app, &file, "a", &end);
    let all = until(&mut a, 2);
    assert_eq!(all.iter().filter(|m| matches!(m, ToClient::Applied { .. })).count(), 2, "{all:?}");
    assert!(!all.iter().any(|m| matches!(m, ToClient::Welcome { .. } | ToClient::Reset { .. })), "{all:?}");
    assert_eq!(x_at(&app, &file), 2);
}

#[test]
fn taken_a_returning_tab_hears_what_was_taken() {
    let (app, file) = serve(&folder());
    let mut a = join_as(&app, &file, "c1", "tab", None, true);
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "B1", "input": "1"}));
    let m = row(&mut a);
    says(&app, &file, "c1", &m);
    leave(&app, &file, "c1");
    let again = join_as(&app, &file, "c2", "tab", None, true);
    assert_eq!(again.done, sync::taken::Done { upto: 2, ..Default::default() });
    // Somebody else's tab learns nothing of it.
    let other = join_as(&app, &file, "c3", "other", None, true);
    assert_ne!(other.done.upto, 2);
}

/// What the old connection still brings after the tab came back would be on its screen twice.
#[test]
fn taken_late_data_of_the_older_connection_counts_for_nothing() {
    let (app, file) = serve(&folder());
    let mut old = join_as(&app, &file, "c1", "tab", None, true);
    let m = row(&mut old);
    let mut new = join_as(&app, &file, "c2", "tab", None, true);
    says(&app, &file, "c1", &m);
    says(&app, &file, "c2", &m);
    until(&mut new, 1);
    assert_eq!(x_at(&app, &file), 2);
    wait_until(|| matches!(old.rx.try_recv(), Err(tokio::sync::mpsc::error::TryRecvError::Disconnected)));
    assert!(old.rx.is_closed(), "the older connection is let go");
}

#[test]
fn taken_is_known_after_a_restart() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let mut a = join(&app, &file, "a");
    let m = row(&mut a);
    says(&app, &file, "a", &m);
    until(&mut a, 1);
    assert_eq!(app.rooms.stop(&app, Duration::from_secs(60)).saved, 1);
    let (app, file) = serve(&dir);
    let a = join(&app, &file, "a");
    assert_eq!(a.done, sync::taken::Done { upto: 1, ..Default::default() });
    // The file has the numbers, by a short hash; no tab gets them.
    let bytes = std::fs::read(dir.join("t.xlsx")).unwrap();
    let mut wb = gridcraft_engine::io::open_bytes("t.xlsx", &bytes).unwrap().0;
    let taken = sync::taken::take(&mut wb).expect("in the file");
    assert_eq!(taken.tabs.len(), 1);
    assert!(taken.tabs[0].0.len() == 16 && taken.tabs[0].0.chars().all(|c| c.is_ascii_hexdigit()), "{taken:?}");
    assert!(!sync::workbook_json(&a.session.active().unwrap().wb).get().contains("taken"));
    assert!(!sync::workbook_json(&app.rooms.live_workbook(&file).unwrap()).get().contains("taken"));
}

/// Killed after answering but before saving: the file has the first change only, and says so.
#[test]
fn taken_fits_the_file_after_a_crash() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let mut a = join(&app, &file, "a");
    let first = row(&mut a);
    says(&app, &file, "a", &first);
    saved(&mut a);
    let second = row(&mut a);
    says(&app, &file, "a", &second);
    until(&mut a, 2);
    let (app, file) = serve(&killed(&dir));
    let mut a = join(&app, &file, "a");
    assert_eq!(a.done, sync::taken::Done { upto: 1, ..Default::default() });
    says(&app, &file, "a", &second);
    until(&mut a, 2);
    assert_eq!(x_at(&app, &file), 3);
}

#[test]
fn taken_a_file_that_can_not_hold_it_says_it_can_not_tell() {
    let (app, file, dir) = app();
    let mut a = join(&app, &file, "a");
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "C1", "input": "1"}));
    take_applied(&mut a);
    app.rooms.stop(&app, Duration::from_secs(60));
    let (app, file) = serve(&dir);
    let a = join(&app, &file, "a");
    assert!(unsure(&a.done, 1), "{:?}", a.done);
}

/// Saved in Excel (which keeps the section) while a change is only in the room: that one is not
/// in the new file. And a version put back brings the numbers of its own time.
#[test]
fn taken_follows_the_file_that_is_opened() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let mut a = join(&app, &file, "a");
    let first = row(&mut a);
    says(&app, &file, "a", &first);
    saved(&mut a);
    let one = std::fs::read(dir.join("t.xlsx")).unwrap();
    let second = row(&mut a);
    says(&app, &file, "a", &second);
    saved(&mut a);
    leave(&app, &file, "a");
    let b = join(&app, &file, "a");
    assert_eq!(b.done.upto, 2);
    // The version from before the second change.
    std::fs::write(dir.join("t.xlsx"), &one).unwrap();
    app.rooms.replaced(&file);
    leave(&app, &file, "a");
    let mut c = join(&app, &file, "a");
    assert_eq!(c.done, sync::taken::Done { upto: 1, ..Default::default() });
    // Edited in Excel while the change is unsaved here.
    says(&app, &file, "a", &second);
    let (mut wb, _) = gridcraft_engine::io::open_bytes("t.xlsx", &one).unwrap();
    wb.sheets[0] = Arc::new({
        let mut sh = (*wb.sheets[0]).clone();
        sh.name = "Theirs".into();
        sh
    });
    std::fs::write(dir.join("t.xlsx"), gridcraft_engine::io::save_bytes(&wb, "t.xlsx").unwrap()).unwrap();
    while !matches!(next(&mut c), ToClient::Reset { .. }) {}
    leave(&app, &file, "a");
    let mut d = join(&app, &file, "a");
    assert_eq!(d.done, sync::taken::Done { upto: 1, ..Default::default() });
    assert_eq!(app.rooms.live_workbook(&file).unwrap().sheets[0].name, "Theirs");
    says(&app, &file, "a", &second);
    until(&mut d, 2);
    assert_eq!(x_at(&app, &file), 3);
}

/// More tabs than are remembered: one still open is never forgotten, however old; a closed one is,
/// and is told that it can't be known.
#[test]
fn taken_forgets_the_tab_used_longest_ago_never_an_open_one() {
    let (app, file) = serve(&folder());
    let mut open = join(&app, &file, "open");
    edit(&app, &file, &mut open, "cell.set", json!({"cell": "B1", "input": "1"}));
    for i in 0..=sync::taken::MAX_TABS {
        let name = format!("t{i}");
        let mut t = join(&app, &file, &name);
        // The first of them has the highest number: age counts, not the number.
        t.cseq = if i == 0 { 5000 } else { 100 };
        edit(&app, &file, &mut t, "cell.set", json!({"cell": "B2", "input": name}));
        leave(&app, &file, &name);
    }
    leave(&app, &file, "open");
    assert_eq!(join(&app, &file, "open").done, sync::taken::Done { upto: 1, ..Default::default() });
    let gone = join(&app, &file, "t0").done;
    assert!(unsure(&gone, 5001), "{gone:?}");
    assert_eq!(join(&app, &file, &format!("t{}", sync::taken::MAX_TABS)).done.upto, 101);
}

/// The answer that got lost was a refusal.
#[test]
fn taken_a_lost_refusal_is_told_again_until_it_was_heard() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let (mut a, mut b) = (join(&app, &file, "a"), join(&app, &file, "b"));
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "B2", "input": "ben's"}));
    take_applied(&mut b);
    a.session.execute("edit.copy", json!({"range": "A1"})).unwrap();
    a.session.sync_log = Some(Vec::new());
    edit(&app, &file, &mut a, "edit.paste", json!({"at": "D4"}));
    leave(&app, &file, "a");
    let again = join(&app, &file, "a");
    assert_eq!((again.done.upto, again.done.unsure_to), (1, 0));
    assert_eq!(again.done.refused, [(1, sync::LATE_OTHERS.to_string())]);
    // Restarted before it heard: that it was refused is not in the file, only that it can't tell.
    saved(&mut b);
    let (other, id) = serve(&killed(&dir));
    assert!(unsure(&join(&other, &id, "a").done, 1));
    // It goes on after hearing.
    leave(&app, &file, "a");
    let mut a = join(&app, &file, "a");
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "C1", "input": "on"}));
    leave(&app, &file, "a");
    assert_eq!(join(&app, &file, "a").done, sync::taken::Done { upto: 2, ..Default::default() });
}

/// The server asks for a change as whole sheets, and that is too big to send.
#[test]
fn taken_a_change_the_tab_gave_up_does_not_shut_it_out() {
    let (app, file) = serve(&folder());
    let mut a = join(&app, &file, "a");
    let mut m = made(&mut a, "cell.set", json!({"cell": "B1", "input": "big"}));
    if let ToServer::Change { change: Change::Cmd { fp, .. }, .. } = &mut m {
        *fp = "another".into();
    }
    says(&app, &file, "a", &m);
    while !matches!(next(&mut a), ToClient::NeedState { cseq: 1 }) {}
    says(&app, &file, "a", &ToServer::Dropped { cseq: 9 });
    let early = made(&mut a, "cell.set", json!({"cell": "B2", "input": "waits"}));
    says(&app, &file, "a", &early);
    says(&app, &file, "a", &ToServer::Dropped { cseq: 1 });
    says(&app, &file, "a", &early);
    let all = until(&mut a, 2);
    assert_eq!(all.iter().filter(|m| matches!(m, ToClient::Applied { .. })).count(), 1, "not while the server waited: {all:?}");
}

#[test]
fn taken_a_number_no_tab_can_have_is_refused() {
    let (app, file) = serve(&folder());
    let mut a = join(&app, &file, "a");
    a.cseq = sync::taken::MAX_NUMBER;
    let m = row(&mut a);
    says(&app, &file, "a", &m);
    while !matches!(next(&mut a), ToClient::Rejected { .. }) {}
    assert_eq!(x_at(&app, &file), 1);
}
