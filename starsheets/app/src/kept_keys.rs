//! Card 697: the shortcuts of Sheets, Drive and Photos that a browser also uses (Ctrl+D bookmark, Ctrl+B side bar,
//! Ctrl+U page source): the page keeps them, and the app still hears them.

/// Whether the browser must leave a key alone. The clipboard and tab keys (C X V W T N) stay the browser's, and so do
/// Ctrl+Shift+R (hard reload; the owner's choice over align right) and Ctrl+Shift+V: its paste event is how "paste values
/// only" gets the clipboard. Ctrl+Alt is AltGr on many keyboards, where it types letters: only Version history's key is ours.
#[cfg(any(target_arch = "wasm32", test))]
pub fn ours(key: &str, _code: &str, command: bool, alt: bool, shift: bool) -> bool {
    let key = key.to_ascii_lowercase();
    if !command || key.len() != 1 {
        return false;
    }
    match (alt, shift) {
        (true, _) => shift && key == "h",
        (false, true) => "acdeflz1234567".contains(&key),
        (false, false) => "bdfghikoprsuyz/".contains(&key),
    }
}

/// Whether the cells have a command on Shift and this digit, by their own table of keys: such a key stays what it is also
/// where it types "/" (Shift+7 on a German keyboard). Keyboard shortcuts and Search the menus are in the Help menu too.
#[cfg(any(target_arch = "wasm32", test))]
pub fn on_digit(digit: &str, held: starbase_design::browser_keys::Held) -> bool {
    use gridcraft_ui_egui::keymap::{lookup, lookup_sheets};
    let Some(key) = egui::Key::from_name(digit) else { return false };
    let m = egui::Modifiers { alt: held.alt, ctrl: held.command, shift: held.shift, mac_cmd: false, command: held.command };
    lookup_sheets(key, Some(key), m).or_else(|| lookup(key, Some(key), m, false)).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use starbase_design::browser_keys::{Held, Keyboard};

    #[test]
    fn a_border_keeps_its_key_where_shift_and_that_digit_type_a_slash() {
        let ctrl = Held { command: true, shift: true, ..Held::default() };
        let alt = Held { alt: true, shift: true, ..Held::default() };
        // German and Spanish type "/" with Shift+7, Hungarian with Shift+6.
        for (held, code, digit) in [(ctrl, "Digit7", "7"), (alt, "Digit7", "7"), (ctrl, "Digit6", "6"), (alt, "Digit6", "6")] {
            let got = Keyboard::new(Some(on_digit)).read("/", code, held).expect("a shortcut");
            assert_eq!((got.key.as_str(), got.code.as_str(), got.shift, got.again), (digit, code, true, true), "{held:?}");
        }
        assert!(ours("7", "Digit7", true, false, true), "the browser leaves it alone");
        // On a French keyboard "/" is on no digit: the list of shortcuts.
        let got = Keyboard::new(Some(on_digit)).read("/", "Period", ctrl).expect("a shortcut");
        assert_eq!((got.key.as_str(), got.shift), ("/", false));
        assert!(!on_digit("7", Held::default()), "typing a 7");
    }

    #[test]
    fn the_browser_leaves_sheets_keys_alone_and_keeps_its_own() {
        for key in ["b", "d", "f", "g", "h", "i", "k", "o", "p", "r", "s", "u", "y", "z", "/"] {
            assert!(ours(key, "", true, false, false), "Ctrl+{key}");
            assert!(!ours(key, "", false, false, false), "typing {key}");
        }
        for key in ["A", "C", "D", "E", "F", "L", "Z", "1", "7"] {
            assert!(ours(key, "", true, false, true), "Ctrl+Shift+{key}");
        }
        // Copy, cut, paste and the tab keys; the hard reload; and paste values, which needs the browser's paste.
        for (key, shift) in [("c", false), ("x", false), ("v", false), ("w", false), ("t", false), ("n", false), ("R", true), ("V", true)] {
            assert!(!ours(key, "", true, false, shift), "{key}");
        }
        // The browser's zoom.
        assert!(!ours("+", "Equal", true, false, false) && !ours("-", "Minus", true, false, false));
        // Ctrl+Alt types letters on some keyboards: only Version history's key is ours.
        assert!(ours("H", "KeyH", true, true, true) && !ours("h", "KeyH", true, true, false) && !ours("e", "KeyE", true, true, true));
    }
}
