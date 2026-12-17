//! Card 332 slice S6b-1: the leftover settle and rollback adoption. T32: changes an older build
//! made in the tables (no lines) get their lines at the next start, an un-name included, and stay;
//! an index put back from an older copy gets the file's newer choices back and the settle writes
//! nothing over them; a change made after the rollback beats the file; a rename after the rollback
//! holds; a new line's time is never behind the newest line of its key; a choice left without a
//! line (its face away) gets it at a later start; nothing at all happens when the file and the
//! index agree.
use super::decisions_move_tests::{Lib, library};
use super::people_merge_tests::name;
use super::*;
use crate::photos::decisions::{Line, Read, heads, new_id, parse};
use crate::photos::decisions_ix;
use crate::photos::decisions_move::{FILE, Moved};
use crate::photos::decisions_sync::{SyncState, Synced, settle_left};

type Ph = std::sync::Arc<super::Photos>;

pub(super) fn now_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

pub(super) fn sql(ph: &Ph, s: &str) {
    ph.with_db(|ix| ix.conn().execute_batch(s)).unwrap();
}

/// One round of `st`: (lines sent, lines taken in, leftover lines settled).
pub(super) fn round_of(ph: &Ph, st: &mut SyncState) -> (usize, usize, usize) {
    match ph.decisions_sync(st) {
        Synced::Sent { sent, foreign, settled } => (sent, foreign, settled),
        other => panic!("expected lines sent: {other:?}"),
    }
}

/// The first round after a start.
pub(super) fn start(ph: &Ph) -> (usize, usize, usize) {
    round_of(ph, &mut SyncState::default())
}

pub(super) fn file_lines(ph: &Ph) -> Vec<Line> {
    match parse(&std::fs::read(ph.meta.join(FILE)).unwrap()).unwrap() {
        Read::Lines { lines, .. } => lines,
        other => panic!("{other:?}"),
    }
}

pub(super) fn file_head(ph: &Ph, k: &str) -> Option<Line> {
    heads(&file_lines(ph)).remove(k)
}

pub(super) fn append_to_file(ph: &Ph, l: &Line) {
    let path = ph.meta.join(FILE);
    let mut text = std::fs::read(&path).unwrap();
    text.extend_from_slice(format!("\n{}", serde_json::to_string(l).unwrap()).as_bytes());
    std::fs::write(&path, text).unwrap();
}

pub(super) fn ada_name(ph: &Ph, person: i64) -> Option<String> {
    ph.with_db(|ix| ix.conn().query_row("SELECT name FROM person_names WHERE person = ?1 AND user = 'ada'", [person], |r| r.get(0)).ok())
}

pub(super) fn sid_of(ph: &Ph, person: i64) -> String {
    ph.with_db(|ix| decisions_ix::sid(ix.conn(), person)).unwrap()
}

pub(super) fn hidden(ph: &Ph, f: i64) -> i64 {
    ph.with_db(|ix| ix.conn().query_row("SELECT hidden FROM faces WHERE id = ?1", [f], |r| r.get(0))).unwrap()
}

pub(super) fn index_lines(ph: &Ph) -> i64 {
    ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM decision_line", [], |r| r.get(0))).unwrap()
}

/// The index's head of `k`.
pub(super) fn ix_head(ph: &Ph, k: &str) -> Line {
    let mut all = ph.with_db(|ix| decisions_ix::lines(ix.conn(), k)).unwrap();
    all.extend(ph.with_db(|ix| decisions_ix::lines(ix.conn(), "reset:faces")).unwrap());
    heads(&all).remove(k).unwrap()
}

/// The library moved to its file, every index line sent.
pub(super) async fn moved(what: &str) -> Lib {
    let l = library(what, true).await;
    assert!(matches!(l.ph.decisions_sync(&mut SyncState::default()), Synced::Moved(Moved::Done(_))));
    assert_eq!(start(&l.ph), (0, 0, 0));
    l
}

const TABLES: [&str; 6] = ["decision_line", "person_names", "person_sid", "face_not", "people", "faces"];

pub(super) fn snapshot(ph: &Ph) {
    for t in TABLES {
        sql(ph, &format!("CREATE TABLE snap_{t} AS SELECT * FROM {t};"));
    }
}

/// The index put back from the snapshot (an older copy restored at start).
pub(super) fn put_back(ph: &Ph) {
    for t in TABLES {
        sql(ph, &format!("DELETE FROM {t}; INSERT INTO {t} SELECT * FROM snap_{t}; DROP TABLE snap_{t};"));
    }
}

/// Ada renames Xan "Xavier" after the index copy was made; the index is then put back from that
/// copy (still "Xan"), the file keeps "Xavier". The name key.
async fn rolled_back(l: &Lib) -> String {
    let ph = &l.ph;
    let k = format!("name:ada:{}", sid_of(ph, l.xan));
    snapshot(ph);
    name(&l.app, "ada", &format!("p{}", l.xan), "Xavier").await;
    assert_eq!(start(ph).0, 1, "control: the rename reached the file");
    put_back(ph);
    assert_eq!(ada_name(ph, l.xan).as_deref(), Some("Xan"), "control: the older index says Xan");
    k
}

/// T32: an older build (it writes no lines) un-names Xan for Ada and marks her face "not a face".
/// At the next start both get their lines, the un-name as a removal, and both reach the file; a
/// later start keeps them (the file's older "Xan" never comes back).
#[tokio::test]
async fn decisions_s6b1_t32_older_build_writes_adopted_unname_stays() {
    let l = moved("s6b1-t32").await;
    let ph = l.ph.clone();
    let k = format!("name:ada:{}", sid_of(&ph, l.xan));
    let fk = ph.with_db(|ix| decisions_ix::face_fk(ix.conn(), l.face)).unwrap();
    assert_eq!(file_head(&ph, &k).map(|h| h.v), Some(json!("Xan")), "control: Xan's name in the file");
    sql(&ph, &format!("DELETE FROM person_names WHERE person = {} AND user = 'ada'; UPDATE faces SET hidden = 3 WHERE id = {};", l.xan, l.face));
    let (sent, taken, settled) = start(&ph);
    assert_eq!((taken, settled), (0, 2), "the un-name and the mark settled");
    assert_eq!(sent, 2, "both lines sent");
    assert_eq!(file_head(&ph, &k).unwrap().v, Value::Null, "the un-name is in the file");
    assert_eq!(file_head(&ph, &format!("face:{fk}")).unwrap().v["mark"], json!(3), "the mark is in the file");
    assert_eq!(start(&ph), (0, 0, 0), "another start: nothing more");
    assert_eq!(ada_name(&ph, l.xan), None, "the un-name stays");
    assert_eq!(hidden(&ph, l.face), 3, "the mark stays");
}

/// T32 rollback adoption: the index is put back from an older copy; the file's newer "Xavier"
/// comes back at the next start, and the leftover settle writes nothing over it.
#[tokio::test]
async fn decisions_s6b1_t32_rolled_back_index_gets_the_newer_choice_back() {
    let l = moved("s6b1-back").await;
    let ph = l.ph.clone();
    let k = rolled_back(&l).await;
    let before = file_head(&ph, &k).unwrap();
    let (sent, taken, settled) = start(&ph);
    assert_eq!((sent, taken, settled), (0, 1, 0), "the newer line taken in; nothing settled over it");
    assert_eq!(ada_name(&ph, l.xan).as_deref(), Some("Xavier"), "the newer choice is back");
    assert_eq!(file_head(&ph, &k).unwrap().id, before.id, "the file's head is unchanged");
}

/// The file's choice is applied before the tables are read: an index put back from an older copy
/// whose tables an older build also changed (Xan un-named, no line) takes the file's newer
/// "Xavier" in first; the settle then finds the tables agree and writes no removal over it.
#[tokio::test]
async fn decisions_s6b1_settle_runs_after_the_file_choices_are_in() {
    let l = moved("s6b1-order").await;
    let ph = l.ph.clone();
    let k = format!("name:ada:{}", sid_of(&ph, l.xan));
    // "Xavier" chosen a minute before the older index copy was put back (the file has it only).
    let xavier = Line { id: new_id(), k: k.clone(), prev: vec![ix_head(&ph, &k).id], at: now_s() - 60, by: "ada".into(), v: json!("Xavier") };
    append_to_file(&ph, &xavier);
    sql(&ph, &format!("DELETE FROM person_names WHERE person = {} AND user = 'ada';", l.xan));
    let (_, taken, settled) = start(&ph);
    assert_eq!((taken, settled), (1, 0));
    assert_eq!(ada_name(&ph, l.xan).as_deref(), Some("Xavier"), "the file's choice, not a settled removal");
    assert_eq!(file_head(&ph, &k).unwrap().v, json!("Xavier"));
}

/// A change Ada makes after the rollback, before the first round takes the file in: hers is the
/// newest choice and holds (index and file); the file's older "Xavier" doesn't come back.
#[tokio::test]
async fn decisions_s6b1_a_change_after_the_rollback_beats_the_file() {
    let l = moved("s6b1-user").await;
    let ph = l.ph.clone();
    let k = format!("name:ada:{}", sid_of(&ph, l.xan));
    // "Xavier" was chosen a minute before the index copy was put back (the file has it only).
    let xan = ix_head(&ph, &k);
    let xavier = Line { id: new_id(), k: k.clone(), prev: vec![xan.id], at: now_s() - 60, by: "ada".into(), v: json!("Xavier") };
    append_to_file(&ph, &xavier);
    name(&l.app, "ada", &format!("p{}", l.xan), "Yann").await;
    let (_, taken, settled) = start(&ph);
    assert_eq!((taken, settled), (1, 0), "control: Xavier taken in");
    assert_eq!(ada_name(&ph, l.xan).as_deref(), Some("Yann"), "Ada's change holds");
    assert_eq!(file_head(&ph, &k).unwrap().v, json!("Yann"), "and is the file's newest");
    assert_eq!(start(&ph), (0, 0, 0), "another start: Yann still, nothing more");
    assert_eq!(ada_name(&ph, l.xan).as_deref(), Some("Yann"));
}

/// Rollback, then a rename: the file's "Xavier" is back, Ada renames to "Zed"; Zed holds and is
/// newer than Xavier in the file.
#[tokio::test]
async fn decisions_s6b1_rollback_then_rename() {
    let l = moved("s6b1-rename").await;
    let ph = l.ph.clone();
    let k = rolled_back(&l).await;
    start(&ph);
    let xavier = file_head(&ph, &k).unwrap();
    assert_eq!(xavier.v, json!("Xavier"), "control");
    name(&l.app, "ada", &format!("p{}", l.xan), "Zed").await;
    assert_eq!(start(&ph).0, 1);
    let zed = file_head(&ph, &k).unwrap();
    assert_eq!(zed.v, json!("Zed"));
    assert!(zed.at > xavier.at || zed.prev.contains(&xavier.id), "Zed replaces Xavier");
    assert_eq!(ada_name(&ph, l.xan).as_deref(), Some("Zed"));
}

/// A new line's time is never behind the newest line of its key (a line from a clock ahead):
/// it is at least one second after it.
#[tokio::test]
async fn decisions_s6b1_stamp_never_behind_the_newest_line() {
    let l = moved("s6b1-stamp").await;
    let ph = l.ph.clone();
    let k = format!("name:ada:{}", sid_of(&ph, l.xan));
    let ahead = Line { id: new_id(), k: k.clone(), prev: vec![ix_head(&ph, &k).id], at: now_s() + 1_000, by: "ada".into(), v: json!("Ahead") };
    ph.with_db(|ix| assert!(decisions_ix::insert(ix.conn(), &ahead, false).unwrap()));
    name(&l.app, "ada", &format!("p{}", l.xan), "Una").await;
    let una = ix_head(&ph, &k);
    assert_eq!(una.v, json!("Una"));
    assert!(una.at > ahead.at, "Una's line ({}) is after the newest line ({})", una.at, ahead.at);
}

/// A chosen picture left without a line (its face away when the settle ran) gets its line at a
/// later start, once the face is back.
#[tokio::test]
async fn decisions_s6b1_leftover_retried_at_a_later_start() {
    let l = moved("s6b1-left").await;
    let ph = l.ph.clone();
    let k = format!("cover:bob:{}", sid_of(&ph, l.xan));
    let f = l.face;
    sql(
        &ph,
        &format!(
            "INSERT OR REPLACE INTO settings(k, v) VALUES('cover:{}:bob', '{f}');
             CREATE TABLE gone AS SELECT * FROM faces WHERE id = {f}; DELETE FROM faces WHERE id = {f};",
            l.xan
        ),
    );
    assert_eq!(start(&ph), (0, 0, 0), "the face is away: the choice waits, no line");
    assert!(file_head(&ph, &k).is_none(), "control: no cover line yet");
    sql(&ph, "INSERT INTO faces SELECT * FROM gone; DROP TABLE gone;");
    let (sent, _, settled) = start(&ph);
    assert_eq!((sent, settled), (1, 1), "the leftover choice got its line and was sent");
    let fk = ph.with_db(|ix| decisions_ix::face_fk(ix.conn(), f)).unwrap();
    assert_eq!(file_head(&ph, &k).unwrap().v, json!(fk));
}

/// The settle runs when the file was read in full (each start, or the file changed), not every
/// minute: a later round of the same run writes nothing for a table change; the next start does.
#[tokio::test]
async fn decisions_s6b1_settle_only_after_a_full_read() {
    let l = moved("s6b1-gate").await;
    let ph = l.ph.clone();
    let mut st = SyncState::default();
    assert_eq!(round_of(&ph, &mut st), (0, 0, 0));
    sql(&ph, &format!("DELETE FROM person_names WHERE person = {} AND user = 'ada';", l.xan));
    assert_eq!(round_of(&ph, &mut st), (0, 0, 0), "same run, file unchanged: no settle");
    assert_eq!(start(&ph).2, 1, "control: the next start settles it");
}

/// The file and the index agree: a start changes nothing (no line, no file byte, no table row).
#[tokio::test]
async fn decisions_s6b1_nothing_happens_when_file_and_index_agree() {
    let l = moved("s6b1-same").await;
    let ph = l.ph.clone();
    let file = std::fs::read(ph.meta.join(FILE)).unwrap();
    let lines = index_lines(&ph);
    let names: i64 = ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM person_names", [], |r| r.get(0))).unwrap();
    assert!(lines > 0 && names > 0, "control: there are choices");
    assert_eq!(start(&ph), (0, 0, 0));
    assert_eq!(std::fs::read(ph.meta.join(FILE)).unwrap(), file, "the file is unchanged");
    assert_eq!(index_lines(&ph), lines, "no line written");
    let after: i64 = ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM person_names", [], |r| r.get(0))).unwrap();
    assert_eq!(after, names);
}

/// The log's "still have no line" count leaves out merge records made before card 332 (they never
/// get a line, so they are never "tried again"); a chosen picture whose face is away counts.
#[tokio::test]
async fn decisions_s6b1_still_count_leaves_out_old_merges() {
    let l = moved("s6b1-still").await;
    let ph = l.ph.clone();
    let left = |ph: &Ph| ph.with_db(|ix| settle_left(ix.conn())).unwrap();
    assert_eq!(left(&ph), (0, 0), "control: nothing left");
    sql(&ph, &format!("INSERT INTO merges(at, user, person, kept) VALUES(7, 'ada', {}, '{{}}');", l.xan));
    assert_eq!(left(&ph), (0, 0), "a merge from before card 332 is not counted");
    let f = l.face;
    // Ada's chosen picture of Xan is this face: away now, so it waits.
    sql(&ph, &format!("DELETE FROM faces WHERE id = {f};"));
    assert_eq!(left(&ph), (0, 1), "control: a chosen picture whose face is away is counted");
}
