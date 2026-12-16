//! Card 332 S6a-2: the decisions sync thread (tests-first stub; the round comes with the fix).
#![cfg(test)]

use std::sync::Mutex;

use super::decisions_move::Moved;

#[derive(Default)]
pub struct SyncState {
    _round: usize,
}

#[derive(Debug)]
#[allow(dead_code, reason = "tests-first stub: the round comes with the fix")]
pub enum Synced {
    Moved(Moved),
    Waits(String),
    Sent { sent: usize, foreign: usize },
    Outage(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Read,
    Appended,
}

thread_local! {
    pub static CRASH: std::cell::Cell<Option<Step>> = const { std::cell::Cell::new(None) };
}

pub static NAS_BLOCK: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);

impl super::Photos {
    pub fn decisions_sync(&self, _st: &mut SyncState) -> Synced {
        Synced::Outage("not built yet".into())
    }
}
