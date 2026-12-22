//! Card 424: a sign-in ended while the page was open (the sign-in box covers it, or a save waits for
//! it). What to do once somebody is signed in again, here or in another tab: the one rule for every
//! app of this page (Drive, Photos, Notes, Kanban, Sheets). `account.rs` asks the server and acts.

/// Shown on the sign-in box while it covers something not saved yet.
pub const KEPT: &str = "What isn't saved on this page is kept. Sign in again to save it.";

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
/// `unsaved`: leaving the page would lose something.
pub fn next(page: Option<(&str, &str)>, now: Option<(&str, &str)>, unsaved: bool) -> Next {
    match (now, page) {
        (None, _) => Next::Wait,
        (Some(_), None) => Next::Reload,
        (Some(_), Some(_)) if !unsaved => Next::Reload,
        (Some(now), Some(page)) if now.0 == page.0 => Next::GoOn,
        (Some(now), Some(page)) => Next::Say(starbase_design::page_person::refused(now.1, Some(page.1), true)),
    }
}
