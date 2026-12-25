//! Card 401 S2b: a change sent again because its answer was lost is never done twice, also when the
//! server restarted in between, and a tab is told what became of what it sent.
use std::path::Path;
use std::time::SystemTime;

use super::*;

#[path = "live_points_tests.rs"]
mod points;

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
    ToServer::Change { cseq: t.cseq, base: t.seq, made: Some(t.seq), change }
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
    loop {
        match next(t) {
            ToClient::Applied { seq, .. } => t.seq = seq,
            ToClient::Saved { .. } => return,
            _ => {}
        }
    }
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

/// When the file on the disk was last written.
fn written(path: &Path, at: SystemTime) {
    std::fs::File::options().write(true).open(path).unwrap().set_modified(at).unwrap();
}

/// A .csv holds no numbers: whatever may be in it, by when it was written, it can't tell about.
#[test]
fn taken_a_file_that_can_not_hold_it_says_it_can_not_tell() {
    let (app, file, dir) = app();
    written(&dir.join("t.csv"), SystemTime::now() - Duration::from_secs(3600));
    let mut a = join(&app, &file, "a");
    a.cseq = a.done.upto;
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "C1", "input": "1"}));
    take_applied(&mut a);
    app.rooms.stop(&app, Duration::from_secs(60));
    let (app, file) = serve(&dir);
    let again = join(&app, &file, "a");
    assert!(unsure(&again.done, a.cseq), "{:?} {}", again.done, a.cseq);
}

/// A file without the numbers (from before this, or uploaded): what was numbered after it was
/// written is not in it, however often it is opened, so nothing typed into a dead line is lost.
#[test]
fn taken_a_file_not_written_since_does_not_have_the_change() {
    let hour = Duration::from_secs(3600);
    for at in [SystemTime::now() - hour, SystemTime::now(), SystemTime::now() + hour * 100] {
        let dir = folder();
        written(&dir.join("t.xlsx"), at);
        let (app, file) = serve(&dir);
        let mut a = join(&app, &file, "a");
        a.cseq = a.done.upto;
        let never_got_there = row(&mut a);
        let (app, file) = serve(&dir);
        let mut again = join(&app, &file, "a");
        if at <= SystemTime::now() {
            assert!(!unsure(&again.done, a.cseq), "{:?} {}", again.done, a.cseq);
        }
        // A time to come is not believed: numbers stay ones the server can keep.
        says(&app, &file, "a", &never_got_there);
        until(&mut again, a.cseq);
        assert_eq!(x_at(&app, &file), 2);
    }
}

/// A made-up number in the file: not understood, and the file can still be edited.
#[test]
fn taken_a_number_far_ahead_in_the_file_shuts_nobody_out() {
    let ahead = sync::taken::MAX_NUMBER;
    for made_up in [sync::taken::Taken { forgot: ahead, tabs: Vec::new() }, sync::taken::Taken { forgot: 1, tabs: vec![("00aa".into(), ahead)] }] {
        let dir = folder();
        let (mut wb, _) = gridcraft_engine::io::open_bytes("t.xlsx", &std::fs::read(dir.join("t.xlsx")).unwrap()).unwrap();
        sync::taken::put(&mut wb, &made_up);
        std::fs::write(dir.join("t.xlsx"), gridcraft_engine::io::save_bytes(&wb, "t.xlsx").unwrap()).unwrap();
        let (app, file) = serve(&dir);
        let mut a = join(&app, &file, "a");
        assert!(a.done.upto > 1 && a.done.upto < ahead, "{:?}", a.done);
        a.cseq = a.done.upto;
        let m = row(&mut a);
        says(&app, &file, "a", &m);
        until(&mut a, m_number(&m));
        assert_eq!(x_at(&app, &file), 2);
    }
}

fn m_number(m: &ToServer) -> u64 {
    let ToServer::Change { cseq, .. } = m else { panic!("a change") };
    *cseq
}

/// Two people whose tabs have the same id (a made-up one): each has their own numbers.
#[test]
fn taken_is_kept_per_person_and_tab() {
    let (app, file, _dir) = app_with(true);
    let person = |name: &str| crate::auth::add(&app.store, name, name, "a long password").unwrap();
    let (ada, ben) = (person("ada"), person("ben"));
    let people = vec![("ada".to_string(), crate::sharing::Role::Edit), ("ben".to_string(), crate::sharing::Role::Edit)];
    let share = crate::sharing::Share { people, link: crate::sharing::Role::None, ..Default::default() };
    crate::sharing::set(&app.store, crate::sharing::Item::File(&file), &share).unwrap();
    let mut a = join_as(&app, &file, "c1", "tab", Some(ada.clone()), true);
    a.cseq = a.done.upto;
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "B1", "input": "ada"}));
    take_applied(&mut a);
    let b = join_as(&app, &file, "c2", "tab", Some(ben), true);
    assert_eq!(b.done.upto, a.done.upto, "nothing of ben's was taken");
    assert!(!a.rx.is_closed(), "and ada's connection stays");
    assert_eq!(join_as(&app, &file, "c3", "tab", Some(ada), true).done, sync::taken::Done { upto: a.cseq, ..Default::default() });
}

/// Someone who could edit until now: a change refused for that is told again like any other, or
/// the next one taken would count it as taken too.
#[test]
fn taken_a_change_refused_as_view_only_is_not_counted_as_taken() {
    use crate::sharing::{Item, Role, Share};
    let (app, file, _dir) = app_with(true);
    crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
    let bob = crate::auth::add(&app.store, "bob", "Bob", "a long password").unwrap();
    let share = |role: Role| {
        let share = Share { people: vec![("bob".to_string(), role)], link: Role::None, ..Default::default() };
        crate::sharing::set(&app.store, Item::File(&file), &share).unwrap();
        app.rooms.recheck_access();
    };
    share(Role::Edit);
    let mut b = join_as(&app, &file, "c1", "tab", Some(bob.clone()), true);
    let welcome = |b: &mut Tab| while !matches!(next(b), ToClient::Welcome { .. }) {};
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "A1", "input": "b"}));
    take_applied(&mut b);
    share(Role::View);
    welcome(&mut b);
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "A2", "input": "b"}));
    while !matches!(next(&mut b), ToClient::Rejected { cseq: 2, .. }) {}
    share(Role::Edit);
    welcome(&mut b);
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "A3", "input": "b"}));
    leave(&app, &file, "c1");
    let done = join_as(&app, &file, "c2", "tab", Some(bob), true).done;
    assert_eq!((done.upto, done.refused), (3, vec![(2, gridcraft_engine::VIEW_ONLY.to_string())]));
}

/// Board card: after "Couldn't save", opening or reloading the sheet said "Saved".
#[test]
fn taken_a_tab_that_joins_hears_that_the_file_is_not_saved_and_why() {
    let (app, file, dir) = app();
    let mut a = join(&app, &file, "a");
    assert_eq!(a.dirty, (false, None));
    let versions = dir.join(".starsheets/versions");
    let _ = std::fs::remove_dir_all(&versions);
    std::fs::create_dir_all(dir.join(".starsheets")).unwrap();
    std::fs::write(&versions, "in the way").unwrap();
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "C1", "input": "1"}));
    take_applied(&mut a);
    assert_eq!(join(&app, &file, "b").dirty, (true, None), "not saved yet, nothing went wrong");
    let why = loop {
        if let ToClient::NotSaved { why } = next(&mut a) {
            break why;
        }
    };
    assert!(!why.is_empty() && !why.starts_with("Couldn't save"), "{why}");
    let mut c = join(&app, &file, "c");
    assert_eq!(c.dirty, (true, Some(why)));
    std::fs::remove_file(&versions).unwrap();
    saved(&mut c);
    assert_eq!(join(&app, &file, "d").dirty, (false, None));
}

/// The file `bytes`, with another sheet name: as edited in Excel.
fn theirs(bytes: &[u8]) -> Vec<u8> {
    let (mut wb, _) = gridcraft_engine::io::open_bytes("t.xlsx", bytes).unwrap();
    let mut sh = (*wb.sheets[0]).clone();
    sh.name = "Theirs".into();
    wb.sheets[0] = Arc::new(sh);
    gridcraft_engine::io::save_bytes(&wb, "t.xlsx").unwrap()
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
    // Edited in Excel while the change, done again, is unsaved here: it is in before their file comes.
    // The other order is `taken_a_change_that_comes_after_the_other_file_is_refused_and_told`.
    let theirs = theirs(&one);
    let second = row(&mut c);
    says(&app, &file, "a", &second);
    until(&mut c, 2);
    std::fs::write(dir.join("t.xlsx"), theirs).unwrap();
    while !matches!(next(&mut c), ToClient::Reset { .. }) {}
    leave(&app, &file, "a");
    let mut d = join(&app, &file, "a");
    assert_eq!(d.done, sync::taken::Done { upto: 1, ..Default::default() });
    assert_eq!(app.rooms.live_workbook(&file).unwrap().sheets[0].name, "Theirs");
    let second = row(&mut d);
    says(&app, &file, "a", &second);
    until(&mut d, 2);
    assert_eq!(x_at(&app, &file), 3);
}

/// Made on the file as it was, but it comes when the one edited in Excel is open already.
#[test]
fn taken_a_change_that_comes_after_the_other_file_is_refused_and_told() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let mut a = join(&app, &file, "a");
    let late = row(&mut a);
    std::fs::write(dir.join("t.xlsx"), theirs(&std::fs::read(dir.join("t.xlsx")).unwrap())).unwrap();
    while !matches!(next(&mut a), ToClient::Reset { .. }) {}
    says(&app, &file, "a", &late);
    leave(&app, &file, "a");
    let done = join(&app, &file, "a").done;
    assert_eq!((done.upto, done.refused), (1, vec![(1, sync::MOVED.to_string())]));
    assert_eq!(x_at(&app, &file), 1);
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
    let two_days = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as u64 + 2 * 86_400_000;
    for last in [two_days, sync::taken::MAX_NUMBER] {
        a.cseq = last;
        let m = row(&mut a);
        says(&app, &file, "a", &m);
        while !matches!(next(&mut a), ToClient::Rejected { .. }) {}
    }
    assert_eq!(x_at(&app, &file), 1);
}

/// The marks of a file written `ago`, and what a change numbered now is for a tab they don't know.
#[test]
fn taken_the_clock_of_the_disk_may_be_behind_ours() {
    let now = SystemTime::now();
    let marks = super::super::taken::Marks::of(None, Some(now - Duration::from_secs(30)));
    let numbered_now = now.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as u64;
    assert!(unsure(&marks.done("tab"), numbered_now), "it may be in the file");
}

/// Refusals are kept for a while only: of the older ones the tab hears that it can't be told.
#[test]
fn taken_of_many_refusals_the_oldest_can_not_be_told_about() {
    let mut marks = super::super::taken::Marks::of(Some(Default::default()), None);
    for n in 1..=20 {
        marks.answered("tab", n, Some(("no", n)), |_| true);
    }
    let done = marks.done("tab");
    assert_eq!((done.upto, done.unsure_to, done.refused.len()), (20, 0, 20));
    for n in 21..=22 {
        marks.answered("tab", n, Some(("no", n)), |_| true);
    }
    let done = marks.done("tab");
    assert_eq!((done.upto, done.unsure_to), (22, 2));
    assert_eq!(done.refused.iter().map(|(n, _)| *n).collect::<Vec<_>>(), (3..=22).collect::<Vec<_>>());
}

/// Someone who has only this file shared with them reads why it isn't saved without the folders
/// it is in, when it happens and on opening it; whose file it is reads it whole.
#[test]
fn taken_why_it_is_not_saved_names_no_folder_of_someone_else() {
    use crate::sharing::{Item, Role, Share, set};
    let dir = crate::testapp::temp_folder("starsheets-reason");
    std::fs::create_dir_all(dir.join("ada/Private")).unwrap();
    std::fs::write(dir.join("ada/Private/t.csv"), "a,b\n").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let file = store.synced_index().unwrap().keys().next().unwrap().clone();
    let app = Arc::new(App::for_test(store).base(dir.clone()).location(String::new()).auth(true).build());
    let person = |name: &str| crate::auth::add(&app.store, name, name, "a long password").unwrap();
    // The first account owns the server and may read everything.
    let (_, ada, bob) = (person("boss"), person("ada"), person("bob"));
    let people = vec![("ada".to_string(), Role::Edit), ("bob".to_string(), Role::Edit)];
    set(&app.store, Item::File(&file), &Share { people, link: Role::None, ..Default::default() }).unwrap();
    const WHY: &str = "ada/Private/t.csv is locked";
    set_on_save(&dir, || Err(WHY.into()));
    let mut a = join_as(&app, &file, "c1", "a", Some(ada.clone()), true);
    let mut b = join_as(&app, &file, "c2", "b", Some(bob.clone()), true);
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "C1", "input": "1"}));
    let told = |t: &mut Tab| loop {
        if let ToClient::NotSaved { why } = next(t) {
            break why;
        }
    };
    assert_eq!(told(&mut a), WHY);
    let bobs = told(&mut b);
    assert!(!bobs.contains("Private") && bobs.ends_with("t.csv is locked"), "{bobs}");
    assert_eq!(join_as(&app, &file, "c3", "a2", Some(ada), true).dirty, (true, Some(WHY.into())));
    assert_eq!(join_as(&app, &file, "c4", "b2", Some(bob), true).dirty, (true, Some(bobs)));
}

/// It couldn't be saved, then it was changed outside: the changes made here are in a copy and
/// the file is opened again. Nothing is unsaved then, and the line must say so.
#[test]
fn taken_after_a_change_outside_the_line_says_saved_again() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let theirs = std::fs::read(dir.join("t.xlsx")).unwrap();
    set_on_save(&dir, || Err("disk full".into()));
    let mut a = join(&app, &file, "a");
    let m = row(&mut a);
    says(&app, &file, "a", &m);
    while !matches!(next(&mut a), ToClient::NotSaved { .. }) {}
    std::fs::write(dir.join("t.xlsx"), &theirs).unwrap();
    while !matches!(next(&mut a), ToClient::Reset { .. }) {}
    let after = next(&mut a);
    assert!(matches!(after, ToClient::Saved { .. }), "{after:?}");
    assert_eq!(join(&app, &file, "b").dirty, (false, None));
}

/// Getting the whole file sets the line to "Saving": with nothing to save the tab hears so, with
/// something it does not.
#[test]
fn taken_after_getting_the_whole_file_the_line_is_right() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let mut a = join(&app, &file, "a");
    says(&app, &file, "a", &ToServer::Resync);
    assert!(matches!(next(&mut a), ToClient::Reset { .. }));
    let after = next(&mut a);
    assert!(matches!(after, ToClient::Saved { .. }), "{after:?}");
    set_on_save(&dir, || Err("disk full".into()));
    let m = row(&mut a);
    says(&app, &file, "a", &m);
    while !matches!(next(&mut a), ToClient::NotSaved { .. }) {}
    says(&app, &file, "a", &ToServer::Resync);
    assert!(matches!(next(&mut a), ToClient::Reset { .. }));
    let end = made(&mut a, "cell.set", json!({"cell": "C1", "input": "end"}));
    says(&app, &file, "a", &end);
    let all = until(&mut a, 2);
    assert!(!all.iter().any(|m| matches!(m, ToClient::Saved { .. })), "{all:?}");
}

/// A change made while the file is being written is not in it: "Saved" waits for the next save.
#[test]
fn taken_saved_is_said_only_when_nothing_is_unsaved() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let dir = folder();
    let (app, file) = serve(&dir);
    let (begun, may_end) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (b, m) = (begun.clone(), may_end.clone());
    set_on_save(&dir, move || {
        let mine = b.fetch_add(1, Ordering::SeqCst) + 1;
        wait_until(|| m.load(Ordering::SeqCst) >= mine);
        Ok(())
    });
    let mut a = join(&app, &file, "a");
    let first = row(&mut a);
    says(&app, &file, "a", &first);
    wait_until(|| begun.load(Ordering::SeqCst) == 1);
    let second = row(&mut a);
    says(&app, &file, "a", &second);
    until(&mut a, 2);
    may_end.store(1, Ordering::SeqCst);
    wait_until(|| begun.load(Ordering::SeqCst) == 2);
    assert_eq!(begun.load(Ordering::SeqCst), 2, "it is saved again");
    let early: Vec<String> = std::iter::from_fn(|| a.rx.try_recv().ok()).filter(|m| m.contains("\"saved\"")).collect();
    assert!(early.is_empty(), "{early:?}");
    may_end.store(2, Ordering::SeqCst);
    saved(&mut a);
    assert_eq!(join(&app, &file, "b").dirty, (false, None));
}
