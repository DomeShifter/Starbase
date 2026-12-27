//! Help › Keyboard shortcuts (Ctrl+/) and Help › Search the menus (Alt+/), as in Google Sheets.
//! Both read the menu table (`shell::MENUS`), so a new menu entry shows up in them by itself.
//! The shortcuts window is the one every app shows (starbase_design::ui::ShortcutsWindow, card 639);
//! only its rows are Sheets' own.

use gridcraft_ui_egui::SheetApp;
use starbase_design::ui::{Shortcut, ShortcutGroup, ShortcutsWindow};

use crate::shell::{Entry, entries};
use crate::theme;

/// Ask for the windows (the menus and keys set these in egui's memory).
pub const SHORTCUTS_REQUEST: &str = "starsheets_shortcuts";
pub const SEARCH_REQUEST: &str = "starsheets_menu_search";

/// Keys that work on the grid but have no menu entry.
const GRID_KEYS: &[(&str, &str)] = &[
    ("Select the column", "Ctrl+Space"),
    ("Select the row", "Shift+Space"),
    ("Edit the active cell", "F2"),
    ("Fill down", "Ctrl+D"),
    ("Fill right", "Ctrl+R"),
    ("Fill the selection with what you typed", "Ctrl+Enter"),
    ("Insert today's date", "Ctrl+;"),
    ("Insert the time", "Ctrl+Shift+;"),
    ("Go to the start of the sheet", "Ctrl+Home"),
    ("Go to the last cell with data", "Ctrl+End"),
    ("Find", "Ctrl+F"),
    ("Next match", "F3"),
    ("Previous match", "Shift+F3"),
];

/// Whether a menu's right-hand text is a key combination (Number formats show examples there).
pub fn is_keys(keys: &str) -> bool {
    ["Ctrl+", "Alt+", "Shift+", "Delete"].iter().any(|p| keys.starts_with(p))
        || (keys.starts_with('F') && keys[1..].chars().all(|c| c.is_ascii_digit()) && keys.len() > 1)
}

/// The shortcut list, grouped by menu.
pub fn groups() -> Vec<ShortcutGroup> {
    let mut out: Vec<ShortcutGroup> = Vec::new();
    for e in entries() {
        if !is_keys(e.keys) {
            continue;
        }
        let (menu, name) = e.path.split_once(" › ").unwrap_or((&e.path, &e.path));
        let row = Shortcut::new(name, e.keys);
        match out.iter_mut().find(|g| g.title == menu) {
            Some(g) if g.rows.contains(&row) => {}
            Some(g) => g.rows.push(row),
            None => out.push(ShortcutGroup { title: menu.to_string(), rows: vec![row] }),
        }
    }
    out.push(ShortcutGroup { title: "Grid".into(), rows: GRID_KEYS.iter().map(|(name, keys)| Shortcut::new(*name, keys)).collect() });
    out
}

/// Menu entries whose name (with its menu path) holds every word of `query`.
#[cfg(test)]
pub fn search(query: &str) -> Vec<Entry> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    entries().into_iter().filter(|e| words.iter().all(|w| e.path.to_lowercase().contains(w.as_str()))).collect()
}

#[derive(Default)]
pub struct Help {
    pub shortcuts: ShortcutsWindow,
    /// Alt+/: the shared command search (crates/cmdsearch).
    pub palette: starbase_cmdsearch::Palette,
}

impl Help {
    /// Draws whichever window is open; a picked search result comes back to run.
    pub fn ui(&mut self, app: &SheetApp, ctx: &egui::Context) -> Option<Entry> {
        if ctx.data_mut(|m| m.remove_temp::<bool>(egui::Id::unique(SHORTCUTS_REQUEST))).is_some() {
            self.shortcuts.open = true;
        }
        if ctx.data_mut(|m| m.remove_temp::<bool>(egui::Id::unique(SEARCH_REQUEST))).is_some() {
            self.palette.open(starbase_cmdsearch::Mode::Search);
        }
        let shown = self.shortcuts.ui(ctx, theme::look(), groups, &|name, colour| crate::icons::icon_in(name, colour));
        for (name, rect) in &shown.targets {
            crate::house::target(ctx, name, *rect);
        }
        if self.shortcuts.open && shown.columns > 0 {
            crate::input::note_modal(ctx);
            return None;
        }
        self.search_ui(app, ctx)
    }

    /// The command list the shared search shows: every menu entry, its id the position in
    /// `entries()` (menu entries can share an id with different parameters).
    pub fn commands(app: &SheetApp, ctx: &egui::Context) -> Vec<starbase_cmdsearch::Command> {
        entries()
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let label = crate::menuactions::label(&app.session, &e.path);
                let keys = if is_keys(e.keys) { e.keys } else { "" };
                // The sentence is looked up by the RAW path, before `menuactions::label` swaps {row}/{col}.
                let said = crate::menu_help::describe(&e.path).unwrap_or_default();
                starbase_cmdsearch::Command::new(i.to_string(), label, keys).enabled(crate::shell::entry_enabled(app, ctx, e.id)).hint(said)
            })
            .collect()
    }

    fn search_ui(&mut self, app: &SheetApp, ctx: &egui::Context) -> Option<Entry> {
        self.palette.settle(ctx);
        if !self.palette.is_open() {
            return None;
        }
        let look = theme::cmd_look();
        let id = self.palette.ui(ctx, &look, &Self::commands(app, ctx))?;
        entries().into_iter().nth(id.parse::<usize>().ok()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shortcut_list_holds_every_menu_key() {
        let all = groups();
        let has = |menu: &str, name: &str, keys: &str| all.iter().any(|g| g.title == menu && g.rows.contains(&Shortcut::new(name, keys)));
        assert!(has("Edit", "Paste special › Values only", "Ctrl+Shift+V") && has("Help", "Keyboard shortcuts", "Ctrl+/"));
        // Number formats show examples on the right ("1,000.12"), not keys.
        assert!(!has("Format", "Number › Number", "1,000.12") && all.iter().flat_map(|g| &g.rows).all(|r| is_keys(&r.keys.join("+"))));
        let named = |keys: &str| all.iter().flat_map(|g| &g.rows).filter(|r| **r == Shortcut::new(r.name.as_str(), keys)).count();
        assert_eq!(named("Ctrl+Shift+F"), 1, "in the View menu, and not again under Grid");
    }

    #[test]
    fn menu_search_finds_entries_by_any_words() {
        let hits = search("paste values");
        assert!(hits.iter().any(|e| e.path == "Edit › Paste special › Values only"), "{:?}", hits.iter().map(|e| &e.path).collect::<Vec<_>>());
        assert!(search("freeze 2 rows").iter().any(|e| e.id == "panel:freeze"));
        assert!(search("").is_empty());
    }

    #[test]
    fn keys_are_told_apart_from_examples() {
        for k in ["Ctrl+Shift+V", "Alt+/", "F2", "Shift+F11", "Delete"] {
            assert!(is_keys(k), "{k}");
        }
        for k in ["1,000.12", "£1,000", "", "Fig"] {
            assert!(!is_keys(k), "{k}");
        }
    }
}
