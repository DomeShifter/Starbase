//! Card 171 slice 3: the formatting commands of the notes editor, as plain operations on the note
//! model (bold / italic / strikethrough, Normal text and headings 1-3, bullets, numbers, ticks,
//! clear formatting, indent, list autoformat, flipping a tick). Every command changes only the
//! blocks it touches (`Note::edit`), so untouched blocks keep their stored bytes.

use super::{Pos, append_runs, chars, clamp, len, split_runs};
use crate::note::{Block, Kind, Note, Run, Style};

/// An inline look the toolbar turns on and off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    Bold,
    Italic,
    Strike,
}

impl Mark {
    pub fn get(self, s: &Style) -> bool {
        match self {
            Mark::Bold => s.bold,
            Mark::Italic => s.italic,
            Mark::Strike => s.strike,
        }
    }
    pub fn set(self, s: &mut Style, on: bool) {
        match self {
            Mark::Bold => s.bold = on,
            Mark::Italic => s.italic = on,
            Mark::Strike => s.strike = on,
        }
    }
}

/// A block's style as the toolbar shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Para {
    #[default]
    Normal,
    /// Level 1..=3 (deeper stored headings show as 3).
    Heading(u8),
    Bullet,
    Numbered,
    Tick,
}

impl Para {
    pub fn of(kind: &Kind) -> Para {
        match kind {
            Kind::Heading(l) => Para::Heading((*l).clamp(1, 3)),
            Kind::Bullet { .. } => Para::Bullet,
            Kind::Numbered { .. } => Para::Numbered,
            Kind::Tick { .. } => Para::Tick,
            _ => Para::Normal,
        }
    }
    /// The word the text style menu shows.
    pub fn label(self) -> &'static str {
        match self {
            Para::Heading(1) => "Heading 1",
            Para::Heading(2) => "Heading 2",
            Para::Heading(_) => "Heading 3",
            _ => "Normal text",
        }
    }
}

/// A command from the toolbar or a shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cmd {
    Mark(Mark),
    /// Normal text or a heading (the text style menu).
    Style(Para),
    /// Bullets / numbers / ticks: on for the chosen lines, off again when they all are that list.
    List(Para),
    Clear,
    Indent(bool),
    /// Open the link form (Ctrl+K).
    Link,
}

/// Blocks the formatting commands apply to (text a person writes).
pub fn is_text(kind: &Kind) -> bool {
    matches!(kind, Kind::Paragraph | Kind::Heading(_) | Kind::Bullet { .. } | Kind::Numbered { .. } | Kind::Tick { .. } | Kind::Quote)
}

fn is_list(kind: &Kind) -> bool {
    matches!(kind, Kind::Bullet { .. } | Kind::Numbered { .. } | Kind::Tick { .. })
}

fn ordered(a: Pos, b: Pos) -> (Pos, Pos) {
    (a.min(b), a.max(b))
}

/// The character span of every text block between `a` and `b`: (block, from, to).
pub(super) fn spans(note: &Note, a: Pos, b: Pos) -> Vec<(usize, usize, usize)> {
    let (s, e) = ordered(clamp(note, a), clamp(note, b));
    (s.block..=e.block.min(note.blocks().len().saturating_sub(1)))
        .filter(|i| is_text(&note.blocks()[*i].kind))
        .map(|i| (i, if i == s.block { s.ch } else { 0 }, if i == e.block { e.ch } else { len(note, i) }))
        .collect()
}

/// Gives the characters `from..to` of `runs` a new look (`f`), joining runs that end up alike.
fn restyle(runs: &mut Vec<Run>, from: usize, to: usize, f: impl Fn(&mut Style)) {
    let tail = split_runs(runs, to);
    let mut mid = split_runs(runs, from);
    for r in &mut mid {
        f(&mut r.style);
    }
    let mut out = Vec::new();
    append_runs(&mut out, std::mem::take(runs));
    append_runs(&mut out, mid);
    append_runs(&mut out, tail);
    *runs = out;
}

fn style_at(runs: &[Run], ch: usize) -> Style {
    let mut start = 0;
    for r in runs {
        let n = chars(&r.text);
        if ch < start + n {
            return r.style;
        }
        start += n;
    }
    runs.last().map(|r| r.style).unwrap_or_default()
}

/// The look the toolbar shows lit: with a selection, a mark every selected character has; with only a
/// caret, the look of the character before it (the first one at a block's start).
pub fn marks_in(note: &Note, a: Pos, b: Pos) -> Style {
    if a == b {
        let p = clamp(note, a);
        let Some(block) = note.blocks().get(p.block) else { return Style::default() };
        return style_at(&block.runs, p.ch.saturating_sub(1));
    }
    let mut all = Style { bold: true, italic: true, strike: true, code: true };
    let mut any = false;
    for (i, from, to) in spans(note, a, b) {
        let mut start = 0;
        for r in &note.blocks()[i].runs {
            let n = chars(&r.text);
            if start < to && start + n > from {
                any = true;
                all.bold &= r.style.bold;
                all.italic &= r.style.italic;
                all.strike &= r.style.strike;
                all.code &= r.style.code;
            }
            start += n;
        }
    }
    if any { all } else { Style::default() }
}

/// The style of the block the caret is in.
pub fn para_at(note: &Note, p: Pos) -> Para {
    note.blocks().get(clamp(note, p).block).map_or(Para::Normal, |b| Para::of(&b.kind))
}

/// Bold / italic / strikethrough on for the selection, or off when every selected character has it.
/// Returns false when nothing is selected (the caller keeps it for the next typed text).
pub fn toggle_mark(note: &mut Note, a: Pos, b: Pos, m: Mark) -> bool {
    if a == b {
        return false;
    }
    let on = !m.get(&marks_in(note, a, b));
    set_marks(note, a, b, |s| m.set(s, on))
}

/// Changes the look of every selected character with `f`. Returns whether anything was selected.
pub fn set_marks(note: &mut Note, a: Pos, b: Pos, f: impl Fn(&mut Style) + Copy) -> bool {
    let mut did = false;
    for (i, from, to) in spans(note, a, b) {
        if from < to {
            restyle(&mut note.edit(i).runs, from, to, f);
            did = true;
        }
    }
    did
}

/// Splits paragraphs and quotes between `a` and `b` at their line ends, so a list or heading
/// applies to the chosen lines only. Returns `a` and `b` in the new blocks.
fn split_lines(note: &mut Note, a: Pos, b: Pos) -> (Pos, Pos) {
    let (mut s, mut e) = ordered(clamp(note, a), clamp(note, b));
    let mut i = s.block;
    while i <= e.block && i < note.blocks().len() {
        let block = &note.blocks()[i];
        let nl = block.text().chars().position(|c| c == '\n');
        if let (Kind::Paragraph | Kind::Quote, Some(nl)) = (&block.kind, nl) {
            let kind = block.kind.clone();
            let mut tail = split_runs(&mut note.edit(i).runs, nl);
            if let Some(first) = tail.first_mut() {
                first.text.remove(0);
            }
            tail.retain(|r| !r.text.is_empty());
            note.insert(i + 1, Block::new(kind, tail));
            for p in [&mut s, &mut e] {
                if p.block == i && p.ch > nl {
                    *p = Pos::new(i + 1, p.ch - nl - 1);
                } else if p.block > i {
                    p.block += 1;
                }
            }
        }
        i += 1;
    }
    (s, e)
}

fn list_indent(kind: &Kind) -> usize {
    match kind {
        Kind::Bullet { indent, .. } | Kind::Numbered { indent, .. } | Kind::Tick { indent, .. } => *indent,
        _ => 0,
    }
}

/// The number a new numbered item at block `i` gets: one more than the item above at its indent.
fn next_number(note: &Note, i: usize, indent: usize) -> u64 {
    match i.checked_sub(1).map(|j| &note.blocks()[j].kind) {
        Some(Kind::Numbered { indent: d, number }) if *d == indent => number + 1,
        _ => 1,
    }
}

fn kind_for(note: &Note, i: usize, p: Para) -> Kind {
    let old = &note.blocks()[i].kind;
    let indent = list_indent(old);
    match p {
        Para::Normal => Kind::Paragraph,
        Para::Heading(l) => Kind::Heading(l.clamp(1, 3)),
        Para::Bullet => match old {
            Kind::Bullet { .. } => old.clone(),
            _ => Kind::Bullet { indent, marker: '-' },
        },
        Para::Numbered => Kind::Numbered { indent, number: next_number(note, i, indent) },
        Para::Tick => match old {
            Kind::Tick { .. } => old.clone(),
            _ => Kind::Tick { indent, marker: '-', done: false },
        },
    }
}

/// Every text block between `a` and `b` becomes `p` (Normal text, a heading or a list). Returns the
/// selection in the new blocks.
pub fn set_para(note: &mut Note, a: Pos, b: Pos, p: Para) -> (Pos, Pos) {
    let caret_first = a <= b;
    let (s, e) = split_lines(note, a, b);
    for i in s.block..=e.block.min(note.blocks().len().saturating_sub(1)) {
        if !is_text(&note.blocks()[i].kind) {
            continue;
        }
        let kind = kind_for(note, i, p);
        if note.blocks()[i].kind != kind {
            let block = note.edit(i);
            block.kind = kind;
            if matches!(p, Para::Heading(_)) {
                // A heading is one line.
                // Headings already look bold: a bold mark inside one would only add `**` to the stored text.
                for r in &mut block.runs {
                    r.text = r.text.replace('\n', " ");
                    r.style.bold = false;
                }
            }
        }
    }
    if caret_first { (s, e) } else { (e, s) }
}

/// The list buttons: the lines become that list, or Normal text when they all already are.
pub fn toggle_list(note: &mut Note, a: Pos, b: Pos, p: Para) -> (Pos, Pos) {
    let all = spans(note, a, b).iter().all(|(i, _, _)| Para::of(&note.blocks()[*i].kind) == p);
    set_para(note, a, b, if all { Para::Normal } else { p })
}

/// Clear formatting: no bold / italic / strikethrough / code in the selection, and its lines become
/// Normal text. Links stay.
pub fn clear(note: &mut Note, a: Pos, b: Pos) -> (Pos, Pos) {
    set_marks(note, a, b, |s| *s = Style::default());
    set_para(note, a, b, Para::Normal)
}

/// Tab / Shift+Tab on list items: one level deeper or shallower. Returns whether anything moved.
pub fn indent(note: &mut Note, a: Pos, b: Pos, deeper: bool) -> bool {
    let mut did = false;
    for (i, _, _) in spans(note, a, b) {
        let kind = note.blocks()[i].kind.clone();
        let step = if matches!(kind, Kind::Numbered { .. }) { 3 } else { 2 };
        let new = match kind {
            Kind::Bullet { indent, marker } => Kind::Bullet { indent: shift(indent, step, deeper), marker },
            Kind::Numbered { indent, .. } => {
                let d = shift(indent, step, deeper);
                Kind::Numbered { indent: d, number: next_number(note, i, d) }
            }
            Kind::Tick { indent, marker, done } => Kind::Tick { indent: shift(indent, step, deeper), marker, done },
            _ => continue,
        };
        if new != note.blocks()[i].kind {
            note.edit(i).kind = new;
            did = true;
        }
    }
    did
}

fn shift(indent: usize, step: usize, deeper: bool) -> usize {
    if deeper { (indent + step).min(12) } else { indent.saturating_sub(step) }
}

/// Clicking a tick: done <-> not done. Returns whether block `i` was a tick.
pub fn flip_tick(note: &mut Note, i: usize) -> bool {
    match note.blocks().get(i).map(|b| b.kind.clone()) {
        Some(Kind::Tick { indent, marker, done }) => {
            note.edit(i).kind = Kind::Tick { indent, marker, done: !done };
            true
        }
        _ => false,
    }
}

/// Enter in an empty list item ends the list (a nested item first moves out one level). Returns the
/// caret when it did.
pub fn end_list_item(note: &mut Note, p: Pos) -> Option<Pos> {
    let p = clamp(note, p);
    let kind = note.blocks().get(p.block)?.kind.clone();
    if !is_list(&kind) || len(note, p.block) != 0 {
        return None;
    }
    if list_indent(&kind) > 0 {
        indent(note, p, p, false);
    } else {
        note.edit(p.block).kind = Kind::Paragraph;
    }
    Some(p)
}

/// Backspace at the very start of a list item or heading turns it into Normal text first.
pub fn unformat_at_start(note: &mut Note, p: Pos) -> bool {
    let p = clamp(note, p);
    match note.blocks().get(p.block).map(|b| &b.kind) {
        Some(Kind::Bullet { .. } | Kind::Numbered { .. } | Kind::Tick { .. } | Kind::Heading(_)) if p.ch == 0 => {
            note.edit(p.block).kind = Kind::Paragraph;
            true
        }
        _ => false,
    }
}

/// What typed characters at a line's start turn the line into.
fn auto_kind(prefix: &str, in_bullet: bool) -> Option<Kind> {
    match prefix {
        "[] " | "[ ] " => Some(Kind::Tick { indent: 0, marker: '-', done: false }),
        "[x] " | "[X] " => Some(Kind::Tick { indent: 0, marker: '-', done: true }),
        _ if in_bullet => None,
        "- " | "* " => Some(Kind::Bullet { indent: 0, marker: prefix.chars().next().unwrap_or('-') }),
        _ => {
            let n = prefix.strip_suffix(". ")?;
            (!n.is_empty() && n.len() <= 3 && n.bytes().all(|c| c.is_ascii_digit()))
                .then(|| Kind::Numbered { indent: 0, number: n.parse().unwrap_or(1) })
        }
    }
}

/// After a space was typed at `caret`: "- ", "* ", "1. ", "[] " at the start of a line of Normal text
/// make the line a bullet, numbered item or tick ("[] " in a bullet makes it a tick). Returns the
/// caret after the change (the typed characters are gone), or None when nothing matched.
pub fn autoformat(note: &mut Note, caret: Pos) -> Option<Pos> {
    let p = clamp(note, caret);
    let block = note.blocks().get(p.block)?;
    let in_bullet = matches!(block.kind, Kind::Bullet { .. });
    if !matches!(block.kind, Kind::Paragraph) && !in_bullet {
        return None;
    }
    let text: Vec<char> = block.text().chars().collect();
    let start = text[..p.ch].iter().rposition(|c| *c == '\n').map_or(0, |k| k + 1);
    let prefix: String = text[start..p.ch].iter().collect();
    let kind = auto_kind(&prefix, in_bullet)?;
    let kind = match (kind, &block.kind) {
        (Kind::Tick { done, .. }, Kind::Bullet { indent, marker }) => Kind::Tick { indent: *indent, marker: *marker, done },
        (k, _) => k,
    };
    let mut i = p.block;
    if start > 0 {
        let mut tail = split_runs(&mut note.edit(i).runs, start - 1);
        if let Some(first) = tail.first_mut() {
            first.text.remove(0);
        }
        tail.retain(|r| !r.text.is_empty());
        note.insert(i + 1, Block::new(Kind::Paragraph, tail));
        i += 1;
    }
    let n = p.ch - start;
    let block = note.edit(i);
    let rest = split_runs(&mut block.runs, n);
    block.runs = rest;
    block.kind = kind;
    Some(Pos::new(i, 0))
}

#[cfg(test)]
#[path = "format_tests.rs"]
mod tests;
