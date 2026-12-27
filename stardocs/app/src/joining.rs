//! Somebody else commented while this page was being written on (card 495, slice 1b2): the server refuses
//! the page's save, the newer file is read, its comments are put into the open document
//! ([`crate::comment_merge`]), and the page is saved over that newer file. In doubt it is a "(conflicted
//! copy)", as ever. No browser and no clock here; `server.rs` fetches and saves.
//!
//! In a long document this holds the page up for a moment, so it waits for a pause in typing. Nothing
//! else waits for it: the refused save counts as on its way until then, and this browser keeps its words
//! ([`may_wait`]): a tab in the background never comes to that pause, and may be closed there.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use starbase_design::save::Reply;
use wordcraft_engine::Session;
use wordcraft_engine::doc::Document;

use crate::comment_merge::{Taken, take_in};
use crate::comments_only::{Comment, comments_in, only_comments_differ};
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
    /// Saves that may be in the file for all this page knows. Only those made on `start` matter ([`Joins::made_on`]): the server stores a save only over the very
    /// version it was made on, however late it comes.
    unsure: Vec<Unsure>,
    newer: Option<(Newer, f64)>,
    rounds: u32,
}

/// A save without a definite answer.
#[derive(Clone, PartialEq, Eq)]
struct Unsure {
    made_on: String,
    /// Its bytes in short.
    bytes: u64,
    /// It was refused, which is an answer; but the network may have sent it twice, and this was the second.
    refused: bool,
}

fn in_short(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

impl Joins {
    /// The file was read and is on the page.
    pub fn read(&mut self, version: &str, bytes: Vec<u8>) {
        self.start = Some((version.to_string(), bytes));
        self.unsure.retain(|save| save.made_on == version);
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
    pub fn heard(&mut self, save: &Save, answer: &Result<u16, String>) {
        // The server's own "done" or "no" is definite; that it is broken, or took too long, is not.
        let definite = matches!(answer, Ok(200..=299 | 400..=407 | 410..=499));
        let this = Unsure { made_on: save.base.clone(), bytes: in_short(&save.bytes), refused: *answer == Ok(409) };
        if !definite && !self.unsure.contains(&this) {
            self.unsure.push(this);
        }
    }

    /// THE RULE: the file somebody commented on is `start` or the refused save itself, whichever of them
    /// the newer file shows; when another save had no definite answer it may be that one, so it is a copy.
    ///
    /// Taken for the wrong one, what this person did to a comment since would count as undone there.
    fn made_on<'a>(&'a self, newer: &'a Newer) -> Result<&'a [u8], String> {
        let (version, start) = self.start.as_ref().ok_or("the file as it was isn't known")?;
        let (start, sent) = (start.as_slice(), newer.save.bytes.as_slice());
        let mine = in_short(sent);
        let unsure = || self.unsure.iter().filter(|save| save.made_on == *version);
        if unsure().any(|save| save.bytes != mine) {
            return Err("another save had no definite answer, and may be what they commented on".into());
        }
        match (only_comments_differ(start, &newer.bytes), only_comments_differ(sent, &newer.bytes)) {
            (true, false) => Ok(start),
            (false, true) => Ok(sent),
            (false, false) => Err("more than comments differs".into()),
            (true, true) => match shown(start, sent, &newer.bytes)? {
                Shown { certain: true, .. } | Shown { there: true, missing: false, neither: false, .. } => Ok(sent),
                // Perhaps somebody else did the same.
                Shown { there: true, .. } => Err("only part of what was done to comments here is in the file".into()),
                Shown { missing: false, .. } if unsure().any(|save| !save.refused) => {
                    Err("a save had no answer, and nothing tells whether it is in the file".into())
                }
                _ => Ok(start),
            },
        }
    }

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

    /// The save that the newer file was in the way of, while it waits.
    pub fn refused_save(&self) -> Option<&Save> {
        self.newer.as_ref().map(|(newer, _)| &newer.save)
    }

    pub fn take(&mut self) -> Option<Newer> {
        self.newer.take().map(|(newer, _)| newer)
    }

    /// Puts the comments of `newer` into the document; from then on the page's content is made on that
    /// version. `Err`: nothing has changed.
    pub fn put_in(&mut self, s: &mut Session, newer: &Newer, replying: &[u32]) -> Result<Taken, String> {
        let taken = take_in(s, self.made_on(newer)?, &newer.bytes, replying)?;
        self.read(&newer.version, newer.bytes.clone());
        self.rounds += 1;
        Ok(taken)
    }
}

/// What a file shows of what a save did to comments.
#[derive(Default)]
struct Shown {
    /// Something of it is there.
    there: bool,
    /// Something is as it was before.
    missing: bool,
    /// Something is neither: somebody else changed the same.
    neither: bool,
    /// A comment that was new in the save: it can't be there without it.
    certain: bool,
}

/// `sent` changed only comments: what `newer` shows of that.
fn shown(start: &[u8], sent: &[u8], newer: &[u8]) -> Result<Shown, String> {
    let by_number = |bytes: &[u8]| Ok::<BTreeMap<u32, Comment>, String>(comments_in(bytes)?.into_iter().map(|c| (c.number, c)).collect());
    let ours = wordcraft_engine::io::save_bytes("start.docx", &wordcraft_engine::io::open_bytes("start.docx", start)?)?;
    // A file from Word says the same words in another way than our program does.
    let (start, ours, sent, newer) = (by_number(start)?, by_number(&ours)?, by_number(sent)?, by_number(newer)?);
    let mut shown = Shown::default();
    for id in start.keys().chain(sent.keys().filter(|id| !start.contains_key(id))) {
        let there = newer.get(id);
        match (start.get(id), sent.get(id)) {
            (Some(was), Some(here)) => {
                let as_was = |c: &Comment| c.whole == was.whole || ours.get(id).is_some_and(|o| o.whole == c.whole);
                if !as_was(here) {
                    match there {
                        Some(t) if t.whole == here.whole => shown.there = true,
                        Some(t) if as_was(t) => shown.missing = true,
                        _ => shown.neither = true,
                    }
                }
                if here.resolved != was.resolved {
                    match there {
                        Some(t) if t.resolved == here.resolved => shown.there = true,
                        Some(_) => shown.missing = true,
                        None => shown.neither = true,
                    }
                }
            }
            (Some(_), None) if there.is_none() => shown.there = true,
            (None, Some(_)) if there.is_some() => shown.certain = true,
            _ => shown.missing = true,
        }
    }
    Ok(shown)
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
