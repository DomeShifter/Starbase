//! Card 552: a lookup by content or by thumbnail key reads the few rows with that content, never
//! every picture that is already read. SQLite has no statistics here and may take the index on
//! `state` for `hash = ? AND state = 1`; these tests run on the SQLite the server is built with.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::params;

use super::tmp;
use crate::photos::index::{Index, PUT_THUMBHASH, THUMBHASH_MISSING, by_hash_sql, meta_of_hash_sql};

const READY: i64 = 1;

/// `n` read pictures with their own content, then five rows that share the content `same`:
/// not read yet, read, failed, read, read.
pub(super) fn library(n: usize) -> Index {
    let path = tmp("contentix").join("photos.db");
    drop(Index::open(&path).unwrap());
    let mut c = rusqlite::Connection::open(&path).unwrap();
    let tx = c.transaction().unwrap();
    {
        let mut s = tx
            .prepare(
                "INSERT INTO photos(path, folder, name, size, mtime_ns, media, state, hash, thumb, make) VALUES (?1, 'f', ?1, 1, 1, 'image', ?2, ?3, ?3, ?1)",
            )
            .unwrap();
        for i in 0..n {
            s.execute(params![format!("f/img{i}.jpg"), READY, format!("h{i:x}")]).unwrap();
        }
        for (i, state) in [0, READY, 2, READY, READY].into_iter().enumerate() {
            s.execute(params![format!("f/same{i}.jpg"), state, "same"]).unwrap();
        }
    }
    tx.commit().unwrap();
    drop(c);
    Index::open(&path).unwrap()
}

fn plan(ix: &Index, sql: &str) -> String {
    let mut st = ix.conn().prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
    let mut rows = st.raw_query();
    let mut out = Vec::new();
    while let Some(r) = rows.next().unwrap() {
        out.push(r.get::<_, String>(3).unwrap());
    }
    out.join(" | ")
}

#[test]
fn a_lookup_by_content_never_goes_through_all_read_pictures() {
    let ix = library(500);
    let lookups = [
        ("by_hash", by_hash_sql(), "photos_hash"),
        ("meta_of_hash", meta_of_hash_sql(), "photos_hash"),
        ("thumbhash_missing", THUMBHASH_MISSING.to_string(), "photos_thumb"),
        ("put_thumbhash", PUT_THUMBHASH.to_string(), "photos_thumb"),
    ];
    let plans: Vec<_> = lookups.iter().map(|(what, sql, want)| (what, plan(&ix, sql), want)).collect();
    for (what, p, _) in &plans {
        println!("SQLite {} {what}: {p}", rusqlite::version());
    }
    let wrong: Vec<_> = plans.iter().filter(|(_, p, want)| p.contains("photos_state") || !p.contains(*want)).collect();
    assert!(wrong.is_empty(), "wrong index: {wrong:?}");
}

/// SQLite's own steps for one call of `f`, to the nearest ten.
pub(super) fn steps<T>(ix: &mut Index, f: impl FnOnce(&Index) -> T) -> (u64, T) {
    let n = Arc::new(AtomicU64::new(0));
    let seen = n.clone();
    ix.conn_mut()
        .progress_handler(
            10,
            Some(move || {
                seen.fetch_add(10, Ordering::Relaxed);
                false
            }),
        )
        .unwrap();
    let out = f(ix);
    ix.conn_mut().progress_handler(0, None::<fn() -> bool>).unwrap();
    (n.load(Ordering::Relaxed), out)
}

/// The real functions, so a statement written elsewhere is noticed too.
#[test]
fn the_work_of_a_lookup_does_not_grow_with_the_library() {
    let mut ix = library(3000);
    let work = [
        ("by_hash", steps(&mut ix, |ix| ix.by_hash("new").unwrap().len()).0),
        ("meta_of_hash", steps(&mut ix, |ix| ix.meta_of_hash("new").unwrap().is_some()).0),
        ("thumbhash_missing", steps(&mut ix, |ix| ix.thumbhash_missing("new").unwrap()).0),
        ("put_thumbhash", steps(&mut ix, |ix| ix.put_thumbhash("new", &[1]).unwrap()).0),
    ];
    println!("steps with 3,000 pictures: {work:?}");
    // The counter itself works: a statement that reads every picture is far over the limit.
    let all = steps(&mut ix, |ix| ix.conn().query_row("SELECT COUNT(*) FROM photos WHERE make != ''", [], |r| r.get::<_, i64>(0)).unwrap());
    assert!(all.0 > 3000 && all.1 == 3005, "{all:?}");
    assert!(work.iter().all(|(_, n)| *n < 500), "a lookup reads the whole library: {work:?}");
}

#[test]
fn a_lookup_by_content_gives_the_read_copies_in_the_same_order() {
    let ix = library(50);
    let paths = |hash: &str| ix.by_hash(hash).unwrap().into_iter().map(|r| r.path).collect::<Vec<_>>();
    assert_eq!(paths("same"), ["f/same1.jpg", "f/same3.jpg", "f/same4.jpg"], "not the unread and the failed one");
    assert_eq!(paths("h7"), ["f/img7.jpg"]);
    assert!(paths("new").is_empty());
    assert_eq!(ix.meta_of_hash("same").unwrap().unwrap().make.as_deref(), Some("f/same1.jpg"), "the first read copy");
    assert!(ix.meta_of_hash("new").unwrap().is_none());
    assert!(ix.thumbhash_missing("same").unwrap());
    assert_eq!(ix.put_thumbhash("same", &[1, 2]).unwrap(), 3, "only the read copies");
    assert!(!ix.thumbhash_missing("same").unwrap());
}
