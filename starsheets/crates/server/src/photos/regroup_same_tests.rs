//! Card 552: grouping compares sixteen faces at once and leaves out groups that didn't grow. No
//! face may land anywhere else because of it, so whole plans are held against the grouping of
//! before ([`super::regroup_reference`]) on many random small libraries, all from fixed seeds.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use rusqlite::params;

use super::face_sums::Packed;
use super::faces::{self, Found, Snapshot, Thresholds, Tuning, similarity};
use super::index::Index;
use super::regroup_reference as before;

const MODEL: &str = "auraface";

thread_local! {
    /// How many groups [`faces::plan`] left out of a turn because they didn't grow.
    pub static SKIPPED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    /// True once in `n` times.
    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
    /// -1 to 1.
    fn part(&mut self) -> f32 {
        self.below(2001) as f32 / 1000.0 - 1.0
    }
}

/// What can be wrong with a face's numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Odd {
    Nan,
    Infinite,
    /// The sum of squares is more than an `f32` holds.
    Huge,
    Tiny,
    Zero,
    Empty,
    OtherLength,
}
const ODD: [Odd; 7] = [Odd::Nan, Odd::Infinite, Odd::Huge, Odd::Tiny, Odd::Zero, Odd::Empty, Odd::OtherLength];

fn spoil(r: &mut Rng, v: &mut Vec<f32>, odd: Odd) {
    let at = r.below(v.len());
    match odd {
        Odd::Nan => v[at] = f32::NAN,
        Odd::Infinite => v[at] = if r.one_in(2) { f32::INFINITY } else { f32::NEG_INFINITY },
        Odd::Huge => v.iter_mut().for_each(|x| *x *= 1e25),
        Odd::Tiny => v.iter_mut().for_each(|x| *x *= 1e-22),
        Odd::Zero => v.fill(0.0),
        Odd::Empty => v.clear(),
        Odd::OtherLength if r.one_in(2) && v.len() > 1 => v.truncate(at.max(1)),
        Odd::OtherLength => v.push(r.part()),
    }
}

/// Faces of a few different people. `whole`: only -1, 0 and 1, so many are equally alike.
struct Faces {
    centres: Vec<Vec<f32>>,
    whole: bool,
    noise: f32,
    odd: Vec<Odd>,
}

impl Faces {
    fn new(r: &mut Rng) -> Faces {
        let whole = r.one_in(3);
        let dim = 1 + r.below(if whole { 5 } else { 40 });
        let centres = (0..2 + r.below(9)).map(|_| (0..dim).map(|_| if whole { r.below(3) as f32 - 1.0 } else { r.part() }).collect()).collect();
        let odd = match r.below(4) {
            0 => vec![ODD[r.below(ODD.len())]],
            1 => ODD.to_vec(),
            _ => Vec::new(),
        };
        Faces { centres, whole, noise: 0.2 + r.below(100) as f32 / 100.0, odd }
    }

    fn one(&self, r: &mut Rng) -> Vec<f32> {
        let mut v = self.centres[r.below(self.centres.len())].clone();
        if self.whole {
            if r.one_in(3) {
                let at = r.below(v.len());
                v[at] = r.below(3) as f32 - 1.0;
            }
        } else {
            v.iter_mut().for_each(|x| *x += self.noise * r.part());
        }
        if !self.odd.is_empty() && r.one_in(8) {
            let odd = self.odd[r.below(self.odd.len())];
            spoil(r, &mut v, odd);
        }
        v
    }
}

/// A line that two of these faces are exactly on, half of the time.
fn line(r: &mut Rng, all: &[Vec<f32>], usual: f32) -> f32 {
    let sim = similarity(&all[r.below(all.len())], &all[r.below(all.len())]);
    if r.one_in(2) && sim.is_finite() { sim } else { usual }
}

struct Library {
    snap: Snapshot,
    t: Thresholds,
    tuning: Tuning,
    /// Clustered at once.
    most: usize,
}

fn library(seed: u64) -> Library {
    let r = &mut Rng(seed);
    let faces = Faces::new(r);
    let n = 1 + r.below(140);
    let mut snap = Snapshot::default();
    let mut all: Vec<Vec<f32>> = Vec::new();
    let people = r.below(6) as i64;
    for p in 1..=people {
        // More than one block of sixteen, too; now and then nobody's face at all.
        let of: Vec<Vec<f32>> = (0..r.below(40)).map(|_| faces.one(r)).collect();
        all.extend(of.iter().cloned());
        snap.people.insert(p, of);
        let pics = (0..r.below(4)).map(|_| format!("pic{}", r.below(n))).collect();
        snap.person_pics.insert(p, pics);
    }
    let pictures = 1 + r.below(n);
    for i in 0..n {
        let id = (n - i) as i64;
        let emb = if i > 0 && r.one_in(7) { snap.loose[r.below(i)].1.clone() } else { faces.one(r) };
        all.push(emb.clone());
        let good = !r.one_in(8);
        if !good && r.one_in(2) {
            snap.weak.insert(id);
        }
        snap.loose.push((id, emb, good));
        if !r.one_in(20) {
            snap.pic.insert(id, format!("pic{}", r.below(pictures)));
        }
        if people > 0 && r.one_in(6) {
            snap.not.insert(id, (0..1 + r.below(2)).map(|_| 1 + r.below(people as usize) as i64).collect());
        }
        if people > 0 && r.one_in(6) {
            snap.asked_only.insert(id, if r.one_in(2) { None } else { Some(1 + r.below(people as usize) as i64) });
        }
    }
    let t = Thresholds { group_cut: 1.0 - line(r, &all, 0.45), suggest: line(r, &all, 0.4), auto: line(r, &all, 0.6) };
    Library { snap, t, tuning: Tuning { weak_join: r.one_in(3) }, most: 1 + r.below(30) }
}

fn plans_agree(l: &Library, what: &str) {
    let want = before::plan_with(&l.snap, l.t, l.tuning, l.most);
    let got = faces::plan_turns(&l.snap, l.t, l.tuning, l.most);
    assert_eq!(got, want, "{what}, {:?}, {} at once", l.t, l.most);
}

#[test]
fn random_libraries_are_grouped_exactly_as_before() {
    before::MET.set(before::Met::default());
    SKIPPED.set(0);
    let (mut on_line, mut joined, mut offered, mut grouped) = (0, 0, 0, 0);
    for seed in 0..4000 {
        let l = library(seed);
        plans_agree(&l, &format!("library {seed}"));
        for (id, person, offer, group) in faces::plan_turns(&l.snap, l.t, l.tuning, l.most) {
            joined += person.is_some() as usize;
            offered += offer.is_some() as usize;
            grouped += group.is_some() as usize;
            let own = person.and_then(|p| l.snap.people.get(&p));
            let emb = &l.snap.loose[l.snap.loose.len() - id as usize].1;
            on_line += own.is_some_and(|of| of.iter().any(|q| similarity(emb, q) == l.t.auto)) as usize;
        }
    }
    // The libraries really held what this is about.
    let (met, skipped) = (before::MET.get(), SKIPPED.get());
    println!("{met:?}; groups left out {skipped}; joined a person {joined}, exactly on the line {on_line}, offered {offered}, in a group {grouped}");
    assert!(met.joined > 1000 && met.at_cut > 100 && met.same_picture > 100 && met.tie > 100 && met.not_a_number > 100, "{met:?}");
    assert!(skipped > 1000, "only {skipped} groups were left out of a turn");
    assert!(joined > 1000 && on_line > 100 && offered > 1000 && grouped > 1000, "{joined} {on_line} {offered} {grouped}");
}

/// "Not a number" against the first group keeps a face out of every other group, also in a later
/// turn in which only the other group grew. (Left out then, the first group would no longer stop
/// the face, and it would join where it doesn't today.)
#[test]
fn a_group_with_an_infinite_number_still_keeps_faces_out() {
    let inf = f32::INFINITY;
    let embs: Vec<Vec<f32>> = vec![
        vec![1.0, 0.0, inf],
        vec![1.0, 0.0],
        // Two numbers: with a third one, 0 times infinity against the first is "not a number" too.
        vec![0.0, 1.0],
        vec![0.0, 1.0],
        // The second turn: the group of the two above grows; the next four are clustered.
        vec![0.0, 1.0],
        vec![-1.0, 0.0, 0.0],
        vec![0.0, -1.0, 0.0],
        vec![0.0, 0.0, 1.0],
        vec![0.0, 0.0, -1.0],
        vec![0.0, 1.0, 0.0],
    ];
    let n = embs.len() as i64;
    let loose = embs.into_iter().enumerate().map(|(i, e)| (n - i as i64, e, true)).collect();
    let t = Thresholds { group_cut: 0.3, suggest: 0.5, auto: 0.7 };
    let l = Library { snap: Snapshot { loose, ..Snapshot::default() }, t, tuning: Tuning::default(), most: 4 };
    plans_agree(&l, "infinite");
    let plan = faces::plan_turns(&l.snap, l.t, l.tuning, l.most);
    let group = |id: i64| plan.iter().find(|r| r.0 == id).unwrap().3;
    assert!(group(10).is_some() && group(10) == group(9), "control: the first group is one");
    assert!(group(8).is_some() && group(8) == group(7) && group(7) == group(6), "control: the second one grew");
    assert_eq!(group(1), None);
}

/// Every single comparison, sixteen at once and one at a time: the same to the last bit.
#[test]
fn sixteen_at_once_are_the_same_numbers_as_one_at_a_time() {
    let same = |a: f32, b: f32| a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan();
    let mut r = Rng(552);
    for round in 0..600 {
        let dim = 1 + r.below(70);
        let one = |r: &mut Rng| {
            let mut v: Vec<f32> = (0..dim).map(|_| r.part()).collect();
            if r.one_in(6) {
                let odd = ODD[r.below(5)];
                spoil(r, &mut v, odd);
            }
            v
        };
        let rows: Vec<Vec<f32>> = (0..1 + r.below(50)).map(|_| one(&mut r)).collect();
        let a = one(&mut r);
        let packed = Packed::new(&rows).unwrap();
        let from = r.below(rows.len() + 1);
        let got: Vec<(usize, f32)> = packed.similarities(&a, super::face_sums::norm2(&a), from).collect();
        assert_eq!(got.iter().map(|x| x.0).collect::<Vec<_>>(), (from..rows.len()).collect::<Vec<_>>(), "round {round}");
        for (j, sim) in got {
            assert!(same(sim, similarity(&a, &rows[j])), "round {round}, row {j}: {sim}");
        }
    }
    assert!(Packed::new(&[]).is_none() && Packed::new(&[vec![]]).is_none() && Packed::new(&[vec![1.0], vec![1.0, 2.0]]).is_none());
}

/// The bits a comparison of 512 numbers gives, worked out outside Rust, one addition after the
/// other (from the last to the first it would end in 0c). A processor or compiler that adds
/// otherwise fails here.
#[test]
fn the_sum_is_the_same_on_every_processor() {
    let v = |s: usize| -> Vec<f32> { (0..512).map(|i| (i * s % 1000) as f32 / 1000.0 - 0.5).collect() };
    let (a, b) = (v(7919), v(104729));
    let packed = Packed::new(&vec![b; 17]).unwrap();
    assert_eq!(packed.dots(&a, 0).map(f32::to_bits), [0xc085c706; 16]);
    let na = super::face_sums::norm2(&a);
    assert_eq!((na.to_bits(), packed.norm(16).to_bits()), (0x422b4957, 0x422acbae));
    assert!(packed.similarities(&a, na, 0).all(|(_, sim)| sim.to_bits() == 0xbdc83a25));
}

fn index() -> Mutex<Index> {
    let dir = crate::testapp::temp_folder("starbase-regroup-same");
    std::fs::create_dir_all(&dir).unwrap();
    Mutex::new(Index::open(&dir.join("index.sqlite")).unwrap())
}

/// A face exactly as like one person as another goes to the one the map happens to give first, and
/// that differs per reading of the index: so it was before card 552. Two readings can therefore
/// only be compared without such faces; one reading ([`plans_agree`]) with them.
#[test]
fn between_equally_alike_people_chance_decided_before_too() {
    let t = Thresholds { group_cut: 0.3, suggest: 0.5, auto: 0.7 };
    let mut chosen = HashSet::new();
    for _ in 0..60 {
        let people = (1..=2).map(|p| (p, vec![vec![1.0, 0.0]])).collect();
        let snap = Snapshot { loose: vec![(1, vec![1.0, 0.0], true)], people, ..Snapshot::default() };
        let l = Library { snap, t, tuning: Tuning::default(), most: 4 };
        plans_agree(&l, "a draw");
        chosen.insert(before::plan_with(&l.snap, t, l.tuning, l.most)[0].1);
    }
    assert_eq!(chosen, HashSet::from([Some(1), Some(2)]));
}

/// The way the worker does it: from the index, with only the pictures the accounts chose, and
/// what is then written.
#[test]
fn accounts_with_chosen_folders_get_the_same_groups_as_before() {
    let (mut with_person, mut in_group, mut left_out) = (0, 0, 0);
    for seed in 0..60 {
        let r = &mut Rng(9000 + seed);
        let lock = index();
        // No face equally like two people: see `between_equally_alike_people_chance_decided_before_too`.
        let faces_of = loop {
            let f = Faces::new(r);
            if !f.whole && f.centres[0].len() >= 8 {
                break Faces { odd: Vec::new(), ..f };
            }
        };
        let pictures = 20 + r.below(40);
        let mut accounts: Vec<HashSet<String>> = vec![HashSet::new(); 3];
        {
            let ix = lock.lock().unwrap();
            for p in 1..=3 {
                ix.conn().execute("INSERT INTO people(id, name, created) VALUES(?1, '', 0)", [p]).unwrap();
            }
            for k in 0..pictures {
                let thumb = format!("h{k}");
                let found: Vec<Found> = (0..1 + r.below(4))
                    .map(|j| {
                        let score = if r.one_in(8) { 0.7 } else { 0.95 };
                        Found { x: 0.2 * j as f32, y: 0.1, w: 0.1, h: 0.1, score, px: 80.0, emb: faces_of.one(r) }
                    })
                    .collect();
                faces::keep(&ix, &thumb, MODEL, &found).unwrap();
                // Folders overlap, and some pictures are in nobody's.
                accounts.iter_mut().for_each(|a| _ = r.one_in(3) && a.insert(thumb.clone()));
            }
            let ids: Vec<i64> = {
                let mut st = ix.conn().prepare("SELECT id FROM faces ORDER BY id").unwrap();
                st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
            };
            for id in &ids {
                let p = 1 + r.below(3) as i64;
                match r.below(8) {
                    0 | 1 => ix.conn().execute("UPDATE faces SET person = ?2, auto = 0 WHERE id = ?1", params![id, p]).unwrap(),
                    2 => ix.conn().execute("UPDATE faces SET person = ?2, auto = 1 WHERE id = ?1", params![id, p]).unwrap(),
                    3 => ix.conn().execute("INSERT INTO face_not(face, person) VALUES(?1, ?2)", params![id, p]).unwrap(),
                    _ => 0,
                };
            }
            if r.one_in(2) {
                super::same_faces::answered(ix.conn()).unwrap();
                let half = ids[ids.len() / 2];
                ix.conn().execute("UPDATE face_answered SET upto = ?1", [half]).unwrap();
            }
        }
        let everybody: HashSet<String> = accounts.iter().flatten().cloned().collect();
        let chosen: Vec<Option<&HashSet<String>>> = accounts.iter().chain([&everybody]).map(Some).chain([None]).collect();
        for active in chosen {
            let snap = faces::snapshot_in(&lock.lock().unwrap(), MODEL, active).unwrap();
            let t = faces::thresholds(MODEL);
            let small = Library { snap, t, tuning: Tuning::default(), most: 1 + r.below(20) };
            plans_agree(&small, &format!("index {seed}"));
            let want: HashMap<i64, _> =
                before::plan_with(&small.snap, t, Tuning::default(), faces::MAX_GROUP).into_iter().map(|p| (p.0, (p.1, p.2, p.3))).collect();
            faces::regroup_in(&lock, MODEL, active).unwrap();
            let ix = lock.lock().unwrap();
            let mut st = ix.conn().prepare("SELECT id, person, suggest, grp FROM faces").unwrap();
            let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?)))).unwrap();
            for (id, row) in rows.map(Result::unwrap) {
                let Some(plan) = want.get(&id) else {
                    left_out += 1;
                    continue;
                };
                with_person += plan.0.is_some() as usize;
                in_group += plan.2.is_some() as usize;
                assert_eq!(&row, plan, "index {seed}, face {id}");
            }
        }
    }
    println!("with a person {with_person}, in a group {in_group}, not regrouped {left_out}");
    assert!(with_person > 500 && in_group > 500 && left_out > 500, "{with_person} {in_group} {left_out}");
}

/// Made-up faces: person `c`'s own direction with noise from `k`; about 200 of the 512 numbers count.
fn made_up(c: u64, k: u64) -> Vec<f32> {
    let dir = |seed: u64| -> Vec<f32> {
        let mut r = Rng(seed);
        let v: Vec<f32> = (0..512).map(|i| (0..6).map(|_| r.part()).sum::<f32>() * (-(i as f32) / 200.0).exp()).collect();
        let l = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        v.into_iter().map(|x| x / l).collect()
    };
    let q = 0.74 + 0.16 * Rng(k * 104729 + 77).below(1000) as f32 / 1000.0;
    dir(1000 + c * 7919).iter().zip(dir(k * 7919 + 13)).map(|(a, b)| q * a + (1.0 - q * q).sqrt() * b).collect()
}

/// By hand, release, on an idle box; `PAIRS=10000x12,100000x3`: plans of so many made-up faces (two
/// per picture, 25 named people; a third are strangers seen once), before and now in turn.
#[test]
#[ignore]
fn regroup_speed() {
    let seconds = |f: &dyn Fn() -> faces::Plan| {
        let t = std::time::Instant::now();
        let p = f();
        (t.elapsed().as_secs_f64(), p)
    };
    for part in std::env::var("PAIRS").unwrap_or("2000x3".into()).split(',') {
        let (n, pairs) = part.split_once('x').map(|(n, p)| (n.parse::<usize>().unwrap(), p.parse::<usize>().unwrap())).unwrap();
        let mut r = Rng(42);
        let mut who: Vec<(usize, u64)> = Vec::new();
        for c in 100.. {
            if who.len() >= n {
                break;
            }
            // 1 in 5 is seen more often: many a few times, few up to 400 times.
            let size = if r.one_in(5) { (2000 / (1 + r.below(1000))).clamp(2, 400) } else { 1 };
            let at = r.below(n);
            (0..size).for_each(|_| who.push((if size < 20 { at + r.below(200) } else { r.below(n) }, c)));
        }
        who.truncate(n);
        who.sort();
        let mut snap = Snapshot::default();
        for p in 1..=25 {
            snap.people.insert(p, (0..64).map(|k| made_up(p as u64, 900_000_000 + p as u64 * 1000 + k)).collect());
        }
        for (i, (_, c)) in who.iter().enumerate() {
            // 1 in 12 is a new face of a named person.
            let c = if i % 12 == 0 { 1 + i as u64 / 12 % 25 } else { *c };
            let id = (n - i) as i64;
            snap.loose.push((id, made_up(c, i as u64), i % 10 != 9));
            snap.pic.insert(id, format!("h{}", i / 2));
        }
        let t = faces::thresholds(MODEL);
        let (mut old, mut new) = (Vec::new(), Vec::new());
        for k in 0..pairs {
            let was = || seconds(&|| before::plan_with(&snap, t, Tuning::default(), faces::MAX_GROUP));
            let is = || seconds(&|| faces::plan(&snap, t));
            let ((a, x), (b, y)) = if k % 2 == 0 {
                let a = was();
                (a, is())
            } else {
                let b = is();
                (was(), b)
            };
            assert_eq!(x, y, "{n} faces, pair {k}");
            old.push(a);
            new.push(b);
            eprintln!("REGROUP {n} pair {k}: before {a:.2} s, now {b:.2} s, load {}", std::fs::read_to_string("/proc/loadavg").unwrap().trim());
        }
        let sum = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            format!("median {:.2} s ({:.2} to {:.2})", v[v.len() / 2], v[0], v[v.len() - 1])
        };
        eprintln!("REGROUP {n}, {pairs} pairs, 0 plans differ: before {}, now {}", sum(&mut old), sum(&mut new));
    }
}
