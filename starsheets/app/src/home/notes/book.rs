//! The `.notes` notebook file: one JSON file holds every note of a notebook.
//!
//! The layout carries a `format` number so later versions can upgrade old files, and every note has
//! its own `id` and `modified` time so two people's edits can be merged note by note later on.
//! Fields this version does not use yet (labels, archive) are read and
//! written back untouched, and so is anything a newer version adds.

use serde::{Deserialize, Serialize};

/// The layout this build writes. A file with a higher number is opened view-only.
pub(super) const FORMAT: u32 = 1;
/// Cheap bounds on what one notebook may hold (the file is saved whole on every edit).
pub(super) const MAX_NOTES: usize = 5000;
pub(super) const MAX_TEXT: usize = 100_000;
/// A checklist's rows, and the length of one row.
pub(super) const MAX_ITEMS: usize = 500;
pub(super) const MAX_ITEM: usize = 1000;
/// Labels: how many a notebook lists, and the length of one name.
pub(super) const MAX_LABELS: usize = 100;
pub(super) const MAX_LABEL: usize = 50;

/// One checklist row: ticked, and its words.
pub(super) type Item = (bool, String);

/// The colours a note can have, by name, each with a light and a dark shade.
pub(super) use starbase_design::current::notes::COLOURS;

/// The shade a named colour is drawn in. A name this version does not know has none (the note is
/// drawn plain and keeps its name in the file).
pub(super) fn shade(name: &str, dark: bool) -> Option<[u8; 3]> {
    COLOURS.iter().find(|c| c.0 == name).map(|c| starbase_design::parts(if dark { c.2 } else { c.1 }))
}

/// The Bin fields the server owns on each note (mirrors the server's list).
pub(super) const BIN_FIELDS: [&str; 4] = ["binned", "deleted_by", "deleted_by_id", "from_state"];

type Extra = serde_json::Map<String, serde_json::Value>;

pub(in crate::home) fn is_notebook(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("notes"))
}

/// The notebook's name as shown: the file name without `.notes`.
pub(super) fn title_of(name: &str) -> &str {
    if is_notebook(name) { name.rsplit_once('.').map_or(name, |(stem, _)| stem) } else { name }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum State {
    #[default]
    Active,
    Archived,
    Binned,
}

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
pub(super) struct Note {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub text: String,
    /// A checklist's rows (ticked, text). Filled = the note is a checklist; empty = a text note.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Item>,
    /// A colour by name, so light and dark mode can each pick their own shade.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    #[serde(default)]
    pub state: State,
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub modified: String,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub(super) struct Notebook {
    pub format: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default)]
    pub notes: Vec<Note>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for Notebook {
    fn default() -> Self {
        Self { format: FORMAT, labels: Vec::new(), notes: Vec::new(), extra: Extra::new() }
    }
}

pub(super) const LABEL_TOO_LONG: &str = "A label holds 50 characters at most.";

/// Why a notebook that lists `listed` labels can't have `name` as one more.
pub(super) fn no_room_for_label(name: &str, listed: usize) -> Option<&'static str> {
    if name.trim().chars().count() > MAX_LABEL {
        return Some(LABEL_TOO_LONG);
    }
    (listed >= MAX_LABELS).then_some("A notebook holds 100 labels at most.")
}

fn clip_to(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => text[..at].to_string(),
        None => text.to_string(),
    }
}

fn clip(text: &str) -> String {
    clip_to(text, MAX_TEXT)
}

/// Checklist rows as they are kept: trimmed, blank rows dropped, bounded in length and number.
pub(super) fn tidy(items: &[Item]) -> Vec<Item> {
    items.iter().filter(|item| !item.1.trim().is_empty()).take(MAX_ITEMS).map(|item| (item.0, clip_to(item.1.trim(), MAX_ITEM))).collect()
}

/// A text note turned into a checklist: one row for every line with words in it.
pub(super) fn to_items(text: &str) -> Vec<Item> {
    tidy(&text.lines().map(|line| (false, line.to_string())).collect::<Vec<_>>())
}

/// A checklist turned back into text: one line per row (the ticks are dropped).
pub(super) fn to_text(items: &[Item]) -> String {
    items.iter().map(|item| item.1.trim()).filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n")
}

/// The order a checklist's rows are shown in: rows still to do first, ticked rows sunk below them.
/// Each group keeps its order in the file. The numbers are places in `items`.
pub(super) fn shown_order(items: &[Item]) -> Vec<usize> {
    let open = items.iter().enumerate().filter(|(_, item)| !item.0);
    let done = items.iter().enumerate().filter(|(_, item)| item.0);
    open.chain(done).map(|(i, _)| i).collect()
}

/// Dragging a row onto another: the dragged row takes that row's place and the rows between move up
/// or down by one.
pub(super) fn move_item(items: &mut Vec<Item>, from: usize, to: usize) -> bool {
    if from == to || from >= items.len() || to >= items.len() {
        return false;
    }
    let item = items.remove(from);
    items.insert(to, item);
    true
}

impl Note {
    pub(super) fn is_list(&self) -> bool {
        !self.items.is_empty()
    }
}

impl Notebook {
    /// Reads a notebook file. Whatever a file claims is checked here, never trusted: too many notes
    /// is an error, and a note without an id (or with one already used) gets a fresh one.
    pub(super) fn parse(bytes: &[u8]) -> Result<Self, String> {
        let mut book: Self = serde_json::from_slice(bytes).map_err(|_| "This file is not a valid notebook.".to_string())?;
        if book.format == 0 {
            return Err("This file is not a valid notebook.".into());
        }
        if book.notes.len() > MAX_NOTES {
            return Err(format!("This notebook holds more than {MAX_NOTES} notes."));
        }
        // Card 148 L6: the same rule as the server's (shared), so both agree which note is which.
        let ids: Vec<&str> = book.notes.iter().map(|n| n.id.as_str()).collect();
        let fixed = starbase_design::note_ids::repair(&ids);
        for (note, new) in book.notes.iter_mut().zip(fixed) {
            if let Some(id) = new {
                note.id = id;
            }
        }
        Ok(book)
    }

    pub(super) fn to_bytes(&self) -> Option<Vec<u8>> {
        serde_json::to_vec(self).ok()
    }

    /// Made by a newer Starbase: shown, never saved over.
    pub(super) fn newer(&self) -> bool {
        self.format > FORMAT
    }

    pub(super) fn get(&self, id: &str) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }

    fn get_mut(&mut self, id: &str) -> Option<&mut Note> {
        self.notes.iter_mut().find(|n| n.id == id)
    }

    /// The notes on the wall, in file order (newest first: `add` puts a new note in front).
    #[cfg(test)]
    pub(super) fn active(&self) -> impl Iterator<Item = &Note> {
        self.notes.iter().filter(|n| n.state == State::Active)
    }

    pub(super) fn count(&self, state: State) -> usize {
        self.notes.iter().filter(|n| n.state == state).count()
    }

    /// Adds a text note in front. Nothing is added when both parts are blank, the id is taken or
    /// the notebook is full.
    pub(super) fn add(&mut self, id: &str, title: &str, text: &str, now: &str) -> bool {
        if (title.trim().is_empty() && text.trim().is_empty()) || id.is_empty() || self.get(id).is_some() || self.notes.len() >= MAX_NOTES {
            return false;
        }
        let note = Note {
            id: id.into(),
            title: clip(title.trim()),
            text: clip(text.trim_end()),
            created: now.into(),
            modified: now.into(),
            ..Note::default()
        };
        self.notes.insert(0, note);
        true
    }

    /// Adds a checklist in front. With no rows that have words it is added as a text note (or not at all).
    pub(super) fn add_list(&mut self, id: &str, title: &str, items: &[Item], now: &str) -> bool {
        let items = tidy(items);
        if !self.add(id, if items.is_empty() { title } else { "-" }, "", now) {
            return false;
        }
        if !items.is_empty() {
            self.notes[0].title = clip(title.trim());
            self.notes[0].items = items;
        }
        true
    }

    /// Changes a note's title and text; `modified` moves only when something really changed.
    /// A checklist given text becomes a text note: a note is one or the other.
    pub(super) fn edit(&mut self, id: &str, title: &str, text: &str, now: &str) -> bool {
        let (title, text) = (clip(title.trim()), clip(text.trim_end()));
        let Some(note) = self.get_mut(id) else { return false };
        if note.title == title && note.text == text && note.items.is_empty() {
            return false;
        }
        note.title = title;
        note.text = text;
        note.items.clear();
        note.modified = now.into();
        true
    }

    /// Changes a checklist's title and rows (a text note given rows becomes a checklist). With no
    /// rows that have words nothing changes: use `edit` to make it a text note.
    pub(super) fn edit_list(&mut self, id: &str, title: &str, items: &[Item], now: &str) -> bool {
        let (title, items) = (clip(title.trim()), tidy(items));
        let Some(note) = self.get_mut(id) else { return false };
        if items.is_empty() || (note.title == title && note.items == items && note.text.is_empty()) {
            return false;
        }
        note.title = title;
        note.text.clear();
        note.items = items;
        note.modified = now.into();
        true
    }

    /// Ticks or unticks one checklist row (its place in `items`).
    pub(super) fn tick(&mut self, id: &str, index: usize, now: &str) -> bool {
        let Some(note) = self.get_mut(id) else { return false };
        let Some(item) = note.items.get_mut(index) else { return false };
        item.0 = !item.0;
        note.modified = now.into();
        true
    }

    /// Pins a note to the top of the wall, or lets it go.
    pub(super) fn pin(&mut self, id: &str, on: bool, now: &str) -> bool {
        let Some(note) = self.get_mut(id).filter(|n| n.pinned != on) else { return false };
        note.pinned = on;
        note.modified = now.into();
        true
    }

    /// Gives a note one of the named colours, or none. A name that is not a colour changes nothing.
    pub(super) fn colour(&mut self, id: &str, name: Option<&str>, now: &str) -> bool {
        if name.is_some_and(|name| shade(name, false).is_none()) {
            return false;
        }
        let Some(note) = self.get_mut(id).filter(|n| n.colour.as_deref() != name) else { return false };
        note.colour = name.map(str::to_string);
        note.modified = now.into();
        true
    }

    fn set_state(&mut self, id: &str, from: State, to: State, now: &str) -> bool {
        let Some(note) = self.get_mut(id).filter(|n| n.state == from) else { return false };
        note.state = to;
        note.modified = now.into();
        true
    }

    /// Deleting a note moves it to the notebook's own bin, where it stays until the bin is emptied. Where it was is
    /// kept as the server does.
    pub(super) fn bin(&mut self, id: &str, now: &str) -> bool {
        let archived = self.set_state(id, State::Archived, State::Binned, now);
        if !archived && !self.set_state(id, State::Active, State::Binned, now) {
            return false;
        }
        if let Some(note) = self.get_mut(id) {
            note.extra.insert("from_state".into(), if archived { "archived" } else { "active" }.into());
        }
        true
    }

    /// A note that isn't in the Bin carries none of its fields.
    pub(super) fn clear_bin_fields(&mut self, id: &str) {
        if let Some(note) = self.get_mut(id) {
            note.extra.retain(|k, _| !BIN_FIELDS.contains(&k.as_str()));
        }
    }

    /// Back to where it was deleted from (the server's `from_state`: the wall, or the Archive).
    pub(super) fn restore(&mut self, id: &str, now: &str) -> bool {
        let back = match self.get(id).and_then(|n| n.extra.get("from_state")).and_then(|v| v.as_str()) {
            Some("archived") => State::Archived,
            _ => State::Active,
        };
        self.set_state(id, State::Binned, back, now)
    }

    /// Moves a note out of the wall into the archive (it is unpinned: the archive has no pinned group).
    pub(super) fn archive(&mut self, id: &str, now: &str) -> bool {
        if !self.set_state(id, State::Active, State::Archived, now) {
            return false;
        }
        if let Some(note) = self.get_mut(id) {
            note.pinned = false;
        }
        true
    }

    pub(super) fn unarchive(&mut self, id: &str, now: &str) -> bool {
        self.set_state(id, State::Archived, State::Active, now)
    }

    /// Removes one note from the bin for good. Only a binned note can go this way.
    pub(super) fn delete_forever(&mut self, id: &str) -> bool {
        let before = self.notes.len();
        self.notes.retain(|n| !(n.id == id && n.state == State::Binned));
        self.notes.len() != before
    }

    pub(super) fn has_label(&self, name: &str) -> bool {
        self.labels.iter().any(|l| l.to_lowercase() == name.to_lowercase())
    }

    /// Adds a label to the notebook's list. Blank, too long, a name already there (any case) or too
    /// many labels: nothing is added.
    pub(super) fn add_label(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || no_room_for_label(name, self.labels.len()).is_some() || self.has_label(name) {
            return false;
        }
        self.labels.push(name.to_string());
        true
    }

    /// Renames a label in the list and on every note that has it. The new name must be free. A note in the Bin stays
    /// as it is: the server changes nothing there either.
    pub(super) fn rename_label(&mut self, old: &str, new: &str, now: &str) -> bool {
        let new = new.trim();
        if new.is_empty() || new.chars().count() > MAX_LABEL || new == old || !self.labels.iter().any(|l| l == old) {
            return false;
        }
        if self.has_label(new) && new.to_lowercase() != old.to_lowercase() {
            return false;
        }
        for label in self.labels.iter_mut().filter(|l| *l == old) {
            *label = new.to_string();
        }
        for note in self.notes.iter_mut().filter(|n| n.state != State::Binned && n.labels.iter().any(|l| l == old)) {
            for label in &mut note.labels {
                if label == old {
                    *label = new.to_string();
                }
            }
            note.modified = now.into();
        }
        true
    }

    /// How many notes deleting this label takes it off.
    pub(super) fn labelled(&self, name: &str) -> usize {
        self.notes.iter().filter(|n| n.state != State::Binned && n.labels.iter().any(|l| l == name)).count()
    }

    /// Takes a label out of the list and off every note (the notes stay), except in the Bin, as for a rename.
    pub(super) fn delete_label(&mut self, name: &str, now: &str) -> bool {
        if !self.labels.iter().any(|l| l == name) {
            return false;
        }
        self.labels.retain(|l| l != name);
        for note in self.notes.iter_mut().filter(|n| n.state != State::Binned && n.labels.iter().any(|l| l == name)) {
            note.labels.retain(|l| l != name);
            note.modified = now.into();
        }
        true
    }

    /// Gives a note a label of the notebook's list, or takes it off. An unknown label changes nothing.
    pub(super) fn set_label(&mut self, id: &str, name: &str, on: bool, now: &str) -> bool {
        if on && !self.labels.iter().any(|l| l == name) {
            return false;
        }
        let Some(note) = self.get_mut(id).filter(|n| n.labels.iter().any(|l| l == name) != on) else { return false };
        if on {
            note.labels.push(name.to_string());
        } else {
            note.labels.retain(|l| l != name);
        }
        note.modified = now.into();
        true
    }

    /// The notes one view shows, after the search and the filters. Notes and label views show active
    /// notes (pinned first); the archive and bin show theirs in file order.
    pub(super) fn shown(&self, view: View, filter: &Filter) -> Vec<&Note> {
        let state = match view {
            View::Notes => State::Active,
            View::Archive => State::Archived,
            View::Bin => State::Binned,
        };
        let mut list: Vec<&Note> = self.notes.iter().filter(|n| n.state == state && filter.matches(n)).collect();
        if view == View::Notes {
            list.sort_by_key(|n| !n.pinned);
        }
        list
    }
}

/// Which part of the notebook is shown.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum View {
    #[default]
    Notes,
    Archive,
    Bin,
}

/// The search words and the label and colour filters over a view.
#[derive(Clone, Default, PartialEq, Debug)]
pub(super) struct Filter {
    pub search: String,
    pub label: Option<String>,
    pub colour: Option<String>,
}

impl Filter {
    pub(super) fn is_set(&self) -> bool {
        !self.search.trim().is_empty() || self.label.is_some() || self.colour.is_some()
    }

    /// Every word typed (any case) must be somewhere in the title, the text, a checklist row or a label.
    pub(super) fn matches(&self, note: &Note) -> bool {
        if self.label.as_ref().is_some_and(|l| !note.labels.contains(l)) || self.colour.as_ref().is_some_and(|c| note.colour.as_ref() != Some(c)) {
            return false;
        }
        let words = self.search.to_lowercase();
        if words.trim().is_empty() {
            return true;
        }
        let hay = [note.title.as_str(), note.text.as_str()]
            .into_iter()
            .chain(note.items.iter().map(|i| i.1.as_str()))
            .chain(note.labels.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join("\n")
            .to_lowercase();
        words.split_whitespace().all(|w| hay.contains(w))
    }
}

/// What a card on the wall shows of a note's text: the first lines, with "…" when there is more.
pub(super) fn preview(text: &str, lines: usize, chars: usize) -> String {
    let mut out = String::new();
    let mut cut = false;
    for (i, line) in text.lines().enumerate() {
        if i == lines {
            cut = true;
            break;
        }
        if i > 0 {
            out.push('\n');
        }
        out.push_str(line);
    }
    if let Some((at, _)) = out.char_indices().nth(chars) {
        out.truncate(at);
        cut = true;
    }
    if cut {
        out.push('…');
    }
    out
}

/// Which column each card goes in: every card joins the column that is shortest so far, so cards of
/// different heights fill the wall evenly while reading order stays roughly left to right.
pub(super) fn columns(heights: &[f32], count: usize, gap: f32) -> Vec<Vec<usize>> {
    let mut columns = vec![Vec::new(); count.max(1)];
    let mut filled = vec![0.0f32; count.max(1)];
    for (i, height) in heights.iter().enumerate() {
        let shortest = (0..filled.len()).min_by(|a, b| filled[*a].total_cmp(&filled[*b])).unwrap_or(0);
        columns[shortest].push(i);
        filled[shortest] += height + gap;
    }
    columns
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names() {
        assert!(is_notebook("Notes.notes") && is_notebook("Shopping.NOTES"));
        assert!(!is_notebook("notes") && !is_notebook("Notes.kanban") && !is_notebook("meeting-notes.docx"));
        assert_eq!(title_of("Shopping.notes"), "Shopping");
        assert_eq!(title_of("a.b.notes"), "a.b");
    }

    #[test]
    fn a_new_notebook_round_trips_with_its_format_number() {
        let mut book = Notebook::default();
        assert!(book.add("a", " Milk ", "two pints\n", "2026-01-01T10:00:00Z"));
        let bytes = book.to_bytes().unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["format"], 1);
        assert_eq!(json["notes"][0]["id"], "a");
        assert_eq!(json["notes"][0]["title"], "Milk");
        assert_eq!(json["notes"][0]["text"], "two pints");
        assert_eq!(json["notes"][0]["state"], "active");
        assert_eq!(json["notes"][0]["created"], "2026-01-01T10:00:00Z");
        assert_eq!(json["notes"][0]["modified"], "2026-01-01T10:00:00Z");
        assert_eq!(Notebook::parse(&bytes).unwrap(), book);
    }

    #[test]
    fn add_edit_bin_restore() {
        let mut book = Notebook::default();
        assert!(!book.add("a", "  ", "\n", "t0"), "a blank note is not kept");
        assert!(book.add("a", "First", "", "t1"));
        assert!(book.add("b", "", "Second", "t2"));
        assert!(!book.add("b", "Again", "", "t3"), "an id is used once");
        assert_eq!(book.active().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["b", "a"], "newest first");

        assert!(!book.edit("a", "First", "", "t4"), "no change");
        assert_eq!(book.get("a").unwrap().modified, "t1");
        assert!(book.edit("a", "First", "more", "t5"));
        assert_eq!((book.get("a").unwrap().text.as_str(), book.get("a").unwrap().modified.as_str()), ("more", "t5"));
        assert_eq!(book.get("a").unwrap().created, "t1");
        assert!(!book.edit("zz", "x", "y", "t6"));

        assert!(book.bin("a", "t7"));
        assert!(!book.bin("a", "t8"), "already in the bin");
        assert_eq!(book.active().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["b"]);
        assert_eq!((book.count(State::Binned), book.count(State::Active)), (1, 1));
        assert_eq!(book.get("a").unwrap().text, "more", "a binned note keeps its words");
        assert_eq!(book.get("b").unwrap().modified, "t2", "other notes are untouched");
        assert!(book.restore("a", "t9") && !book.restore("b", "t9"));
        assert_eq!(book.count(State::Binned), 0);
    }

    #[test]
    fn later_fields_and_unknown_fields_survive_a_save() {
        let file = br#"{"format":1,"labels":["Home"],"theme":"x","notes":[
            {"id":"n1","title":"List","text":"","items":[[true,"milk"]],"colour":"sage","labels":["Home"],
             "pinned":true,"state":"archived","created":"c","modified":"m","reminder":{"at":"later"}}]}"#;
        let mut book = Notebook::parse(file).unwrap();
        assert!(book.add("n2", "New", "", "t"));
        let json: serde_json::Value = serde_json::from_slice(&book.to_bytes().unwrap()).unwrap();
        let old = &json["notes"][1];
        assert_eq!(json["theme"], "x");
        assert_eq!(json["labels"][0], "Home");
        assert_eq!(old["items"][0][1], "milk");
        assert_eq!((old["colour"].as_str(), old["pinned"].as_bool(), old["state"].as_str()), (Some("sage"), Some(true), Some("archived")));
        assert_eq!(old["reminder"]["at"], "later");
        assert_eq!(book.active().count(), 1, "an archived note is not on the wall");
    }

    #[test]
    fn checklists() {
        let mut book = Notebook::default();
        let rows = [(false, " milk ".to_string()), (false, "  ".to_string()), (true, "eggs".to_string())];
        assert!(book.add_list("l", "Shop", &rows, "t1"));
        assert!(!book.add_list("e", " ", &[(false, " ".into())], "t1"), "no title and no rows: nothing to keep");
        assert!(book.add_list("t", "Only a title", &[], "t1"));
        assert!(!book.get("t").unwrap().is_list());
        let list = book.get("l").unwrap();
        assert!(list.is_list() && list.text.is_empty());
        assert_eq!((list.title.as_str(), list.items.clone()), ("Shop", vec![(false, "milk".to_string()), (true, "eggs".to_string())]));
        let json: serde_json::Value = serde_json::from_slice(&book.to_bytes().unwrap()).unwrap();
        assert_eq!(json["notes"][1]["items"], serde_json::json!([[false, "milk"], [true, "eggs"]]));

        assert!(book.tick("l", 0, "t2") && !book.tick("l", 9, "t3") && !book.tick("zz", 0, "t3"));
        assert_eq!((book.get("l").unwrap().items[0].0, book.get("l").unwrap().modified.as_str()), (true, "t2"));
        assert!(book.tick("l", 0, "t4"));
        assert!(!book.get("l").unwrap().items[0].0, "a second tick unticks");

        let same = book.get("l").unwrap().items.clone();
        assert!(!book.edit_list("l", "Shop", &same, "t5"), "no change");
        assert!(book.edit_list("l", "Shop", &[(false, "bread".into()), (false, "milk".into())], "t6"));
        assert_eq!(book.get("l").unwrap().modified, "t6");
        assert!(!book.edit_list("l", "Shop", &[(false, " ".into())], "t7"), "a list is never left with no rows");

        // One or the other: text makes it a text note, rows make it a checklist.
        assert!(book.edit("l", "Shop", "bread\nmilk", "t8"));
        assert!(!book.get("l").unwrap().is_list());
        assert!(book.edit_list("l", "Shop", &to_items("bread\n\n milk "), "t9"));
        let list = book.get("l").unwrap();
        assert_eq!((list.text.as_str(), to_text(&list.items)), ("", "bread\nmilk".to_string()));

        let many: Vec<Item> = (0..MAX_ITEMS + 5).map(|i| (false, format!("{i}"))).collect();
        assert_eq!(tidy(&many).len(), MAX_ITEMS);
        assert_eq!(tidy(&[(true, "é".repeat(MAX_ITEM + 3))])[0].1.chars().count(), MAX_ITEM);
    }

    #[test]
    fn done_rows_sink_and_rows_move() {
        let rows = |marks: &[(bool, &str)]| marks.iter().map(|(on, text)| (*on, text.to_string())).collect::<Vec<Item>>();
        let mut items = rows(&[(true, "a"), (false, "b"), (true, "c"), (false, "d")]);
        assert_eq!(shown_order(&items), [1, 3, 0, 2], "to do first, done below, each in file order");
        assert_eq!(shown_order(&[]), Vec::<usize>::new());
        for (from, to, want) in [(1, 3, "acdb"), (3, 1, "adbc"), (0, 0, "abcd"), (0, 4, "abcd"), (4, 0, "abcd"), (0, 3, "bcda")] {
            let mut moved = rows(&[(false, "a"), (false, "b"), (false, "c"), (false, "d")]);
            assert_eq!(move_item(&mut moved, from, to), want != "abcd", "{from} -> {to}");
            assert_eq!(moved.iter().map(|item| item.1.as_str()).collect::<String>(), want, "{from} -> {to}");
        }
        assert!(move_item(&mut items, 3, 1));
        assert_eq!(shown_order(&items), [1, 2, 0, 3]);
    }

    #[test]
    fn pin_and_colour() {
        let mut book = Notebook::default();
        for (id, at) in [("a", "t1"), ("b", "t2"), ("c", "t3")] {
            assert!(book.add(id, id, "", at));
        }
        let order = |book: &Notebook| book.shown(View::Notes, &Filter::default()).iter().map(|n| n.id.clone()).collect::<String>();
        assert_eq!(order(&book), "cba");
        assert!(book.pin("a", true, "t4") && !book.pin("a", true, "t5") && !book.pin("zz", true, "t5"));
        assert!(book.pin("b", true, "t6"));
        assert_eq!(order(&book), "bac", "pinned first, each group newest first");
        assert_eq!(book.get("a").unwrap().modified, "t4");
        assert!(book.bin("b", "t7"));
        assert_eq!(order(&book), "ac", "a binned note is not on the wall, pinned or not");
        assert!(book.pin("a", false, "t8"));
        assert_eq!(order(&book), "ca");

        // Every colour: kept by name, each with a light and a dark shade that differ.
        let mut names = std::collections::HashSet::new();
        for (name, light, dark) in COLOURS {
            assert!(names.insert(name) && !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase()), "{name}");
            assert!(book.colour("c", Some(name), name), "{name}");
            assert!(!book.colour("c", Some(name), "again"), "{name}: no change");
            assert_eq!((book.get("c").unwrap().colour.as_deref(), book.get("c").unwrap().modified.as_str()), (Some(name), name));
            assert_eq!(shade(name, false), Some(starbase_design::parts(light)));
            assert_eq!(shade(name, true), Some(starbase_design::parts(dark)));
            assert_ne!(light, dark, "{name}");
        }
        assert!(shade("sage", false).is_some(), "the plan's example colour exists");
        assert!(!book.colour("c", Some("no-such-colour"), "t9") && shade("no-such-colour", false).is_none());
        assert!(book.colour("c", None, "t10") && !book.colour("c", None, "t11"));
        let json: serde_json::Value = serde_json::from_slice(&book.to_bytes().unwrap()).unwrap();
        assert!(json["notes"][0].get("colour").is_none() && json["notes"][0].get("pinned").is_none());
    }

    #[test]
    fn archive_bin_and_restore() {
        let mut book = Notebook::default();
        for id in ["a", "b", "c"] {
            assert!(book.add(id, id, "", "t0"));
        }
        assert!(book.pin("a", true, "t1"));
        assert!(book.archive("a", "t2") && !book.archive("a", "t3"), "once");
        assert!(!book.get("a").unwrap().pinned, "an archived note is unpinned");
        let all = Filter::default();
        let ids = |book: &Notebook, v: View| book.shown(v, &all).iter().map(|n| n.id.clone()).collect::<String>();
        assert_eq!((ids(&book, View::Notes), ids(&book, View::Archive), ids(&book, View::Bin)), ("cb".into(), "a".into(), String::new()));
        assert!(book.bin("a", "t4") && book.restore("a", "t4"), "an archived note can be deleted");
        assert_eq!(book.get("a").unwrap().state, State::Archived, "back where it was");
        assert!(!book.archive("a", "t5") && book.unarchive("a", "t6") && !book.unarchive("a", "t7"));
        assert!(book.bin("b", "t7") && book.bin("c", "t8"));
        assert_eq!(ids(&book, View::Bin), "cb");
        assert!(book.restore("b", "t9") && !book.restore("b", "t9"));
        assert!(!book.delete_forever("b"), "a note on the wall is not deleted for good");
        assert!(book.delete_forever("c") && book.get("c").is_none());
        assert!(book.bin("a", "t10") && book.bin("b", "t10"));
        assert!(book.delete_forever("a") && book.delete_forever("b") && book.notes.is_empty());
    }

    #[test]
    fn labels_manage_add_rename_delete() {
        let mut book = Notebook::default();
        assert!(book.add("a", "A", "", "t0") && book.add("b", "B", "", "t0"));
        assert!(book.add_label(" Home ") && !book.add_label("home") && !book.add_label("  ") && !book.add_label(&"x".repeat(MAX_LABEL + 1)));
        assert!(book.add_label("Study"));
        assert!(!book.set_label("a", "Nope", true, "t1"), "only listed labels");
        assert!(book.set_label("a", "Home", true, "t1") && !book.set_label("a", "Home", true, "t2"));
        assert!(book.set_label("a", "Study", true, "t3") && book.set_label("b", "Home", true, "t3"));
        assert!(book.set_label("a", "Study", false, "t4") && !book.set_label("a", "Study", false, "t5"));
        assert_eq!(book.get("a").unwrap().modified, "t4");
        assert!(!book.rename_label("Home", "Study", "t6"), "the new name must be free");
        assert!(!book.rename_label("Nope", "X", "t6") && !book.rename_label("Home", " ", "t6"));
        assert!(book.rename_label("Home", "House", "t6"));
        assert_eq!(book.labels, ["House", "Study"]);
        assert_eq!(
            (book.get("a").unwrap().labels.clone(), book.get("b").unwrap().labels.clone()),
            (vec!["House".to_string()], vec!["House".to_string()])
        );
        assert!(book.rename_label("House", "house", "t7"), "only the case changes");
        assert!(book.delete_label("house", "t8") && !book.delete_label("house", "t8"));
        assert!(book.get("a").unwrap().labels.is_empty() && book.get("b").unwrap().labels.is_empty());
        assert_eq!(book.labels, ["Study"]);
        assert_eq!(book.notes.len(), 2, "deleting a label keeps the notes");
        for i in 0..MAX_LABELS {
            book.add_label(&format!("l{i}"));
        }
        assert_eq!(book.labels.len(), MAX_LABELS);
    }

    #[test]
    fn search_and_filters() {
        let mut book = Notebook::default();
        book.labels = vec!["Home".into(), "Study".into()];
        assert!(book.add("a", "Milk run", "oat milk and BREAD", "t0"));
        assert!(book.add_list("b", "Jobs", &[(false, "call Dave".into()), (true, "buy eggs".into())], "t0"));
        assert!(book.add("c", "Essay", "psychology", "t0"));
        assert!(book.set_label("a", "Home", true, "t1") && book.set_label("c", "Study", true, "t1") && book.colour("c", Some("sage"), "t1"));
        assert!(book.pin("b", true, "t1"));
        let find = |book: &Notebook, view: View, search: &str, label: Option<&str>, colour: Option<&str>| {
            let f = Filter { search: search.into(), label: label.map(Into::into), colour: colour.map(Into::into) };
            book.shown(view, &f).iter().map(|n| n.id.clone()).collect::<String>()
        };
        assert_eq!(find(&book, View::Notes, "", None, None), "bca", "pinned first");
        assert_eq!(find(&book, View::Notes, "bread", None, None), "a", "text, any case");
        assert_eq!(find(&book, View::Notes, "EGGS", None, None), "b", "a checklist row");
        assert_eq!(find(&book, View::Notes, "study", None, None), "c", "a label name");
        assert_eq!(find(&book, View::Notes, "milk oat", None, None), "a", "all words, any order");
        assert_eq!(find(&book, View::Notes, "milk dave", None, None), "");
        assert_eq!(find(&book, View::Notes, "", Some("Home"), None), "a");
        assert_eq!(find(&book, View::Notes, "", None, Some("sage")), "c");
        assert_eq!(find(&book, View::Notes, "essay", Some("Home"), None), "", "filters combine");
        assert_eq!(find(&book, View::Notes, "  ", None, None), "bca", "blank search = everything");
        assert!(book.archive("a", "t2"));
        assert_eq!(find(&book, View::Notes, "milk", None, None), "", "an archived note is not on the wall");
        assert_eq!(find(&book, View::Archive, "milk", Some("Home"), None), "a");
        assert!(Filter { label: Some("x".into()), ..Filter::default() }.is_set() && !Filter::default().is_set());
    }

    #[test]
    fn untrusted_files_are_checked() {
        for bad in [&b"not json"[..], b"[]", b"{}", br#"{"format":0,"notes":[]}"#, br#"{"format":1,"notes":[{"state":"odd"}]}"#] {
            assert!(Notebook::parse(bad).is_err(), "{}", String::from_utf8_lossy(bad));
        }
        assert!(Notebook::parse(br#"{"format":1}"#).unwrap().notes.is_empty());
        let book = Notebook::parse(br#"{"format":1,"notes":[{"id":"a"},{"id":"a"},{},{"id":"fixed-1"}]}"#).unwrap();
        let mut ids: Vec<_> = book.notes.iter().map(|n| n.id.clone()).collect();
        assert!(ids.iter().all(|id| !id.is_empty()));
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 4, "every note ends up with its own id");
        assert_eq!(book.notes[0].id, "a");

        let many = format!(r#"{{"format":1,"notes":[{}]}}"#, vec!["{}"; MAX_NOTES + 1].join(","));
        assert!(Notebook::parse(many.as_bytes()).is_err());
        assert!(Notebook::parse(br#"{"format":2,"notes":[]}"#).unwrap().newer());

        let mut book = Notebook::default();
        book.add("long", "t", &"é".repeat(MAX_TEXT + 5), "t");
        assert_eq!(book.get("long").unwrap().text.chars().count(), MAX_TEXT);
    }

    #[test]
    fn card_preview_is_cut_by_lines_and_length() {
        assert_eq!(preview("one\ntwo", 10, 100), "one\ntwo");
        assert_eq!(preview("1\n2\n3", 2, 100), "1\n2…");
        assert_eq!(preview("ééééé", 10, 3), "ééé…");
        assert_eq!(preview("", 10, 3), "");
    }

    #[test]
    fn wall_columns_fill_the_shortest_first() {
        assert_eq!(columns(&[100.0, 20.0, 20.0, 80.0, 200.0], 2, 10.0), vec![vec![0, 4], vec![1, 2, 3]]);
        assert_eq!(columns(&[5.0, 5.0], 0, 0.0), vec![vec![0, 1]]);
        assert_eq!(columns(&[], 3, 0.0), vec![Vec::<usize>::new(); 3]);
    }
}

#[cfg(test)]
mod blank_notebook_tests {
    use super::*;

    /// Card 293 test 28: the notebook the server makes (`api/new?kind=notes`) is today's new one.
    #[test]
    fn the_servers_blank_notebook_is_the_default_notebook() {
        assert_eq!(Notebook::parse(starbase_templates::BLANK_NOTEBOOK.as_bytes()).unwrap(), Notebook::default());
        assert_eq!(Notebook::default().to_bytes().unwrap(), starbase_templates::BLANK_NOTEBOOK.as_bytes());
    }
}
