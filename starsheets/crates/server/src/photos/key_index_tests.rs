//! Card 341 (R14): the thumbnail key `COALESCE(thumb, hash)` has its own index, so the
//! statements that look a picture up by it seek instead of scanning the table. The plans are
//! asserted for the real statements (copied from faces.rs), the index is not a schema step, and
//! a before/after timing at 100k rows prints with `--nocapture`.

use std::time::Instant;

use rusqlite::params;

use super::tmp;
use crate::photos::index::{Index, KEY_INDEX, SCHEMA};

/// The statements of faces.rs that look a picture up by its key.
const BY_KEY: [(&str, &str); 3] = [
    ("faces.rs one picture's hash", "SELECT hash FROM photos WHERE COALESCE(thumb, hash) = ?1 LIMIT 1"),
    ("faces.rs a new face's hash", "SELECT (SELECT hash FROM photos WHERE COALESCE(thumb, hash) = ?1 LIMIT 1)"),
    ("faces.rs faces left behind", "SELECT 1 FROM photos p WHERE COALESCE(p.thumb, p.hash) = ?1"),
];

fn seeded(n: usize) -> (Index, std::path::PathBuf) {
    let path = tmp("keyix").join("photos.db");
    drop(Index::open(&path).unwrap());
    let mut c = rusqlite::Connection::open(&path).unwrap();
    let tx = c.transaction().unwrap();
    {
        let mut s = tx
            .prepare(
                "INSERT INTO photos(path, folder, name, size, mtime_ns, media, state, hash, thumb) VALUES (?1, 'f', ?1, 1, 1, 'image', 1, ?2, ?3)",
            )
            .unwrap();
        for i in 0..n {
            // A third have an edited thumbnail key; the rest use their hash.
            let thumb = (i % 3 == 0).then(|| format!("t{i:x}"));
            s.execute(params![format!("f/img{i}.jpg"), format!("h{i:x}"), thumb]).unwrap();
        }
    }
    tx.commit().unwrap();
    drop(c);
    (Index::open(&path).unwrap(), path)
}

fn plan(ix: &Index, sql: &str) -> String {
    let mut st = ix.conn().prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
    st.query_map(params![Option::<String>::None], |r| r.get::<_, String>(3)).unwrap().map(|r| r.unwrap()).collect::<Vec<_>>().join(" | ")
}

/// A table scan in the plan (the one-row `SCAN CONSTANT ROW` of a bare SELECT is not one).
fn scans(plan: &str) -> bool {
    plan.replace("SCAN CONSTANT ROW", "").contains("SCAN")
}

#[test]
fn every_lookup_by_the_key_seeks_the_expression_index() {
    let (ix, _) = seeded(500);
    for (what, sql) in BY_KEY {
        let p = plan(&ix, sql);
        assert!(p.contains(KEY_INDEX) && !scans(&p), "{what}: {p}");
    }
}

/// Mutation guard: without the index the same statements scan (so the test above can fail).
#[test]
fn without_the_index_the_lookups_scan() {
    let (ix, _) = seeded(500);
    ix.conn().execute_batch(&format!("DROP INDEX {KEY_INDEX}")).unwrap();
    for (what, sql) in BY_KEY {
        let p = plan(&ix, sql);
        assert!(scans(&p), "{what}: {p}");
    }
}

#[test]
fn the_index_is_not_a_schema_step_and_comes_back_when_missing() {
    let (ix, path) = seeded(50);
    let v = |ix: &Index| ix.conn().query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0)).unwrap();
    assert_eq!(v(&ix), SCHEMA, "no schema bump: still the version of the thumbhash step");
    ix.conn().execute_batch(&format!("DROP INDEX {KEY_INDEX}")).unwrap();
    drop(ix);
    // A file an older server wrote (no index) is given it on open, with the version unchanged.
    let ix = Index::open(&path).unwrap();
    let n: i64 = ix.conn().query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = ?1", [KEY_INDEX], |r| r.get(0)).unwrap();
    assert_eq!((n, v(&ix)), (1, SCHEMA));
}

#[test]
fn an_older_server_reads_and_writes_a_file_that_has_the_index() {
    // What an older server does with the table: plain statements that never name the index.
    let (ix, _) = seeded(300);
    ix.conn().execute("UPDATE photos SET thumb = 'edited' WHERE path = 'f/img1.jpg'", []).unwrap();
    ix.conn().execute("DELETE FROM photos WHERE path = 'f/img2.jpg'", []).unwrap();
    let k: String = ix.conn().query_row("SELECT hash FROM photos WHERE COALESCE(thumb, hash) = 'edited'", [], |r| r.get(0)).unwrap();
    assert_eq!(k, "h1");
    let ok: String = ix.conn().query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
    assert_eq!(ok, "ok", "the index stays in step with the table");
}

/// Measure by hand (`-- --ignored --nocapture timing_at_100k`): seeds 100k rows and asserts timing,
/// so it stays out of every CI run (the plan tests above are the always-on check).
#[test]
#[ignore]
fn timing_at_100k_before_and_after() {
    let (ix, _) = seeded(100_000);
    let keys: Vec<String> = (0..200usize).map(|i| if i % 3 == 0 { format!("t{:x}", i * 499 / 3 * 3) } else { format!("h{:x}", i * 499) }).collect();
    let run = |ix: &Index| {
        let t = Instant::now();
        let mut found = 0;
        for k in &keys {
            let h: Option<String> = ix
                .conn()
                .query_row("SELECT hash FROM photos WHERE COALESCE(thumb, hash) = ?1 LIMIT 1", [k], |r| r.get(0))
                .map(Some)
                .or_else(|e| if e == rusqlite::Error::QueryReturnedNoRows { Ok(None) } else { Err(e) })
                .unwrap();
            found += h.is_some() as usize;
        }
        (t.elapsed().as_secs_f64() * 1e3 / keys.len() as f64, found)
    };
    let (after_ms, after_found) = run(&ix);
    ix.conn().execute_batch(&format!("DROP INDEX {KEY_INDEX}")).unwrap();
    let (before_ms, before_found) = run(&ix);
    println!(
        "card341 key lookup at 100k rows: before {before_ms:.3} ms, after {after_ms:.4} ms per statement ({}x)",
        (before_ms / after_ms.max(1e-6)) as u64
    );
    assert_eq!(before_found, after_found);
    assert!(after_found > 50, "the lookups find pictures: {after_found}");
    assert!(after_ms * 10.0 < before_ms, "the index must make a lookup much faster: {before_ms} -> {after_ms}");
}
