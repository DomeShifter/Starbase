//! Card 295: every app home writes its own address (`?app=<slug>`), so a refresh, a bookmark or
//! Back opens that app straight away. The pieces here are plain text work (testable without a
//! browser); the history calls themselves are the few lines in `write` (browser only).

/// The address query after switching to `slug`. Other parameters (the test hook's `test`, ...) stay.
/// `leave`: a real switch of app also drops the old app's own parameters (an open board, notebook,
/// album, folder, template page); the start-up rewrite keeps them (they say what to open inside the app).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn query_for_app(search: &str, slug: &str, leave: bool) -> String {
    let mut parts: Vec<String> = search
        .trim_start_matches('?')
        .split('&')
        .filter(|p| !p.is_empty())
        .filter(|p| {
            let key = p.split('=').next().unwrap_or("");
            key != "app" && !(leave && ["board", "notes", "album", "dir", "templates"].contains(&key))
        })
        .map(str::to_string)
        .collect();
    parts.insert(0, format!("app={slug}"));
    format!("?{}", parts.join("&"))
}

/// The app an address asks for: `?app=`, else an open board or notebook means Kanban or Notes.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn app_for_query(search: &str) -> Option<String> {
    let get = |key: &str| {
        search.trim_start_matches('?').split('&').find_map(|p| p.strip_prefix(key)?.strip_prefix('=')).filter(|v| !v.is_empty()).map(str::to_string)
    };
    get("app").or_else(|| get("board").map(|_| "kanban".to_string())).or_else(|| get("notes").map(|_| "notes".to_string()))
}

/// Puts `?app=<slug>` in the address bar without reloading. `push` (a real switch) adds a history
/// entry so Back returns; otherwise the entry is replaced (start-up, Back/Forward).
#[cfg(target_arch = "wasm32")]
pub(super) fn write(slug: &str, push: bool) {
    let Some(w) = web_sys::window() else { return };
    let search = w.location().search().unwrap_or_default();
    let path = w.location().pathname().unwrap_or_else(|_| "/".into());
    let url = format!("{path}{}", query_for_app(&search, slug, push));
    if url == format!("{path}{search}") {
        return;
    }
    if let Ok(h) = w.history() {
        let null = wasm_bindgen::JsValue::NULL;
        let _ = if push { h.push_state_with_url(&null, "", Some(&url)) } else { h.replace_state_with_url(&null, "", Some(&url)) };
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn current_search() -> String {
    web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static POPPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Back/Forward happened (browser only): `Home::logic` then shows the app the address names.
#[cfg(target_arch = "wasm32")]
pub(super) fn listen_for_history(ctx: &egui::Context) {
    use wasm_bindgen::JsCast;
    let Some(w) = web_sys::window() else { return };
    let ctx = ctx.clone();
    let on_pop = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
        POPPED.with(|p| p.set(true));
        ctx.request_repaint();
    });
    let _ = w.add_event_listener_with_callback("popstate", on_pop.as_ref().unchecked_ref());
    on_pop.forget();
}

#[cfg(target_arch = "wasm32")]
pub(super) fn take_popped() -> bool {
    POPPED.with(|p| p.replace(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_apps_writes_the_apps_own_address() {
        assert_eq!(query_for_app("", "slides", true), "?app=slides");
        assert_eq!(query_for_app("?app=drive&test=1", "photos", true), "?app=photos&test=1");
        // A real switch leaves the old app's board, notebook, album and folder behind.
        assert_eq!(query_for_app("?app=kanban&board=b1", "notes", true), "?app=notes");
        assert_eq!(query_for_app("?dir=Pics&album=ada%2F1", "people", true), "?app=people");
    }

    #[test]
    fn the_start_up_rewrite_keeps_what_to_open_inside_the_app() {
        assert_eq!(query_for_app("?album=ada%2F1", "photos", false), "?app=photos&album=ada%2F1");
        assert_eq!(query_for_app("?app=photos&album=ada%2F1", "photos", false), "?app=photos&album=ada%2F1");
    }

    #[test]
    fn old_links_still_name_their_app() {
        assert_eq!(app_for_query("?app=slides"), Some("slides".into()));
        assert_eq!(app_for_query("?board=b1"), Some("kanban".into()));
        assert_eq!(app_for_query("?notes=n1"), Some("notes".into()));
        assert_eq!(app_for_query("?dir=Pics"), None);
        assert_eq!(app_for_query("?app="), None);
        assert_eq!(app_for_query(""), None);
    }
}
