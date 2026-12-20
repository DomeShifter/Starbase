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

/// Card 390 S3a-t (review): a refusal from the filling Keep's own disk read (`keep_fill::live`,
/// after `verify_v3` passed) forgets the group's facts too. a.jpg is edited in place: the same
/// path, the same size and the same modified time (one clock tick), now recording no taken date
/// and no camera (`live` compares WHICH details a file records: M9). Padded after the picture's
/// end to the old size. Its photos row is not touched, so no trigger forgets anything (checked
/// before the Keep).
#[tokio::test]
async fn a_fill_refused_for_a_changed_picture_forgets_its_date_fact() {
    let app = dated("lk-facts-live").await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((fact(&app, A).is_some(), fact(&app, B).is_some()), (true, true), "setup: both stored");
    let full = app.store.full(A);
    let (size, when) = std::fs::metadata(&full).map(|m| (m.len(), m.modified().unwrap())).unwrap();
    let mut other = super::lookalike_fill_date_tests::saved_only(&jpeg(&halves(80, 60)), OLD_EXIF);
    assert!(other.len() as u64 <= size, "setup: no bigger than the old file");
    other.resize(size as usize, 0);
    std::fs::write(&full, other).unwrap();
    std::fs::File::options().write(true).open(&full).unwrap().set_modified(when).unwrap();
    assert_eq!((fact(&app, A).is_some(), fact(&app, B).is_some()), (true, true), "setup: the edit forgot nothing by itself");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (409, vec![]), "setup: Keep refused: {}", r.json);
    assert!(app.store.full(B).is_file(), "setup: b.jpg was binned by a refused Keep");
    assert_eq!((fact(&app, A), fact(&app, B)), (None, None), "the group refused by its disk read kept its facts");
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
///
/// Card 390 S3a-t (review): the pins are a HISTORY, newest first, and the first one is today's
/// (`READER`, hash). A new hash goes in as a new FIRST entry with a new, higher `READER`; an entry
/// is never edited. So a re-pin that keeps `READER` (a new hash under the same number) fails.
const PINS: &[(i64, &str)] = &[(1, "47c10ed88fd9ccb54e8ac7909aa80c0e57cd703b683f63a96d5853308a5d6099")];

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
    for w in PINS.windows(2) {
        assert!(w[0].0 > w[1].0, "a new hash {} came without a new, higher READER (still {}): raise date_facts::READER", w[0].1, w[1].0);
    }
    let hashes: std::collections::HashSet<&str> = PINS.iter().map(|p| p.1).collect();
    assert_eq!(hashes.len(), PINS.len(), "a hash is pinned twice: {PINS:?}");
    assert_eq!(
        PINS.first().copied(),
        Some((READER, hash.as_str())),
        "the date code changed: raise date_facts::READER and add (READER, the new hash) as the FIRST pin"
    );
}

/// The whole Look-alikes answer as text, the build's own clock fields blanked (nothing else).
pub(super) async fn whole(app: &Shared) -> String {
    fn blank(v: &mut Value) {
        match v {
            Value::Object(m) => m.iter_mut().for_each(|(k, x)| if ["built", "saved"].contains(&k.as_str()) { *x = json!("-") } else { blank(x) }),
            Value::Array(a) => a.iter_mut().for_each(blank),
            Value::String(s) if s.len() == 20 && s.ends_with('Z') && s.as_bytes()[10] == b'T' => *s = "-".into(),
            _ => {}
        }
    }
    let mut g = super::lookalike_v3_tests::checked_lookalikes(app, "ada", "/api/photos/lookalikes").await;
    assert_eq!(g.status, 200, "{}", g.json);
    blank(&mut g.json);
    g.json.to_string()
}

/// Card 390 S3a-t (review): requirement 5 on the WHOLE answer of a scene with dated pictures,
/// byte for byte (the fixture scenes have no dated rows, and the test above compares only the
/// copies' v3 and version): an empty table, the table the last build filled (answered without a
/// read), and facts for the same paths with another size, time or reader number, each holding
/// a date no picture records (all ignored: read again).
#[tokio::test]
async fn the_whole_dated_answer_is_the_same_byte_for_byte_whatever_facts_are_stored() {
    let app = dated("lk-facts-whole").await;
    let wrong = "real = '1999-09-09T09:09:09', any = '1999-09-09T09:09:09'";
    let mut seen: Vec<(&str, String)> = Vec::new();
    for (state, change) in [
        ("empty", ""),
        ("full", ""),
        ("size", "size = size + 1"),
        ("time", "mtime_ns = mtime_ns + 7"),
        ("older reader", "reader = reader - 1"),
        ("newer reader", "reader = reader + 1"),
    ] {
        if change.is_empty() {
            facts_state(&app, state);
        } else {
            let n = sql(&app, |c| c.execute(&format!("UPDATE date_facts SET {change}, {wrong}"), []).unwrap());
            assert_eq!(n, 2, "{state}: setup: both facts changed");
            super::library::drop_kept(&service(&app.store).unwrap());
            super::lookalike_cache::changed(&app.store.root);
        }
        let r = reads(&app);
        let text = whole(&app).await;
        assert_eq!(reads(&app) == r, state == "full", "{state}: read only when the facts can't answer");
        assert!(text.contains(super::lookalike_giver_tests::OLD), "{state}: setup: a dated answer: {text}");
        assert_eq!(count(&app), 2, "{state}: both facts stored after the build");
        seen.push((state, text));
    }
    for (state, text) in &seen[1..] {
        assert_eq!(text, &seen[0].1, "{state}: the whole answer changed with the stored facts");
    }
}

/// Card 390 S3a-t (review): the INSERT trigger. A fact left for a path with no photos row (a
/// row deleted while a build stored it) is forgotten when a row is added at that path, whoever
/// adds it. Control: another path's fact stays.
#[test]
fn a_new_photos_row_forgets_an_old_fact_at_its_path() {
    let ix = Index::open(&tmp("datefacts-insert").join("photos.db")).unwrap();
    let c = ix.conn();
    for p in ["f/a.jpg", "f/b.jpg"] {
        c.execute("INSERT INTO date_facts(path, size, mtime_ns, reader) VALUES (?1, 1, 1, ?2)", rusqlite::params![p, READER]).unwrap();
    }
    let n = |p: &str| c.query_row("SELECT COUNT(*) FROM date_facts WHERE path = ?1", [p], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!((n("f/a.jpg"), n("f/b.jpg")), (1, 1), "setup: both facts");
    c.execute("INSERT INTO photos(path, folder, name, size, mtime_ns, media, state) VALUES ('f/a.jpg', 'f', 'a.jpg', 1, 1, 'image', 0)", []).unwrap();
    assert_eq!((n("f/a.jpg"), n("f/b.jpg")), (0, 1), "the new row's path kept its old fact (or the other path lost its)");
}

/// Card 390 S3a-t (review): the sweep on open. Facts whose photos row is gone go when the index
/// is opened again; a fact whose row is there stays (control).
#[test]
fn opening_the_index_sweeps_facts_without_a_row() {
    let path = tmp("datefacts-sweep").join("photos.db");
    let ix = Index::open(&path).unwrap();
    ix.conn()
        .execute("INSERT INTO photos(path, folder, name, size, mtime_ns, media, state) VALUES ('f/a.jpg', 'f', 'a.jpg', 1, 1, 'image', 0)", [])
        .unwrap();
    for p in ["f/a.jpg", "f/gone.jpg"] {
        ix.conn().execute("INSERT INTO date_facts(path, size, mtime_ns, reader) VALUES (?1, 1, 1, ?2)", rusqlite::params![p, READER]).unwrap();
    }
    let all = |ix: &Index| -> Vec<String> {
        let mut st = ix.conn().prepare("SELECT path FROM date_facts ORDER BY path").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    };
    assert_eq!(all(&ix), ["f/a.jpg", "f/gone.jpg"], "setup: a fact without a row, kept until the next open");
    drop(ix);
    let ix = Index::open(&path).unwrap();
    assert_eq!(all(&ix), ["f/a.jpg"], "the open did not sweep the fact without a row (or swept the one with a row)");
}

/// Card 390 S3a-t (review): the facts table can't be written (every write refused). The build
/// still answers with the dates, stores nothing, and the stage line counts 0 written; a second
/// build after a restart reads both pictures again. Control: the same 8-file scene stores 6 when
/// the table can be written (`only_reads_that_worked_are_stored_and_the_stage_line_counts_them`).
#[tokio::test]
async fn the_build_survives_an_unwritable_facts_table() {
    let app = dated("lk-facts-unwritable").await;
    let no = "CREATE TRIGGER s390e_no_insert BEFORE INSERT ON date_facts BEGIN SELECT RAISE(ABORT, 'facts not writable'); END;
        CREATE TRIGGER s390e_no_update BEFORE UPDATE ON date_facts BEGIN SELECT RAISE(ABORT, 'facts not writable'); END;";
    sql(&app, |c| c.execute_batch(no).unwrap());
    let refused = sql(&app, |c| c.execute("INSERT INTO date_facts(path, size, mtime_ns, reader) VALUES ('x', 1, 1, 1)", []).is_err());
    assert!(refused, "setup: the table refuses writes");
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let date = p["a.jpg"]["v3"]["details"]["date"].as_str().unwrap_or_default().to_string();
    assert!(date.starts_with(super::lookalike_giver_tests::OLD), "the build answered with the date: {date} {g}");
    let first = reads(&app);
    assert!(first.0 >= 1 && first.1 >= 1, "setup: the build read both: {first:?}");
    assert_eq!(count(&app), 0, "a fact was stored in a table that refuses writes");
    restart(&app);
    fresh(&app, "ada", "a.jpg").await;
    assert_eq!(reads(&app), (first.0 + 1, first.1 + 1), "the second build did not read both again");
    let rows = set(&app, "c", 8);
    let (_, s) = saved_only_all_lanes(&app, rows, 8).await;
    let line = format!("{} ", s.line());
    for f in ["E_hits=0", "E_stored_new=0", "E_misses=7", "E_fail=1"] {
        assert!(line.contains(&format!(" {f} ")), "{f} missing: {line}");
    }
    assert_eq!(count(&app), 0, "the stage stored a fact: {line}");
}
