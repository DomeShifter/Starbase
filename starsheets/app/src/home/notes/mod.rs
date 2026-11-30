//! Starbase Notes: quick notes kept in notebooks. A notebook is one `.notes` file in Drive, so
//! sharing, the bin and version checks all come from Drive's own file routes (as Kanban does).
//!
//! `book` is the file format and every change to it (plain Rust, tested natively); `app` is the
//! shell (address bar, load and save, header, the hooks in `Home`); `wall` draws the notes.
//! A note is text or a checklist, can be pinned to the top and can have a colour. Later work has
//! its seams here: labels are already a field of a note in `book`, and archive / bin views are
//! states of a note.

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod book;

// `state` and `wall` also build natively for tests, so wall.rs's screen tests run in ci-local and CI;
// `app` is the browser side.
#[cfg(target_arch = "wasm32")]
mod app;
#[cfg(any(target_arch = "wasm32", test))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod state;
#[cfg(any(target_arch = "wasm32", test))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod wall;

pub(super) use book::is_notebook;
#[cfg(target_arch = "wasm32")]
pub(super) use state::Notes;
