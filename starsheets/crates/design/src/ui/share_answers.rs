//! One opening of the Share window and the answers that come back to it (card 611).
//!
//! The app asks the server and hands every answer to [`ShareOpening::take`]. Nothing here talks to
//! the server, so ordinary tests can let the answers come in any order.

use serde_json::Value as Json;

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
    NotUndone(String, String),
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
    pub fn save(&self, save: &ShareEvent) -> Option<(ShareSent, Json)> {
        let mut d = self.dialog.clone()?;
        let body = save.to_body(d.public_change(), false)?;
        let public = d.extras_undo();
        let (words, undo) = d.saved();
        Some((ShareSent { no: self.no, url: self.url.clone(), name: d.name, words, undo: undo.to_body(public, true) }, body))
    }

    /// Takes one answer; what comes back is said in the message bar.
    pub fn take(&mut self, answer: ShareAnswer) -> Option<ShareSay> {
        let say = |words: String| Some(ShareSay { words, undo: None });
        match answer {
            ShareAnswer::Read(_, l) => self.read = Some(l),
            ShareAnswer::Accounts(_, a) => self.accounts = Some(a),
            ShareAnswer::Saved(_) => {
                let mut d = self.dialog.take()?;
                let public = d.extras_undo();
                let (words, undo) = d.saved();
                let words = if words.is_empty() { "Sharing saved".to_string() } else { words };
                let undo = undo.to_body(public, true).map(|body| ShareUndo { url: self.url.clone(), name: d.name, body });
                return Some(ShareSay { words, undo });
            }
            ShareAnswer::Undone(_) => return say("Sharing restored".into()),
            ShareAnswer::NotRead(_, e) | ShareAnswer::NotSaved(_, e) | ShareAnswer::NotUndone(_, e) => match self.dialog.as_mut() {
                Some(d) => d.failed(&e),
                None => return say(e),
            },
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
