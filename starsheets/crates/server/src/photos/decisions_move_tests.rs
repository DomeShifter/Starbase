//! Card 332 slice S5a: the data move's export and check (no NAS writes yet) and the dry run.
//! T16 dry run = what the move writes, a second run adds none; T24 the check catches each injected
//! change; T26 the dry run writes nothing; T27 lines already written by S3/S4 pass; marks and names
//! from before S3/S4 get their lines; an account name with ':' is skipped and named.
use super::people_merge_tests::{name, post, setup};
use super::*;
use crate::Shared;
use crate::photos::decisions::{Line, heads};
use crate::photos::decisions_move::{Report, check, dry_run, export, run, settle_all};
use serde_json::json;
use std::collections::HashMap;

pub(super) type Ph = std::sync::Arc<super::Photos>;

pub(super) struct Lib {
    pub(super) app: Shared,
    pub(super) ph: Ph,
    pub(super) xan: i64,
    pub(super) face: i64,
}

pub(super) fn sql(ph: &Ph, s: &str) {
    ph.with_db(|ix| ix.conn().execute_batch(s).unwrap());
}

fn hd(ph: &Ph) -> HashMap<String, Line> {
    let all: Vec<Line> = ph.with_db(|ix| {
        let mut st = ix.conn().prepare("SELECT line FROM decision_line").unwrap();
        st.query_map([], |r| r.get::<_, String>(0)).unwrap().map(|s| serde_json::from_str(&s.unwrap()).unwrap()).collect()
    });
    heads(&all)
}

fn move_now(ph: &Ph) -> Report {
    ph.with_db(|ix| run(ix.conn())).unwrap()
}

fn check_now(ph: &Ph) -> Report {
    ph.with_db(|ix| check(ix.conn(), &export(ix.conn(), 0).unwrap(), Vec::new())).unwrap()
}

/// Ada names Sam and Xan, Bob names Sam too (lines written the S3 way); Ada merges Sam into Xan
/// (undone again unless `live`). Then decisions from before S3/S4, as rows with no line: the name
/// and face lines are taken out, two Keep-all groups and a "Not duplicates" pair go in by SQL, and
/// Ada's chosen picture of Xan.
pub(super) async fn library(what: &str, live: bool) -> Lib {
    let (app, ph, ids) = setup(what).await;
    let sam = name(&app, "ada", &format!("g{}", ids.y1), "Sam").await;
    name(&app, "bob", &sam, "Samuel").await;
    let xan = name(&app, "ada", &format!("g{}", ids.x1), "Xan").await;
    let r = post(&app, "/api/photos/people/merge", "ada", json!({"ids": [sam], "into": xan})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    if !live {
        let m = r.json["merge"].as_i64().unwrap();
        assert_eq!(post(&app, &format!("/api/photos/people/merges/{m}/undo"), "ada", json!({})).await.status, 200);
    }
    let xan: i64 = xan[1..].parse().unwrap();
    sql(
        &ph,
        &format!(
            "DELETE FROM decision_line WHERE k LIKE 'name:%' OR k LIKE 'face:%';
             INSERT INTO lookalike_dismissed(user, a, b) VALUES('ada', 'p1', 'p2'), ('ada', 'x:00aa', 'f1'), ('ada', 'x:00aa', 'f2'), ('bob', 'r:00bb', 'f3');
             INSERT OR REPLACE INTO settings(k, v) VALUES('cover:{xan}:ada', '{}');",
            ids.x1
        ),
    );
    Lib { app, ph, xan, face: ids.x1 }
}

fn copy_of(ph: &Ph, what: &str) -> std::path::PathBuf {
    let dir = tmp(what);
    let p = dir.join("index-copy.sqlite");
    ph.with_db(|ix| ix.vacuum_into(&p)).unwrap();
    p
}

pub(super) fn listing(dir: &std::path::Path) -> Vec<(String, u64)> {
    let mut v: Vec<(String, u64)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            (e.file_name().to_string_lossy().into_owned(), e.metadata().unwrap().len())
        })
        .collect();
    v.sort();
    v
}

/// T16: the dry run on a copy counts exactly what the move then writes; a second move adds none.
#[tokio::test]
async fn decisions_s5a_t16_dry_run_counts_what_the_move_writes() {
    let l = library("s5a-t16", false).await;
    let dry = dry_run(&copy_of(&l.ph, "s5a-t16-copy")).unwrap();
    assert!(dry.ok(), "{}", dry.text());
    assert!(dry.written > 0, "the older rows need lines: {}", dry.text());
    let real = move_now(&l.ph);
    assert!(real.ok(), "{}", real.text());
    assert_eq!(real.written, dry.written, "dry run: {}\nmove: {}", dry.text(), real.text());
    assert_eq!(real.counts, dry.counts);
    let again = move_now(&l.ph);
    assert!(again.ok(), "{}", again.text());
    assert_eq!(again.written, 0, "a second run adds no line: {}", again.text());
    assert_eq!(again.counts, real.counts);
}

/// T26: the dry run writes nothing: the copy's folder listing and bytes are the same after it.
/// Positive control: the same move run for real on that copy does change its bytes.
#[tokio::test]
async fn decisions_s5a_t26_dry_run_writes_nothing() {
    let l = library("s5a-t26", false).await;
    let p = copy_of(&l.ph, "s5a-t26-copy");
    let dir = p.parent().unwrap().to_path_buf();
    let (before, bytes) = (listing(&dir), std::fs::read(&p).unwrap());
    let dry = dry_run(&p).unwrap();
    assert!(dry.ok() && dry.written > 0, "{}", dry.text());
    assert_eq!(listing(&dir), before, "no file made or grown");
    assert_eq!(std::fs::read(&p).unwrap(), bytes, "the copy is byte for byte the same");
    let c = rusqlite::Connection::open(&p).unwrap();
    assert!(run(&c).unwrap().written > 0);
    drop(c);
    assert_ne!(std::fs::read(&p).unwrap(), bytes, "control: a real move on the copy does write");
}

/// T24: after a good move, each injected change makes the check fail and names its kind.
#[tokio::test]
async fn decisions_s5a_t24_check_catches_each_injected_change() {
    let cases = [
        (
            "names swapped",
            "UPDATE person_names SET name = CASE name WHEN 'Sam' THEN 'Xan' WHEN 'Xan' THEN 'Sam' END WHERE user = 'ada'",
            "name",
            false,
        ),
        ("one name row gone (a count off)", "DELETE FROM person_names WHERE user = 'bob'", "name", false),
        ("one Keep-all file id dropped", "DELETE FROM lookalike_dismissed WHERE b = 'f2'", "keepall", false),
        ("one merge face dropped", "UPDATE merges SET kept = json_remove(kept, '$.faces[0]')", "merge", true),
        ("a Not-duplicates pair changed", "UPDATE lookalike_dismissed SET b = 'p9' WHERE a = 'p1'", "apart", false),
        (
            "the chosen picture moved to the person's other face",
            "UPDATE settings SET v = (SELECT f.id FROM faces f WHERE f.person = (SELECT person FROM faces WHERE id = CAST(settings.v AS INTEGER))
             AND f.id != CAST(settings.v AS INTEGER) ORDER BY f.id LIMIT 1) WHERE k LIKE 'cover:%'",
            "cover",
            false,
        ),
        (
            "a face's mark changed",
            "UPDATE faces SET hidden = 3 WHERE id = (SELECT MIN(id) FROM faces WHERE person IS NOT NULL AND COALESCE(auto, 0) = 0)",
            "face",
            false,
        ),
        ("all of Bob's Keep-all rows gone", "DELETE FROM lookalike_dismissed WHERE user = 'bob'", "keepall bob", false),
    ];
    for (i, (what, inject, kind, live)) in cases.into_iter().enumerate() {
        let l = library(&format!("s5a-t24-{i}"), live).await;
        let good = move_now(&l.ph);
        assert!(good.ok(), "{what}: before the change: {}", good.text());
        assert!(check_now(&l.ph).ok(), "{what}: the check alone passes too");
        sql(&l.ph, inject);
        let bad = check_now(&l.ph);
        assert!(!bad.ok(), "{what}: the check must fail: {}", bad.text());
        assert!(bad.problems.iter().any(|p| p.contains(kind)), "{what}: names {kind}: {:?}", bad.problems);
    }
}

/// T27: decisions whose lines S3/S4 wrote already (names through the route, a Not-duplicates pair
/// and a Keep-all group through their writers) pass; the move builds its file from every line.
#[tokio::test]
async fn decisions_s5a_t27_lines_already_written_pass() {
    let (app, ph, ids) = setup("s5a-t27").await;
    let sam = name(&app, "ada", &format!("g{}", ids.y1), "Sam").await;
    name(&app, "bob", &sam, "Samuel").await;
    ph.with_db(|ix| {
        crate::photos::lookalike_route::dismiss(ix, "ada", &[("q1".into(), "q2".into())], true).unwrap();
        crate::photos::dups_keep::write_kept(ix, "ada", crate::photos::dups_keep::KeptBy::Exact, "00cc", &["f7".into(), "f8".into()], true).unwrap();
    });
    let before = hd(&ph).len();
    assert!(before >= 4, "S3/S4 wrote lines: {before}");
    let r = move_now(&ph);
    assert!(r.ok(), "{}", r.text());
    assert!(r.counts.iter().any(|(k, v)| k.starts_with("name ") && v.1 > 0), "names counted: {}", r.text());
    assert!(r.counts.iter().any(|(k, v)| k.starts_with("keepall ") && v.1 > 0), "keepall counted: {}", r.text());
    let again = move_now(&ph);
    assert!(again.ok() && again.written == 0, "{}", again.text());
}

/// Keep-all and Not-duplicates marks and names from before S3/S4 get their lines, with every file id.
#[tokio::test]
async fn decisions_s5a_older_rows_get_lines() {
    let l = library("s5a-old", false).await;
    let r = move_now(&l.ph);
    assert!(r.ok(), "{}", r.text());
    let h = hd(&l.ph);
    let v = |k: &str| h.get(k).map_or(Value::Null, |l| l.v.clone());
    assert_eq!(v("keepall:ada:x:00aa"), json!(["f1", "f2"]));
    assert_eq!(v("keepall:bob:r:00bb"), json!(["f3"]));
    assert_eq!(v("apart:ada:p1:p2"), json!(true));
    let names: Vec<Value> = h.values().filter(|l| l.k.starts_with("name:")).map(|l| l.v.clone()).filter(|v| !v.is_null()).collect();
    for n in ["Sam", "Samuel", "Xan"] {
        assert!(names.contains(&json!(n)), "name {n} has its line again: {names:?}");
    }
    let sx: String = l.ph.with_db(|ix| ix.conn().query_row("SELECT sid FROM person_sid WHERE person = ?1", [l.xan], |r| r.get(0))).unwrap();
    let fk: String = l.ph.with_db(|ix| ix.conn().query_row("SELECT fk FROM faces WHERE id = ?1", [l.face], |r| r.get(0))).unwrap();
    assert_eq!(v(&format!("cover:ada:{sx}")), json!(fk));
    assert!(h.keys().any(|k| k.starts_with("face:")), "face lines came back");
    let _ = &l.app;
}

/// Account names never hold ':' (auth.rs checks new ones), but a row of such an account can't be
/// keyed safely: it is skipped and named, stays in the index, and the check still passes. A merge
/// record from before card 332 (no line id) is skipped and named the same way.
#[tokio::test]
async fn decisions_s5a_colon_account_and_old_merge_are_skipped_and_named() {
    let l = library("s5a-colon", true).await;
    sql(
        &l.ph,
        &format!(
            "INSERT INTO person_names(person, user, name) VALUES({}, 'odd:one', 'Zed');
             INSERT INTO lookalike_dismissed(user, a, b) VALUES('odd:one', 'p5', 'p6'), ('odd:one', 'x:00dd', 'f9');
             UPDATE merges SET kept = json_set(kept, '$.mid', '');
             DELETE FROM decision_line WHERE k LIKE 'merge:%';",
            l.xan
        ),
    );
    let r = move_now(&l.ph);
    assert!(r.ok(), "{}", r.text());
    assert!(r.skipped.iter().any(|s| s.contains("odd:one")), "{:?}", r.skipped);
    assert!(r.skipped.iter().any(|s| s.contains("merge")), "{:?}", r.skipped);
    let h = hd(&l.ph);
    assert!(!h.keys().any(|k| k.starts_with("apart:odd") || k.starts_with("keepall:odd")), "no mark line for that account");
    assert!(
        !h.keys().any(|k| k.starts_with("name:odd:")),
        "no name line for that account: {:?}",
        h.keys().filter(|k| k.starts_with("name:")).collect::<Vec<_>>()
    );
    assert!(h.keys().any(|k| k.starts_with("name:ada:")), "control: Ada's names have lines");
    let rows: i64 =
        l.ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM lookalike_dismissed WHERE user = 'odd:one'", [], |r| r.get(0))).unwrap();
    assert_eq!(rows, 2, "its rows stay in the index");
}

pub(super) fn one(ph: &Ph, s: &str) -> i64 {
    ph.with_db(|ix| ix.conn().query_row(s, [], |r| r.get(0))).unwrap()
}

/// Review r1 must 1: "Delete all face data… Everyone" keeps the `merges` rows but its reset line
/// clears their lines. Those merges are skipped and named; the move passes, and passes again.
#[tokio::test]
async fn decisions_s5a_merges_cleared_by_delete_everyone_are_skipped() {
    let l = library("s5a-reset", true).await;
    assert!(move_now(&l.ph).ok());
    let model: String = l.ph.with_db(|ix| ix.conn().query_row("SELECT model FROM faces LIMIT 1", [], |r| r.get(0))).unwrap();
    l.ph.with_db(|ix| crate::photos::forget::delete_faces(ix, &crate::photos::forget::Scope::Everyone, "boss", &model)).unwrap();
    assert!(one(&l.ph, "SELECT COUNT(*) FROM merges") > 0, "the merge record is still there");
    let r = move_now(&l.ph);
    assert!(r.ok(), "{}", r.text());
    assert!(r.skipped.iter().any(|s| s.contains("merge") && s.contains("cleared")), "{:?}", r.skipped);
    let again = move_now(&l.ph);
    assert!(again.ok() && again.written == 0, "{}", again.text());
}

/// Review r1 must 2 + cheap fix: a chosen picture whose face is gone waits on both sides (the move
/// passes, its line stays); one whose face is someone else's now is "no chosen picture" (null).
#[tokio::test]
async fn decisions_s5a_chosen_picture_gone_waits_and_someone_elses_is_none() {
    let l = library("s5a-cover", false).await;
    assert!(move_now(&l.ph).ok());
    let sx: String = l.ph.with_db(|ix| ix.conn().query_row("SELECT sid FROM person_sid WHERE person = ?1", [l.xan], |r| r.get(0))).unwrap();
    let key = format!("cover:ada:{sx}");
    let fk: String = l.ph.with_db(|ix| ix.conn().query_row("SELECT fk FROM faces WHERE id = ?1", [l.face], |r| r.get(0))).unwrap();
    assert_eq!(hd(&l.ph)[&key].v, json!(fk), "control: the line holds the chosen face");
    let other = one(&l.ph, &format!("SELECT id FROM faces WHERE person IS NOT NULL AND person != {} ORDER BY id LIMIT 1", l.xan));
    sql(&l.ph, &format!("UPDATE settings SET v = '{other}' WHERE k = 'cover:{}:ada'", l.xan));
    let r = move_now(&l.ph);
    assert!(r.ok(), "{}", r.text());
    assert_eq!(hd(&l.ph)[&key].v, json!(fk), "someone else's face now: the line is unchanged (an Undo can give it back)");
    assert!(r.skipped.iter().any(|s| s.contains("chosen picture") && s.contains("not this person's")), "{:?}", r.skipped);
    sql(&l.ph, &format!("UPDATE settings SET v = '{}' WHERE k = 'cover:{}:ada'", l.face, l.xan));
    assert!(move_now(&l.ph).ok());
    assert_eq!(hd(&l.ph)[&key].v, json!(fk));
    sql(&l.ph, &format!("DELETE FROM faces WHERE id = {}", l.face));
    let r = move_now(&l.ph);
    assert!(r.ok(), "{}", r.text());
    assert!(r.skipped.iter().any(|s| s.contains("chosen picture") && s.contains("not there now")), "{:?}", r.skipped);
    assert_eq!(hd(&l.ph)[&key].v, json!(fk), "a face missing for now is never a removal");
    let again = move_now(&l.ph);
    assert!(again.ok() && again.written == 0, "{}", again.text());
}

/// Cheap fix: the dry run refuses a copy with a non-empty `-wal` beside it (an immutable open
/// would ignore it and show a stale index). An empty one is fine.
#[tokio::test]
async fn decisions_s5a_dry_run_refuses_a_copy_with_a_wal() {
    let l = library("s5a-wal", false).await;
    let p = copy_of(&l.ph, "s5a-wal-copy");
    assert!(dry_run(&p).is_ok(), "control: no -wal");
    let wal = p.with_file_name("index-copy.sqlite-wal");
    std::fs::write(&wal, b"").unwrap();
    assert!(dry_run(&p).is_ok(), "an empty -wal is fine");
    std::fs::write(&wal, b"x").unwrap();
    let e = dry_run(&p).unwrap_err();
    assert!(e.contains("-wal"), "{e}");
}

/// T28: a crash after the export's commit (lines in the index, nothing done after): the next run
/// passes and adds none.
#[tokio::test]
async fn decisions_s5a_t28_crash_after_the_commit_next_run_adds_none() {
    let l = library("s5a-t28", true).await;
    let before = one(&l.ph, "SELECT COUNT(*) FROM decision_line");
    l.ph.with_db(|ix| {
        let tx = ix.conn().unchecked_transaction().unwrap();
        settle_all(&tx).unwrap();
        tx.commit().unwrap();
    });
    assert!(one(&l.ph, "SELECT COUNT(*) FROM decision_line") > before, "the export's commit wrote lines");
    let r = move_now(&l.ph);
    assert!(r.ok(), "{}", r.text());
    assert_eq!(r.written, 0, "{}", r.text());
}
