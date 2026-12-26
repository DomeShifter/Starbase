//! Where a comment goes when the text it was put on has changed since (card 495): the one rule for
//! the page and the server. Plain text in, a place out; formatting plays no part. Never on other
//! text: what can't be told for certain is [`Found::Unsure`].
//!
//! 1. Exactly one paragraph was edited, or one was put in: all others stayed. Beside an equal one it
//!    can't be told which of the two is new.
//! 2. Else a fixed point is a text that is there once, before and now (also the beginning and the
//!    end). A long one is found wherever it went, any other paragraph only when all from the fixed
//!    point before it to the one after it is the same.
//! 3. An edited paragraph is looked for between its two fixed points, by its unchanged letters; a
//!    short or repeated one only when it stands there alone, before and now. Never when a paragraph
//!    there reads like an old one: that one may have been moved there (an empty one says nothing).
//! 4. Gone: nothing of it is left there, nothing was put in its place (that may be the same text,
//!    edited), and its paragraph is nowhere else.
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
    Search::new(old, new).find(span)
}

/// [`find`] for more than one place in the same two texts: what both share is looked for once.
pub struct Search<'a> {
    old: &'a [&'a str],
    new: &'a [&'a str],
    /// `None`: these texts can't be compared.
    known: Option<Known>,
}

impl<'a> Search<'a> {
    pub fn new(old: &'a [&'a str], new: &'a [&'a str]) -> Search<'a> {
        let known = (!old.iter().chain(new).any(|p| p.contains(PARA))).then(|| found_again(old, new));
        Search { old, new, known }
    }

    pub fn find(&self, span: Span) -> Found {
        let inside = |s: Spot| self.old.get(s.para).is_some_and(|p| s.at <= p.chars().count());
        match &self.known {
            Some(known) if span.start <= span.end && inside(span.start) && inside(span.end) => find_known(self.old, self.new, known, span),
            _ => Found::Unsure,
        }
    }
}

fn find_known(old: &[&str], new: &[&str], known: &Known, span: Span) -> Found {
    if span.start == span.end {
        return point(old, new, known, span.start);
    }
    let paras = span.start.para..=span.end.para;
    let part = |para: usize| {
        let from = if para == span.start.para { span.start.at } else { 0 };
        (from, if para == span.end.para { span.end.at } else { old[para].chars().count() })
    };
    // On the ends of lines only: there are no words that can be deleted.
    if paras.clone().map(part).all(|(from, to)| from == to) {
        let stayed = known.same[span.start.para].filter(|n| paras.zip(*n..).all(|(o, n)| known.same[o] == Some(n)));
        return stayed.map_or(Found::Unsure, |n| {
            Found::At(Span { start: Spot { para: n, ..span.start }, end: Spot { para: n + span.end.para - span.start.para, ..span.end } })
        });
    }
    // The first and the last letter of it that are still there.
    let mut first = None;
    let mut last = None;
    let (mut kept, mut all) = (0, 0);
    for para in paras {
        let (from, to) = part(para);
        let Some(left) = letters_left(old, new, known, para, from, to) else { return Found::Unsure };
        let words: String = old[para].chars().take(to).skip(from).collect();
        all += letters(words.chars());
        if let Some((a, b, stay)) = left {
            first = first.or(Some(a));
            last = Some(b);
            kept += stay;
        } else if from < to {
            // Still there, or its words are as often in the text as before: it may have been moved.
            let count = |t: &[&str]| t.iter().map(|p| p.matches(&words).count()).sum::<usize>();
            if new.contains(&old[para]) || count(new) >= count(old) {
                return Found::Unsure;
            }
        }
    }
    let (Some(start), Some(end)) = (first, last) else { return Found::Gone };
    if kept * 3 < all {
        return Found::Unsure;
    }
    // Text from elsewhere that now stands in between was never commented on.
    let stranger = known.same.iter().enumerate().any(|(o, n)| {
        let within = n.is_some_and(|n| start.para < n && n < end.para);
        within && !(span.start.para..=span.end.para).contains(&o)
    });
    if start >= end || stranger { Found::Unsure } else { Found::At(Span { start, end }) }
}

/// A text with fewer letters than this ("Yes", a name, nothing) says little by itself.
const SHORT: usize = 20;

/// For each old paragraph its place in the new text, when that is certain.
struct Known {
    /// Found again, with the same text.
    same: Vec<Option<usize>>,
    /// The fixed points: what isn't found again lies between them.
    fixed: Vec<Option<usize>>,
}

fn found_again(old: &[&str], new: &[&str]) -> Known {
    let (one, other) = (unchanged(old, new, false), unchanged(old, new, true));
    if (new.len() == old.len() || new.len() == old.len() + 1) && one.0 + one.1 + 1 == new.len() {
        let stayed = |ends, i| still(ends, old.len(), new.len(), i);
        let same: Vec<_> = (0..old.len()).map(|i| stayed(one, i).filter(|n| stayed(other, i) == Some(*n))).collect();
        return Known { fixed: same.clone(), same };
    }
    let (in_old, in_new) = (places(old), places(new));
    let once = |t: &str| match (in_old.get(t)?.as_slice(), in_new.get(t)?.as_slice()) {
        ([_], [n]) if !t.is_empty() => Some(*n),
        _ => None,
    };
    let fixed: Vec<Option<usize>> = old.iter().map(|t| once(t)).collect();
    // Counted from 1, so that the beginning is 0.
    let mut points = vec![(0, 0)];
    points.extend(fixed.iter().enumerate().filter_map(|(o, n)| Some((o + 1, (*n)? + 1))));
    points.push((old.len() + 1, new.len() + 1));
    let runs: Vec<bool> = points.windows(2).map(|p| new.get(p[0].1..p[1].1 - 1) == Some(&old[p[0].0..p[1].0 - 1])).collect();
    let mut same = vec![None; old.len()];
    for (p, _) in points.windows(2).zip(&runs).filter(|(_, equal)| **equal) {
        for (rel, place) in same[p[0].0..p[1].0 - 1].iter_mut().enumerate() {
            *place = Some(p[0].1 + rel);
        }
    }
    for (p, around) in points[1..].iter().zip(runs.windows(2)) {
        if is_long(old[p.0 - 1]) || (around[0] && around[1]) {
            same[p.0 - 1] = Some(p.1 - 1);
        }
    }
    Known { same, fixed }
}

fn is_long(text: &str) -> bool {
    text.chars().count() >= SHORT
}

/// Where item `i` of `a_len` is among `b_len`, when it is in the unchanged beginning or end.
fn still((begin, end): (usize, usize), a_len: usize, b_len: usize, i: usize) -> Option<usize> {
    if i < begin { Some(i) } else { (i >= a_len - end).then(|| i + b_len - a_len) }
}

/// How many there are but for the spaces.
fn letters(text: impl Iterator<Item = char>) -> usize {
    text.filter(|c| !c.is_whitespace()).count()
}

/// Where each text stands.
fn places<'a>(paras: &[&'a str]) -> HashMap<&'a str, Vec<usize>> {
    let mut out: HashMap<&str, Vec<usize>> = HashMap::new();
    paras.iter().enumerate().for_each(|(i, t)| out.entry(t).or_default().push(i));
    out
}

/// The paragraphs around one, between the nearest fixed points: first and end, old and new.
struct Gap {
    old: (usize, usize),
    new: (usize, usize),
}

impl Gap {
    /// One paragraph before, and one now.
    fn alone(&self) -> bool {
        self.old.1 - self.old.0 == 1 && self.new.1 - self.new.0 == 1
    }
}

fn gap(fixed: &[Option<usize>], new_len: usize, para: usize) -> Option<Gap> {
    let before = (0..para).rev().find_map(|i| Some((i, fixed[i]?)));
    let after = (para + 1..fixed.len()).find_map(|i| Some((i, fixed[i]?)));
    let old = (before.map_or(0, |(o, _)| o + 1), after.map_or(fixed.len(), |(o, _)| o));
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
fn letters_left(old: &[&str], new: &[&str], known: &Known, para: usize, from: usize, to: usize) -> Option<Option<(Spot, Spot, usize)>> {
    if from == to {
        return Some(None);
    }
    if let Some(n) = known.same[para] {
        return Some(Some((Spot { para: n, at: from }, Spot { para: n, at: to }, letters(old[para].chars().take(to).skip(from)))));
    }
    let gap = gap(&known.fixed, new.len(), para)?;
    let own = is_long(old[para]) && !new.contains(&old[para]) && old.iter().filter(|t| **t == old[para]).count() == 1;
    if !own && !gap.alone() && gap.new.0 < gap.new.1 {
        return None;
    }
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
    let Some((s, e, kept)) = one.filter(|_| one == other) else {
        // None is left. Deleted, if nothing stands where the change was: else that may be it, edited.
        let (begin, end) = unchanged(&a, &b, false);
        return (one == other && begin + end == b.len()).then_some(None);
    };
    // A few letters of many: other text that happens to begin or end with the same ones.
    let all = letters(a[skip + from..skip + to].iter().copied());
    if kept * 3 < all || (kept < 3 && kept * 2 < all) || cuts_a_letter(&b, s) || cuts_a_letter(&b, e) {
        return None;
    }
    if new[gap.new.0..gap.new.1].iter().any(|t| !t.is_empty() && old.contains(t)) {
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
fn point(old: &[&str], new: &[&str], known: &Known, spot: Spot) -> Found {
    let at = |para, at| Found::At(Span { start: Spot { para, at }, end: Spot { para, at } });
    if let Some(n) = known.same[spot.para] {
        return at(n, spot.at);
    }
    let Some(gap) = gap(&known.fixed, new.len(), spot.para) else { return Found::Unsure };
    if gap.new.0 == gap.new.1 {
        return if new.contains(&old[spot.para]) { Found::Unsure } else { Found::Gone };
    }
    if !gap.alone() {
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
