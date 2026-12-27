//! (Starbase Slides: from DeckCraft's apps/deckcraft-web/src/host.rs, MIT OR Apache-2.0. Starbase
//! Slides itself talks to the Starbase server through `server.rs`.)
//!
//! The user's name for comments: the signed-in person's, from the server.

use deckcraft_ui_egui::SlideApp;

/// The longest user name taken (the preferences' own limit).
const MAX_AUTHOR_CHARS: usize = 256;

pub struct Bridge;

impl Bridge {
    pub fn set_author(app: &mut SlideApp, author: &str) {
        let author: String = author.trim().chars().take(MAX_AUTHOR_CHARS).collect();
        if !author.is_empty() {
            app.session.prefs.author = author;
        }
    }
}
