//! Card 697: the shortcuts of Sheets, Drive and Photos that a browser also uses (Ctrl+D bookmark, Ctrl+B side bar,
//! Ctrl+U page source): the page keeps them, and the app still hears them.

#[cfg(test)]
mod tests {
    use super::*;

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
