//! "New versions" at the end of Settings > Appearance, for the server's owner (card 713). Not written yet:
//! only what its tests need to compile.

use egui::Ui;
use serde_json::Value as Json;

use crate::busyrule::Answer as A;

pub(crate) const TITLE: &str = "New versions";
pub(crate) const SWITCH: &str = "Tell me about new versions";
pub(crate) const LOOK: &str = "Look now";
pub(crate) const PAGE: &str = "What's new and how to update";
pub(crate) const UNREADABLE: &str = "The setting for new versions can't be read. Starbase asks nothing until it can.";
pub(crate) const ASKING: &str = "Asking GitHub…";
pub(crate) const LOST: &str = "Starbase couldn't be reached. Try again.";
pub(crate) const MOST_FAILED: u32 = 30;
pub(crate) const ASKS: &str = "Starbase asks GitHub once a day. GitHub sees this server's internet address, and nothing about your files.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Switch(bool),
    Look,
}

pub(crate) enum Reply {
    State(u64, Json),
    StateFailed(u64),
    NotOwner(u64),
    Sent(Json),
    SendFailed(String),
}

impl Reply {
    pub(crate) fn answer(&self) -> A {
        A::Updates
    }
}

#[derive(Default)]
pub(crate) struct Updates {
    pub(crate) state: Option<Json>,
    pub(crate) sending: Option<Act>,
    pub(crate) error: Option<String>,
    pub(crate) changes: u64,
}

impl Updates {
    pub(crate) fn opened(&mut self) {}

    pub(crate) fn sends(&mut self, _: Act) {}

    pub(crate) fn take(&mut self, _: Reply) -> bool {
        false
    }

    pub(crate) fn waits(&self) -> bool {
        false
    }

    pub(crate) fn poll(&mut self, _: f64) -> bool {
        false
    }

    pub(crate) fn ui(&self, _: &mut Ui, _: bool) -> Option<Act> {
        None
    }
}

pub(crate) fn last_words(_: &Json, _: i64, _: fn(i64) -> (i64, i64, i64, i64, i64)) -> String {
    String::new()
}

#[cfg(test)]
#[path = "updates_tests.rs"]
mod tests;
