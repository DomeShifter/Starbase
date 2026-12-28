//! The browser's "Leave site?" prompt for unfinished work. A page cannot block Ctrl+W, but the
//! browser asks first when a `beforeunload` handler calls `preventDefault`. One handler is
//! installed the first time there is something to lose; it prompts only while there is.
//! What a field keeps on the tab's own list (`starbase_design::half_written`) counts by itself.

use std::cell::Cell;

use starbase_design::half_written::{asks_on_leaving, half_written};
use wasm_bindgen::JsCast as _;

thread_local! {
    static ENGINE: Cell<Option<&'static str>> = const { Cell::new(None) };
    static UNSAVED: Cell<bool> = const { Cell::new(false) };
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
    UNSAVED.get()
}

/// What the page would lose, besides what is on the list (cheap: call it every frame).
pub fn set(engine: Option<&'static str>, unsaved: bool) {
    ENGINE.set(engine);
    UNSAVED.set(unsaved);
    if !on() || INSTALLED.replace(true) {
        return;
    }
    let Some(window) = web_sys::window() else { return };
    let handler = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::BeforeUnloadEvent)>::new(|e: web_sys::BeforeUnloadEvent| {
        if asks_on_leaving(page_asks()) && !starbase_design::crash::reloading() {
            e.prevent_default();
            // Older browsers ask only when `returnValue` is set.
            e.set_return_value("unsaved changes");
        }
    });
    if window.add_event_listener_with_callback("beforeunload", handler.as_ref().unchecked_ref()).is_err() {
        log::error!("no unsaved-changes guard");
    }
    // The listener lives as long as the page.
    handler.forget();
}
