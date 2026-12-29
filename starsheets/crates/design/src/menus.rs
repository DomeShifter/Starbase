//! Card 639: the menu rows that Docs, Sheets and Slides share, written once: name, icon, keys and the
//! sentence that explains it. Each app keeps its own table of rows and its own commands; a shared row in
//! it is named from here (`Cmd(menus::SEARCH.name, …, menus::SEARCH.keys)`), and the app's icon lookup
//! asks [`icon`] first. [`check`] is what each app's test runs over its own menus.

/// One menu row that means the same in every app.
#[derive(Debug, PartialEq, Eq)]
pub struct Shared {
    pub name: &'static str,
    /// A Material Symbols name, in every app's icon files. Empty for a setting: that has its tick there.
    pub icon: &'static str,
    /// The keys as a menu shows them ("Ctrl+/"), or nothing.
    pub keys: &'static str,
    /// What it does, in one sentence.
    pub tip: &'static str,
}

const fn row(name: &'static str, icon: &'static str, keys: &'static str, tip: &'static str) -> Shared {
    Shared { name, icon, keys, tip }
}

// File
pub const OPEN: Shared = row("Open", "folder_open", "Ctrl+O", "Shows your files, to open another one.");
pub const MAKE_COPY: Shared = row("Make a copy", "content_copy", "", "Saves a second copy of this file under a new name.");
pub const SHARE: Shared = row("Share", "share", "", "Chooses who can see or change this file.");
pub const DOWNLOAD: Shared = row("Download", "download", "", "Saves this file on your computer, in the format you choose.");
pub const RENAME: Shared = row("Rename", "drive_file_rename_outline", "", "Gives this file another name.");
pub const BIN: Shared = row("Move to bin", "delete", "", "Moves this file to the bin, where you can get it back.");
pub const HISTORY: Shared = row("Version history", "history", "Ctrl+Alt+Shift+H", "Shows earlier versions of this file.");
pub const SETTINGS: Shared = row("Settings", "settings", "", "Changes how Starbase looks and works for you.");
pub const PRINT: Shared = row("Print", "print", "Ctrl+P", "Prints this file.");
// Edit
pub const UNDO: Shared = row("Undo", "undo", "Ctrl+Z", "Takes back the last change.");
pub const REDO: Shared = row("Redo", "redo", "Ctrl+Y", "Makes the change again that you took back.");
pub const CUT: Shared = row("Cut", "content_cut", "Ctrl+X", "Takes away what is selected and keeps it for pasting.");
pub const COPY: Shared = row("Copy", "content_copy", "Ctrl+C", "Copies what is selected.");
pub const PASTE: Shared = row("Paste", "content_paste", "Ctrl+V", "Puts in what you copied or cut last.");
pub const PASTE_PLAIN: Shared =
    row("Paste without formatting", "content_paste_go", "Ctrl+Shift+V", "Puts in the words you copied, in the look of the text around them.");
pub const SELECT_ALL: Shared = row("Select all", "select_all", "Ctrl+A", "Selects everything here.");
pub const FIND_REPLACE: Shared = row("Find and replace", "find_replace", "Ctrl+H", "Finds words, and changes them if you like.");
// View
pub const SHOW_RULER: Shared = row("Show ruler", "", "", "Shows or hides the ruler along the page.");
pub const ZOOM_IN: Shared = row("Zoom in", "zoom_in", "Ctrl++", "Shows everything larger.");
pub const ZOOM_OUT: Shared = row("Zoom out", "zoom_out", "Ctrl+-", "Shows everything smaller.");
pub const SHOW_MENUS: Shared = row("Show the menus", "", "Ctrl+Shift+F", "Shows or hides the file's name and the menus.");
pub const FULL_SCREEN: Shared = row("Full screen", "fullscreen", "F11", "Fills the whole screen with this window, or goes back.");
// Insert
pub const IMAGE: Shared = row("Image", "image", "", "Puts in a picture.");
pub const TABLE: Shared = row("Table", "table", "", "Puts in a table.");
pub const CHART: Shared = row("Chart", "insert_chart", "", "Puts in a chart.");
pub const LINK: Shared = row("Link", "link", "Ctrl+K", "Makes a link of what is selected.");
pub const COMMENT: Shared = row("Comment", "add_comment", "Ctrl+Alt+M", "Writes a comment about what is selected.");
pub const SPECIAL_CHARACTERS: Shared = row("Special characters", "special_character", "", "Puts in a character that isn't on your keyboard.");
// Format
pub const TEXT: Shared = row("Text", "format_bold", "", "Bold, italic and other looks of the letters.");
pub const ALIGN: Shared = row("Align and indent", "format_align_left", "", "Where the lines of a paragraph start and end.");
pub const LINE_SPACING: Shared = row("Line and paragraph spacing", "format_line_spacing", "", "The space between lines and between paragraphs.");
pub const LISTS: Shared = row("Bullets and numbering", "format_list_numbered", "", "Makes a list, with signs or numbers.");
pub const CLEAR_FORMATTING: Shared = row("Clear formatting", "format_clear", "Ctrl+\\", "Gives the selected text its plain look back.");
pub const BOLD: Shared = row("Bold", "format_bold", "Ctrl+B", "Makes the selected text bold.");
pub const ITALIC: Shared = row("Italic", "format_italic", "Ctrl+I", "Makes the selected text italic.");
pub const UNDERLINE: Shared = row("Underline", "format_underlined", "Ctrl+U", "Underlines the selected text.");
pub const STRIKETHROUGH: Shared = row("Strikethrough", "strikethrough_s", "Ctrl+Shift+X", "Draws a line through the selected text.");
pub const SUPERSCRIPT: Shared = row("Superscript", "superscript", "Ctrl+.", "Makes the selected text small and high.");
pub const SUBSCRIPT: Shared = row("Subscript", "subscript", "Ctrl+,", "Makes the selected text small and low.");
pub const LEFT: Shared = row("Left", "format_align_left", "Ctrl+Shift+L", "Lines the text up on the left.");
pub const CENTRE: Shared = row("Centre", "format_align_center", "Ctrl+Shift+E", "Puts the text in the middle.");
pub const RIGHT: Shared = row("Right", "format_align_right", "Ctrl+Shift+R", "Lines the text up on the right.");
pub const JUSTIFIED: Shared = row("Justified", "format_align_justify", "Ctrl+Shift+J", "Lines the text up on both sides.");
pub const INDENT_MORE: Shared = row("Increase indent", "format_indent_increase", "Ctrl+]", "Moves the paragraph in.");
pub const INDENT_LESS: Shared = row("Decrease indent", "format_indent_decrease", "Ctrl+[", "Moves the paragraph out.");
pub const BULLETS: Shared = row("Bulleted list", "format_list_bulleted", "", "Makes a list with a sign before each line.");
pub const NUMBERS: Shared = row("Numbered list", "format_list_numbered", "", "Makes a list with a number before each line.");
// Help
pub const SEARCH: Shared = row("Search the menus", "search", "Alt+/", "Finds a menu item by its name or by what it does.");
pub const SHORTCUTS: Shared = row("Keyboard shortcuts", "keyboard", "Ctrl+/", "Lists the keyboard shortcuts, with a box to search them.");
pub const ABOUT: Shared = row(crate::about::TITLE, "info", "", "Shows the version of Starbase, its page on GitHub and the open-source licences.");

/// The shared rows of each menu, in the order of the menu; a sub-menu goes by its path. An app's own rows
/// stand between them. New and Page setup aren't here: a document, a spreadsheet and a slide differ in both.
pub const ALL: &[(&str, &[&Shared])] = &[
    ("File", &[&OPEN, &MAKE_COPY, &SHARE, &DOWNLOAD, &RENAME, &BIN, &HISTORY, &SETTINGS, &PRINT]),
    ("Edit", &[&UNDO, &REDO, &CUT, &COPY, &PASTE, &PASTE_PLAIN, &SELECT_ALL, &FIND_REPLACE]),
    ("View", &[&SHOW_RULER, &ZOOM_IN, &ZOOM_OUT, &SHOW_MENUS, &FULL_SCREEN]),
    ("Insert", &[&IMAGE, &TABLE, &CHART, &LINK, &COMMENT, &SPECIAL_CHARACTERS]),
    ("Format", &[&TEXT, &ALIGN, &LINE_SPACING, &LISTS, &CLEAR_FORMATTING]),
    ("Format › Text", &[&BOLD, &ITALIC, &UNDERLINE, &STRIKETHROUGH, &SUPERSCRIPT, &SUBSCRIPT]),
    ("Format › Align and indent", &[&LEFT, &CENTRE, &RIGHT, &JUSTIFIED, &INDENT_MORE, &INDENT_LESS]),
    ("Format › Bullets and numbering", &[&BULLETS, &NUMBERS]),
    ("Help", &[&SEARCH, &SHORTCUTS, &ABOUT]),
];

/// Where an app shows other keys for a shared row than the others do: app, menu, row, its keys, and why.
pub const EXCEPTIONS: &[(&str, &str, &str, &str, &str)] = &[
    ("Docs", "View", ZOOM_IN.name, "", "with that key the browser zooms the whole page"),
    ("Docs", "View", ZOOM_OUT.name, "", "with that key the browser zooms the whole page"),
    ("Docs", "Format › Align and indent", LEFT.name, "Ctrl+L", "its engine's key, and Word's"),
    ("Docs", "Format › Align and indent", CENTRE.name, "Ctrl+E", "its engine's key, and Word's"),
    ("Docs", "Format › Align and indent", RIGHT.name, "Ctrl+R", "its engine's key, and Word's"),
    ("Docs", "Format › Align and indent", JUSTIFIED.name, "Ctrl+J", "its engine's key, and Word's"),
    ("Docs", "Format › Bullets and numbering", BULLETS.name, "Ctrl+Shift+8", "its own key; Sheets and Slides have none"),
    ("Docs", "Format › Bullets and numbering", NUMBERS.name, "Ctrl+Shift+7", "its own key; Sheets and Slides have none"),
    ("Sheets", "Format › Text", STRIKETHROUGH.name, "Alt+Shift+5", "its own key, as in Google Sheets"),
    ("Slides", "Format", CLEAR_FORMATTING.name, "Ctrl+Space", "its engine's key, and PowerPoint's"),
    ("Slides", "Format › Text", SUPERSCRIPT.name, "", "its engine has another key, which is also the browser's zoom"),
    ("Slides", "Format › Text", SUBSCRIPT.name, "", "its engine has another key"),
    ("Slides", "Format › Align and indent", INDENT_MORE.name, "", "that key makes the text larger there"),
    ("Slides", "Format › Align and indent", INDENT_LESS.name, "", "that key makes the text smaller there"),
];

/// The keys `app` shows for the shared row `s` of `menu`.
pub fn keys(app: &str, menu: &str, s: &Shared) -> &'static str {
    EXCEPTIONS.iter().find(|e| (e.0, e.1, e.2) == (app, menu, s.name)).map_or(s.keys, |e| e.3)
}

fn shared(menu: &str) -> &'static [&'static Shared] {
    ALL.iter().find(|(m, _)| *m == menu).map_or(&[], |(_, rows)| rows)
}

/// The icon of the shared row called `name` in `menu` (a sub-menu by its path, "Format › Text"). The menu
/// counts: "Left" in Format lines up words, in Slides' Arrange it moves shapes.
pub fn icon(menu: &str, name: &str) -> Option<&'static str> {
    shared(menu).iter().find(|r| r.name == name && !r.icon.is_empty()).map(|r| r.icon)
}

/// One row of an app's menu, as that app shows it, for [`check`].
#[derive(Clone, Copy, Debug)]
pub enum Seen<'a> {
    Row {
        name: &'a str,
        icon: Option<&'a str>,
        keys: &'a str,
    },
    /// A setting, ticked while it is on.
    Tick {
        name: &'a str,
        keys: &'a str,
    },
    /// A row that opens a sub-menu.
    Sub {
        name: &'a str,
        icon: Option<&'a str>,
    },
    Line,
}

impl<'a> Seen<'a> {
    fn name(&self) -> Option<&'a str> {
        match *self {
            Seen::Row { name, .. } | Seen::Tick { name, .. } | Seen::Sub { name, .. } => Some(name),
            Seen::Line => None,
        }
    }
}

/// What is wrong with `app`'s `menu` (a sub-menu by its path): a shared row with its own icon or keys, out
/// of order, twice or left out, or a line that is first, last or double. `missing` holds the shared rows
/// this app has not got.
pub fn check(app: &str, menu: &str, rows: &[Seen], missing: &[&str]) -> Vec<String> {
    let mut bad = Vec::new();
    let mut at = Vec::new();
    for s in shared(menu) {
        let found: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| r.name() == Some(s.name)).map(|(i, _)| i).collect();
        match (found.as_slice(), missing.contains(&s.name)) {
            ([], false) => bad.push(format!("{menu}: \"{}\" is missing", s.name)),
            ([], true) => {}
            ([_, ..], true) => bad.push(format!("{menu}: \"{}\" is there, so take it off the list of missing rows", s.name)),
            ([one], false) => at.push(*one),
            ([_, _, ..], false) => bad.push(format!("{menu}: \"{}\" is there twice", s.name)),
        }
        let want = keys(app, menu, s);
        for i in found {
            let (icon, keys) = match rows[i] {
                Seen::Row { icon, keys, .. } => (icon.unwrap_or("none"), Some(keys)),
                Seen::Sub { icon, .. } => (icon.unwrap_or("none"), None),
                Seen::Tick { keys, .. } => ("", Some(keys)),
                Seen::Line => continue,
            };
            if icon != s.icon {
                let said = |i: &str| if i.is_empty() { "a tick".to_string() } else { format!("the icon {i}") };
                bad.push(format!("{menu}: \"{}\" has {}, not {}", s.name, said(icon), said(s.icon)));
            }
            if let Some(keys) = keys.filter(|k| *k != want) {
                bad.push(format!("{menu}: \"{}\" shows the keys \"{keys}\", not \"{want}\"", s.name));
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
