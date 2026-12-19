//! Card 390 S3a: each picture's DATE fact (what `real_taken` worked out from the picture's own
//! bytes) is kept in the photos index, so a Look-alikes build after a restart or a deploy reads
//! no picture it read before. Counted by reads, never by time.

use super::date_facts::READER;
use super::index::{Index, SCHEMA};
use super::lookalike_date_lanes_tests::set;
use super::lookalike_fill_date_tests::{A, B, OLD_EXIF, taken, two};
use super::lookalike_fill_tests::{id, keep_fill};
use super::lookalike_giver_tests::fresh;
use super::lookalike_keep_moves_tests::{EXIF, binned, set_side};
use super::real_taken::saved_only_all_lanes;
use super::*;
use crate::Shared;

/// How often each of a.jpg and b.jpg was read for its date.
fn reads(app: &Shared) -> (usize, usize) {
    (super::real_taken::reads(&app.store.root, A), super::real_taken::reads(&app.store.root, B))
}

/// A restart: nothing held in memory stays (the dates, the kept Look-alikes answer).
fn restart(app: &Shared) {
    super::real_taken::restart();
    super::library::drop_kept(&service(&app.store).unwrap());
}

/// Both copies record a real taken date, so both are read for it.
pub(super) async fn dated(what: &str) -> Shared {
    two(what, taken(&jpeg(&halves(80, 60)), OLD_EXIF), taken(&jpeg(&halves(72, 54)), OLD_EXIF)).await
}

fn sql<T>(app: &Shared, f: impl FnOnce(&rusqlite::Connection) -> T) -> T {
    service(&app.store).unwrap().with_db(|ix| f(ix.conn()))
}

fn count(app: &Shared) -> i64 {
    sql(app, |c| c.query_row("SELECT COUNT(*) FROM date_facts", [], |r| r.get(0)).unwrap())
}

/// The stored fact of `path`: (size, time, reader).
fn fact(app: &Shared, path: &str) -> Option<(i64, i64, i64)> {
    sql(app, |c| c.query_row("SELECT size, mtime_ns, reader FROM date_facts WHERE path = ?1", [path], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).ok())
}

/// The photos row's (size, time) of `path`.
fn row(app: &Shared, path: &str) -> (i64, i64) {
    sql(app, |c| c.query_row("SELECT size, mtime_ns FROM photos WHERE path = ?1", [path], |r| Ok((r.get(0)?, r.get(1)?))).unwrap())
}

/// Puts the stored facts in one of the three states the same answer is checked under: `empty`,
/// `full` (as the last build left them: asserted not empty, so only for scenes with dated
/// pictures) or `other` (every fact, and one for every picture of the index that has none, for
/// another size and time with a real date in it, so all are ignored).
pub(super) fn facts_state(app: &Shared, state: &str) {
    match state {
        "empty" => drop(sql(app, |c| c.execute("DELETE FROM date_facts", []).unwrap())),
        "full" => assert!(count(app) > 0, "setup: the last build stored facts"),
        "other" => {
            sql(app, |c| {
                c.execute("UPDATE date_facts SET size = size + 1, mtime_ns = mtime_ns + 7", []).unwrap();
                let q = "INSERT OR IGNORE INTO date_facts(path, size, mtime_ns, reader, real, any)
                    SELECT path, size + 1, mtime_ns + 7, ?1, '1999-09-09T09:09:09', '1999-09-09T09:09:09' FROM photos";
                c.execute(q, [READER]).unwrap();
            });
            assert!(count(app) > 0, "setup: facts for other sizes and times");
        }
        _ => unreachable!("{state}"),
    }
    super::library::drop_kept(&service(&app.store).unwrap());
    super::lookalike_cache::changed(&app.store.root);
}

/// The goal of the slice: after a restart the second build reads no picture (the live log's
/// `E_misses=0`). Positive control: the first build read both.
#[tokio::test]
async fn after_a_restart_the_second_build_reads_no_picture() {
    let app = dated("lk-facts-restart").await;
    let (g, _) = fresh(&app, "ada", "a.jpg").await;
    let first = reads(&app);
    assert!(first.0 >= 1 && first.1 >= 1, "setup: the first build read both pictures: {first:?} {g}");
    restart(&app);
    let (g, _) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(reads(&app), first, "the second build after a restart read a picture again: {g}");
}

/// Requirement 5 on dated pictures (the fixture scenes' rows hold no date, so their builds store
/// no fact): both copies' whole page values are the same with an empty table, the table the
/// first build filled (answered without a read) and facts for other sizes and times only.
#[tokio::test]
async fn the_answer_is_the_same_with_empty_full_and_other_facts() {
    let app = dated("lk-facts-same").await;
    let page = |p: &std::collections::HashMap<String, serde_json::Value>| {
        serde_json::json!([p["a.jpg"]["v3"], p["b.jpg"]["v3"], p["a.jpg"]["version"], p["b.jpg"]["version"]])
    };
    let mut seen = Vec::new();
    for state in ["empty", "full", "other"] {
        facts_state(&app, state);
        let r = reads(&app);
        let (_, p) = fresh(&app, "ada", "a.jpg").await;
        assert_eq!(reads(&app) == r, state == "full", "{state}: read only when the facts can't answer");
        assert!(!p["a.jpg"]["v3"]["details"]["date"].is_null(), "{state}: setup: a dated page");
        seen.push(page(&p));
    }
    assert_eq!((&seen[1], &seen[2]), (&seen[0], &seen[0]), "the answer changed with the stored facts");
}

/// Review SHOULD 4: storing facts after a build does not move the Look-alikes counter, so the
/// answer just made is not thrown away by its own facts (a loop of builds).
#[tokio::test]
async fn writing_facts_does_not_move_looks() {
    let app = dated("lk-facts-looks").await;
    let looks = || service(&app.store).unwrap().with_db(|ix| ix.journal().looks());
    assert_eq!(count(&app), 0, "setup: nothing stored yet");
    let before = looks();
    fresh(&app, "ada", "a.jpg").await;
    assert_eq!(count(&app), 2, "the build stored both facts");
    assert_eq!(looks(), before, "storing the facts moved the Look-alikes counter");
}

/// The key: a fact read with another time, another size or an older reader number is not used:
/// the picture is read again and its fact replaced (now the row's, today's reader). The other
/// picture's fact is used (not read again).
#[tokio::test]
async fn a_fact_for_another_time_size_or_reader_is_read_again_and_replaced() {
    let app = dated("lk-facts-key").await;
    fresh(&app, "ada", "a.jpg").await;
    let (r, b0) = (row(&app, A), reads(&app).1);
    for (what, change) in [
        ("time", "UPDATE date_facts SET mtime_ns = mtime_ns + 1 WHERE path = ?1"),
        ("size", "UPDATE date_facts SET size = size + 1 WHERE path = ?1"),
        ("reader", "UPDATE date_facts SET reader = reader - 1 WHERE path = ?1"),
    ] {
        assert_eq!(sql(&app, |c| c.execute(change, [A]).unwrap()), 1, "{what}: setup");
        assert_ne!(fact(&app, A), Some((r.0, r.1, READER)), "{what}: setup");
        let a0 = reads(&app).0;
        restart(&app);
        fresh(&app, "ada", "a.jpg").await;
        assert_eq!(reads(&app), (a0 + 1, b0), "{what}: a.jpg read again, b.jpg not");
        assert_eq!(fact(&app, A), Some((r.0, r.1, READER)), "{what}: the fact replaced");
    }
}

/// Review MUST 6: the triggers on `photos` delete a picture's fact when its row is deleted,
/// moved, or given another size or time, whoever writes it. Control: a write that changes none
/// of those (its date) keeps the fact.
#[tokio::test]
async fn the_triggers_forget_facts_on_every_row_change() {
    let app = dated("lk-facts-triggers").await;
    let put = |p: &str| {
        let q = "INSERT OR REPLACE INTO date_facts(path, size, mtime_ns, reader) SELECT path, size, mtime_ns, ?2 FROM photos WHERE path = ?1";
        assert_eq!(sql(&app, |c| c.execute(q, rusqlite::params![p, READER]).unwrap()), 1, "setup: a fact for {p}");
    };
    put(A);
    sql(&app, |c| c.execute("UPDATE photos SET taken = '2001-01-01T00:00:00' WHERE path = ?1", [A]).unwrap());
    assert!(fact(&app, A).is_some(), "control: a date change keeps the fact");
    for (what, q) in [
        ("size", "UPDATE photos SET size = size + 1 WHERE path = ?1"),
        ("time", "UPDATE photos SET mtime_ns = mtime_ns + 1 WHERE path = ?1"),
        ("path", "UPDATE photos SET path = path || '.moved' WHERE path = ?1"),
        ("delete", "DELETE FROM photos WHERE path = ?1"),
    ] {
        let p = if what == "delete" { B } else { A };
        put(p);
        assert_eq!(sql(&app, |c| c.execute(q, [p]).unwrap()), 1, "{what}: setup");
        assert_eq!(fact(&app, p), None, "{what}: the fact stayed");
        if what == "path" {
            sql(&app, |c| c.execute("UPDATE photos SET path = ?1 WHERE path = ?1 || '.moved'", [A]).unwrap());
        }
    }
}

/// Review MUST 2: a refused Keep forgets the stored facts of the group's pictures, so a wrong
/// fact can never refuse the group for ever. b.jpg's details file changes after the page: 409.
#[tokio::test]
async fn a_refused_keep_forgets_the_groups_facts() {
    let app = dated("lk-facts-refused").await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((fact(&app, A).is_some(), fact(&app, B).is_some()), (true, true), "setup: both stored");
    set_side(&app, B, &[(EXIF, "exif", "DateTimeOriginal", "2011:11:11 11:11:11")]);
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (409, vec![]), "setup: Keep refused: {}", r.json);
    assert_eq!((fact(&app, A), fact(&app, B)), (None, None), "the refused group's facts stayed");
}

/// Only reads that worked are stored, and only of rows with a date. 8 files: 3 real dates, 3 long
/// reads, 1 without a date (not read), 1 gone (unreadable). The stage line counts it; a second
/// run (a restart between) answers 6 from the stored facts and reads only the gone one.
#[tokio::test]
async fn only_reads_that_worked_are_stored_and_the_stage_line_counts_them() {
    let app = dated("lk-facts-line").await;
    let rows = set(&app, "c", 8);
    let (_, s) = saved_only_all_lanes(&app, rows.clone(), 8).await;
    let line = format!("{} ", s.line());
    for f in ["E_hits=0", "E_stored=0", "E_stored_new=6", "E_stale=0", "E_misses=7", "E_fail=1"] {
        assert!(line.contains(&format!(" {f} ")), "{f} missing: {line}");
    }
    let stored: Vec<bool> = rows.iter().map(|r| fact(&app, &r.path).is_some()).collect();
    assert_eq!(stored, [true, true, true, false, true, false, true, true], "c3 has no date, c5 is gone: {line}");
    restart(&app);
    let (_, s) = saved_only_all_lanes(&app, rows, 8).await;
    let line = format!("{} ", s.line());
    for f in ["E_hits=6", "E_stored=6", "E_stored_new=0", "E_stale=0", "E_misses=1", "E_fail=1"] {
        assert!(line.contains(&format!(" {f} ")), "second run, {f} missing: {line}");
    }
}

/// Review MUST 1: not a schema step. The file keeps the version an older build knows; dropping
/// the table by hand only costs a re-read: the next open makes it again, and photos writes (which
/// run the triggers) work.
#[test]
fn the_facts_table_is_not_a_schema_step_and_comes_back_when_missing() {
    let path = tmp("datefacts").join("photos.db");
    let ix = Index::open(&path).unwrap();
    let v = |ix: &Index| ix.conn().query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0)).unwrap();
    let has = |ix: &Index| {
        ix.conn().query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'date_facts'", [], |r| r.get::<_, i64>(0)).unwrap()
    };
    assert_eq!((v(&ix), has(&ix)), (SCHEMA, 1), "no schema bump, the table is there");
    ix.conn().execute_batch("DROP TABLE date_facts").unwrap();
    drop(ix);
    let ix = Index::open(&path).unwrap();
    assert_eq!((v(&ix), has(&ix)), (SCHEMA, 1), "made again on open");
    ix.conn()
        .execute("INSERT INTO photos(path, folder, name, size, mtime_ns, media, state) VALUES ('f/a.jpg', 'f', 'a.jpg', 1, 1, 'image', 0)", [])
        .unwrap();
    assert_eq!(ix.conn().execute("UPDATE photos SET size = 2 WHERE path = 'f/a.jpg'", []).unwrap(), 1, "photos writes run the triggers");
}

/// The part of `src` from `start` up to and including `end`.
fn piece<'a>(src: &'a str, start: &str, end: &str) -> &'a str {
    let i = src.find(start).unwrap_or_else(|| panic!("{start} is gone: change this guard with READER"));
    let j = src[i..].find(end).unwrap_or_else(|| panic!("the end of {start}")) + i + end.len();
    &src[i..j]
}

/// Review MUST 3 (b): a stored date fact must not outlive a change to the code that made it. The
/// code that works out a date from a picture's bytes, and the EXIF crate's version, are pinned
/// by a hash: change any of it and this fails until `date_facts::READER` is raised (and the new
/// hash pinned here), so every old fact is read again.
#[test]
fn the_reader_number_moves_with_the_date_code() {
    let rt = include_str!("real_taken.rs");
    let de = include_str!("decode.rs");
    let km = include_str!("keep_merge.rs");
    let lock = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock"));
    let fns = "\n}\n";
    let parts = [
        piece(rt, "const HEAD", "\n"),
        piece(rt, "fn whole_jpeg_header(", fns),
        piece(rt, "fn first_part_tells(", fns),
        piece(rt, "fn own_of(", fns),
        piece(rt, "fn read(st: &Store", fns),
        piece(de, "pub fn exif_meta(", fns),
        piece(de, "pub fn exif_meta_real(", fns),
        piece(de, "fn exif_meta_with(", fns),
        piece(km, "pub(super) const MAX_READ", "\n"),
        piece(lock, "name = \"kamadak-exif\"", "\n\n"),
    ];
    use sha2::{Digest, Sha256};
    let hash = hex::encode(Sha256::digest(parts.join("\n--\n").as_bytes()));
    assert_eq!(
        (READER, hash.as_str()),
        (1, "47c10ed88fd9ccb54e8ac7909aa80c0e57cd703b683f63a96d5853308a5d6099"),
        "the date code changed: raise date_facts::READER and pin the new hash"
    );
}
