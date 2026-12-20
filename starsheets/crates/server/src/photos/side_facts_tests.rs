//! Card 390 S3b: each picture's details file (sidecar) is kept in the photos index as BYTES (at
//! most 16 KB), keyed by the details-file stat its photos row records, so a Look-alikes build
//! after the first (also after a restart) reads no details file it read before. What a build
//! concludes from them is worked out from the bytes on every build. Counted by reads, never time.

use sha2::{Digest, Sha256};

use super::date_facts_tests::{dated, whole};
use super::index::{Index, SCHEMA};
use super::lookalike_fill_date_tests::{A, B};
use super::lookalike_fill_tests::{id, keep_fill};
use super::lookalike_giver_tests::fresh;
use super::lookalike_keep_moves_tests::{EXIF, binned, set_side};
use super::*;
use crate::Shared;

const XMP: &str = "http://ns.adobe.com/xap/1.0/";

fn sql<T>(app: &Shared, f: impl FnOnce(&rusqlite::Connection) -> T) -> T {
    service(&app.store).unwrap().with_db(|ix| f(ix.conn()))
}

/// A restart: nothing held in memory stays (the dates, the kept Look-alikes answer).
fn restart(app: &Shared) {
    super::real_taken::restart();
    super::library::drop_kept(&service(&app.store).unwrap());
    super::lookalike_cache::changed(&app.store.root);
}

/// How often the details files of a.jpg and b.jpg were read from the disk.
fn reads(app: &Shared) -> (usize, usize) {
    (super::edits::details_reads(&app.store.root, A), super::edits::details_reads(&app.store.root, B))
}

fn count(app: &Shared) -> i64 {
    sql(app, |c| c.query_row("SELECT COUNT(*) FROM side_facts", [], |r| r.get(0)).unwrap())
}

/// The kept copy of `path`: (its key, its bytes).
type Kept = (Option<String>, Option<Vec<u8>>);
fn kept(app: &Shared, path: &str) -> Option<Kept> {
    sql(app, |c| c.query_row("SELECT side, bytes FROM side_facts WHERE path = ?1", [path], |r| Ok((r.get(0)?, r.get(1)?))).ok())
}

/// The photos row's details-file key of `path`.
fn side(app: &Shared, path: &str) -> Option<String> {
    sql(app, |c| c.query_row("SELECT side FROM photos WHERE path = ?1", [path], |r| r.get(0)).unwrap())
}

fn sha(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}

/// What the index's walk records: each row's details-file stat as it is on disk now (none for
/// no file, or a link: never followed).
pub(super) fn index_sides(app: &Shared) {
    let paths: Vec<String> = sql(app, |c| {
        let mut st = c.prepare("SELECT path FROM photos").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    });
    for p in paths {
        let m = std::fs::symlink_metadata(app.store.full(&format!("{p}.xmp"))).ok().filter(|m| m.is_file());
        let s = m.map(|m| sidecar::stat_of(&m));
        sql(app, |c| c.execute("UPDATE photos SET side = ?2 WHERE path = ?1", rusqlite::params![p, s]).unwrap());
    }
}

/// A details file that would change the answer if it were used: a rating and a taken date.
fn rated_xmp() -> Vec<u8> {
    let set = [(XMP, "xmp", "Rating", "5"), (EXIF, "exif", "DateTimeOriginal", "1999:09:09 09:09:09")];
    let set: Vec<sidecar::SetProp> =
        set.iter().map(|(ns, prefix, name, v)| sidecar::SetProp { ns, prefix, name, value: Some(v.to_string()) }).collect();
    let sidecar::Merged::Write(b) = sidecar::set_simple(None, &set).unwrap() else { panic!("no sidecar") };
    b
}

/// Puts the kept details files in one of three states: `empty`, `full` (as the last build left
/// them: asserted not empty) or `other` (every kept one, and one for every picture of the index
/// that has none, under another key, holding a rated and dated details file: all ignored).
pub(super) fn sides_state(app: &Shared, state: &str) {
    match state {
        "empty" => drop(sql(app, |c| c.execute("DELETE FROM side_facts", []).unwrap())),
        "full" => assert!(count(app) > 0, "setup: the last build kept details files"),
        "other" => {
            let b = rated_xmp();
            sql(app, |c| {
                c.execute("UPDATE side_facts SET side = COALESCE(side, '0-0') || '9', bytes = ?1, sha = ?2", rusqlite::params![b, sha(&b)]).unwrap();
                let q = "INSERT OR IGNORE INTO side_facts(path, side, bytes, sha) SELECT path, COALESCE(side, '0-0') || '9', ?1, ?2 FROM photos";
                c.execute(q, rusqlite::params![b, sha(&b)]).unwrap();
            });
            assert!(count(app) > 0, "setup: kept copies under other keys");
        }
        _ => unreachable!("{state}"),
    }
    super::library::drop_kept(&service(&app.store).unwrap());
    super::lookalike_cache::changed(&app.store.root);
}

/// Both dated copies with a details file of their own, recorded in their rows.
async fn sided(what: &str) -> Shared {
    let app = dated(what).await;
    set_side(&app, A, &[(XMP, "xmp", "Label", "aaaa")]);
    set_side(&app, B, &[(XMP, "xmp", "Label", "bbbb")]);
    index_sides(&app);
    assert!(side(&app, A).is_some() && side(&app, B).is_some(), "setup: both rows record a details file");
    app
}

/// The goal of the slice: after a restart the second build reads no details file (the live
/// log's `G_misses=0`). Positive control: the first build read both and kept their bytes.
#[tokio::test]
async fn after_a_restart_the_second_build_reads_no_details_file() {
    let app = sided("s390g-restart").await;
    let (g, _) = fresh(&app, "ada", "a.jpg").await;
    let first = reads(&app);
    assert!(first.0 >= 1 && first.1 >= 1, "setup: the first build read both details files: {first:?} {g}");
    let disk = std::fs::read(app.store.full(&format!("{A}.xmp"))).unwrap();
    assert_eq!(kept(&app, A), Some((side(&app, A), Some(disk))), "a.jpg's details file kept as its bytes, under its row's key");
    assert_eq!(count(&app), 2, "both kept");
    restart(&app);
    let (g, _) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(reads(&app), first, "the second build after a restart read a details file again: {g}");
}

/// Review SHOULD 2: a picture with no details file (its row records none) is kept as "none" and
/// is a hit too (a NULL key matches a NULL key).
#[tokio::test]
async fn a_picture_without_a_details_file_is_not_read_again() {
    let app = dated("s390g-none").await;
    assert_eq!((side(&app, A), side(&app, B)), (None, None), "setup: no details files");
    fresh(&app, "ada", "a.jpg").await;
    let first = reads(&app);
    assert!(first.0 >= 1 && first.1 >= 1, "setup: the first build looked for both: {first:?}");
    assert_eq!(kept(&app, A), Some((None, None)), "'none' kept");
    restart(&app);
    fresh(&app, "ada", "a.jpg").await;
    assert_eq!(reads(&app), first, "a picture without a details file was looked at again");
}

/// Requirement: the whole answer, byte for byte, with no kept copies, the copies the last build
/// kept (answered without a read) and copies for other keys holding a rated and dated details
/// file (all ignored: read again).
#[tokio::test]
async fn the_whole_answer_is_the_same_byte_for_byte_whatever_details_files_are_kept() {
    let app = sided("s390g-whole").await;
    let mut seen: Vec<(&str, String)> = Vec::new();
    for state in ["empty", "full", "other", "full"] {
        sides_state(&app, state);
        let r = reads(&app);
        let text = whole(&app).await;
        assert_eq!(reads(&app) == r, state == "full", "{state}: read only when the kept copies can't answer");
        assert_eq!(count(&app), 2, "{state}: both kept after the build");
        seen.push((state, text));
    }
    for (state, text) in &seen[1..] {
        assert_eq!(text, &seen[0].1, "{state}: the whole answer changed with the kept details files");
    }
}

/// Review MUST 3a: nothing worked out is kept, only the bytes; each build works the facts out of
/// them with today's code. Kept bytes replaced (same key, a matching SHA) by a rated details
/// file: the next build holds b.jpg as rated WITHOUT reading it. A kept copy whose bytes do not
/// give its SHA is not used: read live.
#[tokio::test]
async fn facts_are_worked_out_from_the_kept_bytes_on_every_build() {
    let app = sided("s390g-bytes").await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    // The copy's version says why it stays: "stay.rated" for a rated details file.
    let stay = |p: &std::collections::HashMap<String, serde_json::Value>| p["b.jpg"]["version"]["stay"].clone();
    let rated = serde_json::json!("stay.rated");
    assert_ne!(stay(&p), rated, "setup: b.jpg is not rated: {g}");
    let b = rated_xmp();
    assert_eq!(sql(&app, |c| c.execute("UPDATE side_facts SET bytes = ?2, sha = ?3 WHERE path = ?1", rusqlite::params![B, b, sha(&b)]).unwrap()), 1);
    let r = reads(&app);
    restart(&app);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(reads(&app), r, "setup: answered from the kept bytes");
    assert_eq!(stay(&p), rated, "the hold was not worked out from the kept bytes: {g}");
    sql(&app, |c| c.execute("UPDATE side_facts SET sha = 'x' WHERE path = ?1", [B]).unwrap());
    restart(&app);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(reads(&app), (r.0, r.1 + 1), "a kept copy that does not give its SHA was used");
    assert_ne!(stay(&p), rated, "the live read was not used: {g}");
}

/// The key: a kept copy under another time, another size or "none" is not used: the file is
/// read again and its copy replaced (now under the row's key). The other picture's is used.
#[tokio::test]
async fn a_kept_copy_for_another_key_is_read_again_and_replaced() {
    let app = sided("s390g-key").await;
    fresh(&app, "ada", "a.jpg").await;
    let row = side(&app, A).unwrap();
    let (size, time) = row.split_once('-').unwrap();
    let time: i64 = time.parse().unwrap();
    let size: u64 = size.parse().unwrap();
    for (what, other) in [("time", Some(format!("{size}-{}", time + 1))), ("size", Some(format!("{}-{time}", size + 1))), ("none", None)] {
        assert_eq!(sql(&app, |c| c.execute("UPDATE side_facts SET side = ?2 WHERE path = ?1", rusqlite::params![A, other]).unwrap()), 1, "{what}");
        let (a0, b0) = reads(&app);
        restart(&app);
        fresh(&app, "ada", "a.jpg").await;
        assert_eq!(reads(&app), (a0 + 1, b0), "{what}: a.jpg read again, b.jpg not");
        assert_eq!(kept(&app, A).map(|k| k.0), Some(Some(row.clone())), "{what}: the copy replaced under the row's key");
    }
}

/// Review SHOULD 1: a details file whose stat differs from its row's (changed on disk, the walk
/// has not seen it yet) is used for this build but never kept: the next build reads it again.
#[tokio::test]
async fn a_details_file_that_differs_from_its_row_is_not_kept() {
    let app = sided("s390g-differs").await;
    set_side(&app, A, &[(XMP, "xmp", "Label", "a longer label")]);
    fresh(&app, "ada", "a.jpg").await;
    assert_eq!((kept(&app, A).is_some(), kept(&app, B).is_some()), (false, true), "only the details file the row describes was kept");
    let (a0, b0) = reads(&app);
    restart(&app);
    fresh(&app, "ada", "a.jpg").await;
    assert_eq!(reads(&app), (a0 + 1, b0), "a.jpg read again, b.jpg answered from its kept copy");
}

/// A details file over 16 KB is never kept: read live on every build (`G_live`).
#[tokio::test]
async fn a_big_details_file_is_read_on_every_build() {
    let app = dated("s390g-big").await;
    let long = "x".repeat(20 << 10);
    set_side(&app, A, &[(XMP, "xmp", "Label", long.as_str())]);
    index_sides(&app);
    fresh(&app, "ada", "a.jpg").await;
    assert_eq!((kept(&app, A).is_some(), kept(&app, B).is_some()), (false, true), "the big one kept (or the small 'none' not)");
    let (a0, b0) = reads(&app);
    restart(&app);
    fresh(&app, "ada", "a.jpg").await;
    assert_eq!(reads(&app), (a0 + 1, b0), "the big details file not read again, or the kept one was");
}

/// Review MUST 6: the triggers on `photos` forget a kept copy when its row is deleted, moved or
/// records another details file, whoever writes it. Control: a change of the picture's own size
/// or date keeps it (the details file did not change).
#[tokio::test]
async fn the_triggers_forget_kept_copies_on_every_row_change() {
    let app = sided("s390g-triggers").await;
    let put = |p: &str| {
        let q = "INSERT OR REPLACE INTO side_facts(path, side) SELECT path, side FROM photos WHERE path = ?1";
        assert_eq!(sql(&app, |c| c.execute(q, [p]).unwrap()), 1, "setup: a kept copy of {p}");
    };
    put(A);
    sql(&app, |c| c.execute("UPDATE photos SET size = size + 1, taken = '2001-01-01T00:00:00' WHERE path = ?1", [A]).unwrap());
    assert!(kept(&app, A).is_some(), "control: a change of the picture itself keeps its details file's copy");
    for (what, q) in [
        ("side", "UPDATE photos SET side = side || '1' WHERE path = ?1"),
        ("no side", "UPDATE photos SET side = NULL WHERE path = ?1"),
        ("path", "UPDATE photos SET path = path || '.moved' WHERE path = ?1"),
        ("delete", "DELETE FROM photos WHERE path = ?1"),
    ] {
        let p = if what == "delete" { B } else { A };
        put(p);
        assert_eq!(sql(&app, |c| c.execute(q, [p]).unwrap()), 1, "{what}: setup");
        assert_eq!(kept(&app, p), None, "{what}: the kept copy stayed");
        if what == "path" {
            sql(&app, |c| c.execute("UPDATE photos SET path = ?1 WHERE path = ?1 || '.moved'", [A]).unwrap());
        }
    }
}

/// Review MUST 1: not a schema step; dropped by hand it comes back on the next open; the open
/// sweeps copies without a photos row; a new row forgets an old copy at its path.
#[test]
fn the_table_is_not_a_schema_step_comes_back_and_forgets_old_paths() {
    let path = tmp("sidefacts").join("photos.db");
    let ix = Index::open(&path).unwrap();
    let v = |ix: &Index| ix.conn().query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0)).unwrap();
    let has = |ix: &Index| {
        ix.conn().query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'side_facts'", [], |r| r.get::<_, i64>(0)).unwrap()
    };
    assert_eq!((v(&ix), has(&ix)), (SCHEMA, 1), "no schema bump, the table is there");
    ix.conn().execute_batch("DROP TABLE side_facts").unwrap();
    drop(ix);
    let ix = Index::open(&path).unwrap();
    assert_eq!((v(&ix), has(&ix)), (SCHEMA, 1), "made again on open");
    let add = |ix: &Index, p: &str| {
        let n = p.rsplit('/').next().unwrap();
        ix.conn()
            .execute("INSERT INTO photos(path, folder, name, size, mtime_ns, media, state) VALUES (?1, 'f', ?2, 1, 1, 'image', 0)", [p, n])
            .unwrap();
    };
    add(&ix, "f/a.jpg");
    for p in ["f/a.jpg", "f/gone.jpg", "f/new.jpg"] {
        ix.conn().execute("INSERT INTO side_facts(path, side) VALUES (?1, '1-1')", [p]).unwrap();
    }
    add(&ix, "f/new.jpg");
    let all = |ix: &Index| -> Vec<String> {
        let mut st = ix.conn().prepare("SELECT path FROM side_facts ORDER BY path").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    };
    assert_eq!(all(&ix), ["f/a.jpg", "f/gone.jpg"], "a new row kept an old copy at its path");
    drop(ix);
    let ix = Index::open(&path).unwrap();
    assert_eq!(all(&ix), ["f/a.jpg"], "the open did not sweep the copy without a row (or swept the one with a row)");
}

/// Review MUST 2 (and requirement: Keep never uses a kept copy): b.jpg's details file is
/// rewritten with the same length and its modified time set back, so its row (and its kept
/// copy's key) still match and the page is built from the OLD bytes. Keep compares the bytes
/// fresh from the disk: 409, nothing binned, and the group's kept copies are forgotten. The next
/// page reads it live and the same Keep then goes through.
#[tokio::test]
async fn a_same_size_same_time_rewrite_heals_after_one_refused_keep() {
    let app = sided("s390g-heal").await;
    fresh(&app, "ada", "a.jpg").await;
    let full = app.store.full(&format!("{B}.xmp"));
    let (old, when) = (std::fs::read(&full).unwrap(), std::fs::metadata(&full).unwrap().modified().unwrap());
    let new = String::from_utf8(old.clone()).unwrap().replace("bbbb", "cccc");
    assert_eq!((new.len(), new.as_bytes() != old.as_slice()), (old.len(), true), "setup: same length, other bytes");
    std::fs::write(&full, &new).unwrap();
    std::fs::File::options().write(true).open(&full).unwrap().set_modified(when).unwrap();
    let r = reads(&app);
    restart(&app);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(reads(&app), r, "setup: the page was built from the kept (old) bytes");
    assert_eq!(side(&app, B), kept(&app, B).and_then(|k| k.0), "setup: the row still matches its kept copy");
    let k = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!((k.status, binned(&k.json)), (409, vec![]), "Keep used the kept copy, not the disk: {}", k.json);
    assert!(app.store.full(B).is_file(), "b.jpg binned by a refused Keep");
    assert_eq!((kept(&app, A), kept(&app, B)), (None, None), "the refused group's kept copies stayed");
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(reads(&app).1, r.1 + 1, "the next page did not read b.jpg's details file live");
    let k = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!(k.status, 200, "the group can still not be kept: {}", k.json);
}

/// Review SHOULD 4: keeping copies after a build does not move the Look-alikes counter.
#[tokio::test]
async fn keeping_details_files_does_not_move_looks() {
    let app = sided("s390g-looks").await;
    let looks = || service(&app.store).unwrap().with_db(|ix| ix.journal().looks());
    assert_eq!(count(&app), 0, "setup: nothing kept yet");
    let before = looks();
    fresh(&app, "ada", "a.jpg").await;
    assert_eq!(count(&app), 2, "the build kept both");
    assert_eq!(looks(), before, "keeping the details files moved the Look-alikes counter");
}

/// The table can't be written: the build still answers the same, keeps nothing, and a second
/// build after a restart reads both again.
#[tokio::test]
async fn the_build_survives_an_unwritable_table() {
    let app = sided("s390g-unwritable").await;
    let no = "CREATE TRIGGER s390g_no_insert BEFORE INSERT ON side_facts BEGIN SELECT RAISE(ABORT, 'not writable'); END;
        CREATE TRIGGER s390g_no_update BEFORE UPDATE ON side_facts BEGIN SELECT RAISE(ABORT, 'not writable'); END;";
    sql(&app, |c| c.execute_batch(no).unwrap());
    assert!(sql(&app, |c| c.execute("INSERT INTO side_facts(path) VALUES ('x')", []).is_err()), "setup: the table refuses writes");
    let text = whole(&app).await;
    let first = reads(&app);
    assert!(first.0 >= 1 && first.1 >= 1, "setup: the build read both: {first:?}");
    assert_eq!(count(&app), 0, "a copy kept in a table that refuses writes");
    restart(&app);
    assert_eq!(whole(&app).await, text, "the answer changed");
    assert_eq!(reads(&app), (first.0 + 1, first.1 + 1), "the second build did not read both again");
}

/// Keep, its fill, its moves and its Undo never read a kept copy (they compare the bytes fresh
/// from the disk): the only use of `side_facts` there is `forget`.
#[test]
fn keep_never_reads_a_kept_details_file() {
    for (name, src) in [
        ("keep_merge.rs", include_str!("keep_merge.rs")),
        ("lookalike_keep.rs", include_str!("lookalike_keep.rs")),
        ("keep_fill.rs", include_str!("keep_fill.rs")),
        ("keep_moves.rs", include_str!("keep_moves.rs")),
        ("dups_keep.rs", include_str!("dups_keep.rs")),
    ] {
        let uses: Vec<&str> = src.split("side_facts::").skip(1).filter(|r| !r.starts_with("forget(")).map(|r| &r[..r.len().min(30)]).collect();
        assert_eq!(uses, Vec::<&str>::new(), "{name} uses the kept details files");
    }
    assert!(include_str!("keep_merge.rs").contains("side_facts::forget("), "control: the refused Keep forgets them");
}

/// The number a `lookalikes stages` field gives.
fn field(line: &str, name: &str) -> usize {
    line.split(' ').find_map(|f| f.strip_prefix(name)?.strip_prefix('=')?.parse().ok()).unwrap_or_else(|| panic!("{name} missing: {line}"))
}

/// Data review at 82fcd4ec, MUST 1: the folder listings are counted (`G_listings`, `G_listed`)
/// and a build lists each folder at most ONCE across both its gathers (stage B's people rows,
/// then the date stage's page rows). F = 3 folders, N = 12 pictures, 9 with a details file.
/// First build: nothing kept, so nothing listed; every picture's details file looked for (12:
/// 9 read, 3 none) and kept. Second build after a restart: each folder listed once (3), no
/// details file read, all 12 from the kept copies. Mutant: one listing cache per gather (6).
#[tokio::test]
async fn a_build_lists_each_folder_once_and_reads_no_kept_details_file() {
    let folders = ["ada/L390a", "ada/L390b", "ada/L390c"];
    let paths: Vec<String> = folders.iter().flat_map(|f| (0..4).map(move |i| format!("{f}/p{i}.jpg"))).collect();
    let files: Vec<(&str, (u32, u32))> = paths.iter().enumerate().map(|(i, p)| (p.as_str(), (90 - 2 * i as u32, 60))).collect();
    let (app, _) = super::lookalike_v3_tests::app_with("s390g-listings", &["ada"], &files).await;
    for p in paths.iter().filter(|p| !p.ends_with("p3.jpg")) {
        set_side(&app, p, &[(XMP, "xmp", "Label", p.as_str())]);
    }
    index_sides(&app);
    let build = || {
        let all: Vec<&str> = paths.iter().map(String::as_str).collect();
        let rows = service(&app.store).unwrap().with_db(|ix| ix.rows_of_paths(&all)).unwrap();
        assert_eq!(rows.len(), 12, "setup: every picture has a row");
        let before: usize = paths.iter().map(|p| super::edits::details_reads(&app.store.root, p)).sum();
        // A new build's facts (a restart keeps nothing in memory): two gathers, as a build does.
        let mut facts = super::file_facts::Facts::with_people();
        let people: Vec<&super::index::Row> = rows.iter().filter(|r| r.path.ends_with("p0.jpg") || r.path.ends_with("p1.jpg")).collect();
        facts.gather_rows(&app.store, &people, 8);
        facts.gather_rows(&app.store, &rows.iter().collect::<Vec<_>>(), 8);
        let after: usize = paths.iter().map(|p| super::edits::details_reads(&app.store.root, p)).sum();
        (facts.line(), after - before)
    };
    let (line, reads) = build();
    // The setup's own background Look-alikes build may already have kept a few (seen 1 in 20
    // runs): the first build reads and keeps the rest, and lists only folders holding a kept one.
    let (hits, misses) = (field(&line, "G_stored"), field(&line, "G_misses"));
    assert_eq!((hits + misses, reads, field(&line, "G_stored_new")), (12, misses, misses), "first build reads and keeps the rest: {line}");
    assert!(field(&line, "G_listings") <= 3 && (hits > 0 || field(&line, "G_listings") == 0), "first build lists at most once per folder: {line}");
    assert_eq!(count(&app), 12, "all 12 kept");
    let (line, reads) = build();
    assert_eq!(field(&line, "G_listings"), 3, "second build: one listing per folder (3 folders, 2 gathers): {line}");
    assert!(field(&line, "G_listed") >= 21, "each listing saw at least the folder's 4 pictures + 3 details files: {line}");
    assert_eq!((reads, field(&line, "G_stored"), field(&line, "G_misses")), (0, 12, 0), "second build: no details file read: {line}");
}

/// Data review at 82fcd4ec, MUST 1: 8 lanes asking for the same folder's listing at the same
/// moment (released together, each listing held 50 ms) get ONE listing: the others wait for it.
/// Mutant: no once-guard (each lane that finds no listing yet lists the folder itself: 8).
#[tokio::test]
async fn lanes_asking_for_one_folder_at_once_wait_for_its_one_listing() {
    let (app, _) = super::lookalike_v3_tests::app_with("s390g-once", &["ada"], &[("ada/O390/a.jpg", (80, 60))]).await;
    set_side(&app, "ada/O390/a.jpg", &[(XMP, "xmp", "Label", "once")]);
    super::file_facts::hook::slow_listings(&app.store.root);
    let lists = super::file_facts::Lists::default();
    let start = std::sync::Barrier::new(8);
    let seen: Vec<bool> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..8)
            .map(|_| {
                s.spawn(|| {
                    start.wait();
                    lists.get(&app.store, "ada/O390").is_some_and(|l| l.get("a.jpg.xmp") == Some(&true))
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert_eq!(seen, vec![true; 8], "every lane got the listing with the details file");
    let (listings, listed) = lists.counts();
    assert_eq!(listings, 1, "one listing for 8 lanes");
    assert!(listed >= 2, "the listing saw the picture and its details file: {listed}");
}
