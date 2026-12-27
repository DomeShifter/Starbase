//! Somebody else commented while this page was being written on (card 495, slice 1b2): the server refuses
//! the page's save, the newer file is read, its comments are put into the open document
//! ([`crate::comment_merge`]), and the page is saved over that newer file. In doubt it is a "(conflicted
//! copy)", as ever. No browser and no clock here; `server.rs` fetches and saves.
//!
//! In a long document this holds the page up for a moment, so it waits for a pause in typing. Nothing
//! else waits for it: the refused save counts as on its way until then, and this browser keeps its words
//! ([`may_wait`]): a tab in the background never comes to that pause, and may be closed there.

use starbase_design::save::Reply;
use wordcraft_engine::Session;
use wordcraft_engine::doc::Document;

use crate::comment_merge::{Taken, take_in};
use crate::comments_only::only_comments_differ;
use crate::saves::{Answer, Page, Save};

/// Nothing typed, clicked or scrolled for so long (seconds) is a pause.
const PAUSE: f64 = 1.0;
/// Somebody who doesn't pause waits no longer than this for the comments (seconds).
const LONGEST: f64 = 10.0;
/// So many times in a row the file may have changed again before the page's own save is in; then a copy.
/// Many: more comments come while the first ones wait for a pause, and a whole class may be reading.
const ROUNDS: u32 = 20;

/// The newer file, and the save it was in the way of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Newer {
    pub save: Save,
    pub version: String,
    pub folder: String,
    pub bytes: Vec<u8>,
}

/// What to do with a save that was refused because the file had changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Read the newer file: perhaps only comments differ.
    Read,
    /// Another version is on the page: kept, and tried again when the document is back.
    Later,
    /// As ever: a "(conflicted copy)".
    Copy,
}

/// What to do in this frame about a newer file that came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Nothing,
    /// Not now: they are typing.
    Wait,
    /// The document isn't on the page any more, or may not be changed: the save is kept and tried again.
    GiveBack,
    PutIn,
}

/// Whether a save may wait on the page for its turn. `kept`: this browser holds its words too.
/// `hidden`: the page draws nothing, so nobody goes on with it until it is shown again.
pub fn may_wait(kept: bool, hidden: bool) -> bool {
    kept || !hidden
}

/// The version of the newer file that came. `other`: the server answered somebody else than this page's
/// person, and says so. `Err`: not to be used; the save is tried again.
pub fn version_of(etag: Option<String>, other: Option<String>) -> Result<String, String> {
    match (other, etag) {
        (Some(why), _) => Err(why),
        (None, Some(version)) if !version.is_empty() => Ok(version),
        (None, _) => Err("the server didn't say which version of the file it is".into()),
    }
}

/// What becomes of the refused save once the comments are on the page. `bytes`: the page as it is now.
pub fn joined(bytes: &Result<Vec<u8>, String>) -> Answer {
    match bytes {
        Ok(_) => Answer::Joined,
        // It and the one that waits are still the only ones with her words.
        Err(why) => Answer::TryAgain(Reply::Failed(why.clone())),
    }
}

/// What the person is doing, times in seconds.
#[derive(Clone, Copy, Debug, Default)]
pub struct Hands {
    pub last_work: f64,
    /// A mouse button is down, or a word is being composed: never then.
    pub busy: bool,
}

#[derive(Default)]
pub struct Joins {
    /// The file as this page last read or stored it: its version and bytes.
    start: Option<(String, Vec<u8>)>,
    newer: Option<(Newer, f64)>,
    rounds: u32,
}

impl Joins {
    /// The file was read and is on the page.
    pub fn read(&mut self, version: &str, bytes: Vec<u8>) {
        self.start = Some((version.to_string(), bytes));
    }

    /// A save of this page is the file now.
    pub fn stored(&mut self, version: &str, bytes: Vec<u8>) {
        self.read(version, bytes);
        self.rounds = 0;
    }

    /// What the file holds now isn't known: the next refused save becomes a copy.
    pub fn forget(&mut self) {
        self.start = None;
    }

    /// The server's answer to `save`, or that none came.
    pub fn heard(&mut self, _save: &Save, _answer: &Result<u16, String>) {}

    /// `save` was refused: the file has changed.
    pub fn refused(&self, save: &Save, page: Page) -> Refused {
        // Compared with another file than the one it was made on, somebody's words could be overwritten.
        let known = self.start.as_ref().is_some_and(|(version, _)| !version.is_empty() && *version == save.base);
        match page {
            Page::Live if known && self.rounds < ROUNDS => Refused::Read,
            Page::Older { restored: false } | Page::Returning { restored: false } if known => Refused::Later,
            _ => Refused::Copy,
        }
    }

    pub fn came(&mut self, newer: Newer, now: f64) {
        self.newer = Some((newer, now));
    }

    /// `may`: the document may be changed, and no Restore is on its way.
    pub fn turn(&self, page: Page, may: bool, hands: Hands, now: f64) -> Turn {
        let Some((_, since)) = &self.newer else { return Turn::Nothing };
        if page != Page::Live || !may {
            Turn::GiveBack
        } else if !hands.busy && (now - hands.last_work >= PAUSE || now - since >= LONGEST) {
            Turn::PutIn
        } else {
            Turn::Wait
        }
    }

    /// A newer file came and isn't on the page yet.
    pub fn waiting(&self) -> bool {
        self.newer.is_some()
    }

    pub fn take(&mut self) -> Option<Newer> {
        self.newer.take().map(|(newer, _)| newer)
    }

    /// Puts the comments of `newer` into the document; from then on the page's content is made on that
    /// version. `Err`: nothing has changed.
    pub fn put_in(&mut self, s: &mut Session, newer: &Newer, replying: &[u32]) -> Result<Taken, String> {
        let (_, start) = self.start.as_ref().ok_or("the file as it was isn't known")?;
        // The answer to this very save was lost, and then somebody commented on it. Only when the file has
        // more than other comments: else the save was refused for certain, and counting it as the file would
        // let a comment reworded there go over the same one reworded here.
        let got_there = !only_comments_differ(start, &newer.bytes);
        let made_on = if got_there { &newer.save.bytes } else { start };
        let taken = take_in(s, made_on, &newer.bytes, replying)?;
        self.read(&newer.version, newer.bytes.clone());
        self.rounds += 1;
        Ok(taken)
    }
}

/// The page's document as File > Save writes it, but without posting what is still being typed in a reply
/// box.
pub fn page_bytes(s: &mut Session, name: &str) -> Result<Vec<u8>, String> {
    s.stamp_save();
    let opts = wordcraft_engine::cmd::file::export_options(s, &serde_json::json!({}));
    wordcraft_engine::io::save_bytes_with(name, &s.doc, s.password.as_ref().map(wordcraft_engine::Password::as_str), &opts)
}

/// What the title row says of comments that came in and can't be seen on the text. `doc`: with them in it.
pub fn words(taken: &Taken, doc: &Document) -> Option<String> {
    let whose = |author: &str| match starbase_design::people::author_parts(author).0 {
        "" => "A comment".to_string(),
        name => format!("{name}'s comment"),
    };
    let author = |id: &u32| doc.comments.get(id).map_or("", |c| c.author.as_str());
    let no_place = match taken.no_place.as_slice() {
        [] => None,
        [one] => Some(format!("{}: its place in the text couldn't be found. It stays in the Comments panel.", whose(author(one)))),
        more => Some(format!("{} comments: their places in the text couldn't be found. They stay in the Comments panel.", more.len())),
    };
    let back = taken.gone.iter().all(|g| g.comes_back);
    let gone = match taken.gone.as_slice() {
        [] => None,
        [one] => Some(format!("{} went with the text you deleted.{}", whose(&one.author), if back { " Undo brings both back." } else { "" })),
        more => Some(format!("{} comments went with the text you deleted.{}", more.len(), if back { " Undo brings them back." } else { "" })),
    };
    let lines: Vec<String> = gone.into_iter().chain(no_place).collect();
    (!lines.is_empty()).then(|| lines.join(" "))
}

#[cfg(test)]
#[path = "joining_tests.rs"]
mod tests;
