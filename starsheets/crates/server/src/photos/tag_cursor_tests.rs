//! Card 341 (R14): the tag worker's `todo` no longer sorts the whole table for every batch of
//! 16, and "Not duplicates" marks are written in one transaction. The OLD code is kept here
//! verbatim (but for the `id` tie-break the new order adds) and both run on the same generated
//! libraries. Timings print with `--nocapture`.

use std::collections::HashSet;
use std::time::Instant;

use rusqlite::params;

use super::tmp;
use crate::photos::index::Index;
use crate::photos::lookalike_route::{dismiss, dismissed};
use crate::photos::tag_worker::{After, todo, todo_next};
use crate::photos::tags::TAGS_VERSION;

type Allow = Box<dyn Fn(&str) -> bool>;

/// No test library needs more batches than this (100k pictures at 16 a batch is 6,250).
const MAX_BATCHES: usize = 20_000;

const MODEL: &str = "siglip2-light";

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

fn open() -> Index {
    Index::open(&tmp("tagcur").join("index.sqlite")).unwrap()
}

/// `tag_worker::todo` before card 341 (verbatim, plus `p.id DESC` so ties have one order).
fn old_todo(ix: &Index, model: &str, n: usize, allow: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut st = ix
        .conn()
        .prepare_cached(
            "SELECT COALESCE(p.thumb, p.hash), p.path FROM photos p
         WHERE p.state = 1 AND COALESCE(p.thumb, p.hash) IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM ai_tags_done d WHERE d.thumb = COALESCE(p.thumb, p.hash) AND d.model = ?1 AND d.version >= ?2)
         ORDER BY p.taken DESC, p.id DESC",
        )
        .unwrap();
    let mut rows = st.query(params![model, TAGS_VERSION]).unwrap();
    let (mut seen, mut out) = (HashSet::new(), Vec::new());
    while out.len() < n {
        let Some(r) = rows.next().unwrap() else { break };
        let (thumb, path): (String, String) = (r.get(0).unwrap(), r.get(1).unwrap());
        if allow(&path) && seen.insert(thumb.clone()) {
            out.push(thumb);
        }
    }
    out
}

fn mark_done(ix: &Index, thumb: &str) {
    ix.conn()
        .execute(
            "INSERT INTO ai_tags_done(thumb, model, version) VALUES(?1, ?2, ?3) ON CONFLICT(thumb, model) DO UPDATE SET version = excluded.version",
            params![thumb, MODEL, TAGS_VERSION],
        )
        .unwrap();
}

/// A ready picture: `thumb` and `hash` may differ or be missing (the key is COALESCE of the two).
fn add(ix: &Index, path: &str, thumb: Option<&str>, hash: Option<&str>, taken: Option<&str>) {
    ix.conn()
        .execute(
            "INSERT INTO photos(path, folder, name, size, mtime_ns, media, state, thumb, hash, taken, added)
             VALUES (?1, '', ?1, 1, 1, 'image', 1, ?2, ?3, ?4, 0)",
            params![path, thumb, hash, taken],
        )
        .unwrap();
}

/// What the worker does: a batch, mark each done, the next batch, until none.
fn drain_old(ix: &Index, n: usize, allow: &dyn Fn(&str) -> bool, limit: usize) -> Vec<Vec<String>> {
    drain_old_timed(ix, n, allow, limit).0
}

/// Also the time spent in `todo` alone (marking pictures done is the same cost either way).
fn drain_old_timed(ix: &Index, n: usize, allow: &dyn Fn(&str) -> bool, limit: usize) -> (Vec<Vec<String>>, u128) {
    let (mut out, mut ms) = (Vec::new(), 0);
    while out.len() < limit {
        // Card 341 follow-up (#990): a worker that keeps handing back pictures it never marks
        // done would loop for ever; fail within seconds instead.
        assert!(out.len() < MAX_BATCHES, "the worker did not run dry after {MAX_BATCHES} batches");
        let t = Instant::now();
        let b = old_todo(ix, MODEL, n, allow);
        ms += t.elapsed().as_micros();
        if b.is_empty() {
            break;
        }
        b.iter().for_each(|t| mark_done(ix, t));
        out.push(b);
    }
    (out, ms)
}

fn drain_new(ix: &Index, n: usize, allow: &dyn Fn(&str) -> bool, limit: usize) -> Vec<Vec<String>> {
    drain_new_timed(ix, n, allow, limit).0
}

fn drain_new_timed(ix: &Index, n: usize, allow: &dyn Fn(&str) -> bool, limit: usize) -> (Vec<Vec<String>>, u128) {
    let (mut out, mut cur, mut ms) = (Vec::new(), None::<After>, 0);
    while out.len() < limit {
        // Card 341 follow-up (#990): a worker that keeps handing back pictures it never marks
        // done would loop for ever; fail within seconds instead.
        assert!(out.len() < MAX_BATCHES, "the worker did not run dry after {MAX_BATCHES} batches");
        let t = Instant::now();
        let b = todo_next(ix, MODEL, n, allow, &mut cur).unwrap();
        ms += t.elapsed().as_micros();
        if b.is_empty() {
            break;
        }
        b.iter().for_each(|t| mark_done(ix, t));
        out.push(b);
    }
    (out, ms)
}

/// A random library: two users' folders, case-distinct names and thumbs, two paths for one
/// picture, pictures with no date, equal dates, a thumb that differs from the hash, a hash only,
/// no key at all, some already done.
fn library(ix: &Index, n: usize, seed: u64) {
    let mut r = Lcg(seed);
    ix.conn().execute_batch("BEGIN").unwrap();
    for i in 0..n {
        let user = if r.next().is_multiple_of(2) { "ada" } else { "bob" };
        let name = match r.next() % 4 {
            0 => format!("{user}/IMG_{i}.JPG"),
            1 => format!("{user}/img_{i}.jpg"),
            _ => format!("{user}/p{i}.jpg"),
        };
        let key = format!("{:x}", r.next() % (n as u64 / 2 + 1));
        // Keys that differ only in case are different pictures.
        let key = if r.next().is_multiple_of(5) { key.to_uppercase() + "k" } else { key + "k" };
        let taken = match r.next() % 6 {
            0 => None,
            1 => Some("2024-01-01T00:00:00".to_string()),
            _ => Some(format!("20{:02}-{:02}-{:02}T00:00:00", 10 + r.next() % 15, 1 + r.next() % 12, 1 + r.next() % 28)),
        };
        match r.next() % 8 {
            0 => add(ix, &name, None, Some(&key), taken.as_deref()),
            1 => add(ix, &name, Some(&key), Some("other-hash"), taken.as_deref()),
            2 => add(ix, &name, None, None, taken.as_deref()),
            _ => add(ix, &name, Some(&key), None, taken.as_deref()),
        }
        if r.next().is_multiple_of(10) {
            mark_done(ix, &key);
        }
    }
    ix.conn().execute_batch("COMMIT").unwrap();
}

#[test]
fn todo_cursor_gives_the_old_batches_for_each_user_and_batch_size() {
    let allows: [(&str, Allow); 4] = [
        ("all", Box::new(|_| true)),
        ("ada", Box::new(|p| p.starts_with("ada/"))),
        ("bob", Box::new(|p| p.starts_with("bob/"))),
        ("upper", Box::new(|p| p.contains("IMG_"))),
    ];
    for seed in [3u64, 11] {
        for (name, allow) in &allows {
            for n in [1usize, 3, 16] {
                let (a, b) = (open(), open());
                library(&a, 400, seed);
                library(&b, 400, seed);
                let (old, new) = (drain_old(&a, n, allow, usize::MAX), drain_new(&b, n, allow, usize::MAX));
                assert_eq!(old, new, "seed {seed}, user {name}, batch {n}");
                assert!(!old.is_empty(), "{name} has pictures to tag");
                // Both have marked the same pictures done: the same ones are left.
                assert_eq!(old_todo(&a, MODEL, usize::MAX, &|_| true), old_todo(&b, MODEL, usize::MAX, &|_| true));
            }
        }
    }
}

#[test]
fn todo_cursor_finds_a_picture_added_during_the_run() {
    let ix = open();
    library(&ix, 200, 5);
    let (mut cur, mut got) = (None::<After>, HashSet::new());
    let mut added = false;
    loop {
        let b = todo_next(&ix, MODEL, 16, &|_| true, &mut cur).unwrap();
        if b.is_empty() {
            break;
        }
        b.iter().for_each(|t| {
            mark_done(&ix, t);
            got.insert(t.clone());
        });
        if !added {
            // Newer than everything: before the cursor's place.
            add(&ix, "ada/new.jpg", Some("brandnew"), None, Some("2099-01-01T00:00:00"));
            added = true;
        }
    }
    assert!(got.contains("brandnew"));
    assert!(old_todo(&ix, MODEL, 1, &|_| true).is_empty(), "nothing left undone");
}

#[test]
fn todo_plain_call_is_the_first_batch() {
    let ix = open();
    library(&ix, 300, 9);
    assert_eq!(todo(&ix, MODEL, 16, &|_| true).unwrap(), old_todo(&ix, MODEL, 16, &|_| true));
}

/// The seek must be a range on the date index, with no sort step.
#[test]
fn todo_cursor_query_seeks_the_date_index_without_sorting() {
    let ix = open();
    library(&ix, 50, 2);
    for sql in [
        "SELECT p.id FROM photos p INDEXED BY photos_taken WHERE p.state = 1 AND p.taken IS NOT NULL AND (p.taken, p.id) < ('2020', 5) ORDER BY p.taken DESC, p.id DESC",
        "SELECT p.id FROM photos p INDEXED BY photos_taken WHERE p.state = 1 AND p.taken IS NULL AND p.id < 5 ORDER BY p.id DESC",
    ] {
        let mut st = ix.conn().prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let plan: Vec<String> = st.query_map([], |r| r.get::<_, String>(3)).unwrap().map(|x| x.unwrap()).collect();
        println!("plan: {plan:?}");
        assert!(plan.iter().any(|l| l.contains("photos_taken")), "{plan:?}");
        assert!(!plan.iter().any(|l| l.contains("TEMP B-TREE")), "{plan:?}");
    }
}

fn bench_library(n: usize) -> Index {
    let ix = open();
    let mut r = Lcg(1);
    ix.conn().execute_batch("BEGIN").unwrap();
    for i in 0..n {
        let taken = format!("20{:02}-{:02}-{:02}T{:02}:00:00", 10 + r.next() % 15, 1 + r.next() % 12, 1 + r.next() % 28, r.next() % 24);
        add(&ix, &format!("ada/p{i}.jpg"), Some(&format!("{i:016x}")), None, Some(&taken));
    }
    ix.conn().execute_batch("COMMIT").unwrap();
    // Marks of the run are written in one go, as a quick stand-in for the worker's writes.
    ix.conn().execute_batch("PRAGMA synchronous = OFF").unwrap();
    ix
}

/// Only the time inside `todo` is counted. At 100k the old query takes minutes for the whole
/// run, so it runs the first 300 batches and the NEW code is timed on those same 300 and then on
/// the whole run; the old figure for the whole run is not extrapolated.
#[test]
fn todo_timing_at_20k_and_100k() {
    for (n, old_batches) in [(20_000usize, usize::MAX), (100_000, 300)] {
        let a = bench_library(n);
        let (old, old_us) = drain_old_timed(&a, 16, &|_| true, old_batches);
        let b = bench_library(n);
        let (new_part, part_us) = drain_new_timed(&b, 16, &|_| true, old.len());
        let (rest, rest_us) = drain_new_timed(&b, 16, &|_| true, usize::MAX);
        println!(
            "todo {n} photos: old, first {} batches: {} ms; new, the same {} batches: {} ms; new, whole run ({} batches): {} ms",
            old.len(),
            old_us / 1000,
            new_part.len(),
            part_us / 1000,
            new_part.len() + rest.len(),
            (part_us + rest_us) / 1000
        );
        assert_eq!(old, new_part);
        assert_eq!(new_part.len() + rest.len(), n / 16);
    }
}

/// `dismiss` before card 341 (verbatim): one write per pair.
fn old_dismiss(ix: &Index, user: &str, pairs: &[(String, String)], on: bool) -> usize {
    let sorted = |a: &str, b: &str| if a <= b { (a.to_string(), b.to_string()) } else { (b.to_string(), a.to_string()) };
    let sql = if on {
        "INSERT OR IGNORE INTO lookalike_dismissed(user, a, b) VALUES (?1, ?2, ?3)"
    } else {
        "DELETE FROM lookalike_dismissed WHERE user = ?1 AND a = ?2 AND b = ?3"
    };
    let mut n = 0;
    for (a, b) in pairs {
        let (a, b) = sorted(a, b);
        n += ix.conn().execute(sql, params![user, a, b]).unwrap();
    }
    n
}

fn all_marks(ix: &Index) -> Vec<(String, String, String)> {
    let mut st = ix.conn().prepare("SELECT user, a, b FROM lookalike_dismissed ORDER BY user, a, b").unwrap();
    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(|x| x.unwrap()).collect()
}

#[test]
fn dismiss_in_one_transaction_leaves_the_old_marks_and_counts() {
    let mut r = Lcg(21);
    let (a, b) = (open(), open());
    // Keys that differ only in case, pairs in both orders, repeats, same key twice.
    let keys: Vec<String> = (0..30u32)
        .map(|i| {
            if i.is_multiple_of(3) {
                format!("Ab{i}")
            } else if i % 3 == 1 {
                format!("ab{i}")
            } else {
                format!("AB{i}")
            }
        })
        .collect();
    for round in 0..6u32 {
        let user = if round.is_multiple_of(2) { "ada" } else { "Ada" };
        let on = round < 4;
        let pairs: Vec<(String, String)> =
            (0..80).map(|_| (keys[(r.next() % 30) as usize].clone(), keys[(r.next() % 30) as usize].clone())).collect();
        assert_eq!(old_dismiss(&a, user, &pairs, on), dismiss(&b, user, &pairs, on).unwrap(), "round {round}");
        assert_eq!(all_marks(&a), all_marks(&b), "round {round}");
        assert_eq!(dismissed(&b, "ada").unwrap().len(), all_marks(&b).iter().filter(|m| m.0 == "ada").count());
    }
    assert!(!all_marks(&b).is_empty());
    let users: HashSet<String> = all_marks(&b).into_iter().map(|m| m.0).collect();
    assert_eq!(users.len(), 2, "two users, case-distinct names");
}

#[test]
fn dismiss_is_all_or_nothing() {
    let ix = open();
    ix.conn()
        .execute_batch("CREATE TRIGGER boom BEFORE INSERT ON lookalike_dismissed WHEN NEW.a = 'zz' BEGIN SELECT RAISE(ABORT, 'no'); END;")
        .unwrap();
    let pairs: Vec<(String, String)> = vec![("a".into(), "b".into()), ("zz".into(), "zz".into())];
    assert!(dismiss(&ix, "ada", &pairs, true).is_err());
    assert!(all_marks(&ix).is_empty(), "the first pair is not kept");
}

#[test]
fn dismiss_timing_at_20k_and_100k() {
    for n in [20_000usize, 100_000] {
        let pairs: Vec<(String, String)> = (0..n).map(|i| (format!("{i:016x}"), format!("{:016x}", i + 1))).collect();
        let (a, b) = (open(), open());
        let t = Instant::now();
        let x = old_dismiss(&a, "ada", &pairs, true);
        let old_ms = t.elapsed().as_millis();
        let t = Instant::now();
        let y = dismiss(&b, "ada", &pairs, true).unwrap();
        println!("dismiss {n} pairs: old {old_ms} ms -> new {} ms", t.elapsed().as_millis());
        assert_eq!(x, y);
        assert_eq!(x, n);
    }
}
