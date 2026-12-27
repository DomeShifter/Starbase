//! Card 355 S6: the "Ada shared Budget.xlsx with you" notice, one code for every app.
//!
//! The server keeps one entry per item per person (`GET api/share-notices`, filtered on read to
//! what the reader can still open; `DELETE api/share-notices {item,key}` clears only the caller's
//! own entry). This module reads that list, shows ONE notice at a time on the shared message bar
//! (the same bar and look as the shared-drive "added you" notice: words, Open, Dismiss), and tells
//! the app what to do when a button is clicked. The app owns the network and the navigation:
//! it fetches on load and on its existing poll (never faster), calls [`ShareNotices::arrived`]
//! with the reply, and on an [`Action`] sends the DELETE and, for Open, opens the item.
//!
//! Fail closed: a reply that is not the expected shape shows nothing; a failed GET is not given
//! to [`ShareNotices::arrived`] at all (nothing is shown, nothing is cleared); a failed DELETE
//! ([`ShareNotices::deleted`] with `false`) leaves the entry on the server and shows it again.

use serde_json::{Value as Json, json};

use super::message_bar;

/// The message bar owner name of the notice.
pub const OWNER: &str = "share-notice";
/// The route (GET lists, DELETE clears one).
pub const ROUTE: &str = "api/share-notices";
/// Its buttons.
pub const OPEN: &str = "Open";
pub const DISMISS: &str = "Dismiss";

/// One notice, as the server lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// "file", "folder", "notebook" (albums: "album").
    pub item: String,
    /// The file, folder or notebook id (an album: "owner/album id").
    pub key: String,
    /// The item's current name.
    pub name: String,
    /// The sharer's display name.
    pub by: String,
}

/// What a click did; the app sends [`delete_body`] for both and opens the item for `Open`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Open(Notice),
    Dismiss(Notice),
}

impl Action {
    pub fn notice(&self) -> &Notice {
        match self {
            Action::Open(n) | Action::Dismiss(n) => n,
        }
    }
}

/// The notices in a `GET api/share-notices` reply (`{"notices":[…]}`), in the server's order.
/// An entry without an item kind, key or name is dropped (never guessed).
pub fn parse(v: &Json) -> Vec<Notice> {
    let Some(list) = v["notices"].as_array() else { return Vec::new() };
    list.iter()
        .filter_map(|n| {
            let (item, key, name) = (n["item"].as_str()?, n["key"].as_str()?, n["name"].as_str()?);
            if item.is_empty() || key.is_empty() || name.is_empty() {
                return None;
            }
            Some(Notice { item: item.into(), key: key.into(), name: name.into(), by: n["by"].as_str().unwrap_or("").into() })
        })
        .collect()
}

/// "Ada shared Budget.xlsx with you".
pub fn words(n: &Notice) -> String {
    let who = if n.by.trim().is_empty() { "Someone" } else { n.by.trim() };
    format!("{who} shared {} with you", n.name)
}

/// The body of the DELETE that clears exactly this notice.
pub fn delete_body(n: &Notice) -> Vec<u8> {
    serde_json::to_vec(&json!({ "item": n.item, "key": n.key })).unwrap_or_default()
}

/// Whether Drive can open this kind (file, folder, notebook, album: Photos' Albums page); anything
/// unknown can only be dismissed. An editor passes its own check (see `share_notice_editor::editor_can_open`).
pub fn drive_can_open(n: &Notice) -> bool {
    matches!(n.item.as_str(), "file" | "folder" | "notebook" | "album")
}

/// The notices waiting, and the one on show.
pub struct ShareNotices {
    shown: Option<Notice>,
    queue: std::collections::VecDeque<Notice>,
    /// Clicked, DELETE sent, no answer yet: a fetch that crosses the click must not show it again.
    clearing: Vec<(String, String)>,
    /// Whether the app can open a notice's item; a notice it cannot open shows only Dismiss, so it
    /// is never cleared without being opened.
    can_open: fn(&Notice) -> bool,
}

impl Default for ShareNotices {
    fn default() -> Self {
        Self::with_open(drive_can_open)
    }
}

impl ShareNotices {
    /// Notices for an app whose Open can do `can_open`.
    pub fn with_open(can_open: fn(&Notice) -> bool) -> Self {
        ShareNotices { shown: None, queue: Default::default(), clearing: Vec::new(), can_open }
    }

    /// A good reply of the list. The server's list is the truth: the one on show comes down when
    /// it is no longer listed (removed, binned, read on another screen), the waiting ones are
    /// replaced, and the next one is shown when none is on show. Never called for a failed GET.
    pub fn arrived(&mut self, ctx: &egui::Context, list: Vec<Notice>) {
        if self.shown.as_ref().is_some_and(|s| !list.contains(s)) {
            self.shown = None;
            message_bar::clear(ctx, OWNER);
        }
        let shown = self.shown.clone();
        self.queue = list
            .into_iter()
            .filter(|n| shown.as_ref() != Some(n))
            .filter(|n| !self.clearing.iter().any(|(i, k)| *i == n.item && *k == n.key))
            .collect();
        self.next(ctx);
    }

    /// Shows the next waiting notice when none is on show AND no other message is on the bar: a
    /// notice never pushes another message (the drive "added you" notice, an Undo) out unseen; it
    /// waits its turn and [`ShareNotices::ui`] tries again every frame.
    fn next(&mut self, ctx: &egui::Context) {
        if self.shown.is_some() || self.queue.is_empty() || message_bar::current(ctx).is_some_and(|m| m.owner != OWNER) {
            return;
        }
        let Some(n) = self.queue.pop_front() else { return };
        if (self.can_open)(&n) {
            message_bar::say_two(ctx, OWNER, &words(&n), OPEN, DISMISS);
        } else {
            message_bar::say(ctx, OWNER, &words(&n), Some(DISMISS));
        }
        self.shown = Some(n);
    }

    /// Something else has the bar's place: the one on show waits again, unread.
    pub fn wait(&mut self, ctx: &egui::Context) {
        if let Some(n) = self.shown.take() {
            message_bar::clear(ctx, OWNER);
            self.queue.push_front(n);
        }
    }

    /// Every frame, after the app drew the message bar: the click on the shown notice, once.
    pub fn ui(&mut self, ctx: &egui::Context) -> Option<Action> {
        let Some(n) = self.shown.clone() else {
            self.next(ctx);
            return None;
        };
        let first = message_bar::take_action(ctx, OWNER);
        let second = message_bar::take_second(ctx, OWNER);
        // A notice that cannot be opened has only Dismiss, which is the bar's first button.
        let can = (self.can_open)(&n);
        let (open, dismiss) = if can { (first, second) } else { (false, first) };
        if !open && !dismiss {
            match message_bar::current(ctx) {
                Some(m) if m.owner == OWNER => {}
                // Another message replaced it before it was read: it goes back to wait its turn.
                Some(_) => {
                    self.shown = None;
                    self.queue.push_front(n);
                }
                // The bar timed out: the notice stays on the server and comes back with the next fetch.
                None => self.shown = None,
            }
            return None;
        }
        self.shown = None;
        self.clearing.push((n.item.clone(), n.key.clone()));
        self.next(ctx);
        Some(if open { Action::Open(n) } else { Action::Dismiss(n) })
    }

    /// The DELETE for `n` was answered. A failure keeps the notice: it is still on the server, so
    /// it is shown again (after the one on show, if any).
    pub fn deleted(&mut self, ctx: &egui::Context, n: &Notice, ok: bool) {
        self.clearing.retain(|(i, k)| !(*i == n.item && *k == n.key));
        if !ok && self.shown.as_ref() != Some(n) && !self.queue.contains(n) {
            self.queue.push_front(n.clone());
            self.next(ctx);
        }
    }

    /// The test-hook part: what is on show and how many wait.
    pub fn snapshot(&self) -> Json {
        json!({ "shown": self.shown.as_ref().map(|n| json!({"item": n.item, "key": n.key, "name": n.name, "text": words(n), "canOpen": (self.can_open)(n)})), "waiting": self.queue.len() })
    }
}

#[path = "share_notice_tests.rs"]
#[cfg(test)]
mod tests;
