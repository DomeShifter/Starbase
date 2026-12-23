//! One tab, one file (card 458): which document of the engine belongs to the file this page saves,
//! and the ways in by which the engine would put another one on the page. Docs and Slides both keep
//! several documents open inside, but the page saves only one file: another document that became the
//! active one was saved into it.

/// Said when another presentation was made here and closed again.
pub const ONE_HERE: &str = "Only one file can be open in a tab, so the other one was closed. Your file is still open.";
/// Docs' words for the same: what makes another document there is mail merge and labels.
pub const NO_MERGE: &str = "Mail merge and labels, which make a new document, don't work in the browser yet. Your file is still open.";
/// Said when the file's own document was closed on the page.
pub const READ_AGAIN: &str = "Your file was closed here, so it is being opened again.";
/// Said when a file is dropped on the page that would open as another document.
pub const DROPPED: &str = "To open this file, add it to Drive first.";
/// Said when a dropped picture is of a kind the document can't hold.
pub const DROPPED_PICTURE: &str = "This kind of picture can't go in a document. Save it as a PNG or JPEG, then drop that here.";
// The same in the desktop programs, where a file has a window of its own.
/// [`ONE_HERE`] in a window.
pub const ONE_IN_WINDOW: &str = "Only one file can be open in a window, so the other one was closed. Your file is still open.";
/// [`NO_MERGE`] in the Docs program.
pub const NO_MERGE_HERE: &str = "Mail merge and labels, which make a new document, don't work in this program yet. Your file is still open.";
/// Said when a file is dropped on the window that is neither a document nor something that goes in one.
pub const NOT_FOR_DOCS: &str = "Docs can't open this kind of file. Open it in the program it was made with.";
/// The same for a presentation.
pub const NOT_FOR_SLIDES: &str = "Slides can't open this kind of file. Open it in the program it was made with.";
/// [`NOT_THIS_FILE`] in a window.
pub const NOT_THIS_WINDOW: &str = "it isn't the file that is open in this window";
/// The engine's answer to a save of another document.
pub const NOT_THIS_FILE: &str = "it isn't the file that is open in this tab";

/// The engine's answer to a save in another format than the file's.
pub const ANOTHER_TYPE: &str = "it isn't the kind of file that is open in this window";
/// Said when a save in the window failed and closing it was stopped once.
pub const CLOSE_AGAIN: &str = "Close again to quit without saving: your last changes will be lost.";

/// Whether two file names have the same ending, so that the bytes made for the one may be written
/// into the other. A name without an ending is like no other.
pub fn same_type(a: &str, b: &str) -> bool {
    let end = |n: &str| n.rsplit_once('.').map(|(_, e)| e.to_lowercase()).filter(|e| !e.contains(['/', '\\']));
    end(a).is_some_and(|a| Some(a) == end(b))
}

/// The document that belongs to the file, and the one on the page (the engine's own ids).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Own {
    own: Option<u64>,
    shown: Option<u64>,
    /// `own` is an empty page, not the file ([`Own::stand_in`]).
    empty: bool,
}

/// What to do about the document on the page ([`Own::look`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// It is the file's.
    Ours,
    /// It is another one: back to the file's, which is still open.
    Back(u64),
    /// It is another one, and the file's is closed (or was never put here).
    Gone,
}

impl Own {
    /// The page itself put document `id` there: it belongs to the file.
    pub fn placed(&mut self, id: u64) {
        *self = Own { own: Some(id), shown: Some(id), empty: false };
    }

    /// The page put document `id` there while there is no file on it (before the first read, or when
    /// that could not be opened): it stays, and is never saved.
    pub fn stand_in(&mut self, id: u64) {
        *self = Own { own: Some(id), shown: Some(id), empty: true };
    }

    /// `shown` is on the page now (`None`: no document at all).
    pub fn look(&mut self, shown: Option<u64>, is_open: impl Fn(u64) -> bool) -> Turn {
        self.shown = shown;
        match self.own {
            Some(own) if shown == Some(own) => Turn::Ours,
            Some(own) if is_open(own) => Turn::Back(own),
            _ => Turn::Gone,
        }
    }

    /// Whether the page put an empty document there instead of the file ([`Own::stand_in`]).
    pub fn is_empty(&self) -> bool {
        self.empty
    }

    /// Whether what is on the page may be saved into the file. Not known is no.
    pub fn may_save(&self) -> bool {
        !self.empty && self.own.is_some() && self.own == self.shown
    }
}

/// A key that would open another document in the engine; the page does its own instead.
#[cfg(feature = "egui")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Door {
    /// Ctrl+O, Ctrl+F12, Ctrl+Alt+F2.
    Open,
    /// Ctrl+N.
    New,
    /// Alt+Q, Word's command search (not on a Mac, where it types a letter).
    Search,
}

#[cfg(feature = "egui")]
fn door(key: egui::Key, m: egui::Modifiers, mac: bool) -> Option<Door> {
    use egui::Key;
    let ctrl = m.command || m.ctrl;
    match key {
        Key::O | Key::F12 if ctrl && !m.alt && !m.shift => Some(Door::Open),
        Key::F2 if ctrl && m.alt && !m.shift => Some(Door::Open),
        Key::N if ctrl && !m.alt && !m.shift => Some(Door::New),
        Key::Q if m.alt && !ctrl && !m.shift && !mac => Some(Door::Search),
        _ => None,
    }
}

/// Takes Ctrl+W and Ctrl+F4 out of `events`: the engine would close the document and leave an empty
/// window. True when one was pressed. A key held down counts once: closing asks about work that could
/// not be saved, and the repeat would answer.
#[cfg(feature = "egui")]
pub fn take_close(events: &mut Vec<egui::Event>) -> bool {
    let mut hit = false;
    events.retain(|e| match e {
        egui::Event::Key { key: egui::Key::W | egui::Key::F4, pressed, repeat, modifiers: m, .. } if (m.command || m.ctrl) && !m.alt && !m.shift => {
            hit |= *pressed && !*repeat;
            false
        }
        _ => true,
    });
    hit
}

/// Takes those keys out of `events`, before the engine reads them. The newest press is the answer (a
/// key held down counts once).
#[cfg(feature = "egui")]
pub fn take_doors(events: &mut Vec<egui::Event>, mac: bool) -> Option<Door> {
    let mut hit = None;
    let mut letter = false;
    events.retain(|e| match e {
        egui::Event::Key { key, pressed, repeat, modifiers, .. } => match door(*key, *modifiers, mac) {
            Some(d) => {
                if *pressed && !*repeat {
                    hit = Some(d);
                }
                letter |= *pressed && d == Door::Search;
                false
            }
            None => true,
        },
        // Some systems send Alt+Q's letter as text after the key.
        egui::Event::Text(t) if letter && t.eq_ignore_ascii_case("q") => {
            letter = false;
            false
        }
        _ => true,
    });
    hit
}

#[cfg(test)]
#[path = "own_doc_tests.rs"]
mod tests;
