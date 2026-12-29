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

use crate::reconnect::{load_retry_secs, retryable, spread};

/// How often an open viewer asks `meta` again (seconds).
pub const RECHECK_SECS: f64 = 60.0;

/// The words of the "link is gone" pages (the house status page: heading + one line).
pub const OFF_HEADING: &str = "This link was turned off";
pub const EXPIRED_HEADING: &str = "This link has expired";
pub const PASSWORD_HEADING: &str = "Open the link again to type the password";
pub const BROKEN_HEADING: &str = "This link can't be opened";
pub const TOO_BIG_HEADING: &str = "This file is too big to show here";
/// In place of "Opening…" when the server has not answered twice: it is starting or busy, the link may be fine.
pub const NOT_NOW: &str = "This can't be shown right now. Trying again.";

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
        let v: Value = serde_json::from_str(body).map_err(|_| "The link's answer was not understood".to_string())?;
        let text = |key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
        let name = text("name").ok_or_else(|| "The link's answer has no name".to_string())?;
        let app = text("app").ok_or_else(|| "The link's answer has no app".to_string())?;
        Ok(Meta { name, app, download: v.get("download").and_then(Value::as_bool) == Some(true) })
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
    /// The server gave no answer yet (it is starting or busy): it is asked again at `next`, a wait that grows with the
    /// `failures`. `next` is set at the first [`PublicView::recheck_due`] after the failure.
    waiting: bool,
    failures: u32,
    next: Option<f64>,
}

impl<D> Default for PublicView<D> {
    fn default() -> Self {
        PublicView { state: State::Loading, meta: None, doc: None, last_check: None, waiting: false, failures: 0, next: None }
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
    pub fn meta_reply(&mut self, status: u16, body: &str, now: f64) {
        self.last_check = Some(now);
        match status {
            200 => match Meta::parse(body) {
                Ok(m) => self.meta = Some(m),
                Err(_) => self.unclear(),
            },
            _ => self.content_status(status),
        }
    }

    /// The answer to `GET /api/public/T/content`: `doc` is the opened document when `status` is 200.
    pub fn content_reply(&mut self, status: u16, doc: Option<D>) {
        match (status, doc) {
            (200, Some(d)) => {
                if !matches!(self.state, State::Gone(_)) {
                    self.doc = Some(d);
                    self.state = State::Shown;
                }
            }
            (200, None) => self.unclear(),
            (s, _) => self.content_status(s),
        }
    }

    /// True when `meta` should be asked again: [`RECHECK_SECS`] since the last answer, or the tab
    /// just became visible. Never once the link is gone (the visitor reopens it). While the server gives no answer to
    /// the first questions: after each wait.
    pub fn recheck_due(&mut self, now: f64, became_visible: bool) -> bool {
        if matches!(self.state, State::Gone(_)) {
            return false;
        }
        if self.waiting {
            let at = self.next.unwrap_or_else(|| now + spread(load_retry_secs(self.failures)));
            self.next = Some(at);
            self.waiting = now < at && !became_visible;
            return !self.waiting;
        }
        match self.last_check {
            None => true,
            Some(t) => became_visible || now - t >= RECHECK_SECS,
        }
    }

    /// True when `content` may be asked: the link is good, the file is not here yet and no wait is running.
    pub fn content_due(&self) -> bool {
        self.state == State::Loading && self.meta.is_some() && !self.waiting
    }

    /// The words while the file is not here yet: `usual`, or [`NOT_NOW`] from the second failure on.
    pub fn opening<'a>(&self, usual: &'a str) -> &'a str {
        if self.failures >= 2 { NOT_NOW } else { usual }
    }

    /// In how many seconds the page must look again whether something is due: `usual`, or sooner when a wait ends sooner.
    pub fn wake_in(&self, now: f64, usual: f64) -> f64 {
        self.next.filter(|_| self.waiting).map_or(usual, |at| (at - now).clamp(0.05, usual))
    }

    /// No answer from the server: asked again after a wait, one for `meta` and `content` together.
    fn no_answer(&mut self) {
        if !self.waiting {
            self.waiting = true;
            self.failures += 1;
            self.next = None;
        }
    }

    /// A failed or odd answer: a viewer that has not shown anything yet gives up; one that is
    /// already showing keeps the document (a network blip must not blank a page).
    fn unclear(&mut self) {
        if self.state == State::Loading {
            self.state = State::Gone(Gone::Broken);
        }
    }

    /// A status from either route: the three "gone" ones drop the document at once.
    fn content_status(&mut self, status: u16) {
        match status {
            404 => self.go(Gone::Off),
            410 => self.go(Gone::Expired),
            401 => self.go(Gone::Password),
            413 => {
                self.doc = None;
                self.state = State::TooBig;
            }
            // Status 0 stands for no answer at all.
            s if (s == 0 || retryable(&Ok(s))) && (self.state == State::Loading || self.meta.is_none()) => self.no_answer(),
            _ => self.unclear(),
        }
    }

    fn go(&mut self, why: Gone) {
        self.doc = None;
        (self.waiting, self.next) = (false, None);
        self.state = State::Gone(why);
    }
}

#[cfg(test)]
#[path = "public_view_tests.rs"]
mod tests;
