//! Help › Keyboard shortcuts (Ctrl+/): the rows Docs puts in the window every app shares (card 639): every
//! menu command that has a shortcut, grouped by its menu, plus the usual text-editing keys that no menu lists.

use starbase_design::ui::{Look, Shortcut, ShortcutGroup, ShortcutsWindow};

use crate::own_windows::OwnWindow;
use crate::shell::Item;

/// Help › Keyboard shortcuts, and Ctrl+/.
pub(crate) const WINDOW: OwnWindow = OwnWindow {
    command: "stardocs.shortcuts",
    grey: |_| false,
    file: |_, _| false,
    is_open: |shell, _| shell.shortcuts.open,
    covers: true,
    takes: None,
    open: |shell, _, _, _, _| shell.shortcuts.open = true,
};

/// Keys that work while typing but have no menu entry.
const TEXT_EDITING: &[(&str, &str)] = &[
    ("Delete the word before the cursor", "Ctrl+Backspace"),
    ("Delete the word after the cursor", "Ctrl+Delete"),
    ("Move one word left", "Ctrl+Left"),
    ("Move one word right", "Ctrl+Right"),
    ("Start of the line", "Home"),
    ("End of the line", "End"),
    ("Start of the document", "Ctrl+Home"),
    ("End of the document", "Ctrl+End"),
    ("Select a character or line at a time", "Shift+Arrow keys"),
    ("Select a word at a time", "Ctrl+Shift+Left/Right"),
    ("Select to the start of the line", "Shift+Home"),
    ("Select to the end of the line", "Shift+End"),
    ("Select to the start of the document", "Ctrl+Shift+Home"),
    ("Select to the end of the document", "Ctrl+Shift+End"),
    ("New line in the same paragraph", "Shift+Enter"),
];

/// Every command with a shortcut under `items`, as (label, keys); a command inside a sub-menu is
/// named "Sub-menu › Command" so "Left" reads as "Align & indent › Left".
fn collect(items: &[Item], path: &str, out: &mut Vec<(String, &'static str)>) {
    for item in items {
        match item {
            Item::Cmd(label, _, _, keys) | Item::Toggle(label, _, _, keys) if !keys.is_empty() => {
                let name = if path.is_empty() { (*label).to_string() } else { format!("{path} › {label}") };
                if !out.iter().any(|(n, k)| *n == name && k == keys) {
                    out.push((name, keys));
                }
            }
            Item::Sub(label, sub) => {
                let inner = if path.is_empty() { (*label).to_string() } else { format!("{path} › {label}") };
                collect(sub, &inner, out);
            }
            _ => {}
        }
    }
}

/// The window's rows. `menus` is shell::MENUS.
pub fn groups(menus: &[(&str, &[Item])]) -> Vec<ShortcutGroup> {
    let mut groups: Vec<ShortcutGroup> = menus
        .iter()
        .map(|(menu, items)| {
            let mut list = Vec::new();
            collect(items, "", &mut list);
            ShortcutGroup { title: (*menu).to_string(), rows: list.into_iter().map(|(name, keys)| Shortcut::new(name, keys)).collect() }
        })
        .collect();
    let typing = TEXT_EDITING.iter().map(|(name, keys)| Shortcut::new(*name, keys)).collect();
    groups.push(ShortcutGroup { title: "Text editing".into(), rows: typing });
    groups
}

#[derive(Default)]
pub struct Shortcuts {
    pub open: bool,
    window: ShortcutsWindow,
}

impl Shortcuts {
    /// Draws the window when open. `menus` is shell::MENUS.
    pub fn ui(&mut self, ctx: &egui::Context, menus: &[(&str, &[Item])]) {
        self.window.open = self.open;
        let look = Look::pick(crate::theme::is_dark());
        let shown = self.window.ui(ctx, look, || groups(menus), &|name, _| crate::icons::icon(name));
        self.open = self.window.open;
        for (name, rect) in &shown.targets {
            crate::shell::target(ctx, name, *rect);
        }
    }
}
