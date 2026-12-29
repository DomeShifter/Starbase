//! What Drive's search box and the quick finder remember (card 348 H5).

use std::cell::Cell;
use std::collections::HashMap;

/// Home's state for searching. A late answer from the server is kept only while its words are
/// still the ones in the box, so `found` always belongs to `found_for`.
#[derive(Default)]
pub(super) struct SearchState {
    /// The words in the search box.
    pub(super) search: String,
    /// The words the selection was last checked against (input.rs).
    pub(super) selected_for: String,
    /// Alt+/ (search every command) and Ctrl+/ (keyboard shortcuts): commands.rs.
    pub(super) palette: starbase_cmdsearch::Palette,
    /// Files whose text holds the search words (id → snippet), for the search in `found_for`.
    pub(super) found: HashMap<String, String>,
    pub(super) found_for: String,
    /// How many folders and files the last search matched, before `SEARCH_SHOWN` cut it short.
    pub(super) search_matches: Cell<(usize, usize)>,
}

/// How far the look inside the files is, for the words in the search box.
#[cfg(test)]
pub(super) struct Inside;

#[cfg(test)]
impl Inside {
    pub(super) fn name(&self) -> &'static str {
        "done"
    }
}

#[cfg(test)]
impl super::Home {
    pub(super) fn inside(&self) -> Inside {
        Inside
    }
}
