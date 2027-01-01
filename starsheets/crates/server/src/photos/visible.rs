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
//! is inside what opens again. Slice 3: People (faces list, person pages, People progress, the
//! Info panel's faces) asks [`LibraryCheck`] per picture. Slice 4: Duplicates and Look-alikes
//! list only the library ([`Visible::library_listing`]), each answer remembered in the same
//! per-account entry People uses ([`Visible::library_kept`]). The other screens move in later
//! slices (cards/345-ar.md).
#![cfg_attr(not(test), allow(dead_code))]

use super::albums::{Seen, seen, seen_if};
use crate::store::Listed;
use crate::{App, sharing};
use std::collections::HashMap;

/// The one place that decides which pictures a person can see in Photos.
pub(super) struct Visible;

impl Visible {
    /// My Photos library: every picture a library screen may count, with whether its position may
    /// be given to me. Each file is checked against ONE listing of its folder (card 187: never
    /// one `lstat` per picture), done only for pictures that passed every cheaper rule.
    pub(super) fn library(a: &App, acc: &sharing::Access, svc: &super::Photos) -> Vec<Seen> {
        let mut check = Self::library_check(a, acc, svc);
        acc.file_paths.keys().filter_map(|id| check.has(id)).collect()
    }

    /// [`Visible::library`] one picture at a time (slice 3: People asks only for the pictures
    /// with faces, and remembers each answer, vis_cache.rs). The same rule, the same listings.
    pub(super) fn library_check<'a>(a: &'a App, acc: &'a sharing::Access, svc: &super::Photos) -> LibraryCheck<'a> {
        LibraryCheck { a, acc, shows: Box::new(svc.shows()), share_only: Box::new(svc.share_only()), dirs: HashMap::new() }
    }

    /// [`Visible::library`] of the pictures uploaded since a kept list was built (card 687), (file id, path)
    /// each: those in my library now, and those to ask again because only their folder couldn't be looked at.
    /// The view may be newer than the kept list's: it lets in no more than I may see now, and the
    /// permission count that moved has the list built again at the next question.
    pub(super) fn library_added(
        a: &App,
        me: Option<&crate::auth::User>,
        svc: &super::Photos,
        ids: Vec<(String, String)>,
    ) -> (Vec<Seen>, Vec<(String, String)>) {
        let acc = sharing::Access::cached(&a.store, a.auth, me, false);
        let mut check = Self::library_check(a, &acc, svc);
        let (mut mine, mut again) = (Vec::new(), Vec::new());
        for (id, at) in ids {
            match check.has(&id) {
                Some(seen) => mine.push(seen),
                None if check.only_its_folder_refuses(&id) => again.push((id, at)),
                None => {}
            }
        }
        (mine, again)
    }

    /// The counts a kept answer is checked against, in the order they must be read: BEFORE the
    /// sharing view and before any picture is checked, so a change made meanwhile throws the
    /// answer away (vis_cache.rs).
    pub(super) fn counts(a: &App) -> (u64, u64) {
        let at_start = crate::listcache::vis_start();
        (at_start, a.store.listing_epoch())
    }

    /// [`LibraryCheck::has`] for each of `pick`'s (key, file id) pairs, each answer remembered per
    /// account (card 345 S4: ONE entry per account in vis_cache.rs, shared by People, Duplicates
    /// and Look-alikes; the listing count is inside the entry). Only the pairs in my library come
    /// back. `counts` comes from [`Visible::counts`], read before `acc` was made.
    pub(super) fn library_kept<K>(
        a: &App,
        acc: &sharing::Access,
        svc: &super::Photos,
        me: &Option<crate::auth::User>,
        (at_start, epoch): (u64, u64),
        pick: impl IntoIterator<Item = (K, String)>,
    ) -> Vec<(K, Seen)> {
        let key = super::vis_cache::key(a, me);
        let old = super::vis_cache::get(&key, epoch);
        let mut new = Vec::new();
        let mut out = Vec::new();
        let mut check = Self::library_check(a, acc, svc);
        for (k, id) in pick {
            let v = match old.as_ref().and_then(|(_, m)| m.get(&id)) {
                Some(v) => v.clone(),
                None => {
                    let v = check.has(&id);
                    new.push((id, v.clone()));
                    v
                }
            };
            if let Some(v) = v {
                out.push((k, v));
            }
        }
        if old.is_none() || !new.is_empty() {
            super::vis_cache::put(key, at_start, epoch, old, new);
        }
        out
    }

    /// Card 345 S4: what Duplicates and Look-alikes list. Today's library listing (folders as the
    /// Drive shows them to me, which copies I may bin) holding ONLY [`Visible::library`]'s
    /// pictures, so both screens count what All photos counts: never a picture shared with me by
    /// name, a link, a share-only folder or one Photos does not show. No Photos service: nothing.
    pub(super) fn library_listing(a: &App, acc: &sharing::Access, me: &Option<crate::auth::User>, counts: (u64, u64)) -> super::routes::Library {
        let mut lib = super::routes::library(a, acc);
        let Some(svc) = super::service(&a.store) else {
            lib.ids.clear();
            lib.bin.clear();
            return lib;
        };
        let pick: Vec<((), String)> = lib.ids.values().map(|id| ((), id.clone())).collect();
        let keep: std::collections::HashSet<String> = Self::library_kept(a, acc, &svc, me, counts, pick).into_iter().map(|(_, s)| s.0).collect();
        lib.ids.retain(|_, id| keep.contains(id));
        lib.bin.retain(|id| keep.contains(id));
        lib
    }

    /// A picture I may open (Albums, Shared with me, an opened shared folder, Locked): the
    /// library's rules without "mine" and "not share-only", the file itself checked now.
    pub(super) fn openable(a: &App, acc: &sharing::Access, id: &str) -> Option<Seen> {
        seen(a, acc, id)
    }
}

/// The library rule for one picture ([`Visible::library_check`]); `dirs` keeps this pass's
/// folder listings.
pub(super) struct LibraryCheck<'a> {
    a: &'a App,
    acc: &'a sharing::Access,
    shows: Box<dyn Fn(&str) -> bool>,
    share_only: Box<dyn Fn(&str) -> bool>,
    dirs: HashMap<String, Option<std::sync::Arc<Listed>>>,
}

impl LibraryCheck<'_> {
    /// The picture `id` if it is in my library, with whether its position may be given to me.
    pub(super) fn has(&mut self, id: &str) -> Option<Seen> {
        let mut dirs = std::mem::take(&mut self.dirs);
        let seen = self.by(id, |p| self.a.store.safe_files_in(p, &mut dirs));
        self.dirs = dirs;
        seen
    }

    /// Whether only the look at its folder keeps `id` out of my library: it may be let in later with
    /// nothing else changed (a folder that couldn't be listed for a moment). Never itself a yes.
    fn only_its_folder_refuses(&self, id: &str) -> bool {
        self.by(id, |_| true).is_some()
    }

    /// The rule, with the file's own check (`safe`) given.
    fn by(&self, id: &str, safe: impl FnOnce(&str) -> bool) -> Option<Seen> {
        let (a, acc) = (self.a, self.acc);
        seen_if(acc, id, safe, a)
            // Card 316 decision 4 / 303 1b: mine only, never a drive, never shared with me by name
            // (its folder, or the file itself: card 345 S2b, only in Shared with me).
            .filter(|s| acc.photo_file_in_library(&a.store, &s.0, &s.1))
            // Card 292: a folder switched on only for a share is nobody's library.
            .filter(|s| !(self.share_only)(&s.1))
            // Card 275: moved outside every folder Photos shows: kept, hidden.
            .filter(|s| (self.shows)(&s.1))
    }
}
