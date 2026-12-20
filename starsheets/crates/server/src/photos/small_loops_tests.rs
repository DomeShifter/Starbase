//! Card 341: three loops that rescanned everything (the "Not duplicates" check per candidate pair,
//! the star-group search restarting at 0, the work queue's hurry). Each new version gives exactly
//! the old answer on random input (the old code is kept below as the reference), and a 20k-item
//! run finishes; the timing comparisons are #[ignore]d (run with --ignored --nocapture).

use super::best_copy::{Fact, FolderKind, Version};
use super::lookalike_route::{apart_units, stars};
use super::*;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

fn rank(pixels: u64) -> Version {
    Version {
        key: format!("{pixels:06}"),
        mine: true,
        owner: None,
        pixels: (pixels as u32, 1),
        scan: None,
        quality: Fact::None,
        original: Fact::None,
        people: Fact::None,
        place: Fact::None,
        notes: Fact::None,
        folder: FolderKind::Sorted,
        folders: 1,
        size: 1000,
        edit: false,
        tie: String::new(),
        taken: super::best_copy::Fact::None,
    }
}

// ---------------------------------------------------------------- marked_apart

fn sorted(a: &str, b: &str) -> (String, String) {
    if a <= b { (a.to_string(), b.to_string()) } else { (b.to_string(), a.to_string()) }
}

/// The old per-pair check, verbatim.
fn marked_apart_old(thumbs: &[Vec<String>], gone: &HashSet<(String, String)>, ua: usize, ub: usize) -> bool {
    thumbs[ua].iter().any(|x| thumbs[ub].iter().any(|y| gone.contains(&sorted(x, y))))
}

fn world(r: &mut Rng, units: usize, keys: u64, marks: usize) -> (Vec<Vec<String>>, HashSet<(String, String)>) {
    let thumbs: Vec<Vec<String>> = (0..units).map(|_| (0..r.below(4)).map(|_| format!("t{}", r.below(keys))).collect()).collect();
    let mut gone = HashSet::new();
    for _ in 0..marks {
        let (a, b) = (format!("t{}", r.below(keys + 3)), format!("t{}", r.below(keys + 3)));
        gone.insert(sorted(&a, &b));
    }
    (thumbs, gone)
}

#[test]
fn apart_units_equals_the_old_pair_check_on_random_worlds() {
    let mut r = Rng(0x341_0001);
    for round in 0..300 {
        let units = 2 + r.below(14) as usize;
        let keys = 2 + r.below(20);
        let marks = r.below(30) as usize;
        let (thumbs, gone) = world(&mut r, units, keys, marks);
        let refs: Vec<&[String]> = thumbs.iter().map(|t| t.as_slice()).collect();
        let apart = apart_units(&refs, &gone);
        for a in 0..units {
            for b in 0..units {
                assert_eq!(apart.contains(&(a, b)), marked_apart_old(&thumbs, &gone, a, b), "round {round} units {a},{b}");
            }
        }
    }
}

#[test]
fn apart_units_ignores_an_unsorted_mark_like_the_old_check() {
    let thumbs = vec![vec!["a".to_string()], vec!["b".to_string()]];
    let gone: HashSet<(String, String)> = [("b".to_string(), "a".to_string())].into();
    let refs: Vec<&[String]> = thumbs.iter().map(|t| t.as_slice()).collect();
    assert!(!marked_apart_old(&thumbs, &gone, 0, 1));
    assert!(apart_units(&refs, &gone).is_empty());
}

#[test]
fn apart_units_at_20k_pictures() {
    let mut r = Rng(0x341_0002);
    let n = 20_000;
    let thumbs: Vec<Vec<String>> = (0..n).map(|i| vec![format!("t{i}"), format!("u{i}")]).collect();
    let gone: HashSet<(String, String)> = (0..n / 2).map(|i| sorted(&format!("t{}", 2 * i), &format!("u{}", 2 * i + 1))).collect();
    let refs: Vec<&[String]> = thumbs.iter().map(|t| t.as_slice()).collect();
    let apart = apart_units(&refs, &gone);
    assert_eq!(apart.len(), n); // both directions of 10k marks
    for _ in 0..2000 {
        let (a, b) = (r.below(n as u64) as usize, r.below(n as u64) as usize);
        assert_eq!(apart.contains(&(a, b)), marked_apart_old(&thumbs, &gone, a, b), "{a},{b}");
    }
}

// ---------------------------------------------------------------- stars

/// The old `stars`, verbatim (the search for the next group starts at 0 every time).
fn stars_old(ranks: &[Version], edges: &[(usize, usize)]) -> Vec<(usize, Vec<usize>)> {
    use super::best_copy::ranked;
    let mut adj: Vec<HashSet<usize>> = vec![HashSet::new(); ranks.len()];
    for &(a, b) in edges {
        if a != b && a < ranks.len() && b < ranks.len() {
            adj[a].insert(b);
            adj[b].insert(a);
        }
    }
    let mut left: Vec<bool> = adj.iter().map(|s| !s.is_empty()).collect();
    let mut out = Vec::new();
    while let Some(start) = (0..ranks.len()).find(|&i| left[i] && adj[i].iter().any(|&j| left[j])) {
        let (mut part, mut stack, mut seen) = (Vec::new(), vec![start], HashSet::from([start]));
        while let Some(i) = stack.pop() {
            part.push(i);
            for &j in &adj[i] {
                if left[j] && seen.insert(j) {
                    stack.push(j);
                }
            }
        }
        part.sort_unstable();
        let best = ranked(ranks, &part).first().copied().unwrap_or(start);
        let mut members: Vec<usize> = adj[best].iter().copied().filter(|&j| left[j]).collect();
        members.sort_unstable();
        let members = ranked(ranks, &members);
        left[best] = false;
        for &m in &members {
            left[m] = false;
        }
        if !members.is_empty() {
            out.push((best, members));
        }
    }
    out
}

#[test]
fn stars_equals_the_old_search_on_random_graphs() {
    let mut r = Rng(0x341_0003);
    for round in 0..400 {
        let n = 1 + r.below(30) as usize;
        let ranks: Vec<Version> = (0..n).map(|_| rank(r.below(6) * 10)).collect(); // many ties
        let edges: Vec<(usize, usize)> = (0..r.below(50)).map(|_| (r.below(n as u64 + 2) as usize, r.below(n as u64 + 2) as usize)).collect();
        assert_eq!(stars(&ranks, &edges), stars_old(&ranks, &edges), "round {round}: n {n}, edges {edges:?}");
    }
}

#[test]
fn stars_at_20k_pictures() {
    let n = 20_000;
    let ranks: Vec<Version> = (0..n).map(|i| rank((i % 97) as u64)).collect();
    // 10k separate pairs and one long chain through the last 2k.
    let mut edges: Vec<(usize, usize)> = (0..9000).map(|i| (2 * i, 2 * i + 1)).collect();
    edges.extend((18_000..n - 1).map(|i| (i, i + 1)));
    let got = stars(&ranks, &edges);
    assert!(got.len() >= 9000);
    assert_eq!(got, stars_old(&ranks, &edges));
}

#[test]
#[ignore = "timing: run with --ignored --nocapture"]
fn stars_speed_at_20k() {
    let n = 20_000;
    let ranks: Vec<Version> = (0..n).map(|i| rank((i % 97) as u64)).collect();
    let edges: Vec<(usize, usize)> = (0..n / 2).map(|i| (2 * i, 2 * i + 1)).collect();
    let t = std::time::Instant::now();
    let a = stars(&ranks, &edges);
    let new = t.elapsed();
    let t = std::time::Instant::now();
    let b = stars_old(&ranks, &edges);
    println!("stars 20k: new {new:?}, old {:?}", t.elapsed());
    assert_eq!(a, b);
}

// ---------------------------------------------------------------- the work queue

/// The old queue (enqueue + pop), verbatim.
#[derive(Default)]
struct OldQueue {
    order: VecDeque<String>,
    set: HashSet<String>,
}
impl OldQueue {
    fn push(&mut self, p: String, urgent: bool) {
        if urgent {
            if self.set.contains(&p) {
                self.order.retain(|x| *x != p);
            }
            self.order.push_front(p.clone());
            self.set.insert(p);
        } else if self.set.insert(p.clone()) {
            self.order.push_back(p);
        }
    }
    fn pop(&mut self) -> Option<String> {
        let p = self.order.pop_front()?;
        self.set.remove(&p);
        Some(p)
    }
}

#[test]
fn queue_gives_the_old_order_on_random_requests() {
    for seed in 1..=60u64 {
        let mut r = Rng(0x341_1000 + seed);
        let (mut old, mut new) = (OldQueue::default(), Queue::default());
        for step in 0..400 {
            match r.below(5) {
                0 => assert_eq!(new.pop(), old.pop(), "seed {seed} step {step}"),
                k => {
                    let p = format!("f{}", r.below(25));
                    old.push(p.clone(), k >= 3);
                    new.push(p, k >= 3);
                }
            }
            assert_eq!(new.waiting(), old.set.len(), "seed {seed} step {step}: waiting");
        }
        loop {
            let (a, b) = (new.pop(), old.pop());
            assert_eq!(a, b, "seed {seed}: drain");
            if a.is_none() {
                break;
            }
        }
        assert_eq!(new.waiting(), 0);
    }
}

#[test]
fn queue_retain_drops_a_folder_like_before() {
    let mut q = Queue::default();
    for p in ["a/1", "b/1", "a/2", "b/2"] {
        q.push(p.to_string(), false);
    }
    q.push("a/2".to_string(), true);
    q.retain(|p| !p.starts_with("a/"));
    assert_eq!(q.waiting(), 2);
    assert_eq!((q.pop().as_deref(), q.pop().as_deref(), q.pop()), (Some("b/1"), Some("b/2"), None));
}

#[test]
fn queue_with_20k_waiting_hurried_in_reverse() {
    let n = 20_000;
    let (mut old, mut new) = (OldQueue::default(), Queue::default());
    for i in 0..n {
        old.push(format!("p{i}"), false);
        new.push(format!("p{i}"), false);
    }
    // Every picture hurried, last first: each hurry used to rescan the whole queue.
    for i in (0..n).rev().step_by(2) {
        old.push(format!("p{i}"), true);
        new.push(format!("p{i}"), true);
    }
    assert_eq!(new.waiting(), n);
    assert!(new.order.len() <= 2 * n + 64, "dead entries stay bounded");
    for _ in 0..n {
        assert_eq!(new.pop(), old.pop());
    }
    assert_eq!(new.pop(), None);
}

#[test]
#[ignore = "timing: run with --ignored --nocapture"]
fn queue_speed_at_20k() {
    let n = 20_000;
    let (mut old, mut new) = (OldQueue::default(), Queue::default());
    for i in 0..n {
        old.push(format!("p{i}"), false);
        new.push(format!("p{i}"), false);
    }
    let t = std::time::Instant::now();
    for i in (0..n).rev() {
        new.push(format!("p{i}"), true);
    }
    let a = t.elapsed();
    let t = std::time::Instant::now();
    for i in (0..n).rev() {
        old.push(format!("p{i}"), true);
    }
    println!("hurry 20k: new {a:?}, old {:?}", t.elapsed());
}
