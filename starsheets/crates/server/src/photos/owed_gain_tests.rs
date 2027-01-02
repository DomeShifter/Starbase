//! Card 552, by hand: what it costs to group while pictures come in, after every round (as before) and
//! when [`Owed`] says so, in turn on the same made-up faces. `OWED_GAIN=faces:rounds,...`; with
//! `faces:rounds:answered` 1,500 faces had joined by themselves before the last answer in People.

use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rusqlite::params;

use super::faces::{self, Found};
use super::index::Index;
use super::owed::Owed;

const MODEL: &str = "auraface";
const DIM: usize = 512;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn gauss(&mut self) -> f64 {
        (-2.0 * (1.0 - self.next()).ln()).sqrt() * (self.next() * std::f64::consts::TAU).cos()
    }
}
fn unit(mut v: Vec<f64>) -> Vec<f64> {
    let l = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    v.iter_mut().for_each(|x| *x /= l);
    v
}
/// A direction in which not all numbers count equally (as in a real model: about 200 of 512 do).
fn dir(r: &mut Rng) -> Vec<f64> {
    unit((0..DIM).map(|i| r.gauss() * (-(i as f64) / 200.0).exp()).collect())
}
/// Person `c`: the average face (a little of it in everybody) plus their own direction.
fn centre(c: u64) -> Vec<f64> {
    let (a, b) = (dir(&mut Rng(1)), dir(&mut Rng(1000 + c * 7919)));
    unit(a.iter().zip(&b).map(|(a, b)| 0.2 * a + b).collect())
}
/// Picture `k` of person `c`: how good a likeness differs per person and per picture; 1 in 15 is a bad one.
fn emb(c: u64, k: u64) -> Vec<f32> {
    let person = 0.76 + 0.14 * Rng(c * 31 + 5).next();
    let mut r = Rng(k * 104729 + 77);
    let q = if r.next() < 1.0 / 15.0 { 0.35 + 0.25 * r.next() } else { (person + 0.05 * r.gauss()).clamp(0.5, 0.97) };
    let (ce, no) = (centre(c), dir(&mut r));
    unit(ce.iter().zip(&no).map(|(a, b)| q * a + (1.0 - q * q).sqrt() * b).collect()).into_iter().map(|x| x as f32).collect()
}

const NAMED: u64 = 25;
/// Who is on each of `n` unnamed faces, in the order they came: 35% strangers seen once, the rest
/// people seen 2 to 400 times (many small, few large); small groups come close together in time.
fn who(n: usize) -> Vec<u64> {
    let mut r = Rng(42);
    let (mut v, mut c): (Vec<(f64, u64)>, u64) = (Vec::new(), 1_000);
    while v.len() < n {
        c += 1;
        let size = if r.next() < 0.80 { 1 } else { (2.0 / (1.0 - r.next()).powf(1.0 / 1.05)).min(400.0) as usize };
        let at = r.next();
        for _ in 0..size {
            let t = if size < 20 { at + r.next() * 200.0 / n as f64 } else { r.next() };
            v.push((t, c));
        }
    }
    v.truncate(n);
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v.into_iter().map(|x| x.1).collect()
}

fn index() -> Mutex<Index> {
    let dir = crate::testapp::temp_folder("starbase-owed-gain");
    std::fs::create_dir_all(&dir).unwrap();
    Mutex::new(Index::open(&dir.join("index.sqlite")).unwrap())
}

fn put(ix: &Index, thumb: &str, e: &[f32], weak: bool, x: f32, person: Option<i64>) {
    ix.conn()
        .prepare_cached(
            "INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb, person, hash) VALUES(?1, ?2, ?3, 0.1, 0.2, 0.2, ?4, ?5, ?6, ?7, ?1)",
        )
        .unwrap()
        .execute(params![thumb, MODEL, x, if weak { 0.74 } else { 0.95 }, if weak { 22.0 } else { 80.0 }, faces::emb_to_blob(e), person])
        .unwrap();
}

/// 25 named people with 80 faces each given by hand, then `n` unnamed faces, two per picture, 1 in 10 weak.
fn seed(lock: &Mutex<Index>, n: usize, answered: bool) -> Vec<u64> {
    let ix = lock.lock().unwrap();
    ix.conn().execute_batch("BEGIN").unwrap();
    for p in 1..=NAMED {
        ix.conn().execute("INSERT INTO people(id, name, created) VALUES(?1, '', 0)", [p as i64]).unwrap();
        for k in 0..80 {
            put(&ix, &format!("n{p}-{k}"), &emb(p, 900_000_000 + p * 1000 + k), false, 0.1, Some(p as i64));
        }
    }
    let w = who(n);
    // The numbers are made by many threads: only the making, nothing that is measured.
    let made: Vec<Vec<f32>> = std::thread::scope(|sc| {
        let hs: Vec<_> = w
            .chunks(n.div_ceil(6).max(1))
            .enumerate()
            .map(|(j, part)| {
                let from = j * n.div_ceil(6).max(1);
                sc.spawn(move || part.iter().enumerate().map(|(i, c)| emb(*c, (from + i) as u64)).collect::<Vec<_>>())
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    for (i, e) in made.iter().enumerate() {
        put(&ix, &format!("h{}", i / 2), e, i % 10 == 9, 0.1 + 0.4 * (i % 2) as f32, None);
    }
    for k in 0..if answered { 1500 } else { 0 } {
        put(&ix, &format!("j{k}"), &emb(1 + k % NAMED, 800_000_000 + k), false, 0.1, None);
    }
    ix.conn().execute_batch("COMMIT").unwrap();
    w
}

/// 16 new pictures through the real `keep`: of 32 faces 8 are named people, 12 people already in the library, 12 strangers.
fn sixteen(lock: &Mutex<Index>, w: &[u64], round: u64) {
    let ix = lock.lock().unwrap();
    for p in 0..16u64 {
        let found: Vec<Found> = (0..2u64)
            .map(|j| {
                let f = p * 2 + j;
                let k = 500_000_000 + round * 100 + f;
                let c = match f % 8 {
                    0 | 5 => 1 + (round * 5 + f) % NAMED,
                    1 | 3 | 6 => w[(k as usize * 7919) % w.len()],
                    _ => 50_000_000 + k,
                };
                Found { x: 0.1 + 0.4 * j as f32, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: emb(c, k) }
            })
            .collect();
        faces::keep(&ix, &format!("new{round}-{p}"), MODEL, &found).unwrap();
    }
}

type Row = (i64, Option<i64>, i64, Option<i64>, Option<i64>);
fn rows(lock: &Mutex<Index>) -> Vec<Row> {
    let ix = lock.lock().unwrap();
    let mut st = ix.conn().prepare("SELECT id, person, auto, suggest, grp FROM faces ORDER BY id").unwrap();
    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).unwrap().map(Result::unwrap).collect()
}

/// Runs `f`; gives its time and the longest somebody saving a name waited for the index.
fn timed(lock: &Mutex<Index>, f: impl FnOnce()) -> (Duration, Duration) {
    let over = AtomicBool::new(false);
    std::thread::scope(|s| {
        let other = s.spawn(|| {
            let mut longest = Duration::ZERO;
            while !over.load(Ordering::Relaxed) {
                let t = Instant::now();
                drop(lock.lock().unwrap());
                longest = longest.max(t.elapsed());
                std::thread::sleep(Duration::from_millis(1));
            }
            longest
        });
        let t = Instant::now();
        f();
        let took = t.elapsed();
        over.store(true, Ordering::Relaxed);
        (took, other.join().unwrap())
    })
}

#[test]
#[ignore]
fn gain() {
    let sizes = std::env::var("OWED_GAIN").unwrap_or("2000:313".into());
    for size in sizes.split(',') {
        let v: Vec<&str> = size.split(':').collect();
        let (n, rounds, answered): (usize, u64, bool) = (v[0].parse().unwrap(), v[1].parse().unwrap(), v.len() > 2);
        let (old, new) = (index(), index());
        let w = seed(&old, n, answered);
        seed(&new, n, answered);
        for l in [&old, &new] {
            faces::regroup(l, MODEL).unwrap();
            if answered {
                super::same_faces::answered(l.lock().unwrap().conn()).unwrap();
            }
        }
        let mut owed = Owed::default();
        // (all runs, each run, longest wait)
        let mut sums = [(); 2].map(|()| (Duration::ZERO, Vec::<f64>::new(), Duration::ZERO));
        let mut add = |which: usize, lock: &Mutex<Index>| {
            let (took, wait) = timed(lock, || {
                faces::regroup(lock, MODEL).unwrap();
            });
            let s = &mut sums[which];
            (s.0, s.2) = (s.0 + took, s.2.max(wait));
            s.1.push(took.as_secs_f64());
            true
        };
        for r in 0..rounds {
            sixteen(&old, &w, r);
            sixteen(&new, &w, r);
            let now = Instant::now();
            owed.note(&new.lock().unwrap());
            owed.round(now, 16, 32, BTreeSet::from([MODEL.to_string()]), true);
            add(0, &old);
            let often = faces::rechecks_asked(&new.lock().unwrap(), MODEL, faces::RECHECK).unwrap();
            owed.turn(now, often, false, &[(MODEL, None)], |_, _| add(1, &new));
        }
        owed.rest(Instant::now(), &[(MODEL, None)], |_, _| add(1, &new));
        let person = rows(&old).iter().zip(&rows(&new)).filter(|(a, b)| a.1 != b.1).count();
        for (name, (all, mut each, wait)) in ["every round", "owed"].iter().zip(sums) {
            each.sort_by(f64::total_cmp);
            let at = |p: usize| each[(each.len() - 1) * p / 100];
            eprintln!(
                "GAIN n={n} answered={answered} +{} pictures, {name}: {} runs, {:.1} s in all; one run median {:.3} s ({:.3} to {:.3}); longest wait for the index {:.0} ms",
                rounds * 16,
                each.len(),
                all.as_secs_f64(),
                at(50),
                at(0),
                at(100),
                wait.as_secs_f64() * 1000.0
            );
        }
        eprintln!(
            "GAIN n={n} answered={answered}: {person} faces end at another person; load {}",
            std::fs::read_to_string("/proc/loadavg").unwrap_or_default().trim()
        );
    }
}
