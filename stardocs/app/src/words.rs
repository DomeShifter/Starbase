//! The account's own spelling words in Docs. WordCraft keeps them in craft-proof's process-wide
//! list (`wordcraft_engine::proof`); on the web nothing saves that list, so here it is read from
//! the server's words API at start-up (`GET /api/words`), again when the page gets the focus back
//! or Settings opens, and every change ("Add to Dictionary" in the right-click menu, the Proofing
//! tab, Settings › Spelling) is sent (`POST`). It is the list Sheets, Slides and Kanban use.
//!
//! The bookkeeping is the shared [`Sync`] (one request at a time, in order); the network side is in
//! `web.rs`.

use std::cell::RefCell;
use std::collections::BTreeSet;

use starbase_spell::web::WordsError;
use starbase_spell::word_sync::{Change, said, still_there};
pub use starbase_spell::word_sync::{Op, Sync};
use wordcraft_engine::proof;

thread_local! {
    /// What the page has done so far: for Settings and for the test hook's snapshot (`words`).
    static INFO: RefCell<Info> = RefCell::new(Info::default());
}

#[derive(Clone, Debug, Default)]
pub struct Info {
    /// "pending" until the first read answered, then "ok", "signed-out" (401) or "offline".
    pub load: String,
    pub sent_add: u32,
    pub sent_remove: u32,
    pub failed: u32,
    /// Why the last request failed, in words.
    pub error: Option<String>,
    /// Someone asked for a fresh read ([`ask_read`]).
    pub read_asked: bool,
    /// A change that didn't reach the account, for the message bar ([`tell`]).
    news: Option<String>,
    /// The words here when the first read failed: a later change can't be sent, and that is said.
    unread_at: u64,
    /// Something here is not on the account yet: closing the page would lose it.
    pub unsent: bool,
    /// The words `unsent` was worked out for.
    unsent_at: Option<u64>,
}

pub fn info() -> Info {
    INFO.with(|i| i.borrow().clone())
}

pub fn update_info(f: impl FnOnce(&mut Info)) {
    INFO.with(|i| f(&mut i.borrow_mut()));
}

/// Read the account's list again (and send what could not be sent before).
pub fn ask_read() {
    update_info(|i| i.read_asked = true);
}

/// Why a word added or removed here didn't reach the account, once.
pub fn take_news() -> Option<String> {
    INFO.with(|i| i.borrow_mut().news.take())
}

/// Once a frame: says it on the message bar.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn tell(ctx: &egui::Context) {
    if let Some(news) = take_news() {
        starbase_design::ui::message_bar::say(ctx, "words", &news, None);
    }
}

/// The words in use here, lower case and sorted.
pub fn mine() -> BTreeSet<String> {
    proof::user_dictionary().into_iter().map(|w| w.to_lowercase()).collect()
}

/// Takes `word` out of WordCraft's list, however it was written there.
pub fn forget(word: &str) {
    for w in proof::user_dictionary().iter().filter(|w| w.to_lowercase() == word) {
        proof::remove_word(w);
    }
}

/// Takes over what an answer changes in the words in use here.
fn apply(change: &Change) {
    change.add.iter().for_each(|w| proof::add_word(w));
    change.remove.iter().for_each(|w| forget(w));
}

/// One round of the bookkeeping, the same in the browser and in the tests: takes the answer that
/// came in, if any, and gives the request to send now. `known` = the page knows its account's id: words
/// made while nobody was signed in belong to no account and stay on the page.
pub fn step(sync: &mut Sync, answer: Option<Result<Vec<String>, WordsError>>, known: bool) -> Option<Op> {
    let mut look = answer.is_some();
    if !known && matches!(&answer, Some(Err(e)) if e.signed_out()) {
        sync.nobody();
    }
    if let Some(answer) = answer {
        let op = sync.out().cloned();
        apply(&sync.answered(&answer, proof::dictionary_generation(), &mine()));
        update_info(|i| {
            let said_before = i.error.take();
            i.error = answer.as_ref().err().map(|e| e.message.clone());
            match (&answer, op) {
                (Ok(list), op) => {
                    i.load = "ok".into();
                    i.news = op.as_ref().and_then(|op| still_there(op, list)).or(i.news.take());
                    match op {
                        Some(Op::Add(_)) => i.sent_add += 1,
                        Some(Op::Import(l)) => i.sent_add += l.len() as u32,
                        Some(Op::Remove(_)) => i.sent_remove += 1,
                        _ => {}
                    }
                }
                (Err(e), Some(Op::Read)) if i.load != "ok" => {
                    i.load = if e.signed_out() { "signed-out" } else { "offline" }.into();
                    i.unread_at = proof::dictionary_generation();
                }
                (Err(e), op) => {
                    i.failed += 1;
                    // A read by itself is quiet, but whose dictionary this is not any more is said, once.
                    let whose = || (e.other_person() && said_before != i.error).then(|| e.message.clone());
                    i.news = op.and_then(|op| said(&op, e, sync.auto())).or_else(whose).or(i.news.take());
                }
            }
        });
    }
    // Nothing is sent while the list was never read: whoever adds a word now is told why.
    let now = proof::dictionary_generation();
    update_info(|i| {
        if i.load == "offline" && i.unread_at != now {
            i.unread_at = now;
            i.news = i.error.clone();
        }
    });
    let read = info().read_asked;
    let op = sync.next(read, proof::dictionary_generation(), mine);
    if op == Some(Op::Read) {
        update_info(|i| i.read_asked = false);
    }
    let now = proof::dictionary_generation();
    look |= op.is_some() || info().unsent_at != Some(now);
    if look {
        let unsent = sync.unsent(&mine());
        update_info(|i| (i.unsent, i.unsent_at) = (unsent, Some(now)));
    }
    op
}
