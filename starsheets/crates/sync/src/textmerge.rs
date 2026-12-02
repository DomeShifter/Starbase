//! Three-way merge of sequences: lines of text, checklist items (card 172, shared by every app).
//!
//! `base` is what both people started from, `mine` and `theirs` are their two edited versions.
//! Parts only one person changed take that person's change; parts both changed the same way are
//! kept once. Only a real clash (both changed the same lines differently) keeps both versions,
//! and for text the clash is marked inline so nobody's words disappear.

/// First line of an inline clash note; their lines follow it.
pub const CLASH_START: &str = "[Clash] Two people changed these lines at the same time. Their version:";
/// Between their lines and yours in a clash note.
pub const CLASH_MINE: &str = "[Clash] Your version:";
/// Last line of a clash note.
pub const CLASH_END: &str = "[Clash end]";
/// Largest table (lines x lines) the line matcher fills; bigger middles count as one changed block,
/// which at worst gives a clash note (both kept), never lost text. Bounds work on any input.
const MAX_CELLS: usize = 1_000_000;

/// Whether two items are the same entry, or fully equal.
pub type Same<'a, T> = &'a dyn Fn(&T, &T) -> bool;
/// Writes a clashing block into the output: (theirs, mine, out).
pub type Clash<'a, T> = &'a mut dyn FnMut(&[T], &[T], &mut Vec<T>);
/// Combines one entry present in all three: (base, mine, theirs).
pub type Pick<'a, T> = &'a mut dyn FnMut(&T, &T, &T) -> T;

/// The merged sequence and how many clashes kept both versions.
pub struct Merged<T> {
    pub items: Vec<T>,
    pub clashes: usize,
}

/// For each item of `a`, its partner in `b` from a longest common subsequence (both increasing).
fn matches<T>(a: &[T], b: &[T], same: Same<T>) -> Vec<Option<usize>> {
    let mut map = vec![None; a.len()];
    let pre = a.iter().zip(b).take_while(|(x, y)| same(x, y)).count();
    let suf = a[pre..].iter().rev().zip(b[pre..].iter().rev()).take_while(|(x, y)| same(x, y)).count();
    for (i, slot) in map.iter_mut().enumerate().take(pre) {
        *slot = Some(i);
    }
    for k in 0..suf {
        map[a.len() - 1 - k] = Some(b.len() - 1 - k);
    }
    let (am, bm) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let (n, m) = (am.len(), bm.len());
    if n == 0 || m == 0 || n.saturating_mul(m) > MAX_CELLS {
        return map;
    }
    let w = m + 1;
    let mut dp = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * w + j] = if same(&am[i], &bm[j]) { dp[(i + 1) * w + j + 1] + 1 } else { dp[(i + 1) * w + j].max(dp[i * w + j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if same(&am[i], &bm[j]) {
            map[pre + i] = Some(pre + j);
            i += 1;
            j += 1;
        } else if dp[(i + 1) * w + j] >= dp[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    map
}

/// Three-way merge of `mine` and `theirs` against `base`.
/// - `same`: the two items are the same entry (lines up the sequences);
/// - `eq`: the two items are fully equal (decides who changed what);
/// - `pick`: combines one entry present in all three (e.g. a checklist item one person ticked);
/// - `clash`: writes a block both people changed differently into the output (theirs, mine).
pub fn merge_seq<T: Clone>(base: &[T], mine: &[T], theirs: &[T], same: Same<T>, eq: Same<T>, pick: Pick<T>, clash: Clash<T>) -> Merged<T> {
    let ma = matches(base, mine, same);
    let ta = matches(base, theirs, same);
    let mut out = Merged { items: Vec::new(), clashes: 0 };
    let (mut b, mut m, mut t) = (0, 0, 0);
    loop {
        let sync = (b..base.len()).find_map(|i| match (ma[i], ta[i]) {
            (Some(x), Some(y)) if x >= m && y >= t => Some((i, x, y)),
            _ => None,
        });
        let (bi, mi, ti) = sync.unwrap_or((base.len(), mine.len(), theirs.len()));
        resolve(&base[b..bi], &mine[m..mi], &theirs[t..ti], eq, clash, &mut out);
        let Some((i, x, y)) = sync else { break };
        out.items.push(pick(&base[i], &mine[x], &theirs[y]));
        (b, m, t) = (i + 1, x + 1, y + 1);
    }
    out
}

/// One block between entries everybody kept.
fn resolve<T: Clone>(base: &[T], mine: &[T], theirs: &[T], eq: Same<T>, clash: Clash<T>, out: &mut Merged<T>) {
    let all_eq = |x: &[T], y: &[T]| x.len() == y.len() && x.iter().zip(y).all(|(p, q)| eq(p, q));
    if all_eq(mine, base) {
        out.items.extend_from_slice(theirs);
    } else if all_eq(theirs, base) || all_eq(mine, theirs) {
        out.items.extend_from_slice(mine);
    } else if mine.len() == base.len() && theirs.len() == base.len() {
        // Both edited the same number of neighbouring entries: settle them one by one, so edits to
        // different lines next to each other still combine.
        for ((b, m), t) in base.iter().zip(mine).zip(theirs) {
            if eq(m, b) {
                out.items.push(t.clone());
            } else if eq(t, b) || eq(m, t) {
                out.items.push(m.clone());
            } else {
                clash(std::slice::from_ref(t), std::slice::from_ref(m), &mut out.items);
                out.clashes += 1;
            }
        }
    } else {
        clash(theirs, mine, &mut out.items);
        out.clashes += 1;
    }
}

/// Line-by-line three-way merge of a text. A clash keeps both versions inside a marked note
/// ([`CLASH_START`] .. [`CLASH_END`]); the count says how many notes were written.
pub fn merge_lines(base: &str, mine: &str, theirs: &str) -> (String, usize) {
    merge_lines_headed(base, mine, theirs, CLASH_START, CLASH_MINE)
}

/// [`merge_lines`] with the clash block's two heading lines given: the first goes above their
/// lines, the second above mine, then [`CLASH_END`]. The shared merge (`crate::clash`) passes
/// people's names here ("[Clash] Ben's version:").
pub fn merge_lines_headed(base: &str, mine: &str, theirs: &str, theirs_head: &str, mine_head: &str) -> (String, usize) {
    if mine == base || mine == theirs {
        return (theirs.to_string(), 0);
    }
    if theirs == base {
        return (mine.to_string(), 0);
    }
    let split = |s: &str| s.split('\n').map(str::to_string).collect::<Vec<_>>();
    let (b, m, t) = (split(base), split(mine), split(theirs));
    let merged = merge_seq(&b, &m, &t, &|x, y| x == y, &|x, y| x == y, &mut |_, m, _| m.clone(), &mut |theirs, mine, out| {
        out.push(theirs_head.into());
        out.extend_from_slice(theirs);
        out.push(mine_head.into());
        out.extend_from_slice(mine);
        out.push(CLASH_END.into());
    });
    (merged.items.join("\n"), merged.clashes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn different_lines_combine() {
        let base = "one\ntwo\nthree";
        assert_eq!(merge_lines(base, "ONE\ntwo\nthree", "one\ntwo\nTHREE"), ("ONE\ntwo\nTHREE".into(), 0));
        // Neighbouring lines, nothing unchanged between them.
        assert_eq!(merge_lines(base, "ONE\ntwo\nthree", "one\nTWO\nthree"), ("ONE\nTWO\nthree".into(), 0));
        // An added line and an edit elsewhere.
        assert_eq!(merge_lines(base, "zero\none\ntwo\nthree", "one\ntwo\nTHREE"), ("zero\none\ntwo\nTHREE".into(), 0));
        // Both made the same change.
        assert_eq!(merge_lines(base, "one\n2\nthree", "one\n2\nthree"), ("one\n2\nthree".into(), 0));
    }

    #[test]
    fn same_line_keeps_both_in_a_note() {
        let (text, clashes) = merge_lines("a\nb\nc", "a\nmine\nc", "a\ntheirs\nc");
        assert_eq!(clashes, 1);
        assert_eq!(text, format!("a\n{CLASH_START}\ntheirs\n{CLASH_MINE}\nmine\n{CLASH_END}\nc"));
    }

    #[test]
    fn huge_inputs_stay_bounded() {
        let base: String = (0..3000).map(|i| format!("{i}\n")).collect();
        let mine: String = (0..3000).map(|i| format!("m{i}\n")).collect();
        let theirs: String = (0..3000).map(|i| format!("t{i}\n")).collect();
        let (text, clashes) = merge_lines(&base, &mine, &theirs);
        assert!(clashes >= 1 && text.contains("m2999") && text.contains("t2999"));
    }

    #[test]
    fn items_one_side_ticked_other_edited() {
        // (done, text): Ben ticks "b", Ada renames "a" (same count, so per item).
        let base = vec![(false, "a"), (false, "b")];
        let mine = vec![(false, "A"), (false, "b")];
        let theirs = vec![(false, "a"), (true, "b")];
        let merged = merge_seq(
            &base,
            &mine,
            &theirs,
            &|x, y| x.1 == y.1,
            &|x, y| x == y,
            &mut |b, m, t| (if m.0 == b.0 { t.0 } else { m.0 }, m.1),
            &mut |t, m, out| {
                out.extend_from_slice(t);
                out.extend_from_slice(m);
            },
        );
        assert_eq!((merged.items, merged.clashes), (vec![(false, "A"), (true, "b")], 0));
    }
}
