//! Card 171 slice 4: links and spelling in the notes editor. Pure link operations on the note come
//! first (unit tested), then the link chip under the caret (frame r2-5), the Ctrl+K / toolbar Link
//! form, and the red wavy underlines with their right-click menu (the app lends its checker with
//! [`set_spell`]; code and link text are never checked).
//!
//! The chip and the form never change the note themselves: their buttons queue an [`Act`] that the
//! editor runs at the start of the next frame, so every change is one undo step.

use std::cell::Cell;
use std::ops::Range;

use egui::{Color32, Pos2, Rect, RichText, Stroke, Ui, vec2};

use super::format;
use super::{Pos, append_runs, chars, delete_range, insert, split_runs};
use crate::half_written::WindowField;
use crate::link_address::clean_url;
use crate::note::{Link, Note, Run};
use crate::ui::word_menu::{WORD_MENU_WIDTH, WordAct};
use crate::ui::{Look, menu_row, primary_button, quiet_button, secondary_button, text_field};

/// A link in one block: its characters `from..to`, shown words and address.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkSpan {
    pub block: usize,
    pub from: usize,
    pub to: usize,
    pub url: String,
    pub text: String,
}

/// The link the caret is inside (strictly: not at its first or last edge), if any.
pub fn link_at(note: &Note, p: Pos) -> Option<LinkSpan> {
    let b = note.blocks().get(p.block)?;
    if !format::is_text(&b.kind) {
        return None;
    }
    let mut spans: Vec<LinkSpan> = Vec::new();
    let mut at = 0;
    for r in &b.runs {
        let n = chars(&r.text);
        if let Some(l) = &r.link {
            match spans.last_mut() {
                Some(s) if s.url == l.url && s.to == at => {
                    s.to += n;
                    s.text.push_str(&r.text);
                }
                _ => spans.push(LinkSpan { block: p.block, from: at, to: at + n, url: l.url.clone(), text: r.text.clone() }),
            }
        }
        at += n;
    }
    spans.into_iter().find(|s| s.from < p.ch && p.ch < s.to)
}

fn relink(runs: &mut Vec<Run>, from: usize, to: usize, link: Option<Link>) {
    let tail = split_runs(runs, to);
    let mut mid = split_runs(runs, from);
    for r in &mut mid {
        r.link = link.clone();
    }
    let mut out = Vec::new();
    append_runs(&mut out, std::mem::take(runs));
    append_runs(&mut out, mid);
    append_runs(&mut out, tail);
    *runs = out;
}

/// The address without scheme, for the chip (`quotes.example.org/badges-4471`).
pub fn short_url(url: &str, max: usize) -> String {
    let u = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).or_else(|| url.strip_prefix("mailto:")).unwrap_or(url);
    let u = u.trim_end_matches('/');
    if u.chars().count() > max { format!("{}…", u.chars().take(max.saturating_sub(1)).collect::<String>()) } else { u.to_string() }
}

/// Makes the selection `a..b` a link to `url`. Returns whether anything was selected.
pub fn set_link(note: &mut Note, a: Pos, b: Pos, url: &str) -> bool {
    let mut did = false;
    for (i, from, to) in format::spans(note, a, b) {
        if from < to {
            relink(&mut note.edit(i).runs, from, to, Some(Link { url: url.to_string(), bare: false }));
            did = true;
        }
    }
    did
}

/// Takes the link off, keeping the words.
pub fn remove_link(note: &mut Note, s: &LinkSpan) {
    relink(&mut note.edit(s.block).runs, s.from, s.to, None);
}

/// Replaces a link's words and address. Returns the caret after it.
pub fn edit_link(note: &mut Note, s: &LinkSpan, text: &str, url: &str) -> Pos {
    let link = Some(Link { url: url.to_string(), bare: text == url });
    if text == s.text {
        relink(&mut note.edit(s.block).runs, s.from, s.to, link);
        return Pos::new(s.block, s.to);
    }
    let at = delete_range(note, Pos::new(s.block, s.from), Pos::new(s.block, s.to));
    let end = insert(note, at, text);
    relink(&mut note.edit(at.block).runs, at.ch, end.ch, link);
    end
}

/// Puts new link words in place of the selection (or at a bare caret).
pub fn insert_link(note: &mut Note, a: Pos, b: Pos, text: &str, url: &str) -> Pos {
    let at = delete_range(note, a, b);
    let end = insert(note, at, text);
    relink(&mut note.edit(at.block).runs, at.ch, end.ch, Some(Link { url: url.to_string(), bare: text == url }));
    end
}

/// What the chip, the form and the spell menu ask the editor to do next frame.
#[derive(Clone, Debug)]
pub enum Act {
    Remove(LinkSpan),
    Apply,
    Cancel,
    /// Close the spell menu.
    Close,
    Replace {
        block: usize,
        from: usize,
        to: usize,
        with: String,
    },
}

/// The Ctrl+K / Edit form.
#[derive(Clone, Debug, Default)]
pub struct Form {
    pub edit: Option<LinkSpan>,
    pub text: String,
    pub url: String,
    pub bad: bool,
    pub fresh: bool,
    pub sel: (Pos, Pos),
}

/// Opens the form for the caret/selection: a link under the caret is edited, a selection of one line
/// becomes the words, a bare caret starts empty.
pub fn open_form(note: &Note, caret: Pos, anchor: Pos) -> Form {
    if caret == anchor
        && let Some(s) = link_at(note, caret)
    {
        return Form { text: s.text.clone(), url: s.url.clone(), edit: Some(s), fresh: true, sel: (anchor, caret), bad: false };
    }
    let (a, b) = (anchor.min(caret), anchor.max(caret));
    let text = if a.block == b.block { super::text_between(note, a, b) } else { String::new() };
    let (a, b) = if text.is_empty() { (caret, caret) } else { (a, b) };
    Form { text, url: String::new(), edit: None, bad: false, fresh: true, sel: (a, b) }
}

/// Runs the form: `Some(new caret)` when the note changed, `None` (form kept, marked bad) when the
/// address is refused.
pub fn apply_form(note: &mut Note, f: &mut Form) -> Option<Pos> {
    let url = clean_url(&f.url);
    let text = f.text.replace('\n', " ");
    let Some(url) = url else {
        f.bad = true;
        return None;
    };
    let text = if text.trim().is_empty() { short_url(&url, 60) } else { text };
    Some(match &f.edit {
        Some(s) => edit_link(note, s, &text, &url),
        None => insert_link(note, f.sel.0, f.sel.1, &text, &url),
    })
}

/// The app's spell checker, lent to the editor each frame.
#[derive(Clone, Copy)]
pub struct SpellHook {
    pub generation: fn() -> u64,
    pub check: fn(&str) -> Vec<Range<usize>>,
    pub suggest: fn(&str) -> Vec<String>,
    pub ignore: fn(&str),
    pub ignore_icon: fn() -> Option<egui::Image<'static>>,
    /// The dictionary's rows for a word that is marked or not ([`crate::ui::word_menu::word_rows`]).
    pub rows: fn(&mut Ui, &str, bool) -> Option<WordAct>,
    /// Does what was chosen there.
    pub act: fn(&egui::Context, &WordAct),
}

thread_local! {
    static SPELL: Cell<Option<SpellHook>> = const { Cell::new(None) };
}

/// Lends the checker; without it nothing is underlined.
pub fn set_spell(h: SpellHook) {
    SPELL.with(|s| s.set(Some(h)));
}

pub fn spell() -> Option<SpellHook> {
    SPELL.with(Cell::get)
}

/// Misspelt words of every block: (block, from, to) in characters. Code and link text are skipped.
pub fn misspelt(note: &Note, hook: &SpellHook, blocks: Range<usize>) -> Vec<(usize, usize, usize)> {
    let mut out = Vec::new();
    for (i, b) in note.blocks().iter().enumerate() {
        if !blocks.contains(&i) || !format::is_text(&b.kind) {
            continue;
        }
        let masked: String = b.runs.iter().flat_map(|r| r.text.chars().map(|c| if r.style.code || r.link.is_some() { ' ' } else { c })).collect();
        if masked.trim().is_empty() {
            continue;
        }
        for r in (hook.check)(&masked) {
            out.push((i, masked[..r.start].chars().count(), masked[..r.end].chars().count()));
        }
    }
    out
}

/// A red wavy line under `rect`'s bottom edge (the same in Sheets, Docs and the notes).
pub fn wavy(painter: &egui::Painter, rect: Rect) {
    crate::ui::wavy_underline(painter, rect, crate::ui::WAVE_SPELLING);
}

/// Whether `at` (from the text's corner) is on the characters `a..b`, not in the empty room beside or below them.
pub fn over_word(galley: &egui::Galley, a: usize, b: usize, at: egui::Vec2) -> bool {
    let [first, last] = [a, b].map(|i| galley.pos_from_cursor(egui::text::CCursor::new(i)));
    // A word that is wrapped over two lines is on both.
    let rows = if (first.min.y - last.min.y).abs() < 1.0 {
        vec![Rect::from_min_max(first.min, last.max)]
    } else {
        vec![
            Rect::from_min_max(first.min, Pos2::new(galley.rect.right(), first.max.y)),
            Rect::from_min_max(Pos2::new(galley.rect.left(), last.min.y), last.max),
        ]
    };
    rows.iter().any(|r| r.expand(1.0).contains(at.to_pos2()))
}

/// The open right-click menu on a word.
#[derive(Clone, Debug)]
pub struct SpellMenu {
    pub block: usize,
    pub from: usize,
    pub to: usize,
    pub word: String,
    /// It is misspelt.
    pub marked: bool,
    pub list: Vec<String>,
    pub pos: Pos2,
    pub rect: Option<Rect>,
}

fn area(ctx: &egui::Context, id: (&str, &str), pos: Pos2, add: impl FnOnce(&mut Ui)) -> Rect {
    egui::Area::new(egui::Id::unique(id)).fixed_pos(pos).order(egui::Order::Foreground).show(ctx, |ui| add(ui)).response.rect
}

/// Draws the spell menu. Returns its rect and what was picked (text to put in, or a word list change).
pub fn spell_menu_ui(
    ctx: &egui::Context,
    look: &Look,
    salt: &str,
    m: &SpellMenu,
    hook: &SpellHook,
    acts: &mut Vec<Act>,
    targets: &mut Vec<(String, Rect)>,
) -> Rect {
    area(ctx, ("rich_note_spell", salt), m.pos + vec2(0.0, 4.0), |ui| {
        egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(0, 8)).show(ui, |ui| {
            ui.set_width(WORD_MENU_WIDTH);
            if m.marked && m.list.is_empty() {
                ui.label(RichText::new("No suggestions").color(look.dim).size(13.0));
            }
            for (i, s) in m.list.iter().enumerate() {
                let r = menu_row(ui, look, None, s, "", true);
                targets.push((format!("spell:suggest:{i}"), r.rect));
                if r.clicked() {
                    acts.push(Act::Replace { block: m.block, from: m.from, to: m.to, with: s.clone() });
                }
            }
            if m.marked {
                ui.separator();
                let r = menu_row(ui, look, (hook.ignore_icon)(), "Ignore all", "", true);
                targets.push(("spell:ignore-all".into(), r.rect));
                if r.clicked() {
                    (hook.ignore)(&m.word);
                    acts.push(Act::Close);
                }
            }
            if let Some(act) = (hook.rows)(ui, &m.word, m.marked) {
                (hook.act)(ctx, &act);
                acts.push(Act::Close);
            }
        });
    })
}

/// Where the chip goes: under the caret, pulled inside `bounds` (the visible notes box), above the
/// caret when there is no room below. Narrow boxes get a narrower chip.
pub fn chip_place(caret: Rect, bounds: Rect, height: f32) -> (Pos2, f32) {
    let width = 340.0f32.min((bounds.width() - 8.0).max(120.0));
    let x = caret.left().clamp(bounds.left() + 4.0, (bounds.right() - width - 4.0).max(bounds.left() + 4.0));
    let below = caret.bottom() + 4.0;
    let y = if below + height > bounds.bottom() + 24.0 { (caret.top() - 4.0 - height).max(bounds.top() - 24.0) } else { below };
    (Pos2::new(x, y), width)
}

pub const CHIP_H: f32 = 40.0;
pub const FORM_H: f32 = 170.0;

/// The chip for the link under the caret: address, Open, Edit, then (after a divider) a muted
/// "Remove link". Returns its rect; target names are `link-chip`, `link-open`, `link-edit`,
/// `link-remove`.
#[allow(clippy::too_many_arguments)]
pub fn chip_ui(
    ctx: &egui::Context,
    look: &Look,
    salt: &str,
    s: &LinkSpan,
    at: (Pos2, f32),
    acts: &mut Vec<Act>,
    edit: &mut bool,
    targets: &mut Vec<(String, Rect)>,
) -> Rect {
    let (pos, width) = at;
    let rect = area(ctx, ("rich_note_chip", salt), pos, |ui| {
        egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
            ui.set_width(width - 20.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let room = ((width - 230.0) / 7.0).max(8.0) as usize;
                ui.label(RichText::new(short_url(&s.url, room)).color(look.accent).underline().size(13.0));
                let r = ui.add(quiet_button(look, None, "Open", false)).on_hover_text("Open in a new tab");
                targets.push(("link-open".into(), r.rect));
                if r.clicked() {
                    ctx.open_url(egui::OpenUrl::new_tab(&s.url));
                }
                let r = ui.add(quiet_button(look, None, "Edit", false)).on_hover_text("Change the words and the address");
                targets.push(("link-edit".into(), r.rect));
                if r.clicked() {
                    *edit = true;
                }
                let x = ui.cursor().left();
                ui.painter().vline(x, ui.max_rect().y_range(), Stroke::new(1.0, look.edge));
                ui.add_space(4.0);
                let r = ui
                    .add(egui::Button::new(RichText::new("Remove link").color(look.dim).size(13.0)).frame(false))
                    .on_hover_text("Keep the words, take the link off (Ctrl+Z undoes it)");
                targets.push(("link-remove".into(), r.rect));
                if r.clicked() {
                    acts.push(Act::Remove(s.clone()));
                }
            });
        });
    });
    targets.push(("link-chip".into(), rect));
    rect
}

/// The form: Text, Address, Apply / Cancel. Fields are targets `link-text`, `link-url`, buttons
/// `link-apply`, `link-cancel`.
pub fn form_ui(
    ctx: &egui::Context,
    look: &Look,
    salt: &str,
    f: &mut Form,
    at: (Pos2, f32),
    acts: &mut Vec<Act>,
    targets: &mut Vec<(String, Rect)>,
) -> Rect {
    let (pos, width) = at;
    let rect = area(ctx, ("rich_note_form", salt), pos, |ui| {
        egui::Frame::popup(ui.style()).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
            ui.set_width(width - 24.0);
            ui.label(RichText::new("Text").size(13.0).color(look.dim));
            let r = text_field(ui, look, "link-text", &mut WindowField(&mut f.text), "Words to show");
            targets.push(("link-text".into(), r.rect));
            ui.add_space(4.0);
            ui.label(RichText::new("Address").size(13.0).color(look.dim));
            let r2 = text_field(ui, look, "link-url", &mut WindowField(&mut f.url), "https://…");
            targets.push(("link-url".into(), r2.rect));
            if f.fresh {
                if f.text.is_empty() {
                    r.request_focus()
                } else {
                    r2.request_focus()
                }
                f.fresh = false;
            }
            if r2.changed() {
                f.bad = false;
            }
            if f.bad {
                ui.add(crate::ui::copyable(
                    RichText::new("Use a web address (https://…) or an email address").size(12.0).color(Color32::from_rgb(217, 48, 37)),
                ));
            }
            let enter = (r.lost_focus() || r2.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let a = ui.add(primary_button(look, "Save"));
                targets.push(("link-apply".into(), a.rect));
                let c = ui.add(secondary_button(look, "Cancel"));
                targets.push(("link-cancel".into(), c.rect));
                if a.clicked() || enter {
                    acts.push(Act::Apply);
                }
                if c.clicked() {
                    acts.push(Act::Cancel);
                }
            });
        });
    });
    targets.push(("link-form".into(), rect));
    rect
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(src: &str) -> Note {
        Note::parse(src)
    }

    #[test]
    fn the_caret_inside_a_link_finds_it_and_the_edges_do_not() {
        let n = md("see [the quote](https://q.example.org/a) now\n");
        let s = link_at(&n, Pos::new(0, 8)).expect("inside");
        assert_eq!((s.from, s.to, s.url.as_str(), s.text.as_str()), (4, 13, "https://q.example.org/a", "the quote"));
        assert!(link_at(&n, Pos::new(0, 4)).is_none() && link_at(&n, Pos::new(0, 13)).is_none() && link_at(&n, Pos::new(0, 2)).is_none());
    }

    #[test]
    fn remove_keeps_the_words_and_selecting_words_then_a_link_makes_them_one() {
        let mut n = md("see [the quote](https://q.example.org/a) now\n");
        let s = link_at(&n, Pos::new(0, 8)).unwrap();
        remove_link(&mut n, &s);
        assert_eq!(n.to_markdown(), "see the quote now\n");
        assert!(set_link(&mut n, Pos::new(0, 0), Pos::new(0, 3), "https://x.example.org/"));
        assert_eq!(n.to_markdown(), "[see](https://x.example.org/) the quote now\n");
    }

    #[test]
    fn editing_changes_words_and_address() {
        let mut n = md("see [the quote](https://q.example.org/a) now\n");
        let s = link_at(&n, Pos::new(0, 8)).unwrap();
        let end = edit_link(&mut n, &s, "price", "https://p.example.org/");
        assert_eq!(n.to_markdown(), "see [price](https://p.example.org/) now\n");
        assert_eq!(end, Pos::new(0, 9));
        let at = Pos::new(0, 0);
        let end = insert_link(&mut n, at, at, "go", "https://g.example.org/");
        assert_eq!((n.to_markdown().as_str(), end.ch), ("[go](https://g.example.org/)see [price](https://p.example.org/) now\n", 2));
    }

    #[test]
    fn addresses_are_made_safe() {
        assert_eq!(clean_url(" example.org/x ").as_deref(), Some("https://example.org/x"));
        assert_eq!(clean_url("a@b.co").as_deref(), Some("mailto:a@b.co"));
        assert_eq!(clean_url("https://a.b/c").as_deref(), Some("https://a.b/c"));
        assert!(
            clean_url("javascript:alert(1)").is_none()
                && clean_url("two words.org").is_none()
                && clean_url("nodot").is_none()
                && clean_url("").is_none()
        );
        assert_eq!(short_url("https://quotes.example.org/badges-4471/", 40), "quotes.example.org/badges-4471");
        assert_eq!(short_url("https://abcdefghijkl.example.org", 10), "abcdefghi…");
    }

    #[test]
    fn spelling_skips_code_and_links() {
        let n = md("wrng `cde` [lnk](https://x.example.org/) fine\n");
        let hook = SpellHook {
            generation: || 1,
            check: |t| {
                t.match_indices("wrng")
                    .map(|(i, w)| i..i + w.len())
                    .chain(t.match_indices("cde").map(|(i, w)| i..i + w.len()))
                    .chain(t.match_indices("lnk").map(|(i, w)| i..i + w.len()))
                    .collect()
            },
            suggest: |_| vec![],
            ignore: |_| {},
            ignore_icon: || None,
            rows: |_, _, _| None,
            act: |_, _| {},
        };
        assert_eq!(misspelt(&n, &hook, 0..1), vec![(0, 0, 4)]);
        assert!(misspelt(&n, &hook, 1..5).is_empty());
    }

    #[test]
    fn the_chip_stays_inside_the_box_and_flips_above_when_low() {
        let bounds = Rect::from_min_max(Pos2::new(100.0, 100.0), Pos2::new(740.0, 500.0));
        let (p, w) = chip_place(Rect::from_min_size(Pos2::new(700.0, 200.0), vec2(1.5, 20.0)), bounds, CHIP_H);
        assert!(p.x + w <= bounds.right() && p.y > 200.0, "{p:?} {w}");
        let (p, _) = chip_place(Rect::from_min_size(Pos2::new(300.0, 490.0), vec2(1.5, 20.0)), bounds, CHIP_H);
        assert!(p.y < 490.0, "flips above: {p:?}");
        let (_, w) = chip_place(
            Rect::from_min_size(Pos2::new(120.0, 200.0), vec2(1.5, 20.0)),
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(300.0, 400.0)),
            CHIP_H,
        );
        assert!(w <= 292.0, "narrow box, shorter chip: {w}");
    }
}
