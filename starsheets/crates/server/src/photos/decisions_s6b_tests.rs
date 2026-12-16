//! Card 332 slice S6b-2: the decisions file's lines the index lacks are taken into the index and
//! applied to the People tables, in batches. T1 a name comes back after the index is lost; T6 the
//! file and the index put back to the same moment change nothing; T12 a stuck NAS read and a big
//! apply never hold up a People request (batches of 1,000, the index lock let go between them);
//! an older line the index appends after the file's newer one loses; a choice taken in but not
//! applied yet is never written over by a People write; an index from before the `applied` flag
//! counts every line as applied (nothing taken in again over newer choices).
use super::decisions_move_tests::{Lib, library};
use super::http::get;
use super::people_merge_tests::{name, setup};
use super::*;
use crate::Shared;
use crate::photos::decisions::{Line, Read, heads, new_id, parse};
use crate::photos::decisions_ix;
use crate::photos::decisions_move::{FILE, Moved};
use crate::photos::decisions_sync::{BATCH_HOLD, CRASH, NAS_BLOCK, Step, SyncState, Synced};
use crate::photos::index::Index;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

type Ph = std::sync::Arc<super::Photos>;

fn line(k: &str, at: u64, v: Value) -> Line {
    Line { id: new_id(), k: k.into(), prev: Vec::new(), at, by: String::new(), v }
}

fn sent(r: Synced) -> (usize, usize) {
    match r {
        Synced::Sent { sent, foreign } => (sent, foreign),
        other => panic!("expected lines sent: {other:?}"),
    }
}

fn file_lines(ph: &Ph) -> Vec<Line> {
    match parse(&std::fs::read(ph.meta.join(FILE)).unwrap()).unwrap() {
        Read::Lines { lines, .. } => lines,
        other => panic!("{other:?}"),
    }
}

fn append_to_file(ph: &Ph, lines: &[Line]) {
    let path = ph.meta.join(FILE);
    let mut text = std::fs::read(&path).unwrap();
    for l in lines {
        text.extend_from_slice(format!("\n{}", serde_json::to_string(l).unwrap()).as_bytes());
    }
    std::fs::write(&path, text).unwrap();
}

fn ix_ids(ph: &Ph) -> BTreeSet<String> {
    ph.with_db(|ix| {
        let mut st = ix.conn().prepare("SELECT id FROM decision_line").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    })
}

fn waiting(ph: &Ph) -> i64 {
    ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM decision_line WHERE applied = 0", [], |r| r.get(0))).unwrap()
}

fn ada_name(ph: &Ph, person: i64) -> Option<String> {
    ph.with_db(|ix| ix.conn().query_row("SELECT name FROM person_names WHERE person = ?1 AND user = 'ada'", [person], |r| r.get(0)).ok())
}

fn sid_of(ph: &Ph, person: i64) -> String {
    ph.with_db(|ix| decisions_ix::sid(ix.conn(), person)).unwrap()
}

/// People as Ada sees them: (name, faces) of the named ones.
async fn people(app: &Shared, who: &str) -> Vec<(String, u64)> {
    let v = get(app, "/api/photos/people", Some(who), &[]).await.json;
    v["people"].as_array().unwrap().iter().map(|c| (c["name"].as_str().unwrap().to_string(), c["count"].as_u64().unwrap())).collect()
}

/// The library moved to its file, every index line sent.
async fn moved(what: &str) -> Lib {
    let l = library(what, true).await;
    assert!(matches!(l.ph.decisions_sync(&mut SyncState::default()), Synced::Moved(Moved::Done(_))));
    assert_eq!(sent(l.ph.decisions_sync(&mut SyncState::default())), (0, 0));
    l
}

/// The index lost (a rebuilt one has the same faces, no decisions): every People table emptied,
/// the faces' people, marks and stored identities cleared, the move's settings gone.
fn lose_index(ph: &Ph) {
    ph.with_db(|ix| {
        ix.conn()
            .execute_batch(
                "DELETE FROM decision_line; DELETE FROM decision_wait; DELETE FROM person_sid; DELETE FROM person_names;
                 DELETE FROM face_not; DELETE FROM merges; DELETE FROM people;
                 UPDATE faces SET person = NULL, auto = 0, hidden = 0, fk = NULL, grp = NULL, suggest = NULL;
                 DELETE FROM settings WHERE k IN ('decisions_moved', 'decisions_backup') OR k LIKE 'cover:%';",
            )
            .unwrap()
    });
}

/// T1: Ada names a group "Sam"; the index is lost and the same faces come back: the next round
/// takes the file's lines in and applies them, so Sam is back with both faces; the file then
/// holds every line once.
#[tokio::test]
async fn decisions_s6b_t1_name_back_after_index_delete() {
    let (app, ph, ids) = setup("s6b-t1").await;
    name(&app, "ada", &format!("g{}", ids.y1), "Sam").await;
    let mut st = SyncState::default();
    assert!(matches!(ph.decisions_sync(&mut st), Synced::Moved(Moved::Done(_))));
    sent(ph.decisions_sync(&mut st));
    assert!(people(&app, "ada").await.contains(&("Sam".into(), 2)), "control: Sam with two faces");
    lose_index(&ph);
    assert!(!people(&app, "ada").await.iter().any(|(n, _)| n == "Sam"), "control: the name went with the index");
    let r = ph.decisions_sync(&mut SyncState::default());
    assert!(matches!(&r, Synced::Moved(Moved::Done(_))), "{r:?}");
    assert!(people(&app, "ada").await.contains(&("Sam".into(), 2)), "Sam is back with both faces");
    assert_eq!(waiting(&ph), 0, "every line applied");
    let lines = file_lines(&ph);
    let ids: BTreeSet<&str> = lines.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids.len(), lines.len(), "no line twice in the file");
    assert!(ix_ids(&ph).iter().all(|i| ids.contains(i.as_str())), "every index line in the file");
}

const DECISION_TABLES: [&str; 6] = ["decision_line", "person_names", "person_sid", "face_not", "people", "faces"];

fn dump(ph: &Ph) -> Vec<String> {
    ph.with_db(|ix| {
        let mut out = Vec::new();
        for t in DECISION_TABLES {
            let sql = if t == "faces" { "SELECT id, person, auto, hidden, fk FROM faces".to_string() } else { format!("SELECT * FROM {t}") };
            let mut st = ix.conn().prepare(&sql).unwrap();
            let n = st.column_count();
            let rows: Vec<String> = st
                .query_map([], |r| (0..n).map(|i| r.get_ref(i).map(|v| format!("{v:?}"))).collect::<rusqlite::Result<Vec<_>>>())
                .unwrap()
                .map(|r| r.unwrap().join("|"))
                .collect();
            out.extend(rows.into_iter().map(|r| format!("{t}: {r}")));
        }
        out.sort();
        out
    })
}

/// T6: the file and the index both put back to the same moment (after a rename that came later):
/// the next round changes neither; Ada sees the name of that moment.
#[tokio::test]
async fn decisions_s6b_t6_both_restored_change_nothing() {
    let (app, ph, ids) = setup("s6b-t6").await;
    let sam = name(&app, "ada", &format!("g{}", ids.y1), "Sam").await;
    let mut st = SyncState::default();
    assert!(matches!(ph.decisions_sync(&mut st), Synced::Moved(Moved::Done(_))));
    sent(ph.decisions_sync(&mut st));
    let file = std::fs::read(ph.meta.join(FILE)).unwrap();
    ph.with_db(|ix| {
        for t in DECISION_TABLES {
            ix.conn().execute_batch(&format!("CREATE TABLE snap_{t} AS SELECT * FROM {t};")).unwrap();
        }
    });
    let then = dump(&ph);
    name(&app, "ada", &sam, "Tom").await;
    sent(ph.decisions_sync(&mut st));
    assert!(people(&app, "ada").await.iter().any(|(n, _)| n == "Tom"), "control: renamed");
    std::fs::write(ph.meta.join(FILE), &file).unwrap();
    ph.with_db(|ix| {
        for t in DECISION_TABLES {
            ix.conn().execute_batch(&format!("DELETE FROM {t}; INSERT INTO {t} SELECT * FROM snap_{t}; DROP TABLE snap_{t};")).unwrap();
        }
    });
    assert_eq!(sent(ph.decisions_sync(&mut SyncState::default())), (0, 0), "nothing to send, nothing to take in");
    assert_eq!(std::fs::read(ph.meta.join(FILE)).unwrap(), file, "the file is as it was then");
    assert_eq!(dump(&ph), then, "the index is as it was then");
    assert!(people(&app, "ada").await.contains(&("Sam".into(), 2)));
}

/// T12: a NAS read that hangs, then a big apply (1,500 lines): a People request finishes while the
/// round waits on the NAS, and again between two apply batches (the index lock is let go between
/// them; lines still waiting then). Afterwards every line is applied.
#[tokio::test]
async fn decisions_s6b_t12_stuck_nas_and_big_apply_never_hold_up_requests() {
    let l = moved("s6b-t12").await;
    let (app, ph) = (l.app.clone(), l.ph.clone());
    let many: Vec<Line> = (0..1500).map(|i| line(&format!("name:ada:{i:016x}"), 1, json!(format!("P{i}")))).collect();
    append_to_file(&ph, &many);
    *NAS_BLOCK.lock().unwrap() = Some(ph.meta.clone());
    *BATCH_HOLD.lock().unwrap() = Some((ph.meta.clone(), false));
    let s = ph.clone();
    let round = std::thread::spawn(move || s.decisions_sync(&mut SyncState::default()));
    std::thread::sleep(Duration::from_millis(100));
    let face = format!("p{}", l.xan);
    let first = tokio::time::timeout(Duration::from_secs(5), name(&app, "ada", &face, "Una")).await;
    let hung = !round.is_finished();
    *NAS_BLOCK.lock().unwrap() = None;
    assert!(hung, "control: the round was still waiting on the NAS");
    assert!(first.is_ok(), "a People request finished while the NAS read hung");
    let t = Instant::now();
    while !BATCH_HOLD.lock().unwrap().as_ref().is_some_and(|h| h.1) {
        assert!(t.elapsed() < Duration::from_secs(30), "never got to the first apply batch");
        std::thread::sleep(Duration::from_millis(10));
    }
    let left = waiting(&ph);
    let between = tokio::time::timeout(Duration::from_secs(5), name(&app, "ada", &face, "Ugo")).await;
    *BATCH_HOLD.lock().unwrap() = None;
    assert!(left > 0, "lines still wait for the next batch: the apply is never one long hold");
    assert!(between.is_ok(), "a People request finished between two apply batches");
    let r = round.join().unwrap();
    assert!(matches!(r, Synced::Sent { foreign: 1500, .. }), "{r:?}");
    assert_eq!(waiting(&ph), 0);
    let n: i64 =
        ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM person_names WHERE user = 'ada' AND name LIKE 'P%'", [], |r| r.get(0))).unwrap();
    assert_eq!(n, 1500, "every name applied");
}

/// A line the index appends (after a restore) that is OLDER than the file's newer line of the same
/// key: the file's line is taken in and is what People shows (newest by time, never by place).
#[tokio::test]
async fn decisions_s6b_an_older_index_line_appended_later_loses() {
    let l = moved("s6b-order").await;
    let ph = l.ph.clone();
    let k = format!("name:ada:{}", sid_of(&ph, l.xan));
    let newer = line(&k, 2_000_000_000, json!("New"));
    append_to_file(&ph, std::slice::from_ref(&newer));
    let older = line(&k, 1_000_000_000, json!("Old"));
    ph.with_db(|ix| assert!(decisions_ix::insert(ix.conn(), &older, false).unwrap()));
    assert_eq!(sent(ph.decisions_sync(&mut SyncState::default())), (1, 1), "the older line sent, the newer one taken in");
    let lines = file_lines(&ph);
    let pos = |id: &str| lines.iter().position(|x| x.id == id).unwrap();
    assert!(pos(&older.id) > pos(&newer.id), "control: the older line is later in the file");
    assert_eq!(heads(&lines)[&k].id, newer.id);
    assert_eq!(ada_name(&ph, l.xan).as_deref(), Some("New"), "People shows the newer choice");
}

/// A choice taken in from the file but not applied yet (a round stopped between the two): a People
/// write that notes the same key from the tables (still the old name) writes no line over it; the
/// next round applies it.
#[tokio::test]
async fn decisions_s6b_a_choice_taken_in_but_not_applied_is_never_written_over() {
    let l = moved("s6b-pending").await;
    let ph = l.ph.clone();
    let k = format!("name:ada:{}", sid_of(&ph, l.xan));
    let theirs = line(&k, 2_000_000_000, json!("Imported"));
    append_to_file(&ph, std::slice::from_ref(&theirs));
    let json = serde_json::to_string(&theirs).unwrap();
    ph.with_db(|ix| {
        ix.conn().execute("INSERT INTO decision_line(id, k, line, in_file, applied) VALUES(?1, ?2, ?3, 1, 0)", rusqlite::params![theirs.id, k, json])
    })
    .unwrap();
    let before = ph.with_db(|ix| decisions_ix::lines(ix.conn(), &k)).unwrap().len();
    ph.with_db(|ix| decisions_ix::note_names(ix.conn(), l.xan, "ada")).unwrap();
    let after = ph.with_db(|ix| decisions_ix::lines(ix.conn(), &k)).unwrap();
    assert_eq!(after.len(), before, "no line written over the waiting choice");
    sent(ph.decisions_sync(&mut SyncState::default()));
    assert_eq!(ada_name(&ph, l.xan).as_deref(), Some("Imported"), "the waiting choice is applied");
    assert_eq!(waiting(&ph), 0);
    let mut all = ph.with_db(|ix| decisions_ix::lines(ix.conn(), &k)).unwrap();
    all.extend(ph.with_db(|ix| decisions_ix::lines(ix.conn(), "reset:faces")).unwrap());
    assert_eq!(heads(&all)[&k].id, theirs.id, "the waiting choice is still the newest");
}

/// An index from before the `applied` flag (schema 18 as live): opened by this build, every line
/// it holds counts as applied, so nothing is taken in again over newer choices.
#[test]
fn decisions_s6b_index_without_the_flag_counts_every_line_applied() {
    let p = tmp("s6b-v18").join("index.sqlite");
    {
        let ix = Index::open(&p).unwrap();
        decisions_ix::insert(ix.conn(), &line("name:ada:00000000000000e0", 1, json!("Eve")), true).unwrap();
        ix.conn().execute_batch("DROP INDEX IF EXISTS decision_line_waiting; ALTER TABLE decision_line DROP COLUMN applied;").unwrap();
        let has: i64 =
            ix.conn().query_row("SELECT COUNT(*) FROM pragma_table_info('decision_line') WHERE name = 'applied'", [], |r| r.get(0)).unwrap();
        assert_eq!(has, 0, "control: no flag");
    }
    let ix = Index::open(&p).unwrap();
    let (all, applied): (i64, i64) =
        ix.conn().query_row("SELECT COUNT(*), COALESCE(SUM(applied = 1), 0) FROM decision_line", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!((all, applied), (1, 1));
    let v: i64 = ix.conn().query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(v, 18, "no schema step: an older build still opens it");
}

fn now_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

fn sql(ph: &Ph, s: &str) {
    ph.with_db(|ix| ix.conn().execute_batch(s)).unwrap();
}

fn hidden(ph: &Ph, f: i64) -> i64 {
    ph.with_db(|ix| ix.conn().query_row("SELECT hidden FROM faces WHERE id = ?1", [f], |r| r.get(0))).unwrap()
}

/// A choice James makes now beats one taken in from the file and still waiting: the face's choice
/// is taken in while the face isn't back (it waits); the face comes back and James marks it "not
/// a face" before the next round. His line supersedes the waiting one at once, and after the next
/// round his choice holds in the tables and is the file's newest line for that key.
#[tokio::test]
async fn decisions_s6b_a_user_change_after_import_beats_the_file() {
    let l = moved("s6b-user-wins").await;
    let (ph, f) = (l.ph.clone(), l.face);
    let fk = ph.with_db(|ix| decisions_ix::face_fk(ix.conn(), f)).unwrap();
    let k = format!("face:{fk}");
    sql(&ph, &format!("CREATE TABLE gone AS SELECT * FROM faces WHERE id = {f}; DELETE FROM faces WHERE id = {f};"));
    let theirs = line(&k, now_s() - 60, json!({"sid": sid_of(&ph, l.xan), "not": [], "mark": 3, "ok": false}));
    append_to_file(&ph, std::slice::from_ref(&theirs));
    assert_eq!(sent(ph.decisions_sync(&mut SyncState::default())).1, 1, "taken in");
    assert_eq!(waiting(&ph), 1, "control: the face isn't back, the choice waits");
    sql(&ph, &format!("INSERT INTO faces SELECT * FROM gone; DROP TABLE gone; UPDATE faces SET fk = NULL, hidden = 4 WHERE id = {f};"));
    ph.with_db(|ix| decisions_ix::note_faces(ix.conn(), &[f], "ada")).unwrap();
    assert_eq!(waiting(&ph), 0, "James's change supersedes the waiting choice");
    sent(ph.decisions_sync(&mut SyncState::default()));
    assert_eq!(hidden(&ph, f), 4, "James's choice holds");
    let h = heads(&file_lines(&ph))[&k].clone();
    assert_ne!(h.id, theirs.id);
    assert_eq!(h.v["mark"], json!(4), "the file's newest line for the face is James's");
}

/// A choice taken in under another `fk` of the same face (a box that moved a little) and not
/// applied yet: a writer that changed nothing writes no line over it; a real change (James marks
/// the face) supersedes it, and the next round keeps his choice.
#[tokio::test]
async fn decisions_s6b_note_faces_with_a_waiting_choice_under_another_fk() {
    let l = moved("s6b-other-fk").await;
    let (ph, f) = (l.ph.clone(), l.face);
    let mine = ph.with_db(|ix| decisions_ix::face_fk(ix.conn(), f)).unwrap();
    let (model, thumb, b) = decisions_ix::parse_fk(&mine).map(|(m, t, b)| (m.to_string(), t.to_string(), b)).unwrap();
    let other = format!("face:{}", decisions_ix::fk(&model, &thumb, [b[0] + 0.0005, b[1], b[2], b[3]]));
    let theirs = line(&other, now_s() - 60, json!({"sid": sid_of(&ph, l.xan), "not": [], "mark": 3, "ok": false}));
    let json = serde_json::to_string(&theirs).unwrap();
    ph.with_db(|ix| {
        ix.conn()
            .execute("INSERT INTO decision_line(id, k, line, in_file, applied) VALUES(?1, ?2, ?3, 1, 0)", rusqlite::params![theirs.id, other, json])
    })
    .unwrap();
    assert_eq!(ph.with_db(|ix| decisions_ix::match_fk(ix.conn(), &other["face:".len()..])).unwrap(), Some(f), "control: it means this face");
    let n = |ph: &Ph| ph.with_db(|ix| decisions_ix::lines(ix.conn(), &format!("face:{mine}"))).unwrap().len();
    let before = n(&ph);
    ph.with_db(|ix| decisions_ix::note_faces(ix.conn(), &[f], "")).unwrap();
    assert_eq!((n(&ph), waiting(&ph)), (before, 1), "nothing changed: no line, the choice still waits");
    sql(&ph, &format!("UPDATE faces SET hidden = 4 WHERE id = {f};"));
    ph.with_db(|ix| decisions_ix::note_faces(ix.conn(), &[f], "ada")).unwrap();
    assert_eq!((n(&ph), waiting(&ph)), (before + 1, 0), "a real change: its line, the waiting choice superseded");
    sent(ph.decisions_sync(&mut SyncState::default()));
    assert_eq!(hidden(&ph, f), 4, "James's choice holds");
}

/// A round that fails after taking in the first batch of the file's lines (data review #1134):
/// the next round reads the file again and takes in the rest, so every line is applied.
#[tokio::test]
async fn decisions_s6b_a_failed_take_in_is_finished_next_round() {
    let l = moved("s6b-partial").await;
    let ph = l.ph.clone();
    let many: Vec<Line> = (0..1500).map(|i| line(&format!("name:ada:{i:016x}"), 1, json!(format!("P{i}")))).collect();
    append_to_file(&ph, &many);
    let mut st = SyncState::default();
    CRASH.with(|c| c.set(Some(Step::TakenIn)));
    let r = ph.decisions_sync(&mut st);
    CRASH.with(|c| c.set(None));
    assert!(matches!(r, Synced::Outage(_)), "{r:?}");
    let ids = ix_ids(&ph);
    let first = many.iter().filter(|x| ids.contains(&x.id)).count();
    assert!(first > 0 && first < many.len(), "control: only part taken in ({first})");
    let r = ph.decisions_sync(&mut st);
    assert!(matches!(r, Synced::Sent { .. }), "{r:?}");
    let ids = ix_ids(&ph);
    assert!(many.iter().all(|x| ids.contains(&x.id)), "every file line taken in");
    assert_eq!(waiting(&ph), 0, "every line applied");
    let n: i64 =
        ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM person_names WHERE user = 'ada' AND name LIKE 'P%'", [], |r| r.get(0))).unwrap();
    assert_eq!(n, 1500, "every name applied");
}

/// The copy of the index from before the move is of the index as it was (data review #1134):
/// taken before the file's lines go in, so it lacks a choice only the file had.
#[tokio::test]
async fn decisions_s6b_backup_is_taken_before_the_file_lines_go_in() {
    let (app, ph, ids) = setup("s6b-bak").await;
    name(&app, "ada", &format!("g{}", ids.y1), "Sam").await;
    let mut st = SyncState::default();
    assert!(matches!(ph.decisions_sync(&mut st), Synced::Moved(Moved::Done(_))));
    sent(ph.decisions_sync(&mut st));
    lose_index(&ph);
    for e in std::fs::read_dir(&ph.meta).unwrap() {
        let p = e.unwrap().path();
        if p.file_name().unwrap().to_string_lossy().starts_with("photos-index-pre332-") {
            std::fs::remove_file(p).unwrap();
        }
    }
    let r = ph.decisions_sync(&mut SyncState::default());
    assert!(matches!(&r, Synced::Moved(Moved::Done(_))), "{r:?}");
    assert!(people(&app, "ada").await.contains(&("Sam".into(), 2)), "control: Sam is back in the index");
    let bak: String =
        ph.with_db(|ix| ix.conn().query_row("SELECT v FROM settings WHERE k = 'decisions_backup'", [], |r| r.get(0))).unwrap();
    let c = rusqlite::Connection::open_with_flags(ph.meta.join(&bak), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let n: i64 = c.query_row("SELECT COUNT(*) FROM person_names", [], |r| r.get(0)).unwrap();
    let all: i64 = c.query_row("SELECT COUNT(*) FROM faces", [], |r| r.get(0)).unwrap();
    assert!(all > 0, "control: the copy is a whole index");
    assert_eq!(n, 0, "the copy lacks Sam, a choice only the file had");
}
