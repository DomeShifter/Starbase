//! Two small browser helpers every Starbase app shares (card 52): full screen, and the compact
//! flag kept in `localStorage`. Off the browser (native tests, desktop) both do nothing, so apps
//! call them without a `cfg`.

/// The `localStorage` key that remembers one app's compact mode, per browser: `starbase.compact.<app>`.
pub fn compact_key(app: &str) -> String {
    format!("starbase.compact.{app}")
}

/// The stored value of a compact flag.
const ON: &str = "1";
const OFF: &str = "0";

/// What to store for a flag.
pub fn compact_word(on: bool) -> &'static str {
    if on { ON } else { OFF }
}

/// Reads a stored compact word; anything else (nothing stored, junk) is `None`.
pub fn parse_compact(word: Option<&str>) -> Option<bool> {
    match word {
        Some(ON) => Some(true),
        Some(OFF) => Some(false),
        _ => None,
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::JsCast as _;
    use wasm_bindgen::closure::Closure;

    fn document() -> Option<web_sys::Document> {
        web_sys::window()?.document()
    }

    pub fn is_fullscreen() -> bool {
        document().and_then(|d| d.fullscreen_element()).is_some()
    }

    /// Calls a promise-returning full screen method; a refusal is logged, not left unhandled.
    fn call(target: &wasm_bindgen::JsValue, name: &str) {
        let Ok(f) = js_sys::Reflect::get(target, &name.into()).and_then(|f| f.dyn_into::<js_sys::Function>()) else { return };
        match f.call0(target) {
            Ok(p) => {
                if let Ok(p) = p.dyn_into::<js_sys::Promise>() {
                    let caught = Closure::<dyn FnMut(wasm_bindgen::JsValue)>::new(|e: wasm_bindgen::JsValue| log::info!("full screen: {e:?}"));
                    let _ = p.catch(&caught);
                    caught.forget();
                }
            }
            Err(e) => log::info!("full screen: {e:?}"),
        }
    }

    pub fn request() {
        if !is_fullscreen()
            && let Some(el) = document().and_then(|d| d.document_element())
        {
            call(&el, "requestFullscreen");
        }
    }

    pub fn exit() {
        if is_fullscreen()
            && let Some(d) = document()
        {
            call(&d, "exitFullscreen");
        }
    }

    /// Listens (once) for F11 on the whole page and, inside that key event, toggles full screen
    /// (browsers only allow it from a user event) and stops the browser's own F11.
    pub fn install_f11() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static DONE: AtomicBool = AtomicBool::new(false);
        if DONE.swap(true, Ordering::SeqCst) {
            return;
        }
        let Some(win) = web_sys::window() else { return };
        let on_key = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(|e: web_sys::KeyboardEvent| {
            if super::is_plain_f11(&e.key(), e.ctrl_key(), e.alt_key(), e.shift_key(), e.meta_key()) {
                e.prevent_default();
                if !e.repeat() {
                    super::toggle_fullscreen();
                }
            }
        });
        let _ = win.add_event_listener_with_callback_and_bool("keydown", on_key.as_ref().unchecked_ref(), true);
        on_key.forget();
    }

    /// Listens (once) for the notes editor's formatting chords on the whole page, in the capture phase
    /// (eframe stops keydown at its own text input): while [`crate::rich_note::edit::wants_format_keys`]
    /// says the editor has the keyboard, Ctrl/Cmd+B, I and K and Ctrl/Cmd+Shift+7/8/9 do not reach the
    /// browser (Firefox opens the bookmarks on Ctrl+B). The list chords are handed over by their key
    /// position (`code`), since the typed character (`&`, `*`, `(`) depends on the keyboard layout.
    #[cfg(all(feature = "egui", feature = "note"))]
    pub fn install_format_keys() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static DONE: AtomicBool = AtomicBool::new(false);
        if DONE.swap(true, Ordering::SeqCst) {
            return;
        }
        let Some(win) = web_sys::window() else { return };
        let on_key = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(|e: web_sys::KeyboardEvent| {
            if !crate::rich_note::edit::wants_format_keys() {
                return;
            }
            let Some(press) = crate::browser_keys::Keyboard::default().read(&e.key(), &e.code(), held(&e)) else { return };
            // The lists go by the key's place, also where Shift+7 types "/".
            if let Some(list) = super::format_chord(&press.key, &e.code(), e.ctrl_key() || e.meta_key(), e.shift_key(), e.alt_key()) {
                e.prevent_default();
                if let Some(n) = list
                    && !e.repeat()
                {
                    crate::rich_note::edit::web_list_chord(n);
                }
            }
        });
        let _ = win.add_event_listener_with_callback_and_bool("keydown", on_key.as_ref().unchecked_ref(), true);
        on_key.forget();
    }

    /// The modifier keys of a press.
    pub fn held(e: &web_sys::KeyboardEvent) -> crate::browser_keys::Held {
        let alt_graph = e.get_modifier_state("AltGraph");
        crate::browser_keys::Held::of(e.ctrl_key(), e.meta_key(), e.alt_key(), e.shift_key(), alt_graph)
    }

    /// See [`super::install_shortcuts`]. In the capture phase on the window: eframe stops a key at its own text input.
    pub fn install_shortcuts(on_digit: Option<crate::browser_keys::OnDigit>, ours: super::Ours) {
        let Some(win) = web_sys::window() else { return };
        let mut keyboard = crate::browser_keys::Keyboard::new(on_digit);
        let on_key = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |e: web_sys::KeyboardEvent| {
            // A press sent again below comes by here too.
            if !e.is_trusted() {
                return;
            }
            // Sheets' sign-in is a page of its own, over the app.
            let at = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok());
            if at.as_ref().is_some_and(|el| el.closest("#ss_signin").ok().flatten().is_some()) {
                return;
            }
            let held = held(&e);
            // The notes editor's numbered list is on this key's place, also where Shift types "/" there.
            #[cfg(all(feature = "egui", feature = "note"))]
            let list = e.code() == "Digit7" && held.command && held.shift && crate::rich_note::edit::wants_format_keys();
            #[cfg(not(all(feature = "egui", feature = "note")))]
            let list = false;
            let key = if list { "&".to_string() } else { e.key() };
            let Some(press) = keyboard.read(&key, &e.code(), held) else { return };
            let kept = ours(&press.key, &press.code, held.command, held.alt, press.shift);
            if kept || press.again {
                e.prevent_default();
            }
            if !press.again {
                return;
            }
            e.stop_immediate_propagation();
            // A held key opens the shortcut list once. The toolkit works out repeats from the keys that are down, and this
            // one is let go below.
            if e.repeat() && press.key == "/" {
                return;
            }
            let init = web_sys::KeyboardEventInit::new();
            init.set_key(&press.key);
            init.set_code(&press.code);
            // Without these the toolkit's text box, which has the focus while text is edited, drops the press.
            init.set_key_code(press.key_code(e.key_code()));
            init.set_is_composing(e.is_composing());
            init.set_repeat(e.repeat());
            init.set_shift_key(press.shift);
            init.set_ctrl_key(e.ctrl_key());
            init.set_meta_key(e.meta_key());
            init.set_alt_key(e.alt_key());
            init.set_bubbles(true);
            init.set_cancelable(true);
            let Some(to) = document().and_then(|d| d.active_element()).or(at) else { return };
            for kind in ["keydown", "keyup"] {
                if let Ok(again) = web_sys::KeyboardEvent::new_with_keyboard_event_init_dict(kind, &init) {
                    let _ = to.dispatch_event(&again);
                }
            }
        });
        let added = win.add_event_listener_with_callback_and_bool("keydown", on_key.as_ref().unchecked_ref(), true);
        if let Err(e) = added {
            log::error!("the browser keeps its own keys: {e:?}");
        }
        // The listener lives as long as the page.
        on_key.forget();
    }

    /// Listens (once) for Delete and L going down on the whole page, before eframe does. When the browser never told that
    /// the key came up since the last time ([`super::key_up_was_lost`]), it is told now: egui would take the new press for
    /// the old one still held down, and Photos would ignore it.
    pub fn install_lost_key_up() {
        use std::cell::RefCell;
        use std::collections::HashMap;
        use std::rc::Rc;
        use std::sync::atomic::{AtomicBool, Ordering};
        static DONE: AtomicBool = AtomicBool::new(false);
        if DONE.swap(true, Ordering::SeqCst) {
            return;
        }
        let Some(win) = web_sys::window() else { return };
        // The keys that are down, by their place on the keyboard, and when the browser last said so.
        let down: Rc<RefCell<HashMap<String, f64>>> = Rc::default();
        let held = down.clone();
        let on_up = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |e: web_sys::KeyboardEvent| {
            held.borrow_mut().remove(&e.code());
        });
        let on_down = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |e: web_sys::KeyboardEvent| {
            if !matches!(e.key().as_str(), "Delete" | "l" | "L") {
                return;
            }
            let last = down.borrow_mut().insert(e.code(), e.time_stamp());
            if !super::key_up_was_lost(last, e.time_stamp(), e.repeat()) {
                return;
            }
            let init = web_sys::KeyboardEventInit::new();
            init.set_key(&e.key());
            init.set_code(&e.code());
            init.set_bubbles(true);
            if let (Some(to), Ok(up)) = (e.target(), web_sys::KeyboardEvent::new_with_keyboard_event_init_dict("keyup", &init)) {
                let _ = to.dispatch_event(&up);
                // `on_up` has just heard it too.
                down.borrow_mut().insert(e.code(), e.time_stamp());
            }
        });
        let _ = win.add_event_listener_with_callback_and_bool("keyup", on_up.as_ref().unchecked_ref(), true);
        let _ = win.add_event_listener_with_callback_and_bool("keydown", on_down.as_ref().unchecked_ref(), true);
        on_up.forget();
        on_down.forget();
    }

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    pub fn get(key: &str) -> Option<String> {
        storage()?.get_item(key).ok().flatten()
    }

    pub fn set(key: &str, value: &str) {
        if let Some(s) = storage() {
            let _ = s.set_item(key, value);
        }
    }

    /// Like [`set`], saying whether the browser took it (it refuses when its store is full).
    pub fn try_set(key: &str, value: &str) -> bool {
        storage().is_some_and(|s| s.set_item(key, value).is_ok())
    }

    pub fn remove(key: &str) {
        if let Some(s) = storage() {
            let _ = s.remove_item(key);
        }
    }

    pub fn keys_prefixed(prefix: &str) -> Vec<String> {
        let Some(s) = storage() else { return Vec::new() };
        let n = s.length().unwrap_or(0);
        (0..n).filter_map(|i| s.key(i).ok().flatten()).filter(|k| k.starts_with(prefix)).collect()
    }
}

/// Whether the page is full screen now (always false off the browser).
pub fn is_fullscreen() -> bool {
    #[cfg(target_arch = "wasm32")]
    return web::is_fullscreen();
    #[cfg(not(target_arch = "wasm32"))]
    false
}

/// Asks the browser to make the whole page full screen. Browsers only allow it from inside a click
/// or key press, so call it from that event (Firefox is strict about this). Esc leaves, by the
/// browser's own rule.
pub fn request_fullscreen() {
    #[cfg(target_arch = "wasm32")]
    web::request();
}

/// Leaves full screen if the page is in it.
pub fn exit_fullscreen() {
    #[cfg(target_arch = "wasm32")]
    web::exit();
}

/// View > Full screen: enters, or leaves when already in.
pub fn toggle_fullscreen() {
    if is_fullscreen() { exit_fullscreen() } else { request_fullscreen() }
}

/// Whether a key press is a bare F11 (no Ctrl, Alt, Shift or Meta: Sheets keeps Shift+F11).
pub fn is_plain_f11(key: &str, ctrl: bool, alt: bool, shift: bool, meta: bool) -> bool {
    key == "F11" && !(ctrl || alt || shift || meta)
}

/// A notes-editor formatting chord: `Some(None)` for Ctrl/Cmd+B, I or K (the editor reads those
/// itself), `Some(Some(n))` for Ctrl/Cmd+Shift+7 / 8 / 9 (numbers, bullets, ticks), `None` for any
/// other key.
pub fn format_chord(key: &str, code: &str, cmd: bool, shift: bool, alt: bool) -> Option<Option<u8>> {
    if !cmd || alt {
        return None;
    }
    match (shift, code) {
        (true, "Digit7") => Some(Some(7)),
        (true, "Digit8") => Some(Some(8)),
        (true, "Digit9") => Some(Some(9)),
        (false, _) if matches!(key, "b" | "B" | "i" | "I" | "k" | "K") => Some(None),
        _ => None,
    }
}

/// Whether an app has a key for itself: key, code, Ctrl or Cmd, Alt, Shift, as on a US keyboard.
pub type Ours = fn(&str, &str, bool, bool, bool) -> bool;

/// Makes an app's shortcuts work on every keyboard (card 697), called once as the page starts: the browser leaves the
/// keys that are `ours` alone, and a press the app's toolkit would misread is sent to it as a US keyboard's.
/// `on_digit`: the app hears Ctrl+Shift+5 as "5", and a digit it has a command on wins from a "/" typed there. Nothing
/// off the browser.
pub fn install_shortcuts(on_digit: Option<crate::browser_keys::OnDigit>, ours: Ours) {
    #[cfg(target_arch = "wasm32")]
    web::install_shortcuts(on_digit, ours);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (on_digit, ours);
}

/// A press as a US keyboard would have sent it, for a page with its own listener; `None` while AltGr types text.
#[cfg(target_arch = "wasm32")]
pub fn read_press(e: &web_sys::KeyboardEvent) -> Option<crate::browser_keys::Press> {
    crate::browser_keys::Keyboard::default().read(&e.key(), &e.code(), web::held(e))
}

/// Stops the browser's own Ctrl+B / I / K and hands Ctrl+Shift+7 / 8 / 9 to the notes editor while it
/// has the keyboard (see `web::install_format_keys`). Nothing off the browser.
pub fn install_format_keys() {
    #[cfg(all(target_arch = "wasm32", feature = "egui", feature = "note"))]
    web::install_format_keys();
}

/// A key goes down that was down already at `last` (milliseconds, the event's own time): did the browser lose its coming up?
/// Only when it says itself that this is no repeat, and nothing came for longer than a held key pauses: a mistake here would
/// make a held Delete take one picture after the other.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn key_up_was_lost(last: Option<f64>, now: f64, repeat: bool) -> bool {
    !repeat && last.is_some_and(|t| now - t > 1000.0)
}

/// Repairs a key-up the browser lost, for the keys that count once a press in Photos (see `web::install_lost_key_up`).
/// Nothing off the browser.
pub fn install_lost_key_up() {
    #[cfg(target_arch = "wasm32")]
    web::install_lost_key_up();
}

/// Makes F11 toggle full screen like View > Full screen, and keeps the browser's own F11 from
/// also firing. Call once at start-up; more calls do nothing. No-op off the browser.
pub fn install_f11() {
    #[cfg(target_arch = "wasm32")]
    web::install_f11();
}

/// The remembered compact flag of `app`: the account's once it is known (card 142 slice 5b, one
/// value for every app), else this browser's, if one was stored.
pub fn load_compact(app: &str) -> Option<bool> {
    #[cfg(feature = "settings")]
    if let Some(on) = crate::settings_view::compact_read() {
        return Some(on);
    }
    #[cfg(target_arch = "wasm32")]
    return parse_compact(web::get(&compact_key(app)).as_deref());
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = app;
        None
    }
}

/// Remembers `app`'s compact flag: on the account once it is known (card 142 slice 5b), else in
/// this browser.
pub fn save_compact(app: &str, on: bool) {
    #[cfg(feature = "settings")]
    if crate::settings_view::compact_write(on) {
        return;
    }
    keep_compact_here(app, on);
}

/// Remembers `app`'s compact flag in this browser only (moving an old stored word, never a choice
/// made now: that is [`save_compact`]).
pub fn keep_compact_here(app: &str, on: bool) {
    #[cfg(target_arch = "wasm32")]
    web::set(&compact_key(app), compact_word(on));
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (app, on);
}

/// The keys of every unsent copy in this browser, of all apps and people (card 546).
pub fn unsent_keys() -> Vec<String> {
    #[cfg(target_arch = "wasm32")]
    return web::keys_prefixed(crate::save::UNSENT_PREFIX);
    #[cfg(not(target_arch = "wasm32"))]
    Vec::new()
}

/// A name for this page load that no other tab has (card 546).
pub fn visit_id() -> String {
    #[cfg(target_arch = "wasm32")]
    let random = || (js_sys::Math::random() * 4_294_967_296.0) as u32;
    #[cfg(not(target_arch = "wasm32"))]
    let random = || {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(1);
        NEXT.fetch_add(1, Ordering::Relaxed)
    };
    format!("{:08x}{:08x}", random(), random())
}

/// Unsent changes kept in this browser (`save::Unsent`, card 174): the text under `key`.
pub fn load_unsent(key: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    return web::get(key);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = key;
        None
    }
}

/// Keeps unsent changes under `key`; false when the browser has no room (or off the browser).
pub fn keep_unsent(key: &str, text: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    return web::try_set(key, text);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (key, text);
        false
    }
}

/// Forgets the unsent changes under `key` (sent or discarded).
pub fn forget_unsent(key: &str) {
    #[cfg(target_arch = "wasm32")]
    web::remove(key);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = key;
}

/// Lets the person pick one file; `got` has its name and what is in it, or why there is nothing: more than
/// `max` bytes is not read at all. Call it inside a click. Nothing
/// happens off the browser. (An `<input type=file>` of our own: the `rfd` crate's opened in Firefox and never
/// gave the file.)
#[cfg_attr(not(target_arch = "wasm32"), allow(unused_variables))]
pub fn pick_file(accept: &str, max: usize, got: impl FnOnce(Result<(String, Vec<u8>), &'static str>) + 'static) {
    #[cfg(target_arch = "wasm32")]
    files::pick(accept, max, got);
}

/// Gives the person a file to keep: the browser downloads it.
#[cfg_attr(not(target_arch = "wasm32"), allow(unused_variables))]
pub fn save_file(name: &str, bytes: &[u8]) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    return files::save(name, bytes).map_err(|e| format!("{e:?}"));
    #[cfg(not(target_arch = "wasm32"))]
    Err("only the browser can do that".into())
}

#[cfg(target_arch = "wasm32")]
mod files {
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast as _, JsValue};

    fn page() -> Result<(web_sys::Window, web_sys::Document, web_sys::HtmlElement), JsValue> {
        let window = web_sys::window().ok_or("no window")?;
        let document = window.document().ok_or("no document")?;
        let body = document.body().ok_or("no body")?;
        Ok((window, document, body))
    }

    pub fn pick(accept: &str, max: usize, got: impl FnOnce(Result<(String, Vec<u8>), &'static str>) + 'static) {
        let Ok((_, document, body)) = page() else { return };
        let Some(input) = document.create_element("input").ok().and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok()) else { return };
        input.set_type("file");
        input.set_accept(accept);
        let _ = input.set_attribute("style", "display:none");
        let _ = body.append_child(&input);
        let (chosen, mut got) = (input.clone(), Some(got));
        let done = Closure::<dyn FnMut()>::new(move || {
            chosen.remove();
            // Firefox may say "cancel" before it hands over the file: only a file ends the waiting.
            let Some(file) = chosen.files().and_then(|f| f.get(0)) else { return };
            let Some(got) = got.take() else { return };
            if file.size() > max as f64 {
                return got(Err("The file is too large."));
            }
            wasm_bindgen_futures::spawn_local(async move {
                let read = wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await;
                got(read.map(|b| (file.name(), js_sys::Uint8Array::new(&b).to_vec())).map_err(|_| "The file could not be read."));
            });
        });
        for event in ["change", "cancel"] {
            let _ = input.add_event_listener_with_callback(event, done.as_ref().unchecked_ref());
        }
        done.forget();
        input.click();
    }

    pub fn save(name: &str, bytes: &[u8]) -> Result<(), JsValue> {
        let (window, document, body) = page()?;
        let blob = web_sys::Blob::new_with_u8_array_sequence(&js_sys::Array::of1(&js_sys::Uint8Array::from(bytes)))?;
        let url = web_sys::Url::create_object_url_with_blob(&blob)?;
        let a: web_sys::HtmlAnchorElement = document.create_element("a")?.dyn_into().map_err(|_| "no link")?;
        a.set_href(&url);
        a.set_download(name);
        body.append_child(&a)?;
        a.click();
        a.remove();
        // The browser reads it after the click.
        let over = Closure::once_into_js(move || {
            let _ = web_sys::Url::revoke_object_url(&url);
        });
        window.set_timeout_with_callback_and_timeout_and_arguments_0(over.unchecked_ref(), 10_000)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card570_a_lost_key_up_is_told_from_a_held_key() {
        assert!(!key_up_was_lost(None, 5000.0, false), "the first press");
        assert!(key_up_was_lost(Some(5000.0), 7000.0, false), "down again long after, and no repeat");
        assert!(!key_up_was_lost(Some(5000.0), 7000.0, true), "a held key on a page that stood still");
        assert!(!key_up_was_lost(Some(5000.0), 5600.0, false), "a held key that is not told to be a repeat");
    }

    #[test]
    fn format_chords_are_caught_and_others_left_alone() {
        assert_eq!(format_chord("b", "KeyB", true, false, false), Some(None));
        assert_eq!(format_chord("I", "KeyI", true, false, false), Some(None));
        assert_eq!(format_chord("k", "KeyK", true, false, false), Some(None));
        // Shift+7 types '/' or '&' depending on the layout: the physical key decides.
        assert_eq!(format_chord("&", "Digit7", true, true, false), Some(Some(7)));
        assert_eq!(format_chord("*", "Digit8", true, true, false), Some(Some(8)));
        assert_eq!(format_chord("(", "Digit9", true, true, false), Some(Some(9)));
        assert_eq!(format_chord("b", "KeyB", false, false, false), None);
        assert_eq!(format_chord("b", "KeyB", true, false, true), None);
        assert_eq!(format_chord("c", "KeyC", true, false, false), None);
        assert_eq!(format_chord("7", "Digit7", true, false, false), None);
    }

    #[test]
    fn only_a_bare_f11_is_the_full_screen_key() {
        assert!(is_plain_f11("F11", false, false, false, false));
        assert!(!is_plain_f11("F11", false, false, true, false));
        assert!(!is_plain_f11("F11", true, false, false, false));
        assert!(!is_plain_f11("F10", false, false, false, false));
    }

    #[test]
    fn keys_are_one_per_app() {
        assert_eq!(compact_key("sheets"), "starbase.compact.sheets");
        assert_eq!(compact_key("docs"), "starbase.compact.docs");
        assert_ne!(compact_key("sheets"), compact_key("slides"));
    }

    #[test]
    fn words_round_trip() {
        assert_eq!(parse_compact(Some(compact_word(true))), Some(true));
        assert_eq!(parse_compact(Some(compact_word(false))), Some(false));
        assert_eq!(parse_compact(None), None);
        assert_eq!(parse_compact(Some("junk")), None);
    }

    #[test]
    fn off_the_browser_nothing_happens() {
        assert!(!is_fullscreen());
        toggle_fullscreen();
        assert!(!is_fullscreen());
        save_compact("sheets", true);
        assert_eq!(load_compact("sheets"), None);
    }
}
