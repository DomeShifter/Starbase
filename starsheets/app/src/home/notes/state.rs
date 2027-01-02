//! The Notes state and its plain types (what the wall draws from): split from `app.rs` so they and the
//! wall's screen tests also build natively. The browser side (loading, saving, the address bar) is `app.rs`.

use std::{cell::RefCell, rc::Rc};

#[cfg(target_arch = "wasm32")]
use crate::home::header::Workspace;

use starbase_design::ui::not_open::Why;

use super::book::{self, BIN_FIELDS, Filter, Item, Note, Notebook, State, View};
use super::keep_copy::{Got, Keeping};
use super::merge::{Copied, merge, words};
use super::wall::called;

/// The refusals a sign-in ends (card 424): signed out, or somebody else is signed in now.
pub(super) fn needs_sign_in(status: u16) -> bool {
    status == 401 || status == starbase_design::page_person::STATUS
}

/// Why something wasn't saved: the words for the bar, and the status they came with (0: none, or not a refusal).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Trouble {
    pub words: String,
    pub status: u16,
}

impl std::ops::Deref for Trouble {
    type Target = str;
    fn deref(&self) -> &str {
        &self.words
    }
}

impl From<String> for Trouble {
    fn from(words: String) -> Self {
        Self { words, status: 0 }
    }
}

impl From<&str> for Trouble {
    fn from(words: &str) -> Self {
        words.to_string().into()
    }
}

pub(super) enum Response {
    Opened(Notebook, String),
    Saved(String),
    Failed(Trouble),
    /// A save got no answer (the server restarts, the network is away): sent again by itself.
    Unreached(String),
    /// A save was refused as out of date: the notebook as the server has it, and its version.
    Newer(Vec<u8>, String),
    /// Read again in case it changed (`asked`: the version this page had then). No `bytes`: it didn't, or the server says
    /// no, and that is nothing to say anything about.
    Seen {
        bytes: Vec<u8>,
        version: String,
        asked: String,
    },
    /// Reading it again got no answer: tried again by itself, without a word.
    NotSeen,
    /// The server has no such notebook for this person (card 647), in its words.
    NotHere(Trouble),
    /// Refused with [`needs_sign_in`], in the server's words.
    SignIn(String),
    /// An answer to "Save my text as a copy" (card 680), which is about another notebook.
    Copy(Got),
    /// An `api/notes` answer to a list, a notebook action or the Share window: the request's
    /// name, the HTTP status (0 = the server could not be reached) and the JSON body.
    Reply(&'static str, u16, serde_json::Value),
}

/// One row of "My notebooks" / "Shared with me", as `GET api/notes` gave it (card 311).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ShelfRow {
    pub id: String,
    pub name: String,
    pub count: Option<usize>,
    /// owner / edit / view
    pub role: String,
    /// The owner's display name, for rows shared with me.
    pub owner: String,
    /// How many other people one of mine is shared with; 0 for rows shared with me.
    pub shared_with: u64,
    /// ok / unavailable / too_big / ...
    pub state: String,
}

impl ShelfRow {
    pub(super) fn mine(&self) -> bool {
        starbase_design::Role::parse(&self.role) == Some(starbase_design::Role::Owner)
    }
    /// Others can open it: it is somebody else's, or mine and shared.
    pub(super) fn others_see_it(&self) -> bool {
        !self.mine() || self.shared_with > 0
    }
    pub(super) fn reachable(&self) -> bool {
        self.state == "ok"
    }
}

/// A deleted notebook in the Notes Bin.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BinBook {
    pub key: String,
    /// Names this binning for Delete forever / Empty (the key plus the server's id of this binning).
    pub ticket: String,
    pub name: String,
    pub days_left: u64,
}

/// Whether a list could be read. Never "empty" until the server said so.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Reach {
    #[default]
    Loading,
    Ready,
    Unavailable,
}

/// The notebooks the server listed, and the Notes Bin.
#[derive(Default)]
pub(super) struct Shelf {
    pub reach: Reach,
    pub rows: Vec<ShelfRow>,
    pub bin_reach: Reach,
    pub bin: Vec<BinBook>,
    /// The Notes Bin is shown instead of a notebook.
    pub bin_open: bool,
}

impl Shelf {
    /// `GET api/notes` answered. Anything but a clear "ok" is "can't be reached", never "no notebooks".
    pub(super) fn take_list(&mut self, status: u16, v: &serde_json::Value) {
        if status != 200 || v["state"] != "ok" || !v["rows"].is_array() {
            self.reach = Reach::Unavailable;
            return;
        }
        let text = |r: &serde_json::Value, k: &str| r[k].as_str().unwrap_or("").to_string();
        self.rows = v["rows"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| ShelfRow {
                id: text(r, "id"),
                name: text(r, "name"),
                count: r["notes"].as_u64().map(|n| n as usize),
                role: text(r, "role"),
                owner: text(r, "owner"),
                shared_with: r["shared_with"].as_u64().unwrap_or(0),
                state: if r["state"].is_null() { "unavailable".into() } else { text(r, "state") },
            })
            .collect();
        self.reach = Reach::Ready;
    }

    /// `GET api/notes/bin` answered.
    pub(super) fn take_bin(&mut self, status: u16, v: &serde_json::Value) {
        if status != 200 || v["state"] != "ok" || !v["items"].is_array() {
            self.bin_reach = Reach::Unavailable;
            return;
        }
        self.bin = v["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| BinBook {
                key: r["key"].as_str().unwrap_or("").into(),
                ticket: r["ticket"].as_str().or(r["key"].as_str()).unwrap_or("").into(),
                name: r["name"].as_str().unwrap_or("").into(),
                days_left: r["days_left"].as_u64().unwrap_or(0),
            })
            .collect();
        self.bin_reach = Reach::Ready;
    }

    /// My own notebooks the side menu lists: (id, name, active notes).
    pub(super) fn mine(&self) -> Vec<BookRow> {
        self.rows.iter().filter(|r| r.mine()).map(|r| (r.id.clone(), r.name.clone(), r.count)).collect()
    }

    pub(super) fn row(&self, id: &str) -> Option<&ShelfRow> {
        self.rows.iter().find(|r| r.id == id)
    }
}

/// What the Notes app asks the server for next; the browser side (`app.rs`) sends them.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Todo {
    List,
    BinList,
    Open(String),
    /// (name, request: the popup's token).
    Create(String, String),
    Rename(String, String),
    Delete(String),
    Restore(String),
    Forever(String),
    EmptyBin(Vec<String>),
    ShareLoad(String),
    ShareSave(String, Vec<(String, &'static str)>),
}

/// The Share window of the open notebook: the dialog and the two answers it waits for.
pub(super) struct ShareUi {
    pub id: String,
    pub dialog: starbase_design::ui::share_dialog::ShareDialog,
    pub share: Option<serde_json::Value>,
    pub users: Option<serde_json::Value>,
}

impl ShareUi {
    pub(super) fn load(&mut self, me: &str) {
        use starbase_design::{Role, ui::share_dialog::SharePerson};
        let (Some(share), Some(users)) = (&self.share, &self.users) else { return };
        if self.dialog.loaded {
            return;
        }
        let person = |p: &serde_json::Value, role: Option<Role>| SharePerson {
            username: p["username"].as_str().unwrap_or("").into(),
            name: p["name"].as_str().unwrap_or("").into(),
            colour: p["colour"].as_str().unwrap_or("").into(),
            role,
            you: !me.is_empty() && p["username"].as_str() == Some(me),
        };
        let with: Vec<SharePerson> =
            share["people"].as_array().into_iter().flatten().map(|p| person(p, Some(Role::or_viewer(p["role"].as_str())))).collect();
        let everyone = users.as_array().into_iter().flatten().map(|u| person(u, None)).collect();
        self.dialog.owner = with.first().map(|p| p.username.clone());
        self.dialog.load(with, everyone, None, Role::or_viewer(share["you"].as_str()));
    }
}

/// Where the user asked to go from the open notebook.
/// A notebook in the side menu: file id, file name, active notes (from the file list).
pub(super) type BookRow = (String, String, Option<usize>);

#[derive(Clone)]
pub(in crate::home) enum Leave {
    #[cfg(target_arch = "wasm32")]
    App(Workspace),
    Book(String),
    Drive,
    /// Back or Forward was pressed: whatever the address names by then (card 545).
    Address,
}

/// What was typed in the open note is in the notebook.
pub(super) struct Laid {
    /// Somebody else wrote there too: theirs is in the note, and this in a copy.
    pub copy: Option<Copied>,
    pub changed: bool,
}

/// The note being written, in the dialog or in the "Take a note" box: a copy, written back to the notebook at a pause
/// ([`Notes::write_open`]) and when it is closed.
pub(super) struct Editor {
    /// Empty: a note of the box that is in no notebook yet.
    pub id: String,
    /// It is written in the box. A checklist is one field there, a line for each row.
    pub boxed: bool,
    pub title: String,
    pub text: String,
    /// Shown as a checklist (`items`) instead of text. A note is one or the other.
    pub list: bool,
    pub items: Vec<Item>,
    /// What each row's field is known by, whatever its place: the cursor stays in its row (card 700).
    pub row_ids: Vec<u64>,
    /// Counts the times the title and the text were replaced from outside: a new field each time, so that its Ctrl+Z
    /// doesn't bring back the old words over somebody else's.
    pub fields: (u32, u32),
    /// Which opening of a note this is (`house::next_opening`): its fields undo only what was typed in them since. Not the
    /// note's id: a new note gets that while somebody types.
    pub opening: u64,
    pub keyboard: super::cursor::Keyboard,
    /// The "List item" field under the rows. Its words are no row until Enter, Done or a hidden tab.
    pub new_item: String,
    pub pinned: bool,
    pub colour: Option<String>,
    /// The row being dragged to a new place (its place in `items`).
    pub drag: Option<usize>,
    /// The labels the note will have, the "New label" field, and labels typed there that the notebook
    /// does not list yet (added to it when the dialog closes).
    pub labels: Vec<String>,
    pub new_label: String,
    pub created: Vec<String>,
    pub archived: bool,
    /// The note as it was when opened: what is typed here is measured against it (card 545). It moves on to somebody
    /// else's version only when everything typed here is in the notebook ([`Self::lay_over`], card 700).
    pub was: Content,
    /// The note's other form, before "Checklist" was pressed on or off.
    other: Option<Other>,
    /// Why nothing of it goes into the notebook now, as it was last said at a pause.
    told: Option<&'static str>,
    /// The most this note held in the notebook since it was opened, or since somebody else's words came on screen: what an
    /// emptied note takes to the Bin.
    fullest: Content,
    /// Written into the notebook since it was opened, before Done.
    written: bool,
    /// When that is next, for what was typed last (`seen`); in a large notebook not before `not_before` (seconds).
    timer: starbase_savestate::SaveTimer,
    seen: Content,
    not_before: f64,
}

/// A text's layout, or a checklist's ticks: they come back with "Checklist" if nobody wrote in the note since (card 700).
struct Other {
    text: String,
    items: Vec<Item>,
    new_item: String,
    /// What it was turned into: a checklist or not, and its lines.
    made: (bool, String),
}

impl Editor {
    pub(super) fn of(note: &Note) -> Self {
        Self {
            id: note.id.clone(),
            boxed: false,
            title: note.title.clone(),
            text: note.text.clone(),
            list: note.is_list(),
            items: note.items.clone(),
            row_ids: Vec::new(),
            fields: (0, 0),
            opening: crate::house::next_opening(),
            keyboard: Default::default(),
            new_item: String::new(),
            pinned: note.pinned,
            colour: note.colour.clone(),
            drag: None,
            labels: note.labels.clone(),
            new_label: String::new(),
            created: Vec::new(),
            archived: note.state == State::Archived,
            was: content(note),
            other: None,
            told: None,
            fullest: content(note),
            written: false,
            timer: Default::default(),
            seen: content(note),
            not_before: 0.0,
        }
    }

    /// The "Take a note" box, empty.
    pub(super) fn boxed() -> Self {
        Self { boxed: true, ..Self::of(&Note::default()) }
    }

    fn content(&self) -> Content {
        content_of(&self.title, &self.text, &self.items, &self.colour, &self.labels, self.pinned)
    }

    /// When what was typed goes into the notebook (seconds).
    pub(super) fn writes_at(&self) -> Option<f64> {
        self.timer.due_at().map(|at| at.max(self.not_before))
    }

    /// The words in the box: the text, or a line for each row.
    pub(super) fn lines(&self) -> String {
        if self.list { self.items.iter().map(|i| i.1.as_str()).collect::<Vec<_>>().join("\n") } else { self.text.clone() }
    }

    /// `words` were typed in the box. Rows that are the same before and after what changed keep their ticks.
    pub(super) fn set_lines(&mut self, words: String) {
        if !self.list {
            self.text = words;
            return;
        }
        let (old, new) = (std::mem::take(&mut self.items), words.split('\n').collect::<Vec<_>>());
        let head = old.iter().zip(&new).take_while(|(o, n)| o.1 == **n).count();
        let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(|(o, n)| o.1 == **n).count();
        let (old_end, new_end) = (old.len() - tail, new.len() - tail);
        let ticked = |i: usize| if i < new_end { i < old_end && old[i].0 } else { old[old_end + i - new_end].0 };
        self.items = new.iter().enumerate().map(|(i, line)| (ticked(i), line.to_string())).collect();
    }

    /// "Checklist" in the box, on or off: the lines stay as they are typed. Not if they are too many or too long for one:
    /// then that is said.
    pub(super) fn set_list(&mut self, on: bool) -> Option<&'static str> {
        let words = self.lines();
        if on && no_checklist(&words) {
            return Some(NO_CHECKLIST);
        }
        (self.list, self.text) = (on, String::new());
        self.items.clear();
        self.set_lines(words);
        None
    }

    /// "Checklist" in the open note: the lines become rows, or the rows lines. Pressed again with nothing written since, it
    /// gives back what was there before, with its layout or its ticks. Not if they are too many or too long: that is said.
    pub(super) fn turn(&mut self) -> Option<&'static str> {
        let lines = |e: &Self| (e.list, if e.new_item.trim().is_empty() { e.lines() } else { format!("{}\n{}", e.lines(), e.new_item) });
        let back = self.other.take().filter(|o| o.made == lines(self));
        if back.is_none() && !self.list && no_checklist(&self.text) {
            return Some(NO_CHECKLIST);
        }
        let take = std::mem::take::<String>;
        let (text, items, new_item) = (take(&mut self.text), std::mem::take(&mut self.items), take(&mut self.new_item));
        if let Some(o) = back {
            (self.text, self.items, self.new_item) = (o.text, o.items, o.new_item);
        } else if self.list {
            self.text = book::to_text(&[&items[..], &[(false, new_item.clone())]].concat());
        } else {
            self.items = book::to_items(&text);
        }
        self.list = !self.list;
        // Other rows than before: none has an old one's steps to undo.
        self.row_ids.clear();
        self.drag = None;
        self.other = Some(Other { text, items, new_item, made: lines(self) });
        None
    }

    /// The words in the "List item" field become the last row. If there is no room for them they stay there: why is said.
    pub(super) fn enter_row(&mut self) -> Option<&'static str> {
        if !self.list {
            return None;
        }
        let words = self.new_item.trim();
        let why = no_room_for_rows(self.items.iter().map(|i| i.1.as_str()).filter(|r| short(r.trim(), book::MAX_ITEM)).chain([words]));
        if why.is_some() && !words.is_empty() {
            return why;
        }
        let words = std::mem::take(&mut self.new_item);
        if !words.trim().is_empty() {
            self.items.push((false, words));
        }
        None
    }

    /// The label in the "New label" field goes on the note: one of `listed` or of those typed before, else a new one. If
    /// there is no room for it, it stays in the field: why is said.
    pub(super) fn enter_label(&mut self, listed: &[String]) -> Option<&'static str> {
        let name = self.new_label.trim().to_string();
        let same = listed.iter().chain(&self.created).find(|l| l.to_lowercase() == name.to_lowercase()).cloned();
        if same.is_none() && !name.is_empty() {
            let more = self.created.iter().filter(|l| !listed.contains(l)).count();
            if let Some(why) = book::no_room_for_label(&name, listed.len() + more) {
                return Some(why);
            }
            self.created.push(name.clone());
        }
        self.new_label.clear();
        let name = same.unwrap_or(name);
        if !name.is_empty() && !self.labels.contains(&name) {
            self.labels.push(name);
        }
        None
    }

    /// `why` nothing goes into the notebook at this pause: said once, until something does.
    fn tells(&mut self, why: &'static str) -> Option<String> {
        (self.told.replace(why) != Some(why)).then(|| why.into())
    }

    /// Most of the words last written are gone, and hardly any new ones are there: perhaps a slip (everything selected, one
    /// letter typed). Counted in threes of letters, so that moved rows and mended words stay.
    fn slipped(&self) -> bool {
        let threes = |letters: &[char]| {
            let mut count = std::collections::HashMap::<[char; 3], usize>::new();
            for w in letters.windows(3) {
                *count.entry([w[0], w[1], w[2]]).or_default() += 1;
            }
            count
        };
        let (had, has) = (threes(&letters(&self.was)), threes(&letters(&self.content())));
        let still: usize = had.iter().map(|(w, n)| *n.min(has.get(w).unwrap_or(&0))).sum();
        let gone = had.values().sum::<usize>() - still;
        let new = has.values().sum::<usize>() - still;
        still < gone && new < gone.min(FEW_NEW)
    }

    /// The notebook has the note as it is in `was` now.
    fn keeps_fullest(&mut self) {
        if letters(&self.was).len() > letters(&self.fullest).len() {
            self.fullest.clone_from(&self.was);
        }
    }

    /// There is no such note yet (the box; `label` is picked at the left), or it is gone (another tab, another person):
    /// what is typed here goes on as a new one. False: no room.
    pub(super) fn goes_on_new(&mut self, book: &mut Notebook, label: Option<&String>) -> bool {
        let (id, now, items) = (new_id(), now(), self.rows());
        let added = if items.is_empty() { book.add(&id, &self.title, &self.text, &now) } else { book.add_list(&id, &self.title, &items, &now) };
        if added {
            self.labels.extend(label.filter(|l| self.id.is_empty() && !self.labels.contains(l)).cloned());
            self.id = id;
            self.was_added(book);
        }
        added
    }

    /// Emptied, bit by bit perhaps: the note goes to the Bin with the most it held. True if that changed `book`.
    pub(super) fn put_back(&self, book: &mut Notebook) -> bool {
        let (title, text, items, ..) = &self.fullest;
        if items.is_empty() { book.edit(&self.id, title, text, &now()) } else { book.edit_list(&self.id, title, items, &now()) }
    }

    /// Something typed here that `book` does not hold: compared with how the note was when it was typed.
    pub(super) fn typed(&self, book: Option<&Notebook>) -> bool {
        let words = |s: &str| !s.trim().is_empty();
        let now = self.content();
        let kept = book.and_then(|b| b.get(&self.id)).filter(|n| n.state != State::Binned).map(content);
        // Written at a pause, and then somebody deleted the note.
        let lost = self.written && book.is_some() && kept.is_none();
        lost || (now != self.was && kept != Some(now)) || words(&self.new_item) || words(&self.new_label)
    }

    /// The title, the text or the rows are other than they were.
    fn wrote(&self) -> bool {
        let now = self.content();
        (&now.0, &now.1, &now.2) != (&self.was.0, &self.was.1, &self.was.2)
    }

    /// The words of the note are others in `book` than those that were changed here.
    pub(super) fn moved_on(&self, book: &Notebook) -> bool {
        book.get(&self.id).map(content).is_some_and(|n| (&n.0, &n.1, &n.2) != (&self.was.0, &self.was.1, &self.was.2))
    }

    /// What stands here is not for the notebook yet: all or most of its words taken out (perhaps to write it anew, or a
    /// slip), or more than a note holds.
    fn halfway(&self) -> bool {
        self.wrote() && (self.emptied() || self.too_much().is_some() || self.slipped())
    }

    /// Somebody else's version can't come on screen yet: something here would be lost or stay behind.
    fn holds_back(&self) -> bool {
        !self.new_item.trim().is_empty() || self.halfway()
    }

    /// The note was made just now from what is typed here.
    pub(super) fn was_added(&mut self, book: &Notebook) {
        if let Some(note) = book.get(&self.id) {
            self.was = content(note);
        }
    }

    /// Every row has its id, also those just added.
    pub(super) fn count_rows(&mut self) {
        self.row_ids.resize_with(self.items.len(), crate::house::next_opening);
    }

    /// The rows as the notebook keeps them.
    fn rows(&self) -> Vec<Item> {
        if self.list { book::tidy(&self.items) } else { Vec::new() }
    }

    /// All its words were taken out: Done puts the note in the Bin as it was.
    fn emptied(&self) -> bool {
        self.title.trim().is_empty() && self.text.trim().is_empty() && self.rows().is_empty()
    }

    /// Why the notebook wouldn't keep all that was written here. The words in "List item" are left out.
    fn too_much(&self) -> Option<&'static str> {
        if !self.wrote() {
            return None; // as it was made elsewhere: it isn't touched
        }
        if !short(&self.title, book::MAX_TEXT) || !short(&self.text, book::MAX_TEXT) {
            return Some(TOO_LONG);
        }
        no_room_for_rows(self.items.iter().map(|i| i.1.as_str()))
    }

    /// Before it is closed: everything typed goes where it belongs, or why that can't be. Nothing is cut (card 700), but
    /// a delete is never refused: the Bin gets what there is room for.
    pub(super) fn ready(&mut self, listed: &[String], deletes: bool) -> Option<&'static str> {
        if deletes {
            if self.list {
                self.items.push((false, std::mem::take(&mut self.new_item)));
            }
            return None;
        }
        let label = self.enter_label(listed);
        self.enter_row().or_else(|| self.too_much()).or(label)
    }

    /// Puts what was changed here into `book`: measured against `was`, so what somebody else changed in the note since
    /// then stays, and where both wrote the same there is a copy. `None`: nothing was put in, there is no such note or no
    /// room for a copy. Only then may `was` not move on.
    pub(super) fn lay_over(&self, book: &mut Notebook) -> Option<Laid> {
        let at = book.notes.iter().position(|n| n.id == self.id)?;
        let now = now();
        // The same note in three notebooks of its own: as it was, as it is here, and as `book` has it.
        let alone = |note: Note| Notebook { notes: vec![note], labels: book.labels.clone(), ..Notebook::default() };
        let mut theirs = book.notes[at].clone();
        if theirs.state == State::Binned {
            theirs.state = State::Active; // its restore is on its way
        }
        let mut was = theirs.clone();
        let as_kept = content(&was);
        let before = self.was.clone();
        // A space at the end is no other title or text.
        if as_kept.0 != before.0 {
            was.title = before.0;
        }
        if as_kept.1 != before.1 {
            was.text = before.1;
        }
        if as_kept.2 != before.2 {
            was.items = before.2;
        }
        (was.colour, was.labels, was.pinned) = (before.3, before.4, before.5);
        let was = alone(was);
        let mut mine = was.clone();
        if self.wrote() {
            let rows = self.rows();
            if rows.is_empty() {
                // A checklist left with no rows is kept as a text note with its title.
                mine.edit(&self.id, &self.title, &self.text, &now);
            } else {
                mine.edit_list(&self.id, &self.title, &rows, &now);
            }
        }
        // A colour name from a newer version is left as it is.
        mine.colour(&self.id, self.colour.as_deref(), &now);
        mine.pin(&self.id, self.pinned && !self.archived, &now);
        // Labels typed in the dialog that the notebook does not list yet join its list.
        for name in &self.created {
            mine.add_label(name);
        }
        for name in self.was.4.iter().filter(|name| !self.labels.contains(name)) {
            mine.set_label(&self.id, name, false, &now);
        }
        for name in self.labels.iter().filter(|name| !self.was.4.contains(name)) {
            mine.set_label(&self.id, name, true, &now);
        }
        let id = || loop {
            let id = new_id();
            if book.get(&id).is_none() {
                break id;
            }
        };
        let mut merged = merge(&[was], &mine, &alone(theirs), &[], id).ok()?;
        let copy = merged.copies.pop();
        if copy.is_some() && book.notes.len() >= book::MAX_NOTES {
            return None;
        }
        let mut changed = copy.is_some() || book.labels != merged.book.labels;
        for (i, from) in merged.book.notes.into_iter().enumerate() {
            if from.id != self.id {
                book.notes.insert(at + i, from);
                continue;
            }
            let (state, extra) = (book.notes[at].state, book.notes[at].extra.clone());
            let note = Note { state, extra, ..from };
            changed |= book.notes[at] != note;
            book.notes[at] = note;
        }
        book.labels = merged.book.labels;
        Some(Laid { copy, changed })
    }

    /// Shows `note`, which has everything typed here: what is the same stays as it is on screen (a space at the end, the
    /// row with the cursor). True if words on screen were replaced.
    fn shows(&mut self, note: &Note, listed: &[String]) -> bool {
        let mut replaced = false;
        let moves = self.id != note.id;
        self.id.clone_from(&note.id);
        if self.title.trim() != note.title.trim() {
            self.retitle(&note.title);
            self.fields.0 += 1;
            replaced = true;
        }
        let text = if self.list { "" } else { self.text.trim_end() };
        if (text, self.rows()) != (note.text.trim_end(), book::tidy(&note.items)) {
            self.count_rows();
            let before = self.before();
            let mut old: Vec<(u64, Item)> = self.row_ids.drain(..).zip(self.items.drain(..)).collect();
            for (on, words) in &note.items {
                let (id, words) = match old.iter().position(|o| o.1.1.trim() == words) {
                    Some(at) => {
                        let (id, item) = old.remove(at);
                        (id, item.1)
                    }
                    None => (crate::house::next_opening(), words.clone()),
                };
                self.row_ids.push(id);
                self.items.push((*on, words));
            }
            self.text.clone_from(&note.text);
            self.list = note.is_list();
            self.other = None;
            self.drag = None;
            self.fields.1 += 1;
            self.follow_body(&before);
            replaced = true;
        }
        self.pinned = note.pinned;
        self.colour.clone_from(&note.colour);
        self.labels.clone_from(&note.labels);
        self.created.retain(|l| !listed.contains(l));
        self.archived = note.state == State::Archived;
        self.was = content(note);
        if replaced || moves {
            self.fullest = content(note);
        } else {
            self.keeps_fullest();
        }
        replaced
    }
}

#[derive(Default)]
pub(super) struct LabelsUi {
    pub new: String,
    /// (name in the notebook, the name being typed)
    pub rows: Vec<(String, String)>,
    /// The label (on notes) that is asked about before it is deleted.
    pub asks: Option<String>,
}

/// The notebook as the server has it now, not yet put together with this page's.
pub(super) struct Arrived {
    bytes: Vec<u8>,
    version: String,
    /// Read again: the version this page had when it asked. `None`: a save was refused, and is still `pending`.
    asked: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Deleting {
    /// For what was typed to be saved: the Bin gets the notebook as the server has it.
    Waits,
    /// The server was asked.
    Asked,
}

#[derive(Default)]
pub(in crate::home) struct Notes {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) version: String,
    pub(super) writable: bool,
    /// The role it was opened with (owner / edit / view). Unlike [`Self::role`] it never says "owner" for a notebook that is
    /// missing from the list. Empty: not known.
    pub(super) opened_as: String,
    /// "Save my text as a copy" (card 680): the copy this page made, and the run.
    pub(super) copying: Keeping,
    /// Card 177 B4: the notebook's folder is being moved: the band shows, nothing can be changed.
    pub(super) moving: crate::moving::Watch,
    /// The file was made by a newer Starbase Notes: shown, never saved over.
    pub(super) newer: bool,
    pub(super) pending: bool,
    pub(super) dirty: bool,
    /// What the save in flight carried (card 311 D): its answer only clears `dirty` if nothing changed since.
    pub(super) sent: Option<Vec<u8>>,
    /// What the server may hold without anybody else having changed it: the notebook as `version` names it, then each
    /// save sent since (perhaps only its answer was lost). With how many of `settled` each already holds.
    pub(super) known: Vec<(Vec<u8>, usize)>,
    /// The Bin ops the server answered since the first of `known`.
    pub(super) settled: Vec<Settled>,
    /// Waits while somebody is in the middle of something on screen (`busy`, set each frame).
    pub(super) arrived: Option<Arrived>,
    pub(super) busy: bool,
    pub(super) waits_since: Option<f64>,
    /// When a key was last pressed (seconds).
    pub(super) typed_at: Option<f64>,
    /// "Delete notebook" was clicked: nothing more can be typed here until the answer (card 700).
    pub(super) deleting: Option<Deleting>,
    /// A word is being composed in the open note.
    pub(super) composing: bool,
    /// The tab was shown again: read the notebook again. That call is out.
    pub(super) look: bool,
    pub(super) looking: bool,
    /// It got no answer: how often in a row, the pause that asks for, and when that ends.
    pub(super) look_tries: usize,
    pub(super) look_in: Option<f64>,
    pub(super) look_at: Option<f64>,
    /// Copies that the server doesn't have yet as far as this page knows, and the notes in the Bin to be told with them.
    pub(super) kept: Vec<Kept>,
    pub(super) kept_in_bin: Vec<String>,
    /// No answer came: said on the page until one does. Only for display: `error` is what stops saving.
    pub(super) waiting: Option<Trouble>,
    /// Sent again by itself: how often in a row there was no answer, the pause that asks for, and when it ends.
    pub(super) tries: usize,
    pub(super) again_in: Option<f64>,
    pub(super) again_at: Option<f64>,
    pub(super) error: Option<Trouble>,
    /// The save or Bin op was refused because the sign-in ended or is somebody else's now (card 424):
    /// sent again once the page's own person is signed in again.
    pub(super) waits_for_sign_in: bool,
    /// The sign-ins (`account::came_back`) already acted on.
    pub(super) came_back: u32,
    pub(super) book: Option<Notebook>,
    /// Answers as they arrive, each with the notebook id that was open when it was asked. Opening
    /// another notebook keeps this inbox (`next_book`), so the list and Bin answers still in flight
    /// land; answers about the notebook that was open before are dropped (`answer_is_mine`).
    pub(super) inbox: Rc<RefCell<std::collections::VecDeque<(String, Response)>>>,
    /// "Notes" was picked in the app switcher: waiting for the file list to choose the notebook.
    pub(super) finding: bool,
    /// The Take-a-note box had keyboard focus last frame (test probe for Ctrl+Enter).
    pub(super) draft_focused: bool,
    /// "+ New > Note / Checklist" was picked: put the cursor in the box on its next frame,
    /// or the box closes again at once (it only stays open while focused or not empty).
    pub(super) draft_focus: bool,
    /// The open note, or the "Take a note" box while it is open: never both.
    pub(super) editor: Option<Editor>,
    /// The "Take a note" box while a note is open, if its words couldn't go into the notebook: it comes back when the note
    /// is closed (card 700).
    pub(super) box_waits: Option<Editor>,
    /// The `opening` the "Take a note" box gets when somebody begins to write in it: the same while it is closed, or a click
    /// in it would be lost (0: none yet).
    pub(super) box_next: u64,
    /// The note deleted last, for the "Undo" line.
    pub(super) undo: Option<String>,
    /// The note whose Undo is on the message bar now, and the words said there.
    pub(super) undo_said: Option<(String, &'static str)>,
    /// A delete-forever waiting for the confirm dialog's answer.
    pub(super) confirm: Option<Sure>,
    /// The shared New popup for a notebook (card 293 step 6; was the app's own naming dialog).
    /// Notebooks live in `api/notes`, not in folders (card 311), so it has no "Save in". Its
    /// token is the create's `request`, so a second press or a retry makes no second notebook.
    pub(super) new_book: Option<starbase_design::ui::new_dialog::NewState>,
    /// Which part of the notebook is shown, the search and the label / colour filters over it, and
    /// whether the wall is one list.
    pub(super) view: View,
    pub(super) filter: Filter,
    pub(super) list_mode: bool,
    /// The "Edit labels" dialog: the "New label" field and the name each row is being changed to.
    pub(super) labels_ui: Option<LabelsUi>,
    /// Back was pressed: leave for Drive once the last save is through.
    pub(super) leave: Option<Leave>,
    pub(super) leave_after_save: Option<Leave>,
    pub(super) confirm_close: Option<Leave>,
    /// The narrow window's side-menu drawer is open (card 125, 640 px).
    pub(super) drawer: bool,
    /// How far the wall is scrolled (last frame), for the test hook's smoke check.
    pub(super) wall_scroll: f32,
    /// "Try again" on the save-problem bar was clicked (the top bar has no save icon any more).
    pub(super) retry: bool,
    /// The shared top bar as last drawn (test hook `notes.top`).
    pub(super) top: Option<crate::home::header::TopShown>,
    /// The notebooks listed in the side menu as last drawn: `(file id, file name)` (test hook).
    pub(super) side_books: Vec<BookRow>,
    /// The side menu's box as last drawn (test hook `side`: rows below it are wheel-scrolled into view there).
    pub(super) side_box: Option<egui::Rect>,
    /// Card 311: the notebooks the server listed (mine, shared with me) and the Notes Bin.
    pub(super) shelf: Shelf,
    /// What to ask the server next (sent by `app.rs`).
    pub(super) todo: Vec<Todo>,
    /// Open this notebook as soon as the list arrives (`?notes=<id>`).
    pub(super) want: Option<String>,
    /// It is the address that names `want`; when that one can't be opened, which and why (card 647).
    pub(super) named: bool,
    /// The list was without the made or restored notebook, perhaps because it was asked for before that: asked once more.
    pub(super) listed_again: bool,
    pub(super) not_here: Option<(String, Why)>,
    /// The notebook used last in this browser (set by `app.rs`).
    pub(super) last_used: Option<String>,
    /// The Rename dialog's text.
    pub(super) renaming: Option<String>,
    /// The Notes Bin key of the notebook deleted last (for its Undo), and the one on the bar now.
    pub(super) book_undo: Option<String>,
    pub(super) book_undo_said: Option<String>,
    /// When the notebook Undo ends (seconds, `ctx.input(|i| i.time)`): it waits under another message until then.
    pub(super) book_undo_until: Option<f64>,
    /// My username, for the Share window's "you".
    pub(super) me: String,
    pub(super) share: Option<ShareUi>,
    /// A line for the toast (sharing saved).
    pub(super) said: Option<String>,
    /// The list named a notebook to open (the browser side swaps the screen).
    pub(super) pending_open: Option<ShelfRow>,
    /// Card 148 step 2d: one note's Bin ops (delete / restore / delete forever), sent one at a time as
    /// the server's item ops, never as a save. Kept while the server can't be reached and sent again.
    pub(super) ops: Vec<ItemOp>,
    /// The first of `ops` is on its way to the server.
    pub(super) op_out: bool,
    /// The server couldn't be reached for the first of `ops` (it goes again after a pause) or refused it (wait for "Try again").
    pub(super) op_held: bool,
    /// The first of `ops` was sent before and got no answer: the server may have done it.
    pub(super) op_unsure: bool,
    /// This opening of the notebook: an answer to an earlier one is dropped, also when it is the same notebook.
    pub(super) opening: Rc<()>,
    /// Card 148 L1: each queued restore's note as it was when restored, to tell whether this tab typed into it since.
    pub(super) restored_as: Vec<(String, Content)>,
    /// Another way out was chosen while Back or Forward waited (card 545): the address names this notebook again
    /// (`app.rs` writes it), so nothing follows the one Back left.
    pub(super) address_back: bool,
}

/// What a note says (title, text, rows, colour, labels, pinned): what typing can change. Without the spaces and empty rows
/// that the notebook doesn't keep.
pub(super) type Content = (String, String, Vec<Item>, Option<String>, Vec<String>, bool);

pub(super) fn content(n: &Note) -> Content {
    content_of(&n.title, &n.text, &n.items, &n.colour, &n.labels, n.pinned)
}

fn content_of(title: &str, text: &str, items: &[Item], colour: &Option<String>, labels: &[String], pinned: bool) -> Content {
    let items = items.iter().filter(|i| !i.1.trim().is_empty()).map(|i| (i.0, i.1.trim().to_string())).collect();
    (title.trim().into(), text.trim_end().into(), items, colour.clone(), labels.to_vec(), pinned)
}

fn short(words: &str, max: usize) -> bool {
    words.chars().count() <= max
}

/// Why these can't be the rows of a checklist. Blank ones are none.
fn no_room_for_rows<'a>(rows: impl Iterator<Item = &'a str>) -> Option<&'static str> {
    let (mut count, mut long) = (0, false);
    for row in rows.map(str::trim).filter(|r| !r.is_empty()) {
        count += 1;
        long |= !short(row, book::MAX_ITEM);
    }
    if long { Some(LONG_ROW) } else { (count > book::MAX_ITEMS).then_some(MANY_ROWS) }
}

fn no_checklist(text: &str) -> bool {
    no_room_for_rows(text.lines()).is_some()
}

/// The letters of the title, the text and the rows, with single spaces.
fn letters(c: &Content) -> Vec<char> {
    let words: Vec<&str> = [&c.0, &c.1].into_iter().chain(c.2.iter().map(|i| &i.1)).flat_map(|s| s.split_whitespace()).collect();
    words.join(" ").chars().collect()
}

/// One note's Bin op for `api/notes/<notebook>/items/<note>/<what>` (card 148 step 2d).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ItemOp {
    pub note: String,
    /// "bin", "restore" or "forget".
    pub what: &'static str,
    /// A restore, or a delete for good, names the server's `binned` time of the delete it is about: if the
    /// note was binned again since (another tab), the server answers 409 instead of reaching that later delete.
    pub binned: Option<String>,
    /// A delete: whether the server has the note's words. It never changes a note in its Bin by a save, so they go first.
    pub words: Words,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Words {
    Saved,
    /// Something here wasn't saved when the note was deleted: the delete waits for a save begun after it.
    Unsaved,
    /// That save is on its way.
    Sending,
}

/// A Bin op the server has done.
#[derive(Clone, Debug)]
pub(super) struct Settled {
    note: String,
    what: &'static str,
    /// The note as the server has it since, if the answer said.
    now: serde_json::Value,
}

impl Settled {
    /// Does to `book` what the server did to its own.
    fn apply(&self, book: &mut Notebook) {
        if self.what == "forget" {
            book.notes.retain(|n| n.id != self.note);
            return;
        }
        let Some(n) = book.notes.iter_mut().find(|n| n.id == self.note) else { return };
        if self.now.is_object() {
            take_bin_fields(n, &self.now);
        } else if self.what == "restore" {
            n.state = if n.extra.get("from_state").is_some_and(|f| f == "archived") { State::Archived } else { State::Active };
            n.extra.retain(|k, _| !BIN_FIELDS.contains(&k.as_str()));
        }
    }
}

/// The note's state and Bin fields as the server's copy `srv` has them.
fn take_bin_fields(n: &mut Note, srv: &serde_json::Value) {
    if let Some(state) = srv.get("state").cloned().and_then(|s| serde_json::from_value(s).ok()) {
        n.state = state;
    }
    for k in BIN_FIELDS {
        match srv.get(k) {
            Some(x) => n.extra.insert(k.into(), x.clone()),
            None => n.extra.remove(k),
        };
    }
}

/// The same note in all but `modified`: deleting and restoring a note here stamps it, on the server it doesn't.
fn same_note(a: &Note, b: &Note) -> bool {
    a == b || Note { modified: b.modified.clone(), ..a.clone() } == *b
}

/// The same notebook in all but the notes' `modified`.
fn same_book(a: &Notebook, b: &Notebook) -> bool {
    a.format == b.format
        && a.labels == b.labels
        && a.extra == b.extra
        && a.notes.len() == b.notes.len()
        && a.notes.iter().zip(&b.notes).all(|(a, b)| same_note(a, b))
}

/// Words typed here that went into a copy, told once the server has it.
pub(super) struct Kept {
    copied: Copied,
    /// What the note was called.
    name: String,
}

/// “A”, “B” and 2 more.
fn listed(names: &[String]) -> String {
    let shown: Vec<String> = names.iter().take(3).map(|n| format!("“{n}”")).collect();
    match (names.len() - shown.len(), shown.split_last()) {
        (0, Some((last, rest))) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        (0, _) => shown.concat(),
        (more, _) => format!("{} and {more} more", shown.join(", ")),
    }
}

/// What the message bar says of the words in `copies` (what their note is called, the copy, whether they deleted it).
fn told(copies: &[(String, &Note, bool)]) -> Option<String> {
    let binned = copies.iter().filter(|c| c.1.state == State::Binned).count();
    Some(match copies {
        [] => return None,
        [(name, copy, gone)] => match (gone, binned > 0) {
            (true, true) => format!("“{}” was also deleted somewhere else. What you typed goes to the Bin.", called(copy)),
            (true, false) => format!("“{}” was deleted somewhere else. What you typed is kept in a new note.", called(copy)),
            (false, true) => format!("“{name}” was also changed somewhere else. Both versions go to the Bin."),
            (false, false) => format!("“{name}” was also changed somewhere else. Both are kept: yours is “{}”.", called(copy)),
        },
        many => {
            let kept = match binned {
                0 => "What you typed is kept in new notes.",
                n if n == many.len() => "What you typed goes to the Bin.",
                _ => "What you typed is kept, in new notes or in the Bin.",
            };
            format!("{} notes you typed in were also changed or deleted somewhere else. {kept}", many.len())
        }
    })
}

fn still_in_bin(names: &[String]) -> String {
    let (were, they, are) = if names.len() == 1 { ("was", "It", "is") } else { ("were", "They", "are") };
    format!("{} {were} also changed somewhere else. {they} {are} still in the Bin, with those changes.", listed(names))
}

/// No server there: no answer at all, or a proxy's words for it.
pub(super) fn no_answer(status: u16) -> bool {
    matches!(status, 0 | 502..=504)
}

impl Response {
    /// The answer to a notebook's load or save that says no (`words`: why).
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
    pub(super) fn refused(status: u16, words: String, saves: bool) -> Self {
        match status {
            _ if saves && no_answer(status) => Self::Unreached(words),
            _ if needs_sign_in(status) => Self::SignIn(words),
            403 | 404 => Self::NotHere(Trouble { words, status }),
            _ => Self::Failed(Trouble { words, status }),
        }
    }
}

/// What a note forgotten on the server says when a tab still had it (card 148 step 2d).
pub(super) const GONE_FOR_GOOD: &str = "That note was deleted for good.";

/// Card 576: said instead of the server's words when such a note stays, because the person had typed in it.
pub(super) const KEPT_HERE: &str =
    "This note couldn't be restored from the Bin, but your version is still here. If saving it fails, copy it before you reload the page.";

/// Card 148 L7: a restore was refused (409), and what was typed here goes on as a new note.
pub(super) const TYPED_IS_KEPT: &str = "That note was deleted again somewhere else. What you typed is in a new note.";

/// Card 576: a Bin op is held for "Try again" and something else that worked took its error away.
pub(super) const HELD: &str = "Your last changes aren't saved yet.";

impl Notes {
    /// A notebook's role words: who may rename, delete and share it.
    pub(super) fn role(&self) -> &str {
        self.shelf.row(&self.id).map_or("owner", |r| r.role.as_str())
    }

    pub(super) fn is_owner(&self) -> bool {
        starbase_design::Role::parse(self.role()) == Some(starbase_design::Role::Owner)
    }

    /// The hint in the empty "Take a note" box. What is typed there is saved while it is typed, so where others can open
    /// the notebook it says that they see it.
    pub(super) fn box_hint(&self, list: bool) -> &'static str {
        match (self.shelf.row(&self.id).is_some_and(ShelfRow::others_see_it), list) {
            (true, false) => "Take a note… Others see it as you write",
            (true, true) => "One list item on each line. Others see it as you write",
            (false, false) => "Take a note…",
            (false, true) => "One list item on each line",
        }
    }

    /// The next notebook's screen (a side-menu click, the list opening one, Back / Forward). It keeps
    /// what belongs to Notes as a whole: the list and Bin, the inbox with the answers still on their way,
    /// what is waiting to be sent, a notebook delete's Undo and a toast. The notebook's own state starts
    /// fresh. (Card 311 slice C: a fresh screen here dropped the Undo and the Bin answer after a delete.)
    pub(super) fn next_book(&mut self, row: &ShelfRow) -> Notes {
        let mut shelf = std::mem::take(&mut self.shelf);
        shelf.bin_open = false;
        Notes {
            id: row.id.clone(),
            name: row.name.clone(),
            writable: starbase_design::Role::parse(&row.role).is_some_and(|r| r.can_edit()),
            opened_as: row.role.clone(),
            shelf,
            me: self.me.clone(),
            inbox: self.inbox.clone(),
            todo: std::mem::take(&mut self.todo),
            last_used: self.last_used.clone(),
            book_undo: self.book_undo.take(),
            book_undo_said: self.book_undo_said.take(),
            book_undo_until: self.book_undo_until.take(),
            said: self.said.take(),
            ..Notes::default()
        }
    }

    /// Looks for the notebook the address names; what Notes knows of all notebooks stays (card 647).
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
    pub(super) fn find_named(&mut self, id: &str) -> Notes {
        let mut next = self.next_book(&ShelfRow {
            id: String::new(),
            name: String::new(),
            count: None,
            role: String::new(),
            owner: String::new(),
            shared_with: 0,
            state: String::new(),
        });
        next.look_for(id);
        next
    }

    pub(super) fn look_for(&mut self, id: &str) {
        (self.want, self.named, self.finding, self.not_here) = (Some(id.to_string()), true, true, None);
        self.todo.push(Todo::List);
    }

    /// Whether an answer asked for while notebook `from` was open still applies. List and Bin answers
    /// (and made / restored notebooks) belong to Notes as a whole; a notebook's load, save, rename and
    /// Share answers only to that notebook.
    pub(super) fn answer_is_mine(&self, from: &str, response: &Response) -> bool {
        match response {
            Response::Reply("list" | "bin" | "forever" | "create" | "restore", ..) => true,
            _ => from == self.id,
        }
    }

    /// An answer from the inbox: applied, dropped when it was about another notebook, except that a
    /// delete of a notebook no longer open still gets its Undo and the refreshed list and Bin.
    pub(super) fn reply_from(&mut self, from: &str, what: &'static str, status: u16, v: &serde_json::Value) {
        let response = Response::Reply(what, status, serde_json::Value::Null);
        if self.answer_is_mine(from, &response) {
            return self.reply(what, status, v);
        }
        if what == "delete"
            && status == 200
            && let Some(key) = v["bin"].as_str()
        {
            self.book_undo = Some(key.to_string());
            self.book_undo_said = None;
            self.book_undo_until = None;
            self.todo.push(Todo::List);
            self.todo.push(Todo::BinList);
        }
    }

    /// An `api/notes` answer arrived (the browser side calls this; no network here, so the screens test it).
    pub(super) fn reply(&mut self, what: &str, status: u16, v: &serde_json::Value) {
        // Said, and what is typed is still saved by itself: nothing here waits for what was refused (card 700).
        let not_done = |n: &mut Self, words: String| if no_answer(status) { n.waiting = Some(words.into()) } else { n.said = Some(words) };
        let said = |v: &serde_json::Value, s: u16| {
            v["error"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| if no_answer(s) { UNREACHABLE.into() } else { "That didn't work. Nothing has been changed.".into() })
        };
        if what == "delete" {
            self.deleting = None;
        }
        match what {
            "list" => {
                self.shelf.take_list(status, v);
                let failed = self.shelf.reach != Reach::Ready && self.finding && self.book.is_some();
                if failed && !std::mem::replace(&mut self.listed_again, true) {
                    // Perhaps an older call's answer: asked once more.
                    self.todo.push(Todo::List);
                } else if failed {
                    // The made or restored notebook can't be opened now: the one that was open stays (card 700).
                    (self.finding, self.want) = (false, None);
                    self.said = Some(UNREACHABLE.into());
                }
                if self.shelf.reach == Reach::Ready && self.finding {
                    // Settle which notebook opens: the one asked for, the one used last, else the first of mine.
                    let ok = |id: &String| self.shelf.row(id).is_some_and(ShelfRow::reachable);
                    let named = std::mem::take(&mut self.named);
                    // The one the address names, or none: never another in its place without a word (card 647).
                    if let Some(id) = self.want.take_if(|id| named && !ok(id)) {
                        let why = match self.shelf.row(&id) {
                            Some(_) => Why::Trouble("its file can't be read".into()),
                            None => Why::NotHere,
                        };
                        self.not_here = Some((id, why));
                        self.finding = false;
                        return;
                    }
                    if self.book.is_some() && self.want.as_ref().is_some_and(|id| !ok(id)) {
                        // Made or restored just now: never another one in its place (card 700).
                        if !std::mem::replace(&mut self.listed_again, true) {
                            self.todo.push(Todo::List);
                        } else {
                            (self.finding, self.want) = (false, None);
                            self.said = Some(NOT_LISTED.into());
                        }
                        return;
                    }
                    let wanted = self.want.take().filter(ok);
                    let asked = wanted.is_some();
                    let pick = wanted
                        .or_else(|| self.last_used.clone().filter(ok))
                        .or_else(|| self.shelf.rows.iter().find(|r| r.mine() && r.reachable()).map(|r| r.id.clone()));
                    self.finding = false;
                    if let Some(id) = pick {
                        self.todo.push(Todo::Open(id));
                        if asked {
                            // A made or restored notebook: the Bin may have changed too.
                            self.todo.push(Todo::BinList);
                        }
                    }
                }
            }
            "bin" => self.shelf.take_bin(status, v),
            "create" | "restore" => match (status, v["id"].as_str()) {
                (200 | 201, Some(id)) => {
                    if what == "create" {
                        self.new_book = None;
                    }
                    self.worked();
                    self.todo.push(Todo::List);
                    // What was typed belongs to the notebook that is open; nothing more can be typed there now
                    // ([`Self::opens_another`], card 700). If it can't go there, that notebook stays.
                    if self.book.is_some() && !self.settle_typed() {
                        self.said.get_or_insert_with(|| STAYS_OPEN.into());
                        return;
                    }
                    // The new row is not in the list yet: ask for the list, which then opens this one.
                    self.want = Some(id.to_string());
                    (self.finding, self.listed_again) = (true, false);
                }
                _ => match self.new_book.as_mut().filter(|_| what == "create") {
                    // The popup stays open with the reason; Create again sends the same request.
                    Some(p) => p.failed(&said(v, status)),
                    None => not_done(self, said(v, status)),
                },
            },
            "rename" => match status {
                200 => {
                    if let Some(name) = v["name"].as_str() {
                        self.name = name.to_string();
                    }
                    self.worked();
                    self.todo.push(Todo::List);
                }
                _ => not_done(self, said(v, status)),
            },
            "delete" => match (status, v["bin"].as_str()) {
                (200, Some(key)) => {
                    self.error = None;
                    self.book_undo = Some(key.to_string());
                    self.book_undo_said = None;
                    self.book_undo_until = None;
                    self.book = None;
                    self.id.clear();
                    self.dirty = false;
                    self.sent = None;
                    // Nothing of that notebook waits any more, and a late answer to its op is not taken (card 576).
                    self.ops.clear();
                    self.restored_as.clear();
                    (self.op_held, self.op_out, self.op_unsure) = (false, false, false);
                    if self.arrived.take().is_some() {
                        self.pending = false;
                    }
                    self.answered();
                    self.known.clear();
                    self.settled.clear();
                    self.kept.clear();
                    self.kept_in_bin.clear();
                    self.finding = true;
                    self.todo.push(Todo::List);
                    // The Bin now holds it: ask for the Bin too, so the Bin view and Undo agree.
                    self.todo.push(Todo::BinList);
                }
                _ if no_answer(status) => {
                    // The server may have done it, or do it still.
                    self.said = Some(PERHAPS_DELETED.into());
                    self.todo.extend([Todo::List, Todo::BinList]);
                }
                _ => not_done(self, said(v, status)),
            },
            "forever" => {
                match status {
                    200 => self.worked(),
                    _ => not_done(self, said(v, status)),
                }
                self.todo.push(Todo::BinList);
            }
            "item" => self.took_op(status, v),
            "share" => {
                if let Some(s) = self.share.as_mut() {
                    if status == 200 {
                        s.share = Some(v.clone());
                        s.load(&self.me);
                    } else {
                        s.dialog.error = Some(said(v, status));
                    }
                }
            }
            "users" => {
                if let Some(s) = self.share.as_mut() {
                    if status == 200 {
                        s.users = Some(v.clone());
                        s.load(&self.me);
                    } else {
                        s.dialog.error = Some(said(v, status));
                    }
                }
            }
            "shared" => {
                if let Some(mut s) = self.share.take() {
                    if status == 200 {
                        let (words, _) = s.dialog.saved();
                        self.said = Some(if words.is_empty() { "Sharing saved".into() } else { words });
                        self.todo.push(Todo::List);
                    } else {
                        s.dialog.failed(&said(v, status));
                        self.share = Some(s);
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn can_edit(&self) -> bool {
        self.writable && !self.newer && self.book.is_some() && !self.moving.on()
    }
}

/// What a notebook says when the server could not be reached (never "empty").
pub(super) const UNREACHABLE: &str = "Notes can't be reached right now. Your notebooks are safe.";

pub(super) const NOT_DELETED: &str = "The notebook wasn't deleted: your last changes aren't saved yet.";

/// Card 700: "Delete notebook" got no answer.
const PERHAPS_DELETED: &str = "Notes can't be reached right now. This notebook may be in the Notebook Bin.";

/// Somebody else saved the notebook since it was opened here.
pub(super) const CHANGED_ELSEWHERE: &str = "A newer version of this notebook was saved elsewhere. What you typed is still here.";

/// How long (ms) a save, or reading the notebook again after a refused one, may take before it is given up and sent
/// again: with `bytes` to carry also over a slow line, and twice as long for them after each try without an answer
/// (`tries`, up to 16 times). A save that lands after that is known as this page's own.
pub(super) fn time_for(bytes: usize, tries: usize) -> i32 {
    15_000 + i32::try_from((bytes / 100) << tries.min(4)).unwrap_or(i32::MAX / 2)
}

/// The most that is remembered in `Notes::known`, in bytes.
const KNOWN_MAX: usize = 75 << 20;

/// A notebook of more bytes than this isn't sent for each pause in the typing, but after this many seconds.
const LARGE: usize = 1 << 20;
const LARGE_SECS: f64 = 30.0;
/// Fewer new threes of letters than this, and than went away, may be a slip ([`Editor::slipped`]).
const FEW_NEW: usize = 20;

/// Whether somebody looks at the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Eyes {
    Here,
    /// Another tab is shown, or the window is minimised.
    Hidden,
}

/// How the open note is closed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Closing {
    /// Done, ✕, Esc, or leaving.
    Done,
    /// "Archive" / "Unarchive".
    Archive,
    Delete,
}

/// Card 545: Done while the notebook's folder is being moved: the note stays open, nothing is dropped.
pub(super) const MOVING_KEEPS_OPEN: &str = "This notebook is being moved. Your note stays open: press Done again when the move has ended.";

/// Card 700: a note on the wall was clicked, and the words in the "Take a note" box can't be kept now.
pub(super) const MOVING_KEEPS_BOX: &str =
    "This notebook is being moved, and what you typed isn't saved yet. It is in the box again when the move has ended.";

/// Card 700: more than a notebook keeps, so nothing is written. What was typed stays where it is.
const TOO_LONG: &str = "This note is too long to save (100,000 characters at most). Your text is still here.";
const LONG_ROW: &str = "A row of a checklist holds 1,000 characters at most. Your text is still here.";
const MANY_ROWS: &str = "A checklist holds 500 rows at most. Your text is still here.";
/// Card 700: the text stays a text.
const NO_CHECKLIST: &str = "This text is too long for a checklist (500 rows of 1,000 characters at most).";

/// Card 545: the notebook holds as many notes as it can.
pub(super) const FULL: &str = "This notebook is full. Your text is still here: make room, or copy it to another notebook.";

/// Card 700: the words of the open note were replaced by somebody else's (nothing was typed over them here).
const CHANGED_NOW: &str = "This note was just changed somewhere else.";

/// Card 545: the note that was open is gone (another tab, another person); what was typed is a new note.
pub(super) const TYPED_IS_NEW: &str =
    "That note was deleted meanwhile. What you typed is in a new note. If saving it fails, copy it before you reload the page.";

/// Card 700: a made or restored notebook doesn't open, because what was typed here has nowhere to go yet.
pub(super) const STAYS_OPEN: &str = "This notebook stays open: what you typed here can't be saved yet.";

/// Card 700: a made or restored notebook isn't in the list.
pub(super) const NOT_LISTED: &str = "That notebook can't be opened right now. This one stays open.";

/// Card 700: "Delete forever" was pressed, and the note was in the Bin before this page's delete got there: deleted on
/// another page, or by a first try of which the answer was lost.
pub(super) const STILL_IN_BIN: &str = "That note was in the Bin already, perhaps with changes you haven't seen. It is still there.";

/// What the confirm dialog is asking about.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Sure {
    /// Delete this binned note (its id) for good.
    Forever(String),
    /// Empty the notebook's bin: the notes (their ids) that were in it when the person clicked.
    EmptyBin(Vec<String>),
    /// Delete this notebook (its Notes Bin ticket) for good.
    BookForever(String),
    /// Empty the Notes Bin: the tickets that were shown when the person clicked.
    EmptyBooks(Vec<String>),
}

/// The Notes Bin is emptied (or one item deleted for good) by naming the tickets that were shown (`?ids=a,b`); the server refuses a bare call.
pub(super) fn empty_bin_url(tickets: &[String]) -> String {
    format!("api/notes/bin?ids={}", tickets.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(","))
}

/// The answer to a call named `what`. A page before the server: nothing was done, and that is known. A note's own
/// change is sent again by itself instead, like one without an answer (0).
#[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code, reason = "the browser's"))]
pub(super) fn answered(what: &'static str, answer: Result<(u16, Vec<u8>), String>) -> Response {
    use starbase_design::browser_file::{FOREIGN, no_answer};
    match answer {
        Ok((status, bytes)) => Response::Reply(what, status, serde_json::from_slice(&bytes).unwrap_or_default()),
        Err(e) if e == FOREIGN && what != "item" => Response::Reply(what, 511, serde_json::json!({ "error": no_answer("That didn't work", &e) })),
        Err(_) => Response::Reply(what, 0, serde_json::Value::Null),
    }
}

impl Notes {
    /// The bytes for a save; remembers them so the answer can tell whether anything changed meanwhile.
    /// A note whose delete waits for this save is in it as it was before the delete.
    pub(super) fn begin_save(&mut self) -> Option<Vec<u8>> {
        let bytes = if self.ops.is_empty() {
            self.book.as_ref().and_then(Notebook::to_bytes)?
        } else {
            let mut book = self.book.clone()?;
            for op in self.ops.iter_mut().filter(|o| o.words != Words::Saved) {
                op.words = Words::Sending;
                book.restore(&op.note, &now());
                book.clear_bin_fields(&op.note);
            }
            book.to_bytes()?
        };
        self.sent = Some(bytes.clone());
        // Bounded: a long time offline with a large notebook must not fill the memory.
        let this = (bytes.clone(), self.settled.len());
        if self.known.last() != Some(&this) {
            self.slim_last();
        }
        if self.known.last() != Some(&this) && self.known.iter().map(|k| k.0.len()).sum::<usize>() < KNOWN_MAX {
            self.known.push(this);
        }
        Some(bytes)
    }

    /// Of a save nobody answered, only the notes it changed are remembered: typing without the server tries many times.
    fn slim_last(&mut self) {
        let [first, .., last] = self.known.as_mut_slice() else { return };
        let (Ok(first), Ok(mut book)) = (Notebook::parse(&first.0), Notebook::parse(&last.0)) else { return };
        let had: std::collections::HashMap<&str, &Note> = first.notes.iter().map(|n| (n.id.as_str(), n)).collect();
        book.notes.retain(|n| had.get(n.id.as_str()) != Some(&n));
        if let Some(bytes) = book.to_bytes() {
            last.0 = bytes;
        }
    }

    /// The server's notebook is `version` now, and holds `bytes`.
    fn starts_from(&mut self, bytes: Option<Vec<u8>>, version: String) {
        self.version = version;
        self.settled.clear();
        self.known = bytes.into_iter().map(|b| (b, 0)).collect();
    }

    /// What the server may have had without anybody else's doing: what this page started from and its own saves, with the
    /// Bin ops the server answered since.
    fn known_books(&self) -> Vec<Notebook> {
        let mut books = Vec::with_capacity(self.known.len());
        for known in &self.known {
            books.extend(self.known_book(known));
        }
        books
    }

    fn known_book(&self, (bytes, from): &(Vec<u8>, usize)) -> Option<Notebook> {
        let mut book = Notebook::parse(bytes).ok()?;
        for op in &self.settled[*from..] {
            op.apply(&mut book);
        }
        Some(book)
    }

    /// What this page started from, with the Bin ops the server answered since: not its own saves, which may have been refused.
    pub(super) fn first_known(&self) -> Option<Notebook> {
        self.known_book(self.known.first()?)
    }

    /// Whether this page had the words of the server's `note`, so that whoever deletes it here saw them.
    fn had_words(&self, note: &serde_json::Value) -> bool {
        let Ok(note) = serde_json::from_value::<Note>(note.clone()) else { return true };
        let same = |book: &Notebook| book.get(&note.id).is_some_and(|n| words(n) == words(&note));
        self.book.as_ref().is_some_and(same) || self.known_books().iter().any(same)
    }

    /// Reading the notebook again can go out now.
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
    pub(super) fn may_look(&self) -> bool {
        self.look && !self.copying.runs() && self.book.is_some() && !self.looking && !self.pending && !self.op_out && self.arrived.is_none()
    }

    /// Somebody is in the middle of something: what is under the pointer mustn't change now. A pointer that only moves,
    /// or typing, holds it back for a few seconds at most; a word being composed (an accent, Japanese, a phone's keyboard)
    /// until it is there: the whole of it is the cursor's range, and a new field would take that for a selection.
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
    pub(super) fn hands_on(&mut self, ctx: &egui::Context) -> bool {
        let (now, down, moves) = ctx.input(|i| (i.time, i.pointer.any_down(), i.pointer.time_since_last_movement() < 1.0));
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Text(_) | egui::Event::Ime(_)))) {
            self.typed_at = Some(now);
        }
        let composes = ctx.input(|i| {
            let ime = i.events.iter().rev().find_map(|e| match e {
                egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => Some(!text.is_empty()),
                #[allow(deprecated, reason = "an older integration may still send it")]
                egui::Event::Ime(egui::ImeEvent::Commit(_) | egui::ImeEvent::Disabled) => Some(false),
                _ => None,
            });
            // Letters and keys that don't belong to a composing: it ended, also if the browser never said so.
            let types_on = i.events.iter().any(|e| matches!(e, egui::Event::Text(_) | egui::Event::Key { pressed: true, .. }));
            ime.or(types_on.then_some(false))
        });
        // Never longer than a field of the open note has the keyboard.
        self.composing = composes.unwrap_or(self.composing && self.editor.as_ref().is_some_and(|e| e.keyboard.is_here()));
        let types = self.typed_at.is_some_and(|at| now - at < 1.0);
        let since = if self.arrived.is_some() { *self.waits_since.get_or_insert(now) } else { now };
        if self.arrived.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        } else {
            self.waits_since = None;
        }
        down || self.asks(ctx) || self.composing || ((moves || types) && now - since < 5.0)
    }

    /// A question or a menu is open, or a row is being dragged.
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
    fn asks(&self, ctx: &egui::Context) -> bool {
        self.confirm.is_some() || egui::Popup::is_any_open(ctx) || self.editor.as_ref().is_some_and(|e| e.drag.is_some())
    }

    /// Puts the server's notebook together with this page's, once nobody is in the middle of something.
    pub(super) fn take_arrived(&mut self) {
        // What goes into a copy doesn't change while it is made.
        if self.busy || (self.copying.runs() && !self.copying.waits()) {
            return;
        }
        let Some(a) = self.arrived.take() else { return };
        let refused = a.asked.is_none();
        if refused {
            self.pending = false;
        } else if a.asked.as_ref() != Some(&self.version) || self.pending || self.op_out {
            return; // out of date: the next save or look tells
        }
        if !self.merge_in(a) && refused {
            self.error = Some(Trouble { words: CHANGED_ELSEWHERE.into(), status: 409 });
        }
    }

    /// False: they can't be one notebook (a newer format, too many notes), and nothing changed here.
    fn merge_in(&mut self, a: Arrived) -> bool {
        let (Ok(theirs), Some(book)) = (Notebook::parse(&a.bytes), &self.book) else { return false };
        let known = self.known_books();
        if theirs.newer() || a.version == self.version || known.is_empty() {
            return false;
        }
        let mut mine = book.clone();
        // The open note: what is typed there goes along, all of it or nothing. If nothing, its `was` stays, and Done meets
        // their version.
        let (mut all_in, mut wrote, mut copies) = (true, false, vec![]);
        if let Some(e) = self.editor.as_ref().filter(|e| self.writable && (e.content() != e.was || e.holds_back())) {
            let here = mine.get(&e.id).is_some_and(|n| n.state != State::Binned);
            let laid = if here && !e.holds_back() { e.lay_over(&mut mine) } else { None };
            (all_in, wrote) = (laid.is_some(), laid.is_some());
            copies.extend(laid.and_then(|l| l.copy));
        }
        let Ok(merged) = merge(&known, &mine, &theirs, &self.ops, new_id) else { return false };
        for id in &merged.to_bin {
            self.ops.push(ItemOp { note: id.clone(), what: "bin", binned: None, words: Words::Unsaved });
        }
        self.ops.retain(|o| o.what != "forget" || !merged.unseen.contains(&o.note));
        // In the Bin there already: a delete that still waits for a save has nothing left to do, and an Undo must ask the
        // server. Not if it is there from an earlier delete, whose Undo goes first.
        let undoing: Vec<String> = self.ops.iter().filter(|o| o.what == "restore").map(|o| o.note.clone()).collect();
        let in_bin = |id: &String| !undoing.contains(id) && theirs.get(id).is_some_and(|n| n.state == State::Binned);
        self.ops.retain(|o| o.what != "bin" || o.words == Words::Saved || !in_bin(&o.note));
        // What a restore is compared with later: only what is typed here counts.
        for (id, was) in &mut self.restored_as {
            if let (Some(old), Some(new)) = (mine.get(id), merged.book.get(id))
                && content(old) == *was
            {
                *was = content(new);
            }
        }
        copies.extend(merged.copies);
        if let Some(e) = &mut self.editor {
            e.written |= wrote;
            let mut id = &e.id;
            for c in copies.iter().filter(|c| c.note != c.copy) {
                if c.note == *id {
                    id = &c.copy;
                }
            }
            if let Some(note) = merged.book.get(id).filter(|n| n.state != State::Binned) {
                if !all_in {
                    e.id.clone_from(&note.id);
                } else if e.shows(note, &merged.book.labels) {
                    self.said = Some(CHANGED_NOW.into());
                }
            }
        }
        if let Some(ui) = &mut self.labels_ui {
            let old = std::mem::take(&mut ui.rows);
            let typed = |l: &String| old.iter().find(|r| r.0 == *l).map_or(l, |r| &r.1).clone();
            ui.rows = merged.book.labels.iter().map(|l| (l.clone(), typed(l))).collect();
            ui.asks.take_if(|l| !merged.book.labels.contains(l));
        }
        let name = |id: &String| merged.book.get(id).map(called).unwrap_or_default();
        self.kept_in_bin.extend(merged.unseen.iter().map(name));
        self.kept.extend(copies.into_iter().map(|c| Kept { name: name(&c.note), copied: c }));
        self.dirty = self.writable && (!same_book(&merged.book, &theirs) || self.ops.iter().any(|o| o.words != Words::Saved));
        self.starts_from(Some(a.bytes), a.version);
        self.book = Some(merged.book);
        if !self.unsaved() {
            // What failed had arrived after all, or somebody else wrote the same: nothing waits any more.
            self.answered();
            (self.error, self.op_held) = (None, false);
        }
        self.tell_kept(&theirs);
        true
    }

    /// Says where words went that couldn't stay in their note, once `server`, the notebook as the server has it, holds
    /// them: "kept" is not said before.
    fn tell_kept(&mut self, server: &Notebook) {
        let (there, wait): (Vec<_>, Vec<_>) = std::mem::take(&mut self.kept).into_iter().partition(|k| server.get(&k.copied.copy).is_some());
        self.kept = wait;
        if there.is_empty() && !self.kept.is_empty() {
            return;
        }
        let Some(book) = &self.book else { return };
        let copies: Vec<_> = there
            .into_iter()
            .filter_map(|k| Some((book.get(&k.copied.note).map_or(k.name, called), book.get(&k.copied.copy)?, k.copied.gone)))
            .collect();
        let in_bin = std::mem::take(&mut self.kept_in_bin);
        let words: Vec<String> = told(&copies).into_iter().chain((!in_bin.is_empty()).then(|| still_in_bin(&in_bin))).collect();
        if !words.is_empty() {
            self.said = Some(words.join(" "));
        }
    }

    /// The open note's words went into `copied`: told once that is saved.
    pub(super) fn tell_later(&mut self, copied: Copied) {
        let name = self.book.as_ref().and_then(|b| b.get(&copied.note)).map(called).unwrap_or_default();
        self.kept.push(Kept { copied, name });
    }

    /// Reading the notebook again goes out now (`now`: seconds): asked for, or tried again after a pause.
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
    pub(super) fn looks_now(&mut self, now: f64) -> bool {
        if let Some(wait) = self.look_in.take() {
            self.look_at = Some(now + wait);
        }
        self.look |= self.look_at.take_if(|at| *at <= now).is_some();
        let goes = self.may_look();
        if goes {
            (self.look, self.looking, self.look_at) = (false, true, None);
        }
        goes
    }

    /// Applies the answers that arrived, in order (the browser side calls this; the screens test it). Answers
    /// about a notebook opened before this one are dropped. A list/Bin/share answer is not the answer to a
    /// save or open in flight: only that call's own answer clears `pending`. Returns the id of a notebook
    /// that was just opened (the browser remembers it).
    pub(super) fn take_answers(&mut self, answers: Vec<(String, Response)>) -> Option<String> {
        let mut opened = None;
        for (from, response) in answers {
            if let Response::Reply(what, status, value) = &response {
                self.reply_from(&from, what, *status, value);
            } else if let Response::Seen { bytes, version, asked } = response {
                // Not the answer to a save or an op, and it holds none of them back.
                if from == self.id {
                    (self.looking, self.look_tries, self.look_in) = (false, 0, None);
                    if !bytes.is_empty() && self.arrived.is_none() {
                        self.arrived = Some(Arrived { bytes, version, asked: Some(asked) });
                    }
                }
            } else if let Response::Copy(got) = response {
                if from == self.id {
                    self.took_copy(got);
                }
            } else if matches!(response, Response::NotSeen) {
                if from == self.id {
                    let waits = starbase_design::save::RETRY_SECS;
                    self.looking = false;
                    self.look_in = Some(waits[self.look_tries.min(waits.len() - 1)]);
                    self.look_tries += 1;
                }
            } else if self.answer_is_mine(&from, &response) {
                self.pending = false;
                if !matches!(response, Response::Unreached(_)) {
                    self.answered();
                }
                match response {
                    Response::Opened(book, version) => {
                        self.newer = book.newer();
                        self.starts_from(book.to_bytes(), version);
                        self.book = Some(book);
                        opened = Some(self.id.clone());
                    }
                    Response::Saved(version) => {
                        // Only what was sent is saved: a change made while it was in flight stays dirty
                        // and the next tick sends it.
                        let now = self.book.as_ref().and_then(Notebook::to_bytes);
                        self.dirty = self.dirty && self.sent.is_some() && now.is_some() && now != self.sent;
                        let sent = self.sent.take();
                        let kept = sent.as_ref().filter(|_| !self.kept.is_empty()).and_then(|b| Notebook::parse(b).ok());
                        self.starts_from(sent, version);
                        if let Some(server) = kept {
                            self.tell_kept(&server);
                        }
                        for op in self.ops.iter_mut().filter(|o| o.words == Words::Sending) {
                            op.words = Words::Saved;
                        }
                    }
                    Response::Unreached(error) => {
                        self.sent = None;
                        self.waits_for_sign_in = false;
                        self.try_again_later(error);
                    }
                    Response::Newer(bytes, version) => {
                        self.sent = None;
                        self.waits_for_sign_in = false;
                        self.pending = true;
                        self.arrived = Some(Arrived { bytes, version, asked: None });
                    }
                    Response::Failed(error) => {
                        self.sent = None;
                        self.error = Some(error);
                        self.waits_for_sign_in = false;
                    }
                    // It never was on the page: said in its place. One that is open stays in sight.
                    Response::NotHere(_) if self.book.is_none() => self.not_here = Some((self.id.clone(), Why::NotHere)),
                    Response::NotHere(error) => {
                        self.sent = None;
                        self.error = Some(error);
                        self.waits_for_sign_in = false;
                    }
                    Response::SignIn(error) => {
                        self.sent = None;
                        self.error = Some(Trouble { words: error, status: 401 });
                        self.waits_for_sign_in = true;
                    }
                    Response::Reply(..) | Response::Seen { .. } | Response::NotSeen | Response::Copy(_) => {}
                }
            }
        }
        self.take_arrived();
        opened
    }

    /// Another notebook is about to take this one's place, or it is being deleted: nothing more can be typed here (card 700).
    pub(super) fn opens_another(&self) -> bool {
        self.book.is_some()
            && (self.deleting.is_some()
                // Not under a word that is being composed: it goes along once it is there.
                || (self.copying.runs() && !(self.copying.waits() && self.composing))
                || (self.finding && self.want.is_some())
                || self.pending_open.is_some()
                || self.todo.iter().any(|t| matches!(t, Todo::Open(_))))
    }

    /// The notebook the list chose, once nothing typed here is unsaved or in flight (the same rule as leaving by the side menu).
    /// Dropped if the save failed: the person is looking at that error and did not ask for the switch any more.
    pub(super) fn take_open(&mut self) -> Option<ShelfRow> {
        self.pending_open.as_ref()?;
        if !self.settle_typed() || self.stuck() {
            self.pending_open = None;
            return None;
        }
        if self.unsent() || self.pending {
            return None;
        }
        self.pending_open.take()
    }

    /// The notebook that takes this one's place now, if any (`leaves`: the page is being left this frame). A copy of this
    /// page goes before one that was made or restored meanwhile: that one waits for the unsaved words, and they for the copy.
    pub(super) fn next_open(&mut self, leaves: bool) -> Option<ShelfRow> {
        if self.copying.runs() {
            return if leaves { None } else { self.take_copy() };
        }
        self.take_open()
    }

    /// The save-problem bar's words. While something waits for the person it never goes, whatever took the error
    /// away since (card 576).
    pub(super) fn problem(&self) -> Option<&str> {
        self.error.as_deref().or(self.waiting.as_deref()).or(self.op_held.then_some(HELD))
    }

    /// A note deleted here isn't in the Bin yet: its words must be saved first, and the bar says why they aren't.
    pub(super) fn delete_waits(&self) -> bool {
        self.problem().is_some() && self.ops.iter().any(|o| o.words != Words::Saved)
    }

    /// Something unsent doesn't go now: the bar says why ([`Self::problem`]).
    fn stuck(&self) -> bool {
        self.unsent() && self.problem().is_some()
    }

    /// Something here the server hasn't taken yet: typing, or a Bin op queued, out or held for "Try again".
    /// Switching notebook or leaving the app waits for it (or asks), as for unsaved typing.
    pub(super) fn unsent(&self) -> bool {
        self.unsaved() || self.deleting == Some(Deleting::Waits) || self.todo.iter().any(|t| matches!(t, Todo::Delete(_)))
    }

    fn unsaved(&self) -> bool {
        self.dirty || self.op_out || !self.ops.is_empty()
    }

    /// "Delete notebook": what was typed is saved first, so that the Bin has it too (card 700).
    pub(super) fn delete_book(&mut self) {
        if self.copying.runs() {
            return;
        }
        self.said = None;
        if self.settle_typed() {
            self.deleting = Some(Deleting::Waits);
            self.delete_goes();
        } else {
            // Why the words can't go in (a full notebook), and what that means here.
            self.said = Some(self.said.take().map_or(NOT_DELETED.into(), |why| format!("{why} The notebook wasn't deleted.")));
        }
    }

    /// The delete that waits goes once nothing is unsaved. If that can't be saved it is given up: it mustn't happen later,
    /// when nobody expects it any more.
    fn delete_goes(&mut self) {
        if self.deleting != Some(Deleting::Waits) {
            return;
        }
        if !self.unsaved() && !self.pending {
            self.deleting = Some(Deleting::Asked);
            self.todo.push(Todo::Delete(self.id.clone()));
        } else if self.error.is_some() || self.op_held || self.pauses() {
            // Not for `waiting` alone: that may be about something else, long ago.
            self.deleting = None;
            self.said = Some(NOT_DELETED.into());
        }
    }

    /// Leaving the page now would lose something: anything [`Self::unsent`] (a failed or refused save
    /// stays so), or words still in the Take-a-note box or in the note that is open (card 424).
    pub(in crate::home) fn unsaved_work(&self) -> bool {
        // Not `can_edit`: words typed before the notebook's folder began to move are still only here.
        let open = |e: &Editor| self.writable && e.typed(self.book.as_ref());
        self.unsent() || self.editor.iter().chain(&self.box_waits).any(open)
    }

    /// A save goes only once every queued Bin op is answered: ops first, so a save never runs ahead
    /// of (or crosses) a delete or restore the person did before typing more. Only the deletes that wait
    /// for this very save are still there then.
    pub(super) fn save_may_go(&self) -> bool {
        !self.op_out && self.ops.iter().all(|o| o.words != Words::Saved)
    }

    /// Before leaving: words in the Take-a-note box and in the open note go into the notebook, as Add note
    /// and Done do (card 545). False if they can't now: they are still where they were typed.
    pub(super) fn settle_typed(&mut self) -> bool {
        // The box may have waited behind the note.
        self.close_note(Closing::Done) && (self.editor.is_none() || self.close_note(Closing::Done))
    }

    /// Leaving the app (`exit`, taken here): what was typed goes into the notebook first. At once if nothing
    /// is unsent; else after the save and the Bin ops are answered, or the "Unsaved notes" question if one of
    /// them failed or the typing can't go into the notebook now.
    ///
    /// A way out clicked now (`exit`) replaces a Back that is still waiting: the address is then put back
    /// (`address_back`), so that nothing follows it while these notes are being saved.
    pub(super) fn hold_leave(&mut self, exit: &mut Option<Leave>) -> Option<Leave> {
        let mut back = self.leave.take();
        if exit.is_none() {
            *exit = back;
        } else if !matches!(exit, Some(Leave::Address)) {
            for wait in [&mut back, &mut self.leave_after_save, &mut self.confirm_close] {
                self.address_back |= wait.take_if(|to| matches!(to, Leave::Address)).is_some();
            }
        }
        if let Some(destination) = exit.take() {
            if !self.settle_typed() || self.stuck() || self.copying.runs() {
                self.confirm_close = Some(destination);
            } else if self.unsent() {
                self.leave_after_save = Some(destination);
            } else {
                *exit = Some(destination);
            }
        }
        if !self.pending
            && !self.op_out
            && let Some(destination) = self.leave_after_save.take()
        {
            // A note may have been opened and typed in while the save was on its way.
            let settled = self.settle_typed();
            let runs = self.copying.runs();
            if settled && !self.unsent() && !runs {
                return Some(destination);
            }
            if !settled || self.stuck() || runs {
                self.confirm_close = Some(destination);
            } else {
                self.leave_after_save = Some(destination);
            }
        }
        None
    }

    /// Back or Forward (`popped`), and whether the address still (or again) names this notebook (`here`): true
    /// while Notes keeps the page for what was typed here. Nothing else may follow the address until then: an
    /// app or a notebook put on the page now would take the place of these notes (card 545).
    pub(super) fn hold_address(&mut self, popped: bool, here: bool) -> bool {
        let mut waits = [&mut self.leave, &mut self.leave_after_save, &mut self.confirm_close];
        if popped && here {
            // Back to this notebook before it was left: stay.
            for w in &mut waits {
                w.take_if(|to| matches!(to, Leave::Address));
            }
        }
        let held = waits.iter().any(|w| matches!(w, Some(Leave::Address)));
        if !held && popped && !here && self.unsaved_work() {
            self.leave = Some(Leave::Address);
            return true;
        }
        held
    }

    /// The page's own person is signed in again (`times` goes up): what was refused for that is sent
    /// again, once, as "Try again" does.
    pub(super) fn signed_in(&mut self, times: u32) {
        if self.copying.runs() {
            return; // told once that has ended
        }
        if std::mem::replace(&mut self.came_back, times) != times && std::mem::take(&mut self.waits_for_sign_in) {
            self.retry = true;
        }
    }

    /// The server gave no answer: that is said (`words`), and after a pause (longer each time) the same goes again,
    /// as "Try again" does.
    fn try_again_later(&mut self, why: impl Into<Trouble>) {
        let waits = starbase_design::save::RETRY_SECS;
        self.waiting = Some(why.into());
        self.again_in = Some(waits[self.tries.min(waits.len() - 1)]);
        self.tries += 1;
    }

    /// The server is there again, whatever it said.
    fn answered(&mut self) {
        self.tries = 0;
        (self.waiting, self.again_in, self.again_at) = (None, None, None);
    }

    /// A pause before the next try is running.
    fn pauses(&self) -> bool {
        self.again_in.is_some() || self.again_at.is_some()
    }

    /// Something else the person asked for was done: an old message goes, unless it is about what still waits.
    fn worked(&mut self) {
        self.error = None;
        if !self.pauses() {
            self.waiting = None;
        }
    }

    /// The pause of [`Self::try_again_later`] is over (`now`: seconds).
    pub(super) fn again_due(&mut self, now: f64) -> bool {
        if let Some(wait) = self.again_in.take() {
            self.again_at = Some(now + wait);
        }
        !self.pending && !self.op_out && self.again_at.take_if(|at| *at <= now).is_some()
    }

    /// Puts what is typed in the open note, or in the "Take a note" box, into the notebook, so that a page that ends loses the
    /// last seconds at most: at a pause, after ten seconds of typing, and at once when nobody looks. The note stays open as it
    /// is; what can't go or looks like a slip waits for Done (`now`: seconds).
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
    pub(super) fn write_open(&mut self, now: f64, eyes: Eyes) {
        let can = self.can_edit() && self.arrived.is_none() && !self.opens_another();
        let Some(e) = &mut self.editor else { return };
        // While a delete or an Undo of this note is on its way, its answer says where the words go.
        let can = can && !self.ops.iter().any(|o| o.note == e.id);
        if can && eyes == Eyes::Hidden && !self.composing {
            e.enter_row();
        }
        let typed = e.content();
        if typed != e.seen {
            e.seen = typed;
            e.timer.touch(now);
        }
        let due = eyes == Eyes::Hidden || (!self.composing && e.writes_at().is_some_and(|at| at <= now));
        if !can || !due || !e.timer.waiting() {
            return;
        }
        e.timer.clear();
        if e.seen == e.was {
            return;
        }
        if e.halfway() {
            self.said = e.too_much().and_then(|why| e.tells(why)).or(self.said.take());
            return;
        }
        let Some(book) = &mut self.book else { return };
        let first = e.id.is_empty();
        let gone = book.get(&e.id).is_none_or(|n| n.state == State::Binned);
        let added = !gone || e.goes_on_new(book, self.filter.label.as_ref());
        let Some(laid) = added.then(|| e.lay_over(book)).flatten() else {
            // At the next pause there may be room.
            e.timer.touch(now);
            self.said = e.tells(FULL).or(self.said.take());
            return;
        };
        e.told = None;
        if let Some(copy) = laid.copy.as_ref().and_then(|c| book.get(&c.copy)) {
            e.shows(copy, &book.labels);
        } else {
            // What stands on screen, not what is in the notebook: somebody else's title may be there, not shown here yet.
            e.was = e.content();
            e.keeps_fullest();
        }
        e.seen = e.content();
        e.created.clear();
        e.written = true;
        // The whole notebook is sent each time.
        let large = self.known.first().is_some_and(|k| k.0.len() > LARGE);
        e.not_before = if large { now + LARGE_SECS } else { now };
        self.dirty |= laid.changed || gone;
        if gone && !first {
            self.said = Some(TYPED_IS_NEW.into());
        }
        if let Some(copied) = laid.copy {
            self.tell_later(copied);
        }
    }

    /// One step of a page nobody sees, where no frame is drawn: takes the answers, and says what to send. The pointer and
    /// the keys stand still as they were at the last frame, so they don't hold anything back. `now` is a clock that goes on.
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
    pub(super) fn unseen(
        &mut self,
        ctx: &egui::Context,
        answers: Vec<(String, Response)>,
        now: f64,
    ) -> (Option<ItemOp>, Option<Vec<u8>>, Option<String>) {
        self.busy = self.composing || self.asks(ctx);
        let opened = self.take_answers(answers);
        self.write_open(now, Eyes::Hidden);
        let (op, save) = self.sends_now(now);
        (op, save, opened)
    }

    /// What to send this frame (`now`: seconds): a Bin op, or a save of these bytes (then on its way: `pending`).
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
    pub(super) fn sends_now(&mut self, now: f64) -> (Option<ItemOp>, Option<Vec<u8>>) {
        if self.copying.runs() {
            // First of all: a pause that ends now would be used up, and what waits for it would never go.
            return (None, None);
        }
        self.delete_goes();
        let retry = self.again_due(now) | std::mem::take(&mut self.retry);
        let (op, save) = self.next_send(retry);
        let bytes = if save { self.begin_save() } else { None };
        if bytes.is_some() {
            (self.pending, self.error) = (true, None);
        }
        (op, bytes)
    }

    /// What to send this frame (`retry` = "Try again" was clicked): the next queued Bin op first, and
    /// whether a save may go (only once no op is queued or out, never alongside one).
    pub(super) fn next_send(&mut self, retry: bool) -> (Option<ItemOp>, bool) {
        if retry {
            (self.again_in, self.again_at) = (None, None);
            self.op_held = false;
            // What failed is being tried again: an old error must not stop the save that follows the ops.
            self.error = None;
        }
        let op = self.next_op();
        let save = self.dirty && !self.pending && self.save_may_go() && !self.pauses() && (self.error.is_none() || retry);
        (op, save)
    }

    /// Queues one note's Bin op (the screens already changed the note here; the server's answer settles it).
    /// `dirty` must still be as it was before a delete: it says whether the words have to be saved first. A delete
    /// for good is queued while the note is still here: it names the delete it is about.
    pub(super) fn queue_op(&mut self, note: &str, what: &'static str) {
        if let Some(i) = self.ops.iter().position(|o| o.note == note && o.words != Words::Saved) {
            match what {
                // Undone before the server heard of it: nothing to undo there.
                "restore" => {
                    self.ops.remove(i);
                    if let Some(book) = &mut self.book {
                        book.clear_bin_fields(note);
                    }
                    return;
                }
                // Deleted forever: its words need no saving any more.
                "forget" => self.ops[i].words = Words::Saved,
                // Deleted already, and that still waits for the words.
                _ => return,
            }
        }
        // The answer to the delete can show a note in the Bin whose Undo is on its way already: once is enough.
        let undoing = self.ops.iter().rfind(|o| o.note == note).is_some_and(|o| o.what == "restore");
        if what == "restore" && undoing {
            return;
        }
        let words = if what == "bin" && self.dirty { Words::Unsaved } else { Words::Saved };
        let binned = matches!(what, "restore" | "forget")
            .then(|| self.book.as_ref()?.notes.iter().find(|n| n.id == note)?.extra.get("binned")?.as_str().map(str::to_string))
            .flatten();
        if what == "restore"
            && let Some(n) = self.book.as_ref().and_then(|b| b.notes.iter().find(|n| n.id == note))
        {
            let was = content(n);
            self.restored_as.retain(|(id, _)| id != note);
            self.restored_as.push((note.to_string(), was));
        }
        self.ops.push(ItemOp { note: note.to_string(), what, binned, words });
    }

    /// The op to send now, if any: one at a time, never while a save is in flight (each answer names the
    /// version it started from, so the two never cross), and not while waiting for "Try again". A delete that
    /// waits for its note's words lets the others go first; it is always the last op of its note.
    pub(super) fn next_op(&mut self) -> Option<ItemOp> {
        if self.op_out || self.op_held || self.pending || self.id.is_empty() {
            return None;
        }
        let i = self.ops.iter().position(|o| o.words == Words::Saved)?;
        // The one that is out is always the first ([`Self::took_op`]).
        self.ops[..=i].rotate_right(1);
        let op = self.ops.first().cloned()?;
        self.op_out = true;
        Some(op)
    }

    /// Takes the note's state and Bin fields from an op's answer, if it carries the note.
    fn take_note(&mut self, id: &str, v: &serde_json::Value) {
        if let Some(book) = &mut self.book
            && v["note"].is_object()
            && let Some(n) = book.notes.iter_mut().find(|n| n.id == id)
        {
            take_bin_fields(n, &v["note"]);
        }
    }

    /// `note` stands in the Bin as the server has it, words and all: what is deleted for good from there was shown (card 700).
    fn back_in_bin(&mut self, note: &serde_json::Value) {
        if let Some(book) = &mut self.book
            && let Ok(note) = serde_json::from_value::<Note>(note.clone())
        {
            match book.notes.iter_mut().find(|n| n.id == note.id) {
                Some(here) => *here = note,
                None => book.notes.push(note),
            }
        }
    }

    /// Lets go of a "Delete forever" that waits for `note`: it may only name a delete that this page made or has shown.
    fn drop_forget(&mut self, note: &str) -> bool {
        let before = self.ops.len();
        self.ops.retain(|o| o.note != note || o.what != "forget");
        self.ops.len() != before
    }

    /// Card 148 L7: a restore answered 409 (deleted again in another tab). If this tab typed into the note
    /// since the restore (the note here, or the editor open on it, differs from the note as restored), a copy
    /// is added as a new note and the editor (if open on it) moves to it, so the text stays on screen and the next
    /// save carries it. True if a copy was made.
    fn keep_typed(&mut self, id: &str) -> bool {
        let Some(at) = self.restored_as.iter().position(|(n, _)| n == id) else { return false };
        let (_, was) = self.restored_as.remove(at);
        let typed_in_editor = self.editor.as_ref().is_some_and(|e| e.id == id && e.content() != e.was && e.content() != was);
        let Some(book) = &mut self.book else { return false };
        let Some(local) = book.notes.iter().find(|n| n.id == id) else { return false };
        if content(local) == was && !typed_in_editor {
            return false;
        }
        let mut copy = local.clone();
        copy.id = new_id();
        copy.state = State::Active;
        for k in BIN_FIELDS {
            copy.extra.remove(k);
        }
        copy.created = now();
        copy.modified = copy.created.clone();
        if let Some(e) = self.editor.as_mut().filter(|e| e.id == id) {
            // What is typed in the open editor goes into the copy now, so the save carries it.
            if e.content() != e.was && !e.emptied() {
                e.was = e.content();
                (copy.title, copy.text, copy.items, copy.colour, copy.labels, copy.pinned) = e.content();
            }
            e.id = copy.id.clone();
        }
        book.notes.push(copy);
        self.dirty = true;
        true
    }

    /// Card 576: the server doesn't have the note of `op` (any more). It stays here if the person brought it back
    /// after that (its Undo is the last thing still queued for it) or typed in it since the restore: as the Undo
    /// left it, unsaved, so the next save carries it (or is refused as out of date, with the text on screen).
    fn keep_undone(&mut self, op: &ItemOp) -> bool {
        let Some(book) = &mut self.book else { return false };
        let Some(note) = book.get(&op.note) else { return false };
        let undone = match self.ops.iter().rfind(|o| o.note == op.note) {
            Some(last) => last.what == "restore",
            None => op.what == "restore" && self.restored_as.iter().any(|(id, was)| *id == op.note && *was != content(note)),
        };
        if undone {
            book.restore(&op.note, &now());
            book.clear_bin_fields(&op.note);
            self.ops.retain(|o| o.note != op.note);
            self.dirty = true;
        }
        undone
    }

    /// The server answered the first queued op.
    fn took_op(&mut self, status: u16, v: &serde_json::Value) {
        self.op_out = false;
        if no_answer(status) {
            // Offline: keep it (and every op after it), and send it again after a pause; deleting is never lost.
            (self.op_held, self.op_unsure) = (true, true);
            self.try_again_later(UNREACHABLE);
            return;
        }
        // Card 680: only this says that the note is gone for good. Any other 404 is about its notebook (in the Notebook Bin, not
        // shared any more) and says nothing about the note: the op stays first and goes again after a pause, as when offline.
        let gone = status == 404 && v["gone"] == "note";
        if status == 404 && !gone && !self.ops.is_empty() {
            self.op_held = true;
            let words = v["error"].as_str().unwrap_or("That didn't work. Nothing has been changed.").to_string();
            self.try_again_later(Trouble { words, status });
            return;
        }
        self.answered();
        if self.ops.is_empty() {
            return;
        }
        let op = self.ops.remove(0);
        let unsure = std::mem::take(&mut self.op_unsure);
        // Undone already: by the first try, which got no answer, or on another page. It is back, as was asked for; what
        // was typed in it here goes on with it, and the next save meets theirs.
        let undone = status == 409 && op.what == "restore" && v["note"].is_null();
        // But then it was perhaps changed there too: not to be deleted for good unseen.
        if undone && !unsure && self.drop_forget(&op.note) {
            self.said = Some(v["error"].as_str().unwrap_or("That isn't in the Bin any more.").to_string());
        }
        if status == 200 || undone || (gone && op.what == "forget") {
            self.settled.push(Settled { note: op.note.clone(), what: op.what, now: v["note"].clone() });
        }
        let kept = gone && op.what != "forget" && self.keep_undone(&op);
        // Deleted again here, and that delete still waits for a save: the note stays as it is here until then.
        let deleted_again = self.ops.iter().any(|o| o.note == op.note && o.words != Words::Saved);
        // Something the person did later with this note still waits: the page shows that, not the state this answer is about.
        let more = self.ops.iter().any(|o| o.note == op.note);
        // A second Undo still queued needs what it restored.
        if op.what == "restore" && (undone || gone || status == 200) && !self.ops.iter().any(|o| o.what == "restore" && o.note == op.note) {
            self.restored_as.retain(|(n, _)| *n != op.note);
        }
        // Somebody else typed in the note this page just deleted: those words were never shown here.
        let elsewhere = v["was"].as_str().is_some_and(|w| w != self.version);
        let unseen = status == 200 && op.what == "bin" && elsewhere && !self.had_words(&v["note"]);
        match status {
            200 => {
                // Take the op's version only if it started from ours: else someone saved meanwhile
                // and the next save is refused first (nothing of theirs is overwritten).
                if v["was"].as_str().is_some_and(|w| w == self.version)
                    && let Some(e) = v["etag"].as_str()
                {
                    self.version = e.to_string();
                }
                if !more {
                    self.take_note(&op.note, v);
                }
                if op.what == "bin" {
                    // It was in the Bin already: not this page's delete, as far as anybody can tell.
                    let not_ours = v["etag"].is_string() && v["etag"] == v["was"];
                    if unseen && self.drop_forget(&op.note) {
                        let name = serde_json::from_value(v["note"].clone()).map(|n| called(&n)).unwrap_or_default();
                        self.said = Some(still_in_bin(&[name]));
                    } else if not_ours && self.drop_forget(&op.note) {
                        self.said = Some(STILL_IN_BIN.into());
                    }
                    let gone_here = self.book.as_ref().is_some_and(|b| b.get(&op.note).is_none());
                    if (not_ours || gone_here || unseen) && !self.ops.iter().any(|o| o.note == op.note) {
                        self.back_in_bin(&v["note"]);
                    }
                }
                // A restore or a delete for good queued after this delete is about exactly this one: name the server's time for it.
                if op.what == "bin"
                    && let Some(t) = v["note"]["binned"].as_str()
                    && let Some(next) = self.ops.iter_mut().find(|o| o.note == op.note)
                    && matches!(next.what, "restore" | "forget")
                {
                    next.binned = Some(t.to_string());
                }
            }
            _ if (undone && more) || (gone && deleted_again) => {}
            _ if undone => {
                if let Some(book) = &mut self.book {
                    // The delete's answer may have shown it in the Bin again.
                    book.restore(&op.note, &now());
                    book.clear_bin_fields(&op.note);
                }
            }
            _ if gone && op.what == "forget" => {}
            // A delete that had been undone: nothing to say.
            _ if kept && op.what == "bin" => {}
            _ if kept => self.said = Some(KEPT_HERE.into()),
            _ if gone => {
                // Forgotten on the server (another tab, or 30 days passed): it can't come back from here.
                if let Some(book) = &mut self.book {
                    book.notes.retain(|n| n.id != op.note);
                }
                self.said = Some(v["error"].as_str().unwrap_or(GONE_FOR_GOOD).to_string());
            }
            409 => {
                // Deleted again since (another tab): the answer carries the note, so it shows binned again here.
                // Card 148 L7: what was typed into it here since the restore would be dropped by the next
                // save (a binned note stays as stored), so it is kept as a new note first.
                let kept = op.what == "restore" && self.keep_typed(&op.note);
                if v["note"].is_object() {
                    // What was clicked after it was about this note as it was here, not about that later delete.
                    self.ops.retain(|o| o.note != op.note);
                    self.back_in_bin(&v["note"]);
                } else {
                    // Out of the Bin on another page: a delete that waits shows it, and only then can it go for good.
                    self.drop_forget(&op.note);
                }
                let why = v["error"].as_str().unwrap_or("That isn't in the Bin any more.");
                self.said = Some(if kept { TYPED_IS_KEPT } else { why }.to_string());
            }
            _ => {
                // Any other failure: nothing changed on the server, but the screen already shows the op done.
                // Keep it first in the queue and wait for "Try again", never drop it silently.
                let words = v["error"].as_str().unwrap_or("That didn't work. Nothing has been changed.").to_string();
                self.error = Some(Trouble { words, status });
                self.ops.insert(0, op);
                (self.op_held, self.op_unsure) = (true, unsure);
                self.waits_for_sign_in = needs_sign_in(status);
            }
        }
    }
}

impl Sure {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Sure::Forever(_) => "forever",
            Sure::EmptyBin(_) => "empty-bin",
            Sure::BookForever(_) => "book-forever",
            Sure::EmptyBooks(_) => "empty-books",
        }
    }
}

/// The time now, as written into a note (`2026-01-31T12:00:00.000Z`).
#[cfg(target_arch = "wasm32")]
pub(super) fn now() -> String {
    String::from(js_sys::Date::new_0().to_iso_string())
}

/// Native (tests only): a fixed time, the browser clock is not there.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn now() -> String {
    "2026-01-01T00:00:00.000Z".into()
}

/// A new note's id: the time plus chance, so two people adding notes at once do not collide.
#[cfg(target_arch = "wasm32")]
pub(super) fn new_id() -> String {
    format!("n{:x}{:04x}", js_sys::Date::now() as u64, (js_sys::Math::random() * 65536.0) as u32)
}

/// Native (tests only): a counter, the browser clock is not there.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("n{:x}", NEXT.fetch_add(1, Ordering::Relaxed))
}
