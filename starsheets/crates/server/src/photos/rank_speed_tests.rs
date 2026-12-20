//! Card 341 (C0-7, C0-27): the best-copy pick and the face-to-person match give the same answers
//! as before, without the cubic / per-face recomputation. `old_*` are main's code, kept here.

use super::best_copy::*;
use super::faces::{self, PersonNorms};
use std::collections::{HashMap, HashSet};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn fact<T>(r: &mut Rng, make: impl Fn(&mut Rng) -> T) -> Fact<T> {
    match r.below(6) {
        0 => Fact::None,
        1 => Fact::Unread,
        _ => Fact::Rec(make(r)),
    }
}

fn random_version(r: &mut Rng, i: usize, few: bool) -> Version {
    let lv = if few { 2 } else { 6 };
    Version {
        // Keys may repeat in a group's order only by index; the tie-break uses the index too.
        key: format!("k{:03}", r.below(if few { 40 } else { 1000 }) + (i as u64 % 2)),
        mine: r.below(lv) == 0,
        owner: None,
        pixels: (1000 * (1 + r.below(lv) as u32), 1000),
        scan: if r.below(3) == 0 { None } else { Some(format!("s{}", r.below(3))) },
        quality: fact(r, |r| 80 + r.below(6) as u8),
        original: fact(r, |r| Original { yes: r.below(2) == 0, why: Vec::new(), software: None }),
        people: fact(r, |r| People { names: (0..r.below(2)).map(|n| format!("p{n}")).collect(), rating: None }),
        place: fact(r, |r| (r.below(3) as f64, 0.0)),
        notes: fact(r, |r| r.below(2) == 0),
        folder: [FolderKind::Inbox, FolderKind::Export, FolderKind::Downloads, FolderKind::Unsorted, FolderKind::Sorted][r.below(5) as usize],
        folders: 1,
        size: 1000 + r.below(lv) * 10,
        edit: false,
        // Card 368 S13b: fingerprints that are often equal (the path decides) or share a prefix.
        tie: format!("h:{}{:07}", r.below(2), r.below(lv)),
        // Card 368 S13b: dated (few days, so same-day pairs are common), undated, or unread.
        taken: match r.below(4) {
            0 => Fact::None,
            1 if r.below(4) == 0 => Fact::Unread,
            _ => Fact::Rec(format!("2014-03-{:02}T{:02}:{:02}:00", 1 + r.below(if few { 3 } else { 9 }), r.below(24), r.below(60))),
        },
    }
}

/// Check 10 as the owner stated it (20 Dec), written out on its own for the generated dates
/// ("YYYY-MM-DDThh:mm:ss", no zone, so the day is the first ten characters): the earlier DAY
/// wins, a date beats no date, the same day / no date on either / an unread side is a tie.
fn ref_taken(a: &Version, b: &Version) -> Option<std::cmp::Ordering> {
    use std::cmp::Ordering::{Greater, Less};
    match (&a.taken, &b.taken) {
        (Fact::Rec(x), Fact::Rec(y)) if x[..10] < y[..10] => Some(Greater),
        (Fact::Rec(x), Fact::Rec(y)) if x[..10] > y[..10] => Some(Less),
        (Fact::Rec(_), Fact::None) => Some(Greater),
        (Fact::None, Fact::Rec(_)) => Some(Less),
        _ => None,
    }
}

/// Which check decided `a` against `b` in the reference (None: a full tie), and whether `a` won.
/// Checks 1-9 are main's `check` (unchanged by S13b); check 10 is [`ref_taken`].
fn ref_decides(a: &Version, b: &Version) -> Option<(Check, bool)> {
    let list: &[Check] = if branch(a, b) == Branch::Same { &SAME } else { &RESAVE };
    list.iter().find_map(|&c| {
        let o = if c == Check::Oldest { ref_taken(a, b) } else { check(c, a, b) };
        match o {
            Some(std::cmp::Ordering::Greater) => Some((c, true)),
            Some(std::cmp::Ordering::Less) => Some((c, false)),
            _ => None,
        }
    })
}

fn ref_beats(a: &Version, b: &Version) -> bool {
    ref_decides(a, b).is_some_and(|(_, won)| won)
}

/// The reference pick (main's algorithm, card 341, with the owner's S13b rule): the first copy
/// in the NEUTRAL order (content fingerprint, then path, then index) that no copy beats; in a
/// circle, the most wins, then the neutral order. Also says whether it was a circle and whether
/// two or more copies shared the most wins there.
fn old_best(vs: &[Version]) -> (usize, bool, bool) {
    let n = vs.len();
    let mut by_key: Vec<usize> = (0..n).collect();
    by_key.sort_by(|&x, &y| vs[x].tie.cmp(&vs[y].tie).then(vs[x].key.cmp(&vs[y].key)).then(x.cmp(&y)));
    let beats = |i: usize, j: usize| ref_beats(&vs[i], &vs[j]);
    let mut circle = false;
    let mut tie = false;
    let best = by_key.iter().copied().find(|&i| (0..n).all(|j| j == i || !beats(j, i))).unwrap_or_else(|| {
        circle = true;
        let wins = |i: usize| (0..n).filter(|&j| j != i && beats(i, j)).count();
        let top = (0..n).map(wins).max().unwrap_or(0);
        tie = (0..n).filter(|&i| wins(i) == top).count() > 1;
        by_key
            .iter()
            .copied()
            .fold(None, |acc: Option<usize>, i| match acc {
                Some(a) if wins(a) >= wins(i) => Some(a),
                _ => Some(i),
            })
            .unwrap_or(0)
    });
    (best, circle, tie)
}

#[test]
fn rank_best_matches_main_over_random_groups() {
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    let (mut circles, mut ties, mut groups, mut singles) = (0, 0, 0, 0);
    // Card 368 S13b: the input really reaches check 10 and the neutral pick.
    let (mut dated, mut undated, mut same_day, mut by_date, mut same_print, mut neutral) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    for round in 0..1500u64 {
        let n = if round < 60 { 1 + round as usize } else { 1 + r.below(500) as usize };
        let n = if round % 3 == 0 { n.min(40) } else { n };
        let few = round % 2 == 0;
        let vs: Vec<Version> = (0..n).map(|i| random_version(&mut r, i, few)).collect();
        let (want, circle, tie) = old_best(&vs);
        for (i, v) in vs.iter().enumerate() {
            dated += matches!(v.taken, Fact::Rec(_)) as u32;
            undated += matches!(v.taken, Fact::None) as u32;
            if let Some(w) = vs.get(i + 1) {
                if let (Fact::Rec(x), Fact::Rec(y)) = (&v.taken, &w.taken) {
                    same_day += (x[..10] == y[..10]) as u32;
                }
                same_print += (v.tie == w.tie) as u32;
            }
        }
        for (j, w) in vs.iter().enumerate() {
            if j != want {
                match ref_decides(&vs[want], w) {
                    Some((Check::Oldest, _)) => by_date += 1,
                    None => neutral += 1,
                    _ => {}
                }
            }
        }
        let got = rank(&vs, None);
        assert_eq!(got.best, want, "round {round}, {n} copies");
        assert_eq!(got.order.len(), n);
        assert_eq!(got.order[0], want);
        // The order (and everything else) from main's own rank given that best: the whole answer
        // is the same, not only the pick.
        let reference = rank(&vs, Some(want));
        assert_eq!(got.order, reference.order, "round {round}, {n} copies: order");
        assert_eq!(got.won, reference.won, "round {round}: won");
        assert_eq!(got.only, reference.only, "round {round}: only");
        circles += circle as u32;
        ties += (circle && tie) as u32;
        singles += (n == 1) as u32;
        groups += 1;
    }
    // The circle path (every copy beaten) really ran, and ties/missing values were in the input.
    assert!(circles >= 5, "only {circles} of {groups} random groups were circles");
    assert!(ties >= 1, "no circle had two copies sharing the most wins ({circles} circles)");
    assert!(singles >= 1);
    let counts = format!(
        "dated {dated}, undated {undated}, same-day pairs {same_day}, decided by the date {by_date}, equal fingerprints {same_print}, full ties with the best {neutral}"
    );
    assert!(dated >= 1000 && undated >= 1000 && same_day >= 200 && by_date >= 200 && same_print >= 200 && neutral >= 200, "{counts}");
}

#[test]
fn rank_with_a_given_best_ignores_the_pick() {
    let mut r = Rng(7);
    let vs: Vec<Version> = (0..30).map(|i| random_version(&mut r, i, true)).collect();
    assert_eq!(rank(&vs, Some(17)).best, 17);
    assert_eq!(rank(&vs, Some(99)).best, rank(&vs, None).best, "a centre out of range is not used");
    assert_eq!(rank(&[], None).best, 0);
}

/// Main's `best_person`, verbatim.
fn old_best_person(emb: &[f32], people: &HashMap<i64, Vec<Vec<f32>>>, not: &HashSet<i64>) -> Option<(i64, f32)> {
    let mut best: Option<(i64, f32)> = None;
    for (p, protos) in people {
        if not.contains(p) {
            continue;
        }
        let s = protos.iter().map(|q| faces::similarity(emb, q)).fold(f32::MIN, f32::max);
        if best.is_none_or(|(_, bs)| s > bs) {
            best = Some((*p, s));
        }
    }
    best
}

fn vec_of(r: &mut Rng, dim: usize) -> Vec<f32> {
    match r.below(10) {
        0 => vec![0.0; dim],                             // a zero vector: similarity 0
        1 => (0..dim).map(|i| (i % 3) as f32).collect(), // repeats: ties
        _ => (0..dim).map(|_| (r.below(2001) as f32 - 1000.0) / 1000.0).collect(),
    }
}

#[test]
fn best_person_matches_main_bit_for_bit() {
    let mut r = Rng(0xDEAD_BEEF_1234_5678);
    for round in 0..400 {
        let dim = 1 + r.below(24) as usize;
        let mut people: HashMap<i64, Vec<Vec<f32>>> = HashMap::new();
        for p in 0..r.below(12) as i64 {
            // Some prototypes are the wrong length (the long way), some people have none.
            let mut protos = Vec::new();
            for _ in 0..r.below(5) {
                let d = if r.below(15) == 0 { dim + 1 } else { dim };
                protos.push(vec_of(&mut r, d));
            }
            people.insert(p * 7, protos);
        }
        let norms = PersonNorms::new(&people);
        for _ in 0..20 {
            let d = if r.below(20) == 0 { dim + 2 } else { dim };
            let emb = vec_of(&mut r, d);
            let mut keys: Vec<i64> = people.keys().copied().collect();
            keys.sort();
            let mut not = HashSet::new();
            for k in keys {
                if r.below(3) == 0 {
                    not.insert(k);
                }
            }
            let want = old_best_person(&emb, &people, &not);
            let got = faces::best_person(&emb, &people, &norms, &not);
            assert_eq!(want.map(|(p, s)| (p, s.to_bits())), got.map(|(p, s)| (p, s.to_bits())), "round {round}");
        }
    }
}

#[test]
fn best_person_with_nobody_or_everybody_taken_away_is_none() {
    let people: HashMap<i64, Vec<Vec<f32>>> = HashMap::from([(1, vec![vec![1.0, 0.0]])]);
    let norms = PersonNorms::new(&people);
    assert_eq!(faces::best_person(&[1.0, 0.0], &HashMap::new(), &PersonNorms::new(&HashMap::new()), &HashSet::new()), None);
    assert_eq!(faces::best_person(&[1.0, 0.0], &people, &norms, &HashSet::from([1])), None);
    assert_eq!(faces::best_person(&[1.0, 0.0], &people, &norms, &HashSet::new()).map(|x| x.0), Some(1));
}

fn median(v: &mut [f64]) -> (f64, f64) {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    (v[v.len() / 2], v[v.len() * 3 / 4] - v[v.len() / 4])
}

/// By hand, release, on an idle box: `cargo test --release -p starsheets-server rank_speed -- --ignored --nocapture`.
#[test]
#[ignore]
fn rank_speed_timing() {
    use std::time::Instant;
    let mut r = Rng(42);
    // A 500-copy group where nobody is unbeaten (the cubic path), and an ordinary one.
    let mut circle = None;
    for _ in 0..2000 {
        let vs: Vec<Version> = (0..500).map(|i| random_version(&mut r, i, true)).collect();
        if old_best(&vs).1 {
            circle = Some(vs);
            break;
        }
    }
    let vs = circle.expect("a 500-copy circle");
    let (mut o, mut n) = (Vec::new(), Vec::new());
    for _ in 0..12 {
        let t = Instant::now();
        let a = old_best(&vs).0;
        o.push(t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        let b = rank(&vs, None).best;
        n.push(t.elapsed().as_secs_f64() * 1e3);
        assert_eq!(a, b);
    }
    println!("500-copy circle, pick only (old) vs whole rank (new), ms: old {:?} new {:?}", median(&mut o), median(&mut n));
    // 100k photos' worth of faces against 200 people with 5 prototypes of 128 numbers.
    let people: HashMap<i64, Vec<Vec<f32>>> = (0..200).map(|p| (p, (0..5).map(|_| vec_of(&mut r, 128)).collect())).collect();
    let norms = PersonNorms::new(&people);
    let embs: Vec<Vec<f32>> = (0..2000).map(|_| vec_of(&mut r, 128)).collect();
    let none = HashSet::new();
    let (mut o, mut n) = (Vec::new(), Vec::new());
    for _ in 0..12 {
        let t = Instant::now();
        let a: Vec<_> = embs.iter().map(|e| old_best_person(e, &people, &none)).collect();
        o.push(t.elapsed().as_secs_f64() * 1e3 / 2000.0 * 100_000.0);
        let t = Instant::now();
        let b: Vec<_> = embs.iter().map(|e| faces::best_person(e, &people, &norms, &none)).collect();
        n.push(t.elapsed().as_secs_f64() * 1e3 / 2000.0 * 100_000.0);
        assert_eq!(a.len(), b.len());
    }
    println!("best_person for 100k faces, ms: old {:?} new {:?}", median(&mut o), median(&mut n));
}

/// TEMPORARY diagnostic (card 368 S13b relay 3; removed in the next commit): where main's
/// key-order pick and rank() differ on undated groups, print three such groups.
#[test]
fn diag_s13b_where_the_old_reference_differs() {
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    let mut out = Vec::new();
    for round in 0..1500u64 {
        let n = if round < 60 { 1 + round as usize } else { 1 + r.below(500) as usize };
        let n = if round % 3 == 0 { n.min(40) } else { n };
        let few = round % 2 == 0;
        let vs: Vec<Version> = (0..n)
            .map(|i| {
                // Main's generator, verbatim (the same random stream as the failing run).
                let lv = if few { 2 } else { 6 };
                Version {
                    key: format!("k{:03}", r.below(if few { 40 } else { 1000 }) + (i as u64 % 2)),
                    mine: r.below(lv) == 0,
                    owner: None,
                    pixels: (1000 * (1 + r.below(lv) as u32), 1000),
                    scan: if r.below(3) == 0 { None } else { Some(format!("s{}", r.below(3))) },
                    quality: fact(&mut r, |r| 80 + r.below(6) as u8),
                    original: fact(&mut r, |r| Original { yes: r.below(2) == 0, why: Vec::new(), software: None }),
                    people: fact(&mut r, |r| People { names: (0..r.below(2)).map(|n| format!("p{n}")).collect(), rating: None }),
                    place: fact(&mut r, |r| (r.below(3) as f64, 0.0)),
                    notes: fact(&mut r, |r| r.below(2) == 0),
                    folder: [FolderKind::Inbox, FolderKind::Export, FolderKind::Downloads, FolderKind::Unsorted, FolderKind::Sorted]
                        [r.below(5) as usize],
                    folders: 1,
                    size: 1000 + r.below(lv) * 10,
                    edit: false,
                    tie: format!("h:{:08}", r.below(lv)),
                    taken: Fact::None,
                }
            })
            .collect();
        let mut by_key: Vec<usize> = (0..n).collect();
        by_key.sort_by(|&x, &y| vs[x].key.cmp(&vs[y].key).then(x.cmp(&y)));
        let beats = |i: usize, j: usize| compare(&vs[i], &vs[j]).winner == Win::A;
        let wins = |i: usize| (0..n).filter(|&j| j != i && beats(i, j)).count();
        let old = by_key.iter().copied().find(|&i| (0..n).all(|j| j == i || !beats(j, i))).unwrap_or_else(|| {
            by_key
                .iter()
                .copied()
                .fold(None, |acc: Option<usize>, i| match acc {
                    Some(a) if wins(a) >= wins(i) => Some(a),
                    _ => Some(i),
                })
                .unwrap_or(0)
        });
        let new = rank(&vs, None).best;
        if old != new && out.len() < 3 {
            // (count kept small)
            let f = |v: &Version| {
                format!(
                    "key {} print {} mine {} px {:?} scan {:?} q {:?} orig {:?} people {:?} place {:?} notes {:?} folder {:?} size {} taken {:?}",
                    v.key, v.tie, v.mine, v.pixels, v.scan, v.quality, v.original, v.people, v.place, v.notes, v.folder, v.size, v.taken
                )
            };
            out.push(format!(
                "round {round} ({n} copies): main's key order picks #{old} [{}], rank picks #{new} [{}]; compare(old,new) = {:?}; wins old {} new {}",
                f(&vs[old]),
                f(&vs[new]),
                compare(&vs[old], &vs[new]),
                wins(old),
                wins(new)
            ));
        }
    }
    panic!("DIAG {} groups differ: {}", out.len(), out.join(" || "));
}
