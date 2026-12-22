//! Card 424: a sign-in ended while the page was open (the sign-in box covers it, or a save waits for
//! it). What to do once somebody is signed in again, here or in another tab: the one rule for every
//! app of this page (Drive, Photos, Notes, Kanban, Sheets). `account.rs` asks the server and acts.

/// Shown on the sign-in box while it covers something not saved yet.
pub const KEPT: &str = "What isn't saved on this page is kept. Sign in again to save it.";

/// The box takes the keyboard, so it opens only after a pause this long in typing (ms): the rest of a
/// word would go into its username field.
pub const TYPING_PAUSE_MS: f64 = 1500.0;

/// Whether the sign-in box may open now; `last_key`: the last key or text the page got (ms).
pub fn box_may_open(now: f64, last_key: f64) -> bool {
    now - last_key >= TYPING_PAUSE_MS
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// Nobody yet.
    Wait,
    /// The page's own person: the box closes, the page goes on and sends what waits, without loading again.
    GoOn,
    /// Nothing here to lose: start the page again.
    Reload,
    /// Somebody else, and there is unsaved text: nothing is sent; these words say whose it is.
    Say(String),
}

/// `page`: the username the page was loaded for and their name; `now`: who is signed in (same);
/// `unsaved`: leaving the page would lose something; `kept`: the box said that what is on the page is
/// kept (it may have been sent since: a sheet connects again by itself).
pub fn next(page: Option<(&str, &str)>, now: Option<(&str, &str)>, unsaved: bool, kept: bool) -> Next {
    match (now, page) {
        (None, _) => Next::Wait,
        (Some(_), None) => Next::Reload,
        (Some(now), Some(page)) if now.0 == page.0 && (unsaved || kept) => Next::GoOn,
        (Some(_), Some(_)) if !unsaved => Next::Reload,
        (Some(now), Some(page)) => Next::Say(starbase_design::page_person::refused(now.1, Some(page.1), true)),
    }
}
