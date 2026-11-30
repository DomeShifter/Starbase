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

/// The remembered compact flag of `app` in this browser, if one was stored.
pub fn load_compact(app: &str) -> Option<bool> {
    #[cfg(target_arch = "wasm32")]
    return parse_compact(web::get(&compact_key(app)).as_deref());
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = app;
        None
    }
}

/// Remembers `app`'s compact flag in this browser.
pub fn save_compact(app: &str, on: bool) {
    #[cfg(target_arch = "wasm32")]
    web::set(&compact_key(app), compact_word(on));
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (app, on);
}

#[cfg(test)]
mod tests {
    use super::*;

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
