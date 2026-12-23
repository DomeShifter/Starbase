//! One document's saves and what is on the page, without the browser, so the rules are tested on
//! the desktop (card 418). What Slides decides the same way is in `starbase_design::save_rules`
//! (card 349), and the queue both use in `starbase_design::save_queue`.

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
    /// Waiting can't help: the unsent changes are offered again.
    OfferAgain,
}

/// Send was pressed: see [`may_send_unsent`].
pub fn send_step(page: Page, typing: bool, saves: &Saves) -> SendStep {
    if may_send_unsent(page, typing, saves.unsaved()) {
        return SendStep::Now;
    }
    let refused = page == Page::Live && !typing && saves.refused();
    if refused || page == Page::NotOpened { SendStep::OfferAgain } else { SendStep::Wait }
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
