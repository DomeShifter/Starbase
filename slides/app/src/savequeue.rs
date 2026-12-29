//! What a presentation decides around its saves, without the browser, so it is tested on the desktop
//! (cards 329 and 417). What Docs decides the same way is in `starbase_design::save_rules`, and the
//! queue both use in `starbase_design::save_queue` (card 349).

pub use starbase_design::save_queue::{Answer, Saves};
pub use starbase_design::save_rules::{Copied, Next, Page, Save, Step, copied, next_step, typed_too_early};

use starbase_design::browser_file::FOREIGN;
use starbase_design::save_rules::{self, Who};

/// A presentation's saves: a failed one is tried again every 15 seconds.
pub fn saves() -> Saves {
    Saves::with_waits(&[15.0])
}

/// What closing or opening Version history asks of the page ([`back_to_file`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    Nothing,
    /// The file is on the page: someone's newer version of it may be shown.
    ReadQuietly,
    Back(Page),
}

pub fn back_to_file(page: Page, unsaved: bool) -> Go {
    match page {
        Page::Live if unsaved => Go::Nothing,
        Page::Live => Go::ReadQuietly,
        Page::Older { restored } => Go::Back(Page::Returning { restored }),
        Page::Returning { .. } | Page::NotOpened => Go::Nothing,
    }
}

/// [`save_rules::next`] for a presentation, which has no first save of another kind of file and nobody
/// who may only comment. Slides has no "Offline" yet: it says so in its own words, as a failed save.
pub fn next(answer: Result<u16, String>, why: &str, restoring: bool) -> Next {
    let answered = answer.is_ok();
    match save_rules::next(answer, why, Who { restoring, ..Who::default() }) {
        Next::Offline(why) if answered => Next::TryAgain(format!("Not saved ({why})")),
        Next::Offline(why) if why == FOREIGN => Next::TryAgain(format!("Not saved: {why}")),
        Next::Offline(why) => Next::TryAgain(format!("Not saved: couldn't reach the server ({why})")),
        next => next,
    }
}

/// Whether the page's content may be handed over to save now. If not, it stays unsaved on the page:
/// during a folder move (`moving`) it is saved when the move ends.
pub fn may_save(page: Page, view_only: bool, moving: bool) -> bool {
    page == Page::Live && !view_only && !moving
}

/// Whether a file that was just read may go on the page. `first`: nothing was opened yet;
/// `same_base`: the page's version is still the one it had when the read began.
pub fn may_show(page: Page, first: bool, same_base: bool, unsaved: bool) -> bool {
    match page {
        _ if first => true,
        Page::Live => same_base && !unsaved,
        Page::Older { .. } | Page::NotOpened => false,
        Page::Returning { .. } => true,
    }
}
