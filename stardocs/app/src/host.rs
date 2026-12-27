//! The user's name for comments and tracked changes: the signed-in person's, from the server.

use wordcraft_ui_egui::WordApp;

/// The longest user name taken.
const MAX_AUTHOR_CHARS: usize = 200;

pub struct Bridge;

impl Bridge {
    pub fn set_author(app: &mut WordApp, author: &str) {
        let author: String = author.trim().chars().take(MAX_AUTHOR_CHARS).collect();
        if !author.is_empty() {
            app.session.author = author;
        }
    }
}
