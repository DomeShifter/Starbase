//! The browser's "Leave site?" prompt for unfinished work. A page cannot block Ctrl+W, but the
//! browser asks first when a `beforeunload` handler calls `preventDefault`. One handler is
//! installed the first time there is something to lose; it prompts only while there is.
//! `saving` also covers a file that was never sent to the server; it makes the page save at once when it is left or hidden.
//! What a field keeps on the tab's own list (`starbase_design::half_written`) counts by itself.

use std::cell::Cell;

use starbase_design::half_written::{asks_on_leaving, half_written};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast as _;

thread_local! {
    static ENGINE: Cell<Option<&'static str>> = const { Cell::new(None) };
    static UNSAVED: Cell<bool> = const { Cell::new(false) };
    /// On its way to the server, or never sent there.
    static SAVING: Cell<bool> = const { Cell::new(false) };
    static SAVE_NOW: Cell<bool> = const { Cell::new(false) };
    static INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// Whether leaving now would lose something, as last said.
pub fn on() -> bool {
    half_written().is_some() || page_asks()
}

fn page_asks() -> bool {
    engine().is_some() || unsaved()
}

/// What is half written in the spreadsheet itself ("in a cell").
pub fn engine() -> Option<&'static str> {
    ENGINE.get()
}

pub fn unsaved() -> bool {
    UNSAVED.get() || SAVING.get()
}

/// Files says each frame whether a save is still to come; `false` also just before the page is left on purpose.
pub fn set_saving(on: bool) {
    SAVING.set(on);
}

/// The page is being left or hidden while a save is still to come: it goes now, not after the pause.
fn save_now() {
    if SAVING.get() {
        SAVE_NOW.set(true);
    }
}

pub fn wants_save_now() -> bool {
    SAVE_NOW.get()
}

pub fn take_save_now() -> bool {
    SAVE_NOW.take()
}

/// What the page would lose, besides what is on the list (cheap: call it every frame).
pub fn set(engine: Option<&'static str>, unsaved: bool) {
    ENGINE.set(engine);
    UNSAVED.set(unsaved);
    if !on() || INSTALLED.replace(true) {
        return;
    }
    #[cfg(target_arch = "wasm32")]
    listen();
}

#[cfg(target_arch = "wasm32")]
fn listen() {
    let Some(window) = web_sys::window() else { return };
    let handler = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::BeforeUnloadEvent)>::new(|e: web_sys::BeforeUnloadEvent| {
        // The crash message's Reload: this app can't save any more, and the message said so.
        if !starbase_design::crash::reloading() && asks_on_leaving(page_asks()) {
            save_now();
            e.prevent_default();
            // Older browsers ask only when `returnValue` is set.
            e.set_return_value("unsaved changes");
        }
    });
    if window.add_event_listener_with_callback("beforeunload", handler.as_ref().unchecked_ref()).is_err() {
        log::error!("no unsaved-changes guard");
    }
    // The listeners live as long as the page.
    handler.forget();
    let Some(document) = window.document() else { return };
    let hidden = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(|| {
        if web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.hidden()) {
            save_now();
        }
    });
    if document.add_event_listener_with_callback("visibilitychange", hidden.as_ref().unchecked_ref()).is_err() {
        log::error!("no save when the tab is hidden");
    }
    hidden.forget();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Card 583: a file that was never sent, or is on its way, is asked about without a change in it, and goes now
    /// when the page is left; what is only typed doesn't start a save.
    #[test]
    fn unload_guard_asks_and_saves_now_while_a_save_is_to_come() {
        set(None, false);
        save_now();
        assert!(!on() && !unsaved() && !take_save_now(), "nothing to lose");
        set(Some("in a cell"), false);
        save_now();
        assert!(on() && asks_on_leaving(page_asks()) && !wants_save_now(), "typed, but no save to come");
        set(None, false);
        set_saving(true);
        assert!(on() && unsaved() && asks_on_leaving(page_asks()));
        save_now();
        assert!(wants_save_now() && take_save_now() && !take_save_now(), "once");
        set_saving(false);
        assert!(!on(), "left on purpose");
    }
}
