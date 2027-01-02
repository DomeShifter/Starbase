//! Card 639 (plan 348, D2): the windows of Docs' own that a menu row opens. Each stands with its window: the row's
//! command, when the row is grey and how it opens. A new window is one entry in [`WINDOWS`] and its row in the menus.
//!
//! Not here: what opens a panel (Version history, Emoji, Special characters, Styles), the command search, and the
//! New popup, which Save as template opens too.

use egui::Context;
use serde_json::Value;
use wordcraft_ui_egui::{WordApp, dialogs::Dialog};

use crate::server::Link;
use crate::shell::Shell;

pub(crate) struct OwnWindow {
    pub command: &'static str,
    /// Grey by the document, its mode and where the caret is.
    pub grey: fn(&WordApp) -> bool,
    /// Grey by the file and the person's rights to it; the flag says that a share is being saved.
    pub file: fn(Option<&Link>, bool) -> bool,
    pub is_open: fn(&Shell, &Context) -> bool,
    /// It covers the document: keys and shortcuts for that wait.
    pub covers: bool,
    /// The window of WordCraft's in whose place this one opens, with the parameters for `open`.
    pub takes: Option<fn(&WordApp, &Dialog) -> Option<Value>>,
    /// With the parameters of the row, or of `takes`.
    pub open: fn(&mut Shell, &mut WordApp, &Context, Option<&Link>, &Value),
}

pub(crate) const WINDOWS: &[OwnWindow] = &[
    crate::shell::SHARE_WINDOW,
    crate::shell::RESTART_WINDOW,
    crate::shell::ABOUT_WINDOW,
    crate::shortcuts::WINDOW,
    crate::settings_window::SETTINGS,
    crate::settings_window::PAGE_COLOUR,
    crate::settings_window::CORRECTIONS,
    crate::borders_window::TEXT,
    crate::borders_window::PAGE,
    crate::page_setup::WINDOW,
    crate::columns_window::WINDOW,
    crate::paragraph_window::WINDOW,
    crate::image_window::WINDOW,
    crate::link_window::WINDOW,
    crate::wordcount::WINDOW,
    crate::details::WINDOW,
    crate::without_names_window::WINDOW,
];

/// Windows of WordCraft's that no menu row, button or key of Docs leads to: they never show. Only these are
/// named, so that one nobody thought of still opens.
pub(crate) const NEVER: [&str; 24] = [
    "commands",
    "customProperties",
    "customizeKeyboard",
    "customizeRibbon",
    "dateTime",
    "defineList",
    "dropCap",
    "field",
    "hyphenation",
    "icons",
    "insertMergeField",
    "lineNumbers",
    "macros",
    "manageStyles",
    "newStyle",
    "newTableStyle",
    "noteOptions",
    "organizer",
    "phonetic",
    "symbol",
    "templates",
    "trackChangesOptions",
    "watermark",
    "zoom",
];

/// The window that the menu command `id` opens.
pub(crate) fn of(id: &str) -> Option<&'static OwnWindow> {
    WINDOWS.iter().find(|w| w.command == id)
}

/// WordCraft's window that one of these stands in for, taken away: ours, and what it opens with. One that Docs
/// never has goes too.
pub(crate) fn take(app: &mut WordApp) -> Option<(&'static OwnWindow, Value)> {
    let asked = app.dialog.as_ref()?;
    if NEVER.contains(&asked.name()) {
        log::warn!("no such window in Docs: {}", asked.name());
        app.dialog = None;
        return None;
    }
    let found = WINDOWS.iter().find_map(|w| w.takes?(app, asked).map(|params| (w, params)))?;
    app.dialog = None;
    Some(found)
}
