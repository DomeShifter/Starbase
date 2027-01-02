//! Card 552: what the later runs change. Random made-up libraries come in round by round, once grouped
//! after every round (as before) and once when [`Owed`] says so, with the real functions. The sizes
//! are 1 in 50: a round has one face that counts as 50, the limits are [`RECHECK`] and [`MOST`].
//!
//! Some doubtful faces do end up elsewhere. Held here: no answered face ever changes; while People is
//! used nothing differs; no more wrong joins in all; nothing differs among people who are clearly apart.

use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::faces::{self, Found, Who};
use super::index::Index;
use super::owed::Owed;

const MODEL: &str = "auraface";
const SCALE: usize = 50;
const RECHECK: usize = 1000 / SCALE;
const MOST: usize = 3000 / SCALE;
const DIM: usize = 48;
const NAMED: usize = 5;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn from(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() * n as f64) as usize
    }
    fn noise(&mut self, size: f64) -> Vec<f64> {
        (0..DIM).map(|_| size * (-2.0 * (1.0 - self.next()).ln()).sqrt() * (self.next() * std::f64::consts::TAU).cos()).collect()
    }
}
fn unit(v: Vec<f64>) -> Vec<f64> {
    let l = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    v.into_iter().map(|x| x / l).collect()
}
fn plus(a: &[f64], times: f64, b: &[f64]) -> Vec<f64> {
    a.iter().zip(b).map(|(a, b)| times * a + b).collect()
}

/// How People is used while the pictures come in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Use {
    Not,
    /// Opened; answers come once the worker has had its turn.
    Calm,
    /// Half of the answers come before that.
    AtOnce,
}

/// What somebody answers in People; always about the same faces, by number, and always the truth.
#[derive(Clone, Copy, Debug)]
enum Act {
    /// The face is its person (a stranger's isn't the named person given here).
    Tell(usize, usize),
    Hide(usize),
    /// Names the face with its group.
    Name(usize),
    /// Joins two people by mistake, and undoes it two rounds later.
    Merge(usize),
}

struct Lib {
    examples: Vec<(usize, Vec<f32>)>,
    /// Who is on each face (a stranger: [`NAMED`] and up) and its numbers.
    faces: Vec<(usize, Vec<f32>)>,
    /// Round -> the answer, and whether it comes before the worker's turn.
    acts: HashMap<usize, (Act, bool)>,
    restarts: BTreeSet<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// Many strangers look like a named person.
    Hard,
    /// Nobody was made to look like anybody, but by chance some do a little.
    Chance,
    /// Nobody looks like anybody.
    Apart,
}

fn library(seed: u64, n: usize, kind: Kind, used: Use) -> Lib {
    let hard = kind == Kind::Hard;
    let mut r = Rng(seed * 7919 + 1);
    let mut all: Vec<Vec<f64>> = Vec::new();
    for _ in 0..NAMED + 3 + r.below(22) {
        let mut v = unit(r.noise(1.0));
        if kind == Kind::Apart {
            for o in &all {
                let like: f64 = o.iter().zip(&v).map(|(a, b)| a * b).sum();
                v = plus(o, -like, &v);
            }
        }
        all.push(unit(v));
    }
    let own = all.split_off(NAMED);
    let named = all;
    let f32s = |v: Vec<f64>| unit(v).into_iter().map(|x| x as f32).collect::<Vec<f32>>();
    let examples = (0..NAMED * 8).map(|i| (i / 8, f32s(plus(&named[i / 8], 1.0, &r.noise(if hard { 0.11 } else { 0.04 }))))).collect();
    let strangers: Vec<_> = own
        .iter()
        .map(|own| {
            let like = if hard { r.from(0.4, 1.1) } else { 0.0 };
            unit(plus(&named[r.below(NAMED)], like, own))
        })
        .collect();
    let share = r.from(0.2, 0.8);
    let faces = (0..n)
        .map(|_| {
            let who = if r.next() < share { r.below(NAMED) } else { NAMED + r.below(strangers.len()) };
            let middle = if who < NAMED { &named[who] } else { &strangers[who - NAMED] };
            let size = if hard { r.from(0.08, 0.16) } else { 0.04 };
            (who, f32s(plus(middle, 1.0, &r.noise(size))))
        })
        .collect();
    let (mut does, mut restarts) = (HashMap::new(), BTreeSet::new());
    for at in 10..n {
        if used != Use::Not && r.below(25) == 0 {
            let (f, p) = (r.below(at), r.below(NAMED));
            let act = match r.below(5) {
                0 | 1 => Act::Tell(f, p),
                2 => Act::Hide(f),
                3 => Act::Name(f),
                _ => Act::Merge(p),
            };
            does.insert(at, (act, used == Use::AtOnce && r.below(2) == 0));
        }
        if used != Use::Not && r.below(60) == 0 {
            restarts.insert(at);
        }
    }
    Lib { examples, faces, acts: does, restarts }
}

/// (id, person, by itself, question, group, hidden)
type Row = (i64, Option<i64>, i64, Option<i64>, Option<i64>, i64);
fn rows(ix: &Index) -> Vec<Row> {
    let mut st = ix.conn().prepare("SELECT id, person, auto, suggest, grp, hidden FROM faces ORDER BY id").unwrap();
    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).unwrap().map(Result::unwrap).collect()
}
/// The faces somebody answered (id, person, hidden) and "not this person".
type Answered = (Vec<(i64, Option<i64>, i64)>, Vec<(i64, i64)>);
fn answered(ix: &Index) -> Answered {
    let own = rows(ix).into_iter().filter(|r| r.1.is_some() && r.2 == 0 || r.5 >= faces::IGNORED).map(|r| (r.0, r.1, r.5)).collect();
    let mut st = ix.conn().prepare("SELECT face, person FROM face_not ORDER BY face, person").unwrap();
    (own, st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect())
}

/// One library on its way in.
struct Import {
    lock: Mutex<Index>,
    /// None: a run after every round, as before.
    owed: Option<Owed>,
    now: Instant,
    runs: usize,
    /// Person -> who that really is.
    people: HashMap<i64, usize>,
    /// The id of face 0.
    first: i64,
    recheck: usize,
}

impl Import {
    fn begin(examples: &[(usize, Vec<f32>)], later: bool) -> Import {
        let dir = crate::testapp::temp_folder("starbase-owed-compare");
        std::fs::create_dir_all(&dir).unwrap();
        let ix = Index::open(&dir.join("index.sqlite")).unwrap();
        ix.conn().execute_batch("PRAGMA synchronous = OFF").unwrap();
        let mut me = Import {
            lock: Mutex::new(ix),
            owed: later.then(Owed::default),
            now: Instant::now(),
            runs: 0,
            people: HashMap::new(),
            first: 0,
            recheck: RECHECK,
        };
        for (i, (_, e)) in examples.iter().enumerate() {
            me.keep(&format!("example{i}"), e);
        }
        let ix = me.lock.lock().unwrap();
        for who in examples.iter().map(|e| e.0).collect::<BTreeSet<_>>() {
            let ids: Vec<i64> = (1..).zip(examples).filter(|(_, e)| e.0 == who).map(|(id, _)| id).collect();
            let p = faces::name(&ix, Who::Loose(ids[0]), "ada", &format!("P{who}")).unwrap();
            faces::mark(&ix, &ids[1..], faces::IGNORED).unwrap();
            assert_eq!(faces::assign(&ix, &ids[1..], p).unwrap(), ids.len() - 1);
            me.people.insert(p, who);
        }
        me.first = examples.len() as i64 + 1;
        drop(ix);
        me
    }
    fn keep(&self, thumb: &str, e: &[f32]) {
        let f = Found { x: 0.1, y: 0.1, w: 0.4, h: 0.4, score: 0.95, px: 80.0, emb: e.to_vec() };
        faces::keep(&self.lock.lock().unwrap(), thumb, MODEL, &[f]).unwrap();
    }
    /// One run; no answer may change.
    fn run(&mut self) {
        let before = answered(&self.lock.lock().unwrap());
        faces::regroup_sized(&self.lock, MODEL, None, self.recheck, MOST).unwrap();
        assert!(before == answered(&self.lock.lock().unwrap()), "a run changed an answered face");
        self.runs += 1;
    }
    /// The runs of a worker's turn.
    fn turn(&mut self, people: bool, answered: bool) {
        let now = self.now;
        if let Some(mut o) = self.owed.take() {
            let asked = faces::rechecks_asked(&self.lock.lock().unwrap(), MODEL, self.recheck).unwrap();
            o.turn(now, people || asked, answered, &[(MODEL, None)], |_, _| {
                self.run();
                true
            });
            o.end(&self.lock.lock().unwrap());
            self.owed = Some(o);
        } else if answered {
            self.run();
        }
    }
    /// A round with one face.
    fn round(&mut self, thumb: &str, e: &[f32], people: bool) {
        if let Some(o) = &mut self.owed {
            o.note(&self.lock.lock().unwrap());
        }
        self.keep(thumb, e);
        // So little that only the other limits count.
        self.now += Duration::from_secs(1);
        if let Some(o) = &mut self.owed {
            // A round of 16 pictures, 32 faces at most: 50 faces stand for 25 pictures.
            o.round(self.now, SCALE / 2, SCALE, BTreeSet::from([MODEL.to_string()]), true);
            self.turn(people, false);
        } else {
            self.run();
        }
    }
    fn end(&mut self) {
        if let Some(mut o) = self.owed.take() {
            assert!(o.rest(self.now, &[(MODEL, None)], |_, _| {
                self.run();
                true
            }));
            let ix = self.lock.lock().unwrap();
            o.end(&ix);
            assert!(faces::setting(&ix, super::owed::KEY).is_none());
        }
    }
    fn restart(&mut self) {
        if self.owed.is_some() {
            let o = Owed::start(&self.lock.lock().unwrap(), self.now);
            let again = o.any();
            self.owed = Some(o);
            self.turn(false, again);
        }
    }
    /// Gives what an Undo needs.
    fn act(&mut self, act: Act, lib: &Lib) -> Option<i64> {
        let ix = self.lock.lock().unwrap();
        let person = |people: &HashMap<i64, usize>, who| people.iter().filter(|p| *p.1 == who).map(|p| *p.0).min();
        let is = |f: usize, p: i64| {
            let id = [self.first + f as i64];
            faces::mark(&ix, &id, faces::IGNORED).unwrap();
            faces::assign(&ix, &id, p).unwrap();
            id[0]
        };
        match act {
            Act::Tell(f, p) => {
                let who = lib.faces[f].0;
                let p = person(&self.people, if who < NAMED { who } else { p })?;
                let id = is(f, p);
                if who >= NAMED {
                    faces::remove(&ix, Who::Person(p), id).unwrap();
                }
            }
            Act::Hide(f) => {
                faces::mark(&ix, &[self.first + f as i64], faces::IGNORED).unwrap();
            }
            Act::Name(f) => {
                let face = faces::faces(&ix, MODEL).unwrap().into_iter().find(|x| x.id == self.first + f as i64)?;
                if face.person.is_none() {
                    let p = faces::name(&ix, Who::of(&face).unwrap(), "ada", &format!("Q{f}")).unwrap();
                    self.people.entry(p).or_insert(lib.faces[f].0);
                }
            }
            Act::Merge(a) => {
                let (a, b) = (person(&self.people, a)?, person(&self.people, (a + 1) % NAMED)?);
                return faces::merge_many(&ix, "ada", &[Who::Person(a)], Who::Person(b)).ok().map(|m| m.1);
            }
        }
        None
    }
    fn whole(lib: &Lib, later: bool, always_people: bool) -> Import {
        let mut me = Import::begin(&lib.examples, later);
        let (mut open, mut undo) = (0, None);
        for (i, (_, e)) in lib.faces.iter().enumerate() {
            let mut people = always_people || i < open;
            if let Some(&(act, at_once)) = lib.acts.get(&i)
                && undo.is_none()
            {
                // People is opened; the answer comes at once, or after the worker's next turn.
                (open, people) = (i + 5, true);
                if !at_once {
                    me.turn(true, false);
                }
                undo = me.act(act, lib).map(|r| (i + 2, r));
                me.turn(true, true);
            }
            if let Some((at, record)) = undo
                && at == i
            {
                faces::undo(&me.lock.lock().unwrap(), "ada", record).unwrap();
                undo = None;
                me.turn(people, true);
            }
            if lib.restarts.contains(&i) {
                me.restart();
            }
            me.round(&format!("new{i}"), e, people);
        }
        me.end();
        me
    }
    fn rows(&self) -> Vec<Row> {
        rows(&self.lock.lock().unwrap())
    }
    fn joined(&self) -> usize {
        self.rows().iter().filter(|r| r.0 >= self.first && r.2 == 1 && r.1.is_some()).count()
    }
    /// The faces that joined a person they are not.
    fn wrong(&self, lib: &Lib) -> BTreeSet<i64> {
        let who = |id: i64| lib.faces[(id - self.first) as usize].0;
        let mut rows = self.rows();
        rows.retain(|r| r.0 >= self.first && r.2 == 1 && r.1.is_some_and(|p| self.people.get(&p) != Some(&who(r.0))));
        rows.into_iter().map(|r| r.0).collect()
    }
}

#[derive(Debug, Default)]
struct Sum {
    differ: usize,
    /// Wrong joins with a run after every round, and now.
    before: usize,
    now: usize,
    /// Faces that joined the person they are.
    right_before: usize,
    right_now: usize,
    often: usize,
    seldom: usize,
}

/// (a) is held inside [`Import::run`].
fn compare(seeds: std::ops::Range<u64>, n: usize, kind: Kind, used: Use) -> Sum {
    let next = std::sync::atomic::AtomicU64::new(seeds.start);
    let all = Mutex::new((Sum::default(), Vec::<f64>::new(), [0; 2]));
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if seed >= seeds.end {
                        break;
                    }
                    let lib = library(seed, n, kind, used);
                    let (old, new) = (Import::whole(&lib, false, false), Import::whole(&lib, true, false));
                    let (a, b) = (old.wrong(&lib), new.wrong(&lib));
                    let (sum, each, only) = &mut *all.lock().unwrap();
                    sum.differ += old.rows().iter().zip(new.rows()).filter(|(a, b)| a.1 != b.1).count();
                    (sum.before, sum.now) = (sum.before + a.len(), sum.now + b.len());
                    (sum.often, sum.seldom) = (sum.often + old.runs, sum.seldom + new.runs);
                    (sum.right_before, sum.right_now) = (sum.right_before + old.joined() - a.len(), sum.right_now + new.joined() - b.len());
                    each.push(b.len() as f64 - a.len() as f64);
                    *only = [only[0] + a.difference(&b).count(), only[1] + b.difference(&a).count()];
                }
            });
        }
    });
    let (sum, each, only) = all.into_inner().unwrap();
    // How much the difference in wrong joins would vary with other libraries.
    let mean = each.iter().sum::<f64>() / each.len() as f64;
    let chance = each.iter().map(|d| (d - mean).powi(2)).sum::<f64>().sqrt();
    eprintln!(
        "COMPARED {kind:?}, People {used:?}: {} libraries, {} faces, {sum:?}; wrong only before {}, only now {}; difference in wrong joins {:+} (chance +-{chance:.0})",
        each.len(),
        each.len() * n,
        only[0],
        only[1],
        sum.now as i64 - sum.before as i64
    );
    sum
}

fn libraries(ordinary: u64) -> u64 {
    std::env::var("OWED_LIBRARIES").map_or(ordinary, |v| v.parse().unwrap())
}

/// (c) In all of them together; a few libraries more or less say nothing about one kind.
#[test]
fn no_more_wrong_joins_in_all() {
    let (mut before, mut now) = (0, 0);
    for (kind, used) in [
        (Kind::Hard, Use::Not),
        (Kind::Hard, Use::Calm),
        (Kind::Hard, Use::AtOnce),
        (Kind::Chance, Use::Not),
        (Kind::Chance, Use::Calm),
        (Kind::Chance, Use::AtOnce),
    ] {
        let s = compare(100_000..100_000 + libraries(8), 300, kind, used);
        assert!(s.seldom < s.often, "control: fewer runs");
        (before, now) = (before + s.before, now + s.now);
    }
    eprintln!("COMPARED in all: wrong joins {before} -> {now}");
    assert!(before > 0 && now <= before, "wrong joins {before} -> {now}");
}

/// A joined face from before an answer that drops out of its person in one run stays out for good.
/// With fewer runs fewer would drop out, the wrong ones too.
#[test]
fn nothing_differs_while_faces_from_before_an_answer_are_looked_at_again() {
    let (all, mut seen) = (libraries(4).min(300), 0);
    for seed in 0..all {
        let lib = library(3000 + seed, 150, Kind::Hard, Use::Not);
        let [old, new] = [false, true].map(|later| {
            let mut me = Import::begin(&lib.examples, later);
            me.recheck = 10_000;
            for (i, (_, e)) in lib.faces.iter().enumerate() {
                if i == 30 {
                    super::same_faces::answered(me.lock.lock().unwrap().conn()).unwrap();
                }
                me.round(&format!("new{i}"), e, i < 30);
            }
            me.end();
            // Without such a face left the runs were put off, as they may be.
            let to_the_end = faces::rechecks_asked(&me.lock.lock().unwrap(), MODEL, me.recheck).unwrap();
            to_the_end.then(|| me.rows())
        });
        if let Some(old) = old {
            assert!(new == Some(old), "library {seed}");
            seen += 1;
        }
    }
    assert!(seen * 2 > all, "control: {seen} of {all}");
}

/// (b)
#[test]
fn while_people_is_used_nothing_differs() {
    for seed in 0..libraries(4).min(300) {
        let lib = library(101_000 + seed, 150, Kind::Hard, Use::AtOnce);
        let (old, new) = (Import::whole(&lib, false, true), Import::whole(&lib, true, true));
        assert!(old.rows() == new.rows(), "library {seed}");
    }
}

/// (d)
#[test]
fn nothing_differs_among_people_clearly_apart() {
    for used in [Use::Not, Use::Calm] {
        assert_eq!(compare(102_000..102_000 + libraries(4), 200, Kind::Apart, used).differ, 0, "People {used:?}");
    }
    compare(102_000..102_000 + libraries(4), 200, Kind::Apart, Use::AtOnce);
}

/// A stranger on four older pictures, thousands of Ann's, the stranger again (looking a little like
/// Ben), more of Ann's. In one run the stranger's faces lie too far apart to be grouped, and the last
/// one joins Ben; looked at in time, it stays with the others.
#[test]
fn a_stranger_between_thousands_of_others_does_not_join() {
    let axis = |parts: &[(usize, f32)]| {
        let mut v = vec![0.0; 40];
        parts.iter().for_each(|(i, x)| v[*i] = *x);
        v
    };
    let stranger = |like: f32, k: usize| axis(&[(0, like), (2, 0.72), (k, (1.0 - like * like - 0.72f32 * 0.72).sqrt())]);
    let ann = |k: usize| axis(&[(1, 0.8), (8 + k % 30, 0.6)]);
    for later in [false, true] {
        let mut me = Import::begin(&[(0, axis(&[(0, 1.0)])), (1, axis(&[(1, 1.0)]))], later);
        for k in 0..4 {
            me.round(&format!("x{k}"), &stranger(0.40, 3 + k), true);
        }
        (0..70).for_each(|k| me.round(&format!("a{k}"), &ann(k), false));
        me.round("x", &stranger(0.58, 7), false);
        (70..95).for_each(|k| me.round(&format!("a{k}"), &ann(k), false));
        me.end();
        let all = me.rows();
        assert!(all[2 + 4].1.is_some(), "control: Ann's join");
        assert_eq!(all[2 + 4 + 70].1, None, "later {later}: the stranger joined somebody");
    }
}
