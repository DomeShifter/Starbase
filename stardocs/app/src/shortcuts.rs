//! Help › Keyboard shortcuts (Ctrl+/): the rows Docs puts in the window every app shares (card 639): every
//! menu command that has a shortcut, grouped by its menu, plus the usual text-editing keys that no menu lists.

use starbase_design::ui::{Look, Shortcut, ShortcutGroup, ShortcutsWindow, is_typing};

use wordcraft_ui_egui::WordApp;

use crate::shell::Item;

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
    /// Frames in which the page may still take the keyboard back.
    give_back: u8,
    /// What was typed before the page had it: it comes as soon as the page reads keys again.
    late: Vec<egui::Event>,
}

impl Shortcuts {
    /// Draws the window when open. `menus` is shell::MENUS.
    pub fn ui(&mut self, app: &mut WordApp, ctx: &egui::Context, menus: &[(&str, &[Item])]) {
        let was = self.window.open;
        self.window.open = self.open;
        let look = Look::pick(crate::theme::is_dark());
        let shown = self.window.ui(ctx, look, || groups(menus), &|name, _| crate::icons::icon(name));
        self.open = self.window.open;
        self.give_back(app, ctx, was);
        for (name, rect) in &shown.targets {
            crate::shell::target(ctx, name, *rect);
        }
    }

    /// After the window closed. Not in that same frame: egui still lets nothing under it have the keyboard,
    /// and the page's wish would be used up. The page reads keys from the frame after it got the keyboard;
    /// what is typed until then waits here, or somebody who types on at once would lose it.
    fn give_back(&mut self, app: &mut WordApp, ctx: &egui::Context, was: bool) {
        if self.open {
            self.give_back = 0;
        } else if was {
            self.give_back = 5;
        } else if self.give_back == 0 {
            return;
        } else {
            self.give_back -= 1;
            if ctx.memory(|m| m.focused()).is_none() {
                app.canvas.want_focus = true;
            }
        }
        let page = app.canvas.focused || ctx.text_edit_focused();
        // The page, or a box that had the keyboard before, reads them now. A window that is opened again too.
        if self.open || self.give_back == 0 || (page && !was) {
            self.give_back = 0;
            let mut late = std::mem::take(&mut self.late);
            if !late.is_empty() {
                ctx.input_mut(|i| {
                    late.append(&mut i.events);
                    i.events = late;
                });
            }
            return;
        }
        ctx.input_mut(|i| {
            let (typed, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut i.events).into_iter().partition(is_typing);
            i.events = rest;
            self.late.extend(typed);
        });
        ctx.request_repaint();
    }
}
