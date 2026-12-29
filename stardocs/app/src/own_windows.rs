//! Card 639 (plan 348, D2): the windows of Docs' own that a menu row opens. Each stands with its window: the row's
//! command, when the row is grey and how it opens. A new window is one entry in [`WINDOWS`] and its row in the menus.
//!
//! Not here: what opens a panel (Version history, Emoji, Special characters, Styles), the command search, and the
//! New popup, which Save as template opens too.

use egui::Context;
use serde_json::Value;
use wordcraft_ui_egui::WordApp;

use crate::server::Link;
use crate::shell::Shell;

pub(crate) struct OwnWindow {
    pub command: &'static str,
    /// Grey by the document, its mode and where the caret is.
    pub grey: fn(&WordApp) -> bool,
    /// Grey by the file and the person's rights to it; the flag says that a share is being saved.
    pub file: fn(Option<&Link>, bool) -> bool,
    /// With the parameters of the row.
    pub open: fn(&mut Shell, &mut WordApp, &Context, Option<&Link>, &Value),
}

pub(crate) const WINDOWS: &[OwnWindow] = &[
    crate::shell::SHARE_WINDOW,
    crate::shell::RESTART_WINDOW,
    crate::shortcuts::WINDOW,
    crate::settings_window::SETTINGS,
    crate::settings_window::PAGE_COLOUR,
    crate::settings_window::CORRECTIONS,
    crate::borders_window::TEXT,
    crate::borders_window::PAGE,
    crate::page_setup::WINDOW,
    crate::details::WINDOW,
    crate::without_names_window::WINDOW,
];

/// The window that the menu command `id` opens.
pub(crate) fn of(id: &str) -> Option<&'static OwnWindow> {
    WINDOWS.iter().find(|w| w.command == id)
}
