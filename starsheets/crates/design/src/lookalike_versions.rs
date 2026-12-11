//! Card 319 v3 (spec rule 2): which Look-alikes columns are one "version" (copies that look the
//! same). Pure, no egui, so the server's answer (S3) and the app (S6) group the same way.
//!
//! A version is a STAR around its best copy, never a chain: walk the columns best first (the
//! server's `best_copy::rank` order, ties on the column's first path); the first unplaced column
//! becomes a new version's best, and a later column joins only with a same-look pair DIRECTLY
//! to that best. So A~B and B~C with no A~C pair leave C in its own version, which is kept by
//! default (mistakes fall on the keep side). A missing pair does the same.

use std::collections::HashMap;

/// What the matcher said about a pair of columns, as the caller read it from its pair rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pair {
    /// A re-save within the saved-cut (the caller's `best_copy::tickable` said yes).
    Saved,
    /// A re-save whose difference is past the saved-cut: NOT the same look.
    SavedFar,
    /// The same picture at a smaller size.
    Smaller,
    /// The identical tier (same pixels).
    Identical,
    /// The same thumbnail.
    SameThumb,
    /// Colours changed.
    Colours,
    /// Turned.
    Turned,
    /// Cropped (any crop kind).
    Cropped,
    /// A separate photo taken a moment apart.
    Moment,
    /// Anything else (an unknown or newer reason): never the same look.
    Other,
}

impl Pair {
    /// Same framing and look: the only pairs that can put two columns in one version.
    pub fn same_look(self) -> bool {
        matches!(self, Pair::Saved | Pair::Smaller | Pair::Identical | Pair::SameThumb)
    }
}

/// One pair row between two columns (by their `key`).
#[derive(Clone, Copy, Debug)]
pub struct Edge<'a> {
    pub a: &'a str,
    pub b: &'a str,
    pub pair: Pair,
    /// The pair is final AND judged at the current CHECK_VERSION. A pair that is not makes no
    /// same-look edge (the copy stays its own version, so it is kept).
    pub done: bool,
}

/// One column (a stack of files with the same content hash).
#[derive(Clone, Copy, Debug)]
pub struct Col<'a> {
    /// Stable id of the column: its first path (`rows[0].path`). Ties in `rank` break on it.
    pub key: &'a str,
    /// Place in `best_copy::rank` order (0 = the group's best).
    pub rank: u32,
    /// A separate photo taken a moment apart: never joins a version.
    pub moment: bool,
    /// Always its own version: it carries a Starbase edit (`edits.is_some()`) or its pairs are
    /// not final yet.
    pub alone: bool,
}

/// One version: indexes into the caller's column slice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    /// The version's best copy (its first member).
    pub best: usize,
    /// Every member, best first, then in rank order.
    pub members: Vec<usize>,
    /// A moment photo's own one-column version.
    pub moment: bool,
}

/// The pairs as a lookup that does not depend on row order. Two rows for the same two columns
/// that disagree (one same-look, one not, or one not done) count as NOT the same look: the
/// answer never depends on which row a query returned first (AR v3: never the `why` map).
fn same_look_map<'a>(edges: &[Edge<'a>]) -> HashMap<(&'a str, &'a str), bool> {
    let mut m: HashMap<(&str, &str), bool> = HashMap::new();
    for e in edges {
        if e.a == e.b {
            continue;
        }
        let k = if e.a < e.b { (e.a, e.b) } else { (e.b, e.a) };
        let ok = e.done && e.pair.same_look();
        m.entry(k).and_modify(|v| *v = *v && ok).or_insert(ok);
    }
    m
}

/// Spec rule 2: versions as stars in rank order. Every column lands in exactly one version;
/// versions come out ordered by their best's rank. The same columns and pairs in any order
/// give the same versions.
pub fn versions(cols: &[Col<'_>], edges: &[Edge<'_>]) -> Vec<Version> {
    let look = same_look_map(edges);
    let same = |x: &str, y: &str| {
        let k = if x < y { (x, y) } else { (y, x) };
        look.get(&k).copied().unwrap_or(false)
    };
    let mut order: Vec<usize> = (0..cols.len()).collect();
    order.sort_by(|&i, &j| (cols[i].rank, cols[i].key, i).cmp(&(cols[j].rank, cols[j].key, j)));
    let mut placed = vec![false; cols.len()];
    let mut out = Vec::new();
    for (n, &i) in order.iter().enumerate() {
        if placed[i] {
            continue;
        }
        placed[i] = true;
        let c = cols[i];
        let mut v = Version { best: i, members: vec![i], moment: c.moment };
        if !c.moment && !c.alone {
            for &j in &order[n + 1..] {
                let d = cols[j];
                if !placed[j] && !d.moment && !d.alone && same(c.key, d.key) {
                    placed[j] = true;
                    v.members.push(j);
                }
            }
        }
        out.push(v);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn col(key: &str, rank: u32) -> Col<'_> {
        Col { key, rank, moment: false, alone: false }
    }
    fn e<'a>(a: &'a str, b: &'a str, pair: Pair) -> Edge<'a> {
        Edge { a, b, pair, done: true }
    }
    /// Versions as lists of keys, so the asserts read like the spec.
    fn keys(cols: &[Col<'_>], vs: &[Version]) -> Vec<Vec<String>> {
        vs.iter().map(|v| v.members.iter().map(|&i| cols[i].key.to_string()).collect()).collect()
    }

    #[test]
    fn lookalike_v3_chain_is_not_merged() {
        // A~B, B~C, no A~C pair: C is its own version (kept), never chained in.
        let cols = [col("A", 0), col("B", 1), col("C", 2)];
        let edges = [e("A", "B", Pair::Saved), e("B", "C", Pair::Saved)];
        assert_eq!(keys(&cols, &versions(&cols, &edges)), [vec!["A", "B"], vec!["C"]]);
    }

    #[test]
    fn lookalike_v3_shuffled_input_same_versions() {
        let cols = [col("A", 0), col("B", 1), col("C", 2), col("D", 3), col("E", 3)];
        let edges = [
            e("A", "B", Pair::Saved),
            e("C", "D", Pair::Smaller),
            e("A", "C", Pair::Colours),
            e("E", "A", Pair::Identical),
            e("A", "D", Pair::Saved),
            // A second row for A-D that disagrees: never the same look, in any row order.
            e("D", "A", Pair::Colours),
        ];
        let want = vec![vec!["A", "B", "E"], vec!["C", "D"]];
        assert_eq!(keys(&cols, &versions(&cols, &edges)), want);
        // Columns and rows reversed and rotated: the same versions every time.
        for r in 0..cols.len() {
            let mut c2 = cols.to_vec();
            c2.reverse();
            c2.rotate_left(r);
            let mut e2 = edges.to_vec();
            e2.reverse();
            e2.rotate_left(r % edges.len());
            assert_eq!(keys(&c2, &versions(&c2, &e2)), want, "rotation {r}");
        }
    }

    #[test]
    fn lookalike_v3_same_look_pairs_join() {
        for p in [Pair::Saved, Pair::Smaller, Pair::Identical, Pair::SameThumb] {
            let cols = [col("A", 0), col("B", 1)];
            assert_eq!(keys(&cols, &versions(&cols, &[e("A", "B", p)])), [vec!["A", "B"]], "{p:?}");
        }
    }

    #[test]
    fn lookalike_v3_changed_or_unready_copies_split() {
        for p in [Pair::Turned, Pair::Colours, Pair::Cropped, Pair::SavedFar, Pair::Moment, Pair::Other] {
            let cols = [col("A", 0), col("B", 1)];
            let got = keys(&cols, &versions(&cols, &[e("A", "B", p)]));
            assert_eq!(got, [vec!["A"], vec!["B"]], "{p:?}");
        }
        // A pair that is not final (or judged at an old CHECK_VERSION) makes no edge.
        let cols = [col("A", 0), col("B", 1)];
        let unready = Edge { a: "A", b: "B", pair: Pair::Saved, done: false };
        assert_eq!(keys(&cols, &versions(&cols, &[unready])), [vec!["A"], vec!["B"]]);
        // A Starbase edit, or a copy whose pairs are not final, is its own version.
        let cols = [col("A", 0), Col { alone: true, ..col("B", 1) }];
        assert_eq!(keys(&cols, &versions(&cols, &[e("A", "B", Pair::Saved)])), [vec!["A"], vec!["B"]]);
        // An edited best takes no members either.
        let cols = [Col { alone: true, ..col("A", 0) }, col("B", 1)];
        assert_eq!(keys(&cols, &versions(&cols, &[e("A", "B", Pair::Saved)])), [vec!["A"], vec!["B"]]);
        // Moment photos never join a version and never take members.
        let cols = [col("A", 0), Col { moment: true, ..col("M", 1) }, col("N", 2)];
        let edges = [e("A", "M", Pair::Saved), e("M", "N", Pair::Saved)];
        let vs = versions(&cols, &edges);
        assert_eq!(keys(&cols, &vs), [vec!["A"], vec!["M"], vec!["N"]]);
        assert!(vs[1].moment && !vs[0].moment && !vs[2].moment);
    }
}
