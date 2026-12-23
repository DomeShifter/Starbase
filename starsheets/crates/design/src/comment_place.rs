//! Where a comment goes when the text it was put on has changed since (card 495): the one rule for
//! the page and the server. Plain text in, a place out; formatting plays no part. Never on other
//! text: what can't be told for certain is [`Found::Unsure`].
//!
//! A paragraph is found again by its text: the only long one with it; a short one or one of several
//! equal ones only when a neighbour is the same too. What is left lies between two found ones:
//! unchanged paragraphs at the beginning and end first, then unchanged letters, and what is left
//! of the comment's text carries it.
//!
//! The caller takes out what isn't text: WordCraft keeps comment marks and other objects as
//! characters of the paragraph, and a mark that comes or goes would count as a change.

use std::collections::HashMap;

/// A place in a text: the paragraph, and the whole letters (`char`s, never bytes) before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Spot {
    pub para: usize,
    pub at: usize,
}

/// What a comment is on: from `start` up to `end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: Spot,
    pub end: Spot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    At(Span),
    /// Its text was deleted.
    Gone,
    Unsure,
}

/// Put between paragraphs while they are compared (a line break inside one may be '\n').
const PARA: &str = "\u{2029}";

/// Where `span` of the paragraphs `old` is in the paragraphs `new`.
pub fn find(old: &[&str], new: &[&str], span: Span) -> Found {
    let inside = |s: Spot| old.get(s.para).is_some_and(|p| s.at <= p.chars().count());
    if old.iter().chain(new).any(|p| p.contains(PARA)) || span.start > span.end || !inside(span.start) || !inside(span.end) {
        return Found::Unsure;
    }
    let map = found_again(old, new);
    if span.start == span.end {
        return point(old, new, &map, span.start);
    }
    // The first and the last letter of it that are still there.
    let mut first = None;
    let mut last = None;
    let (mut kept, mut all) = (0, 0);
    for para in span.start.para..=span.end.para {
        let from = if para == span.start.para { span.start.at } else { 0 };
        let to = if para == span.end.para { span.end.at } else { old[para].chars().count() };
        let Some(left) = letters_left(old, new, &map, para, from, to) else { return Found::Unsure };
        let words: String = old[para].chars().take(to).skip(from).collect();
        all += letters(words.chars());
        if let Some((a, b, stay)) = left {
            first = first.or(Some(a));
            last = Some(b);
            kept += stay;
        } else if from < to {
            // As often in the text as before: it was moved, or stands in a paragraph changed twice.
            let count = |t: &[&str]| t.iter().map(|p| p.matches(&words).count()).sum::<usize>();
            if count(new) >= count(old) {
                return Found::Unsure;
            }
        }
    }
    let (Some(start), Some(end)) = (first, last) else { return Found::Gone };
    if kept * 3 < all {
        return Found::Unsure;
    }
    // Text from elsewhere that now stands in between was never commented on.
    let stranger = map.iter().enumerate().any(|(o, n)| {
        let within = n.is_some_and(|n| start.para < n && n < end.para);
        within && !(span.start.para..=span.end.para).contains(&o)
    });
    if start >= end || stranger { Found::Unsure } else { Found::At(Span { start, end }) }
}

/// A text with fewer letters than this ("Yes", a name, nothing) says little by itself.
const SHORT: usize = 20;

/// For each paragraph of `old`, the same one in `new` when that is certain. No two are the same one.
fn found_again(old: &[&str], new: &[&str]) -> Vec<Option<usize>> {
    let alone = |t: &[&str], i: usize| t[i].to_string();
    let between = |t: &[&str], i: usize| (i.checked_sub(1).map(|b| t[b].to_string()), t[i].to_string(), t.get(i + 1).map(|n| n.to_string()));
    let (old_alone, new_alone) = (places(old, alone), places(new, alone));
    let (old_between, new_between) = (places(old, between), places(new, between));
    let mut map: Vec<Option<usize>> = (0..old.len())
        .map(|i| {
            let (same_old, same_new) = (old_alone.get(old[i])?, new_alone.get(old[i])?);
            // A neighbour that is the same: not the edge, not empty, not the same text again, and
            // only once in both texts (an owner's name stands beside every row of a table).
            let beside = |n: &usize| {
                let once = |t: &str| [&old_alone, &new_alone].iter().all(|all| all.get(t).is_some_and(|at| at.len() == 1));
                let same = |a: Option<&&str>, b: Option<&&str>| a == b && a.is_some_and(|t| !t.is_empty() && *t != old[i] && once(t));
                let before = |t: usize| t.checked_sub(1);
                same(before(i).and_then(|b| old.get(b)), before(*n).and_then(|b| new.get(b))) || same(old.get(i + 1), new.get(n + 1))
            };
            if let ([_], [n]) = (same_old.as_slice(), same_new.as_slice()) {
                return Some(*n).filter(|n| old[i].chars().count() >= SHORT || beside(n));
            }
            let here = between(old, i);
            if let (Some([_]), Some([n])) = (old_between.get(&here).map(Vec::as_slice), new_between.get(&here).map(Vec::as_slice)) {
                return Some(*n).filter(beside);
            }
            let nth = same_old.iter().position(|o| *o == i)?;
            if same_old.len() == same_new.len() { same_new.get(nth).copied().filter(beside) } else { None }
        })
        .collect();
    one_each(&mut map);
    // Between the found ones: what still stands at the beginning or end of the changed part.
    let mut from = 0;
    while from < map.len() {
        if map[from].is_none()
            && let Some(g) = gap(&map, new.len(), from)
        {
            let (a, b) = (&old[g.old.0..g.old.1], &new[g.new.0..g.new.1]);
            for rel in 0..a.len() {
                let read = |end_first: bool| still(unchanged(a, b, end_first), a.len(), b.len(), rel);
                map[g.old.0 + rel] = read(false).filter(|n| read(true) == Some(*n)).map(|n| g.new.0 + n);
            }
            from = g.old.1;
        }
        from += 1;
    }
    one_each(&mut map);
    map
}

/// Two old paragraphs that would be one new one: neither is certain.
fn one_each(map: &mut [Option<usize>]) {
    let mut times: HashMap<usize, usize> = HashMap::new();
    map.iter().flatten().for_each(|n| *times.entry(*n).or_default() += 1);
    map.iter_mut().for_each(|m| *m = m.filter(|n| times.get(n) == Some(&1)));
}

/// Where item `i` of `a_len` is among `b_len`, when it is in the unchanged beginning or end.
fn still((begin, end): (usize, usize), a_len: usize, b_len: usize, i: usize) -> Option<usize> {
    if i < begin { Some(i) } else { (i >= a_len - end).then(|| i + b_len - a_len) }
}

/// How many there are but for the spaces.
fn letters(text: impl Iterator<Item = char>) -> usize {
    text.filter(|c| !c.is_whitespace()).count()
}

/// The paragraphs by what `key` says of each.
fn places<K: std::hash::Hash + Eq>(paras: &[&str], key: impl Fn(&[&str], usize) -> K) -> HashMap<K, Vec<usize>> {
    let mut out: HashMap<K, Vec<usize>> = HashMap::new();
    for i in 0..paras.len() {
        out.entry(key(paras, i)).or_default().push(i);
    }
    out
}

/// The changed paragraphs around one, between the nearest found ones: first and end, old and new.
struct Gap {
    old: (usize, usize),
    new: (usize, usize),
}

fn gap(map: &[Option<usize>], new_len: usize, para: usize) -> Option<Gap> {
    let before = (0..para).rev().find_map(|i| Some((i, map[i]?)));
    let after = (para + 1..map.len()).find_map(|i| Some((i, map[i]?)));
    let old = (before.map_or(0, |(o, _)| o + 1), after.map_or(map.len(), |(o, _)| o));
    let new = (before.map_or(0, |(_, n)| n + 1), after.map_or(new_len, |(_, n)| n));
    (new.0 <= new.1).then_some(Gap { old, new })
}

/// How much of `a` (letters or paragraphs) is unchanged in `b`: this many at the beginning, this
/// many at the end.
fn unchanged<T: PartialEq>(a: &[T], b: &[T], end_first: bool) -> (usize, usize) {
    let most = a.len().min(b.len());
    let begin = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let end = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count();
    if end_first { (begin.min(most - end), end) } else { (begin, end.min(most - begin)) }
}

/// Where the first and last letters left of `from..to` in paragraph `para` are now (the end is
/// after the last), and how many are left. `None`: can't tell; `Some(None)`: none is left.
#[allow(clippy::option_option, reason = "can't tell, nothing left, and here are three answers")]
fn letters_left(old: &[&str], new: &[&str], map: &[Option<usize>], para: usize, from: usize, to: usize) -> Option<Option<(Spot, Spot, usize)>> {
    if from == to {
        return Some(None);
    }
    if let Some(n) = map[para] {
        return Some(Some((Spot { para: n, at: from }, Spot { para: n, at: to }, letters(old[para].chars().take(to).skip(from)))));
    }
    let gap = gap(map, new.len(), para)?;
    let a: Vec<char> = old[gap.old.0..gap.old.1].join(PARA).chars().collect();
    let b: Vec<char> = new[gap.new.0..gap.new.1].join(PARA).chars().collect();
    let skip: usize = old[gap.old.0..para].iter().map(|p| p.chars().count() + 1).sum();
    let place = |end_first: bool| {
        let unchanged = unchanged(&a, &b, end_first);
        let left: Vec<usize> = (skip + from..skip + to).filter_map(|i| still(unchanged, a.len(), b.len(), i)).collect();
        Some((*left.first()?, left.last()? + 1, letters(left.iter().map(|i| b[*i]))))
    };
    let bare = |(mut s, mut e, kept): (usize, usize, usize)| {
        while s < e && b[s].is_whitespace() {
            s += 1;
        }
        while s < e && b[e - 1].is_whitespace() {
            e -= 1;
        }
        (s, e, kept)
    };
    // Read from the other end, a letter or word deleted beside its twin is elsewhere: can't tell.
    // Only a space more or less doesn't matter.
    let (mut one, mut other) = (place(false), place(true));
    if one != other {
        (one, other) = (one.map(bare), other.map(bare));
    }
    let Some((s, e, kept)) = one.filter(|_| one == other) else { return (one == other).then_some(None) };
    // A few letters of many: other text that happens to begin or end with the same ones.
    let all = letters(a[skip + from..skip + to].iter().copied());
    if kept * 3 < all || (kept < 3 && kept * 2 < all) || cuts_a_letter(&b, s) || cuts_a_letter(&b, e) {
        return None;
    }
    let spot = |at: usize| {
        let before = &b[..at];
        let start = before.iter().rposition(|c| PARA.starts_with(*c)).map_or(0, |i| i + 1);
        Spot { para: gap.new.0 + before.iter().filter(|c| PARA.starts_with(**c)).count(), at: at - start }
    };
    Some(Some((spot(s), spot(e), kept)))
}

/// A comment on no text at all (an empty cell): its paragraph, or the one now in its place.
fn point(old: &[&str], new: &[&str], map: &[Option<usize>], spot: Spot) -> Found {
    let at = |para, at| Found::At(Span { start: Spot { para, at }, end: Spot { para, at } });
    if let Some(n) = map[spot.para] {
        return at(n, spot.at);
    }
    let Some(gap) = gap(map, new.len(), spot.para) else { return Found::Unsure };
    if gap.new.0 == gap.new.1 {
        return Found::Gone;
    }
    if gap.old.1 - gap.old.0 != 1 || gap.new.1 - gap.new.0 != 1 {
        return Found::Unsure;
    }
    let (a, b): (Vec<char>, Vec<char>) = (old[spot.para].chars().collect(), new[gap.new.0].chars().collect());
    let (begin, end) = unchanged(&a, &b, false);
    let now = if spot.at <= begin { spot.at } else { (spot.at + b.len()).saturating_sub(a.len()) };
    if (begin + 1..a.len() - end).contains(&spot.at) || cuts_a_letter(&b, now) { Found::Unsure } else { at(gap.new.0, now) }
}

/// Whether `at` is inside what a person sees as one letter: an accent, a skin tone, a joined
/// emoji, a flag.
fn cuts_a_letter(text: &[char], at: usize) -> bool {
    let (Some(before), Some(after)) = (at.checked_sub(1).and_then(|i| text.get(i)), text.get(at)) else { return false };
    // By number: they are looked for, never drawn.
    let (before, after) = (u32::from(*before), u32::from(*after));
    let flag = |c: u32| (0x1F1E6..=0x1F1FF).contains(&c);
    let joins = matches!(after,
        0x300..=0x36F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0x200D
        | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F);
    joins || before == 0x200D || (flag(before) && flag(after))
}
