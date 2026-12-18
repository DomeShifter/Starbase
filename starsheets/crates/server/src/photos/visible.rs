//! Card 345 (R4): ONE server rule for "which pictures can I see" in Photos.
//!
//! Two sets, nothing else:
//! - [`Visible::library`]: my Photos library, the pictures every library screen (All photos and
//!   its total, Moments, Places, People, Duplicates, Look-alikes) should count. Today's All photos
//!   rule (in the sharing snapshot, Photos allows it, a file role of at least View, its folder's
//!   links checked, mine and not shared with me by name, not in a shared drive, not in a folder
//!   switched on only for a share) plus "Photos shows it" (inside some account's library, card 275).
//! - [`Visible::openable`]: a picture I may open (today's `albums::seen`). Wider than the library
//!   only by what is shared with me by name (and the albums holding it), folders switched on
//!   only for a share, and pictures Photos does not show (its folder off, card 275).
//!
//! Slice 1 added the rule and its conformance test (`visible_tests.rs`). Slice 2: All photos,
//! Moments and Places use [`Visible::library`], and it checks each FILE (lead decision 17 Dec):
//! a picture that is a link itself, or gone since the snapshot, is in no library, so the library
//! is inside what opens again. The other screens move in later slices (cards/345-ar.md).
#![cfg_attr(not(test), allow(dead_code))]

use super::albums::{Seen, seen, seen_if};
use crate::{App, sharing};
use std::collections::HashMap;

/// The one place that decides which pictures a person can see in Photos.
pub(super) struct Visible;

impl Visible {
    /// My Photos library: every picture a library screen may count, with whether its position may
    /// be given to me. Each file is checked against ONE listing of its folder (card 187: never
    /// one `lstat` per picture), done only for pictures that passed every cheaper rule.
    pub(super) fn library(a: &App, acc: &sharing::Access, svc: &super::Photos) -> Vec<Seen> {
        let shows = svc.shows();
        // Card 292: a folder switched on only for a share is nobody's library.
        let share_only = svc.share_only();
        let mut dirs = HashMap::new();
        acc.file_paths
            .keys()
            .filter_map(|id| seen_if(acc, id, |p| a.store.safe_files_in(p, &mut dirs), a))
            // Card 316 decision 4 / 303 1b: mine only, never a drive, never shared with me by name
            // (its folder, or the file itself: card 345 S2b, only in Shared with me).
            .filter(|s| acc.photo_file_in_library(&a.store, &s.0, &s.1))
            .filter(|s| !share_only(&s.1))
            // Card 275: moved outside every folder Photos shows: kept, hidden.
            .filter(|s| shows(&s.1))
            .collect()
    }

    /// A picture I may open (Albums, Shared with me, an opened shared folder, Locked): the
    /// library's rules without "mine" and "not share-only", the file itself checked now.
    pub(super) fn openable(a: &App, acc: &sharing::Access, id: &str) -> Option<Seen> {
        seen(a, acc, id)
    }
}
