//! Card 171 slice 5: rich paste and copy for the notes editor.
//!
//! The browser's paste listener (crate starbase-clipboard) hands the page's `text/html` over with the
//! plain text that came with it ([`offer_html`]). When egui then reports that plain text as a paste, the
//! editor asks [`take_html`] for the matching HTML, turns it into note blocks
//! ([`crate::note::html::blocks_from_html`]) and puts them in with [`paste_blocks`]. Plain paste
//! (Ctrl+Shift+V: browsers send no HTML then) and text without HTML go in literally.
//!
//! Copy ([`copy_forms`]) gives the selected blocks as Markdown text (plain text when nothing in the
//! selection is formatted) and as HTML; the app puts both on the clipboard ([`take_copy`]).

use std::cell::RefCell;

use super::{Pos, append_runs, chars, clamp, split_runs};
use crate::note::html::blocks_to_html;
use crate::note::{Block, Kind, Note, Run, Style};

thread_local! {
    static HTML: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
    static COPY: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

fn same_text(a: &str, b: &str) -> bool {
    a.replace("\r\n", "\n").trim() == b.replace("\r\n", "\n").trim()
}

/// The page's clipboard HTML for the paste that is about to arrive, with its plain text.
pub fn offer_html(plain: &str, html: String) {
    HTML.with(|h| *h.borrow_mut() = Some((plain.to_string(), html)));
}

/// The offered HTML, once, when it belongs to this pasted text. Anything offered is dropped either way.
pub fn take_html(pasted: &str) -> Option<String> {
    HTML.with(|h| h.borrow_mut().take()).filter(|(plain, _)| same_text(plain, pasted)).map(|(_, html)| html)
}

/// What the last Copy/Cut in the editor wants on the clipboard: (text, html), once.
pub fn take_copy() -> Option<(String, String)> {
    COPY.with(|c| c.borrow_mut().take())
}

fn text_capable(k: &Kind) -> bool {
    matches!(k, Kind::Paragraph | Kind::Heading(_) | Kind::Quote | Kind::Bullet { .. } | Kind::Numbered { .. } | Kind::Tick { .. })
}

fn is_item(k: &Kind) -> bool {
    matches!(k, Kind::Bullet { .. } | Kind::Numbered { .. } | Kind::Tick { .. })
}

/// Puts pasted blocks into the note at `at` (the selection is already gone); returns the caret after them.
/// One short piece of text goes inline into the line; several blocks split the line around them.
pub fn paste_blocks(note: &mut Note, at: Pos, mut blocks: Vec<Block>) -> Pos {
    while blocks.last().is_some_and(|b| b.kind == Kind::Blank) {
        blocks.pop();
    }
    if blocks.is_empty() {
        return at;
    }
    if note.blocks().is_empty() {
        note.insert(0, Block::new(Kind::Paragraph, Vec::new()));
    }
    let p = clamp(note, at);
    let kind = note.blocks()[p.block].kind.clone();
    // Inline: one paragraph of text into a line of text.
    if blocks.len() == 1 && blocks[0].kind == Kind::Paragraph && text_capable(&kind) {
        let mut runs = std::mem::take(&mut blocks[0].runs);
        if matches!(kind, Kind::Heading(_)) {
            for r in &mut runs {
                r.text = r.text.replace('\n', " ");
                r.style = Style { bold: false, ..r.style };
            }
        }
        let n: usize = runs.iter().map(|r| chars(&r.text)).sum();
        let b = note.edit(p.block);
        let tail = split_runs(&mut b.runs, p.ch);
        append_runs(&mut b.runs, runs);
        append_runs(&mut b.runs, tail);
        return Pos::new(p.block, p.ch + n);
    }
    let mut at_block = p.block;
    let mut tail: Vec<Run> = Vec::new();
    let mut tail_kind = Kind::Paragraph;
    if text_capable(&kind) {
        tail = split_runs(&mut note.edit(p.block).runs, p.ch);
        tail_kind = match &kind {
            Kind::Heading(_) => Kind::Paragraph,
            k => k.clone(),
        };
        let head_empty = note.blocks()[p.block].runs.iter().all(|r| r.text.is_empty());
        if head_empty && matches!(kind, Kind::Paragraph) {
            note.remove(p.block);
            at_block = p.block;
        } else if blocks[0].kind == Kind::Paragraph {
            let first = blocks.remove(0);
            append_runs(&mut note.edit(p.block).runs, first.runs);
            at_block = p.block + 1;
        } else {
            at_block = p.block + 1;
        }
    } else if kind == Kind::Blank {
        note.remove(p.block);
    } else {
        at_block = p.block + 1;
    }
    let mut last = Pos::new(at_block.saturating_sub(1), 0);
    let mut last_len = note.blocks().get(last.block).map_or(0, |_| super::len(note, last.block));
    if blocks.is_empty() {
        last = Pos::new(p.block, super::len(note, p.block));
        last_len = last.ch;
    }
    for b in blocks {
        let at_end = at_block.min(note.blocks().len());
        last = Pos::new(at_end, 0);
        note.insert(at_end, b);
        last_len = super::len(note, at_end);
        at_block = at_end + 1;
    }
    last.ch = last_len;
    if tail.iter().any(|r| !r.text.is_empty()) {
        let after = note.blocks().get(last.block).map(|b| b.kind.clone());
        if after.as_ref().is_some_and(|k| is_item(k) && !is_item(&tail_kind)) {
            note.insert(at_block, Block::new(Kind::Blank, Vec::new()));
            at_block += 1;
        }
        note.insert(at_block, Block::new(tail_kind, tail));
    }
    last
}

/// The blocks between two positions, cut to the selection (a kept block or rule comes whole).
pub fn slice(note: &Note, a: Pos, b: Pos) -> Vec<Block> {
    let (a, b) = (a.min(b), a.max(b));
    let mut out = Vec::new();
    for i in a.block..=b.block.min(note.blocks().len().saturating_sub(1)) {
        let src = &note.blocks()[i];
        let mut runs = src.runs.clone();
        if !matches!(src.kind, Kind::Kept | Kind::Rule | Kind::Blank) {
            if i == b.block {
                split_runs(&mut runs, b.ch);
            }
            if i == a.block {
                runs = split_runs(&mut runs, a.ch);
            }
        }
        out.push(Block::new(src.kind.clone(), runs));
    }
    out
}

/// (text, html) for the clipboard. `html` is empty when nothing in the selection is formatted: then
/// the text is the plain text, symbols as typed.
pub fn copy_forms(blocks: &[Block], plain: &str) -> (String, String) {
    let formatted = blocks
        .iter()
        .any(|b| !matches!(b.kind, Kind::Paragraph | Kind::Blank) || b.runs.iter().any(|r| r.style != Style::default() || r.link.is_some()));
    if !formatted {
        return (plain.to_string(), String::new());
    }
    let md = Note::from_blocks(blocks.to_vec()).to_markdown();
    (md.trim_end_matches('\n').to_string(), blocks_to_html(blocks))
}

/// Remembers what the app should put on the clipboard for this Copy/Cut.
pub fn set_copy(text: &str, html: &str) {
    if !html.is_empty() {
        COPY.with(|c| *c.borrow_mut() = Some((text.to_string(), html.to_string())));
    }
}
