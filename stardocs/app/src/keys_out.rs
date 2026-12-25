//! Card 631 (0a): WordCraft's shortcuts that have no place in Docs. Some changed or lost work without a
//! sign, some left people in a view they couldn't get out of, some opened a window Docs doesn't offer.
//! Their presses are taken out before the engine reads them ([`take`]); typed text always stays, because
//! with Alt Gr some of these keys type a letter on other keyboards.

use egui::{Event, Key, Modifiers};

const CTRL: u8 = 1;
const ALT: u8 = 2;
const SHIFT: u8 = 4;

/// The keys that do nothing in Docs, with what they did.
pub const OUT: &[(u8, Key, &str)] = &[
    // They changed or lost work without a sign.
    (CTRL, Key::F3, "cut the selection to a second clipboard nobody sees"),
    (CTRL | SHIFT, Key::F3, "put that second clipboard in the text"),
    (ALT | SHIFT, Key::I, "put in an invisible citation mark"),
    (ALT | SHIFT, Key::X, "put in an invisible index mark"),
    (CTRL | SHIFT, Key::F9, "turned page numbers and tables of contents into plain text"),
    (CTRL, Key::F11, "locked page numbers and tables of contents, so they no longer updated"),
    (CTRL | SHIFT, Key::F11, "unlocked them"),
    (ALT | SHIFT, Key::R, "replaced this section's own header by the one before it"),
    (CTRL | SHIFT, Key::H, "hid the selected text"),
    // The browser zooms on these, which it still does. "=" with Shift arrives as a plus.
    (CTRL, Key::Minus, "put in an invisible hyphen"),
    (CTRL | SHIFT, Key::Minus, "put in a non-breaking hyphen"),
    (CTRL, Key::Equals, "turned subscript on or off (Ctrl+,)"),
    (CTRL, Key::Plus, "turned subscript on or off"),
    (CTRL | SHIFT, Key::Equals, "turned superscript on or off (Ctrl+.)"),
    (CTRL | SHIFT, Key::Plus, "turned superscript on or off"),
    (CTRL, Key::Num0, "put space above the paragraph or took it away"),
    // They left people in a strange state.
    (0, Key::F8, "every arrow key and click after it selected text"),
    (CTRL | SHIFT, Key::F8, "started selecting a block of text"),
    (CTRL | ALT, Key::N, "opened the Draft view"),
    (CTRL | ALT, Key::O, "opened the Outline view"),
    (CTRL | ALT, Key::S, "split the window in two"),
    (ALT, Key::F9, "showed every field's code instead of its text"),
    (SHIFT, Key::F9, "showed one field's code instead of its text"),
    // They opened a window that has no place in Docs.
    (CTRL, Key::F9, "put in an empty field"),
    (ALT | SHIFT, Key::F, "opened the merge field window"),
    (ALT, Key::F8, "opened the macros window"),
    (ALT, Key::F3, "opened the building block window"),
    (SHIFT, Key::F1, "opened the formatting inspector"),
    (SHIFT, Key::F7, "opened the synonyms window"),
    (0, Key::F5, "opened Go To"),
    (CTRL | ALT, Key::G, "opened Go To"),
    (CTRL | SHIFT, Key::S, "opened the style box"),
    (CTRL | ALT | SHIFT, Key::S, "opened the styles panel"),
    (CTRL | ALT, Key::V, "opened Paste Special"),
    // The browser's own tools; the engine's Save As. Alt+F2 makes a copy ([`take`]).
    (0, Key::F12, "saved the document as another file"),
    (ALT, Key::F2, "saved the document as another file"),
];

/// Which of Ctrl (or Cmd), Alt and Shift are held.
fn held(m: Modifiers) -> u8 {
    (if m.command || m.ctrl { CTRL } else { 0 }) | (if m.alt { ALT } else { 0 }) | (if m.shift { SHIFT } else { 0 })
}

fn is_out(key: Key, m: Modifiers) -> bool {
    OUT.iter().any(|(mods, k, _)| *k == key && *mods == held(m))
}

/// `keys` as a menu shows them ("Ctrl+Alt+V"), or nothing for a key that is out.
pub fn shown(keys: &str) -> &str {
    let (mut mods, mut key) = (0, "");
    for part in keys.split('+') {
        match part {
            "Ctrl" => mods |= CTRL,
            "Alt" => mods |= ALT,
            "Shift" => mods |= SHIFT,
            "-" => key = Key::Minus.name(),
            "=" => key = Key::Equals.name(),
            k => key = k,
        }
    }
    if OUT.iter().any(|(m, k, _)| *m == mods && k.name() == key) { "" } else { keys }
}

/// Takes the keys of [`OUT`] out of `events`. `now` is what is held at the end of the frame. A browser
/// can hand Ctrl+Alt+V over as a paste too, which the engine reads as Paste Special, so that goes as
/// well. True when Alt+F2 was pressed (not held down): File › Make a copy.
pub fn take(events: &mut Vec<Event>, now: Modifiers) -> bool {
    let mut copy = false;
    let mut special = held(now) == CTRL | ALT;
    events.retain(|e| match e {
        Event::Key { key, pressed, repeat, modifiers, .. } if is_out(*key, *modifiers) => {
            special |= *key == Key::V && *pressed;
            copy |= *key == Key::F2 && *pressed && !*repeat;
            false
        }
        Event::Paste(_) | Event::PasteImage(_) => !special,
        _ => true,
    });
    copy
}

/// While a window of ours lies over the page: no shortcut may reach the document behind it. Escape,
/// Enter, Tab and the arrows stay the window's.
pub fn hold_back(events: &mut Vec<Event>) {
    let f_key = |k: Key| k.name().strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok());
    events.retain(|e| match e {
        Event::Key { key, modifiers, .. } => held(*modifiers) & (CTRL | ALT) == 0 && !f_key(*key),
        Event::Copy | Event::Cut | Event::Paste(_) | Event::PasteImage(_) => false,
        _ => true,
    });
}
