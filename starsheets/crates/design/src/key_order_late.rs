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

/// Whether a key pressed with these held types its character: never a shortcut's, nor one that is
/// part of an accent or a Japanese or Chinese word being composed. AltGr types, and counts as
/// Ctrl+Alt on Windows.
pub fn types(ctrl: bool, alt: bool, meta: bool, alt_gr: bool, composing: bool) -> bool {
    !meta && !composing && (alt_gr || !(ctrl || alt))
}

/// The letter pressed at the hidden input that has made no text yet, and the one given to it last.
#[derive(Default)]
pub struct Late {
    pressed: Option<String>,
    given: Option<String>,
}

impl Late {
    /// `letter`: see [`types`].
    pub fn key_down(&mut self, at: At, key: &str, letter: bool) {
        let pressed = (letter && at == At::Hidden && key.chars().count() == 1).then(|| key.to_owned());
        *self = Late { pressed, given: None };
    }

    /// The browser composes: its text comes from there.
    pub fn compose(&mut self) {
        *self = Late::default();
    }

    /// The browser made `text`. True: it is the letter already given, which must not come twice.
    pub fn text(&mut self, text: &str) -> bool {
        self.pressed = None;
        self.given.take().is_some_and(|g| g == text)
    }

    /// Whether this is the letter that was lost between the two: it is given now.
    pub fn key_press(&mut self, at: At, key: &str) -> bool {
        let lost = at == At::Canvas && self.pressed.as_deref() == Some(key);
        if lost {
            self.given = self.pressed.take();
        }
        lost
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
    // `Fn`, not `FnMut`: the text given below is an event too, and comes back here while this runs.
    let on_event = Closure::<dyn Fn(Event)>::new(|e: Event| {
        if !e.is_trusted() {
            return; // its own
        }
        let kind = e.type_();
        if kind == "compositionstart" {
            LATE.with_borrow_mut(Late::compose);
        } else if let Some(made) = e.dyn_ref::<InputEvent>() {
            let text = made.data().filter(|_| !made.is_composing() && made.input_type() == "insertText").unwrap_or_default();
            if LATE.with_borrow_mut(|l| l.text(&text)) {
                e.stop_immediate_propagation();
                if let Some(input) = e.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok()) {
                    let value = input.value();
                    input.set_value(value.strip_suffix(&text).unwrap_or(&value));
                }
            }
        } else if let Some(k) = e.dyn_ref::<KeyboardEvent>() {
            let letter = types(k.ctrl_key(), k.alt_key(), k.meta_key(), k.get_modifier_state("AltGraph"), k.is_composing());
            if kind == "keydown" {
                LATE.with_borrow_mut(|l| l.key_down(at(&e), &k.key(), letter));
            } else if letter && LATE.with_borrow_mut(|l| l.key_press(at(&e), &k.key())) {
                give(&e, &k.key());
            }
        }
    });
    /// Types `letter` into the hidden input beside the canvas the event was sent to.
    fn give(e: &Event, letter: &str) {
        let beside = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()?.next_element_sibling()?.dyn_into::<HtmlInputElement>().ok());
        let Some(input) = beside else { return };
        input.set_value(&(input.value() + letter));
        let init = InputEventInit::new();
        init.set_input_type("insertText");
        init.set_data(Some(letter));
        if let Ok(typed) = InputEvent::new_with_event_init_dict("input", &init) {
            let _ = input.dispatch_event(&typed);
        }
    }
    for name in ["keydown", "keypress", "input", "compositionstart"] {
        let _ = win.add_event_listener_with_callback_and_bool(name, on_event.as_ref().unchecked_ref(), true);
    }
    on_event.forget();
}
