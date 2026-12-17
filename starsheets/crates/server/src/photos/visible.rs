//! Card 345 (R4): ONE server rule for "which pictures can I see" in Photos.
//! Tests-first stub: the rule itself follows in the next commit.
#![cfg_attr(not(test), allow(dead_code))]

use super::albums::Seen;
use crate::{App, sharing};

/// The one place that decides which pictures a person can see in Photos.
pub(super) struct Visible;

impl Visible {
    pub(super) fn library(_a: &App, _acc: &sharing::Access, _svc: &super::Photos) -> Vec<Seen> {
        Vec::new()
    }

    pub(super) fn openable(_a: &App, _acc: &sharing::Access, _id: &str) -> Option<Seen> {
        None
    }
}
