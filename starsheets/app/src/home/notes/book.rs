//! The `.notes` notebook file: one JSON file holds every note of a notebook.
//!
//! The layout carries a `format` number so later versions can upgrade old files, and every note has
//! its own `id` and `modified` time so two people's edits can be merged note by note later on.
//! Fields this version does not use yet (checklist items, colour, labels, pin, archive) are read and
//! written back untouched, and so is anything a newer version adds.

use serde::{Deserialize, Serialize};

/// The layout this build writes. A file with a higher number is opened view-only.
pub(super) const FORMAT: u32 = 1;
/// Cheap bounds on what one notebook may hold (the file is saved whole on every edit).
pub(super) const MAX_NOTES: usize = 5000;
pub(super) const MAX_TEXT: usize = 100_000;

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
    pub items: Vec<(bool, String)>,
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

fn clip(text: &str) -> String {
    match text.char_indices().nth(MAX_TEXT) {
        Some((at, _)) => text[..at].to_string(),
        None => text.to_string(),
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
        let taken: std::collections::HashSet<String> = book.notes.iter().map(|n| n.id.clone()).collect();
        let mut seen = std::collections::HashSet::new();
        let mut spare = 0usize;
        for note in &mut book.notes {
            if note.id.is_empty() || !seen.insert(note.id.clone()) {
                note.id = loop {
                    spare += 1;
                    let id = format!("fixed-{spare}");
                    if !taken.contains(&id) && !seen.contains(&id) {
                        break id;
                    }
                };
                seen.insert(note.id.clone());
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

    /// Changes a note's title and text; `modified` moves only when something really changed.
    pub(super) fn edit(&mut self, id: &str, title: &str, text: &str, now: &str) -> bool {
        let (title, text) = (clip(title.trim()), clip(text.trim_end()));
        let Some(note) = self.get_mut(id) else { return false };
        if note.title == title && note.text == text {
            return false;
        }
        note.title = title;
        note.text = text;
        note.modified = now.into();
        true
    }

    fn set_state(&mut self, id: &str, from: State, to: State, now: &str) -> bool {
        let Some(note) = self.get_mut(id).filter(|n| n.state == from) else { return false };
        note.state = to;
        note.modified = now.into();
        true
    }

    /// Deleting a note moves it to the notebook's own bin, where it stays until the bin is emptied.
    pub(super) fn bin(&mut self, id: &str, now: &str) -> bool {
        self.set_state(id, State::Active, State::Binned, now)
    }

    pub(super) fn restore(&mut self, id: &str, now: &str) -> bool {
        self.set_state(id, State::Binned, State::Active, now)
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
