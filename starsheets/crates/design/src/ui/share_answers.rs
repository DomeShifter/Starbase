//! One opening of the Share window and the answers that come back to it (card 611).
//!
//! The app asks the server and hands every answer to [`ShareOpening::take`]. An answer to another
//! opening of the window fills nothing and closes nothing. What was really saved or undone is said,
//! with the item's name when it is not the one in the window. Nothing here talks to the server, so
//! ordinary tests can let the answers come in any order.

use std::collections::BTreeMap;

use serde_json::Value as Json;

use crate::saved::FOREIGN;

use super::share_dialog::{Kind, ShareDialog, ShareEvent, SharePerson};
use super::share_wire::ShareLoaded;

/// One Save as it was sent: of which opening and item, and what to say and undo once it is in.
#[derive(Clone, Debug, PartialEq)]
pub struct ShareSent {
    pub no: u64,
    pub url: String,
    pub name: String,
    /// "Shared with 1 person"; empty when there is nothing special to say.
    pub words: String,
    pub undo: Option<Json>,
}

/// What the server said. The number is the opening's that asked.
#[derive(Clone, Debug)]
pub enum ShareAnswer {
    /// Who has the item.
    Read(u64, ShareLoaded),
    /// Every account.
    Accounts(u64, Vec<SharePerson>),
    /// One of those two failed, and why.
    NotRead(u64, String),
    Saved(ShareSent),
    NotSaved(ShareSent, String),
    /// An Undo of this item went through, or not and why.
    Undone(String),
    NotUndone(ShareUndo, String),
}

/// What the message bar's Undo sends, and to which item.
#[derive(Clone, Debug, PartialEq)]
pub struct ShareUndo {
    pub url: String,
    pub name: String,
    pub body: Json,
}

/// What the app says in the message bar after an answer.
#[derive(Clone, Debug, PartialEq)]
pub struct ShareSay {
    pub words: String,
    pub undo: Option<ShareUndo>,
}

/// The Share window of one item at a time.
#[derive(Clone, Debug, Default)]
pub struct ShareOpening {
    /// Every opening (and every Try again) has its own number.
    no: u64,
    /// Where the item in the window is read and saved.
    url: String,
    pub dialog: Option<ShareDialog>,
    read: Option<ShareLoaded>,
    accounts: Option<Vec<SharePerson>>,
    /// By item: the opening whose Save was sent last. An earlier one's Undo would undo that too.
    last_save: BTreeMap<String, u64>,
}

impl ShareOpening {
    /// Opens the window on an item, still loading. `link` is what Copy link copies.
    pub fn open(&mut self, url: &str, kind: Kind, name: &str, link: &str) {
        let mut d = ShareDialog::new(kind, name);
        d.link_url = link.to_string();
        self.no += 1;
        self.url = url.to_string();
        self.dialog = Some(d);
        self.read = None;
        self.accounts = None;
    }

    /// "Try again": the same item from the start.
    pub fn again(&mut self) {
        if let Some(d) = self.dialog.take() {
            self.open(&self.url.clone(), d.kind, &d.name, &d.link_url);
        }
    }

    /// The opening's number and its item's address: what a request for it is made with.
    pub fn asked(&self) -> (u64, &str) {
        (self.no, &self.url)
    }

    /// Save was pressed: what to send, and what to hand back with the answer.
    pub fn save(&mut self, save: &ShareEvent) -> Option<(ShareSent, Json)> {
        let mut d = self.dialog.clone()?;
        let body = save.to_body(d.public_change(), false)?;
        let public = d.extras_undo();
        let (words, undo) = d.saved();
        self.last_save.insert(self.url.clone(), self.no);
        Some((ShareSent { no: self.no, url: self.url.clone(), name: d.name, words, undo: undo.to_body(public, true) }, body))
    }

    /// The window, if it is still the opening `no`.
    fn mine(&mut self, no: u64) -> Option<&mut ShareDialog> {
        self.dialog.as_mut().filter(|_| self.no == no)
    }

    /// Takes one answer; what comes back is said in the message bar.
    pub fn take(&mut self, answer: ShareAnswer) -> Option<ShareSay> {
        let say = |words: String| Some(ShareSay { words, undo: None });
        match answer {
            ShareAnswer::Read(no, l) if no == self.no => self.read = Some(l),
            ShareAnswer::Accounts(no, a) if no == self.no => self.accounts = Some(a),
            ShareAnswer::Read(..) | ShareAnswer::Accounts(..) => {}
            ShareAnswer::NotRead(no, e) => {
                if let Some(d) = self.mine(no) {
                    d.failed(&e);
                }
            }
            ShareAnswer::Saved(ShareSent { no, url, name, words, undo }) => {
                let own = self.mine(no).is_some();
                if own {
                    self.dialog = None;
                }
                let words = match (own, words.is_empty()) {
                    (true, true) => "Sharing saved".to_string(),
                    (true, false) => words,
                    (false, true) => format!("Sharing saved for \"{name}\""),
                    (false, false) => format!("Sharing saved for \"{name}\": {words}"),
                };
                let undo = undo.filter(|_| self.last_save.get(&url) == Some(&no)).map(|body| ShareUndo { url, name, body });
                return Some(ShareSay { words, undo });
            }
            ShareAnswer::NotSaved(sent, e) => match self.mine(sent.no) {
                Some(d) => d.failed(&e),
                None => return say(format!("Sharing \"{}\": {e}", sent.name)),
            },
            ShareAnswer::Undone(name) => return say(format!("Sharing restored for \"{name}\"")),
            ShareAnswer::NotUndone(undo, e) => {
                let words = format!("Sharing \"{}\": {e}", undo.name);
                // A page before the server answered: nothing was changed back, so Undo stays.
                return Some(ShareSay { words, undo: Some(undo).filter(|_| e == FOREIGN) });
            }
        }
        self.fill();
        None
    }

    /// Both answers are in: the window shows them.
    fn fill(&mut self) {
        if let Some(d) = self.dialog.as_mut()
            && !d.loaded
            && self.accounts.is_some()
            && let Some(l) = self.read.take()
        {
            d.load(l.people, self.accounts.clone().unwrap_or_default(), l.link, l.you);
            d.load_extras(l.public);
        }
    }
}

#[path = "share_answers_tests.rs"]
#[cfg(test)]
mod tests;
