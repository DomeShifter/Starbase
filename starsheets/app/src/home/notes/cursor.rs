//! The cursor in the open note, and in the "Take a note" box (card 700).
//! A field whose words somebody else changed is a new field, so that its Ctrl+Z
//! doesn't bring back the old ones: it gets the keyboard if the old one had it, at the same place in the words.

use egui::text::{CCursor, CCursorRange};
use egui::{Id, Response, TextEdit, Ui};

use super::state::Editor;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Field {
    Title,
    Text,
    /// A checklist's row, by its id ([`Editor::row_ids`]).
    Row(u64),
    /// "List item".
    NewRow,
}

/// The cursor, or what is selected: where it began and where it is now, in characters.
#[derive(Clone, Copy, Debug)]
struct Cursor {
    field: Field,
    ends: [usize; 2],
}

/// Where the keyboard is in the open note.
#[derive(Default)]
pub(super) struct Keyboard {
    /// As last drawn.
    at: Option<Cursor>,
    /// Where it goes when the note is drawn next: its field was replaced.
    goes: Option<Cursor>,
}

impl Keyboard {
    /// The title, the text, a row or "List item" had the keyboard when the note was last drawn.
    pub(super) fn is_here(&self) -> bool {
        self.at.is_some()
    }

    /// The note is about to be drawn: whichever field has the keyboard tells.
    pub(super) fn draws(&mut self) {
        self.at = None;
    }

    /// Draws a field of the note.
    pub(super) fn field(&mut self, ui: &mut Ui, field: Field, id: Id, edit: TextEdit<'_>) -> Response {
        if let Some(c) = self.goes.take_if(|c| c.field == field) {
            let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(c.ends[0]), CCursor::new(c.ends[1]))));
            state.store(ui.ctx(), id);
            // Before it is drawn: it gets the keys of this frame too.
            ui.memory_mut(|m| m.request_focus(id));
        }
        let r = ui.add(edit.id(id));
        if r.has_focus()
            && let Some(range) = TextEdit::load_state(ui.ctx(), id).and_then(|s| s.cursor.char_range())
        {
            self.at = Some(Cursor { field, ends: [range.secondary.index.0, range.primary.index.0] });
        }
        r
    }
}

/// The place in `new` that `at` is in `old`: with the most of the same letters right before and after it. With that.
fn place(old: &str, new: &str, at: usize) -> (usize, usize) {
    let (old, new): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
    let at = at.min(old.len());
    let same = |a: &mut dyn Iterator<Item = &char>, b: &mut dyn Iterator<Item = &char>| a.zip(b).take(64).take_while(|(a, b)| a == b).count();
    // Of equal ones the nearest to where it is if they wrote only after it, or only before it.
    let guess = if new.starts_with(&old[..at]) { at } else { new.len().saturating_sub(old.len() - at) };
    let score = |i: usize| same(&mut old[..at].iter().rev(), &mut new[..i].iter().rev()) + same(&mut old[at..].iter(), &mut new[i..].iter());
    (0..=new.len()).map(|i| (i, score(i))).max_by_key(|(i, score)| (*score, std::cmp::Reverse(i.abs_diff(guess)))).unwrap_or_default()
}

/// `theirs` in the place of `old`, which has the cursor. A space or a line just begun after the words stays, so that what
/// is typed next doesn't join theirs. In an empty field it goes behind theirs. What is selected stays so if it is the same
/// words now: else only the cursor stays, and the next letter replaces nothing nobody chose.
fn follow(old: &str, theirs: &str, ends: [usize; 2]) -> (String, [usize; 2]) {
    let (kept, new) = (old.trim_end(), theirs.trim_end());
    let (len, all) = (kept.chars().count(), new.chars().count());
    let tail = &old[kept.len()..];
    let end = if len == 0 { all } else { place(kept, new, len).0 };
    let after = new.chars().skip(end).take_while(|c| *c == ' ').count();
    let to_end = tail.contains('\n') || end == all;
    let chosen = |words: &str, [a, b]: [usize; 2]| words.chars().skip(a.min(b)).take(a.abs_diff(b)).collect::<String>();
    let was = chosen(old, ends);
    let ends = ends.map(|at| match at.checked_sub(len) {
        None => place(kept, new, at).0,
        Some(0) => end,
        Some(past) if to_end => all + past,
        Some(past) => end + past.min(after),
    });
    let words = if to_end && ends.iter().any(|e| *e > all) { format!("{new}{tail}") } else { theirs.to_string() };
    let same = chosen(&words, ends) == was;
    (words, if same { ends } else { [ends[1]; 2] })
}

/// The note's words and fields before others came in.
pub(super) struct Before {
    lines: Vec<String>,
    rows: Vec<u64>,
}

impl Editor {
    pub(super) fn before(&self) -> Before {
        let lines = if self.list { self.items.iter().map(|i| i.1.clone()).collect() } else { vec![self.text.clone()] };
        Before { lines, rows: if self.list { self.row_ids.clone() } else { vec![] } }
    }

    /// The title is `theirs` now.
    pub(super) fn retitle(&mut self, theirs: &str) {
        match self.keyboard.at.filter(|c| c.field == Field::Title) {
            Some(c) => {
                let (title, ends) = follow(&self.title, theirs, c.ends);
                self.title = title;
                self.keyboard.goes = Some(Cursor { ends, ..c });
            }
            None => self.title = theirs.into(),
        }
    }

    /// The text or the rows are others now: the keyboard goes to where it was in them.
    pub(super) fn follow_body(&mut self, was: &Before) {
        let Some(c) = self.keyboard.at else { return };
        // The place in the old text; rows are its lines.
        let all = was.lines.join("\n");
        let row = match c.field {
            Field::Title => return,
            Field::NewRow if self.list => return,
            Field::Row(id) if self.list && self.row_ids.contains(&id) => return,
            Field::Row(id) => was.rows.iter().position(|r| *r == id),
            Field::Text => Some(0),
            Field::NewRow => None,
        };
        let from = row.map(|row| was.lines[..row].iter().map(|l| l.chars().count() + 1).sum::<usize>());
        let ends = from.map_or([usize::MAX; 2], |from| c.ends.map(|e| from + e));
        if !self.list || self.boxed {
            let now = self.lines();
            let (text, ends) = match from {
                Some(_) => follow(&all, &now, ends),
                None => (now.clone(), [now.chars().count(); 2]),
            };
            self.set_lines(text);
            self.keyboard.goes = Some(Cursor { field: Field::Text, ends });
            return;
        }
        // The line it was in, and the row that is most like it now, of those that weren't there before.
        let mut start = 0;
        let line = all.split('\n').find(|l| {
            let here = ends[1] <= start + l.chars().count();
            start += if here { 0 } else { l.chars().count() + 1 };
            here
        });
        let line = line.unwrap_or_default();
        let ends = ends.map(|e| e.saturating_sub(start).min(line.chars().count()));
        let new = (0..self.items.len()).filter(|i| !was.rows.contains(&self.row_ids[*i]));
        let best = new.map(|i| (place(line.trim_end(), &self.items[i].1, ends[1]).1, i)).max_by_key(|(score, i)| (*score, std::cmp::Reverse(*i)));
        self.keyboard.goes = Some(match best {
            // Half of it at least: else it is another row, and what is typed next doesn't belong in it.
            Some((score, i)) if score > 0 && score * 2 >= line.trim_end().chars().count() => {
                let (words, ends) = follow(line, &self.items[i].1, ends);
                self.items[i].1 = words;
                Cursor { field: Field::Row(self.row_ids[i]), ends }
            }
            _ => Cursor { field: Field::NewRow, ends: [self.new_item.chars().count(); 2] },
        });
    }
}
