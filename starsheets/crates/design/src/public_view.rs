//! Card 355 S3c: what a signed-out visitor's public-link viewer knows, apart from drawing. The three
//! apps (Docs, Slides, Sheets) start in this mode from `?view=public#pl=<token>` and share this one
//! state machine, so the wording and the "link gone" behaviour are the same everywhere.
//!
//! The viewer reads only two server answers: `GET /api/public/T/meta` (`{"name", "app", "download"}`,
//! parsed by [`Meta::parse`]) and `GET /api/public/T/content` (the bytes the app draws). It asks
//! `meta` again every [`RECHECK_SECS`] and when the tab becomes visible again ([`PublicView::recheck_due`]):
//! a turned-off, expired or password-protected link replaces the document with a message and DROPS
//! the document, so turning a link off ends open tabs within a minute.
//!
//! This slice reads only the meta reply: no file bytes pass through this module except the opaque
//! document handle the app gives to [`PublicView::content_reply`].

use serde_json::Value;

/// How often an open viewer asks `meta` again (seconds).
pub const RECHECK_SECS: f64 = 60.0;

/// The words of the "link is gone" pages (the house status page: heading + one line).
pub const OFF_HEADING: &str = "This link was turned off";
pub const EXPIRED_HEADING: &str = "This link has expired";
pub const PASSWORD_HEADING: &str = "Open the link again to type the password";
pub const BROKEN_HEADING: &str = "This link can't be opened";
pub const TOO_BIG_HEADING: &str = "This file is too big to show here";

/// What `meta` says about the shared file. Nothing else is known to the viewer: no file id, folder,
/// owner, size or dates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meta {
    pub name: String,
    /// "sheets", "docs" or "slides".
    pub app: String,
    /// False = View only: the header shows the badge, never a Download button.
    pub download: bool,
}

impl Meta {
    /// Reads the reply body. Needs a JSON object with a text `name` and `app`; `download` is true
    /// only when it is the JSON `true` (a missing or odd value means View only, the safe side).
    /// Unknown keys are ignored. Anything else is an error.
    pub fn parse(body: &str) -> Result<Meta, String> {
        let _ = (body, Value::Null);
        Err("not built yet".to_string())
    }
}

/// Why a link shows a message instead of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gone {
    /// 404: turned off, or the file moved or was deleted.
    Off,
    /// 410.
    Expired,
    /// 401: the unlock has run out; the visitor opens the link again.
    Password,
    /// The first answer made no sense.
    Broken,
}

impl Gone {
    pub fn heading(self) -> &'static str {
        match self {
            Gone::Off => OFF_HEADING,
            Gone::Expired => EXPIRED_HEADING,
            Gone::Password => PASSWORD_HEADING,
            Gone::Broken => BROKEN_HEADING,
        }
    }

    /// The one line under the heading.
    pub fn line(self) -> &'static str {
        match self {
            Gone::Off | Gone::Expired => "Ask the person who shared it for a new link.",
            Gone::Password => "The password you typed is no longer valid.",
            Gone::Broken => "Check the address, or ask the person who shared it.",
        }
    }
}

/// Where the viewer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Loading,
    Shown,
    Gone(Gone),
    /// 413: the file is too big to draw (Download stays if the link allows it).
    TooBig,
}

/// The viewer's whole state; `D` is the app's document (a Docs doc, a deck, a workbook).
pub struct PublicView<D> {
    state: State,
    meta: Option<Meta>,
    doc: Option<D>,
    last_check: Option<f64>,
}

impl<D> Default for PublicView<D> {
    fn default() -> Self {
        PublicView { state: State::Loading, meta: None, doc: None, last_check: None }
    }
}

impl<D> PublicView<D> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn meta(&self) -> Option<&Meta> {
        self.meta.as_ref()
    }

    /// The document, while it may be shown.
    pub fn doc(&self) -> Option<&D> {
        self.doc.as_ref()
    }

    pub fn doc_mut(&mut self) -> Option<&mut D> {
        self.doc.as_mut()
    }

    /// The answer to `GET /api/public/T/meta` (HTTP `status`, body text), at time `now` in seconds.
    pub fn meta_reply(&mut self, _status: u16, _body: &str, _now: f64) {}

    /// The answer to `GET /api/public/T/content`.
    pub fn content_reply(&mut self, _status: u16, _doc: Option<D>) {}

    /// True when `meta` should be asked again: [`RECHECK_SECS`] since the last answer, or the tab
    /// just became visible. Never once the link is gone (the visitor reopens it).
    pub fn recheck_due(&self, _now: f64, _became_visible: bool) -> bool {
        false
    }
}

#[cfg(test)]
#[path = "public_view_tests.rs"]
mod tests;
