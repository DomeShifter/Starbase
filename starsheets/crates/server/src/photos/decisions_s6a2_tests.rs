//! Card 332 slice S6a-2: the sync thread's round. The move only with no file or a file the index
//! holds all of (else Photos stays on the index, the file untouched); T13 a crash at each step
//! leaves every line in the file once; T18 three writers and three sync threads put every line
//! in once; T30 a file replaced under a running server gets the index's lines again and keeps its
//! own; T29 a hung NAS write never holds up a People request; a missing file is made again by the
//! gated move; a line the index appends after the file's newer one never becomes the newest.
use super::decisions_move_tests::{Ph, library};
use super::people_merge_tests::{name, setup};
use super::*;
use crate::photos::decisions::{Line, Read, heads, new_id, parse};
use crate::photos::decisions_ix;
use crate::photos::decisions_move::{FILE, Moved};
use crate::photos::decisions_sync::{CRASH, NAS_BLOCK, Step, SyncState, Synced};
use std::collections::{BTreeSet, HashMap};

fn setting(ph: &Ph, k: &str) -> Option<String> {
    ph.with_db(|ix| ix.conn().query_row("SELECT v FROM settings WHERE k = ?1", [k], |r| r.get(0)).ok())
}

fn ix_ids(ph: &Ph) -> BTreeSet<String> {
    ph.with_db(|ix| {
        let mut st = ix.conn().prepare("SELECT id FROM decision_line").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    })
}

fn unsent(ph: &Ph) -> i64 {
    ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM decision_line WHERE in_file = 0", [], |r| r.get(0))).unwrap()
}

/// The file's lines in file order, and how many rows were skipped.
fn file_lines(ph: &Ph) -> (Vec<Line>, usize) {
    match parse(&std::fs::read(ph.meta.join(FILE)).unwrap()).unwrap() {
        Read::Lines { lines, skipped } => (lines, skipped),
        other => panic!("{other:?}"),
    }
}

/// Every index line is in the file exactly once, and noted as sent.
fn all_once(ph: &Ph, what: &str) {
    let (lines, _) = file_lines(ph);
    let mut n: HashMap<String, usize> = HashMap::new();
    for l in &lines {
        *n.entry(l.id.clone()).or_default() += 1;
    }
    assert!(n.values().all(|c| *c == 1), "{what}: a line twice in the file");
    let ids = ix_ids(ph);
    assert!(!ids.is_empty());
    assert!(ids.iter().all(|i| n.contains_key(i)), "{what}: an index line missing from the file");
    assert_eq!(unsent(ph), 0, "{what}: every line noted as sent");
}

fn line(k: &str, at: u64, v: Value) -> Line {
    Line { id: new_id(), k: k.into(), prev: Vec::new(), at, by: String::new(), v }
}

/// A new decision line in the index only (as a People write leaves it).
fn new_in_index(ph: &Ph, l: &Line) {
    ph.with_db(|ix| assert!(decisions_ix::insert(ix.conn(), l, false).unwrap()));
}

fn sent(r: Synced) -> (usize, usize) {
    match r {
        Synced::Sent { sent, foreign, .. } => (sent, foreign),
        other => panic!("expected lines sent: {other:?}"),
    }
}

async fn moved(what: &str) -> Ph {
    let l = library(what, true).await;
    assert!(matches!(l.ph.decisions_sync(&mut SyncState::default()), Synced::Moved(Moved::Done(_))));
    assert_eq!(sent(l.ph.decisions_sync(&mut SyncState::default())), (0, 0), "the move's file holds every line");
    assert_eq!(unsent(&l.ph), 0);
    l.ph
}

/// The refusal: a decisions file holding a line the index lacks (setting unset, e.g. an index
/// put back from a copy older than the move): Photos stays on the index, the file is untouched,
/// no move is tried (no backup, no check-failed text). Control: a file holding only the index's
/// own lines (a crash after the move's rename) lets the move finish.
#[tokio::test]
async fn decisions_s6a2_file_with_lines_the_index_lacks_is_not_moved() {
    let l = library("s6a2-refuse", true).await;
    let dir = l.ph.meta.clone();
    let own: String = l.ph.with_db(|ix| ix.conn().query_row("SELECT line FROM decision_line LIMIT 1", [], |r| r.get(0))).unwrap();
    let mut v: Value = serde_json::from_str(&own).unwrap();
    v["id"] = Value::from("f".repeat(32));
    let theirs = format!("{{\"format\":1}}\n{v}");
    std::fs::write(dir.join(FILE), &theirs).unwrap();
    // S6b-2: an unreadable line still keeps the file as it is and the move untried.
    let torn = format!("{theirs}\n{{\"id\":\"torn");
    std::fs::write(dir.join(FILE), &torn).unwrap();
    let before: BTreeSet<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    for _ in 0..2 {
        let r = l.ph.decisions_sync(&mut SyncState::default());
        assert!(matches!(&r, Synced::Waits(w) if w.contains("can't be read")), "{r:?}");
    }
    assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), torn, "the file is untouched");
    let after: BTreeSet<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(after, before, "no backup copy, no check-failed text: the move was not tried");
    assert_eq!(setting(&l.ph, "decisions_moved"), None);
    assert!(!ix_ids(&l.ph).contains(&"f".repeat(32)));
    // S6b-2: a readable file's lines the index lacks are taken in and applied, then the move.
    std::fs::write(dir.join(FILE), &theirs).unwrap();
    let r = l.ph.decisions_sync(&mut SyncState::default());
    assert!(matches!(&r, Synced::Moved(Moved::Done(_))), "{r:?}");
    assert!(ix_ids(&l.ph).contains(&"f".repeat(32)), "the file's line is taken into the index");
    assert!(setting(&l.ph, "decisions_moved").is_some());
    assert!(matches!(l.ph.decisions_sync(&mut SyncState::default()), Synced::Sent { sent: 0, .. }), "the move's file holds every line");
    all_once(&l.ph, "after taking in and moving");
    let _ = own;
}

/// After a restore the index appends a line OLDER than the file's own newer line of the same key,
/// so it lands later in the file: the newest for that key is still the file's line (by `at`, never
/// by place). The file's line is not taken into the index (S6b).
#[tokio::test]
async fn decisions_s6a2_an_older_line_appended_later_never_wins() {
    let ph = moved("s6a2-order").await;
    let mut st = SyncState::default();
    sent(ph.decisions_sync(&mut st));
    let k = "name:ada:0123456789abcdef";
    let newer = line(k, 2_000_000_000, json!("New"));
    let path = ph.meta.join(FILE);
    let mut text = std::fs::read(&path).unwrap();
    text.extend_from_slice(format!("\n{}", serde_json::to_string(&newer).unwrap()).as_bytes());
    std::fs::write(&path, text).unwrap();
    let older = line(k, 1_000_000_000, json!("Old"));
    new_in_index(&ph, &older);
    assert_eq!(sent(ph.decisions_sync(&mut st)), (1, 1), "the older line sent; the file's own line counted, not taken");
    let (lines, _) = file_lines(&ph);
    let pos = |id: &str| lines.iter().position(|l| l.id == id).unwrap();
    assert!(pos(&older.id) > pos(&newer.id), "control: the older line is later in the file");
    assert_eq!(heads(&lines)[k].id, newer.id, "the newest by time wins, not the last in the file");
    assert!(ix_ids(&ph).contains(&newer.id), "S6b-2: the file's newer line is taken in");
}

/// T13: a crash after reading the unsent lines and a crash after appending (before noting them
/// sent), each followed by a restart; and a torn last line in the file: every line ends up in the
/// file exactly once.
#[tokio::test]
async fn decisions_s6a2_t13_crash_points() {
    let ph = moved("s6a2-t13").await;
    for (i, step) in [Step::Read, Step::Appended].into_iter().enumerate() {
        new_in_index(&ph, &line(&format!("name:ada:00000000000000a{i}"), 1, json!("N")));
        CRASH.with(|c| c.set(Some(step)));
        let r = ph.decisions_sync(&mut SyncState::default());
        CRASH.with(|c| c.set(None));
        assert!(matches!(&r, Synced::Outage(e) if e.contains("crash")), "{step:?}: {r:?}");
        assert_eq!(unsent(&ph), 1, "{step:?}: not noted as sent");
        let (n, _) = sent(ph.decisions_sync(&mut SyncState::default()));
        assert_eq!(n, usize::from(step == Step::Read), "{step:?}: appended again only if it never got there");
        all_once(&ph, &format!("{step:?}"));
    }
    let path = ph.meta.join(FILE);
    let mut text = std::fs::read(&path).unwrap();
    text.extend_from_slice(b"\n{\"id\":\"torn");
    std::fs::write(&path, text).unwrap();
    new_in_index(&ph, &line("name:ada:00000000000000b0", 1, json!("N")));
    assert_eq!(sent(ph.decisions_sync(&mut SyncState::default())).0, 1);
    all_once(&ph, "after a torn line");
    assert_eq!(file_lines(&ph).1, 1, "the torn line is skipped, not mended");
}

/// T18: three writers and three sync threads at once; then one more round: every line in the file
/// exactly once.
#[tokio::test]
async fn decisions_s6a2_t18_three_by_three_threads() {
    let ph = moved("s6a2-t18").await;
    let mut hs = Vec::new();
    for t in 0..3 {
        let w = ph.clone();
        hs.push(std::thread::spawn(move || {
            for i in 0..30 {
                let l = line(&format!("name:ada:{t:08x}{i:08x}"), 1, json!(format!("n{i}")));
                w.with_db(|ix| decisions_ix::insert(ix.conn(), &l, false).unwrap());
            }
        }));
        let s = ph.clone();
        hs.push(std::thread::spawn(move || {
            let mut st = SyncState::default();
            for _ in 0..20 {
                let r = s.decisions_sync(&mut st);
                assert!(matches!(r, Synced::Sent { .. }), "{r:?}");
            }
        }));
    }
    for h in hs {
        h.join().unwrap();
    }
    sent(ph.decisions_sync(&mut SyncState::default()));
    all_once(&ph, "3x3");
    assert!(ix_ids(&ph).len() >= 90);
}

/// T30: the file replaced under a running server by an older copy that also holds a line of its
/// own: the next round sends the index's lines the copy lacks (although noted as sent before) and
/// leaves the copy's own line in place; nothing is taken into the index.
#[tokio::test]
async fn decisions_s6a2_t30_file_replaced_under_a_running_server() {
    let ph = moved("s6a2-t30").await;
    let mut st = SyncState::default();
    sent(ph.decisions_sync(&mut st));
    let path = ph.meta.join(FILE);
    let old = std::fs::read(&path).unwrap();
    let late = line("name:ada:00000000000000c0", 1, json!("Late"));
    new_in_index(&ph, &late);
    assert_eq!(sent(ph.decisions_sync(&mut st)).0, 1);
    let theirs = line("name:ada:00000000000000c1", 1, json!("Theirs"));
    let mut copy = old;
    copy.extend_from_slice(format!("\n{}", serde_json::to_string(&theirs).unwrap()).as_bytes());
    let tmp = ph.meta.join("restored.tmp");
    std::fs::write(&tmp, &copy).unwrap();
    std::fs::rename(&tmp, &path).unwrap();
    assert_eq!(sent(ph.decisions_sync(&mut st)), (1, 1), "the late line sent again; the copy's own line counted");
    all_once(&ph, "after the replace");
    let (lines, _) = file_lines(&ph);
    assert!(lines.iter().any(|l| l.id == theirs.id), "the copy's own line stays");
    assert!(ix_ids(&ph).contains(&theirs.id), "S6b-2: the copy's own line is taken in");
}

/// T29: a NAS write that hangs holds only the file lock: a People request finishes meanwhile.
/// After the NAS is back the round finishes and the request's lines reach the file next round.
#[tokio::test]
async fn decisions_s6a2_t29_hung_nas_never_holds_up_requests() {
    let (app, ph, ids) = setup("s6a2-t29").await;
    name(&app, "ada", &format!("g{}", ids.y1), "Sam").await;
    assert!(matches!(ph.move_decisions(), Moved::Done(_)));
    new_in_index(&ph, &line("name:ada:00000000000000d0", 1, json!("N")));
    *NAS_BLOCK.lock().unwrap() = Some(ph.meta.clone());
    let s = ph.clone();
    let round = std::thread::spawn(move || s.decisions_sync(&mut SyncState::default()));
    std::thread::sleep(std::time::Duration::from_millis(100));
    let named = tokio::time::timeout(std::time::Duration::from_secs(5), name(&app, "ada", &format!("g{}", ids.x1), "Xan")).await;
    let hung = !round.is_finished();
    *NAS_BLOCK.lock().unwrap() = None;
    assert!(hung, "control: the round was still waiting on the NAS");
    assert!(named.is_ok(), "the People request finished while the NAS hung");
    sent(round.join().unwrap());
    sent(ph.decisions_sync(&mut SyncState::default()));
    all_once(&ph, "after the NAS came back");
}

/// The file gone after the move while the settings folder is there: the gated move runs again
/// (header, every line, a new file id in the setting), never a bare create; once per start.
#[tokio::test]
async fn decisions_s6a2_missing_file_runs_the_gated_move_again() {
    let ph = moved("s6a2-gone").await;
    let first = setting(&ph, "decisions_moved").unwrap();
    std::fs::remove_file(ph.meta.join(FILE)).unwrap();
    let mut st = SyncState::default();
    let r = ph.decisions_sync(&mut st);
    assert!(matches!(&r, Synced::Moved(Moved::Done(_))), "{r:?}");
    let head: Value = serde_json::from_slice(std::fs::read(ph.meta.join(FILE)).unwrap().split(|b| *b == b'\n').next().unwrap()).unwrap();
    let again = setting(&ph, "decisions_moved").unwrap();
    assert_ne!(again, first);
    assert_eq!(head["file"].as_str(), Some(again.as_str()), "a full file from the move, with its header");
    sent(ph.decisions_sync(&mut st));
    all_once(&ph, "after the move again");
}
