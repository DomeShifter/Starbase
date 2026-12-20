//! Card 368 S13b option B: check 10 ("Earliest date taken") picks the best copy INSIDE a set of
//! identical copies and fills the Compare row, but never chooses a group's centre: which pictures
//! form a group stays exactly as on main (the save time). The fixture `lookalike_shape_main.txt`
//! was printed by this same scene on pure origin/main (3865fd88), before option B.

use super::best_copy::*;
use super::lookalike_route::{stars, stars_with_sets};

/// A seeded scene: N versions that tie on checks 1-9 (the saved-again branch), save times with
/// many ties (then path order decides), dates taken drawn independently (some missing), random
/// look-alike edges and identical-copy links. Same numbers on main and on the branch.
pub(super) const SEEDS: u64 = 12;
pub(super) const N: usize = 40;

struct Lcg(u64);
impl Lcg {
    fn next(&mut self, m: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % m
    }
}

/// Pictures (key, saved seconds, date taken), look-alike edges, identical links.
#[allow(clippy::type_complexity)]
pub(super) fn scene(seed: u64) -> (Vec<(String, i64, Option<String>)>, Vec<(usize, usize)>, Vec<(usize, usize)>) {
    let mut r = Lcg(seed * 7919 + 1);
    let pics = (0..N)
        .map(|i| {
            let saved = 1_600_000_000 + r.next(6) as i64 * 1000;
            let taken = if r.next(5) == 0 { None } else { Some(format!("2015-03-{:02}T10:00:00", 1 + r.next(28))) };
            (format!("{seed}.{i:02}"), saved, taken)
        })
        .collect();
    let mut edges = Vec::new();
    for i in 0..N {
        for _ in 0..2 {
            let j = r.next(N as u64) as usize;
            if j != i {
                edges.push((i, j));
            }
        }
    }
    let same = (0..6).map(|_| (r.next(N as u64) as usize, r.next(N as u64) as usize)).filter(|(a, b)| a != b).collect();
    (pics, edges, same)
}

/// One line per group, in the order built: "best>other members sorted".
pub(super) fn groups_text(keys: &[String], groups: &[(usize, Vec<usize>)]) -> String {
    let mut out = String::new();
    for (b, m) in groups {
        let mut ms: Vec<&str> = m.iter().map(|&i| keys[i].as_str()).collect();
        ms.sort_unstable();
        out.push_str(&format!("{}>{}\n", keys[*b], ms.join(" ")));
    }
    out
}

const NOW: &str = "2026-12-20T12:00:00";
const MAIN: &str = include_str!("lookalike_shape_main.txt");

/// Ties on checks 1-9 with every other one; check 10 then decides by the date taken.
fn ver(key: &str, saved: i64, taken: Option<&str>) -> Version {
    Version {
        key: key.into(),
        mine: true,
        owner: None,
        pixels: (6000, 4000),
        scan: Some(format!("scan-{key}")),
        quality: Fact::Rec(95),
        original: Fact::Rec(Original { yes: true, why: Vec::new(), software: None }),
        people: Fact::None,
        place: Fact::None,
        notes: Fact::Rec(true),
        folder: FolderKind::Sorted,
        folders: 1,
        size: 5_000_000,
        edit: false,
        oldest_s: saved,
        taken: taken_of([taken], false, NOW),
    }
}

/// The identical set of each picture (union-find over `same`), as a label per picture.
fn set_of(n: usize, same: &[(usize, usize)]) -> Vec<usize> {
    let mut up: Vec<usize> = (0..n).collect();
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            i = up[i];
        }
        i
    }
    for &(a, b) in same {
        let (ra, rb) = (root(&mut up, a), root(&mut up, b));
        up[ra.max(rb)] = ra.min(rb);
    }
    (0..n).map(|i| root(&mut up, i)).collect()
}

/// Acceptance 1: on scenes where the date order and the save-time order disagree, the groups and
/// each group's members are IDENTICAL to main's; only the best copy may move, and only to an
/// identical copy of main's best (the one taken first). Mutant SHAPE (the centre picked by the
/// date taken) is caught here.
#[test]
fn option_b_groups_and_members_are_main_s_under_date_disorder() {
    let main: Vec<&str> = MAIN.lines().collect();
    let (mut got_lines, mut disagree, mut reshaped, mut moved) = (Vec::new(), 0, 0, 0);
    for seed in 0..SEEDS {
        let (pics, edges, same) = scene(seed);
        let keys: Vec<String> = pics.iter().map(|p| p.0.clone()).collect();
        let ranks: Vec<Version> = pics.iter().map(|(k, s, t)| ver(k, *s, t.as_deref())).collect();
        // The scene is not blind: dates and save times disagree on many linked pairs ...
        disagree +=
            edges.iter().filter(|&&(a, b)| by_taken(&ranks[a], &ranks[b]).is_some_and(|o| o != ranks[b].oldest_s.cmp(&ranks[a].oldest_s))).count();
        // ... and centres picked by the date would reshape groups (what #1352 at 025c9afc did).
        let blind: Vec<Version> = ranks.iter().map(|v| Version { taken: Fact::Unread, ..v.clone() }).collect();
        let by_date = groups_text(&keys, &stars(&ranks, &edges));
        let by_save = groups_text(&keys, &stars(&blind, &edges));
        reshaped += by_save.lines().filter(|l| !by_date.lines().any(|d| d == *l)).count();
        let sets = set_of(pics.len(), &same);
        let id = |k: &str| keys.iter().position(|x| x == k).unwrap();
        for (b, m) in stars_with_sets(&ranks, &edges, &same) {
            let line = groups_text(&keys, &[(b, m.clone())]);
            let Some(want) = main.get(got_lines.len()) else { panic!("seed {seed}: more groups than main: {line}") };
            let (wb, wm) = want.split_once('>').unwrap();
            let mut want_all: Vec<&str> = wm.split(' ').filter(|s| !s.is_empty()).chain([wb]).collect();
            let mut got_all: Vec<&str> = m.iter().map(|&i| keys[i].as_str()).chain([keys[b].as_str()]).collect();
            want_all.sort_unstable();
            got_all.sort_unstable();
            assert_eq!(got_all, want_all, "seed {seed}: group {} has other members than on main", got_lines.len());
            if keys[b] != wb {
                moved += 1;
                assert_eq!(sets[b], sets[id(wb)], "seed {seed}: the best moved outside main's identical set: {line} vs {want}");
                let set: Vec<usize> = (0..keys.len()).filter(|&i| sets[i] == sets[b]).collect();
                assert_eq!(ranked(&ranks, &set)[0], b, "seed {seed}: the new best is the set's best by the date taken");
            }
            got_lines.push(line);
        }
    }
    assert_eq!(got_lines.len(), main.len(), "the number of groups differs from main");
    let members: usize = main.iter().map(|l| l.split(['>', ' ']).filter(|s| !s.is_empty()).count()).sum();
    eprintln!(
        "option B scene: {} groups, {members} pictures in groups (as main), {disagree} linked pairs where date and save time disagree, {reshaped} groups a date centre would reshape, {moved} bests moved inside an identical set",
        main.len()
    );
    assert!(disagree >= 20 && reshaped >= 5, "the scene must make date and save time disagree: {disagree} pairs, {reshaped} reshaped");
    assert!(moved >= 1, "no identical set ever moved its best: the date rule inside a set is not exercised");
}

/// Inside a set of identical copies the best copy is the one taken first, while the group (the
/// star around the set) is chosen by the save time: z was taken first of all but saved last, so
/// z stays a member of the group around the set {x, y}, whose best is y (taken before x).
#[test]
fn option_b_best_copy_inside_an_identical_set_follows_the_date_taken() {
    const T: i64 = 1_600_000_000;
    let ranks =
        [ver("x", T, Some("2016-02-02T10:00:00")), ver("y", T + 100, Some("2013-05-16T10:00:00")), ver("z", T + 200, Some("2010-01-01T10:00:00"))];
    let got = stars_with_sets(&ranks, &[(0, 2)], &[(0, 1)]);
    assert_eq!(got.len(), 1, "{got:?}");
    let (best, mut members) = got[0].clone();
    members.sort_unstable();
    assert_eq!((best, members), (1, vec![0, 2]), "best = y (the set's copy taken first); members x and z, as on main");
    // A set of identical copies alone: the copy taken first is the best, the save time does not decide.
    let got = stars_with_sets(&ranks[..2], &[], &[(0, 1)]);
    assert_eq!(got, vec![(1, vec![0])]);
    // Same day: the save time decides (x saved first).
    let same_day = [ver("x", T, Some("2013-05-16T18:00:00")), ver("y", T + 100, Some("2013-05-16T08:00:00"))];
    assert_eq!(stars_with_sets(&same_day, &[], &[(0, 1)]), vec![(0, vec![1])]);
}
