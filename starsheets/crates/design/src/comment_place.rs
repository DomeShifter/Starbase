//! Where a comment goes when the text it was put on has changed since (card 495): the one rule for
//! the page and the server. Plain text in, a place out; formatting plays no part. Never on other
//! text: what can't be told for certain is [`Found::Unsure`].
//!
//! A paragraph is found again by its text: the only one with it, else the one between the same
//! neighbours, else by its count when both versions have equally many. A changed paragraph lies
//! between two found ones: its unchanged beginning and end stay, and what is left of the comment's
//! text carries it.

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
    for para in span.start.para..=span.end.para {
        let from = if para == span.start.para { span.start.at } else { 0 };
        let to = if para == span.end.para { span.end.at } else { old[para].chars().count() };
        let Some(left) = letters_left(old, new, &map, para, from, to) else { return Found::Unsure };
        if let Some((a, b)) = left {
            first = first.or(Some(a));
            last = Some(b);
        }
    }
    let (Some(start), Some(end)) = (first, last) else {
        // As often in the text as before: it was moved, or stands in a paragraph changed twice.
        let words = words_of(old, span);
        let count = |t: &[&str]| t.join(PARA).matches(&words).count();
        return if count(new) < count(old) { Found::Gone } else { Found::Unsure };
    };
    // Text from elsewhere that now stands in between was never commented on.
    let stranger = map.iter().enumerate().any(|(o, n)| {
        let within = n.is_some_and(|n| start.para < n && n < end.para);
        within && !(span.start.para..=span.end.para).contains(&o)
    });
    if start >= end || stranger { Found::Unsure } else { Found::At(Span { start, end }) }
}

/// For each paragraph of `old`, the same one in `new` when that is certain.
fn found_again(old: &[&str], new: &[&str]) -> Vec<Option<usize>> {
    let alone = |t: &[&str], i: usize| t[i].to_string();
    let between = |t: &[&str], i: usize| (i.checked_sub(1).map(|b| t[b].to_string()), t[i].to_string(), t.get(i + 1).map(|n| n.to_string()));
    let (old_alone, new_alone) = (places(old, alone), places(new, alone));
    let (old_between, new_between) = (places(old, between), places(new, between));
    (0..old.len())
        .map(|i| {
            let (same_old, same_new) = (old_alone.get(old[i])?, new_alone.get(old[i])?);
            if let ([_], [n]) = (same_old.as_slice(), same_new.as_slice()) {
                return Some(*n);
            }
            // Neighbours with the same text tell nothing apart.
            let here = between(old, i);
            let told = here.0.as_ref() != Some(&here.1) && here.2.as_ref() != Some(&here.1);
            if told && let (Some([_]), Some([n])) = (old_between.get(&here).map(Vec::as_slice), new_between.get(&here).map(Vec::as_slice)) {
                return Some(*n);
            }
            let nth = same_old.iter().position(|o| *o == i)?;
            if same_old.len() == same_new.len() { same_new.get(nth).copied() } else { None }
        })
        .collect()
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

/// How the letters of a changed text went over: this many at the beginning, this many at the end.
fn unchanged(a: &[char], b: &[char], end_first: bool) -> (usize, usize) {
    let most = a.len().min(b.len());
    let begin = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let end = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count();
    if end_first { (begin.min(most - end), end) } else { (begin, end.min(most - begin)) }
}

/// Where the first and last letters left of `from..to` in paragraph `para` are now (the end is
/// after the last). `None`: can't tell; `Some(None)`: none is left.
#[allow(clippy::option_option, reason = "can't tell, nothing left, and here are three answers")]
fn letters_left(old: &[&str], new: &[&str], map: &[Option<usize>], para: usize, from: usize, to: usize) -> Option<Option<(Spot, Spot)>> {
    if from == to {
        return Some(None);
    }
    if let Some(n) = map[para] {
        return Some(Some((Spot { para: n, at: from }, Spot { para: n, at: to })));
    }
    let gap = gap(map, new.len(), para)?;
    let a: Vec<char> = old[gap.old.0..gap.old.1].join(PARA).chars().collect();
    let b: Vec<char> = new[gap.new.0..gap.new.1].join(PARA).chars().collect();
    let skip: usize = old[gap.old.0..para].iter().map(|p| p.chars().count() + 1).sum();
    let place = |end_first: bool| {
        let (begin, end) = unchanged(&a, &b, end_first);
        let stays = |i: &usize| *i < begin || *i >= a.len() - end;
        let now = |i: usize| if i < begin { i } else { i + b.len() - a.len() };
        let kept = (skip + from..skip + to).filter(stays).count();
        let mut left = (skip + from..skip + to).filter(stays);
        let first = left.next()?;
        Some((now(first), now(left.next_back().unwrap_or(first)) + 1, kept))
    };
    let bare = |(mut s, mut e, kept): (usize, usize, usize)| {
        while s < e && b[s].is_whitespace() {
            s += 1;
        }
        while s < e && b[e - 1].is_whitespace() {
            e -= 1;
        }
        (s, e, kept.min(e - s))
    };
    // Read from the other end, a letter or word deleted beside its twin is elsewhere: can't tell.
    // Only a space more or less doesn't matter.
    let (mut one, mut other) = (place(false), place(true));
    if one != other {
        (one, other) = (one.map(bare), other.map(bare));
    }
    let Some((s, e, kept)) = one.filter(|_| one == other) else { return (one == other).then_some(None) };
    // One or two letters of many: other text that happens to begin or end with the same ones.
    if (kept < 3 && kept * 2 < to - from) || cuts_a_letter(&b, s) || cuts_a_letter(&b, e) {
        return None;
    }
    let spot = |at: usize| {
        let before = &b[..at];
        let start = before.iter().rposition(|c| PARA.starts_with(*c)).map_or(0, |i| i + 1);
        Spot { para: gap.new.0 + before.iter().filter(|c| PARA.starts_with(**c)).count(), at: at - start }
    };
    Some(Some((spot(s), spot(e))))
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

fn words_of(paras: &[&str], span: Span) -> String {
    let mut out = String::new();
    for (i, p) in paras.iter().enumerate().take(span.end.para + 1).skip(span.start.para) {
        let from = if i == span.start.para { span.start.at } else { 0 };
        let to = if i == span.end.para { span.end.at } else { usize::MAX };
        if i > span.start.para {
            out.push_str(PARA);
        }
        out.extend(p.chars().take(to).skip(from));
    }
    out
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
