//! Card 310: Sheets' side of the folder icon by the title. The driver (place, Move flow, save
//! first, Undo) is shared with Docs and Slides: `starbase_design::ui::place_move` (slice 5 lifted
//! it out of here). This file only hands it Sheets' own pieces.

use starbase_design::ui::place_move::{self as pm, Host};

#[cfg(any(test, target_arch = "wasm32"))]
pub use pm::test_state;
pub use pm::{click, place};

use crate::{house, theme};

/// The open file, from files.rs each frame: (id, name, folder), or None when it isn't on the server.
#[cfg(any(test, target_arch = "wasm32"))]
pub fn sync(file: Option<(&str, &str, &str)>) {
    pm::sync("sheets", &my_username(), file);
}

/// My username (the owner question calls my own folders "me"). Only the web app has an account.
#[cfg(target_arch = "wasm32")]
fn my_username() -> String {
    crate::account::me().map(|m| m.username).unwrap_or_default()
}
#[cfg(all(test, not(target_arch = "wasm32")))]
fn my_username() -> String {
    String::new()
}

/// Draws the Move dialog and the Undo toast with Sheets' look, icons and snackbar.
pub fn ui(ctx: &egui::Context, saved: bool) {
    let host = Host {
        look: theme::look(),
        icon: &|n, c| crate::icons::icon_in(n, c),
        target: &house::target,
        modal: &|ctx| crate::input::note_modal(ctx),
        say: &house::snackbar,
        show: &house::show_snackbar,
    };
    pm::ui(ctx, saved, &host);
}
