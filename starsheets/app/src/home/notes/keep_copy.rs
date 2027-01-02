//! "Save my text as a copy" (card 680): a save was refused for good, and what was changed here goes into a new notebook of
//! the person's own, which a read has proved before the page opens it.
//!
//! One press is one run: [`Notes::copy_goes`] says what to ask next and [`Notes::took_copy`] takes the answer (`app.rs` does
//! the calls). Nothing is ever tried again by itself. The next press goes on with the notebook the first one made.

use starbase_design::{
    Role,
    note_copy::{Sent, still_to_send},
};

use super::book::{BIN_FIELDS, MAX_LABELS, Note, Notebook, State, title_of};
use super::state::{Notes, Response, ShelfRow, Todo, Trouble, UNREACHABLE, Words, content, needs_sign_in, new_id, no_answer};

pub(super) const KEEP: &str = "Save my text as a copy";
pub(super) const KEEPING: &str = "Saving your text as a copy…";
pub(super) const NOTHING_NEW: &str = "There is no new text to copy.";
pub(super) const LAST_WORDS: &str = "Your last words aren't in the copy yet. Press “Save my text as a copy” again.";
const NOT_YOURS_NOW: &str = "This notebook isn't available to you any more.";
const VIEW_ONLY: &str = "You can only view this notebook now.";
const ONLY_HERE: &str = "What you typed isn't saved: it is only on this page. Copy it before you leave.";

/// Whether the button is there: the save was refused with `status`, in a notebook that was opened as `opened_as` (owner /
/// edit / view). Nothing else decides it. No answer, a sign-in and a server in trouble pass by themselves. Access that is
/// gone (403, 404 in somebody else's notebook) is the owner's open question: not offered.
pub(super) fn may_keep(status: u16, opened_as: &str) -> bool {
    matches!((status, Role::parse(opened_as)), (400 | 409 | 413, Some(Role::Owner | Role::Editor)) | (404, Some(Role::Owner)))
}

fn can_edit(role: &str) -> bool {
    Role::parse(role).is_some_and(|r| r.can_edit())
}

/// A call for `app.rs`. Its answer comes back as [`Response::Copy`].
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Ask {
    pub token: String,
    pub press: u32,
    pub call: Call,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Call {
    /// The notebooks this person can open now.
    List,
    Create {
        name: String,
        request: String,
    },
    Read(String),
    Save {
        id: String,
        version: String,
        bytes: Vec<u8>,
    },
}

/// The answer to an [`Ask`] (`status` 0: none came; `version`: its ETag).
pub(super) struct Got {
    pub token: String,
    pub press: u32,
    pub status: u16,
    pub version: String,
    pub bytes: Vec<u8>,
}

impl Ask {
    pub(super) fn answer(&self, status: u16, version: String, bytes: Vec<u8>) -> Response {
        Response::Copy(Got { token: self.token.clone(), press: self.press, status, version, bytes })
    }
}

#[derive(Default, PartialEq)]
enum Step {
    #[default]
    Idle,
    /// Pressed: what is on its way for the old notebook ends first, and a word that is being composed.
    Waits,
    Next(Stage),
    Out(Stage),
    /// A read showed these notes in the copy, and all that was to go there.
    There(Vec<serde_json::Value>),
}

#[derive(PartialEq)]
enum Stage {
    List,
    Create,
    Read,
    Save(String, Vec<u8>),
    ReadBack,
}

/// The copy of this page, and the run that is going.
#[derive(Default)]
pub(super) struct Keeping {
    /// The create's `request`, for all presses: one notebook.
    token: String,
    press: u32,
    /// The copy, once it is made, and its name as the server gave it.
    id: String,
    name: String,
    /// Every note sent there so far, also by a save without an answer.
    sent: Vec<Sent>,
    step: Step,
    /// The refusal the press was about.
    status: u16,
    /// What goes there in this run.
    mine: Vec<serde_json::Value>,
    /// The copy was gone (404) and is made again: once in a run.
    again: bool,
}

impl Keeping {
    pub(super) fn runs(&self) -> bool {
        self.step != Step::Idle
    }

    pub(super) fn waits(&self) -> bool {
        self.step == Step::Waits
    }
}

/// The notes of a notebook file, as both sides are compared.
fn notes_of(book: &Notebook) -> Option<Vec<serde_json::Value>> {
    book.notes.iter().map(|n| serde_json::to_value(n).ok()).collect()
}

impl Notes {
    fn refused_with(&self) -> Option<u16> {
        self.error.as_ref().or(self.waiting.as_ref()).map(|t| t.status)
    }

    /// The button is there. Asked each frame, so what would be copied is not worked out yet.
    pub(super) fn can_keep(&self) -> bool {
        let mine = Role::parse(&self.opened_as) == Some(Role::Owner);
        // Somebody else's: also by the list that came last, and one without it says no.
        let still = || self.shelf.row(&self.id).is_some_and(|r| can_edit(&r.role));
        self.refused_with().is_some_and(|status| may_keep(status, &self.opened_as))
            && self.can_edit()
            && !self.copying.runs()
            && !self.opens_another()
            && (mine || still())
            && self.has_new_words()
    }

    fn has_new_words(&self) -> bool {
        self.dirty
            || self.ops.iter().any(|o| o.what == "restore" || o.words != Words::Saved)
            || self.editor.iter().chain(&self.box_waits).any(|e| e.typed(self.book.as_ref()))
    }

    /// The bar: [`Self::problem`], and in somebody else's notebook that this person can't change any more, what that means
    /// for the words typed here.
    pub(super) fn bar_words(&self) -> Option<String> {
        let why = self.problem()?;
        let status = self.refused_with().unwrap_or_default();
        if !matches!(status, 403 | 404) || Role::parse(&self.opened_as) != Some(Role::Editor) || !self.has_new_words() {
            return Some(why.into());
        }
        // The server refuses a change with 403 only to somebody who can still view it.
        let why = if status == 403 { VIEW_ONLY } else { why };
        Some(format!("{}. {ONLY_HERE}", why.trim_end_matches('.')))
    }

    /// The button was pressed.
    pub(super) fn copy_press(&mut self) {
        if !self.can_keep() {
            return;
        }
        let c = &mut self.copying;
        if c.token.is_empty() {
            c.token = new_id();
        }
        c.press += 1;
        (c.step, c.again) = (Step::Waits, false);
    }

    /// What was changed here and isn't in the old notebook, against what this page started from. Never against a save that
    /// was refused.
    fn to_copy(&self) -> Vec<serde_json::Value> {
        let Some(book) = &self.book else { return vec![] };
        let first = self.first_known();
        let mut copy = Notebook::default();
        for note in &book.notes {
            let was = first.as_ref().and_then(|b| b.notes.iter().find(|n| n.id == note.id));
            let new = was.is_none_or(|was| content(was) != content(note) || (was.state == State::Binned && note.state != State::Binned));
            if new {
                let mut note = note.clone();
                // They can name who deleted it.
                note.extra.retain(|k, _| !BIN_FIELDS.contains(&k.as_str()));
                copy.notes.push(note);
            }
        }
        // As the copy will be read.
        copy.to_bytes().and_then(|b| Notebook::parse(&b).ok()).and_then(|b| notes_of(&b)).unwrap_or_default()
    }

    /// The next call of the run, if it can go now.
    pub(super) fn copy_goes(&mut self) -> Option<Ask> {
        if self.copying.waits() {
            self.copy_starts();
        }
        let stage = match std::mem::take(&mut self.copying.step) {
            Step::Next(stage) => stage,
            other => {
                self.copying.step = other;
                return None;
            }
        };
        let c = &self.copying;
        let call = match &stage {
            Stage::List => Call::List,
            Stage::Create => Call::Create { name: starbase_design::save_rules::conflicted_copy(title_of(&self.name), ""), request: c.token.clone() },
            Stage::Read | Stage::ReadBack => Call::Read(c.id.clone()),
            Stage::Save(version, bytes) => Call::Save { id: c.id.clone(), version: version.clone(), bytes: bytes.clone() },
        };
        let ask = Ask { token: c.token.clone(), press: c.press, call };
        self.copying.step = Step::Out(stage);
        Some(ask)
    }

    fn copy_starts(&mut self) {
        if self.pending || self.op_out || self.composing || self.arrived.is_some() {
            return;
        }
        self.copying.step = Step::Idle;
        // What was on its way may have ended the trouble: then nothing needs a copy.
        let Some(status) = self.refused_with().filter(|s| may_keep(*s, &self.opened_as)) else { return };
        self.copying.status = status;
        if !self.settle_typed() {
            return;
        }
        self.copying.mine = self.to_copy();
        if self.copying.mine.is_empty() {
            return self.tell_trouble(NOTHING_NEW.into(), status);
        }
        self.copying.step = Step::Next(if Role::parse(&self.opened_as) == Some(Role::Owner) { self.first_stage() } else { Stage::List });
    }

    fn first_stage(&self) -> Stage {
        if self.copying.id.is_empty() { Stage::Create } else { Stage::Read }
    }

    /// Says why in the bar, where the refusal stands. If something else ended that meanwhile it isn't put there again: it
    /// would hold back a save that can go.
    fn tell_trouble(&mut self, words: String, status: u16) {
        match (&mut self.error, &mut self.waiting) {
            (Some(t), _) | (None, Some(t)) => *t = Trouble { words, status },
            (None, None) => self.said = Some(words),
        }
    }

    /// The run ends. All stays as it was, and only the next press starts another.
    fn copy_fails(&mut self, why: &str) {
        self.copying.step = Step::Idle;
        self.tell_trouble(format!("A copy couldn't be made: {why}"), self.copying.status);
    }

    /// An answer to the run. One to an earlier press is dropped.
    pub(super) fn took_copy(&mut self, got: Got) {
        if got.token != self.copying.token || got.press != self.copying.press {
            return;
        }
        let stage = match std::mem::take(&mut self.copying.step) {
            Step::Out(stage) => stage,
            other => {
                self.copying.step = other;
                return;
            }
        };
        let v: serde_json::Value = serde_json::from_slice(&got.bytes).unwrap_or_default();
        let gone = got.status == 404 && stage == Stage::Read && !self.copying.again;
        if gone {
            // In the Notebook Bin since the last press: the server makes a new one for the same request.
            let c = &mut self.copying;
            (c.again, c.step) = (true, Step::Next(Stage::Create));
            c.id.clear();
            c.sent.clear();
            return;
        }
        if !matches!(got.status, 200 | 201) {
            self.waits_for_sign_in |= needs_sign_in(got.status);
            let why = v["error"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| if no_answer(got.status) { UNREACHABLE.into() } else { format!("the server said {}.", got.status) });
            return self.copy_fails(&why);
        }
        match stage {
            Stage::List => {
                if v["state"] != "ok" || !v["rows"].is_array() {
                    return self.copy_fails(UNREACHABLE);
                }
                self.shelf.take_list(got.status, &v);
                match self.shelf.row(&self.id) {
                    Some(r) if !can_edit(&r.role) => self.tell_trouble(VIEW_ONLY.into(), 403),
                    Some(r) if r.reachable() => self.copying.step = Step::Next(self.first_stage()),
                    Some(_) => self.copy_fails(UNREACHABLE),
                    None => self.tell_trouble(NOT_YOURS_NOW.into(), 404),
                }
            }
            Stage::Create => {
                let Some(id) = v["id"].as_str().filter(|id| !id.is_empty()) else {
                    return self.copy_fails(UNREACHABLE);
                };
                let c = &mut self.copying;
                c.id = id.into();
                c.name = v["name"].as_str().unwrap_or_default().into();
                c.step = Step::Next(Stage::Read);
            }
            Stage::Save(..) => self.copying.step = Step::Next(Stage::ReadBack),
            Stage::Read | Stage::ReadBack => {
                let read = Notebook::parse(&got.bytes).ok().filter(|b| !b.newer() && !got.version.is_empty());
                let Some((mut book, there)) = read.and_then(|b| notes_of(&b).map(|n| (b, n))) else {
                    return self.copy_fails("it can't be read.");
                };
                let c = &mut self.copying;
                let Some(next) = still_to_send(&c.mine, &there, &c.sent, new_id) else {
                    c.step = Step::There(there);
                    return;
                };
                if stage == Stage::ReadBack {
                    return self.copy_fails("not everything is in it yet.");
                }
                // Remembered now: the answer to this save can be lost.
                c.sent.extend(next.sent);
                let Ok(notes) = next.notes.into_iter().map(serde_json::from_value).collect() else {
                    return self.copy_fails("it can't be written.");
                };
                book.notes = notes;
                let used: Vec<String> = book.notes.iter().flat_map(|n| n.labels.clone()).collect();
                for label in used {
                    if book.labels.len() < MAX_LABELS && !book.labels.contains(&label) {
                        book.labels.push(label);
                    }
                }
                let Some(bytes) = book.to_bytes() else { return self.copy_fails("it can't be written.") };
                c.step = Step::Next(Stage::Save(got.version, bytes));
            }
        }
    }

    /// The copy, once a read has shown that all is in it: the page opens it now. Not under a question, nor on the way out.
    pub(super) fn take_copy(&mut self) -> Option<ShelfRow> {
        if !matches!(self.copying.step, Step::There(_)) || self.confirm_close.is_some() || self.leave.is_some() || self.leave_after_save.is_some() {
            return None;
        }
        let Step::There(there) = std::mem::take(&mut self.copying.step) else { return None };
        // A letter may have come since.
        let settled = self.settle_typed();
        let mine = self.to_copy();
        if !settled || still_to_send(&mine, &there, &[], new_id).is_some() {
            self.tell_trouble(LAST_WORDS.into(), self.copying.status);
            return None;
        }
        let c = &self.copying;
        let row = ShelfRow {
            id: c.id.clone(),
            name: c.name.clone(),
            count: Some(there.iter().filter(|n| n["state"] == "active").count()),
            role: "owner".into(),
            owner: String::new(),
            shared_with: 0,
            state: "ok".into(),
        };
        let name = title_of(&row.name);
        let any = |state: &str| mine.iter().any(|n| n["state"] == state);
        let mut words = match (any("active"), any("archived"), any("binned")) {
            (true, ..) => format!("What you typed is saved as “{name}”, open now."),
            (_, true, true) => format!("What you typed is in the Archive and the Bin of “{name}”, open now."),
            (_, true, _) => format!("What you typed is in the Archive of “{name}”, open now."),
            _ => format!("What you typed is in the Bin of “{name}”, open now."),
        };
        let first = self.first_known();
        let still = |note: &str| first.as_ref().is_some_and(|b| b.notes.iter().any(|n| n.id == note && n.state != State::Binned));
        if self.ops.iter().any(|o| o.what == "bin" && still(&o.note)) {
            words += &format!(" Notes you deleted are still in “{}”.", title_of(&self.name));
        }
        let moved = |n: &Note| {
            let was = first.as_ref().and_then(|b| b.notes.iter().find(|w| w.id == n.id));
            was.is_some_and(|w| w.state != n.state && w.state != State::Binned) && n.state != State::Binned
        };
        if self.book.iter().flat_map(|b| &b.notes).any(|n| moved(n) && !mine.iter().any(|m| m["id"] == n.id.as_str())) {
            words += " Notes you only moved to or from the Archive aren't copied.";
        }
        // One that was made or restored meanwhile stays in the list.
        self.todo.retain(|t| !matches!(t, Todo::Open(_)));
        if self.shelf.row(&row.id).is_none() {
            // The list this page holds is older.
            self.shelf.rows.push(row.clone());
        }
        self.todo.push(Todo::List);
        self.said = Some(words);
        Some(row)
    }

    /// For the test hook: what the run does.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser's"))]
    pub(super) fn copy_state(&self) -> &'static str {
        match &self.copying.step {
            Step::Idle => "",
            Step::Waits => "waits",
            Step::There(_) => "there",
            Step::Next(stage) | Step::Out(stage) => match stage {
                Stage::List => "list",
                Stage::Create => "create",
                Stage::Read => "read",
                Stage::Save(..) => "save",
                Stage::ReadBack => "readback",
            },
        }
    }
}
