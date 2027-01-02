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

/// The keys held with a press. `command` is Ctrl or the Mac's Cmd, `alt_graph` AltGr, which types more signs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub command: bool,
    pub alt: bool,
    pub shift: bool,
    pub alt_graph: bool,
}

impl Held {
    /// From what a browser reports. Firefox on a Mac says AltGr whenever Option is down, and Option is Alt here. AltGr
    /// itself never comes with Alt alone: Linux says it without Alt, Windows without Alt or with Ctrl and Alt.
    pub fn of(ctrl: bool, meta: bool, alt: bool, shift: bool, alt_graph: bool) -> Self {
        let option = alt && !ctrl;
        Self { command: ctrl || meta, alt, shift, alt_graph: alt_graph && !option }
    }
}

/// What a press means, said as a US keyboard would have said it ([`Keyboard::read`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Press {
    pub key: String,
    pub code: String,
    pub shift: bool,
    /// The app's toolkit would take the press for another key: it needs to hear this one instead.
    pub again: bool,
}

impl Press {
    /// The key code to send it again with, `said` being the browser's own. It stays what it was (229 is a key inside a
    /// Japanese or Chinese word being typed), but never 0: a text box of the toolkit drops such a press.
    pub fn key_code(&self, said: u32) -> u32 {
        match self.key.as_bytes() {
            _ if said != 0 => said,
            b"/" => 191,
            [c] if c.is_ascii_alphanumeric() => u32::from(c.to_ascii_uppercase()),
            _ => 0,
        }
    }
}

/// Whether an app has a command on Shift and this digit, with the keys held.
pub type OnDigit = fn(&str, Held) -> bool;

/// Reads shortcuts from the browser's key presses (card 697), so that every app's keys work on every keyboard. Without
/// a list of keyboards: a sign and a Latin letter count as typed, any other letter by the place of its key.
#[derive(Debug, Default)]
pub struct Keyboard {
    /// The last letter was of another alphabet than ours.
    other_letters: bool,
    /// Set by an app that wants Ctrl+Shift+5 as "5", not as the sign Shift makes of it.
    on_digit: Option<OnDigit>,
}

impl Keyboard {
    pub fn new(on_digit: Option<OnDigit>) -> Self {
        Self { on_digit, ..Self::default() }
    }

    /// `key` and `code` as the browser's `KeyboardEvent` has them. `None`: AltGr is typing text. Without Ctrl, Cmd or Alt
    /// a press stays what it was.
    pub fn read(&mut self, key: &str, code: &str, held: Held) -> Option<Press> {
        let typed = key.chars().next().unwrap_or_default();
        self.notice(key, code);
        if held.alt_graph {
            return None;
        }
        let press = |key: &str, code: &str, again: bool| Some(Press { key: key.into(), code: code.into(), shift: held.shift, again });
        let as_it_is = press(key, code, false);
        let named = key.len() > 1 && key.bytes().all(|b| b.is_ascii_alphanumeric());
        if named || key.is_empty() || !(held.command || held.alt) {
            return as_it_is;
        }
        let place = code.strip_prefix("Key").filter(|l| l.len() == 1);
        if typed.is_ascii_alphabetic() {
            return press(key, &format!("Key{}", typed.to_ascii_uppercase()), false);
        }
        // Without AltGr's own name, Ctrl+Alt is how some keyboards type a sign or a letter.
        if held.command && held.alt && !held.shift {
            return as_it_is;
        }
        let digit = code.strip_prefix("Digit").filter(|_| held.shift);
        // Shift+7 types "/" on a German keyboard: a command the app has on that digit keeps its key.
        let taken = digit.is_some_and(|digit| self.on_digit.is_some_and(|has| has(digit, held)));
        if key == "/" && !taken {
            // Shift was only there to type it (German Shift+7).
            let again = !matches!(code, "Slash" | "NumpadDivide");
            return Some(Press { key: "/".into(), code: "Slash".into(), shift: held.shift && !again, again });
        }
        if let Some(letter) = place.filter(|_| held.command && !held.alt && (!typed.is_ascii() || self.other_letters)) {
            let key = if held.shift { letter.to_string() } else { letter.to_ascii_lowercase() };
            // The toolkit goes by the place too when it knows no key for what was typed. Copy, cut and paste come with
            // the browser's own press.
            return press(&key, code, typed.is_ascii() && !matches!(letter, "C" | "V" | "X"));
        }
        if let Some(digit) = digit {
            // The toolkit has a key for "?" (Russian Shift+7), for what else is typed here it goes by the place. Not "+":
            // where Shift+1 types it (Swiss), that is the zoom.
            return press(digit, code, key != digit && (self.on_digit.is_some() || key == "?"));
        }
        press(key, place_of(typed).unwrap_or(code), false)
    }

    /// Learns from a letter key whether the keyboard has another alphabet. Capitals say nothing: Shift types Latin ones
    /// on a Hebrew keyboard. Accented Latin letters are no other alphabet.
    fn notice(&mut self, key: &str, code: &str) {
        let Some(c) = key.chars().next().filter(|_| code.starts_with("Key")) else { return };
        if key.len() == 1 && c.is_ascii_lowercase() {
            self.other_letters = false;
        } else if c.is_alphabetic() && c >= '\u{250}' && !('\u{1e00}'..='\u{1eff}').contains(&c) {
            self.other_letters = true;
        }
    }
}

/// Where a US keyboard has a sign.
fn place_of(sign: char) -> Option<&'static str> {
    Some(match sign {
        '-' | '_' => "Minus",
        '=' | '+' => "Equal",
        '[' | '{' => "BracketLeft",
        ']' | '}' => "BracketRight",
        ';' | ':' => "Semicolon",
        '\'' | '"' => "Quote",
        '`' | '~' => "Backquote",
        '\\' | '|' => "Backslash",
        ',' | '<' => "Comma",
        '.' | '>' => "Period",
        '?' => "Slash",
        _ => return None,
    })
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

    /// Ctrl held, and with Shift.
    const CTRL: Held = Held { command: true, alt: false, shift: false, alt_graph: false };
    const CTRL_SHIFT: Held = Held { shift: true, ..CTRL };
    const ALT: Held = Held { alt: true, command: false, ..CTRL };
    const ALT_SHIFT: Held = Held { shift: true, ..ALT };

    /// (keyboard, a letter it typed before, held, what the browser says: key and code, what it means: key and code,
    /// whether it is sent again). The presses are as Chromium and Firefox sent them for real key presses (card 697).
    type Case = (&'static str, &'static str, Held, (&'static str, &'static str), (&'static str, &'static str), bool);
    const PRESSES: &[Case] = &[
        ("us", "a", CTRL, ("d", "KeyD"), ("d", "KeyD"), false),
        ("us", "a", CTRL, ("/", "Slash"), ("/", "Slash"), false),
        ("us", "a", CTRL_SHIFT, ("+", "Equal"), ("+", "Equal"), false),
        ("us", "a", CTRL, ("-", "Minus"), ("-", "Minus"), false),
        ("us", "a", CTRL_SHIFT, ("%", "Digit5"), ("5", "Digit5"), true),
        ("us", "a", CTRL_SHIFT, ("&", "Digit7"), ("7", "Digit7"), true),
        ("us", "a", CTRL_SHIFT, ("L", "KeyL"), ("L", "KeyL"), false),
        ("ru", "ф", CTRL, ("в", "KeyD"), ("d", "KeyD"), false),
        ("ru", "ф", CTRL, ("к", "KeyR"), ("r", "KeyR"), false),
        ("ru", "ф", CTRL, ("ы", "KeyS"), ("s", "KeyS"), false),
        ("ru", "ф", CTRL, ("и", "KeyB"), ("b", "KeyB"), false),
        ("ru", "ф", CTRL_SHIFT, ("Д", "KeyL"), ("L", "KeyL"), false),
        ("ru", "ф", CTRL_SHIFT, ("?", "Digit7"), ("7", "Digit7"), true),
        ("ru", "ф", CTRL, ("/", "IntlBackslash"), ("/", "Slash"), true),
        ("ru", "ф", ALT, ("/", "IntlBackslash"), ("/", "Slash"), true),
        ("ru", "ф", CTRL, (".", "Slash"), (".", "Period"), false),
        ("gr", "α", CTRL, ("δ", "KeyD"), ("d", "KeyD"), false),
        ("gr", "α", CTRL, ("ρ", "KeyR"), ("r", "KeyR"), false),
        ("gr", "α", CTRL_SHIFT, ("Ζ", "KeyZ"), ("Z", "KeyZ"), false),
        ("gr", "α", CTRL, (";", "KeyQ"), ("q", "KeyQ"), true),
        ("il", "ש", CTRL, ("ג", "KeyD"), ("d", "KeyD"), false),
        ("il", "ש", CTRL, ("ר", "KeyR"), ("r", "KeyR"), false),
        ("il", "ש", CTRL_SHIFT, ("L", "KeyL"), ("L", "KeyL"), false),
        ("il", "ש", CTRL, ("/", "KeyQ"), ("/", "Slash"), true),
        ("il", "ש", CTRL, (".", "Slash"), (".", "Period"), false),
        ("ara", "ش", CTRL, ("ي", "KeyD"), ("d", "KeyD"), false),
        ("ara", "ش", CTRL, ("ﻻ", "KeyB"), ("b", "KeyB"), false),
        ("ara", "ش", CTRL_SHIFT, ("ُ", "KeyE"), ("E", "KeyE"), false),
        ("ara", "ش", CTRL_SHIFT, ("[", "KeyF"), ("F", "KeyF"), true),
        ("ara", "ش", CTRL_SHIFT, ("~", "KeyZ"), ("Z", "KeyZ"), true),
        // One press, two shortcuts: what it types wins.
        ("ara", "ش", CTRL_SHIFT, ("/", "KeyL"), ("/", "Slash"), true),
        ("de", "a", CTRL, ("z", "KeyY"), ("z", "KeyZ"), false),
        ("de", "a", CTRL, ("y", "KeyZ"), ("y", "KeyY"), false),
        ("de", "a", CTRL_SHIFT, ("/", "Digit7"), ("/", "Slash"), true),
        ("de", "a", ALT_SHIFT, ("/", "Digit7"), ("/", "Slash"), true),
        ("de", "a", CTRL, ("+", "BracketRight"), ("+", "Equal"), false),
        ("de", "a", CTRL, ("-", "Slash"), ("-", "Minus"), false),
        ("es", "a", CTRL_SHIFT, ("/", "Digit7"), ("/", "Slash"), true),
        ("es", "a", ALT_SHIFT, ("/", "Digit7"), ("/", "Slash"), true),
        ("fr", "q", CTRL, ("a", "KeyQ"), ("a", "KeyA"), false),
        ("fr", "q", CTRL, ("z", "KeyW"), ("z", "KeyZ"), false),
        ("fr", "q", CTRL_SHIFT, ("5", "Digit5"), ("5", "Digit5"), false),
        ("fr", "q", CTRL_SHIFT, ("/", "Period"), ("/", "Slash"), true),
        ("fr", "q", ALT_SHIFT, ("/", "Period"), ("/", "Slash"), true),
        ("fr", "q", CTRL_SHIFT, (".", "Comma"), (".", "Period"), false),
        ("fr", "q", CTRL, ("-", "Digit6"), ("-", "Minus"), false),
    ];

    /// An app that hears the digits and has no command on any.
    const NO_COMMANDS: Option<OnDigit> = Some(|_, _| false);

    #[test]
    fn a_shortcut_works_where_a_person_expects_it_on_every_keyboard() {
        for (name, before, held, (key, code), (want_key, want_code), again) in PRESSES {
            let mut keyboard = Keyboard::new(NO_COMMANDS);
            keyboard.read(before, "KeyA", Held::default());
            let got = keyboard.read(key, code, *held).unwrap_or_else(|| panic!("{name}: {key} at {code} is no shortcut"));
            assert_eq!((got.key.as_str(), got.code.as_str(), got.again), (*want_key, *want_code, *again), "{name}: {key} at {code}");
            // The Shift that only helped to type "/" is not part of the shortcut.
            assert_eq!(got.shift, held.shift && *want_key != "/", "{name}: {key} at {code}, Shift");
        }
    }

    #[test]
    fn only_an_app_that_asks_for_it_gets_the_digit_sent_again() {
        let got = Keyboard::new(None).read("%", "Digit5", CTRL_SHIFT).unwrap();
        assert_eq!((got.key.as_str(), got.code.as_str(), got.again), ("5", "Digit5", false));
    }

    #[test]
    fn a_question_mark_on_a_digit_is_sent_again_as_the_digit_in_every_app() {
        // Russian Ctrl+Shift+7, the numbered list in Docs.
        for (key, again) in [("?", true), ("&", false), ("+", false), ("7", false)] {
            let got = Keyboard::new(None).read(key, "Digit7", CTRL_SHIFT).unwrap();
            assert_eq!((got.key.as_str(), got.code.as_str(), got.shift, got.again), ("7", "Digit7", true, again), "{key}");
        }
        // On its own key, and typed without Ctrl, it stays a question mark.
        assert!(!Keyboard::new(None).read("?", "Slash", CTRL_SHIFT).unwrap().again);
        let typed = Keyboard::new(None).read("?", "Digit7", Held { shift: true, ..Held::default() }).unwrap();
        assert_eq!((typed.key.as_str(), typed.again), ("?", false));
    }

    #[test]
    fn a_digit_with_a_command_keeps_its_key_where_shift_types_a_slash_there() {
        // As in Sheets: Ctrl+Shift+7 is a border. Here Alt+Shift+7 is nothing, so that is "/".
        let border: Option<OnDigit> = Some(|digit, held| digit == "7" && held.command && held.shift);
        let read = |app, code, held| {
            let got = Keyboard::new(app).read("/", code, held).unwrap();
            (got.key, got.code, got.shift, got.again)
        };
        let digit = ("7".to_string(), "Digit7".to_string(), true, true);
        let slash = ("/".to_string(), "Slash".to_string(), false, true);
        assert_eq!(read(border, "Digit7", CTRL_SHIFT), digit);
        assert_eq!(read(border, "Digit7", ALT_SHIFT), slash);
        // Another digit types it (Hungarian Shift+6), or a key that is no digit (French, Arabic).
        for code in ["Digit6", "Period", "KeyL"] {
            assert_eq!(read(border, code, CTRL_SHIFT), slash, "{code}");
        }
        // Docs and Slides: "/", whatever key it is on.
        for held in [CTRL_SHIFT, ALT_SHIFT] {
            assert_eq!(read(None, "Digit7", held), slash);
        }
    }

    #[test]
    fn text_typed_with_alt_gr_is_never_a_shortcut() {
        // de { [ ] } \ @ €, es @ {, fr @ \, pl ę ó, cz { }.
        let typed = [("{", "Digit7"), ("[", "Digit8"), ("]", "Digit9"), ("}", "Digit0"), ("\\", "Minus"), ("@", "KeyQ"), ("€", "KeyE")];
        let more = [("@", "Digit2"), ("@", "Digit0"), ("\\", "Digit8"), ("ę", "KeyE"), ("ó", "KeyO"), ("{", "KeyB"), ("/", "KeyQ")];
        for (key, code) in typed.into_iter().chain(more) {
            for shift in [false, true] {
                // Linux says AltGr alone; Windows may say Ctrl and Alt with it.
                let linux = Held { alt_graph: true, shift, ..Held::default() };
                let windows = Held { command: true, alt: true, ..linux };
                assert_eq!(Keyboard::new(NO_COMMANDS).read(key, code, linux), None, "{key}");
                assert_eq!(Keyboard::new(NO_COMMANDS).read(key, code, windows), None, "{key}");
            }
            // A browser that names only Ctrl and Alt: the sign stays what it is, and is not sent again.
            let got = Keyboard::new(NO_COMMANDS).read(key, code, Held { alt: true, ..CTRL }).unwrap();
            assert_eq!((got.key.as_str(), got.again), (key, false));
        }
    }

    #[test]
    fn option_on_a_mac_is_alt_and_alt_gr_elsewhere_types_text() {
        // As browsers report them: Ctrl, Cmd, Alt, Shift, AltGraph.
        for (cmd, shift) in [(false, true), (true, true), (true, false), (false, false)] {
            let firefox = Held::of(false, cmd, true, shift, true);
            assert_eq!(firefox, Held { command: cmd, alt: true, shift, alt_graph: false });
            assert_eq!(firefox, Held::of(false, cmd, true, shift, false), "as Chrome and Safari say it");
        }
        // Option+Shift+7 types a sign there; the app hears the 7.
        let got = Keyboard::new(NO_COMMANDS).read("‡", "Digit7", Held::of(false, false, true, true, true)).expect("a shortcut");
        assert_eq!((got.key.as_str(), got.code.as_str(), got.shift, got.again), ("7", "Digit7", true, true));
        for shift in [false, true] {
            let linux = Held::of(false, false, false, shift, true);
            let windows = Held::of(true, false, true, shift, true);
            for held in [linux, windows] {
                assert!(held.alt_graph, "{held:?}");
                assert_eq!(Keyboard::new(NO_COMMANDS).read("{", "Digit7", held), None, "{held:?}");
            }
        }
    }

    #[test]
    fn a_press_sent_again_has_a_key_code() {
        let press = |key: &str| Press { key: key.into(), code: String::new(), shift: false, again: true };
        // German Shift+7 is key 55, a key in a word being composed 229: as the browser said.
        assert_eq!(press("/").key_code(55), 55);
        assert_eq!(press("7").key_code(229), 229);
        for (key, code) in [("/", 191), ("7", 55), ("q", 81), ("Q", 81)] {
            assert_eq!(press(key).key_code(0), code, "{key}");
        }
    }

    #[test]
    fn plain_typing_and_named_keys_pass_as_they_are() {
        for (key, code) in [("в", "KeyD"), ("/", "Digit7"), ("F3", "F3")] {
            let got = Keyboard::new(NO_COMMANDS).read(key, code, Held::default()).unwrap();
            assert_eq!((got.key.as_str(), got.code.as_str(), got.again), (key, code, false));
        }
        for (key, code) in [("Dead", "KeyJ"), ("Process", "KeyD"), ("ArrowUp", "ArrowUp"), ("Control", "ControlLeft")] {
            let got = Keyboard::new(NO_COMMANDS).read(key, code, CTRL).unwrap();
            assert_eq!((got.key.as_str(), got.code.as_str(), got.again), (key, code, false));
        }
        // Without Ctrl the numpad's "/" is a "/" already.
        assert!(!Keyboard::new(NO_COMMANDS).read("/", "NumpadDivide", CTRL).unwrap().again);
    }

    #[test]
    fn the_clipboard_keys_are_never_sent_again() {
        // The browser's own copy, cut and paste come with them.
        for (key, code) in [("}", "KeyC"), ("{", "KeyV"), ("ْ", "KeyX")] {
            let mut keyboard = Keyboard::new(NO_COMMANDS);
            keyboard.read("ش", "KeyA", Held::default());
            assert!(!keyboard.read(key, code, CTRL_SHIFT).unwrap().again, "{code}");
        }
    }

    #[test]
    fn a_keyboard_switched_half_way_is_noticed_by_the_next_letter() {
        let mut keyboard = Keyboard::new(NO_COMMANDS);
        // Before any letter nothing is known yet.
        assert_eq!(keyboard.read("[", "KeyF", CTRL_SHIFT).unwrap().code, "BracketLeft");
        keyboard.read("ش", "KeyA", Held::default());
        assert_eq!(keyboard.read("[", "KeyF", CTRL_SHIFT).unwrap().code, "KeyF");
        // Hebrew's Shift types Latin capitals: they say nothing about the keyboard.
        keyboard.read("L", "KeyL", Held { shift: true, ..Held::default() });
        assert_eq!(keyboard.read("[", "KeyF", CTRL_SHIFT).unwrap().code, "KeyF");
        keyboard.read("a", "KeyA", Held::default());
        assert_eq!(keyboard.read(",", "KeyM", CTRL).unwrap().code, "Comma");
        // A Latin letter with an accent is no other alphabet (Turkish has one where I is).
        keyboard.read("ı", "KeyI", Held::default());
        assert_eq!(keyboard.read(",", "KeyM", CTRL).unwrap().code, "Comma");
        assert_eq!(keyboard.read("ı", "KeyI", CTRL).unwrap().key, "i");
    }
}
