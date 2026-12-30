//! "New versions" at the end of Settings > Appearance, for the server's owner (card 713): which Starbase this
//! server has, whether it asks GitHub for a newer one, and what the last answer was. The server asks, never
//! this page (server `updatecheck.rs`). Declared from main.rs (`account_updates`), so its tests need no browser.

use egui::{RichText, Ui};
use serde_json::Value as Json;

use crate::busyrule::Answer as A;
use crate::house;
use starbase_design::ui::version_client::{comment_when_at, local, now};

pub(crate) const TITLE: &str = "New versions";
pub(crate) const SWITCH: &str = "Tell me about new versions";
pub(crate) const LOOK: &str = "Look now";
pub(crate) const PAGE: &str = "What's new and how to update";
pub(crate) const UNREADABLE: &str = "The setting for new versions can't be read. Starbase asks nothing until it can.";
pub(crate) const ASKING: &str = "Asking GitHub…";
pub(crate) const LOST: &str = "Starbase couldn't be reached. Try again.";
pub(crate) const ASKS: &str = "Starbase asks GitHub once a day. GitHub sees this server's internet address, and nothing about your files.";

/// An answer older than this is told as what it was: a server that asks every day has a newer one.
const OLD: i64 = 2 * 86_400;
/// How often the page looks whether the server has its answer from GitHub.
const POLL: f64 = 2.0;
/// So many failed reads in a row, a minute of them, and the page stops asking.
pub(crate) const MOST_FAILED: u32 = 30;

/// What is on its way to the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Switch(bool),
    Look,
}

/// An answer from the server.
pub(crate) enum Reply {
    /// The state, and `changes` as it was when it was asked for.
    State(u64, Json),
    /// The state couldn't be read (the same number).
    StateFailed(u64),
    /// 403: this person is no longer an owner (the same number).
    NotOwner(u64),
    /// The state after a switch or Look now.
    Sent(Json),
    SendFailed(String),
}

impl Reply {
    /// None of them ends the window's "busy": this section has a `sending` of its own.
    pub(crate) fn answer(&self) -> A {
        A::Updates
    }
}

#[derive(Default)]
pub(crate) struct Updates {
    /// The server's last answer. None draws nothing: not read yet, or a server without this.
    pub(crate) state: Option<Json>,
    pub(crate) sending: Option<Act>,
    pub(crate) error: Option<String>,
    /// Counts what was sent and answered: a state asked for before that is old.
    pub(crate) changes: u64,
    polled: f64,
    /// Failed reads in a row.
    failed: u32,
}

impl Updates {
    /// Settings opens: read afresh, unless something is still on its way.
    pub(crate) fn opened(&mut self) {
        if self.sending.is_none() {
            self.changes += 1;
            self.state = None;
            self.error = None;
            self.failed = 0;
        }
    }

    pub(crate) fn sends(&mut self, act: Act) {
        self.changes += 1;
        self.sending = Some(act);
        self.error = None;
    }

    /// An answer arrived; true when the state must be asked for again.
    pub(crate) fn take(&mut self, r: Reply) -> bool {
        match r {
            Reply::State(asked, v) => {
                if asked == self.changes && self.sending.is_none() {
                    self.state = Some(v);
                    self.failed = 0;
                }
                false
            }
            Reply::StateFailed(asked) => {
                if asked == self.changes {
                    self.failed += 1;
                }
                false
            }
            Reply::NotOwner(asked) => {
                if asked == self.changes && self.sending.is_none() {
                    self.state = None;
                    self.error = None;
                }
                false
            }
            Reply::Sent(v) => {
                self.changes += 1;
                self.sending = None;
                self.state = Some(v);
                self.failed = 0;
                false
            }
            Reply::SendFailed(e) => {
                self.changes += 1;
                self.sending = None;
                self.error = Some(e);
                true
            }
        }
    }

    /// The server is asking GitHub: look again now? (`t`: egui's seconds.)
    pub(crate) fn poll(&mut self, t: f64) -> bool {
        let due = self.waits() && self.sending.is_none() && t - self.polled > POLL;
        if due {
            self.polled = t;
        }
        due
    }

    /// The server has asked GitHub and has no answer yet. It ends this itself after a minute; when it can't be
    /// reached, the page does.
    pub(crate) fn waits(&self) -> bool {
        self.failed < MOST_FAILED && self.state.as_ref().is_some_and(unanswered)
    }

    /// The section, for an owner on a server with accounts (`shown`).
    pub(crate) fn ui(&self, ui: &mut Ui, shown: bool) -> Option<Act> {
        let v = self.state.as_ref().filter(|_| shown)?;
        let version = v["version"].as_str()?;
        let ctx = &ui.ctx().clone();
        let mut act = None;
        house::gap(ui);
        ui.separator();
        house::gap(ui);
        house::section(ui, TITLE);
        house::gap(ui);
        let has = format!("This server has {version}");
        if v["readable"].as_bool() != Some(true) {
            house::plain_words(ui, &has);
            said(ui, UNREADABLE);
            return None;
        }
        let free = self.sending.is_none();
        let asking = self.sending == Some(Act::Look) || self.waits();
        let last = if asking {
            ASKING.to_string()
        } else if unanswered(v) {
            LOST.to_string()
        } else {
            last_words(v, now(), local)
        };
        if house::button_row(ui, "settings:updates:look", &has, &last, LOOK, free && !asking).clicked() {
            act = Some(Act::Look);
        }
        if let Some(page) = v["newer"]["page"].as_str() {
            let r = ui.add(house::link(PAGE));
            house::target(ctx, "settings:updates:page", r.rect);
            if r.clicked() {
                ctx.open_url(egui::OpenUrl::new_tab(page));
            }
        }
        house::gap(ui);
        let mut on = match self.sending {
            Some(Act::Switch(to)) => to,
            _ => v["on"].as_bool() == Some(true),
        };
        if house::switch_row(ui, "settings:updates:switch", SWITCH, ASKS, &mut on, free).changed() {
            act = Some(Act::Switch(on));
        }
        if let Some(e) = &self.error {
            said(ui, e);
        }
        act
    }
}

/// GitHub was asked and the server had no answer yet.
fn unanswered(v: &Json) -> bool {
    v["asked"].is_i64() && v["answer"].is_null()
}

fn said(ui: &mut Ui, words: &str) {
    ui.add(starbase_design::ui::copyable(RichText::new(words).size(house::NOTE).color(house::ERROR)));
}

/// When GitHub was last asked and what came of it.
pub(crate) fn last_words(v: &Json, now: i64, zone: fn(i64) -> (i64, i64, i64, i64, i64)) -> String {
    let Some(asked) = v["asked"].as_i64() else { return "Not asked yet.".into() };
    let when = comment_when_at(asked, now, zone).replace("Today", "today").replace("Yesterday", "yesterday");
    let newer = v["newer"]["version"].as_str();
    let answer = match (v["answer"].as_str(), newer) {
        (Some("ok"), Some(n)) => format!("Starbase {n} is out."),
        (Some("ok"), None) if now - asked > OLD => "This was the newest version then.".into(),
        (Some("ok"), None) => "This is the newest version.".into(),
        (how, newer) => {
            let failed = if how == Some("unreached") { "GitHub couldn't be reached." } else { "GitHub gave no usable answer." };
            newer.map_or(failed.into(), |n| format!("{failed} An earlier answer said that Starbase {n} is out."))
        }
    };
    format!("Last asked: {when}. {answer}")
}

#[cfg(test)]
#[path = "updates_tests.rs"]
mod tests;
