//! Card 312 P2 (tests-first stub): counts Look-alikes answers worked out, per person.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

static COMPUTES: LazyLock<Mutex<HashMap<String, u64>>> = LazyLock::new(Default::default);

/// How many answers were worked out for `owner` ([`super::lookalike_keep::owner`]).
#[cfg_attr(not(test), allow(dead_code))]
pub fn computes(owner: &str) -> u64 {
    COMPUTES.lock().unwrap_or_else(|e| e.into_inner()).get(owner).copied().unwrap_or(0)
}

pub(crate) fn note_compute(owner: &str) {
    *COMPUTES.lock().unwrap_or_else(|e| e.into_inner()).entry(owner.to_string()).or_insert(0) += 1;
}

/// Stub: no kept answer yet, so nothing to wait for.
#[cfg_attr(not(test), allow(dead_code))]
pub fn set_wait(_root: &std::path::Path, _wait: Duration) {}
