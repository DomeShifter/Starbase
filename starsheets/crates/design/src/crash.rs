//! Card 403: a crashed page says so. When an app stops for good it can no longer draw anything, so
//! the message is plain page elements over the whole page: two short sentences and Reload.
//!
//! Only a real crash counts, never time passing: a slow page, a sleeping computer and a hidden tab
//! all look the same to a clock, so nothing here measures how long the app has been quiet.

/// What the page says.
pub const MESSAGE: &str = "";
/// The one button.
pub const RELOAD: &str = "";

/// What one look at the app found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// eframe's panic hook ran: from then on it never calls the app again.
    pub panicked: bool,
    /// The browser reported an error on this page since the last look.
    pub error: bool,
    /// Whether the app takes events (`None` = it has not started yet, or cannot be asked).
    pub answers: Option<bool>,
}

/// Decides when the message appears: at the first look that finds a crash, and only once.
#[derive(Debug, Default)]
pub struct Watch {
    shown: bool,
}

impl Watch {
    /// Whether to show the message now.
    pub fn look(&mut self, _seen: Look) -> bool {
        self.shown
    }
}

/// The message as page elements, in the house colours.
pub fn html(_dark: bool) -> String {
    String::new()
}
