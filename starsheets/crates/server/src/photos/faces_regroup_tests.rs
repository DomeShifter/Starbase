//! Card 257: a regroup writes only the rows that change, in chunks, with the index lock taken
//! once per chunk. These tests prove the result is the same as the old one-go write, that a
//! crash between chunks leaves every face either as it was or as planned (and the regroup is
//! finished on the next start), and time it on a large synthetic library (ignored; run by hand).

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rusqlite::params;

use super::faces::{self, Found, Plan, Who};
use super::index::Index;

const MODEL: &str = "auraface";

/// `dim`-d unit vector: cluster centre `c` plus noise from `k` (same faces, same numbers).
fn emb(c: usize, k: usize, dim: usize) -> Vec<f32> {
    let mut v: Vec<f32> =
        (0..dim as u64).map(|i| ((i.wrapping_mul(2654435761) ^ (c as u64).wrapping_mul(40503)) % 1000) as f32 / 1000.0 - 0.5).collect();
    for (i, x) in v.iter_mut().enumerate() {
        *x += 0.15 * (((k as u64 * 7919 + i as u64 * 104729) % 1000) as f32 / 1000.0 - 0.5);
    }
    let l = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.iter_mut().for_each(|x| *x /= l);
    v
}

fn index() -> Mutex<Index> {
    let dir = std::env::temp_dir().join(format!("starbase-regroup-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    Mutex::new(Index::open(&dir.join("index.sqlite")).unwrap())
}

/// `n` faces, two per picture, in clusters of `size` (`dim`-d), all loose; ids are the same in
/// every index seeded the same way.
fn seed(lock: &Mutex<Index>, n: usize, size: usize, dim: usize) {
    let ix = lock.lock().unwrap();
    ix.conn().execute_batch("BEGIN").unwrap();
    for p in 0..n / 2 {
        let found: Vec<Found> = (0..2)
            .map(|j| {
                let f = 2 * p + j;
                // The two faces of one picture come from different clusters.
                let c = (f / size) * 2 + j;
                Found { x: 0.1 + 0.4 * j as f32, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: emb(c, f, dim) }
            })
            .collect();
        faces::keep(&ix, &format!("h{p}"), MODEL, &found).unwrap();
    }
    ix.conn().execute_batch("COMMIT").unwrap();
}

type Row = (i64, Option<i64>, i64, Option<i64>, Option<i64>, i64);

fn rows(lock: &Mutex<Index>) -> Vec<Row> {
    let ix = lock.lock().unwrap();
    let mut st = ix.conn().prepare("SELECT id, person, auto, suggest, grp, hidden FROM faces ORDER BY id").unwrap();
    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).unwrap().map(Result::unwrap).collect()
}

fn plan_of(lock: &Mutex<Index>) -> Plan {
    let snap = faces::snapshot_in(&lock.lock().unwrap(), MODEL, None).unwrap();
    faces::plan(&snap, faces::thresholds(MODEL))
}

/// The write before card 257, kept here as the reference: every planned row, one transaction.
fn apply_old(lock: &Mutex<Index>, plan: &Plan) {
    let ix = lock.lock().unwrap();
    let c = ix.conn();
    c.execute_batch("BEGIN").unwrap();
    let mut st = c
        .prepare(
            "UPDATE faces SET person = ?2, auto = ?3, suggest = ?4, grp = ?5 WHERE id = ?1 AND (person IS NULL OR auto = 1) AND hidden IN (0, 2)",
        )
        .unwrap();
    for (id, person, sug, grp) in plan {
        st.execute(params![id, person, person.is_some() as i64, sug, grp]).unwrap();
    }
    drop(st);
    c.execute_batch("COMMIT").unwrap();
}

/// The same people changes on both indexes: name a group, merge another into that person, take
/// one face out, ignore one, add new faces near the person.
fn change(lock: &Mutex<Index>, round: usize) {
    let ix = lock.lock().unwrap();
    let all = faces::faces(&ix, MODEL).unwrap();
    let mut groups: Vec<Who> = all.iter().filter(|f| f.person.is_none()).filter_map(Who::of).collect::<HashSet<_>>().into_iter().collect();
    groups.sort_by_key(|w| format!("{w:?}"));
    if groups.len() < 2 {
        return;
    }
    let p = faces::name(&ix, groups[0], "ada", &format!("P{round}")).unwrap();
    faces::merge(&ix, groups[1], Who::Person(p)).unwrap();
    let mine: Vec<i64> = faces::faces(&ix, MODEL).unwrap().into_iter().filter(|f| f.person == Some(p)).map(|f| f.id).collect();
    assert!(faces::remove(&ix, Who::Person(p), mine[0]).unwrap());
    let new: Vec<Found> = (0..2)
        .map(|j| Found { x: 0.1 + 0.4 * j as f32, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: emb(j * 7 + round, 9000 + round * 2 + j, 64) })
        .collect();
    faces::keep(&ix, &format!("new{round}"), MODEL, &new).unwrap();
}

#[test]
fn chunked_regroup_matches_the_one_go_write() {
    let (old, new) = (index(), index());
    for l in [&old, &new] {
        seed(l, 400, 8, 64);
    }
    assert_eq!(rows(&old), rows(&new));
    for round in 0..4 {
        // One plan (from the reference index) written both ways: chunks of 7 to cross many borders.
        let plan = plan_of(&old);
        assert!(!plan.is_empty());
        apply_old(&old, &plan);
        let done = faces::apply_chunks(&new, &plan, 7, None).unwrap();
        assert_eq!(done.chunks, plan.len().div_ceil(7));
        assert_eq!(rows(&old), rows(&new), "round {round}");
        assert!(!faces::regroup_unfinished(&new.lock().unwrap()));
        // The same plan again changes nothing, so writes nothing.
        assert_eq!(faces::apply_chunks(&new, &plan, 7, None).unwrap().changed, 0);
        change(&old, round);
        change(&new, round);
        assert_eq!(rows(&old), rows(&new), "after change {round}");
    }
    // A regroup through the real entry point agrees too.
    let plan = plan_of(&old);
    apply_old(&old, &plan);
    faces::regroup(&new, MODEL).unwrap();
    assert_eq!(rows(&old), rows(&new));
}

#[test]
fn crash_between_chunks_is_consistent_and_finished_on_restart() {
    let (old, new) = (index(), index());
    for l in [&old, &new] {
        seed(l, 200, 8, 64);
    }
    // Someone names a group before the regroup: that face must never be touched.
    let plan = plan_of(&old);
    apply_old(&old, &plan);
    faces::apply_chunks(&new, &plan, 5, None).unwrap();
    change(&old, 0);
    change(&new, 0);
    let before = rows(&new);
    let plan = plan_of(&old);
    apply_old(&old, &plan);
    let after = rows(&old);
    assert_ne!(before, after, "the plan must change something for this test to mean anything");
    // "Crash" after 3 chunks of 5.
    let cut = faces::apply_chunks(&new, &plan, 5, Some(3)).unwrap();
    assert_eq!(cut.chunks, 3);
    assert!(faces::regroup_unfinished(&new.lock().unwrap()), "the marker says a regroup is owed");
    let mid = rows(&new);
    assert_eq!(mid.len(), before.len(), "no face lost");
    let planned: HashSet<i64> = plan[..15].iter().map(|r| r.0).collect();
    for ((m, b), a) in mid.iter().zip(&before).zip(&after) {
        // Every face is either untouched or exactly as planned; only the written chunks moved.
        assert!(m == b || m == a, "{m:?} neither {b:?} nor {a:?}");
        if m != b {
            assert!(planned.contains(&m.0));
        }
        // Faces someone confirmed are never changed by a regroup.
        if b.1.is_some() && b.2 == 0 {
            assert_eq!(m, b);
        }
    }
    // Restart: the worker sees the marker and regroups; the result is the full plan.
    faces::apply_chunks(&new, &plan, 5, None).unwrap();
    assert_eq!(rows(&new), after);
    assert!(!faces::regroup_unfinished(&new.lock().unwrap()));
    // An empty plan also clears a marker left behind.
    faces::set_setting(&new.lock().unwrap(), faces::REGROUP_UNFINISHED, "1").unwrap();
    faces::apply_chunks(&new, &Vec::new(), 5, None).unwrap();
    assert!(!faces::regroup_unfinished(&new.lock().unwrap()));
}

/// Timing on a synthetic library (`PERF257A=100000`, release):
/// `cargo test --release -p starsheets-server --bins regroup_timing -- --ignored --nocapture`.
#[test]
#[ignore]
fn regroup_timing() {
    let n: usize = std::env::var("PERF257A").ok().and_then(|v| v.parse().ok()).unwrap_or(100_000);
    let lock = index();
    let t = Instant::now();
    seed(&lock, n, 8, 512);
    eprintln!("T257A n={n} seed {:?}", t.elapsed());
    let t = Instant::now();
    let plan = plan_of(&lock);
    eprintln!("T257A plan {} rows in {:?} (outside the lock)", plan.len(), t.elapsed());
    let first = faces::apply(&lock, &plan).unwrap();
    eprintln!("T257A first write (all rows change), chunked: {} changed, {} chunks, longest lock {:?}", first.changed, first.chunks, first.longest);
    let t = Instant::now();
    apply_old(&lock, &plan);
    let old = t.elapsed();
    eprintln!("T257A BEFORE: the same plan again, one-go write, lock held {old:?}");
    let again = faces::apply(&lock, &plan).unwrap();
    eprintln!("T257A AFTER: the same plan again, chunked: {} changed, {} chunks, longest lock {:?}", again.changed, again.chunks, again.longest);
    assert_eq!(again.changed, 0);
    assert!(first.longest < Duration::from_secs(1) && again.longest < Duration::from_secs(1), "lock per chunk under 1 s");
}
