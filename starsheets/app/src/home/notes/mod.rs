//! Starbase Notes: quick notes kept in notebooks. Notebooks live in Notes' own storage (card 311):
//! the app reads and writes only through `api/notes` (list, open, save, create, rename, delete and
//! Undo, the Notes Bin, sharing with named people). Old `.notes` files in Drive are ordinary files.
//!
//! `book` is the file format and every change to it (plain Rust, tested natively); `app` is the
//! shell (address bar, load and save, header, the hooks in `Home`); `wall` draws the notes.
//! A note is text or a checklist, can be pinned to the top and can have a colour. Later work has
//! its seams here: labels are already a field of a note in `book`, and archive / bin views are
//! states of a note.

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod book;
#[cfg(test)]
mod box_tests;

// `state` and `wall` also build natively for tests, so wall.rs's screen tests run in ci-local and CI;
// `app` is the browser side.
#[cfg(target_arch = "wasm32")]
mod app;
#[cfg(test)]
mod clicks_tests;
#[cfg(any(target_arch = "wasm32", test))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod cursor;
#[cfg(test)]
mod cursor_tests;
#[cfg(test)]
mod delete_book_tests;
#[cfg(any(target_arch = "wasm32", test))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod keep_copy;
#[cfg(test)]
mod keep_copy_tests;
#[cfg(test)]
mod keep_words_tests;
#[cfg(test)]
mod leave_tests;
#[cfg(test)]
mod limits_tests;
#[cfg(any(target_arch = "wasm32", test))]
mod merge;
#[cfg(test)]
mod merge_tests;
#[cfg(test)]
mod open_note_tests;
#[cfg(test)]
mod share_role_tests;
#[cfg(any(target_arch = "wasm32", test))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod state;
#[cfg(test)]
mod typing_tests;
#[cfg(test)]
mod undo_tests;
#[cfg(test)]
mod unsaved_tests;
#[cfg(any(target_arch = "wasm32", test))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod wall;

#[cfg(target_arch = "wasm32")]
pub(super) use state::Notes;
