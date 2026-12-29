//! One document's saves and what is on the page, without the browser, so the rules are tested on
//! the desktop (card 418). What Slides decides the same way is in `starbase_design::save_rules`
//! (card 349), and the queue both use in `starbase_design::save_queue`.

use starbase_design::ui::not_open::Why;

pub use starbase_design::save_queue::{Answer, Saves};
pub use starbase_design::save_rules::{Copied, Page, Save, Step, copied, next_step, typed_too_early};

/// Whether the unsent changes of an earlier visit may take the page now, after Send: they go over
/// their own version, so nothing else may be unsaved or on its way.
pub fn may_send_unsent(page: Page, typing: bool, unsaved: bool) -> bool {
    page == Page::Live && !typing && !unsaved
}

/// What becomes of Send ([`send_step`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendStep {
    Now,
    Wait,
    /// Something is half typed, which only its person can finish: they are told ([`half_typed`]).
    HalfTyped,
    /// Waiting can't help: the unsent changes are offered again.
    OfferAgain,
}

/// Send was pressed: see [`may_send_unsent`].
/// `half`: a reply or another box is half typed.
pub fn send_step(page: Page, typing: bool, half: bool, saves: &Saves) -> SendStep {
    if half && page == Page::Live {
        return SendStep::HalfTyped;
    }
    if may_send_unsent(page, typing, saves.unsaved()) {
        return SendStep::Now;
    }
    let refused = page == Page::Live && !typing && saves.refused();
    if refused || page == Page::NotOpened { SendStep::OfferAgain } else { SendStep::Wait }
}

/// What the person reads when Send waits for `what` ([`SendStep::HalfTyped`]).
pub fn half_typed(what: &str) -> String {
    format!("Not sent: you are still writing {what}. Finish or cancel it, then choose Send again.")
}

/// Card 647: the document the address names, as long as it has never been on the page. A page says why in
/// place of the empty sheet of paper. One that was on the page and is refused later is not this case.
#[derive(Default)]
pub struct Absent {
    why: Option<Why>,
    opened: bool,
}

impl Absent {
    /// `named`: the address names a document. One that was started here is on the page from the start.
    pub fn new(named: bool) -> Absent {
        Absent { why: None, opened: !named }
    }

    /// It could not be read, or not opened.
    pub fn failed(&mut self, why: Why) {
        if !self.opened {
            self.why = Some(why);
        }
    }

    pub fn never_opened(&self) -> bool {
        !self.opened
    }

    /// Its bytes came: what was said of the last try is over.
    pub fn came(&mut self) {
        self.why = None;
    }

    /// It is on the page.
    pub fn opened(&mut self) {
        *self = Absent { why: None, opened: true };
    }

    /// Why it isn't there, and whether it is asked for again by itself. `asking`: a question about it
    /// (its password) is on the page.
    pub fn shown(&self, page: Page, asking: bool) -> Option<(&Why, bool)> {
        let why = self.why.as_ref().filter(|_| !asking)?;
        match page {
            Page::NotOpened => Some((why, false)),
            Page::Returning { .. } => Some((why, true)),
            Page::Live | Page::Older { .. } => None,
        }
    }
}

/// Its bytes came and did not open: `why` is what the opening said.
pub fn not_opened(why: &str) -> Why {
    match why {
        crate::opening::DAMAGED => Why::Damaged,
        crate::opening::LOCKED => Why::Said("It needs its password. Reload the page to type it.".into()),
        why => Why::Said(format!("The file came, but it can't be read ({why}).")),
    }
}

/// Why nothing can be downloaded now: a download is what is on the page, and there is nothing real
/// on it. `version_shown`: the older version that was picked has arrived and opened.
pub fn no_download(page: Page, version_shown: bool) -> Option<&'static str> {
    match page {
        Page::Live => None,
        Page::Older { .. } if version_shown => None,
        _ => Some("This document isn't open, so it can't be downloaded from here"),
    }
}

#[cfg(test)]
#[path = "saves_tests.rs"]
mod tests;
