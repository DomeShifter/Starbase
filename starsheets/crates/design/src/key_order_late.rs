//! A letter whose key was pressed just before the drawing library moved the browser's keyboard
//! (card 430).
//!
//! The browser sends each key twice: `keydown`, then `keypress`, from which it makes the text.
//! While a box is being typed in, the keyboard is with a hidden input beside the canvas, and its
//! text is what the app gets; with no box it is with the canvas, whose letters are read from
//! `keydown`. Firefox can draw a frame between the two. When that frame closes the box (the Enter
//! before the letter), the `keydown` was the hidden input's and the `keypress` the canvas's: neither
//! made a text, and the letter was gone. [`Late`] sees that, and [`install`] gives it to the hidden
//! input after all.

/// What a key event was sent to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum At {
    /// The drawing library's hidden input.
    Hidden,
    Canvas,
    /// Another box of the page (the sign-in window).
    Other,
}

/// The letter pressed at the hidden input that has made no text yet.
#[derive(Default)]
pub struct Late(Option<String>);

impl Late {
    /// `letter`: the key types a character (no shortcut, nothing being composed).
    pub fn key_down(&mut self, at: At, key: &str, letter: bool) {
        self.0 = (letter && at == At::Hidden && key.chars().count() == 1).then(|| key.to_owned());
    }

    /// The browser made its text.
    pub fn text(&mut self) {
        self.0 = None;
    }

    /// Whether this is the letter that was lost between the two.
    pub fn key_press(&mut self, at: At, key: &str) -> bool {
        at == At::Canvas && self.0.take_if(|k| k == key).is_some()
    }
}

/// Listens (once) on the whole page and types such a letter into the hidden input, as the browser
/// would have: the app gets it in its place, before the keys pressed later.
#[cfg(target_arch = "wasm32")]
pub fn install() {
    use std::cell::{Cell, RefCell};
    use wasm_bindgen::{JsCast, closure::Closure};
    use web_sys::{Event, HtmlCanvasElement, HtmlInputElement, InputEvent, InputEventInit, KeyboardEvent};
    thread_local! {
        static DONE: Cell<bool> = const { Cell::new(false) };
        static LATE: RefCell<Late> = RefCell::default();
    }
    if DONE.replace(true) {
        return;
    }
    let Some(win) = web_sys::window() else { return };
    // The drawing library puts its hidden input right after its canvas.
    fn at(e: &Event) -> At {
        let Some(el) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else { return At::Other };
        if el.is_instance_of::<HtmlCanvasElement>() {
            At::Canvas
        } else if el.is_instance_of::<HtmlInputElement>() && el.previous_element_sibling().is_some_and(|c| c.is_instance_of::<HtmlCanvasElement>()) {
            At::Hidden
        } else {
            At::Other
        }
    }
    let on_event = Closure::<dyn FnMut(Event)>::new(|e: Event| {
        let Some(k) = e.dyn_ref::<KeyboardEvent>() else {
            LATE.with_borrow_mut(Late::text);
            return;
        };
        if e.type_() == "keydown" {
            // AltGr counts as Ctrl+Alt on Windows, but types.
            let shortcut = (k.ctrl_key() || k.alt_key() || k.meta_key()) && !k.get_modifier_state("AltGraph");
            LATE.with_borrow_mut(|l| l.key_down(at(&e), &k.key(), !shortcut && !k.is_composing()));
        } else if LATE.with_borrow_mut(|l| l.key_press(at(&e), &k.key()))
            && let Some(input) =
                e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()?.next_element_sibling()?.dyn_into::<HtmlInputElement>().ok())
        {
            input.set_value(&(input.value() + &k.key()));
            let init = InputEventInit::new();
            init.set_input_type("insertText");
            init.set_data(Some(&k.key()));
            if let Ok(typed) = InputEvent::new_with_event_init_dict("input", &init) {
                let _ = input.dispatch_event(&typed);
            }
        }
    });
    for name in ["keydown", "keypress", "input"] {
        let _ = win.add_event_listener_with_callback_and_bool(name, on_event.as_ref().unchecked_ref(), true);
    }
    on_event.forget();
}
