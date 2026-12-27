//! What one open page keeps in the browser while the server can't be reached, and what it finds there
//! from earlier visits (card 546). No egui and no browser here: the store is a [`Store`], so every rule
//! is tested natively.
//!
//! - One copy per visit: a page load writes and forgets only its own copy, plus the earlier one it was
//!   told to Send or Discard. Two tabs, or a new visit while an older copy waits, lose nothing.
//! - Nothing is ever deleted unasked: a copy goes when its words are on the server or with Discard. One
//!   that can't be read is left where it is.
//! - The bar says "kept" only when the newest words are ([`Keeping`]).
//! - A kept copy belongs to the account that typed it (card 647): the key names the account by its id
//!   (`starbase.unsent.docs//account/<id>/<file>/<visit>`), which no other account ever gets.
//! - Copies of earlier versions name a username instead (`starbase.unsent.docs/<user>/<file>/<visit>`, and
//!   the one key before that). They are never deleted for it, and offered once the file is open
//!   ([`Kept::look`]); a file that can't be opened doesn't show them ([`Kept::all`]). A username is never
//!   empty and never holds a slash, so no key is read as another person's.

use std::hash::{Hash, Hasher};

use crate::save::{UNSENT_PREFIX, Unsent, offline_words, unsent_key, unsent_words};

/// Send was pressed, but that copy is gone from the store.
pub const GONE: &str = "Already sent or discarded in another tab.";

/// How long all must be kept before the bar says so again after typing, so it doesn't change at every
/// pause (milliseconds).
const CALM_MS: f64 = 1_000.0;

/// Where copies are kept: the browser's `localStorage` ([`Browser`]).
pub trait Store {
    fn keys(&self) -> Vec<String>;
    fn get(&self, key: &str) -> Option<String>;
    /// False when refused (no room); what was there stays.
    fn set(&self, key: &str, text: &str) -> bool;
    fn remove(&self, key: &str);
}

/// The browser's own store (off the browser: empty, and refuses).
pub struct Browser;

impl Store for Browser {
    fn keys(&self) -> Vec<String> {
        crate::browser::unsent_keys()
    }
    fn get(&self, key: &str) -> Option<String> {
        crate::browser::load_unsent(key)
    }
    fn set(&self, key: &str, text: &str) -> bool {
        crate::browser::keep_unsent(key, text)
    }
    fn remove(&self, key: &str) {
        crate::browser::forget_unsent(key);
    }
}

/// Whose page this is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The account's id.
    Account(String),
    /// Sign-in is switched off on this server: there are no accounts.
    NoAccounts,
}

/// `account`, `named`: the id and the username of the person this page was loaded for, as far as the
/// server's replies said; `no_accounts`: the server said that this page is used without signing in. None:
/// not known (yet).
pub fn owner(account: Option<String>, named: bool, no_accounts: bool) -> Option<Owner> {
    match account {
        Some(id) => Some(Owner::Account(id)),
        None => (no_accounts && !named).then_some(Owner::NoAccounts),
    }
}

/// Whose copies, of which file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Whose {
    pub app: &'static str,
    pub owner: Option<Owner>,
    /// The username, for the copies of earlier versions; and where a copy goes while the account's id is
    /// not known.
    pub name: Option<String>,
    pub file: String,
}

impl Whose {
    /// What the key of every copy that is surely this account's starts with.
    fn own(&self) -> Option<String> {
        let whose = match self.owner.as_ref()? {
            Owner::Account(id) => format!("account/{id}"),
            Owner::NoAccounts => "none".to_string(),
        };
        Some(format!("{UNSENT_PREFIX}{}//{whose}/{}/", self.app, self.file))
    }

    /// The same for the copies kept under the username.
    fn named(&self) -> Option<String> {
        Some(format!("{UNSENT_PREFIX}{}/{}/{}/", self.app, self.name.as_ref()?, self.file))
    }
}

/// Whose page this is: the person it was loaded for (`page`, [`crate::page_person`]). Only where no
/// reply names one (sign-in switched off) the one `api/info` told (`me`): somebody else may have signed
/// in before that came, and must not be offered the first person's text.
pub fn person(page: Option<String>, me: Option<String>) -> Option<String> {
    page.or(me)
}

/// When a save's bytes were made. `turn` counts this page's saves, for their order: a clock can be set back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Made {
    pub turn: u64,
    /// Milliseconds since 1970, UTC.
    pub at_ms: u64,
}

impl Made {
    /// Seconds, as [`Unsent::at`].
    pub fn at(self) -> f64 {
        self.at_ms as f64 / 1000.0
    }
}

/// What a closed tab would leave in this browser.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Keeping {
    /// Everything on the page.
    All,
    /// Only what was typed up to this time (seconds).
    UpTo(f64),
    /// Nothing, or not known.
    Nothing,
}

/// One page's copies.
pub struct Kept {
    visit: String,
    turns: u64,
    /// This visit's copy in the store: its key, and the save it holds.
    own: Option<(String, Made)>,
    /// The last answer to a save was that the server can't be reached.
    offline: bool,
    /// When the bar last could not say that all is kept (ms).
    unkept_at: Option<f64>,
    looked: bool,
    /// Copies of earlier visits not offered yet, newest first.
    earlier: Vec<String>,
    offered: Option<(String, Unsent)>,
    /// Send was pressed, and it is on its way to the page; then in this page's saves.
    going: Option<(String, Unsent)>,
    sent: Option<(String, Unsent)>,
    /// This visit's copies of saves that are to become a copy beside the file: turn and key.
    aside: Vec<(u64, String)>,
}

impl Default for Kept {
    fn default() -> Self {
        Self::new(crate::browser::visit_id())
    }
}

/// The copy under `key` as it is now, whatever its age.
fn read(store: &dyn Store, key: &str) -> Option<Unsent> {
    store.get(key).and_then(|t| Unsent::parse(&t))
}

impl Kept {
    /// `visit`: random for every page load (a duplicated tab copies what the tab's own store holds).
    pub fn new(visit: String) -> Self {
        Kept {
            visit,
            turns: 0,
            own: None,
            offline: false,
            unkept_at: None,
            looked: false,
            earlier: Vec::new(),
            offered: None,
            going: None,
            sent: None,
            aside: Vec::new(),
        }
    }

    /// A save is made of what is on the page, whose words were typed by `at_ms`.
    pub fn made(&mut self, at_ms: f64) -> Made {
        self.turns += 1;
        Made { turn: self.turns, at_ms: at_ms.max(0.0) as u64 }
    }

    /// The server answered a save, or could not be reached.
    pub fn answered(&mut self, offline: bool) {
        self.offline = offline;
    }

    pub fn offline(&self) -> bool {
        self.offline
    }

    /// Keeps `u`, the save `made`, as this visit's copy. Refused: the copy before it stays. True: the words
    /// of that save are in this browser.
    pub fn keep(&mut self, store: &dyn Store, whose: Option<&Whose>, u: &Unsent, made: Made) -> bool {
        let Some(prefix) = whose.and_then(|w| w.own().or_else(|| w.named())) else { return false };
        // An older save's try has failed again while a newer one is kept already.
        if self.own.as_ref().is_some_and(|o| o.1.turn > made.turn) {
            return true;
        }
        let key = prefix + &self.visit;
        if !store.set(&key, &u.to_text()) {
            return false;
        }
        // The page went on with another file (a copy, a new `.docx`).
        if let Some((old, _)) = self.own.replace((key.clone(), made))
            && old != key
        {
            store.remove(&old);
        }
        // This copy holds what was sent from an earlier visit too: one is enough.
        self.forget_sent(store);
        true
    }

    /// The save of `turn` is on the server (or in a copy beside the file): what is kept of it, or of older
    /// ones, goes. Not of those still to become such a copy ([`Kept::put_aside`]).
    pub fn confirmed(&mut self, store: &dyn Store, turn: u64) {
        self.offline = false;
        for (_, key) in self.aside.extract_if(.., |a| a.0 == turn) {
            store.remove(&key);
        }
        if let Some((key, _)) = self.own.take_if(|o| o.1.turn <= turn) {
            store.remove(&key);
        }
        self.forget_sent(store);
        self.sent = None;
    }

    /// The copy sent from an earlier visit goes, unless its own tab has kept newer words there since.
    fn forget_sent(&self, store: &dyn Store) {
        if let Some((key, u)) = &self.sent
            && read(store, key).as_ref() == Some(u)
        {
            store.remove(key);
        }
    }

    /// The page's own words were dropped without being saved: what is kept of them is offered next time.
    pub fn let_go(&mut self) {
        self.sent = None;
        if self.own.take().is_some() {
            self.visit = crate::browser::visit_id();
        }
    }

    /// The save of `turn` is to become a copy beside the file: what is kept of it stays until that is
    /// made, and what is typed from now on is kept beside it.
    pub fn put_aside(&mut self, turn: u64) {
        self.sent = None;
        if let Some((key, _)) = self.own.take() {
            self.aside.push((turn, key));
            self.visit = crate::browser::visit_id();
        }
    }

    /// `typing`: the page holds words no save was made of yet. `aside`: older words wait to become a copy
    /// beside the file, which the kept copy doesn't hold.
    pub fn keeping(&self, typing: bool, aside: bool) -> Keeping {
        match &self.own {
            Some((_, made)) if !aside => {
                if made.turn == self.turns && !typing {
                    Keeping::All
                } else {
                    Keeping::UpTo(made.at())
                }
            }
            _ => Keeping::Nothing,
        }
    }

    /// The offline bar's words, while the server can't be reached.
    pub fn bar(&mut self, now_ms: f64, typing: bool, aside: bool, offset_min: i32) -> Option<String> {
        if !self.offline {
            self.unkept_at = None;
            return None;
        }
        let mut keeping = self.keeping(typing, aside);
        if keeping != Keeping::All {
            self.unkept_at = Some(now_ms);
        } else if self.unkept_at.is_some_and(|t| (0.0..CALM_MS).contains(&(now_ms - t))) {
            keeping = self.keeping(true, aside);
        }
        Some(offline_words(keeping, now_ms / 1000.0, offset_min))
    }

    /// Every copy this browser holds that is surely `whose` account's, newest first, for a file that can't
    /// be opened. Not those under a username, which name no account.
    /// Only read: nothing is offered, taken or forgotten.
    pub fn all(store: &dyn Store, whose: &Whose) -> Vec<Unsent> {
        let Some(prefix) = whose.own() else { return Vec::new() };
        let mut found: Vec<Unsent> = store.keys().into_iter().filter(|k| k.starts_with(&prefix)).filter_map(|k| read(store, &k)).collect();
        found.sort_by(|a, b| b.at.total_cmp(&a.at));
        found
    }

    /// The file is open: looks for copies of earlier visits, once, those under the username too.
    /// Unreadable ones stay unmentioned.
    pub fn look(&mut self, store: &dyn Store, whose: &Whose) {
        if std::mem::replace(&mut self.looked, true) {
            return;
        }
        let prefixes = [whose.own(), whose.named()];
        let ours = |k: &String| prefixes.iter().flatten().any(|p| k.starts_with(p));
        let own = self.own.as_ref().map(|o| o.0.as_str());
        let mut found: Vec<(f64, String)> = store
            .keys()
            .into_iter()
            .filter(|k| ours(k) && Some(k.as_str()) != own)
            .chain(whose.name.as_ref().map(|n| unsent_key(whose.app, n, &whose.file)))
            .filter_map(|k| Some((read(store, &k)?.at, k)))
            .collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        self.earlier = found.into_iter().map(|f| f.1).collect();
        self.offer_next(store);
    }

    fn offer_next(&mut self, store: &dyn Store) {
        self.offered = None;
        while self.offered.is_none() && !self.earlier.is_empty() {
            let key = self.earlier.remove(0);
            self.offered = read(store, &key).map(|u| (key, u));
        }
    }

    /// The question's words, while a copy is offered. Not while offline: nothing can be sent then, and
    /// the bar says so.
    pub fn question(&self, now: f64, offset_min: i32) -> Option<String> {
        let (_, u) = self.offered.as_ref().filter(|_| !self.offline)?;
        Some(unsent_words(u.at, now, offset_min))
    }

    /// Which copy the question is about: another number for every other copy, and for newer words in the same.
    pub fn about(&self) -> u64 {
        let mut h = std::hash::DefaultHasher::new();
        if let Some((key, u)) = &self.offered {
            (key, u.at.to_bits(), u.bytes.len()).hash(&mut h);
        }
        h.finish()
    }

    /// Discard: the copy offered goes, and the next one is offered.
    pub fn discard(&mut self, store: &dyn Store) {
        let Some((key, shown)) = self.offered.take() else { return };
        match read(store, &key) {
            Some(now) if now == shown => {
                store.remove(&key);
                self.offer_next(store);
            }
            // Its own tab has kept newer words there since it was shown.
            Some(newer) => self.offered = Some((key, newer)),
            None => self.offer_next(store),
        }
    }

    /// Send: the copy offered as it is in the store now, `None` when it is gone. The next one is offered.
    pub fn take(&mut self, store: &dyn Store) -> Option<Unsent> {
        let (key, _) = self.offered.take()?;
        let now = read(store, &key);
        self.going = now.clone().map(|u| (key, u));
        self.offer_next(store);
        now
    }

    /// The copy taken is on the page: it goes from the store with the next save that is confirmed.
    pub fn on_page(&mut self) {
        self.sent = self.going.take();
    }

    /// The copy taken could not be opened: offered again.
    pub fn give_back(&mut self) {
        if let Some(back) = self.going.take()
            && let Some((next, _)) = self.offered.replace(back)
        {
            self.earlier.insert(0, next);
        }
    }

    /// What the page is saving came from an earlier visit's copy.
    pub fn sending(&self) -> bool {
        self.sent.is_some()
    }

    /// The page goes on with another file: copies of the one before are offered there again.
    pub fn other_file(&mut self) {
        self.offered = None;
        self.earlier.clear();
    }

    /// Another tab changed the store. True when the copy offered is gone (sent or discarded there).
    pub fn changed(&mut self, store: &dyn Store) -> bool {
        self.own.take_if(|o| store.get(&o.0).is_none());
        let Some((key, _)) = self.offered.take() else { return false };
        self.offered = read(store, &key).map(|u| (key, u));
        let gone = self.offered.is_none();
        if gone {
            self.offer_next(store);
        }
        gone
    }
}

#[cfg(test)]
#[path = "unsent_tests.rs"]
mod tests;
