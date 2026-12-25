//! The Paste standard of every Starbase app (docs/decisions.md 2026-11-26, house-style.md
//! "Paste"). A menu Paste (Edit › Paste, a right-click Paste) has to paste what Ctrl+V would,
//! but a web page may only read the clipboard in some cases. So:
//!
//! 1. The app's own last copy counts only while the tab kept the focus: a blur or the tab
//!    being hidden forgets it ([`watch_focus`]), as something else may have been copied meanwhile.
//! 2. Own copy still current: menu Paste pastes it directly ([`PasteRoute::Own`]).
//! 3. Otherwise on https: read the clipboard (the browser may ask) ([`PasteRoute::Read`]).
//! 4. On http, or when the read was refused or empty: show the small "Press Ctrl+V now"
//!    prompt ([`PasteRoute::Prompt`]); it waits, and the Ctrl+V pastes at the place the menu
//!    was opened for. Its reason line can be switched off per browser ([`set_explain`]).

use std::cell::RefCell;

/// The prompt's title.
pub const PROMPT_TITLE: &str = "Press Ctrl+V now";
/// The prompt's one reason line (hidden after "Don't explain again").
pub const PROMPT_REASON: &str = "Browsers only let a page read the clipboard when you press Ctrl+V.";
/// The prompt's tick box.
pub const DONT_EXPLAIN: &str = "Don't explain again";
/// Where the browser remembers "Don't explain again" (localStorage).
pub const EXPLAIN_KEY: &str = "starbase.paste.explain";

/// What a menu Paste does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasteRoute {
    /// Paste the app's own copy at once.
    Own(String),
    /// Ask the browser for the clipboard (https only); on refusal fall back to [`PasteRoute::Prompt`].
    Read,
    /// Show "Press Ctrl+V now" and let the key paste.
    Prompt,
}

/// The decision of a menu Paste. `own`: the app's own copy if still current; `can_read`: the
/// page may try to read the clipboard (secure context; always true on the desktop app);
/// `read_failed`: a read was tried for this paste and gave nothing (refused or empty).
pub fn decide(own: Option<&str>, can_read: bool, read_failed: bool) -> PasteRoute {
    match own.filter(|t| !t.is_empty()) {
        Some(t) => PasteRoute::Own(t.to_string()),
        None if can_read && !read_failed => PasteRoute::Read,
        None => PasteRoute::Prompt,
    }
}

thread_local! {
    static OWN: RefCell<Option<String>> = const { RefCell::new(None) };
    static SUPPRESS: RefCell<bool> = const { RefCell::new(false) };
    static PROMPT: RefCell<bool> = const { RefCell::new(false) };
    #[cfg(not(target_arch = "wasm32"))]
    static EXPLAIN: RefCell<bool> = const { RefCell::new(true) };
}

/// Remembers text the app just copied (any route: Ctrl+C, a menu Copy, Cut).
pub fn remember(text: &str) {
    OWN.with(|c| *c.borrow_mut() = Some(text.replace("\r\n", "\n")));
}

/// The app's own copy, if the tab hasn't lost the focus since.
pub fn own_copy() -> Option<String> {
    OWN.with(|c| c.borrow().clone()).filter(|t| !t.is_empty())
}

/// For the test hook: `ownCopyCurrent`.
pub fn own_copy_current() -> bool {
    own_copy().is_some()
}

/// Forgets the app's own copy (the tab lost the focus or was hidden).
pub fn forget() {
    OWN.with(|c| *c.borrow_mut() = None);
}

/// While on, [`show_prompt`] does nothing. A caught Ctrl+V ([`take_prompt_paste`]) is followed in
/// the same frame by the Ctrl+V key itself, whose menu-Paste route would show the card again:
/// the app switches this on for the frame that applied the paste, and off at the next one.
pub fn suppress_prompt(on: bool) {
    SUPPRESS.with(|s| *s.borrow_mut() = on);
}

/// Shows the "Press Ctrl+V now" prompt.
pub fn show_prompt() {
    if SUPPRESS.with(|s| *s.borrow()) {
        return;
    }
    PROMPT.with(|p| *p.borrow_mut() = true);
}

/// For the app's drawing and the test hook (`pastePromptShown`).
pub fn prompt_shown() -> bool {
    PROMPT.with(|p| *p.borrow())
}

/// Closes the prompt.
pub fn close_prompt() {
    PROMPT.with(|p| *p.borrow_mut() = false);
}

/// One frame of the waiting prompt: `pasted` is whether this frame brought a paste (Ctrl+V),
/// `cancelled` whether Esc or a click outside it. Either closes it.
pub fn prompt_frame(pasted: bool, cancelled: bool) {
    if prompt_shown() && (pasted || cancelled) {
        close_prompt();
    }
}

/// Whether the prompt shows its reason line (false after "Don't explain again", per browser).
pub fn explain() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        storage().and_then(|s| s.get_item(EXPLAIN_KEY).ok().flatten()).is_none_or(|v| v != "off")
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        EXPLAIN.with(|e| *e.borrow())
    }
}

/// Sets whether the prompt explains itself (remembered in this browser).
pub fn set_explain(on: bool) {
    #[cfg(target_arch = "wasm32")]
    if let Some(s) = storage() {
        let _ = if on { s.remove_item(EXPLAIN_KEY) } else { s.set_item(EXPLAIN_KEY, "off") };
    }
    #[cfg(not(target_arch = "wasm32"))]
    EXPLAIN.with(|e| *e.borrow_mut() = on);
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// Whether this page may try to read the clipboard (a secure context: https or localhost).
pub fn can_read() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window().is_some_and(|w| w.is_secure_context())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        true
    }
}

/// The desktop app's direct read of the system clipboard (None when empty or unavailable).
#[cfg(not(target_arch = "wasm32"))]
pub fn read_native() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok().filter(|t| !t.is_empty())
}

/// Keeps the page's keyboard focus on the app while the prompt waits for Ctrl+V (call each
/// frame the prompt shows). Clicking a widget of the prompt (e.g. "Don't explain again") takes
/// egui's focus from the text being edited; eframe then blurs its hidden text input and the
/// browser's focus falls to the page body, where eframe ignores the paste event, so Ctrl+V did
/// nothing. Focusing the app's canvas again lets the paste through.
pub fn hold_page_focus() {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        let Some(d) = web_sys::window().and_then(|w| w.document()) else { return };
        let lost = match d.active_element() {
            None => true,
            Some(e) => d.body().is_some_and(|b| *b == e),
        };
        if lost
            && let Ok(Some(c)) = d.query_selector("canvas")
            && let Ok(c) = c.dyn_into::<web_sys::HtmlElement>()
        {
            let _ = c.focus();
        }
    }
}

/// Forgets the own copy whenever the window loses the focus or the tab is hidden (call once at
/// start). Checking `document.hasFocus()` once per frame wasn't enough: egui draws no frame
/// while the tab is in the background and has the focus back by the next one, so a copy made
/// in another app went unnoticed and menu Paste pasted the old own copy.
#[cfg(target_arch = "wasm32")]
pub fn watch_focus() {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    let Some(w) = web_sys::window() else { return };
    let on_blur = Closure::<dyn FnMut(web_sys::Event)>::new(|_: web_sys::Event| forget());
    let _ = w.add_event_listener_with_callback("blur", on_blur.as_ref().unchecked_ref());
    on_blur.forget();
    if let Some(d) = w.document() {
        let doc = d.clone();
        let on_vis = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
            if doc.visibility_state() == web_sys::VisibilityState::Hidden {
                forget();
            }
        });
        let _ = d.add_event_listener_with_callback("visibilitychange", on_vis.as_ref().unchecked_ref());
        on_vis.forget();
    }
}

thread_local! {
    /// Text pasted (Ctrl+V) while the prompt waited and the page, not eframe, got the event.
    static PROMPT_PASTE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The text of a Ctrl+V that [`install_prompt_paste`] caught, once.
pub fn take_prompt_paste() -> Option<String> {
    PROMPT_PASTE.with(|p| p.borrow_mut().take())
}

/// While the "Press Ctrl+V now" prompt waits, takes the browser's paste event itself. After a
/// menu click the page focus sits on the canvas, where eframe ignores paste events (#20: the
/// card stayed and Ctrl+V did nothing after right-click Paste). Call once at start; the app
/// reads the text with [`take_prompt_paste`]; `repaint` wakes it. Pastes into eframe's own text input are left alone.
#[cfg(target_arch = "wasm32")]
pub fn install_prompt_paste(repaint: impl Fn() + 'static) {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    let Some(w) = web_sys::window() else { return };
    let on = Closure::<dyn FnMut(web_sys::ClipboardEvent)>::new(move |e: web_sys::ClipboardEvent| {
        if !prompt_shown() {
            return;
        }
        let in_input = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.active_element())
            .is_some_and(|a| matches!(a.tag_name().as_str(), "INPUT" | "TEXTAREA"));
        if in_input {
            return;
        }
        let Some(text) = e.clipboard_data().and_then(|d| d.get_data("text/plain").ok()).filter(|t| !t.is_empty()) else {
            return;
        };
        e.prevent_default();
        e.stop_immediate_propagation();
        PROMPT_PASTE.with(|p| *p.borrow_mut() = Some(text.replace("\r\n", "\n")));
        close_prompt();
        repaint();
    });
    let _ = w.add_event_listener_with_callback_and_bool("paste", on.as_ref().unchecked_ref(), true);
    on.forget();
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    /// The browser's copy/cut event being handled right now (eframe runs the app inside it).
    static COPY_EVENT: RefCell<Option<web_sys::ClipboardEvent>> = const { RefCell::new(None) };
}

thread_local! {
    /// The last [`copy`]: whether the clipboard took it and how many characters (test hook).
    static LAST_COPY: RefCell<Option<(bool, usize)>> = const { RefCell::new(None) };
}

/// For the test hook: `lastCopy` = (clipboard took it, characters) of the last bridge copy.
pub fn last_copy() -> Option<(bool, usize)> {
    LAST_COPY.with(|c| *c.borrow())
}

#[cfg(target_arch = "wasm32")]
fn note_copy(ok: bool, text: &str) -> bool {
    LAST_COPY.with(|c| *c.borrow_mut() = Some((ok, text.chars().count())));
    ok
}

/// Copying on plain http (#20): the browser hides `navigator.clipboard` outside https, so
/// eframe's own copy does nothing there. A page may still fill the clipboard during the
/// browser's copy/cut event (Ctrl+C / Ctrl+X), and eframe runs the app inside that event; so
/// this notes the event (call once at start) and [`copy`] writes into it.
#[cfg(target_arch = "wasm32")]
pub fn install_copy_bridge() {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    let Some(w) = web_sys::window() else { return };
    for t in ["copy", "cut"] {
        let on = Closure::<dyn FnMut(web_sys::ClipboardEvent)>::new(|e: web_sys::ClipboardEvent| {
            COPY_EVENT.with(|c| *c.borrow_mut() = Some(e));
            // The event is over once the browser is back to its task queue.
            let clear = Closure::once_into_js(|| COPY_EVENT.with(|c| *c.borrow_mut() = None));
            if let Some(w) = web_sys::window() {
                let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(clear.unchecked_ref(), 0);
            }
        });
        let _ = w.add_event_listener_with_callback_and_bool(t, on.as_ref().unchecked_ref(), true);
        on.forget();
    }
}

thread_local! {
    /// (plain text, html) of the last paste event that carried HTML (card 171 slice 5).
    static PASTE_HTML: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
    /// The plain text of the last paste whose HTML was over the cap (card 366 S3).
    static PASTE_HTML_DROPPED: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Rich paste (card 171 slice 5): notes keep the look of pasted web/mail/Docs text. A capture-phase
/// paste listener (it runs before eframe's) remembers the event's `text/html` with its `text/plain`;
/// the app hands both to the note editor with [`take_paste_html`]. Browsers send no HTML for
/// Ctrl+Shift+V, so that stays plain. Call once at start.
#[cfg(target_arch = "wasm32")]
pub fn install_html_paste() {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    let Some(w) = web_sys::window() else { return };
    let on = Closure::<dyn FnMut(web_sys::ClipboardEvent)>::new(|e: web_sys::ClipboardEvent| {
        let Some(d) = e.clipboard_data() else { return };
        let (html, too_big) = html_within_cap(&d);
        let html = html.unwrap_or_default();
        let plain = d.get_data("text/plain").unwrap_or_default();
        PASTE_HTML_DROPPED.with(|c| *c.borrow_mut() = too_big.then(|| plain.clone()));
        PASTE_HTML.with(|c| *c.borrow_mut() = if html.is_empty() { None } else { Some((plain, html)) });
    });
    let _ = w.add_event_listener_with_callback_and_bool("paste", on.as_ref().unchecked_ref(), true);
    on.forget();
}

/// The most HTML (UTF-16 units, as the browser counts) one paste carries into the app; a bigger
/// copy is skipped and its plain text pastes (a huge page would only be copied and scanned).
pub const MAX_PASTE_HTML: u32 = 8 * 1024 * 1024;

/// Whether an HTML copy of `units` UTF-16 units is small enough to take.
pub fn html_fits(units: u32) -> bool {
    units > 0 && units <= MAX_PASTE_HTML
}

/// The event's `text/html`, measured on the JavaScript side first so an oversize copy never
/// reaches wasm memory: (the HTML, or `None` when empty, over the cap or unreadable; whether it
/// was left out for being over the cap).
#[cfg(target_arch = "wasm32")]
fn html_within_cap(d: &web_sys::DataTransfer) -> (Option<String>, bool) {
    use wasm_bindgen::JsCast;
    let text = js_sys::Reflect::get(d, &"getData".into())
        .ok()
        .and_then(|g| g.dyn_into::<js_sys::Function>().ok())
        .and_then(|get| get.call1(d, &"text/html".into()).ok())
        .and_then(|t| t.dyn_into::<js_sys::JsString>().ok());
    let Some(text) = text else { return (None, false) };
    if !html_fits(text.length()) {
        return (None, text.length() > MAX_PASTE_HTML);
    }
    (text.as_string(), false)
}

/// Test seam (every target): what the paste listener would store for a paste carrying `html`.
pub fn offer_paste_html(plain: &str, html: &str) {
    PASTE_HTML.with(|c| *c.borrow_mut() = if html.is_empty() { None } else { Some((plain.to_string(), html.to_string())) });
}

/// The same text for a paste check: line ends as eframe's paste turns them (CRLF to LF) and the
/// outer blanks ignored, since Excel and Word on Windows send CRLF and a trailing newline.
pub fn same_text(a: &str, b: &str) -> bool {
    a.replace("\r\n", "\n").trim() == b.replace("\r\n", "\n").trim()
}

/// Test seam (every target): what the paste listener stores for a paste whose HTML was over the
/// cap and was left out (its plain text is `plain`).
pub fn offer_paste_html_dropped(plain: &str) {
    PASTE_HTML_DROPPED.with(|c| *c.borrow_mut() = Some(plain.to_string()));
}

/// The plain text of the last paste whose HTML was left out for its size, once.
pub fn take_paste_html_dropped() -> Option<String> {
    PASTE_HTML_DROPPED.with(|c| c.borrow_mut().take())
}

/// The (plain, html) of the last paste that had HTML, once.
pub fn take_paste_html() -> Option<(String, String)> {
    PASTE_HTML.with(|c| c.borrow_mut().take())
}

/// Puts `text` (and `html`, if any) on the clipboard without the async clipboard API, so it
/// works on plain http too: inside a copy/cut event it fills that event; otherwise (a menu Copy)
/// it runs `document.execCommand("copy")`, which browsers allow shortly after a click or key,
/// and fills the copy event that raises. True when the clipboard took it.
#[cfg(target_arch = "wasm32")]
pub fn copy(text: &str, html: Option<&str>) -> bool {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    let fill = |e: &web_sys::ClipboardEvent| -> bool {
        let Some(d) = e.clipboard_data() else { return false };
        let ok = d.set_data("text/plain", text).is_ok();
        if let Some(h) = html.filter(|h| !h.is_empty()) {
            let _ = d.set_data("text/html", h);
        } else {
            // The app may have copied its own selection into this same event first (cells, a page's text). Left
            // there, its HTML would be pasted instead of these words (card 578).
            let _ = d.clear_data_with_format("text/html");
        }
        e.prevent_default();
        ok
    };
    // Once the event is over (its phase is NONE) the browser drops what is put in it and says nothing.
    if let Some(e) = COPY_EVENT.with(|c| c.borrow().clone()).filter(|e| e.event_phase() != web_sys::Event::NONE) {
        let ok = fill(&e);
        return note_copy(ok, text);
    }
    let Some(w) = web_sys::window() else { return note_copy(false, text) };
    let Some(doc) = w.document().and_then(|d| d.dyn_into::<web_sys::HtmlDocument>().ok()) else {
        return note_copy(false, text);
    };
    let filled = std::rc::Rc::new(std::cell::Cell::new(false));
    let (t, h, f) = (text.to_string(), html.map(str::to_string), filled.clone());
    // Our own copy event must not reach eframe (it would run the app again).
    let once = Closure::<dyn FnMut(web_sys::ClipboardEvent)>::new(move |e: web_sys::ClipboardEvent| {
        if let Some(d) = e.clipboard_data() {
            f.set(d.set_data("text/plain", &t).is_ok());
            if let Some(h) = h.as_deref().filter(|h| !h.is_empty()) {
                let _ = d.set_data("text/html", h);
            }
        }
        e.prevent_default();
        e.stop_immediate_propagation();
    });
    let _ = w.add_event_listener_with_callback_and_bool("copy", once.as_ref().unchecked_ref(), true);
    let ran = doc.exec_command("copy").unwrap_or(false);
    let _ = w.remove_event_listener_with_callback_and_bool("copy", once.as_ref().unchecked_ref(), true);
    note_copy(ran && filled.get(), text)
}

#[cfg(test)]
mod same_text_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_bridge_copy_on_the_desktop() {
        // The desktop app copies through egui/arboard; the browser copy bridge never runs there.
        assert_eq!(last_copy(), None);
    }

    #[test]
    fn own_copy_pastes_directly() {
        assert_eq!(decide(Some("a\tb"), false, false), PasteRoute::Own("a\tb".into()));
        assert_eq!(decide(Some("x"), true, false), PasteRoute::Own("x".into()));
    }

    #[test]
    fn without_own_copy_https_reads_and_http_prompts() {
        assert_eq!(decide(None, true, false), PasteRoute::Read);
        assert_eq!(decide(Some(""), true, false), PasteRoute::Read);
        assert_eq!(decide(None, false, false), PasteRoute::Prompt);
        // A refused (or empty) read: the prompt.
        assert_eq!(decide(None, true, true), PasteRoute::Prompt);
    }

    #[test]
    fn focus_loss_forgets_the_own_copy() {
        remember("one\r\ntwo");
        assert_eq!(own_copy().as_deref(), Some("one\ntwo"));
        assert!(own_copy_current());
        forget();
        assert!(!own_copy_current());
        assert_eq!(decide(own_copy().as_deref(), false, false), PasteRoute::Prompt);
    }

    #[test]
    fn prompt_waits_for_ctrl_v_or_cancel() {
        show_prompt();
        prompt_frame(false, false);
        assert!(prompt_shown());
        prompt_frame(true, false);
        assert!(!prompt_shown());
        show_prompt();
        prompt_frame(false, true);
        assert!(!prompt_shown());
    }

    #[test]
    fn dont_explain_again_is_remembered() {
        assert!(explain());
        set_explain(false);
        assert!(!explain());
        set_explain(true);
        assert!(explain());
    }
}
