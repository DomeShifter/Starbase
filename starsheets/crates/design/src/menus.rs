//! Card 639: the menu rows that Docs, Sheets and Slides share, written once: name, icon, keys and the
//! sentence that explains it. Each app keeps its own table of rows and its own commands; a shared row in
//! it is named from here (`Cmd(menus::SEARCH.name, …, menus::SEARCH.keys)`), and the app's icon lookup
//! asks [`icon`] first. [`check`] is what each app's test runs over its own menus.

/// One menu row that means the same in every app.
#[derive(Debug, PartialEq, Eq)]
pub struct Shared {
    pub name: &'static str,
    /// A Material Symbols name, in every app's icon files.
    pub icon: &'static str,
    /// The keys as a menu shows them ("Ctrl+/"), or nothing.
    pub keys: &'static str,
    /// What it does, in one sentence.
    pub tip: &'static str,
}

pub const SEARCH: Shared =
    Shared { name: "Search the menus", icon: "search", keys: "Alt+/", tip: "Finds a menu item by its name or by what it does." };
pub const SHORTCUTS: Shared =
    Shared { name: "Keyboard shortcuts", icon: "keyboard", keys: "Ctrl+/", tip: "Lists the keyboard shortcuts, with a box to search them." };
pub const ABOUT: Shared = Shared {
    name: crate::about::TITLE,
    icon: "info",
    keys: "",
    tip: "Shows the version of Starbase, its page on GitHub and the open-source licences.",
};

/// The shared rows of each menu, in the order of the menu. An app's own rows stand between them.
pub const ALL: &[(&str, &[&Shared])] = &[("Help", &[&SEARCH, &SHORTCUTS, &ABOUT])];

/// The icon of the shared row called `name`.
pub fn icon(name: &str) -> Option<&'static str> {
    ALL.iter().flat_map(|(_, rows)| rows.iter()).find(|r| r.name == name).map(|r| r.icon)
}

/// One row of an app's menu, as that app shows it, for [`check`].
#[derive(Clone, Copy, Debug)]
pub enum Seen<'a> {
    Row { name: &'a str, icon: Option<&'a str>, keys: &'a str },
    Line,
}

/// What is wrong with an app's `menu`: a shared row with its own icon or keys, out of order, twice or
/// left out, or a line that is first, last or double. `missing` holds the shared rows this app has not got.
pub fn check(menu: &str, rows: &[Seen], missing: &[&str]) -> Vec<String> {
    let mut bad = Vec::new();
    let shared: &[&Shared] = ALL.iter().find(|(m, _)| *m == menu).map_or(&[], |(_, s)| s);
    let mut at = Vec::new();
    for s in shared {
        let found: Vec<usize> =
            rows.iter().enumerate().filter(|(_, r)| matches!(r, Seen::Row { name, .. } if *name == s.name)).map(|(i, _)| i).collect();
        match (found.as_slice(), missing.contains(&s.name)) {
            ([], false) => bad.push(format!("{menu}: \"{}\" is missing", s.name)),
            ([], true) => {}
            ([_, ..], true) => bad.push(format!("{menu}: \"{}\" is there, so take it off the list of missing rows", s.name)),
            ([one], false) => at.push(*one),
            ([_, _, ..], false) => bad.push(format!("{menu}: \"{}\" is there twice", s.name)),
        }
        for i in found {
            let Seen::Row { icon, keys, .. } = rows[i] else { continue };
            if icon != Some(s.icon) {
                bad.push(format!("{menu}: \"{}\" has the icon {icon:?}, not \"{}\"", s.name, s.icon));
            }
            if keys != s.keys {
                bad.push(format!("{menu}: \"{}\" shows the keys \"{keys}\", not \"{}\"", s.name, s.keys));
            }
        }
    }
    if at.windows(2).any(|w| w[0] > w[1]) {
        bad.push(format!("{menu}: the shared rows are not in the shared order"));
    }
    let line = |r: Option<&Seen>| matches!(r, Some(Seen::Line));
    if line(rows.first()) || line(rows.last()) || rows.windows(2).any(|w| line(w.first()) && line(w.last())) {
        bad.push(format!("{menu}: a line is first, last or double"));
    }
    bad
}

/// For the apps' tests of the keys they show: what a browser sends when `keys` ("Ctrl+Shift+V") are pressed
/// and let go. Copy, cut and paste come as events of their own there. None for a text that names no key.
pub fn press(keys: &str) -> Option<Vec<egui::Event>> {
    use egui::{Event, Key, Modifiers};
    let mut modifiers = Modifiers::NONE;
    let mut key = None;
    for part in crate::ui::keys_of(keys) {
        match part {
            "Ctrl" => modifiers |= Modifiers::COMMAND | Modifiers::CTRL,
            "Alt" => modifiers |= Modifiers::ALT,
            "Shift" => modifiers |= Modifiers::SHIFT,
            "←" => key = Some(Key::ArrowLeft),
            "→" => key = Some(Key::ArrowRight),
            "↑" => key = Some(Key::ArrowUp),
            "↓" => key = Some(Key::ArrowDown),
            "~" => key = Some(Key::Backtick),
            "Page Down" => key = Some(Key::PageDown),
            "Page Up" => key = Some(Key::PageUp),
            name => key = Some(Key::from_name(name)?),
        }
    }
    let key = key?;
    let own = match key {
        _ if !modifiers.command || modifiers.alt => None,
        Key::C if !modifiers.shift => Some(Event::Copy),
        Key::X if !modifiers.shift => Some(Event::Cut),
        Key::V => Some(Event::Paste("pasted".into())),
        _ => None,
    };
    let press = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
    Some(own.map_or_else(|| vec![press(true), press(false)], |e| vec![e]))
}

#[cfg(test)]
#[path = "menus_tests.rs"]
mod tests;
