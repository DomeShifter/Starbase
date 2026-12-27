//! Card 653: how long a regroup and a round of the face worker take in a big library, and how long
//! they keep the index to themselves. Run by hand; prints, and proves nothing by itself.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rusqlite::params;

use crate::photos::faces::{self, Found};
use crate::photos::index::Index;

const M: &str = "auraface";
const PEOPLE: usize = 300;
const FACES: usize = 20_000;

/// The face of somebody (`who`), a little different in each picture `k`; 512 numbers, as the model's.
fn emb(who: usize, k: usize) -> Vec<f32> {
    let mut a = (who as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut b = (k as u64 + 1).wrapping_mul(0xD1B5_4A32_D192_ED03);
    let next = |s: &mut u64| {
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        (*s % 2001) as f32 / 1000.0 - 1.0
    };
    let v: Vec<f32> = (0..512).map(|_| next(&mut a) + 0.6 * next(&mut b)).collect();
    let l = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.iter().map(|x| x / l).collect()
}

/// Runs `f` while another thread asks for the index all the time: (time of `f`, longest wait).
fn timed(lock: &Mutex<Index>, f: impl FnOnce()) -> (Duration, Duration) {
    let stop = AtomicBool::new(false);
    std::thread::scope(|s| {
        let probe = s.spawn(|| {
            let mut worst = Duration::ZERO;
            while !stop.load(Ordering::Relaxed) {
                let t = Instant::now();
                drop(lock.lock().unwrap());
                worst = worst.max(t.elapsed());
                std::thread::sleep(Duration::from_micros(200));
            }
            worst
        });
        let t = Instant::now();
        f();
        let all = t.elapsed();
        stop.store(true, Ordering::Relaxed);
        (all, probe.join().unwrap())
    })
}

#[test]
#[ignore = "20,000 faces: run by hand"]
fn regroup_and_round_at_20000_faces() {
    let dir = crate::testapp::temp_folder("starbase-people-speed");
    std::fs::create_dir_all(&dir).unwrap();
    let ix = Index::open(&dir.join("index.sqlite")).unwrap();
    let c = ix.conn();
    c.execute_batch("BEGIN").unwrap();
    for p in 1..=PEOPLE {
        c.execute("INSERT INTO people(id, name, created) VALUES(?1, '', 0)", [p as i64]).unwrap();
    }
    for f in 0..FACES {
        // Of ten faces six are given by hand, two are guesses, two are with nobody (strangers).
        let (who, person, auto) = match f % 10 {
            0..=5 => (f % PEOPLE, Some((f % PEOPLE) as i64 + 1), 0),
            6 | 7 => (f % PEOPLE, Some((f % PEOPLE) as i64 + 1), 1),
            _ => (PEOPLE + f % 1500, None, 0),
        };
        let key = format!("k{f}");
        c.execute(
            "INSERT INTO photos(path, folder, name, size, mtime_ns, media, state, hash, thumb) VALUES (?1, 'f', ?1, 1, 1, 'image', 1, ?1, ?1)",
            [&key],
        )
        .unwrap();
        c.execute("INSERT INTO faces_done(thumb, model, detect) VALUES(?1, ?2, 2)", [&key, M]).unwrap();
        c.execute(
            "INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb, person, auto, hash) VALUES(?1, ?2, 0.1, 0.1, 0.2, 0.2, 0.95, 80.0, ?3, ?4, ?5, ?1)",
            params![key, M, faces::emb_to_blob(&emb(who, f)), person, auto],
        )
        .unwrap();
    }
    c.execute_batch("COMMIT").unwrap();
    drop(ix);
    let t = Instant::now();
    let lock = Mutex::new(Index::open(&dir.join("index.sqlite")).unwrap());
    eprintln!("SPEED open {:?}", t.elapsed());
    faces::regroup(&lock, M).unwrap();
    // A name: with this card, the faces that are there are only offered from here on.
    let id: i64 = lock.lock().unwrap().conn().query_row("SELECT MAX(id) FROM faces WHERE person IS NULL", [], |r| r.get(0)).unwrap();
    faces::name(&lock.lock().unwrap(), faces::Who::Loose(id), "ada", "Sam").unwrap();
    for run in 0..3 {
        let (all, wait) = timed(&lock, || {
            faces::regroup(&lock, M).unwrap();
        });
        eprintln!("SPEED regroup {run}: {all:?}, index held at most {wait:?}");
        let mut scan = Duration::ZERO;
        let (all, wait) = timed(&lock, || {
            let t = Instant::now();
            for k in 0..16 {
                let n = FACES + run * 16 + k;
                let found = Found { x: 0.1, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: emb(n % PEOPLE, n) };
                faces::keep(&lock.lock().unwrap(), &format!("n{n}"), M, &[found]).unwrap();
            }
            scan = t.elapsed();
            faces::regroup(&lock, M).unwrap();
        });
        eprintln!("SPEED round of 16 {run}: {all:?} (writing faces {scan:?}), index held at most {wait:?}");
    }
}
