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
    /// Nothing to do now: nobody is signed in yet, or a refusal came to the page's own person.
    Wait,
    /// The page's own person: the box closes, the page goes on and sends what waits, without loading again.
    GoOn,
    /// Nothing here to lose: start the page again.
    Reload,
    /// Somebody else, and there is unsaved text: nothing is sent; these words say whose it is.
    Say(String),
}

/// Why the page looks who is signed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// The sign-in box covers the page. `kept`: it said that what is on the page is kept (it may have
    /// been sent since: a sheet connects again by itself).
    Box { kept: bool },
    /// A save waits for a sign-in.
    Save,
    /// The server refused something because somebody else is signed in.
    Refusal,
}

/// Whether a reply is the server's refusal of another person's page: only when it says so, the status
/// has other uses too (a song whose tags can't be read).
pub fn says_other_person(status: u16, body: &[u8]) -> bool {
    status == starbase_design::page_person::STATUS && serde_json::from_slice::<serde_json::Value>(body).is_ok_and(|v| v["other_person"] == true)
}

/// `page`: the username the page was loaded for and their name; `now`: who is signed in (same);
/// `unsaved`: leaving the page would lose something.
pub fn next(page: Option<(&str, &str)>, now: Option<(&str, &str)>, unsaved: bool, asked: Asked) -> Next {
    let kept = matches!(asked, Asked::Box { kept: true });
    match (now, page) {
        (None, _) => Next::Wait,
        (Some(_), None) => Next::Reload,
        // She may be reading the server's message: the page stays as it is.
        (Some(now), Some(page)) if now.0 == page.0 && asked == Asked::Refusal => Next::Wait,
        (Some(now), Some(page)) if now.0 == page.0 && asked == Asked::Save => Next::GoOn,
        (Some(now), Some(page)) if now.0 == page.0 && (unsaved || kept) => Next::GoOn,
        (Some(_), Some(_)) if !unsaved => Next::Reload,
        (Some(now), Some(page)) => Next::Say(starbase_design::page_person::refused(now.1, Some(page.1), true)),
    }
}
