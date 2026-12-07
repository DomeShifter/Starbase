//! The Notes state and its plain types (what the wall draws from): split from `app.rs` so they and the
//! wall's screen tests also build natively. The browser side (loading, saving, the address bar) is `app.rs`.

use std::{cell::RefCell, rc::Rc};

#[cfg(target_arch = "wasm32")]
use crate::home::header::Workspace;

use super::book::{Filter, Item, Note, Notebook, State, View};

pub(super) enum Response {
    Opened(Notebook, String),
    Created(String, String, Notebook, String),
    Saved(String),
    Failed(String),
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
}

/// The note open in the dialog: a copy, written back to the notebook when the dialog closes.
pub(super) struct Editor {
    pub id: String,
    pub title: String,
    pub text: String,
    /// Shown as a checklist (`items`) instead of text. A note is one or the other.
    pub list: bool,
    pub items: Vec<Item>,
    /// The "List item" field under the rows.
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
}

impl Editor {
    pub(super) fn of(note: &Note) -> Self {
        Self {
            id: note.id.clone(),
            title: note.title.clone(),
            text: note.text.clone(),
            list: note.is_list(),
            items: note.items.clone(),
            new_item: String::new(),
            pinned: note.pinned,
            colour: note.colour.clone(),
            drag: None,
            labels: note.labels.clone(),
            new_label: String::new(),
            created: Vec::new(),
            archived: note.state == State::Archived,
        }
    }
}

#[derive(Default)]
pub(super) struct LabelsUi {
    pub new: String,
    /// (name in the notebook, the name being typed)
    pub rows: Vec<(String, String)>,
}

#[derive(Default)]
pub(in crate::home) struct Notes {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) version: String,
    pub(super) writable: bool,
    /// Card 177 B4: the notebook's folder is being moved: the band shows, nothing can be changed.
    pub(super) moving: crate::moving::Watch,
    /// The file was made by a newer Starbase Notes: shown, never saved over.
    pub(super) newer: bool,
    pub(super) pending: bool,
    pub(super) dirty: bool,
    pub(super) error: Option<String>,
    pub(super) book: Option<Notebook>,
    pub(super) inbox: Rc<RefCell<Option<Response>>>,
    /// "Notes" was picked in the app switcher: waiting for the file list to choose the notebook.
    pub(super) finding: bool,
    pub(super) draft_title: String,
    pub(super) draft_text: String,
    pub(super) draft_open: bool,
    /// The Take-a-note box had keyboard focus last frame (test probe for Ctrl+Enter).
    pub(super) draft_focused: bool,
    /// "+ New > Note / Checklist" was picked: put the cursor in the box on its next frame,
    /// or the box closes again at once (it only stays open while focused or not empty).
    pub(super) draft_focus: bool,
    /// The box is taking a checklist: every line typed becomes a row.
    pub(super) draft_list: bool,
    pub(super) editor: Option<Editor>,
    /// The note deleted last, for the "Undo" line.
    pub(super) undo: Option<String>,
    /// The note whose Undo is on the message bar now.
    pub(super) undo_said: Option<String>,
    /// A delete-forever waiting for the confirm dialog's answer.
    pub(super) confirm: Option<Sure>,
    /// The "New notebook" dialog's name field, and the folder it was asked for in (else My files).
    pub(super) naming: Option<String>,
    pub(super) create_in: Option<String>,
    /// A notebook was made: Drive's file list (and the chooser) must be read again.
    pub(super) relist: bool,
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
}

impl Notes {
    pub(super) fn can_edit(&self) -> bool {
        self.writable && !self.newer && self.book.is_some() && !self.moving.on()
    }
}

/// What the confirm dialog is asking about.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Sure {
    /// Delete this binned note (its id) for good.
    Forever(String),
    /// Empty the whole bin.
    EmptyBin,
}

impl Sure {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Sure::Forever(_) => "forever",
            Sure::EmptyBin => "empty-bin",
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
