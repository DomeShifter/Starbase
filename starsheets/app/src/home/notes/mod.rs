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

#[cfg(target_arch = "wasm32")]
mod app;
#[cfg(target_arch = "wasm32")]
mod wall;

#[cfg(target_arch = "wasm32")]
pub(super) use app::Notes;
pub(super) use book::is_notebook;
