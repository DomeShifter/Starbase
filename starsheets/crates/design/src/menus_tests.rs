use super::*;

fn row(s: &Shared) -> Seen<'static> {
    Seen::Row { name: s.name, icon: Some(s.icon), keys: s.keys }
}

#[test]
fn a_shared_row_has_one_name_an_icon_and_a_sentence() {
    let all: Vec<&Shared> = ALL.iter().flat_map(|(_, r)| r.iter().copied()).collect();
    for (i, s) in all.iter().enumerate() {
        assert!(!s.icon.is_empty() && s.tip.ends_with('.'), "{s:?}");
        assert!(all[i + 1..].iter().all(|o| o.name != s.name && (s.keys.is_empty() || o.keys != s.keys)), "{s:?} twice");
        assert_eq!(icon(s.name), Some(s.icon));
    }
    assert_eq!(icon("Function list"), None);
    assert_eq!(SHORTCUTS.name, "Keyboard shortcuts", "blocks_check looks for this name");
}

#[test]
fn the_check_finds_each_kind_of_drift() {
    let own = Seen::Row { name: "Function list", icon: Some("functions"), keys: "" };
    let good = [row(&SEARCH), row(&SHORTCUTS), own, Seen::Line, row(&ABOUT)];
    assert!(check("Help", &good, &[]).is_empty());
    let faulty: &[(&[Seen], &str)] = &[
        (&[row(&SEARCH), Seen::Line, row(&ABOUT)], "is missing"),
        (&[row(&SHORTCUTS), row(&SEARCH), row(&ABOUT)], "order"),
        (&[row(&SEARCH), row(&SHORTCUTS), Seen::Line, row(&ABOUT), Seen::Line], "line"),
        (&[row(&SEARCH), row(&SHORTCUTS), Seen::Line, Seen::Line, row(&ABOUT)], "line"),
        (&[Seen::Line, row(&SEARCH), row(&SHORTCUTS), row(&ABOUT)], "line"),
        (&[row(&SEARCH), row(&SEARCH), row(&SHORTCUTS), row(&ABOUT)], "twice"),
        (&[row(&SEARCH), Seen::Row { name: SHORTCUTS.name, icon: None, keys: SHORTCUTS.keys }, row(&ABOUT)], "icon"),
        (&[row(&SEARCH), Seen::Row { name: SHORTCUTS.name, icon: Some(SHORTCUTS.icon), keys: "F1" }, row(&ABOUT)], "keys"),
    ];
    for (rows, word) in faulty {
        let said = check("Help", rows, &[]);
        assert!(said.len() == 1 && said[0].contains(word), "{word}: {said:?}");
    }
    assert!(check("Help", &[row(&SEARCH), row(&ABOUT)], &[SHORTCUTS.name]).is_empty(), "a known gap");
    assert_eq!(check("Help", &good, &[SHORTCUTS.name]).len(), 1, "the list of gaps can only shrink");
}

#[test]
fn a_menus_keys_are_pressed_as_a_browser_sends_them() {
    use egui::{Event, Key, Modifiers};
    let down = |keys: &str| match press(keys).as_deref() {
        Some([Event::Key { key, modifiers, pressed: true, .. }, Event::Key { pressed: false, .. }]) => Some((*key, *modifiers)),
        _ => None,
    };
    let ctrl = Modifiers::COMMAND | Modifiers::CTRL;
    assert_eq!(down("Ctrl++"), Some((Key::Plus, ctrl)));
    assert_eq!(down("Alt+Shift+→"), Some((Key::ArrowRight, Modifiers::ALT | Modifiers::SHIFT)));
    assert_eq!(down("Page Down"), Some((Key::PageDown, Modifiers::NONE)));
    assert_eq!(press("Ctrl+X"), Some(vec![Event::Cut]));
    assert_eq!(press("1,000.12"), None);
}
