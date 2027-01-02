//! Transfer jobs (card 179, spec card177 tests 17-23, 25, 26, 31-33). Small fixtures stand in
//! for big folders: a per-store "slow" knob keeps a job running long enough to test around it.

use super::*;
use std::time::{Duration, Instant};

/// Test-only behaviour of the next job started on a store root.
pub(crate) struct Knobs {
    /// Free bytes the destination reports (default: plenty).
    pub free: Option<u64>,
    /// A pause after every file copied.
    pub slow_ms: u64,
    /// ENOSPC once this many bytes have been written.
    pub fail_after: Option<u64>,
    /// The thread just stops (a kill -9) after this many files.
    pub kill_at_file: Option<u64>,
    /// The thread stops right after the copy, before Finish (a kill -9 there).
    pub hold: bool,
    /// The copy waits after its first file until the test calls [`resume`] (or cancels): a
    /// job that is surely still running, however slow or busy the machine (card 185: no
    /// timing guesses).
    pub paused: bool,
    pub killed: bool,
    pub on_round: Option<Box<dyn FnMut(u32) + Send>>,
}

impl Default for Knobs {
    fn default() -> Self {
        Knobs { free: Some(1 << 50), slow_ms: 0, fail_after: None, kill_at_file: None, hold: false, paused: false, killed: false, on_round: None }
    }
}

static KNOBS: std::sync::LazyLock<Mutex<HashMap<PathBuf, Knobs>>> = std::sync::LazyLock::new(Default::default);

pub(crate) fn knobs_for(root: &Path) -> Knobs {
    let every = || lock(&PAUSE_EVERY).contains(root).then(paused);
    lock(&KNOBS).remove(root).or_else(every).unwrap_or_default()
}

/// Roots where every job pauses after its first file ([`pause_every`]).
static PAUSE_EVERY: std::sync::LazyLock<Mutex<std::collections::HashSet<PathBuf>>> = std::sync::LazyLock::new(Default::default);

/// From now on every job of `store` waits after its first file until [`resume_job`].
pub(crate) fn pause_every(store: &Store) {
    lock(&PAUSE_EVERY).insert(store.root.clone());
}

fn set(store: &Store, k: Knobs) {
    lock(&KNOBS).insert(store.root.clone(), k);
}

pub(crate) fn fault(run: &Run, n: u64) -> io::Result<()> {
    if lock(&run.knobs).fail_after.is_some_and(|x| run.done.load(Relaxed) + n > x) {
        return Err(io::Error::from_raw_os_error(28));
    }
    Ok(())
}

pub(crate) fn after_file(run: &Run) -> io::Result<()> {
    let (slow, kill) = {
        let k = lock(&run.knobs);
        (k.slow_ms, k.kill_at_file)
    };
    if slow > 0 {
        std::thread::sleep(Duration::from_millis(slow));
    }
    // Paused: until the test says so, however long its checks take (a sweep over every route took
    // more than the two minutes this once waited, and the move landed under it). A test that
    // forgets to resume leaves a sleeping thread, and its own wait for the job gives up by itself.
    while lock(&run.knobs).paused && !run.cancelled() {
        std::thread::sleep(Duration::from_millis(2));
    }
    if kill.is_some_and(|k| run.files_done.load(Relaxed) >= k) {
        lock(&run.knobs).killed = true;
        return Err(io::Error::other("killed (test)"));
    }
    Ok(())
}

pub(crate) fn on_round(run: &Run, round: u32) {
    let mut k = lock(&run.knobs);
    if round == 1 && k.hold {
        // Stopped after the copy: the record still says `copying`.
        k.killed = true;
    }
    if let Some(f) = k.on_round.as_mut() {
        f(round);
    }
}

fn call_body(store: &Store, method: &str, url: &str, body: &[u8]) -> (u16, Value) {
    call_if(store, method, url, body, None)
}

fn call_if(store: &Store, method: &str, url: &str, body: &[u8], if_match: Option<&str>) -> (u16, Value) {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let p: Vec<String> = path.split('/').map(str::to_string).collect();
    let q: HashMap<String, String> = query.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    match store.route_said(method, &p, &q, if_match, body) {
        Ok(Reply::Json(v, code)) => (code, v),
        Ok(Reply::List(list, code)) => (code, list.to_value()),
        Ok(Reply::File { .. }) => (200, Value::Null),
        Err(b) => (b.code, json!({"error": b.msg})),
    }
}

/// As main.rs calls the store: under the store lock.
fn call(store: &Store, method: &str, url: &str) -> (u16, Value) {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    call_body(store, method, url, b"")
}

/// A/Big (Plan.xlsx + `n` small files in sub/), B, C.
fn fixture(n: usize) -> (PathBuf, Store) {
    let dir = crate::testapp::temp_folder("starsheets-xfer");
    fs::create_dir_all(dir.join("A/Big/sub")).unwrap();
    fs::create_dir_all(dir.join("B")).unwrap();
    fs::create_dir_all(dir.join("C")).unwrap();
    fs::write(dir.join("A/Big/Plan.xlsx"), b"plan").unwrap();
    for i in 0..n {
        fs::write(dir.join(format!("A/Big/sub/f{i}.txt")), vec![b'x'; 1000]).unwrap();
    }
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    store.synced_index().unwrap();
    (dir, store)
}

fn id_of(store: &Store, path: &str) -> String {
    store.synced_index().unwrap().into_iter().find(|(_, p)| p == path).map(|(k, _)| k).unwrap_or_default()
}

fn folder_id(store: &Store, path: &str) -> String {
    store.synced_folders().unwrap().into_iter().find(|(_, p)| p == path).map(|(k, _)| k).unwrap_or_default()
}

/// A job that waits after its first file until [`resume`].
fn paused() -> Knobs {
    Knobs { paused: true, ..Default::default() }
}

/// Lets a [`paused`] job go on.
fn resume(id: &str) {
    if let Some(run) = lock(&RUNS).get(id) {
        lock(&run.knobs).paused = false;
    }
}

/// Waits (generous cap: only a real hang hits it) until the job is copying.
fn wait_copying(store: &Store, id: &str) {
    let t = Instant::now();
    while status(store, id)["state"] != "copying" {
        assert!(t.elapsed() < Duration::from_secs(60), "never started copying");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Starts a Move/Copy as if across disks; returns (reply time, the job id).
fn begin(store: &Store, url: &str) -> (Duration, String) {
    let t = Instant::now();
    FORCE_CROSS.with(|c| c.set(true));
    let (code, v) = call(store, "POST", url);
    FORCE_CROSS.with(|c| c.set(false));
    assert_eq!((code, v["moving"].as_bool()), (200, Some(true)), "{v}");
    (t.elapsed(), v["job"].as_str().unwrap().to_string())
}

fn status(store: &Store, id: &str) -> Value {
    call(store, "GET", &format!("transfers/{id}")).1
}

/// Waits until the job has ended; its status.
fn wait(store: &Store, id: &str) -> Value {
    let mut v = Value::Null;
    until_stalled(
        || {
            v = status(store, id);
            if matches!(v["state"].as_str(), Some("done" | "failed" | "cancelled")) { Ok(()) } else { Err(progress(id)) }
        },
        || format!("never ended: {} {}", status(store, id), jobs_report()),
    );
    v
}

/// How long a job may make no progress at all before a test calls it stuck (card 262). Never a
/// cap on the whole job: every file is synced to disk, so with the full suite (and a build)
/// writing at once a few hundred files took over a minute (seen: 182 of 201 files after 60 s,
/// 79 of 300 after 40 s, each still copying), while a real hang makes no progress at all.
pub(crate) const STALL: Duration = Duration::from_secs(60);

/// What a job has done so far (its phase and files and bytes copied); None once its thread ended.
pub(crate) fn progress(id: &str) -> Option<(&'static str, u64, u64)> {
    lock(&RUNS).get(id).map(|r| (r.phase(), r.files_done.load(Relaxed), r.done.load(Relaxed)))
}

/// Polls `check` until it gives Ok; its Err is a measure of progress. Fails with `why()` only
/// once that measure has not changed for [`STALL`].
pub(crate) fn until_stalled<P: PartialEq>(mut check: impl FnMut() -> Result<(), P>, why: impl Fn() -> String) {
    let (mut last, mut since, t0) = (None, Instant::now(), Instant::now());
    loop {
        match check() {
            Ok(()) if t0.elapsed() > Duration::from_secs(30) => {
                // Evidence for card 262's question (slow, or stuck?): long, yet moving all along.
                eprintln!("until_stalled: done after {} s, never stuck {} s", t0.elapsed().as_secs(), STALL.as_secs());
                return;
            }
            Ok(()) => return,
            Err(p) if last.as_ref() != Some(&p) => (last, since) = (Some(p), Instant::now()),
            Err(_) => {}
        }
        assert!(since.elapsed() < STALL, "no progress for {} s: {}", STALL.as_secs(), why());
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Waits until the job's thread has stopped (a test kill).
fn wait_gone(id: &str) {
    let t = Instant::now();
    while lock(&RUNS).contains_key(id) {
        assert!(t.elapsed() < Duration::from_secs(60), "the job thread never stopped");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn hidden_left(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(".starbase-") || n.starts_with(".purging-"))
        .collect()
}

fn count(dir: &Path) -> usize {
    fs::read_dir(dir).map_or(0, Iterator::count)
}

#[test]
fn t17_move_answers_at_once_others_keep_working_ids_follow() {
    let (dir, store) = fixture(200);
    let (plan, big) = (id_of(&store, "A/Big/Plan.xlsx"), folder_id(&store, "A/Big"));
    set(&store, paused());
    // The reply comes while the job is held after its first file: it did not wait for the copy
    // (a reply that waited would only come once the 120 s pause cap ran out, with all files done).
    let (_, id) = begin(&store, "folders/move?path=A/Big&to=B");
    let run = lock(&RUNS).get(&id).cloned().unwrap();
    assert!(run.files_done.load(Relaxed) < 201, "the reply waited for the copy");
    // Meanwhile: listings and saves elsewhere work while the job is mid-copy (the work itself,
    // under the lock).
    wait_copying(&store, &id);
    for _ in 0..5 {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(call_body(&store, "GET", "files", b"").0, 200);
        assert_eq!(call_body(&store, "POST", "files?folder=C&name=Other", b"x").0, 201);
    }
    assert_eq!(run.phase(), "copying", "the job was still mid-copy during those calls");
    // The copy goes on while the store lock is held elsewhere (here): it never takes it.
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let before = run.files_done.load(Relaxed);
        resume(&id);
        until_stalled(
            || {
                let n = run.files_done.load(Relaxed);
                if n >= before + 20 { Ok(()) } else { Err(n) }
            },
            || format!("the copy waited for the lock: {}", jobs_report()),
        );
    }
    let v = wait(&store, &id);
    assert_eq!((v["state"].as_str(), v["path"].as_str()), (Some("done"), Some("B/Big")), "{v}");
    assert!(!dir.join("A/Big").exists(), "source gone");
    assert_eq!(count(&dir.join("B/Big/sub")), 200);
    assert_eq!(id_of(&store, "B/Big/Plan.xlsx"), plan, "the file keeps its id");
    assert_eq!(folder_id(&store, "B/Big"), big, "the folder keeps its id");
    assert!(hidden_left(&dir.join("A")).is_empty() && hidden_left(&dir.join("B")).is_empty());
    assert_eq!((v["bytes"].as_u64(), v["files"].as_u64()), (Some(200 * 1000 + 4), Some(201)), "{v}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn t18_copy_gives_new_ids_and_leaves_the_original() {
    let (dir, store) = fixture(50);
    let plan = id_of(&store, "A/Big/Plan.xlsx");
    set(&store, paused());
    let (_, id) = begin(&store, "folders/copy?path=A/Big&to=B");
    let run = lock(&RUNS).get(&id).cloned().unwrap();
    assert!(run.files_done.load(Relaxed) < 51, "the reply waited for the copy");
    resume(&id);
    let v = wait(&store, &id);
    assert_eq!(v["state"], "done", "{v}");
    assert_eq!((count(&dir.join("A/Big/sub")), count(&dir.join("B/Big/sub"))), (50, 50));
    assert_eq!(id_of(&store, "A/Big/Plan.xlsx"), plan);
    let copy = id_of(&store, "B/Big/Plan.xlsx");
    assert!(!copy.is_empty() && copy != plan);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn t19_killed_mid_copy_rolls_back_at_restart() {
    let (dir, store) = fixture(40);
    set(&store, Knobs { kill_at_file: Some(10), ..Default::default() });
    let (_, id) = begin(&store, "folders/move?path=A/Big&to=B");
    wait_gone(&id);
    assert!(!hidden_left(&dir.join("B")).is_empty(), "a half copy is there before the restart");
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store.recover_transfers();
    }
    assert!(hidden_left(&dir.join("B")).is_empty() && !dir.join("B/Big").exists(), "no half folder");
    assert_eq!(count(&dir.join("A/Big/sub")), 40, "source intact");
    let v = status(&store, &id);
    assert_eq!(v["state"], "failed", "record closed: {v}");
    assert!(v["message"].as_str().unwrap().contains("restarted"), "{v}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn t20_not_enough_space_refused_before_copying() {
    let (dir, store) = fixture(10);
    set(&store, Knobs { free: Some(5_000), ..Default::default() });
    let (_, id) = begin(&store, "folders/move?path=A/Big&to=B");
    let v = wait(&store, &id);
    assert_eq!(v["state"], "failed");
    assert_eq!(v["message"], "Not enough space in \u{201c}B\u{201d} for \u{201c}Big\u{201d} (11 KB needed, 5 KB free).", "{v}");
    assert!(count(&dir.join("B")) == 0, "nothing written");
    assert_eq!(count(&dir.join("A/Big/sub")), 10);
    // Other running jobs to the same disk count too: alone it fits, beside a slow one it doesn't.
    let (dir2, store2) = fixture(40);
    set(&store2, paused());
    let (_, first) = begin(&store2, "folders/copy?path=A/Big&to=B");
    wait_copying(&store2, &first);
    fs::create_dir_all(dir2.join("A/Small")).unwrap();
    fs::write(dir2.join("A/Small/s.txt"), b"s").unwrap();
    set(&store2, Knobs { free: Some(MARGIN + 1_000), ..Default::default() });
    let (_, second) = begin(&store2, "folders/copy?path=A/Small&to=C");
    let v = wait(&store2, &second);
    assert_eq!(v["state"], "failed", "{v}");
    assert!(v["message"].as_str().unwrap().starts_with("Not enough space"), "{v}");
    let _ = call(&store2, "POST", &format!("transfers/{first}/cancel"));
    wait(&store2, &first);
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn t21_cancel_removes_the_staging_and_the_source_is_usable_at_once() {
    let (dir, store) = fixture(100);
    set(&store, paused());
    let (_, id) = begin(&store, "folders/move?path=A/Big&to=B");
    wait_copying(&store, &id);
    assert_eq!(call(&store, "POST", &format!("transfers/{id}/cancel")).0, 200);
    let v = wait(&store, &id);
    assert_eq!((v["state"].as_str(), v["message"].as_str()), (Some("cancelled"), Some(CANCELLED)), "{v}");
    assert!(hidden_left(&dir.join("B")).is_empty() && count(&dir.join("B")) == 0);
    assert_eq!(count(&dir.join("A/Big/sub")), 100);
    assert_eq!(call(&store, "POST", "folders/rename?path=A/Big&name=Big2").0, 200, "usable at once");
    assert_eq!(call(&store, "POST", &format!("transfers/{id}/cancel")).0, 409, "already ended");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn t22_changes_during_the_copy_are_caught_up() {
    let (dir, store) = fixture(5);
    let src = dir.join("A/Big");
    set(
        &store,
        Knobs {
            on_round: Some(Box::new(move |round| {
                if round == 1 {
                    fs::write(src.join("sub/f1.txt"), b"changed on the share").unwrap();
                    fs::write(src.join("sub/new.txt"), b"new").unwrap();
                    fs::remove_file(src.join("sub/f2.txt")).unwrap();
                    fs::create_dir(src.join("sub/inner")).unwrap();
                }
            })),
            ..Default::default()
        },
    );
    let (_, id) = begin(&store, "folders/move?path=A/Big&to=B");
    assert_eq!(wait(&store, &id)["state"], "done");
    let to = dir.join("B/Big/sub");
    assert_eq!(fs::read(to.join("f1.txt")).unwrap(), b"changed on the share");
    assert!(to.join("new.txt").is_file() && to.join("inner").is_dir() && !to.join("f2.txt").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn t23_the_item_is_read_only_while_it_moves() {
    let (dir, store) = fixture(100);
    fs::write(dir.join("C/Note.xlsx"), b"n").unwrap();
    let plan = id_of(&store, "A/Big/Plan.xlsx");
    let note = id_of(&store, "C/Note.xlsx");
    set(&store, paused());
    let (_, id) = begin(&store, "folders/move?path=A/Big&to=B");
    let busy = crate::place::SOMETHING_MOVING;
    for (m, url) in [
        ("POST", "folders/rename?path=A/Big&name=X".to_string()),
        ("DELETE", "folders?path=A/Big".to_string()),
        ("POST", "folders/move?path=A/Big&to=C".to_string()),
        ("POST", "folders/rename?path=A&name=Z".to_string()),
        ("POST", "folders/move?path=C&to=A/Big".to_string()),
        ("POST", format!("files/{note}/move?folder=A/Big")),
        ("POST", format!("files/{plan}/rename?name=Q")),
        ("DELETE", format!("files/{plan}")),
        ("POST", "files?folder=A/Big/sub&name=New".to_string()),
    ] {
        let (code, v) = call(&store, m, &url);
        assert_eq!((code, v["error"].as_str()), (409, Some(busy)), "{m} {url}");
    }
    assert_eq!(store.being_moved("A/Big/sub").as_deref(), Some(busy), "sharing is refused too (main.rs)");
    assert_eq!(store.being_moved("C"), None);
    assert_eq!(call(&store, "POST", "folders/rename?path=C&name=C2").0, 200, "other work goes on");
    let _ = call(&store, "POST", &format!("transfers/{id}/cancel"));
    wait(&store, &id);
    let _ = fs::remove_dir_all(&dir);
}

/// Card 193 S1 (review 1): an upload in pieces can't start, or add a piece, inside a folder that
/// is being moved.
#[test]
fn t23d_no_upload_in_pieces_into_a_moving_folder() {
    let (dir, store) = fixture(100);
    let (code, v) = call(&store, "POST", "files/uploads?folder=A/Big/sub&name=u.bin&size=4&key=k&who=ann");
    assert_eq!(code, 200, "{v}");
    let up = v["upload"].as_str().unwrap().to_string();
    set(&store, paused());
    let (_, id) = begin(&store, "folders/move?path=A/Big&to=B");
    let busy = crate::place::SOMETHING_MOVING;
    let (code, v) = call(&store, "POST", "files/uploads?folder=A/Big/sub&name=w.bin&size=4&key=w&who=ann");
    assert_eq!((code, v["error"].as_str()), (409, Some(busy)), "start: {v}");
    let (code, v) = {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        call_body(&store, "PUT", &format!("files/uploads/{up}?offset=0&who=ann"), b"abcd")
    };
    assert_eq!((code, v["error"].as_str()), (409, Some(busy)), "piece: {v}");
    let _ = call(&store, "POST", &format!("transfers/{id}/cancel"));
    wait(&store, &id);
    let _ = fs::remove_dir_all(&dir);
}

/// Card 177 B4: an open file inside a moving folder can ask whether it is moving (its sharing reply
/// carries it); it clears when the move ends.
#[test]
fn t23c_a_file_inside_a_moving_folder_knows_it_is_moving() {
    let (dir, store) = fixture(20);
    assert_eq!(store.moving_to("A/Big/Plan.xlsx"), None, "nothing moving yet");
    set(&store, paused());
    let (_, id) = begin(&store, "folders/move?path=A/Big&to=B");
    assert_eq!(store.moving_to("A/Big/Plan.xlsx").as_deref(), Some("B"));
    assert_eq!(store.moving_to("A/Big/sub").as_deref(), Some("B"));
    assert_eq!(store.moving_to("A/Other.txt"), None, "beside it is not moving");
    let _ = call(&store, "POST", &format!("transfers/{id}/cancel"));
    wait(&store, &id);
    assert_eq!(store.moving_to("A/Big/Plan.xlsx"), None, "clears when the move ends");
    let _ = fs::remove_dir_all(&dir);
}

/// Card 177 B2: while a big move runs, the list says what is moving and where to, and the server
/// (not only the screen) refuses every write inside it: saving a file, uploading, a new folder.
#[test]
fn t23b_writes_inside_a_moving_folder_are_refused_and_the_list_says_where_it_goes() {
    let (dir, store) = fixture(20);
    let plan = id_of(&store, "A/Big/Plan.xlsx");
    let list = call(&store, "GET", "files").1;
    let version = list["files"].as_array().unwrap().iter().find(|f| f["id"] == plan.as_str()).unwrap()["version"].as_str().unwrap().to_string();
    assert_eq!(store.moves_running(), vec![], "nothing moving yet");
    set(&store, paused());
    let (_, id) = begin(&store, "folders/move?path=A/Big&to=B");
    assert_eq!(store.moves_running(), vec![("A/Big".to_string(), "B".to_string())]);
    let busy = crate::place::SOMETHING_MOVING;
    let (code, v) = call_if(&store, "PUT", &format!("files/{plan}"), b"changed", Some(&version));
    assert_eq!((code, v["error"].as_str()), (409, Some(busy)), "save into a moving folder");
    let (code, v) = call_body(&store, "POST", "files?folder=A/Big&name=Up.txt&as_is=1", b"up");
    assert_eq!((code, v["error"].as_str()), (409, Some(busy)), "upload into a moving folder");
    let (code, v) = call(&store, "POST", "folders?path=A/Big/sub&name=New");
    assert_eq!((code, v["error"].as_str()), (409, Some(busy)), "new folder inside a moving folder");
    assert_eq!(fs::read(dir.join("A/Big/Plan.xlsx")).unwrap(), b"plan", "nothing changed");
    let (code, v) = call(&store, "GET", &format!("files/{plan}"));
    assert_eq!(code, 200, "reading still works: {v}");
    let _ = call(&store, "POST", &format!("transfers/{id}/cancel"));
    wait(&store, &id);
    assert_eq!(store.moves_running(), vec![], "gone from the list when it ends");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn t25_a_file_move_across_disks_uses_the_same_job() {
    let (dir, store) = fixture(0);
    fs::write(dir.join("A/video.mp4"), vec![7u8; 300_000]).unwrap();
    fs::write(dir.join("A/video.mp4.xmp"), b"<edits/>").unwrap();
    let vid = id_of(&store, "A/video.mp4");
    let (_, id) = begin(&store, &format!("files/{vid}/move?folder=B"));
    let v = wait(&store, &id);
    assert_eq!((v["state"].as_str(), v["path"].as_str()), (Some("done"), Some("B/video.mp4")), "{v}");
    assert_eq!(fs::read(dir.join("B/video.mp4")).unwrap().len(), 300_000);
    assert_eq!(fs::read(dir.join("B/video.mp4.xmp")).unwrap(), b"<edits/>", "edits follow");
    assert!(!dir.join("A/video.mp4").exists() && !dir.join("A/video.mp4.xmp").exists());
    assert_eq!(id_of(&store, "B/video.mp4"), vid);
    assert!(hidden_left(&dir.join("A")).is_empty() && hidden_left(&dir.join("B")).is_empty());
    // A big file Copy on one disk is a job too.
    fs::write(dir.join("A/huge.bin"), vec![1u8; (BIG_FILE + 1) as usize]).unwrap();
    let huge = id_of(&store, "A/huge.bin");
    let (code, v) = call(&store, "POST", &format!("files/{huge}/copy?folder=C"));
    assert_eq!((code, v["moving"].as_bool()), (200, Some(true)), "{v}");
    assert_eq!(wait(&store, v["job"].as_str().unwrap())["state"], "done");
    assert!(dir.join("A/huge.bin").is_file() && dir.join("C/huge.bin").is_file());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_cross_disk_move_into_a_drive_is_one_line_when_it_lands() {
    let (dir, store) = fixture(0);
    fs::create_dir_all(dir.join("+abc127")).unwrap();
    fs::write(dir.join("A/clip.mp4"), vec![7u8; 1000]).unwrap();
    let fid = id_of(&store, "A/clip.mp4");
    let (_, id) = begin(&store, &format!("files/{fid}/move?folder=+abc127&who=ann"));
    // The job is ann's: its status is read as ann.
    let mut v = Value::Null;
    for _ in 0..1000 {
        v = call(&store, "GET", &format!("transfers/{id}?who=ann")).1;
        if matches!(v["state"].as_str(), Some("done" | "failed" | "cancelled")) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(v["state"], "done", "{v}");
    let lines = crate::drive_activity::read(&store, "abc127");
    let got: Vec<(&str, &str, &str)> =
        lines.iter().map(|l| (l["kind"].as_str().unwrap_or(""), l["by"].as_str().unwrap_or(""), l["item"].as_str().unwrap_or(""))).collect();
    assert_eq!(got, vec![("moved_in", "ann", "clip.mp4")]);
    let _ = fs::remove_dir_all(&dir);
}

/// Kill between the renames: the job is stopped after the copy, the finishing steps run here one
/// by one, the "process" dies at a point, and a restart recovers.
fn killed_at(copy: bool, steps: usize, mid_step: bool) -> (PathBuf, Store, String, String) {
    let (dir, store) = fixture(20);
    let plan = id_of(&store, "A/Big/Plan.xlsx");
    set(&store, Knobs { hold: true, ..Default::default() });
    let (_, id) = begin(&store, &format!("folders/{}?path=A/Big&to=B", if copy { "copy" } else { "move" }));
    wait_gone(&id);
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for _ in 0..steps {
        assert!(matches!(store.transfer_step(&id), Ok(Step::More)));
    }
    if mid_step {
        CRASH_BEFORE_SAVE.with(|c| c.set(true));
        assert!(store.transfer_step(&id).is_err());
        CRASH_BEFORE_SAVE.with(|c| c.set(false));
    }
    store.recover_transfers();
    (dir, store, id, plan)
}

#[test]
fn t26_killed_in_every_finishing_state_leaves_one_copy() {
    // (steps done, killed inside the next one, ends up moved)
    for (steps, mid, moved) in [(0, false, false), (1, false, false), (1, true, true), (2, false, true), (2, true, true), (3, false, true)] {
        let (dir, store, id, plan) = killed_at(false, steps, mid);
        let at = format!("state {steps} {mid}");
        assert_eq!((dir.join("A/Big").exists(), dir.join("B/Big").exists()), (!moved, moved), "exactly one place: {at}");
        let path = store.load_index().get(&plan).cloned().unwrap();
        assert!(dir.join(&path).is_file(), "the id resolves: {at} {path}");
        assert_eq!(path, if moved { "B/Big/Plan.xlsx" } else { "A/Big/Plan.xlsx" }, "{at}");
        assert!(hidden_left(&dir.join("A")).is_empty() && hidden_left(&dir.join("B")).is_empty(), "{at}");
        assert_eq!(store.load_transfers()[&id]["state"], "closed", "{at}");
        let _ = fs::remove_dir_all(&dir);
    }
    for (steps, mid) in [(1, false), (1, true), (2, false)] {
        let (dir, store, _, plan) = killed_at(true, steps, mid);
        assert_eq!(count(&dir.join("A/Big/sub")), 20, "original untouched");
        assert_eq!(store.load_index()[&plan], "A/Big/Plan.xlsx");
        assert!(hidden_left(&dir.join("B")).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}

/// Card 275: killed at any point of a Move (folder or file), the restart keeps every Drive id (a
/// redo used to clear the target after the ids had already followed there).
#[test]
fn t26b_killed_at_every_point_keeps_the_ids() {
    for point in MOVE_KILL_POINTS {
        for folder in [true, false] {
            let (dir, store) = fixture(3);
            let plan = id_of(&store, "A/Big/Plan.xlsx");
            let f1 = id_of(&store, "A/Big/sub/f1.txt");
            let url = if folder { "folders/move?path=A/Big&to=B".to_string() } else { format!("files/{plan}/move?folder=B") };
            move_killed_at(&store, &url, point);
            let at = format!("{point:?} folder {folder}");
            let (from, to) = if folder { ("A/Big", "B/Big") } else { ("A/Big/Plan.xlsx", "B/Plan.xlsx") };
            assert_eq!((dir.join(from).exists(), dir.join(to).exists()), (!point.2, point.2), "exactly one place: {at}");
            let path = store.load_index().get(&plan).cloned();
            let want = if point.2 { if folder { "B/Big/Plan.xlsx" } else { "B/Plan.xlsx" } } else { "A/Big/Plan.xlsx" };
            assert_eq!(path.as_deref(), Some(want), "the id resolves: {at}");
            let sub = if folder && point.2 { "B/Big/sub/f1.txt" } else { "A/Big/sub/f1.txt" };
            assert_eq!(store.load_index().get(&f1).map(String::as_str), Some(sub), "{at}");
            assert!(hidden_left(&dir.join("A")).is_empty() && hidden_left(&dir.join("B")).is_empty(), "{at}");
            let _ = fs::remove_dir_all(&dir);
        }
    }
}

#[test]
fn t31_a_folder_that_keeps_changing_is_not_moved() {
    let (dir, store) = fixture(5);
    let f = dir.join("A/Big/sub/f1.txt");
    set(
        &store,
        Knobs {
            on_round: Some(Box::new(move |round| {
                fs::write(&f, vec![b'y'; 2000 + round as usize]).unwrap();
            })),
            ..Default::default()
        },
    );
    let (_, id) = begin(&store, "folders/move?path=A/Big&to=B");
    let v = wait(&store, &id);
    assert_eq!(v["state"], "failed");
    assert_eq!(v["message"], "\u{201c}Big\u{201d} keeps changing, so it wasn't moved. Nothing was changed. Try again when nothing is using it.");
    assert!(count(&dir.join("B")) == 0 && count(&dir.join("A/Big/sub")) == 5);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn t32_saves_to_the_old_path_are_refused_and_history_moves_along() {
    let (dir, store) = fixture(60);
    let plan = id_of(&store, "A/Big/Plan.xlsx");
    for body in [b"v1".as_slice(), b"v2"] {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let v = store.version_of(&dir.join("A/Big/Plan.xlsx")).unwrap();
        assert_eq!(call_if(&store, "PUT", &format!("files/{plan}"), body, Some(&v)).0, 200);
    }
    let versions = call(&store, "GET", &format!("files/{plan}/versions")).1.as_array().map_or(0, Vec::len);
    assert!(versions > 0);
    set(&store, paused());
    let (_, id) = begin(&store, "folders/move?path=A/Big&to=B");
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(call_body(&store, "PUT", &format!("files/{plan}"), b"late").0, 409, "an editor open at the start saves nothing");
    }
    resume(&id);
    assert_eq!(wait(&store, &id)["state"], "done");
    assert_eq!(fs::read(dir.join("B/Big/Plan.xlsx")).unwrap(), b"v2");
    assert_eq!(call(&store, "GET", &format!("files/{plan}/versions")).1.as_array().map_or(0, Vec::len), versions);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn t33_disk_full_mid_copy_cleans_up() {
    let (dir, store) = fixture(30);
    set(&store, Knobs { fail_after: Some(10_000), ..Default::default() });
    let (_, id) = begin(&store, "folders/move?path=A/Big&to=B");
    let v = wait(&store, &id);
    assert_eq!(v["state"], "failed");
    assert_eq!(v["message"], "Couldn't move \u{201c}Big\u{201d}: the disk is full. Nothing was changed.");
    assert!(count(&dir.join("B")) == 0 && count(&dir.join("A/Big/sub")) == 30);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn at_most_two_jobs_copy_at_once_and_jobs_are_private() {
    // Three jobs in one library (the places are per library: card 233).
    let (dir, s) = fixture(30);
    let s = &s;
    for n in 2..=3 {
        fs::create_dir_all(dir.join(format!("A/Big{n}/sub"))).unwrap();
        for i in 0..30 {
            fs::write(dir.join(format!("A/Big{n}/sub/f{i}.txt")), vec![b'x'; 1000]).unwrap();
        }
    }
    s.synced_index().unwrap();
    let ids: Vec<String> = ["Big", "Big2", "Big3"]
        .iter()
        .map(|from| {
            set(s, Knobs { slow_ms: 5, ..Default::default() });
            begin(s, &format!("folders/copy?path=A/{from}&to=B")).1
        })
        .collect();
    // Three GETs one after another can straddle a hand-over (verify run 2 "saw" three): the
    // proof is the server's own clock below, plus the check in Slot::take that fails the test
    // the moment a third job would start.
    for id in &ids {
        assert_eq!(wait(s, id)["state"].as_str(), Some("done"));
    }
    // Proof from the server's own clock, not polling: all three ran, never three at once.
    let spans: Vec<(u64, u64)> = ids
        .iter()
        .map(|id| {
            let v = status(s, id);
            (v["slot_from"].as_u64().unwrap_or(0), v["slot_to"].as_u64().unwrap_or(0))
        })
        .collect();
    assert!(spans.iter().all(|&(a, b)| a > 0 && b >= a), "{spans:?}");
    for &(t0, _) in &spans {
        let at_once = spans.iter().filter(|&&(a, b)| a <= t0 && t0 < b).count();
        assert!(at_once <= MAX_RUNNING, "{spans:?}");
    }
    // Someone else's job: not listed, not found, can't be cancelled.
    assert_eq!(call(s, "GET", "transfers?who=bob").1.as_array().map(Vec::len), Some(0));
    assert_eq!(call(s, "GET", &format!("transfers/{}?who=bob", ids[0])).0, 404);
    assert_eq!(call(s, "POST", &format!("transfers/{}/cancel?who=bob", ids[0])).0, 404);
    assert_eq!(call(s, "GET", "transfers").1.as_array().map(Vec::len), Some(3));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_big_file_is_written_to_disk_as_it_goes() {
    // Unwritten copy data can't be freed: a 100 MB file waits for the disk every 32 MB.
    let dir = std::env::temp_dir().join(format!("c177-flush-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("big.bin");
    let data: Vec<u8> = (0..100u32 << 20).map(|i| (i % 251) as u8).collect();
    fs::write(&src, &data).unwrap();
    let run = Run::default();
    copy_file(&src, &dir.join("copy.bin"), &run).unwrap();
    assert_eq!(run.flushes.load(Relaxed), 3, "100 MB = 3 waits for the disk mid-file");
    assert!(fs::read(dir.join("copy.bin")).unwrap() == data, "copy is identical");
    assert_eq!(run.done.load(Relaxed), 100 << 20);
    let _ = fs::remove_dir_all(&dir);
}

/// Every job in this process and what it is doing, for a hang's failure message (card 233).
pub(crate) fn jobs_report() -> String {
    let runs = lock(&RUNS);
    let mut out: Vec<String> =
        runs.iter().map(|(id, r)| format!("{id}: {} files {} paused {}", r.phase(), r.files_done.load(Relaxed), lock(&r.knobs).paused)).collect();
    out.sort();
    format!("{} jobs [{}]", out.len(), out.join("; "))
}

/// Card 275 (Photos tests): the next transfer on `store` waits after its first file until
/// [`resume_job`]; [`wait_job_copying`] / [`wait_job`] as the tests here use them.
pub(crate) fn pause_next(store: &Store) {
    set(store, paused());
}
/// The next job on `store` behaves as `k` says (card 586).
pub(crate) fn next_job(store: &Store, k: Knobs) {
    set(store, k);
}
pub(crate) fn resume_job(id: &str) {
    // A job without a thread yet would miss it and stay paused for ever.
    assert!(progress(id).is_some(), "job {id} can't be let go: it hasn't begun, or is over. {}", jobs_report());
    resume(id);
}
pub(crate) fn wait_job_copying(store: &Store, id: &str) {
    wait_copying(store, id);
}
pub(crate) fn wait_job(store: &Store, id: &str) -> Value {
    wait(store, id)
}

/// Card 275 (Photos tests): a Move as a transfer job (as across disks); the job id.
pub(crate) fn move_as_job(store: &Store, url: &str) -> String {
    begin(store, url).1
}

/// Every point a Move job can be killed at once its copy is done (card 275), as (finishing steps
/// done, killed inside the next one at): `None` = between steps, `Some(0)` = after the step's
/// file change before its state is saved, `Some(n)` = inside "swapped" at [`crash_at`] n. With
/// whether the Move ends up done.
pub(crate) const MOVE_KILL_POINTS: [(usize, Option<u8>, bool); 10] = [
    (0, None, false),   // copying (the copy done, nothing renamed): rolled back
    (1, None, false),   // finishing recorded, before the rename: rolled back
    (1, Some(0), true), // renamed into place, "swapped" not saved yet
    (2, None, true),    // swapped recorded, nothing followed yet
    (2, Some(1), true), // the target's stray ids cleared
    (2, Some(2), true), // ids saved at the new place, Photos rows and folder ids not yet
    (2, Some(3), true), // ids, Photos rows and folder ids followed
    (2, Some(4), true), // a file's Photos row followed too, source not aside yet
    (2, Some(0), true), // source aside, "aside" not saved
    (3, None, true),    // aside recorded, not closed
];

/// Card 275 (Photos tests): a Move as a transfer job killed at `point` (one of
/// [`MOVE_KILL_POINTS`]), then a restart finishes or rolls it back.
pub(crate) fn move_killed_at(store: &Store, url: &str, (steps, mid, _): (usize, Option<u8>, bool)) {
    set(store, Knobs { hold: true, ..Default::default() });
    let (_, id) = begin(store, url);
    wait_gone(&id);
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // What the job does between its copy and the first step (card 691).
    let rec = store.load_transfers()[&id].clone();
    let (src, stage) = (s(&rec, "src"), store.full(s(&rec, "stage")));
    let job = Transfer {
        id: id.clone(),
        copy: s(&rec, "kind") == "copy",
        name: base_of(src),
        src: store.full(src),
        dest_dir: store.full(&parent_of(s(&rec, "target"))),
        locks: None,
        sizes: (0, 0),
        texts: crate::text_region::texts_in(&stage, &base_of(src)).unwrap(),
        stage,
    };
    job.keep_dates(store).unwrap();
    for _ in 0..steps {
        assert!(matches!(store.transfer_step(&id), Ok(Step::More)), "{}", store.load_transfers()[&id]);
    }
    match mid {
        Some(0) => CRASH_BEFORE_SAVE.with(|c| c.set(true)),
        Some(n) => CRASH_AT.with(|c| c.set(n)),
        None => {}
    }
    let killed = mid.is_some().then(|| store.transfer_step(&id));
    CRASH_BEFORE_SAVE.with(|c| c.set(false));
    CRASH_AT.with(|c| c.set(0));
    assert!(killed.is_none_or(|r| r.is_err()), "killed at {steps} {mid:?}");
    store.recover_transfers();
    assert_eq!(store.load_transfers()[&id]["state"], "closed");
}

/// Big2 and Big3 next to the fixture's A/Big, 30 small files each.
fn three_big(dir: &Path, s: &Store) {
    for n in 2..=4 {
        fs::create_dir_all(dir.join(format!("A/Big{n}/sub"))).unwrap();
        for i in 0..30 {
            fs::write(dir.join(format!("A/Big{n}/sub/f{i}.txt")), vec![b'x'; 1000]).unwrap();
        }
    }
    s.synced_index().unwrap();
}

/// Card 177 B3: the limit is for the whole server, not per person. Two people's moves hold the
/// two places, so a third person's move waits ("waiting", and its job list says so) and starts
/// by itself when one ends, before a fourth that came later.
#[test]
fn b3_a_third_move_waits_for_anyone_and_starts_by_itself_in_turn() {
    let (dir, s) = fixture(30);
    let s = &s;
    three_big(&dir, s);
    // The test's own calls are the default person; bob is someone else.
    let go = |from: &str, who: &str| {
        set(s, paused());
        begin(s, &format!("folders/move?path=A/{from}&to=B&who={who}")).1
    };
    let bobs = |id: &str| call(s, "GET", &format!("transfers/{id}?who=bob")).1["state"].as_str().unwrap_or("").to_string();
    let until = |id: &str, want: &str| {
        let t = Instant::now();
        while bobs(id) != want {
            assert!(t.elapsed() < Duration::from_secs(60), "bob's move never got to {want}: {}", bobs(id));
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let (a, b) = (go("Big", ""), go("Big2", "bob"));
    wait_copying(s, &a);
    until(&b, "copying");
    let c = go("Big3", "");
    std::thread::sleep(Duration::from_millis(300));
    let d = go("Big4", "");
    std::thread::sleep(Duration::from_millis(300));
    let mine = call(s, "GET", "transfers").1;
    let state = |id: &str| mine.as_array().unwrap().iter().find(|v| v["job"] == id).map(|v| v["state"].clone());
    assert_eq!((state(&c), state(&d)), (Some(json!("waiting")), Some(json!("waiting"))), "mine wait while bob's runs: {mine}");
    resume(&a);
    assert_eq!(wait(s, &a)["state"], "done");
    wait_copying(s, &c);
    assert_eq!(status(s, &d)["state"], "waiting", "the earlier waiting move goes first");
    for id in [&b, &c] {
        resume(id);
    }
    wait_copying(s, &d);
    resume(&d);
    until(&b, "done");
    for id in [&c, &d] {
        assert_eq!(wait(s, id)["state"], "done");
    }
    assert!(dir.join("B/Big4/sub/f29.txt").exists() && !dir.join("A/Big4").exists());
    let _ = fs::remove_dir_all(&dir);
}

/// Card 177 B3: a move still waiting for its turn when the server stops is started again at the
/// restart (nothing of it had been copied), instead of failing with "The server restarted".
#[test]
fn b3_a_waiting_move_starts_again_after_a_restart() {
    let (dir, s) = fixture(30);
    let s = &s;
    three_big(&dir, s);
    let go = |from: &str| {
        set(s, paused());
        begin(s, &format!("folders/move?path=A/{from}&to=B")).1
    };
    let (a, b) = (go("Big"), go("Big2"));
    wait_copying(s, &a);
    wait_copying(s, &b);
    let c = go("Big3");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(status(s, &c)["state"], "waiting");
    // The process "dies" while c waits: its thread just stops, its record stays as it was.
    {
        let runs = lock(&RUNS);
        let run = runs.get(&c).unwrap();
        lock(&run.knobs).killed = true;
        run.cancel.store(true, Relaxed);
    }
    wait_gone(&c);
    for id in [&a, &b] {
        resume(id);
        assert_eq!(wait(s, id)["state"], "done");
    }
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        s.recover_transfers();
    }
    let v = wait(s, &c);
    assert_eq!(v["state"], "done", "started again after the restart: {v}");
    assert!(dir.join("B/Big3/sub/f29.txt").exists() && !dir.join("A/Big3").exists());
    assert!(hidden_left(&dir.join("B")).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

/// Card 177 B3: a move that had started copying when the server stopped is still rolled back
/// (only a move that never started is started again).
#[test]
fn b3_a_move_cut_off_mid_copy_is_not_started_again() {
    let (dir, store) = fixture(40);
    set(&store, Knobs { kill_at_file: Some(10), ..Default::default() });
    let (_, id) = begin(&store, "folders/move?path=A/Big&to=B");
    wait_gone(&id);
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store.recover_transfers();
    }
    let v = status(&store, &id);
    assert_eq!(v["state"], "failed", "{v}");
    assert!(dir.join("A/Big/sub/f39.txt").exists() && !dir.join("B/Big").exists());
    let _ = fs::remove_dir_all(&dir);
}

/// Card 535: a Copy as a job, when the folder that was at its place is there again just before the last
/// step: it keeps its ids, and the copy is refused.
#[test]
fn a_folder_that_is_back_before_the_last_step_keeps_its_ids() {
    let (dir, store) = fixture(20);
    fs::create_dir_all(dir.join("B/Big")).unwrap();
    fs::write(dir.join("B/Big/x.csv"), b"x").unwrap();
    let (file, folder) = (id_of(&store, "B/Big/x.csv"), folder_id(&store, "B/Big"));
    assert!(!file.is_empty() && !folder.is_empty(), "control");
    let (away, there) = (dir.with_extension("big"), dir.join("B/Big"));
    fs::rename(&there, &away).unwrap();
    set(&store, Knobs { hold: true, ..Default::default() });
    let (_, id) = begin(&store, "folders/copy?path=A/Big&to=B");
    wait_gone(&id);
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    assert!(matches!(store.transfer_step(&id), Ok(Step::More)));
    assert_eq!(store.load_transfers()[&id]["target"], "B/Big", "control: to that place");
    super::super::tests::next_meanwhile(move || fs::rename(&away, &there).unwrap());
    assert!(store.transfer_step(&id).is_err(), "refused");
    assert!(dir.join("B/Big/x.csv").exists() && !dir.join("B/Big/Plan.xlsx").exists(), "control: the first folder, whole");
    assert_eq!(store.load_index().get(&file).map(String::as_str), Some("B/Big/x.csv"));
    assert_eq!(store.load_folders().get(&folder).map(String::as_str), Some("B/Big"));
    let _ = fs::remove_dir_all(&dir);
}

/// Card 535: a file copied or moved as a job to the place of a file removed outside Starbase: the earlier
/// one's id is given up. Also when the reserved name was taken meanwhile and the next one is used.
#[test]
fn a_file_job_takes_no_id_of_an_earlier_file() {
    for (how, renamed) in [("copy", false), ("move", false), ("copy", true)] {
        let (dir, store) = fixture(1);
        let name = if renamed { "Plan (2).xlsx" } else { "Plan.xlsx" };
        let place = format!("B/{name}");
        fs::write(dir.join(&place), b"earlier").unwrap();
        let earlier = id_of(&store, &place);
        let own = id_of(&store, "A/Big/Plan.xlsx");
        fs::remove_file(dir.join(&place)).unwrap();
        set(&store, Knobs { hold: true, ..Default::default() });
        let (_, id) = begin(&store, &format!("files/{own}/{how}?folder=B"));
        wait_gone(&id);
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if renamed {
            fs::write(dir.join("B/Plan.xlsx"), b"saved meanwhile").unwrap();
        }
        while !matches!(store.transfer_step(&id).unwrap(), Step::Done(_)) {}
        assert_eq!(fs::read(dir.join(&place)).unwrap(), b"plan", "control: {how} {renamed}");
        let ids: Vec<String> = store.load_index().into_iter().filter(|(_, p)| *p == place).map(|(i, _)| i).collect();
        assert!(ids.len() == 1 && ids[0] != earlier, "{how} {renamed}: {ids:?}, the earlier one was {earlier}");
        assert_eq!(ids[0] == own, how == "move", "{how} {renamed}");
        let _ = fs::remove_dir_all(&dir);
    }
}

#[path = "copy_locks_tests.rs"]
mod copy_locks_tests;
