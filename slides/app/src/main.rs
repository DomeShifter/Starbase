//! Starbase Slides: a Google Slides-style presentation editor in the browser and on the desktop,
//! on DeckCraft's engine. Adapted from DeckCraft's apps/deckcraft-web (MIT OR Apache-2.0): our
//! window is in `shell` (menus and toolbar; DeckCraft's own title bar, ribbon and status bar are
//! off), the browser runs it through `web`, the desktop program (`starslides [FILE]`, local
//! .pptx files, or a connected server's) through `native`.
//!
//! - Opened from the Starbase home screen (`?file=<id>`, or `?new=1&folder=<folder>`), the
//!   presentation is read from and saved to the Starbase server as a .pptx (`server`).
//! - `?host=parent` (inside a same-origin `<iframe>`) or `data-host="page"` on the canvas: the
//!   page keeps the files instead (`host`, DeckCraft's bridge), `&author=` names the user.
//! - Otherwise a new presentation (`?sample`: DeckCraft's sample deck); saves download.
//! - `?test` puts the test hook `window.starslides` on the page (`testhook`); DeckCraft's own
//!   `window.deckcraft` page API is always there (`api`).
//! - The presenter view opens as a same-origin popup window (`presenter`).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]
// The desktop program on Windows: no console window beside it (as Sheets and Docs);
// `--version`/`--help` join the terminal that started them (starbase_connect::attach_terminal).
#![cfg_attr(all(windows, not(debug_assertions), not(test)), windows_subsystem = "windows")]

// Shared with Sheets (one definition): Ctrl+H/K/U/W never edit a text box the Emacs way.
mod comment_window;
#[path = "../../../starsheets/app/src/emacs_keys.rs"]
mod emacs_keys;
mod find;
mod fonts;
mod icons;
mod menu_keys;
mod pasteprompt;
mod shell;
mod theme;
mod under_window;
mod waiting;

#[cfg(any(target_arch = "wasm32", test))]
mod api;
#[cfg(any(target_arch = "wasm32", test))]
mod dialog_kit;
#[cfg(target_arch = "wasm32")]
mod dialogs;
#[cfg(target_arch = "wasm32")]
mod fullscreen;
#[cfg(target_arch = "wasm32")]
mod history_web;
#[cfg(target_arch = "wasm32")]
mod host;
#[cfg(target_arch = "wasm32")]
mod presenter;
#[cfg(any(target_arch = "wasm32", test))]
mod public;
#[cfg(target_arch = "wasm32")]
mod public_web;
#[cfg(any(target_arch = "wasm32", test))]
mod savequeue;
// Card 676: which answer counts (dialogs.rs, history_web.rs); tested natively.
#[cfg(any(target_arch = "wasm32", test))]
mod newest;
// Card 458: which presentation is the file's (server.rs); tested natively.
#[cfg(any(target_arch = "wasm32", test))]
mod once;
#[cfg(any(target_arch = "wasm32", test))]
mod own;
#[cfg(target_arch = "wasm32")]
mod server;
#[cfg(target_arch = "wasm32")]
mod share;
#[cfg(any(target_arch = "wasm32", test))]
mod share_wire;
#[cfg(any(target_arch = "wasm32", test))]
mod spelling;
#[cfg(target_arch = "wasm32")]
mod testhook;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(any(target_arch = "wasm32", test))]
#[path = "../../../stardocs/app/src/who.rs"]
mod who;

// The desktop: the presentation is a local file (`localfile`), or one on a Starbase server this
// computer is connected to (`connect`, `serverfile`).
#[cfg(not(target_arch = "wasm32"))]
mod connect;
#[cfg(not(target_arch = "wasm32"))]
mod localfile;
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
mod serverfile;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod about_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod capitals_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod comment_window_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod copy_name_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod help_menu_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod local_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod menus_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod once_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod pasteprompt_tests;
// The shared pointer check, by path: it is its crate's test code.
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "../../../starsheets/crates/design/src/ui/pointer_check.rs"]
mod pointer_check;
#[cfg(test)]
mod role_person_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod savequeue_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod shell_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod toolbar_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod word_menu_tests;

#[cfg(target_arch = "wasm32")]
fn main() {
    web::start();
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    native::main()
}
