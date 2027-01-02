use super::*;
use crate::App;
use crate::store::Store;
use serde_json::json;
use std::collections::HashMap;
use tokio::sync::mpsc::UnboundedReceiver;

#[path = "live_counted_tests.rs"]
mod counted;
#[path = "live_csv_text_tests.rs"]
mod csv_text;
#[path = "live_late_value_tests.rs"]
mod late_value;
#[path = "live_one_sheet_tests.rs"]
pub(crate) mod one_sheet;
#[path = "live_replaced_tests.rs"]
mod replaced;
#[path = "live_stale_tests.rs"]
mod stale;
#[path = "live_taken_tests.rs"]
mod taken;
#[path = "live_undo_tests.rs"]
mod undo;

type SaveHook = Arc<dyn Fn() -> Result<(), String> + Send + Sync>;

/// Test hook, by storage folder: runs before a spreadsheet is written, and may wait or say why
/// it can't be (the tests run as root, so a read-only folder would not stop them).
static ON_SAVE: Mutex<Vec<(std::path::PathBuf, SaveHook)>> = Mutex::new(Vec::new());

pub(crate) fn on_save(root: &std::path::Path) -> Result<(), String> {
    let hook = ON_SAVE.lock().unwrap().iter().rev().find(|(dir, _)| dir == root).map(|(_, hook)| hook.clone());
    hook.map_or(Ok(()), |hook| hook())
}

fn set_on_save(root: &std::path::Path, hook: impl Fn() -> Result<(), String> + Send + Sync + 'static) {
    ON_SAVE.lock().unwrap().push((root.to_path_buf(), Arc::new(hook)));
}

pub(crate) struct Tab {
    name: String,
    pub(crate) rx: UnboundedReceiver<String>,
    pub(crate) session: Session,
    pub(crate) seq: u64,
    cseq: u64,
    /// What the Welcome said became of its changes.
    done: sync::taken::Done,
    /// Whether it said the file is not saved yet, and why saving failed.
    dirty: (bool, Option<String>),
    /// Who-is-here messages, kept aside.
    seen: Vec<ToClient>,
}

/// Polls until the condition holds (at most 60 s: 10 were too few on a machine with every core busy): the room saves
/// on its own thread, and a fixed sleep flakes under load.
pub(crate) fn wait_until(mut cond: impl FnMut() -> bool) {
    let end = std::time::Instant::now() + Duration::from_secs(60);
    while !cond() && std::time::Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub(crate) fn app() -> (Shared, String, std::path::PathBuf) {
    app_with(false)
}

/// A test server with one file; `auth`: sign-in on (people and sharing apply).
fn app_with(auth: bool) -> (Shared, String, std::path::PathBuf) {
    app_named(auth, "t.csv")
}

pub(crate) fn app_named(auth: bool, file_name: &str) -> (Shared, String, std::path::PathBuf) {
    let dir = crate::testapp::temp_folder("starsheets-live");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(file_name), "a,b\n1,2\n").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let id = store.synced_index().unwrap().keys().next().unwrap().clone();
    let app = Arc::new(App::for_test(store).base(dir.clone()).location(String::new()).auth(auth).build());
    (app, id, dir)
}

/// [`next`] without "saved": the room says that on its own clock (SAVE_IDLE), so on a busy machine it
/// comes before whatever a test waits for.
pub(crate) fn next_but_saved(t: &mut Tab) -> ToClient {
    loop {
        match next(t) {
            ToClient::Saved { .. } => {}
            m => return m,
        }
    }
}

#[track_caller]
pub(crate) fn next(t: &mut Tab) -> ToClient {
    // Card 185: a generous cap (only a real hang hits it); a busy machine is just slower.
    let end = Instant::now() + Duration::from_secs(60);
    while Instant::now() < end {
        if let Ok(m) = t.rx.try_recv() {
            let m: ToClient = serde_json::from_str(&m).unwrap();
            if matches!(m, ToClient::People { .. } | ToClient::Presence { .. }) {
                t.seen.push(m);
                continue;
            }
            // Its file is the new one from here on.
            if let ToClient::Reset { seq, .. } = &m {
                t.seq = *seq;
            }
            return m;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("{}: nothing from the server", t.name);
}

pub(crate) fn join(app: &Shared, file: &str, name: &str) -> Tab {
    join_as(app, file, name, name, None, true)
}

impl Rooms {
    /// Joins a file as `client`, without a socket; what the room hands over comes out here.
    pub(crate) fn join_for_tests(
        &self,
        app: &Shared,
        file: &str,
        client: &str,
        user: Option<crate::auth::User>,
        line: Option<Arc<Line>>,
    ) -> tokio::sync::mpsc::UnboundedReceiver<String> {
        let (out, heard) = unbounded_channel();
        self.send(app, file, RoomMsg::Join { client: client.into(), tab: client.into(), user, can_edit: true, out, have: None, last: None, line });
        heard
    }
}

/// Joins as connection `name` (the server's name for it), from a tab with id `tab`.
pub(crate) fn join_as(app: &Shared, file: &str, name: &str, tab: &str, user: Option<crate::auth::User>, can_edit: bool) -> Tab {
    // As the socket does ([`super::ws`]). Such a guest has no role: the room's next check would put
    // them out, sooner or later depending on how busy the machine is.
    assert!(!app.auth || user.is_some(), "with sign-in on, nobody joins without an account");
    let (out, rx) = unbounded_channel();
    app.rooms.send(app, file, RoomMsg::Join { client: name.into(), tab: tab.into(), user, can_edit, out, have: None, last: None, line: None });
    let mut t =
        Tab { name: name.into(), rx, session: Session::new(), seq: 0, cseq: 0, done: Default::default(), dirty: (false, None), seen: Vec::new() };
    match next(&mut t) {
        ToClient::Welcome { seq, workbook, done, dirty, save_problem, .. } => {
            t.dirty = (dirty, save_problem);
            // Its numbers go on, as the web app's do.
            if done.upto > done.unsure_to {
                t.cseq = done.upto;
            }
            t.done = done;
            t.session.execute("file.new", json!({})).unwrap();
            sync::set_workbook(&mut t.session, sync::workbook_from_json(&workbook.expect("a test tab gets the workbook"), None).unwrap());
            t.seq = seq;
        }
        m => panic!("expected welcome, got {m:?}"),
    }
    t.session.sync_log = Some(Vec::new());
    t
}

/// The tab `client` closes (as the socket ending does).
pub(crate) fn leave(app: &Shared, file: &str, client: &str) {
    app.rooms.send(app, file, RoomMsg::Leave { client: client.into() });
}

/// Runs a command in the tab and sends what it logged, as the web app does.
pub(crate) fn edit(app: &Shared, file: &str, t: &mut Tab, id: &str, p: serde_json::Value) {
    t.session.execute(id, p).unwrap();
    for st in t.session.sync_log.replace(Vec::new()).unwrap() {
        let change = if sync::replayable(&st.id) && sync::server_allows(&st.id) {
            let fp = sync::change_fingerprint(&st.before, &st.after);
            Change::Cmd { sheet: st.sheet, sel: st.selection, id: st.id, params: st.params, locale: sync::InputLocale::current(), fp }
        } else {
            sync::state_change(&st.id, &st.before, &st.after)
        };
        t.cseq += 1;
        app.rooms.send(
            app,
            file,
            RoomMsg::From { client: t.name.clone(), msg: ToServer::Change { cseq: t.cseq, base: t.seq, made: Some(t.seq), change } },
        );
    }
}

/// Asks for an undo, without saying what the tab has heard.
fn ask_undo(app: &Shared, file: &str, t: &mut Tab) {
    t.cseq += 1;
    app.rooms.send(app, file, RoomMsg::From { client: t.name.clone(), msg: ToServer::Undo { cseq: t.cseq, heard: None } });
}

/// Takes one Applied: the sender just notes the revision, others apply the change. A "saved"
/// notice on the way is skipped: the room saves on its own clock (SAVE_IDLE), so a test that
/// waits a few seconds gets one in between (card #73). So is the word that an undo was done.
pub(crate) fn take_applied(t: &mut Tab) -> (String, u64) {
    let mut m = next(t);
    while matches!(m, ToClient::Saved { .. } | ToClient::Undone { why: None, .. }) {
        m = next(t);
    }
    match m {
        ToClient::Applied { seq, client, cseq, change, .. } => {
            if client != t.name {
                sync::apply(&mut t.session, &change).unwrap();
            }
            t.seq = seq;
            (client, cseq)
        }
        m => panic!("{}: expected applied, got {m:?}", t.name),
    }
}

/// Applies what reaches tab `t` until `cond` holds (at most `secs` seconds); whether it does.
/// For results that depend on the server's timing (a busy CI machine), instead of a fixed wait.
fn applied_until(t: &mut Tab, secs: u64, cond: impl Fn(&Tab) -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(secs.max(60));
    while !cond(t) && Instant::now() < end {
        let Ok(m) = t.rx.try_recv() else {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        if let ToClient::Applied { seq, client, change, .. } = serde_json::from_str(&m).unwrap() {
            if client != t.name {
                sync::apply(&mut t.session, &change).unwrap();
            }
            t.seq = seq;
        }
    }
    cond(t)
}

fn print(t: &Tab) -> String {
    sync::fingerprint(&t.session.active().unwrap().wb)
}

#[test]
fn a_tab_on_an_older_protocol_reloads() {
    assert!(needs_reload(8), "protocol 8 knows no grid sizes");
    assert!(needs_reload(11), "protocol 11 puts a comment over somebody else's (card 580)");
    assert!(needs_reload(12), "protocol 12 rounds a price pasted into a .csv (card 668)");
    assert!(needs_reload(sync::PROTOCOL + 1));
    assert!(!needs_reload(sync::PROTOCOL));
}

/// One person makes the sheet smaller while another types below the new end: the typing
/// isn't lost, the grid grows to hold it (on the server and in the first person's tab).
#[test]
fn shrinking_while_someone_types_below_takes_no_typing_from_before() {
    let (app, file, dir) = app();
    let mut a = join(&app, &file, "a");
    let mut b = join(&app, &file, "b");
    edit(&app, &file, &mut a, "home.deleteRows", json!({"rows": "51:1048576"}));
    take_applied(&mut a);
    take_applied(&mut b);
    // b types before it hears that a made the sheet 40 rows: its row 45 is gone, so that is refused
    // (card 529). Once it heard, the grid grows back to hold what it types there.
    edit(&app, &file, &mut a, "home.deleteRows", json!({"rows": "41:50"}));
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "B45", "input": "late"}));
    take_applied(&mut a);
    take_applied(&mut b);
    match next(&mut b) {
        ToClient::Rejected { why, .. } => assert_eq!(why, sync::MOVED_OTHERS),
        m => panic!("{m:?}"),
    }
    take_applied(&mut b); // of the refusal: nothing changed
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "B45", "input": "typed"}));
    take_applied(&mut a);
    let sh = a.session.active().unwrap().wb.sheets[0].clone();
    assert_eq!(sh.value(gridcraft_engine::core::CellRef::parse("B45").unwrap()), gridcraft_engine::core::Value::Text("typed".into()));
    assert!(sh.row_count() >= 45, "the grid grew to hold it: {}", sh.row_count());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn two_tabs_stay_identical_and_the_file_is_saved() {
    two_tabs_and_a_save(false);
}

/// The same with a pause before the paste, in which the room saves by itself: two saves, so two
/// earlier versions.
#[test]
fn two_tabs_stay_identical_and_a_pause_saves_in_between() {
    two_tabs_and_a_save(true);
}

/// How often the room saves by itself on the way depends on the machine (SAVE_IDLE), so the
/// earlier versions are held against the saves there were, not against a fixed number.
fn two_tabs_and_a_save(pause: bool) {
    let (app, file, dir) = app();
    let original = std::fs::read(dir.join("t.csv")).unwrap();
    let saves = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = saves.clone();
    set_on_save(&dir, move || {
        count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    });
    let on_disk = || std::fs::read_to_string(dir.join("t.csv")).unwrap();
    let mut a = join(&app, &file, "a");
    let mut b = join(&app, &file, "b");
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "C1", "input": "from a"}));
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "C2", "input": "from b"}));
    for _ in 0..2 {
        take_applied(&mut a);
        take_applied(&mut b);
    }
    assert_eq!(print(&a), print(&b));
    if pause {
        wait_until(|| on_disk().contains("from a") && on_disk().contains("from b"));
        assert!(saves.load(std::sync::atomic::Ordering::SeqCst) > 0, "it saved by itself: {}", on_disk());
    }
    // A paste travels as finished state.
    a.session.sync_log = None;
    a.session.execute("selection.set", json!({"range": "A1:B2"})).unwrap();
    a.session.execute("edit.copy", json!({})).unwrap();
    a.session.execute("selection.set", json!({"range": "E5"})).unwrap();
    a.session.sync_log = Some(Vec::new());
    edit(&app, &file, &mut a, "edit.paste", json!({}));
    take_applied(&mut a);
    take_applied(&mut b);
    assert_eq!(print(&a), print(&b));
    // Leaving saves at once.
    app.rooms.send(&app, &file, RoomMsg::Leave { client: "a".into() });
    app.rooms.send(&app, &file, RoomMsg::Leave { client: "b".into() });
    let all_in = |s: &str| s.contains("from a") && s.contains("from b") && s.contains(",,,,a,b");
    wait_until(|| all_in(&on_disk()));
    let saved = on_disk();
    assert!(all_in(&saved), "{saved}");
    // The room may still be writing its notes beside the versions: ended, it has finished all of it.
    let end = app.rooms.stop(&app, Duration::from_secs(60));
    assert_eq!((end.copied, end.lost, end.late), (0, 0, 0), "{end:?}");
    assert_eq!(on_disk(), saved, "nothing was left to save");
    // Every save kept what it replaced: the original first, and never the same contents twice.
    let copies = std::fs::read_dir(dir.join(".starsheets/versions").join(&file)).unwrap().flatten();
    let mut copies: Vec<_> = copies.map(|e| e.path()).filter(|p| p.extension().is_none_or(|e| e != "json")).collect();
    copies.sort();
    let mut kept: Vec<_> = copies.iter().map(|p| std::fs::read(p).unwrap()).collect();
    assert_eq!(kept.len(), saves.load(std::sync::atomic::Ordering::SeqCst), "one earlier version for each save: {copies:?}");
    assert!(kept.len() > usize::from(pause), "{copies:?}");
    assert_eq!(kept[0], original, "the old copy is kept");
    kept.push(saved.into_bytes());
    assert!(kept.windows(2).all(|w| w[0] != w[1]), "a copy for nothing: {copies:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A tab that already opened the file's current version gets a fingerprint instead of the
/// whole workbook (protocol 5); a tab with another version, or once the file has changed
/// here, gets the workbook.
#[test]
fn a_tab_with_the_same_version_is_not_sent_the_workbook_again() {
    let (app, file, dir) = app();
    let version = app.store.version_of(&dir.join("t.csv")).unwrap();
    let welcome = |have: Option<String>, name: &str| {
        let (out, rx) = unbounded_channel();
        app.rooms.send(
            &app,
            &file,
            RoomMsg::Join { client: name.into(), tab: name.into(), user: None, can_edit: true, out, have, last: None, line: None },
        );
        let mut t =
            Tab { name: name.into(), rx, session: Session::new(), seq: 0, cseq: 0, done: Default::default(), dirty: (false, None), seen: Vec::new() };
        next(&mut t)
    };
    let ToClient::Welcome { workbook: None, hash: Some(hash), .. } = welcome(Some(version.clone()), "same") else { panic!("expected no workbook") };
    // The hash is the file as anyone opening it gets it.
    let bytes = std::fs::read(dir.join("t.csv")).unwrap();
    let opened_with = |region: &sync::InputLocale| {
        let mut s = crate::text_region::open("t.csv", &bytes, region).unwrap();
        sync::from_host_recalc(&mut s);
        sync::fingerprint(&s.active().unwrap().wb)
    };
    assert_eq!(hash, opened_with(&crate::text_region::of_file(&app.store, &file, "t.csv").unwrap()));
    // Read with another region (card 668) it isn't the same workbook: that tab takes the server's.
    let american = sync::region::file_region(Some(&json!({ "locale": 1 })));
    assert_ne!(hash, opened_with(&american));
    assert!(matches!(welcome(Some("other".into()), "old"), ToClient::Welcome { workbook: Some(_), .. }));
    assert!(matches!(welcome(None, "none"), ToClient::Welcome { workbook: Some(_), .. }));
    let mut a = join(&app, &file, "a");
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "C1", "input": "x"}));
    take_applied(&mut a);
    assert!(matches!(welcome(Some(version), "late"), ToClient::Welcome { workbook: Some(_), .. }), "changed since: sent whole");
    let _ = std::fs::remove_dir_all(dir);
}

/// Waits for the next Message, skipping anything else.
fn message(t: &mut Tab) -> String {
    for _ in 0..20 {
        if let ToClient::Message { text } = next(t) {
            return text;
        }
    }
    panic!("no message");
}

#[test]
fn open_tabs_hear_about_moves_and_get_copied_sheets() {
    let (app, file, dir) = app();
    let mut a = join(&app, &file, "a");
    // Renamed (by the files API, or anyone): the tab is told the new name and folder.
    std::fs::create_dir_all(dir.join("Work")).unwrap();
    {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        crate::listcache::changed();
        let q: HashMap<String, String> = [("folder".to_string(), "Work".to_string())].into();
        app.store.route_said("POST", &["files".into(), file.clone(), "move".into()], &q, None, b"").unwrap();
    }
    let mut moved = None;
    for _ in 0..20 {
        if let ToClient::Moved { name, folder, binned, .. } = next(&mut a) {
            moved = Some((name, folder, binned));
            break;
        }
    }
    assert_eq!(moved, Some(("t.csv".into(), "Work".into(), false)));
    // Another spreadsheet's sheet copied in: every tab gets it.
    let names = app.rooms.add_sheets(&app, &file, "x.csv".into(), b"from,another\n1,2\n".to_vec(), String::new()).unwrap();
    assert_eq!(names.len(), 1);
    assert!(matches!(next(&mut a), ToClient::Applied { .. }));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn changes_made_outside_starsheets_are_never_overwritten() {
    let (app, file, dir) = app();
    let mut a = join(&app, &file, "a");
    // Changed outside while nothing is unsaved: the room opens the file again.
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(dir.join("t.csv"), "a,b\n1,2\nexcel,3\n").unwrap();
    assert!(matches!(next(&mut a), ToClient::Reset { .. }));
    assert!(message(&mut a).contains("opened again"));
    // Changed outside while a change waits to be saved: ours goes into a copy, theirs stays.
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "C1", "input": "ours"}));
    take_applied(&mut a);
    std::fs::write(dir.join("t.csv"), "a,b\ntheirs,9\n").unwrap();
    assert!(matches!(next(&mut a), ToClient::Reset { .. }));
    assert!(message(&mut a).contains("Starbase Sheets copy"));
    app.rooms.send(&app, &file, RoomMsg::Leave { client: "a".into() });
    wait_until(|| std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("Starbase Sheets copy")));
    assert!(std::fs::read_to_string(dir.join("t.csv")).unwrap().contains("theirs"), "their version is untouched");
    let copies: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.contains("Starbase Sheets copy"))
        .collect();
    assert_eq!(copies.len(), 1, "{copies:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// Card 505: the outside change lands in the instant the room saves, after its check.
#[test]
fn a_room_save_never_covers_a_change_from_outside_in_its_last_instant() {
    let (app, file, dir) = app();
    let mut a = join(&app, &file, "a");
    let at = app.store.full("t.csv");
    let ran = crate::nothing_lost_tests::theirs_in_the_gap(&at);
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "C1", "input": "ours"}));
    take_applied(&mut a);
    app.rooms.send(&app, &file, RoomMsg::Leave { client: "a".into() });
    wait_until(|| ran.load(std::sync::atomic::Ordering::SeqCst));
    let copy = || std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).find(|p| p.to_string_lossy().contains("Starbase Sheets copy"));
    wait_until(|| copy().is_some_and(|p| std::fs::metadata(p).is_ok_and(|m| m.len() > 0)));
    crate::nothing_lost_tests::assert_theirs_stands(&at, &ran);
    let _ = std::fs::remove_dir_all(dir);
}

/// The safety copy can't be written (read-only folder, full disk): the edits stay open in
/// the tab, nothing is reloaded over them, no empty copy is left, and it says so (card 315).
#[test]
fn edits_are_kept_when_the_safety_copy_cannot_be_written() {
    let (app, file, dir) = app();
    let mut a = join(&app, &file, "a");
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "C1", "input": "ours"}));
    take_applied(&mut a);
    COPY_FAILS.lock().unwrap().push(dir.clone());
    std::fs::write(dir.join("t.csv"), "a,b\ntheirs,9\n").unwrap();
    let text = message(&mut a);
    assert!(text.contains("couldn't be saved as a copy") && text.contains("still here"), "{text}");
    assert!(!text.contains("Apply"));
    // Let it check again a few times: still no reload, no second message, no copy file.
    std::thread::sleep(Duration::from_millis(900));
    let all: Vec<ToClient> = std::iter::from_fn(|| a.rx.try_recv().ok()).map(|m| serde_json::from_str(&m).unwrap()).collect();
    assert!(!all.iter().any(|m| matches!(m, ToClient::Reset { .. } | ToClient::Message { .. })), "nothing reloaded or repeated");
    let leftovers = |d: &std::path::Path| -> Vec<String> {
        std::fs::read_dir(d)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.contains("copy"))
            .collect()
    };
    assert!(leftovers(&dir).is_empty(), "no empty copy left behind: {:?}", leftovers(&dir));
    assert!(std::fs::read_to_string(dir.join("t.csv")).unwrap().contains("theirs"), "their file untouched");
    // The folder works again: the copy is made at the next check and the tab reloads.
    COPY_FAILS.lock().unwrap().retain(|d| d != &dir);
    assert!(matches!(next(&mut a), ToClient::Reset { .. }));
    assert!(message(&mut a).contains("Starbase Sheets copy"));
    wait_until(|| !leftovers(&dir).is_empty());
    let copy = leftovers(&dir).remove(0);
    assert!(std::fs::metadata(dir.join(&copy)).unwrap().len() > 0, "the copy has the edits");
    let _ = std::fs::remove_dir_all(dir);
}

/// Card 315 L1: the retry gap grows with each failure, and a copy is due only after it.
#[test]
fn copy_retries_back_off() {
    let unit = |d: Duration| if cfg!(test) { d.as_millis() as u64 } else { d.as_secs() };
    let gaps: Vec<u64> = (1..=7).map(|f| unit(copy_backoff(f))).collect();
    assert_eq!(gaps, vec![3, 10, 30, 60, 300, 300, 300]);
    // Fake clock: ticks of one gap-unit; attempts counted over 400 units with failures.
    let (mut fails, mut last, mut attempts) = (0u32, None::<u64>, 0);
    for t in 0..400u64 {
        if last.is_none_or(|l| copy_retry_due(fails, Duration::from_millis(t - l))) {
            attempts += 1;
            fails += 1;
            last = Some(t);
        }
    }
    assert!(attempts <= 7, "{attempts} attempts in 400 units (a check every unit would be 400)");
    assert!(!copy_retry_due(2, Duration::from_millis(9)) && copy_retry_due(2, Duration::from_millis(10)));
}

/// Card 315 L2: a claimed copy that got content (or was replaced) is not removed.
#[test]
fn claimed_copy_is_removed_only_while_empty_and_ours() {
    use std::os::unix::fs::MetadataExt;
    let dir = std::env::temp_dir().join(format!("c315-claim-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("x.xlsx");
    std::fs::write(&f, b"").unwrap();
    let ino = std::fs::metadata(&f).unwrap().ino();
    std::fs::write(&f, b"someone else wrote this").unwrap();
    remove_if_still_ours(&f, Some(ino));
    assert!(f.exists(), "a file with content stays");
    std::fs::remove_file(&f).unwrap();
    std::fs::write(&f, b"").unwrap(); // a new empty file, another inode (or none known)
    remove_if_still_ours(&f, None);
    assert!(f.exists(), "unknown claim: stays");
    let ino2 = std::fs::metadata(&f).unwrap().ino();
    remove_if_still_ours(&f, Some(ino2 + 1_000_000));
    assert!(f.exists(), "different inode: stays");
    remove_if_still_ours(&f, Some(ino2));
    assert!(!f.exists(), "still empty and ours: removed");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An outside change to `file_name` while an edit waits: the edit must land in a copy.
/// Returns the copies' names.
fn outside_change_copies(file_name: &str, times: usize) -> Vec<String> {
    let (app, file, dir) = app_named(false, file_name);
    let mut a = join(&app, &file, "a");
    for i in 0..times {
        edit(&app, &file, &mut a, "cell.set", json!({"cell": "C1", "input": format!("ours{i}")}));
        take_applied(&mut a);
        std::fs::write(dir.join(file_name), format!("a,b\ntheirs,{i}\n")).unwrap();
        assert!(matches!(next(&mut a), ToClient::Reset { .. }));
        assert!(message(&mut a).contains("Starbase Sheets copy"), "kept, not lost");
    }
    app.rooms.send(&app, &file, RoomMsg::Leave { client: "a".into() });
    let copies = |d: &std::path::Path| -> Vec<String> {
        std::fs::read_dir(d)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.contains("Starbase Sheets copy"))
            .collect()
    };
    wait_until(|| copies(&dir).len() == times);
    let mut found = copies(&dir);
    found.sort();
    let _ = std::fs::remove_dir_all(dir);
    found
}

#[test]
fn a_very_long_name_still_gets_its_copy() {
    let name = format!("{}.csv", "a".repeat(225));
    assert_eq!(name.len(), 229);
    let copies = outside_change_copies(&name, 1);
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert!(copies[0].ends_with(").xlsx") && copies[0].len() <= 240, "{copies:?}");
}

#[test]
fn a_long_name_of_wide_letters_is_cut_on_a_letter() {
    let name = format!("{}.csv", "\u{6f22}".repeat(75)); // 225 bytes
    let copies = outside_change_copies(&name, 1);
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert!(copies[0].ends_with(").xlsx") && copies[0].len() <= 240, "{copies:?}");
    assert!(copies[0].starts_with('\u{6f22}'));
}

#[test]
fn two_copies_in_one_minute_get_a_number() {
    let name = format!("{}.csv", "b".repeat(225));
    let copies = outside_change_copies(&name, 2);
    // (A minute change between the two would give two different stamps, no "(2)".)
    assert_eq!(copies.len(), 2, "{copies:?}");
    let stamps: std::collections::HashSet<_> = copies.iter().map(|c| c.split("copy ").nth(1).unwrap_or("")[..16].to_string()).collect();
    if stamps.len() == 1 {
        assert!(copies.iter().any(|c| c.ends_with(" (2).xlsx")), "{copies:?}");
    }
    assert!(copies.iter().all(|c| c.len() <= 240), "{copies:?}");
}

#[test]
fn a_wrong_replay_asks_for_the_finished_state() {
    let (app, file, dir) = app();
    let mut a = join(&app, &file, "a");
    let change = Change::Cmd {
        sheet: 0,
        sel: gridcraft_engine::selection::Selection::default(),
        id: "cell.set".into(),
        params: json!({"cell": "A1", "input": "x"}),
        locale: sync::InputLocale::current(),
        fp: "not the right one".into(),
    };
    app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg: ToServer::Change { cseq: 1, base: a.seq, made: Some(a.seq), change } });
    assert!(matches!(next(&mut a), ToClient::NeedState { cseq: 1 }));
    // Until the state comes, its next change is dropped; the state is accepted.
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "B9", "input": "later"}));
    let wb = a.session.active().unwrap().wb.clone();
    let patch = sync::make_patch(&wb, &wb);
    app.rooms.send(
        &app,
        &file,
        RoomMsg::From { client: "a".into(), msg: ToServer::Change { cseq: 1, base: a.seq, made: Some(a.seq), change: Change::State { patch } } },
    );
    assert_eq!(take_applied(&mut a), ("a".into(), 1));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn people_and_where_they_are() {
    let (app, file, dir) = app();
    let mut a = join(&app, &file, "a");
    let sel = gridcraft_engine::selection::Selection::default();
    app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg: ToServer::Presence { sheet: 0, sel: sel.clone() } });
    let mut b = join(&app, &file, "b");
    // b hears where a already is, and both hear that two people are here.
    std::thread::sleep(Duration::from_millis(100));
    while let Ok(m) = b.rx.try_recv() {
        b.seen.push(serde_json::from_str(&m).unwrap());
    }
    assert!(b.seen.iter().any(|m| matches!(m, ToClient::Presence { client, .. } if client == "a")), "{:?}", b.seen.len());
    assert!(b.seen.iter().any(|m| matches!(m, ToClient::People { people, you } if people.len() == 2 && you == "b")));
    while let Ok(m) = a.rx.try_recv() {
        a.seen.push(serde_json::from_str(&m).unwrap());
    }
    assert!(a.seen.iter().any(|m| matches!(m, ToClient::People { people, .. } if people.iter().any(|p| p.name == "Guest 2"))));
    let _ = std::fs::remove_dir_all(dir);
}

/// A new spreadsheet: the tab uploads it as it was before the first edit and sends the edit as
/// a change, so the very first edit can be undone (it used to answer "Nothing to undo.").
#[test]
fn the_first_edit_of_a_new_file_can_be_undone() {
    let (app, file, dir) = app();
    let mut a = join(&app, &file, "a");
    let start = print(&a);
    // What the tab did before the file was on the server, as it sends it once it has joined.
    let doc = a.session.active().unwrap().uid;
    a.session.execute("cell.set", json!({"cell": "A5", "input": "=SUM(1,2)"})).unwrap();
    let (base, steps) = sync::new_file_plan(a.session.sync_log.as_ref().unwrap(), doc).unwrap();
    assert_eq!(sync::fingerprint(&base), start, "the upload is the file before the edit");
    assert_eq!(steps.len(), 1);
    a.session.execute("edit.undo", json!({})).unwrap();
    a.session.sync_log = Some(Vec::new());
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "A5", "input": "=SUM(1,2)"}));
    take_applied(&mut a);
    assert_ne!(print(&a), start);
    ask_undo(&app, &file, &mut a);
    assert_eq!(take_applied(&mut a).0, "", "the undo is done by the server, not answered with a message");
    assert_eq!(print(&a), start);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn undo_only_your_own_latest_change() {
    let (app, file, dir) = app();
    let mut a = join(&app, &file, "a");
    let mut b = join(&app, &file, "b");
    let start = print(&a);
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "A5", "input": "a's"}));
    take_applied(&mut a);
    take_applied(&mut b);
    ask_undo(&app, &file, &mut b);
    assert!(matches!(next(&mut b), ToClient::Undone { why: Some(_), .. }));
    ask_undo(&app, &file, &mut a);
    for t in [&mut a, &mut b] {
        assert_eq!(take_applied(t).0, "", "undo comes from the server");
    }
    assert_eq!(print(&a), start);
    assert_eq!(print(&b), start);
    // Undo of a's change after b changed another cell keeps b's change.
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "A7", "input": "a again"}));
    take_applied(&mut a);
    take_applied(&mut b);
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "B7", "input": "b's"}));
    take_applied(&mut a);
    take_applied(&mut b);
    ask_undo(&app, &file, &mut a);
    take_applied(&mut a);
    take_applied(&mut b);
    let csv = |t: &Tab| {
        format!("{:?}", t.session.active().unwrap().wb.sheets[0].cells.iter().map(|(c, x)| (c.a1(), format!("{:?}", x.value))).collect::<Vec<_>>())
    };
    assert!(!csv(&b).contains("a again") && csv(&b).contains("b's"), "{}", csv(&b));
    assert_eq!(print(&a), print(&b));
    // b overwrites a's cell: a's undo is refused.
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "C8", "input": "a3"}));
    take_applied(&mut a);
    take_applied(&mut b);
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "C8", "input": "b over"}));
    take_applied(&mut a);
    take_applied(&mut b);
    ask_undo(&app, &file, &mut a);
    assert!(matches!(next(&mut a), ToClient::Undone { why: Some(why), .. } if why == sync::UNDO_CHANGED));
    let _ = std::fs::remove_dir_all(dir);
}

/// Security review #3: a tab that reuses another tab's id (it is sent to everyone) gets its
/// own connection name from the server, so it can't push that tab out, edit as it (when it
/// may only view) or undo its changes.
#[test]
fn a_tab_cannot_pass_itself_off_as_another() {
    use crate::sharing::{Item, Role, Share};
    // Real accounts with real shares: the periodic access check (every RECHECK, 300 ms in
    // tests) would otherwise disconnect people who don't exist, or re-send a viewer the file
    // as an editor, on a slow machine (the test failed at random, 2026-11-26).
    let (app, file, dir) = app_with(true);
    crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
    let users: Vec<_> = [("ed", Role::Edit), ("vi", Role::View), ("mal", Role::Edit)]
        .into_iter()
        .map(|(n, r)| (crate::auth::add(&app.store, n, n, "a long password").unwrap(), r))
        .collect();
    let people = users.iter().map(|(u, r)| (u.username.clone(), *r)).collect();
    crate::sharing::set(&app.store, Item::File(&file), &Share { people, link: Role::None, ..Default::default() }).unwrap();
    let person = |n: &str| users.iter().find(|(u, _)| u.username == n).map(|(u, _)| u.clone());
    let mut ed = join_as(&app, &file, "c1", "tab1", person("ed"), true);
    let mut viewer = join_as(&app, &file, "c2", "tab1", person("vi"), false);
    // A second Join under a name already in the room is refused; the editor stays.
    let (out, rx) = unbounded_channel();
    app.rooms.send(
        &app,
        &file,
        RoomMsg::Join { client: "c1".into(), tab: "tab1".into(), user: person("vi"), can_edit: false, out, have: None, last: None, line: None },
    );
    let mut late =
        Tab { name: "late".into(), rx, session: Session::new(), seq: 0, cseq: 0, done: Default::default(), dirty: (false, None), seen: Vec::new() };
    assert!(matches!(next(&mut late), ToClient::Message { text } if text.contains("already open")));
    // The viewer's change is refused, whatever tab id it gave.
    edit(&app, &file, &mut viewer, "cell.set", json!({"cell": "A9", "input": "viewer"}));
    assert!(matches!(next(&mut viewer), ToClient::Rejected { .. }));
    // The editor still edits, and gets its own changes back as its own.
    edit(&app, &file, &mut ed, "cell.set", json!({"cell": "A5", "input": "ed's"}));
    assert_eq!(take_applied(&mut ed), ("c1".into(), 1));
    take_applied(&mut viewer);
    // Another editor with the same tab id can't undo the first editor's change.
    let mut mal = join_as(&app, &file, "c3", "tab1", person("mal"), true);
    ask_undo(&app, &file, &mut mal);
    assert!(matches!(next(&mut mal), ToClient::Undone { why: Some(why), .. } if why == "Nothing to undo."));
    // Nor can a connection that isn't in the room.
    app.rooms.send(&app, &file, RoomMsg::From { client: "ghost".into(), msg: ToServer::Undo { cseq: 9, heard: None } });
    // The editor's own undo works (the first thing after the refused ones).
    ask_undo(&app, &file, &mut ed);
    assert_eq!(take_applied(&mut ed).0, "", "undo comes from the server");
    let _ = std::fs::remove_dir_all(dir);
}

/// Security review #10: access is checked again while the file is open, at once after a
/// sharing change (recheck_access) and every RECHECK anyway.
#[test]
fn access_is_checked_again_while_the_file_is_open() {
    use crate::sharing::{Item, Role, Share};
    let (app, file, dir) = app_with(true);
    crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
    let bob = crate::auth::add(&app.store, "bob", "Bob", "a long password").unwrap();
    let share = |role: Role| {
        let people = if role == Role::None { Vec::new() } else { vec![("bob".to_string(), role)] };
        crate::sharing::set(&app.store, Item::File(&file), &Share { people, link: Role::None, ..Default::default() }).unwrap();
    };
    share(Role::Edit);
    let mut b = join_as(&app, &file, "c1", "tab", Some(bob), true);
    // Made a viewer: told at once, with the file again and its own name.
    share(Role::View);
    app.rooms.recheck_access();
    match next(&mut b) {
        ToClient::Welcome { can_edit, you, .. } => {
            assert!(!can_edit);
            assert_eq!(you, "c1");
        }
        m => panic!("expected welcome, got {m:?}"),
    }
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "A1", "input": "x"}));
    assert!(matches!(next(&mut b), ToClient::Rejected { .. }));
    // Share taken away, nobody says so: the periodic check finds it and disconnects.
    share(Role::None);
    assert!(matches!(next(&mut b), ToClient::NoAccess { .. }));
    for _ in 0..100 {
        match b.rx.try_recv() {
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => break,
            _ => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    assert!(matches!(b.rx.try_recv(), Err(tokio::sync::mpsc::error::TryRecvError::Disconnected)), "the connection is ended");
    let _ = std::fs::remove_dir_all(dir);
}

/// A tab asking for the whole file over and over gets it at most once per RESYNC_GAP.
#[test]
fn resync_is_rate_limited() {
    let (app, file, dir) = app();
    let mut a = join(&app, &file, "a");
    // Card 185: judged by what arrives, not by fixed sleeps a busy machine outruns. Five asks
    // get the file twice: once at once, once more (the asks in between) no sooner than
    // RESYNC_GAP after the first went out, which was after `asked`.
    let asked = Instant::now();
    for _ in 0..5 {
        app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg: ToServer::Resync });
    }
    let reset = |t: &mut Tab| {
        let mut m = next(t);
        while matches!(m, ToClient::Saved { .. }) {
            m = next(t);
        }
        matches!(m, ToClient::Reset { .. })
    };
    assert!(reset(&mut a));
    assert!(reset(&mut a), "the asks in between are answered");
    assert!(asked.elapsed() >= RESYNC_GAP, "not again straight away: {:?}", asked.elapsed());
    std::thread::sleep(RESYNC_GAP * 2);
    let mut resets = 0;
    while let Ok(m) = a.rx.try_recv() {
        resets += usize::from(matches!(serde_json::from_str(&m).unwrap(), ToClient::Reset { .. }));
    }
    assert_eq!(resets, 0, "the asks in between are answered once");
    let _ = std::fs::remove_dir_all(dir);
}

/// The file is saved open on the sheet of whoever changed it last, not the one it was first
/// saved on (someone who added Sheet2 early saw an empty Sheet2 on every reopen).
#[test]
fn the_file_is_saved_open_where_the_last_change_was() {
    let dir = crate::testapp::temp_folder("starsheets-live");
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    s.execute("home.insertSheet", json!({})).unwrap();
    s.execute("sheet.activate", json!({ "sheet": 1 })).unwrap();
    let bytes = gridcraft_engine::io::save_bytes(&s.active().unwrap().wb, "t.xlsx").unwrap();
    std::fs::write(dir.join("t.xlsx"), bytes).unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let file = store.synced_index().unwrap().keys().next().unwrap().clone();
    let app = Arc::new(App::for_test(store).base(dir.clone()).location(String::new()).auth(false).build());
    let opened = |dir: &std::path::Path| {
        let bytes = std::fs::read(dir.join("t.xlsx")).unwrap();
        gridcraft_engine::io::open_bytes("t.xlsx", &bytes).unwrap().0.active_sheet()
    };
    assert_eq!(opened(&dir), 1);
    let mut a = join(&app, &file, "a");
    let sel = gridcraft_engine::selection::Selection::default();
    app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg: ToServer::Presence { sheet: 0, sel } });
    a.session.execute("sheet.activate", json!({ "sheet": 0 })).unwrap();
    a.session.sync_log = Some(Vec::new());
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "A1", "input": "on Sheet1"}));
    take_applied(&mut a);
    app.rooms.send(&app, &file, RoomMsg::Leave { client: "a".into() });
    wait_until(|| opened(&dir) == 0);
    assert_eq!(opened(&dir), 0, "saved open on Sheet1, where the change was");
    let _ = std::fs::remove_dir_all(dir);
}

/// IMPORTRANGE values outlive the room (E2): saved in StarSheets' section of the .xlsx, they
/// are back when the file is opened again (a fresh server here, so a new room reads the
/// disk), dependents included, without anything being fetched again.
#[test]
fn imports_are_back_when_the_file_is_opened_again() {
    use gridcraft_engine::core::{CellRef, Value};
    let dir = crate::testapp::temp_folder("starsheets-live");
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    std::fs::write(dir.join("t.xlsx"), gridcraft_engine::io::save_bytes(&s.active().unwrap().wb, "t.xlsx").unwrap()).unwrap();
    std::fs::write(dir.join("src.csv"), "pay\n4100\n").unwrap();
    let store = || Store { root: dir.clone(), keep: 3, spaces: false };
    let index = store().synced_index().unwrap();
    let find = |name: &str| index.iter().find(|(_, p)| p.ends_with(name)).map(|(id, _)| id.clone()).unwrap();
    let (file, source) = (find("t.xlsx"), find("src.csv"));
    let server = || Arc::new(App::for_test(store()).base(dir.clone()).location(String::new()).auth(false).build());
    let at = |t: &Tab, cell: &str| t.session.active().unwrap().wb.sheets[0].value(CellRef::parse(cell).unwrap());
    let app = server();
    // Allowed for this pair of files (H2): without it the import stays needsAccess.
    crate::imports::set_allowed(&app.imports, &app.store, &file, &source, "a").unwrap();
    let mut a = join(&app, &file, "a");
    a.session.sync_log = Some(Vec::new());
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "A1", "input": format!("=IMPORTRANGE(\"{source}\",\"A1:A2\")")}));
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "B1", "input": "=A2+1"}));
    // Both edits are acknowledged and the import has arrived. The import is read on its own thread,
    // so it can land before or after the second edit: counting a fixed three messages sometimes
    // stopped before it had, so keep taking until the tab holds the value.
    let mut mine = 0;
    while mine < 2 || at(&a, "A2") != Value::number(4100.0) {
        mine += usize::from(take_applied(&mut a).0 == "a");
    }
    // Not asserted on this tab's B1: when the import wins the race against the second edit, the
    // test tab (which, unlike the web app, never recalculates) can hold a stale B1. What matters
    // is what the server saved, checked after reopening below.
    app.rooms.send(&app, &file, RoomMsg::Leave { client: "a".into() });
    let saved = || {
        let bytes = std::fs::read(dir.join("t.xlsx")).unwrap();
        gridcraft_engine::io::open_bytes("t.xlsx", &bytes).unwrap().0.host_data.unwrap_or_default().contains("imports")
    };
    wait_until(saved);
    let again = server();
    let mut b = join(&again, &file, "b");
    // The test tab skips the spills a real tab takes from Welcome: recalculating its copy
    // shows what the new room's workbook (imports included) gives.
    let w = (*b.session.active().unwrap().wb).clone();
    sync::set_workbook_recalc(&mut b.session, w);
    assert_eq!(at(&b, "A2"), Value::number(4100.0), "the import is back");
    assert_eq!(at(&b, "B1"), Value::number(4101.0), "and so are its dependents");
    let _ = std::fs::remove_dir_all(dir);
}

/// IMPORTRANGE: the server reads the other file for the person who wrote the formula, and
/// only if that person may read it. Bob edits the destination but can't open the source: his
/// formula gets an error and none of the data; the owner's formula gets the values, and
/// every tab holds the same workbook afterwards. The source file is left as it was.
#[test]
fn importrange_reads_the_source_only_once_someone_who_may_read_it_allows_it() {
    use crate::sharing::{Item, Role, Share};
    use gridcraft_engine::core::{CellError, CellRef, Value};
    let (app, dest, dir) = app_with(true);
    std::fs::write(dir.join("secret.csv"), "pay,rise\n4100,7\n").unwrap();
    let index = app.store.synced_index().unwrap();
    let source = index.keys().find(|id| **id != dest).expect("two files").clone();
    let source_bytes = std::fs::read(dir.join("secret.csv")).unwrap();
    let boss = crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
    let bob = crate::auth::add(&app.store, "bob", "Bob", "a long password").unwrap();
    crate::sharing::set(
        &app.store,
        Item::File(&dest),
        &Share { people: vec![("bob".to_string(), Role::Edit)], link: Role::None, ..Default::default() },
    )
    .unwrap();
    assert_eq!(crate::sharing::file_role(&app.store, true, Some(&bob), &source), Role::None, "bob can't open the source");
    assert!(crate::sharing::file_role(&app.store, true, Some(&boss), &source) >= Role::View);

    let mut a = join_as(&app, &dest, "c1", "tab-a", Some(boss), true);
    let mut b = join_as(&app, &dest, "c2", "tab-b", Some(bob), true);
    let at = |t: &Tab, cell: &str| t.session.active().unwrap().wb.sheets[0].value(CellRef::parse(cell).unwrap());
    let state = |t: &mut Tab, range: &str| {
        let list = t.session.execute("imports.list", json!({})).unwrap();
        let found = list["imports"].as_array().unwrap().iter().find(|i| i["range"] == range).cloned().unwrap_or_default();
        (found["state"].as_str().unwrap_or_default().to_string(), found["error"].as_str().unwrap_or_default().to_string())
    };
    // Both tabs take the typed formula, then the server's change with what it read.
    let both = |a: &mut Tab, b: &mut Tab| {
        for _ in 0..2 {
            take_applied(a);
            take_applied(b);
        }
    };

    // Bob writes the formula, with the file's link: nobody allowed it, so an error and no
    // value from the source.
    let link = format!("https://sheets.example/?file={source}");
    edit(&app, &dest, &mut b, "cell.set", json!({"cell": "D1", "input": format!("=IMPORTRANGE(\"{link}\",\"A1:A2\")")}));
    both(&mut a, &mut b);
    for t in [&mut a, &mut b] {
        assert_eq!(state(t, "A1:A2"), ("error".to_string(), "needsAccess".to_string()), "{}", t.name);
        assert_eq!(at(t, "D1"), Value::Error(CellError::Ref));
        assert_eq!(at(t, "D2"), Value::Empty, "nothing of the source reached {}", t.name);
    }

    // A file that doesn't exist answers the same, so the error never says a file is there.
    edit(&app, &dest, &mut b, "cell.set", json!({"cell": "D4", "input": "=IMPORTRANGE(\"nosuchfile\",\"A1:A2\")"}));
    both(&mut a, &mut b);
    let missing = b.session.execute("imports.list", json!({})).unwrap();
    let errors: Vec<&str> = missing["imports"].as_array().unwrap().iter().map(|i| i["error"].as_str().unwrap_or_default()).collect();
    assert_eq!(errors, ["needsAccess", "needsAccess"]);

    // Only someone who can view the source may allow it, and never the file itself; Bob's
    // refusal reads the same as for a file that isn't there.
    let (boss_u, bob_u) = {
        let all = crate::auth::users(&app.store);
        let find = |n: &str| all.iter().find(|u| u.username == n).unwrap().clone();
        (find("boss"), find("bob"))
    };
    assert_eq!(crate::imports::may_allow(&app.store, &bob_u, &dest, &link), None);
    assert_eq!(crate::imports::may_allow(&app.store, &bob_u, &dest, "nosuchfile"), None);
    assert_eq!(crate::imports::may_allow(&app.store, &boss_u, &dest, &dest), None);
    assert_eq!(crate::imports::may_allow(&app.store, &boss_u, &dest, &link).as_deref(), Some(source.as_str()));

    // The owner writes one: still nothing until someone allows the pair of files.
    edit(&app, &dest, &mut a, "cell.set", json!({"cell": "F1", "input": format!("=IMPORTRANGE(\"{source}\",\"A1:B2\")")}));
    both(&mut a, &mut b);
    assert_eq!(state(&mut b, "A1:B2"), ("error".to_string(), "needsAccess".to_string()));
    assert_eq!(at(&b, "F2"), Value::Empty);

    // The owner allows it (as POST /api/files/<dest>/imports does): every import from that
    // source arrives in every tab as one change, Bob's formula included (allowed per pair of
    // files, as in Google).
    crate::imports::set_allowed(&app.imports, &app.store, &dest, &source, "boss").unwrap();
    assert_eq!(crate::imports::allowed_by(&app.store, &dest, &source).as_deref(), Some("boss"));
    app.rooms.refresh_imports(&dest, &source);
    take_applied(&mut a);
    take_applied(&mut b);
    for t in [&mut a, &mut b] {
        assert_eq!(state(t, "A1:B2").0, "ready", "{}", t.name);
        assert_eq!(at(t, "F1"), Value::text("pay"));
        assert_eq!(at(t, "F2"), Value::number(4100.0));
        assert_eq!(at(t, "G2"), Value::number(7.0));
        assert_eq!(state(t, "A1:A2").0, "ready");
        assert_eq!(at(t, "D2"), Value::number(4100.0));
    }
    assert_eq!(print(&a), print(&b), "both tabs hold the same workbook, imports included");

    // Bob edits something else: nothing is fetched (no further change comes from the server).
    edit(&app, &dest, &mut b, "cell.set", json!({"cell": "A9", "input": "hello"}));
    take_applied(&mut a);
    take_applied(&mut b);
    std::thread::sleep(Duration::from_millis(300));
    assert!(a.rx.try_recv().is_err() && b.rx.try_recv().is_err());

    // The formula naming its own file is a circular import.
    edit(&app, &dest, &mut a, "cell.set", json!({"cell": "J1", "input": format!("=IMPORTRANGE(\"{dest}\",\"A1\")")}));
    both(&mut a, &mut b);
    assert_eq!(state(&mut b, "A1"), ("error".to_string(), "circular".to_string()));

    // Deleting a formula forgets its import (one more change by the server).
    edit(&app, &dest, &mut a, "cell.set", json!({"cell": "J1", "input": ""}));
    both(&mut a, &mut b);
    assert_eq!(b.session.active().unwrap().wb.imports.len(), 3);
    assert_eq!(print(&a), print(&b));

    // The one who allowed can't read the source any more (here: Bob's name on the record):
    // the next read turns the cells to #REF! until someone who can read it allows again.
    crate::imports::set_allowed(&app.imports, &app.store, &dest, &source, "bob").unwrap();
    app.rooms.refresh_imports(&dest, &source);
    take_applied(&mut a);
    take_applied(&mut b);
    for t in [&mut a, &mut b] {
        assert_eq!(state(t, "A1:B2"), ("error".to_string(), "needsAccess".to_string()), "{}", t.name);
        assert_eq!(at(t, "G2"), Value::Empty);
    }
    assert_eq!(print(&a), print(&b));

    assert_eq!(std::fs::read(dir.join("secret.csv")).unwrap(), source_bytes, "the source is unchanged");
    let _ = std::fs::remove_dir_all(dir);
}

/// Card #73: an edit in the source reaches the files importing it within seconds, once per
/// burst of typing, and only when it touches the imported range.
#[test]
fn a_source_edit_reaches_the_files_importing_it() {
    use gridcraft_engine::core::{CellRef, Value};
    use std::sync::atomic::Ordering::Relaxed;
    let (app, dest, dir) = app_with(true);
    std::fs::write(dir.join("src.csv"), "1,2\n3,4\n").unwrap();
    let source = app.store.synced_index().unwrap().keys().find(|id| **id != dest).expect("two files").clone();
    let boss = crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
    crate::imports::set_allowed(&app.imports, &app.store, &dest, &source, "boss").unwrap();
    let mut s = join_as(&app, &source, "c1", "tab-s", Some(boss.clone()), true);
    let mut d = join_as(&app, &dest, "c2", "tab-d", Some(boss), true);
    let at = |t: &Tab, cell: &str| t.session.active().unwrap().wb.sheets[0].value(CellRef::parse(cell).unwrap());
    let reads = || app.rooms.import_reads.load(Relaxed);

    edit(&app, &dest, &mut d, "cell.set", json!({"cell": "D1", "input": format!("=IMPORTRANGE(\"{source}\",\"A1:B2\")")}));
    take_applied(&mut d);
    take_applied(&mut d);
    assert_eq!(at(&d, "D1"), Value::number(1.0));
    let n = reads();

    // An edit inside the range: one read, and the new value reaches the importing tab.
    edit(&app, &source, &mut s, "cell.set", json!({"cell": "A1", "input": "7"}));
    take_applied(&mut s);
    assert!(applied_until(&mut d, 15, |t| at(t, "D1") == Value::number(7.0)), "the new value reaches the importing tab");
    assert_eq!(reads(), n + 1);

    // An edit outside the range: no read, nothing sent.
    edit(&app, &source, &mut s, "cell.set", json!({"cell": "C9", "input": "far away"}));
    take_applied(&mut s);
    // Card 185: wait until the rooms are quiet (no read under way, no message held back),
    // not a fixed 2.5 s a busy machine can outrun.
    assert!(settled(&app), "the rooms go quiet");
    assert_eq!(reads(), n + 1, "an edit outside the range reads nothing");
    // Nothing but "saved" notices reached the importing tab.
    while let Ok(m) = d.rx.try_recv() {
        let m: ToClient = serde_json::from_str(&m).unwrap();
        assert!(matches!(m, ToClient::Saved { .. } | ToClient::People { .. } | ToClient::Presence { .. }), "unexpected {m:?}");
    }

    // Twenty quick edits: one read, with the last value. (A machine so busy that the edits
    // take longer than ANNOUNCE_MAX legitimately reads in between: then only "few".)
    let burst = Instant::now();
    for i in 0..20 {
        edit(&app, &source, &mut s, "cell.set", json!({"cell": "B2", "input": i.to_string()}));
        take_applied(&mut s);
    }
    let quick = burst.elapsed() < ANNOUNCE_MAX - ANNOUNCE_QUIET;
    assert!(applied_until(&mut d, 15, |t| at(t, "E2") == Value::number(19.0)), "the last value arrives");
    assert!(settled(&app), "the rooms go quiet after the burst");
    if quick {
        assert_eq!(reads(), n + 2, "a burst of typing is read once");
    } else {
        assert!(reads() <= n + 4, "a slow burst of typing is read a few times: {}", reads() - n);
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// Card #73 PR 5: makes `names`.xlsx in the test server, each with 1 in A1; their file ids.
fn xlsx_files(app: &Shared, dir: &std::path::Path, names: &[&str]) -> Vec<String> {
    for n in names {
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.execute("cell.set", json!({"cell": "A1", "input": "1"})).unwrap();
        let bytes = gridcraft_engine::io::save_bytes(&s.active().unwrap().wb, "x.xlsx").unwrap();
        std::fs::write(dir.join(format!("{n}.xlsx")), bytes).unwrap();
    }
    let index = app.store.synced_index().unwrap();
    names
        .iter()
        .map(|n| {
            let f = format!("{n}.xlsx");
            index.iter().find(|(_, p)| p.ends_with(f.as_str())).map(|(id, _)| id.clone()).unwrap()
        })
        .collect()
}

fn is_open(app: &Shared, file: &str) -> bool {
    app.rooms.map.lock().unwrap().contains_key(file)
}

/// A cell of the first sheet as `file`'s room holds it now (Empty when it isn't open).
fn live_at(app: &Shared, file: &str, cell: &str) -> gridcraft_engine::core::Value {
    use gridcraft_engine::core::{CellRef, Value};
    app.rooms.live_workbook(file).map(|wb| wb.sheets[0].value(CellRef::parse(cell).unwrap())).unwrap_or(Value::Empty)
}

/// Why the import of `range` in `file`'s room shows #REF! ("" when it doesn't).
fn import_error(app: &Shared, file: &str, range: &str) -> String {
    let Some(wb) = app.rooms.live_workbook(file) else { return String::new() };
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    sync::set_workbook(&mut s, (*wb).clone());
    let list = s.execute("imports.list", json!({})).unwrap();
    let found = list["imports"].as_array().unwrap().iter().find(|i| i["range"] == range).cloned().unwrap_or_default();
    found["error"].as_str().unwrap_or_default().to_string()
}

/// Polls until the condition holds; whether it did. Waits at least 60 s (card 185: `secs` is
/// how long it usually takes at most, but a busy build machine can take far longer, and the
/// cap should only ever matter on a real hang).
fn wait_secs(secs: u64, mut cond: impl FnMut() -> bool) -> bool {
    let end = std::time::Instant::now() + Duration::from_secs(secs.max(60));
    while !cond() && std::time::Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    cond()
}

fn formula(source: &str, range: &str) -> serde_json::Value {
    json!({"cell": "C1", "input": format!("=IMPORTRANGE(\"{source}\",\"{range}\")")})
}

fn announced(app: &Shared) -> usize {
    app.rooms.announcements.load(std::sync::atomic::Ordering::Relaxed)
}

/// Waits (at most 120 s: only a real hang hits it) until the files have settled: no IMPORTRANGE
/// read under way and no announcement for longer than a room may hold one back
/// (ANNOUNCE_MAX, plus a second for the room to act). Card 185: judged from what the rooms
/// are doing, not from a fixed sample of the clock, so a busy machine only makes it slower.
/// Whether it settled.
fn settled(app: &Shared) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    let busy = || app.rooms.import_reads.load(Relaxed) != app.rooms.import_reads_done.load(Relaxed);
    let window = ANNOUNCE_MAX + Duration::from_secs(1);
    let end = Instant::now() + Duration::from_secs(120);
    let (mut last, mut since) = (announced(app), Instant::now());
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
        let now = announced(app);
        if now != last || busy() {
            (last, since) = (now, Instant::now());
        } else if since.elapsed() >= window {
            return true;
        }
    }
    false
}

/// Waits until no announcement has been made for `quiet_ms` (at most 60 s): a fixed sleep is
/// too short on a busy machine, when each hop takes longer than its usual second or so.
fn wait_quiet(app: &Shared, quiet_ms: u64) {
    let end = Instant::now() + Duration::from_secs(60);
    let (mut last, mut since) = (announced(app), Instant::now());
    while Instant::now() < end && since.elapsed() < Duration::from_millis(quiet_ms) {
        std::thread::sleep(Duration::from_millis(50));
        let now = announced(app);
        if now != last {
            (last, since) = (now, Instant::now());
        }
    }
}

/// Card #73: A <- B <- C with B closed and C open: an edit in A wakes B without tabs, B
/// passes the change on, C shows it, and B closes again. D imports from A too but nobody
/// imports from D: it stays closed.
#[test]
fn a_change_passes_through_a_closed_file_in_the_middle() {
    use gridcraft_engine::core::Value;
    let (app, _, dir) = app_with(true);
    let ids = xlsx_files(&app, &dir, &["ca", "cb", "cc", "cd"]);
    let (a, b, c, d) = (&ids[0], &ids[1], &ids[2], &ids[3]);
    let boss = crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
    for (dest, source) in [(b, a), (c, b), (d, a)] {
        crate::imports::set_allowed(&app.imports, &app.store, dest, source, "boss").unwrap();
    }
    let me = |file: &str, name: &str| join_as(&app, file, name, &format!("tab-{name}"), Some(boss.clone()), true);
    for (file, name) in [(b, "tb"), (d, "td")] {
        let mut t = me(file, name);
        edit(&app, file, &mut t, "cell.set", formula(a, "A1"));
        assert!(wait_secs(10, || live_at(&app, file, "C1") == Value::number(1.0)), "{name} reads A");
        app.rooms.send(&app, file, RoomMsg::Leave { client: name.into() });
    }
    assert!(wait_secs(40, || !is_open(&app, b) && !is_open(&app, d)), "B and D close");
    let mut ta = me(a, "ta");
    let mut tc = me(c, "tc");
    edit(&app, c, &mut tc, "cell.set", formula(b, "C1"));
    assert!(wait_secs(10, || live_at(&app, c, "C1") == Value::number(1.0)), "C reads B's imported value from disk");
    assert!(!is_open(&app, b));

    edit(&app, a, &mut ta, "cell.set", json!({"cell": "A1", "input": "42"}));
    assert!(wait_secs(20, || live_at(&app, c, "C1") == Value::number(42.0)), "the edit in A reaches C through the closed B");
    assert!(!is_open(&app, d), "D (nobody downstream) was not woken");
    assert!(wait_secs(40, || !is_open(&app, b)), "the woken B closes again");
    let _ = std::fs::remove_dir_all(dir);
}

/// Card #73: A imports from B and B from A, over the same cells: both imports stop and show
/// circular, and the messages between the two rooms end (counted).
#[test]
fn a_loop_of_imports_stops_and_shows_circular() {
    let (app, _, dir) = app_with(true);
    let ids = xlsx_files(&app, &dir, &["la", "lb"]);
    let (a, b) = (&ids[0], &ids[1]);
    let boss = crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
    crate::imports::set_allowed(&app.imports, &app.store, a, b, "boss").unwrap();
    crate::imports::set_allowed(&app.imports, &app.store, b, a, "boss").unwrap();
    let mut ta = join_as(&app, a, "ta", "tab-a", Some(boss.clone()), true);
    let mut tb = join_as(&app, b, "tb", "tab-b", Some(boss), true);
    // B!C1:E1 = A!A1:C1, and A!C1:E1 = B!C1:E1: A!E1 = B!E1 = A!C1, A's own import comes
    // back to itself. (Was A!C1 = B!C1 = A!A1: no loop of cells, and it showed circular only
    // when B's own first announcement happened to reach A while A's edit was waiting to go
    // out; GitHub CI hit the other order.)
    edit(&app, b, &mut tb, "cell.set", formula(a, "A1:C1"));
    assert!(wait_secs(10, || live_at(&app, b, "C1") == gridcraft_engine::core::Value::number(1.0)));
    edit(&app, a, &mut ta, "cell.set", formula(b, "C1:E1"));
    // The loop is read from the formulas, whatever order the rooms ran in.
    assert!(crate::imports::loops_back(&app, a, b, "C1:E1"), "A's import is a loop");
    assert!(crate::imports::loops_back(&app, b, a, "A1:C1"), "B's import is a loop");
    assert!(wait_secs(20, || import_error(&app, a, "C1:E1") == "circular"), "A's import shows circular");
    assert!(wait_secs(20, || import_error(&app, b, "A1:C1") == "circular"), "B's import shows circular");
    // Quiet first: on a busy machine a newer read can still be under way and briefly replace
    // circular before the next mark (the build box under load, card 185); only a stale read is tested.
    assert!(settled(&app), "the messages end");
    assert_eq!(import_error(&app, a, "C1:E1"), "circular", "still circular once quiet");
    // A read of A's import that started before the mark and finishes after it (a busy
    // machine) is out of date: it must not overwrite circular.
    app.rooms.deliver_imports(a, vec![(b.to_string(), "C1:E1".to_string(), Ok(json!([[1.0, null, 1.0]])))], 0, Vec::new());
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(import_error(&app, a, "C1:E1"), "circular", "a late, older read leaves circular");
    let n = announced(&app);
    assert!(n <= 8, "a handful of messages, not endless: {n}");

    // A new edit in the loop: again a few messages, then quiet; still circular.
    edit(&app, a, &mut ta, "cell.set", json!({"cell": "A1", "input": "5"}));
    assert!(settled(&app), "the messages end after an edit too");
    let more = announced(&app) - n;
    assert!(more <= 4, "an edit in a loop sends a few messages: {more}");
    assert_eq!(import_error(&app, a, "C1:E1"), "circular");
    let _ = std::fs::remove_dir_all(dir);
}

/// Card #73: A and B import from each other, but not each other's imported cells
/// (B!C1 = A!A1, A!C1 = B!C1, A!A1 is a plain value): not a loop, both show the value.
#[test]
fn importing_each_others_other_cells_is_not_a_loop() {
    let (app, _, dir) = app_with(true);
    let ids = xlsx_files(&app, &dir, &["na", "nb"]);
    let (a, b) = (&ids[0], &ids[1]);
    let boss = crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
    crate::imports::set_allowed(&app.imports, &app.store, a, b, "boss").unwrap();
    crate::imports::set_allowed(&app.imports, &app.store, b, a, "boss").unwrap();
    let mut ta = join_as(&app, a, "ta", "tab-a", Some(boss.clone()), true);
    let mut tb = join_as(&app, b, "tb", "tab-b", Some(boss), true);
    edit(&app, b, &mut tb, "cell.set", formula(a, "A1"));
    assert!(wait_secs(10, || live_at(&app, b, "C1") == gridcraft_engine::core::Value::number(1.0)));
    edit(&app, a, &mut ta, "cell.set", formula(b, "C1"));
    assert!(wait_secs(10, || live_at(&app, a, "C1") == gridcraft_engine::core::Value::number(1.0)), "A shows B's value");
    assert!(!crate::imports::loops_back(&app, a, b, "C1"));
    assert!(!crate::imports::loops_back(&app, b, a, "A1"));
    assert_eq!(import_error(&app, a, "C1"), "");
    assert_eq!(import_error(&app, b, "A1"), "");
    let _ = std::fs::remove_dir_all(dir);
}

/// Card #73: a chain of 12 files, each importing from the one before: an edit in the first
/// passes through 10 files (MAX_HOPS) and stops; 9 messages.
#[test]
fn a_chain_of_twelve_stops_after_ten() {
    use gridcraft_engine::core::Value;
    let (app, _, dir) = app_with(true);
    let names: Vec<String> = (0..12).map(|i| format!("k{i:02}")).collect();
    let ids = xlsx_files(&app, &dir, &names.iter().map(String::as_str).collect::<Vec<_>>());
    let boss = crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
    let mut tabs: Vec<Tab> = ids.iter().zip(&names).map(|(id, n)| join_as(&app, id, n, &format!("tab-{n}"), Some(boss.clone()), true)).collect();
    for i in 1..12 {
        crate::imports::set_allowed(&app.imports, &app.store, &ids[i], &ids[i - 1], "boss").unwrap();
        let range = if i == 1 { "A1" } else { "C1" };
        edit(&app, &ids[i], &mut tabs[i], "cell.set", formula(&ids[i - 1], range));
        assert!(wait_secs(10, || live_at(&app, &ids[i], "C1") == Value::number(1.0)), "{} reads", names[i]);
    }
    wait_quiet(&app, 4000);
    let n = announced(&app);

    edit(&app, &ids[0], &mut tabs[0], "cell.set", json!({"cell": "A1", "input": "42"}));
    assert!(wait_secs(60, || live_at(&app, &ids[9], "C1") == Value::number(42.0)), "the 10th file shows the edit");
    wait_quiet(&app, 5000);
    assert_eq!(live_at(&app, &ids[10], "C1"), Value::number(1.0), "the 11th does not");
    assert_eq!(live_at(&app, &ids[11], "C1"), Value::number(1.0));
    assert_eq!(announced(&app) - n, 9, "one message per hop, none past the limit");
    let _ = std::fs::remove_dir_all(dir);
}

/// Card 177 follow-up: a file moved by hand while the walk can only read part of the
/// store (one folder fails). `recheck_place` gives `Unreadable`, drops no id (the moved
/// file's old id, nor those in the unreadable folder), and a save for the old id lands
/// nowhere: no second copy at the old path, the moved file untouched, the id kept.
fn hand_moved_with_a_partial_walk() -> (Shared, String, String, String, std::path::PathBuf) {
    let (app, _, dir) = app();
    for d in ["Old", "New", "Other"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(dir.join("Old/m.csv"), "a,b\n1,2\n").unwrap();
    std::fs::write(dir.join("Other/o.csv"), "o\n").unwrap();
    // Old keeps another file, so the moved file is not "under an empty folder" (the hold).
    std::fs::write(dir.join("Old/keep.csv"), "k\n").unwrap();
    let ix = app.store.synced_index().unwrap();
    let id_at = |p: &str| ix.iter().find(|(_, v)| *v == p).map(|(k, _)| k.clone()).unwrap();
    let (m, o) = (id_at("Old/m.csv"), id_at("Other/o.csv"));
    std::fs::rename(dir.join("Old/m.csv"), dir.join("New/m.csv")).unwrap();
    crate::store::tests::READ_DIR_FAILS.with(|f| f.borrow_mut().push("Other".into()));
    (app, m, o, "New/m.csv".into(), dir)
}

#[test]
fn a_partial_walk_in_a_recheck_is_unreadable_and_drops_no_id() {
    let (app, m, o, _, dir) = hand_moved_with_a_partial_walk();
    let place = recheck_place(&app, &m);
    crate::store::tests::READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
    assert!(matches!(&place, Place::Unreadable(Some(p)) if p == "Old/m.csv"), "unreadable at the last indexed place");
    let ix = app.store.load_index();
    assert_eq!(ix.get(&m).map(String::as_str), Some("Old/m.csv"), "the moved file's old id is kept");
    assert_eq!(ix.get(&o).map(String::as_str), Some("Other/o.csv"), "ids in the unreadable folder are kept");
    // Folder back: a complete look now ends the old id (a hand move gives a new one).
    let place = recheck_place(&app, &m);
    assert!(matches!(place, Place::At(None)), "a complete walk: the old id names nothing");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_save_of_a_file_in_the_bin_says_so() {
    let (app, id, dir) = app();
    {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        app.store.route_said("DELETE", &["files".to_string(), id.clone()], &HashMap::new(), None, b"").unwrap();
    }
    let r = save_file(&app, &id, (&Workbook::default(), 0), &Default::default(), (None, false), None, None);
    let Err(SaveError::Failed(why)) = r else { panic!("saved a file that is in the Bin") };
    assert_eq!(why.said, "the file was moved to the bin");
    assert!(!dir.join("t.csv").exists(), "nothing is written at its old place");
    let _ = std::fs::remove_dir_all(dir);
}

/// A small real .ods. The engine reads these and can't write them.
pub(crate) fn ods_file() -> Vec<u8> {
    use std::io::Write;
    let content = r#"<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:spreadsheet><table:table table:name="Data"><table:table-row><table:table-cell office:value-type="float" office:value="7"/></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (part, body) in [("mimetype", "application/vnd.oasis.opendocument.spreadsheet"), ("content.xml", content)] {
        zip.start_file(part, stored).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// Whether `bytes` are what `name` says: a zip with the OpenDocument type, a zip, or text.
pub(crate) fn is_format_of(name: &str, bytes: &[u8]) -> bool {
    let has = |what: &[u8]| bytes.windows(what.len()).any(|w| w == what);
    match name.rsplit_once('.').unwrap().1 {
        "ods" => bytes.starts_with(b"PK") && has(b"application/vnd.oasis.opendocument.spreadsheet"),
        "xlsx" => bytes.starts_with(b"PK") && has(b"xl/workbook.xml"),
        _ => !bytes.starts_with(b"PK"),
    }
}

/// Card 640: a sheet's bytes are made for the name it had before the save takes the lock. With the file moved
/// away by hand at that moment they were made for "file.xlsx", and put in the .csv or .ods once it was back.
#[test]
fn a_save_of_a_file_moved_by_hand_keeps_its_format() {
    moved_by_hand("m.csv");
}

/// The same for an .ods.
#[test]
fn a_save_of_a_file_moved_by_hand_keeps_its_format_ods() {
    moved_by_hand("m.ods");
}

fn moved_by_hand(name: &str) {
    let (app, _, dir) = app();
    for d in ["Old", "Other"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(dir.join("Other/o.csv"), "o\n").unwrap();
    let from = dir.join("Old").join(name);
    std::fs::write(&from, "a,b\n1,2\n").unwrap();
    let id = app.store.synced_index().unwrap().into_iter().find(|(_, p)| p.ends_with(name)).unwrap().0;
    let before = app.store.version_of(&from).unwrap();
    let save = || save_file(&app, &id, (&Workbook::default(), 0), &Default::default(), (None, false), Some(&before), None);
    // Away at the first look, back at the second. A folder that can't be read then keeps the id.
    let away = dir.join("Other").join(name);
    std::fs::rename(&from, &away).unwrap();
    crate::store::tests::READ_DIR_FAILS.with(|f| f.borrow_mut().push("Other".into()));
    let (back, to) = (away.clone(), from.clone());
    set_on_save(&dir, move || std::fs::rename(&back, &to).map_err(|e| e.to_string()));
    let r = save();
    crate::store::tests::READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
    ON_SAVE.lock().unwrap().retain(|(d, _)| d != &dir);
    let now = std::fs::read(if from.exists() { &from } else { &away }).unwrap();
    assert_eq!(String::from_utf8_lossy(&now), "a,b\n1,2\n", "{name}: nothing is written without its name");
    let Err(SaveError::Failed(why)) = r else { panic!("{name}: saved without its name") };
    assert_eq!(why.said, "the file can't be found right now");
    // There again: the next save goes through, in the file's own format.
    if away.exists() {
        std::fs::rename(&away, &from).unwrap();
    }
    if name.ends_with(".ods") {
        // The engine can't write one: refused, and the file stays as it was.
        assert!(matches!(save(), Err(SaveError::Failed(why)) if why.said.contains("ODS")));
        assert_eq!(std::fs::read(&from).unwrap(), b"a,b\n1,2\n");
    } else {
        assert!(save().is_ok(), "{name}");
        assert!(is_format_of(name, &std::fs::read(&from).unwrap()), "{name} holds another format");
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// Card 640: the same in an open room: its folder goes and comes back while somebody types. The change waits,
/// and is saved by itself, in the file's own format.
#[test]
fn what_was_typed_while_the_file_was_away_is_saved_when_it_is_back() {
    away_and_back("m.csv");
}

/// The same for an .ods, which can't be saved in its own format: it stays as it was, and the page is told.
#[test]
fn an_ods_that_was_away_never_gets_another_format() {
    away_and_back("m.ods");
}

fn away_and_back(name: &str) {
    let (app, _, dir) = app();
    std::fs::create_dir_all(dir.join("Up/Old")).unwrap();
    let file = dir.join("Up/Old").join(name);
    std::fs::write(&file, "a,b\n1,2\n").unwrap();
    let id = app.store.synced_index().unwrap().into_iter().find(|(_, p)| p.ends_with(name)).unwrap().0;
    let ods = name.ends_with(".ods");
    if ods {
        std::fs::write(&file, ods_file()).unwrap();
    }
    // Taken now: on a busy machine the change is saved before this test has looked again.
    let before = app.store.version_of(&file).unwrap();
    let mut a = join(&app, &id, "a");
    let (up, out) = (dir.join("Up/Old"), dir.with_extension("away"));
    std::fs::rename(&up, &out).unwrap();
    edit(&app, &id, &mut a, "cell.set", json!({"cell": "C1", "input": "typed meanwhile"}));
    // Back in the middle of a save, or after the page was told.
    let (from, to, app2) = (out.clone(), up.clone(), app.clone());
    let back = move || {
        if from.exists() {
            std::fs::rename(&from, &to).map_err(|e| e.to_string())?;
        }
        let _g = app2.lock.lock().unwrap_or_else(|e| e.into_inner());
        app2.store.synced_index().map(|_| ()).map_err(|e| e.to_string())
    };
    set_on_save(&dir, back.clone());
    while !matches!(next(&mut a), ToClient::Moved { binned: true, .. } | ToClient::NotSaved { .. }) {}
    std::thread::sleep(SAVE_IDLE + Duration::from_millis(500));
    back().unwrap();
    assert!(is_format_of(name, &std::fs::read(&file).unwrap()), "{name} holds another format");
    if ods {
        while !matches!(next(&mut a), ToClient::NotSaved { why } if why.contains("ODS")) {}
        assert_eq!(std::fs::read(&file).unwrap(), ods_file(), "as it was");
        let _ = std::fs::remove_dir_all(dir);
        return;
    }
    while !matches!(next(&mut a), ToClient::Saved { .. }) {}
    let now = std::fs::read(&file).unwrap();
    assert!(is_format_of(name, &now), "{name} holds another format");
    assert_ne!(app.store.version_of(&file).unwrap(), before, "{name}: written");
    assert!(holds(name, &now, "typed meanwhile"), "{name}");
    let _ = std::fs::remove_dir_all(dir);
}

/// Whether the spreadsheet `bytes`, opened as `name`, has `text` in C1.
pub(crate) fn holds(name: &str, bytes: &[u8], text: &str) -> bool {
    let mut s = Session::new();
    s.execute("file.open", json!({ "name": name, "base64": gridcraft_engine::io::base64_encode(bytes) })).unwrap();
    let mut with = Session::new();
    with.execute("file.open", json!({ "name": name, "base64": gridcraft_engine::io::base64_encode(bytes) })).unwrap();
    with.execute("cell.set", json!({"cell": "C1", "input": text})).unwrap();
    sync::fingerprint(&s.active().unwrap().wb) == sync::fingerprint(&with.active().unwrap().wb)
}

#[test]
fn a_save_while_the_hand_moved_file_is_unreadable_lands_nowhere() {
    let (app, m, o, moved, dir) = hand_moved_with_a_partial_walk();
    let wb = Workbook::default();
    let r = save_file(&app, &m, (&wb, 0), &Default::default(), (None, false), None, None);
    crate::store::tests::READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
    assert!(matches!(r, Err(SaveError::Failed(_))), "the save is refused, not written somewhere");
    assert!(!dir.join("Old/m.csv").exists(), "no second copy at the old path");
    assert_eq!(std::fs::read_to_string(dir.join(&moved)).unwrap(), "a,b\n1,2\n", "the moved file is untouched");
    let ix = app.store.load_index();
    assert_eq!(ix.get(&m).map(String::as_str), Some("Old/m.csv"), "the id is not lost");
    assert_eq!(ix.get(&o).map(String::as_str), Some("Other/o.csv"), "no other id dropped");
    let copies = ix.values().filter(|p| p.ends_with("m.csv") && **p != "Old/m.csv").count();
    assert!(copies <= 1, "at most the one new id for the moved file: {ix:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// Card 640: a tab that was away while the file went to the Bin, or came back, hears on joining where it is.
#[test]
fn joining_says_whether_the_file_is_in_the_bin() {
    let (app, file, dir) = app();
    let mut a = join(&app, &file, "a");
    let route = |method: &str, path: &[&str], q: &[(&str, String)]| {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        crate::listcache::changed();
        let path: Vec<String> = path.iter().map(|p| p.to_string()).collect();
        let q: HashMap<String, String> = q.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
        app.store.route_said(method, &path, &q, None, b"").unwrap()
    };
    let told = |a: &mut Tab, want: bool| while !matches!(next(a), ToClient::Moved { binned, .. } if binned == want) {};
    let welcome = |name: &str| {
        let (out, rx) = unbounded_channel();
        app.rooms.send(
            &app,
            &file,
            RoomMsg::Join { client: name.into(), tab: name.into(), user: None, can_edit: true, out, have: None, last: None, line: None },
        );
        let mut t =
            Tab { name: name.into(), rx, session: Session::new(), seq: 0, cseq: 0, done: Default::default(), dirty: (false, None), seen: vec![] };
        match next(&mut t) {
            ToClient::Welcome { binned, .. } => binned,
            m => panic!("expected welcome, got {m:?}"),
        }
    };
    assert!(!welcome("b"));
    let crate::store::Reply::Json(gone, _) = route("DELETE", &["files", &file], &[]) else { panic!("binned") };
    told(&mut a, true);
    assert!(welcome("c"), "in the Bin");
    route("POST", &["bin", "restore"], &[("name", gone["bin"].as_str().unwrap().to_string())]);
    told(&mut a, false);
    assert!(!welcome("d"), "restored");
    let _ = std::fs::remove_dir_all(dir);
}

/// Card 640: whoever opens a spreadsheet hears when the FILE was last saved, not when its room was
/// opened, and nobody's name for a change made outside Starbase.
#[test]
fn joining_gives_the_files_own_time() {
    let (app, file, dir) = app();
    let old = std::time::SystemTime::now() - Duration::from_secs(9 * 86_400);
    std::fs::File::options().write(true).open(dir.join("t.csv")).unwrap().set_modified(old).unwrap();
    let day = 86_400;
    crate::spaces::note_changed(&app.store, &file, "ada").unwrap();
    let welcome = |name: &str| {
        let (out, rx) = unbounded_channel();
        app.rooms.send(
            &app,
            &file,
            RoomMsg::Join { client: name.into(), tab: name.into(), user: None, can_edit: true, out, have: None, last: None, line: None },
        );
        let mut t =
            Tab { name: name.into(), rx, session: Session::new(), seq: 0, cseq: 0, done: Default::default(), dirty: (false, None), seen: vec![] };
        match next(&mut t) {
            ToClient::Welcome { saved_at, last_edit, .. } => (saved_at.unwrap(), last_edit.map(|e| e.by)),
            m => panic!("expected welcome, got {m:?}"),
        }
    };
    let at = old.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    assert_eq!(welcome("a"), (at, Some("ada".to_string())), "noted since: that change is the newest known");
    leave(&app, &file, "a");
    // Written again later by something else: a day after the change that was noted.
    let outside = std::time::SystemTime::now() + Duration::from_secs(day);
    std::fs::File::options().write(true).open(dir.join("t.csv")).unwrap().set_modified(outside).unwrap();
    let changed = crate::store::now() as i64 + 3600;
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        let (at, by) = welcome("b");
        leave(&app, &file, "b");
        if at > changed {
            assert_eq!(by, None);
            break;
        }
        assert!(Instant::now() < end, "the room never noticed the newer file");
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// Two files made by hand in one folder (so neither is "under an empty folder" when the other goes),
/// with their ids, for the two races below.
fn two_files() -> (Shared, String, String, std::path::PathBuf) {
    let dir = crate::testapp::temp_folder("starsheets-live");
    // A store lock of its own: another test holding the shared one would put these two in turn.
    let lock = Box::leak(Box::new(crate::lockstat::TimedMutex::new()));
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let app: Shared = Arc::new(App::for_test(store).base(dir.clone()).auth(false).lock(lock).build());
    std::fs::create_dir_all(dir.join("Two")).unwrap();
    for n in ["gone.csv", "stays.csv"] {
        std::fs::write(dir.join("Two").join(n), "a\n").unwrap();
    }
    let ix = app.store.synced_index().unwrap();
    let id_at = |p: &str| ix.iter().find(|(_, v)| *v == p).map(|(k, _)| k.clone()).unwrap();
    let (gone, stays) = (id_at("Two/gone.csv"), id_at("Two/stays.csv"));
    (app, gone, stays, dir)
}

type Look = fn(&Shared, &str);

/// A room's save looks its file up.
fn save_look(app: &Shared, id: &str) {
    let _ = save_file(app, id, (&Workbook::default(), 0), &Default::default(), (None, false), None, None);
}

/// IMPORTRANGE looks its source up.
fn import_look(app: &Shared, id: &str) {
    let _ = crate::imports::fetch(app, "0000000000000000", None, id, "A1:B2");
}

/// A room reads an import somebody allowed; its source is looked up before the read itself.
fn allowed_import_look(app: &Shared, id: &str) {
    let dest = "0000000000000000";
    let mut allowed = serde_json::Map::new();
    allowed.insert(dest.into(), json!({ id: { "by": "", "at": 1 } }));
    std::fs::write(app.store.meta().join("imports.json"), serde_json::Value::Object(allowed).to_string()).unwrap();
    assert!(matches!(crate::imports::fetch_allowed(app, dest, id, "A1:B2"), Err(crate::imports::Fail::NotFound)), "looked up, and gone");
}

/// `look`, as its own thread does it.
fn on_a_thread(look: Look, app: &Shared, id: &str) -> std::sync::mpsc::Receiver<()> {
    let (tx, rx) = std::sync::mpsc::channel();
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || {
        look(&app, &id);
        let _ = tx.send(());
    });
    rx
}

/// Card 647's 404 on a delete: a room's save looked its file up without the store lock. With the
/// file just gone to the Bin that look walks the folders and saves the ids itself, through the same
/// `index.json.tmp` as the delete: one of the two then found its temp gone, and the delete answered
/// 404 "not found" with the file in the Bin.
#[test]
fn a_delete_beside_the_rooms_save_is_not_answered_not_found() {
    let (app, gone, stays, dir) = two_files();
    let tmp = app.store.meta().join("index.json.tmp");
    let app2 = app.clone();
    let id = gone.clone();
    let begun = std::cell::Cell::new(false);
    crate::store::index_unlocked_tests::ON_SYNC.with(|h| {
        *h.borrow_mut() = Some(Box::new(move |p| {
            // The delete has moved the file and is about to rename its new ids in.
            if p == tmp && !begun.replace(true) {
                // Without the lock the save is done long before this; with it, it waits for the delete.
                let _ = on_a_thread(save_look, &app2, &id).recv_timeout(Duration::from_secs(3));
            }
        }))
    });
    let r = {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        app.store.route_said("DELETE", &["files".to_string(), gone.clone()], &Default::default(), None, b"")
    };
    crate::store::index_unlocked_tests::ON_SYNC.with(|h| *h.borrow_mut() = None);
    let said = r.as_ref().err().map(|b| (b.code, b.msg.clone()));
    let state = format!("at its place: {}, in the Bin: {}", dir.join("Two/gone.csv").exists(), dir.join(".bin/gone.csv").exists());
    assert_eq!(said, None, "the delete's answer ({state})");
    assert!(dir.join(".bin/gone.csv").exists(), "{state}");
    let ix = app.store.load_index();
    assert!(!ix.contains_key(&gone) && ix.contains_key(&stays), "{ix:?}");
}

/// The same look without the lock writes ids it read before its walk: a file made meanwhile lost
/// the id its maker had just been given, so opening it answered "no such file".
#[test]
fn a_file_made_beside_the_rooms_save_keeps_its_id() {
    made_beside(save_look);
}

#[test]
fn a_file_made_beside_an_import_keeps_its_id() {
    made_beside(import_look);
}

#[test]
fn a_file_made_beside_an_allowed_import_keeps_its_id() {
    made_beside(allowed_import_look);
}

fn made_beside(look: Look) {
    let (app, gone, _, dir) = two_files();
    std::fs::remove_file(dir.join("Two/gone.csv")).unwrap();
    let root = app.store.root.clone();
    let slow = &crate::store::tests::SLOW_WALK;
    slow.lock().unwrap().push((root.clone(), Duration::from_millis(1500)));
    let saved = on_a_thread(look, &app, &gone);
    assert!(wait_secs(20, || !slow.lock().unwrap().iter().any(|(r, _)| *r == root)), "the look is in its walk");
    let made = {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        let q = [("folder".to_string(), "Two".to_string()), ("name".to_string(), "new.csv".to_string())].into();
        match app.store.route_said("POST", &["files".to_string()], &q, None, b"n\n") {
            Ok(crate::store::Reply::Json(v, 201)) => v["id"].as_str().unwrap().to_string(),
            _ => panic!("the new file is made"),
        }
    };
    saved.recv_timeout(Duration::from_secs(20)).unwrap();
    let read = {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        app.store.route_said("GET", &["files".to_string(), made.clone()], &Default::default(), None, b"").err().map(|b| (b.code, b.msg))
    };
    assert!(dir.join("Two/new.csv").exists());
    assert_eq!(read, None, "opening the new file by the id its maker got; ids now: {:?}", app.store.load_index());
}
