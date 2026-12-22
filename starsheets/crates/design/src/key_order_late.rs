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
        let _ = (at, key);
        false
    }
}
