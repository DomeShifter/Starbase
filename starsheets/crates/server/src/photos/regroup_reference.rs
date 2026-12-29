//! Grouping as it was before card 552, word for word (only [`MAX_GROUP`] is an argument, `most`,
//! and [`attach`] counts what it met): what [`super::regroup_same_tests`] holds today's against.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use super::faces::{Plan, Snapshot, Thresholds, Tuning, similarity};

/// What the comparisons with groups already made met, so a test can tell its input was worth it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Met {
    pub joined: usize,
    /// Joined exactly at the cut.
    pub at_cut: usize,
    /// Would have joined that group, but for a face of it in the same picture.
    pub same_picture: usize,
    /// Two groups equally like the face.
    pub tie: usize,
    pub not_a_number: usize,
}

thread_local! { pub static MET: Cell<Met> = Cell::default(); }

fn met(f: impl Fn(&mut Met)) {
    let mut m = MET.get();
    f(&mut m);
    MET.set(m);
}

/// Average-linkage (UPGMA) grouping of `embs`, cut at distance `cut` (1 − cosine similarity):
/// a group label for each item (labels are 0.. in no particular order). Uses the
/// nearest-neighbour chain, O(n²) time and memory.
/// [`average_linkage`] where two items with the same `pics` entry (faces from one picture) are
/// never in one group: one person is never twice in the same picture (card 182 step 7b: with
/// every NASA face labelled, the 0.75 cut put Armstrong with the man beside him in his photo).
/// Their distance is infinite, so every average over a group holding both is too.
pub fn average_linkage_apart(embs: &[Vec<f32>], pics: &[Option<&str>], cut: f32) -> Vec<usize> {
    let n = embs.len();
    if n == 0 {
        return Vec::new();
    }
    let mut d = vec![0f32; n * n];
    for i in 0..n {
        for j in i + 1..n {
            let same_pic = matches!((pics.get(i), pics.get(j)), (Some(Some(a)), Some(Some(b))) if a == b);
            let v = if same_pic { f32::INFINITY } else { 1.0 - similarity(&embs[i], &embs[j]) };
            d[i * n + j] = v;
            d[j * n + i] = v;
        }
    }
    let mut size = vec![1usize; n];
    let mut active = vec![true; n];
    let mut left = n;
    let mut chain: Vec<usize> = Vec::new();
    let mut merges: Vec<(usize, usize, f32)> = Vec::with_capacity(n - 1);
    while left > 1 {
        if chain.is_empty() {
            chain.push(active.iter().position(|a| *a).unwrap_or(0));
        }
        let (a, b) = loop {
            let a = chain[chain.len() - 1];
            let prev = if chain.len() >= 2 { Some(chain[chain.len() - 2]) } else { None };
            // Ties go to the previous link, so the chain always ends.
            let mut best = prev.map(|p| (p, d[a * n + p]));
            for k in 0..n {
                if k != a && active[k] && best.is_none_or(|(_, bd)| d[a * n + k] < bd) {
                    best = Some((k, d[a * n + k]));
                }
            }
            let (b, _) = best.unwrap_or((a, 0.0));
            if Some(b) == prev {
                chain.truncate(chain.len() - 2);
                break (a, b);
            }
            chain.push(b);
        };
        merges.push((a, b, d[a * n + b]));
        let (sa, sb) = (size[a] as f32, size[b] as f32);
        for k in 0..n {
            if active[k] && k != a && k != b {
                let v = (sa * d[a * n + k] + sb * d[b * n + k]) / (sa + sb);
                d[a * n + k] = v;
                d[k * n + a] = v;
            }
        }
        size[a] += size[b];
        active[b] = false;
        left -= 1;
    }
    // Average linkage is monotone: the merges at or under the cut are exactly the flat groups.
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    for (a, b, dist) in merges {
        if dist <= cut {
            let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
            parent[rb] = ra;
        }
    }
    let mut label: HashMap<usize, usize> = HashMap::new();
    (0..n)
        .map(|i| {
            let r = find(&mut parent, i);
            let next = label.len();
            *label.entry(r).or_insert(next)
        })
        .collect()
}

/// The squared length of every named person's prototypes, worked out once for a whole plan
/// (card 341, C0-27: `best_person` recomputed each prototype's length for every face).
pub struct PersonNorms(HashMap<i64, Vec<f32>>);

/// The sum of squares in the same order [`similarity`] adds it, so the values are identical.
fn norm2(v: &[f32]) -> f32 {
    let mut n = 0.0f32;
    for x in v {
        n += x * x;
    }
    n
}

impl PersonNorms {
    pub fn new(people: &HashMap<i64, Vec<Vec<f32>>>) -> Self {
        PersonNorms(people.iter().map(|(p, protos)| (*p, protos.iter().map(|q| norm2(q)).collect())).collect())
    }
}

/// [`similarity`] with both squared lengths known; the same operations in the same order for
/// vectors of equal length (anything else goes the long way).
fn similarity_with(a: &[f32], na: f32, b: &[f32], nb: f32) -> f32 {
    if a.len() != b.len() {
        return similarity(a, b);
    }
    let mut d = 0.0f32;
    for (x, y) in a.iter().zip(b) {
        d += x * y;
    }
    if na == 0.0 || nb == 0.0 { 0.0 } else { d / (na.sqrt() * nb.sqrt()) }
}

/// What a face matches among named people: `(person, similarity)` of the best one, leaving out
/// the people it was taken away from. `norms` must come from the same `people`.
pub fn best_person(emb: &[f32], people: &HashMap<i64, Vec<Vec<f32>>>, norms: &PersonNorms, not: &HashSet<i64>) -> Option<(i64, f32)> {
    let na = norm2(emb);
    let mut best: Option<(i64, f32)> = None;
    for (p, protos) in people {
        if not.contains(p) {
            continue;
        }
        let ns = norms.0.get(p).filter(|v| v.len() == protos.len());
        let s = protos
            .iter()
            .enumerate()
            .map(|(k, q)| match ns {
                Some(ns) => similarity_with(emb, na, q, ns[k]),
                None => similarity(emb, q),
            })
            .fold(f32::MIN, f32::max);
        if best.is_none_or(|(_, bs)| s > bs) {
            best = Some((*p, s));
        }
    }
    best
}

/// [`plan`] with the measured changes of `tuning`.
pub fn plan_with(s: &Snapshot, t: Thresholds, tuning: Tuning, most: usize) -> Plan {
    let n = s.loose.len();
    let pic = |i: usize| s.pic.get(&s.loose[i].0).map(String::as_str);
    // People a face can't be: taken away from them, or already confirmed in the same picture.
    let nots: Vec<HashSet<i64>> = (0..n)
        .map(|i| {
            let mut v = s.not.get(&s.loose[i].0).cloned().unwrap_or_default();
            if let Some(pc) = pic(i) {
                v.extend(s.person_pics.iter().filter(|(_, ps)| ps.contains(pc)).map(|(p, _)| *p));
            }
            v
        })
        .collect();
    let not = |i: usize| &nots[i];
    let norms = PersonNorms::new(&s.people);
    let mut best: Vec<Option<(i64, f32)>> = (0..n).map(|i| best_person(&s.loose[i].1, &s.people, &norms, not(i))).collect();
    let (label_of, members) = group_labels(s, t.group_cut, most);
    // How like person `p` face `i` is (its best face of `p`; nothing when taken away from `p`).
    let like = |i: usize, p: i64| -> f32 {
        match s.people.get(&p) {
            Some(protos) if !not(i).contains(&p) => protos.iter().map(|q| similarity(&s.loose[i].1, q)).fold(f32::MIN, f32::max),
            _ => 0.0,
        }
    };
    let mut mean: HashMap<(usize, i64), f32> = HashMap::new();
    let mut joins: Vec<Option<i64>> = vec![None; n];
    for i in 0..n {
        let Some((p, _)) = best[i].filter(|(_, sim)| *sim >= t.auto) else { continue };
        let ok = match label_of[i].and_then(|l| members.get(&l).map(|m| (l, m))) {
            Some((l, m)) if m.len() >= 2 => {
                *mean.entry((l, p)).or_insert_with(|| m.iter().map(|&j| like(j, p)).sum::<f32>() / m.len() as f32) >= t.auto
            }
            _ => true,
        };
        let may = s.asked_only.get(&s.loose[i].0).is_none_or(|now| *now == Some(p));
        if ok && may {
            joins[i] = Some(p);
        }
    }
    // One picture, one face per person: of several faces of a picture matching the same person,
    // only the most alike joins; the others are not offered that person either.
    let mut top: HashMap<(&str, i64), usize> = HashMap::new();
    for i in 0..n {
        if let (Some(pc), Some((p, sim))) = (pic(i), best[i]) {
            let e = top.entry((pc, p)).or_insert(i);
            if best[*e].is_none_or(|(_, bs)| sim > bs) {
                *e = i;
            }
        }
    }
    for i in 0..n {
        if let (Some(pc), Some((p, _))) = (pic(i), best[i])
            && top.get(&(pc, p)) != Some(&i)
        {
            joins[i] = None;
            best[i] = None;
        }
    }
    // Groups of what is left, named by their smallest face id; groups of one stay loose.
    let mut left: HashMap<usize, Vec<i64>> = HashMap::new();
    for i in 0..n {
        if let (None, Some(l)) = (joins[i], label_of[i]) {
            left.entry(l).or_default().push(s.loose[i].0);
        }
    }
    let mut grp_of: HashMap<i64, i64> = HashMap::new();
    if tuning.weak_join {
        // Average similarity of each weak, unjoined face to each group of two or more; the best
        // group within the cut takes it (the same rule average linkage uses for groups).
        let groups: Vec<(usize, Vec<usize>)> = {
            let ix: HashMap<i64, usize> = (0..n).map(|i| (s.loose[i].0, i)).collect();
            let mut g: Vec<(usize, Vec<usize>)> =
                left.iter().filter(|(_, ids)| ids.len() >= 2).map(|(l, ids)| (*l, ids.iter().map(|id| ix[id]).collect())).collect();
            g.sort_by_key(|(l, _)| *l);
            g
        };
        for i in (0..n).filter(|&i| joins[i].is_none() && label_of[i].is_none() && s.weak.contains(&s.loose[i].0)) {
            let best = groups
                .iter()
                .filter(|(l, _)| left[l].iter().all(|id| pic(i).is_none() || s.pic.get(id).map(String::as_str) != pic(i)))
                .map(|(l, m)| (*l, m.iter().map(|&j| similarity(&s.loose[i].1, &s.loose[j].1)).sum::<f32>() / m.len() as f32))
                .fold(None, |acc: Option<(usize, f32)>, x| if acc.is_none_or(|a| x.1 > a.1) { Some(x) } else { acc });
            if let Some((l, _)) = best.filter(|(_, sim)| 1.0 - sim < t.group_cut) {
                left.entry(l).or_default().push(s.loose[i].0);
            }
        }
    }
    for ids in left.values() {
        if ids.len() >= 2 {
            let g = *ids.iter().min().unwrap_or(&0);
            for id in ids {
                grp_of.insert(*id, g);
            }
        }
    }
    (0..n)
        .map(|i| {
            let id = s.loose[i].0;
            match joins[i] {
                Some(p) => (id, Some(p), None, None),
                // A face taken out of a person stays its own group when nothing else is like it.
                None => {
                    let own = s.not.contains_key(&id).then_some(id);
                    (id, None, best[i].filter(|(_, sim)| *sim >= t.suggest).map(|(p, _)| p), grp_of.get(&id).copied().or(own))
                }
            }
        })
        .collect()
}

/// Every groupable face's group label, and each label's faces (card 330). The newest
/// [`MAX_GROUP`] are clustered at once (as before); then, a turn at a time, each older face joins
/// the group made so far that it is most like on average ([`attach`]), and the older faces left
/// are clustered, [`MAX_GROUP`] at a time. A pure function of the faces, with no state kept
/// between passes: the same faces always give the same groups, so a pass with nothing new
/// changes nothing (round 1 kept a turn between passes, and groups reshuffled every pass).
fn group_labels(s: &Snapshot, cut: f32, most: usize) -> (Vec<Option<usize>>, HashMap<usize, Vec<usize>>) {
    let n = s.loose.len();
    let pic = |i: usize| s.pic.get(&s.loose[i].0).map(String::as_str);
    let mut label_of: Vec<Option<usize>> = vec![None; n];
    let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut pending: Vec<usize> = (0..n).filter(|&i| s.loose[i].2).collect();
    let mut base = 0;
    while !pending.is_empty() {
        if base > 0 {
            let groups: HashMap<usize, Vec<usize>> = members.iter().filter(|(_, m)| m.len() >= 2).map(|(l, m)| (*l, m.clone())).collect();
            for (i, l) in attach(s, &pending, &groups, cut) {
                label_of[i] = Some(l);
                members.entry(l).or_default().push(i);
            }
            pending.retain(|&i| label_of[i].is_none());
        }
        let win: Vec<usize> = pending.drain(..pending.len().min(most)).collect();
        let embs: Vec<Vec<f32>> = win.iter().map(|&i| s.loose[i].1.clone()).collect();
        let pics: Vec<Option<&str>> = win.iter().map(|&i| pic(i)).collect();
        let labels = average_linkage_apart(&embs, &pics, cut);
        for (k, &i) in win.iter().enumerate() {
            label_of[i] = Some(base + labels[k]);
            members.entry(base + labels[k]).or_default().push(i);
        }
        base += labels.iter().max().map_or(0, |m| m + 1);
    }
    (label_of, members)
}

/// Faces without a group (`faces`, indices into `s.loose`) that join a group already made
/// (`groups`: label → its faces): the one most alike on average (the rule average linkage uses),
/// when within `cut` and no picture has a face in both. Each group is taken as it was before
/// this turn, so a face's turn doesn't change what the next face is compared with.
fn attach(s: &Snapshot, faces: &[usize], groups: &HashMap<usize, Vec<usize>>, cut: f32) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if groups.is_empty() || faces.is_empty() {
        return out;
    }
    let unit = |i: usize| -> Vec<f32> {
        let e = &s.loose[i].1;
        let n = e.iter().map(|x| x * x).sum::<f32>().sqrt();
        e.iter().map(|x| if n > 0.0 { x / n } else { 0.0 }).collect()
    };
    let pic = |i: usize| s.pic.get(&s.loose[i].0).map(String::as_str);
    // Sum of unit vectors: the mean cosine of a face and a set is face · sum / |set|.
    let mut gs: Vec<(usize, Vec<f32>, f32, HashSet<&str>)> = groups
        .iter()
        .map(|(l, m)| {
            let mut sum = vec![0f32; s.loose[m[0]].1.len()];
            for &j in m {
                sum.iter_mut().zip(unit(j)).for_each(|(a, b)| *a += b);
            }
            (*l, sum, m.len() as f32, m.iter().filter_map(|&j| pic(j)).collect())
        })
        .collect();
    gs.sort_by_key(|g| g.0);
    for &i in faces {
        let u = unit(i);
        let pc = pic(i);
        let mut found: Option<(usize, f32)> = None;
        for (k, (_, sum, cnt, pics)) in gs.iter().enumerate() {
            if pc.is_some_and(|p| pics.contains(p)) {
                let sim = u.iter().zip(sum).map(|(a, b)| a * b).sum::<f32>() / cnt;
                met(|m| m.same_picture += (1.0 - sim <= cut) as usize);
                continue;
            }
            let sim = u.iter().zip(sum).map(|(a, b)| a * b).sum::<f32>() / cnt;
            met(|m| {
                m.tie += found.is_some_and(|(_, b)| sim == b && 1.0 - sim <= cut) as usize;
                m.not_a_number += sim.is_nan() as usize;
            });
            if found.is_none_or(|(_, b)| sim > b) {
                found = Some((k, sim));
            }
        }
        if let Some((k, sim)) = found.filter(|(_, sim)| 1.0 - sim <= cut) {
            met(|m| {
                m.joined += 1;
                m.at_cut += (1.0 - sim == cut) as usize;
            });
            if let Some(p) = pc {
                gs[k].3.insert(p);
            }
            out.push((i, gs[k].0));
        }
    }
    out
}
