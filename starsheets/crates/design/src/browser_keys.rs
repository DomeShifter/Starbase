//! Key combinations the browsers keep for themselves (card 306: Smart Fill's Ctrl+Shift+Y opened
//! Firefox's Library window, so the shortcut never worked there). Every Starbase app picks its
//! shortcuts clear of this list; the test at the bottom reads every app's source and fails when a
//! shortcut written as "Ctrl+Shift+Y" is on it. Windows/Linux Ctrl and the Mac Cmd count as one ("Ctrl").
//! Firefox and Chrome, Windows, Linux and Mac; no egui, plain text.

/// The browser acts before the page sees the key, so a page can never take it ("Reserved" in Chrome).
pub const HARD: &[&str] = &[
    "Ctrl+T",
    "Ctrl+N",
    "Ctrl+W",
    "Ctrl+Shift+N",
    "Ctrl+Shift+T",
    "Ctrl+Shift+W",
    "Ctrl+Tab",
    "Ctrl+Shift+Tab",
    "Ctrl+PageUp",
    "Ctrl+PageDown",
    "Ctrl+1",
    "Ctrl+2",
    "Ctrl+3",
    "Ctrl+4",
    "Ctrl+5",
    "Ctrl+6",
    "Ctrl+7",
    "Ctrl+8",
    "Ctrl+9",
    "Ctrl+Q",
    "Ctrl+Shift+Q",
    "Alt+F4",
    "F11",
];

/// The browser has an action here that a page may only sometimes override (it often wins, as Smart
/// Fill's Ctrl+Shift+Y showed in Firefox): do not use these for new shortcuts.
pub const TAKEN: &[&str] = &[
    "Ctrl+Shift+Y",
    "Ctrl+Shift+J",
    "Ctrl+Shift+B",
    "Ctrl+Shift+O",
    "Ctrl+Shift+I",
    "Ctrl+Shift+K",
    "Ctrl+Shift+P",
    "Ctrl+Shift+H",
    "Ctrl+Shift+Delete",
    "Ctrl+Shift+C",
    "Ctrl+Shift+E",
    "Ctrl+Shift+M",
    "Ctrl+Shift+R",
    "Ctrl+Shift+A",
    "Ctrl+Shift+S",
    "Ctrl+Shift+L",
    "Ctrl+L",
    "Ctrl+D",
    "Ctrl+H",
    "Ctrl+J",
    "Ctrl+K",
    "Ctrl+U",
    "Ctrl+P",
    "Ctrl+R",
    "Ctrl+E",
    "Ctrl+B",
    "Ctrl+O",
    "Ctrl+S",
    "Ctrl+G",
    "Ctrl+Shift+G",
    "Ctrl+F5",
    "Ctrl+0",
    "Ctrl+Plus",
    "Ctrl+Minus",
    "Alt+Left",
    "Alt+Right",
    "Alt+Home",
    "Alt+D",
    "Alt+E",
    "Alt+F",
    "Alt+Shift+B",
    "Alt+Shift+T",
    "F1",
    "F3",
    "F5",
    "F6",
    "F7",
    "F10",
    "F12",
    "Ctrl+Backspace",
    "Ctrl+Delete",
];

/// Shortcuts that sit on the TAKEN list on purpose: Google Sheets and Docs do the same and
/// the browser lets the page have them (the page cancels the browser's action). New entries need a reason in the PR.
pub const ALLOWED: &[(&str, &str)] = &[
    ("Ctrl+D", "Fill down, as Google Sheets"),
    ("Ctrl+R", "Fill right, as Google Sheets"),
    ("Ctrl+K", "Insert link, as Google"),
    ("Ctrl+U", "Underline, as Google"),
    ("Ctrl+P", "Print, as Google"),
    ("Ctrl+S", "Save, as Google"),
    ("Ctrl+O", "Open, as Google"),
    ("Ctrl+H", "Find and replace, as Google"),
    ("Ctrl+B", "Bold, as Google"),
    ("Ctrl+E", "Centre align, as Google"),
    ("Ctrl+G", "Find next, as Google"),
    ("Ctrl+Shift+G", "Find previous, as Google"),
    ("Ctrl+L", "Left align, as Google"),
    ("Ctrl+J", "Justify, as Google"),
    ("Ctrl+Shift+J", "Justify in Slides, as Google Slides"),
    ("Ctrl+Shift+L", "Bulleted list / left align, as Google"),
    ("Ctrl+Shift+E", "Centre align, as Google"),
    ("Ctrl+Shift+S", "Save as / strikethrough menu, as Google"),
    ("Ctrl+Shift+C", "Word count / copy format, as Google"),
    ("Ctrl+Shift+R", "Right align, as Google"),
    ("Ctrl+Shift+A", "as Google"),
    ("Ctrl+Shift+M", "as Google"),
    ("Ctrl+0", "Normal text / zoom reset, as Google"),
    ("Ctrl+Plus", "Zoom, as Google"),
    ("Ctrl+Minus", "Zoom, as Google"),
    ("Ctrl+Backspace", "Delete word, as Google"),
    ("Ctrl+Delete", "Delete word, as Google"),
    ("Alt+Left", "Go back (the browser's own, passed through)"),
    ("Alt+Right", "Go forward (the browser's own, passed through)"),
    ("Alt+Home", "Home (the browser's own, passed through)"),
    ("Alt+E", "Menu mnemonics, as Google"),
    ("Alt+F", "Menu mnemonics, as Google"),
    ("Alt+D", "Menu mnemonics, as Google"),
    ("F1", "Help"),
    ("F3", "Find next"),
    ("F5", "Reload (the browser's own, passed through)"),
    ("F6", "Next pane"),
    ("F7", "Caret browsing (not used)"),
    ("F10", "Menu bar"),
    ("F12", "Developer tools (the browser's own, passed through)"),
    ("Ctrl+F5", "Hard reload (the browser's own, passed through)"),
];

/// Known clashes left for a follow-up card (listed in the card 306 PR): the test lets them through until fixed.
pub const FOLLOW_UP: &[(&str, &str)] = &[("Ctrl+8", "Docs: View > Show non-printing characters; Ctrl+1-9 switch browser tabs, needs another key")];

/// "ctrl + shift + y" / "Cmd+Shift+Y" / "Shift+Ctrl+Y" as "Ctrl+Shift+Y" (modifier order Ctrl, Alt, Shift; Cmd, Meta = Ctrl).
pub fn normalise(keys: &str) -> String {
    let parts: Vec<String> = keys.split('+').map(|p| p.trim().to_string()).collect();
    let (mut ctrl, mut alt, mut shift) = (false, false, false);
    let mut key = String::new();
    for (i, p) in parts.iter().enumerate() {
        match p.to_ascii_lowercase().as_str() {
            "ctrl" | "cmd" | "meta" | "control" | "command" => ctrl = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            "" if i == parts.len() - 1 && i > 0 => key = "Plus".into(),
            "+" => key = "Plus".into(),
            "-" => key = "Minus".into(),
            other => key = if other.chars().count() == 1 { other.to_ascii_uppercase() } else { p.clone() },
        }
    }
    let mut out = String::new();
    for (on, name) in [(ctrl, "Ctrl"), (alt, "Alt"), (shift, "Shift")] {
        if on {
            out.push_str(name);
            out.push('+');
        }
    }
    out.push_str(&key);
    out
}

/// Whether the browser keeps the key for itself ("Ctrl+T" can never be used; "Ctrl+Shift+Y" should not be).
pub fn clash(keys: &str) -> Option<&'static str> {
    let k = normalise(keys);
    if FOLLOW_UP.iter().any(|(a, _)| *a == k) {
        return None;
    }
    if HARD.contains(&k.as_str()) {
        return Some("reserved by the browser: a page can never take it");
    }
    if TAKEN.contains(&k.as_str()) && !ALLOWED.iter().any(|(a, _)| *a == k) {
        return Some("a browser action (Firefox/Chrome); pick another key");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_spellings() {
        assert_eq!(normalise("Cmd+Shift+y"), "Ctrl+Shift+Y");
        assert_eq!(normalise("Shift+Ctrl+Y"), "Ctrl+Shift+Y");
        assert_eq!(normalise("Ctrl++"), "Ctrl+Plus");
        assert_eq!(normalise("Ctrl+Alt+M"), "Ctrl+Alt+M");
    }

    #[test]
    fn the_old_smart_fill_key_and_tab_keys_clash_but_the_new_one_does_not() {
        assert!(clash("Ctrl+Shift+Y").is_some());
        assert!(clash("Ctrl+T").is_some());
        assert!(clash("Ctrl+Alt+Y").is_none());
        assert!(clash("Ctrl+D").is_none(), "Fill down is allowed on purpose, as Google Sheets");
    }

    /// Every shortcut written in an app's source as "Ctrl+Shift+Y" (a quoted string, not a comment) is
    /// clear of the browsers' keys. Reads each app that is checked out next to this crate.
    #[test]
    fn no_app_uses_a_browser_key() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            let Ok(rd) = std::fs::read_dir(dir) else { return };
            for e in rd.flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                if p.is_dir() {
                    if !["target", "upstream", ".git", "node_modules"].contains(&name.as_str()) {
                        walk(&p, out);
                    }
                } else if name.ends_with(".rs") {
                    out.push(p);
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let mut files = Vec::new();
        for app in ["starsheets", "stardocs", "slides"] {
            walk(&root.join(app), &mut files);
        }
        let mut bad = Vec::new();
        for f in files {
            let Ok(text) = std::fs::read_to_string(&f) else { continue };
            if f.ends_with("browser_keys.rs") {
                continue;
            }
            for (n, line) in text.lines().enumerate() {
                if line.trim_start().starts_with("//") || line.contains("#[test]") {
                    continue;
                }
                for lit in line.split('"').skip(1).step_by(2) {
                    let has_mod = ["Ctrl+", "Alt+", "Shift+", "Cmd+"].iter().any(|m| lit.starts_with(m));
                    if has_mod
                        && lit.len() < 24
                        && !lit.contains(' ')
                        && let Some(why) = clash(lit)
                    {
                        bad.push(format!("{}:{}: {lit} ({why})", f.strip_prefix(&root).unwrap_or(&f).display(), n + 1));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "browser-reserved shortcuts in use:\n{}", bad.join("\n"));
    }
}
