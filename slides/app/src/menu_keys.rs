//! Card 639: the keys our menus and the Keyboard shortcuts window name, where DeckCraft has another key for the
//! same command. Its own Ctrl+Shift+N, Ctrl+L and Ctrl+E belong to the browser, so they never reach the slides.
use egui::{Event, Key, Modifiers};

const CTRL: Modifiers = Modifiers::COMMAND;
const CTRL_SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::COMMAND };
const CTRL_ALT: Modifiers = Modifiers { alt: true, ..Modifiers::COMMAND };
const CTRL_ALT_SHIFT: Modifiers = Modifiers { alt: true, ..CTRL_SHIFT };

/// Our key, and DeckCraft's.
const SAME: &[((Modifiers, Key), (Modifiers, Key))] = &[
    ((CTRL, Key::M), (CTRL_SHIFT, Key::N)),
    ((CTRL_SHIFT, Key::L), (CTRL, Key::L)),
    ((CTRL_SHIFT, Key::E), (CTRL, Key::E)),
    ((CTRL_SHIFT, Key::R), (CTRL, Key::R)),
    ((CTRL_SHIFT, Key::J), (CTRL, Key::J)),
    ((CTRL, Key::G), (CTRL_ALT, Key::G)),
    ((CTRL_SHIFT, Key::G), (CTRL_ALT_SHIFT, Key::G)),
];

/// The same for the order of shapes. While words are being edited Ctrl+arrow goes by paragraph, as before.
const ORDER: &[((Modifiers, Key), (Modifiers, Key))] = &[
    ((CTRL_SHIFT, Key::ArrowUp), (CTRL_SHIFT, Key::CloseBracket)),
    ((CTRL, Key::ArrowUp), (CTRL, Key::CloseBracket)),
    ((CTRL, Key::ArrowDown), (CTRL, Key::OpenBracket)),
    ((CTRL_SHIFT, Key::ArrowDown), (CTRL_SHIFT, Key::OpenBracket)),
];

/// Turns our keys into DeckCraft's, so they pass its own checks (an open window, a viewer) like any other key.
pub fn translate(events: &mut [Event], editing_words: bool) {
    for e in events {
        let Event::Key { key, modifiers: m, .. } = e else { continue };
        let held = Modifiers { alt: m.alt, shift: m.shift, ..if m.command || m.ctrl { CTRL } else { Modifiers::NONE } };
        let order = if editing_words { &[] } else { ORDER };
        if let Some((_, (mods, to))) = SAME.iter().chain(order).find(|((mods, k), _)| k == key && *mods == held) {
            *key = *to;
            m.alt = mods.alt;
            m.shift = mods.shift;
        }
    }
}

/// Whether the browser must leave a key to the slides: it opened its find bar on Ctrl+G and the page's source on
/// Ctrl+U, and those took the keyboard away. The clipboard keys stay the browser's (it sends the clipboard with
/// them), and so do its zoom and the keys no page can keep. Letters go by what is typed, signs by the key's place.
#[cfg(any(target_arch = "wasm32", test))]
pub fn ours(key: &str, code: &str, command: bool, alt: bool, shift: bool) -> bool {
    let key = key.to_ascii_lowercase();
    // The Find bar's; the browser's own find box would take the keyboard.
    if key == "f3" {
        return !command && !alt;
    }
    // Ctrl+Alt is AltGr on many keyboards, where it types letters: only the keys of Version history and Comment
    // are ours. (Where AltGr+M types µ, the browser names that letter, not m.)
    if !command || alt {
        return command && key == if shift { "h" } else { "m" };
    }
    let letters = if shift { "efgjlrxz" } else { "abdfghikmopsuyz" };
    (key.len() == 1 && letters.contains(&key))
        || matches!(code, "Slash" | "Space" | "ArrowUp" | "ArrowDown")
        || (shift && matches!(code, "Period" | "Comma" | "Enter"))
}

/// Asks the browser to leave [`ours`] alone; eframe still hears them. In the capture phase, since eframe stops a
/// key on its way out.
#[cfg(target_arch = "wasm32")]
pub fn keep() {
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else { return };
    let on_key = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(|e: web_sys::KeyboardEvent| {
        if ours(&e.key(), &e.code(), e.ctrl_key() || e.meta_key(), e.alt_key(), e.shift_key()) {
            e.prevent_default();
        }
    });
    let added = window.add_event_listener_with_callback_and_bool("keydown", on_key.as_ref().unchecked_ref(), true);
    if let Err(e) = added {
        log::error!("the browser keeps its own keys: {e:?}");
    }
    // The listener lives as long as the page.
    on_key.forget();
}
