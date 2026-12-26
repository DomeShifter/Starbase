use super::*;

fn row(s: &Shared) -> Seen<'static> {
    Seen::Row { name: s.name, icon: Some(s.icon), keys: s.keys }
}

#[test]
fn a_shared_row_has_one_name_in_its_menu_an_icon_or_a_tick_and_a_sentence() {
    let ticks = [&SHOW_RULER, &SHOW_MENUS];
    for (menu, rows) in ALL {
        for (i, s) in rows.iter().enumerate() {
            assert!(s.icon.is_empty() == ticks.contains(s) && s.tip.ends_with('.'), "{s:?}");
            assert!(rows[i + 1..].iter().all(|o| o.name != s.name), "{menu}: {s:?} twice");
            assert_eq!(icon(menu, s.name), (!s.icon.is_empty()).then_some(s.icon));
        }
        assert_eq!(ALL.iter().filter(|(m, _)| m == menu).count(), 1, "{menu} twice");
    }
    let all: Vec<&Shared> = ALL.iter().flat_map(|(_, r)| r.iter().copied()).collect();
    for (i, s) in all.iter().enumerate() {
        assert!(all[i + 1..].iter().all(|o| s.keys.is_empty() || o.keys != s.keys), "{} is there for two rows", s.keys);
    }
    assert_eq!(icon("Help", "Function list"), None);
    assert_eq!(SHORTCUTS.name, "Keyboard shortcuts", "blocks_check looks for this name");
}

/// A name alone doesn't tell the row: "Left" also moves shapes, and Docs' and Sheets' own menus keep their icons.
#[test]
fn an_icon_belongs_to_a_row_of_one_menu() {
    assert_eq!(icon("Format › Align and indent", "Left"), Some("format_align_left"));
    for menu in ["Arrange › Align", "Format", "Help", ""] {
        assert_eq!(icon(menu, "Left"), None, "{menu}");
    }
}

#[test]
fn a_sub_menus_path_ends_in_a_shared_row() {
    for (path, _) in ALL {
        if let Some((menu, name)) = path.rsplit_once(" › ") {
            assert!(icon(menu, name).is_some(), "{path}");
        }
    }
}

#[test]
fn an_exception_is_for_a_shared_row_and_says_why() {
    for (i, (app, menu, name, keys, why)) in EXCEPTIONS.iter().enumerate() {
        let s = shared(menu).iter().find(|s| s.name == *name).unwrap_or_else(|| panic!("no shared row {menu} › {name}"));
        assert!(["Docs", "Sheets", "Slides"].contains(app) && s.keys != *keys && !why.is_empty(), "{name}");
        assert!(EXCEPTIONS[i + 1..].iter().all(|o| (o.0, o.1, o.2) != (*app, *menu, *name)), "{name} twice");
    }
}

#[test]
fn the_check_knows_ticks_sub_menus_and_an_apps_own_keys() {
    let says = |app: &str, menu: &str, rows: &[Seen]| {
        let missing: Vec<&str> = shared(menu).iter().map(|s| s.name).filter(|n| rows.iter().all(|r| r.name() != Some(*n))).collect();
        check(app, menu, rows, &missing).join(" | ")
    };
    let tick = Seen::Tick { name: SHOW_MENUS.name, keys: SHOW_MENUS.keys };
    assert_eq!(says("Slides", "View", &[tick]), "");
    assert!(says("Slides", "View", &[Seen::Tick { name: SHOW_MENUS.name, keys: "" }]).contains("keys"));
    assert!(says("Slides", "View", &[Seen::Row { name: SHOW_MENUS.name, icon: Some("menu"), keys: SHOW_MENUS.keys }]).contains("not a tick"));
    assert!(says("Slides", "View", &[Seen::Tick { name: ZOOM_IN.name, keys: ZOOM_IN.keys }]).contains("has a tick"));
    assert_eq!(says("Slides", "File", &[Seen::Sub { name: DOWNLOAD.name, icon: Some(DOWNLOAD.icon) }]), "");
    assert!(says("Slides", "File", &[Seen::Sub { name: DOWNLOAD.name, icon: None }]).contains("icon"));
    let clear = |keys| Seen::Row { name: CLEAR_FORMATTING.name, icon: Some(CLEAR_FORMATTING.icon), keys };
    for (app, keys, right) in [("Slides", "Ctrl+Space", true), ("Docs", "Ctrl+Space", false), ("Slides", "Ctrl+\\", false), ("Docs", "Ctrl+\\", true)]
    {
        assert_eq!(says(app, "Format", &[clear(keys)]).is_empty(), right, "{app} {keys}");
    }
}

#[test]
fn the_check_finds_each_kind_of_drift() {
    let own = Seen::Row { name: "Function list", icon: Some("functions"), keys: "" };
    let good = [row(&SEARCH), row(&SHORTCUTS), own, Seen::Line, row(&ABOUT)];
    assert!(check("Docs", "Help", &good, &[]).is_empty());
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
        let said = check("Docs", "Help", rows, &[]);
        assert!(said.len() == 1 && said[0].contains(word), "{word}: {said:?}");
    }
    assert!(check("Docs", "Help", &[row(&SEARCH), row(&ABOUT)], &[SHORTCUTS.name]).is_empty(), "a known gap");
    assert_eq!(check("Docs", "Help", &good, &[SHORTCUTS.name]).len(), 1, "the list of gaps can only shrink");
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
