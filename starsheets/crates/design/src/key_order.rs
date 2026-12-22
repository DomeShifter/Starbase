//! Keys are taken in the order they were pressed, however many arrive in one drawn frame (card 430).
//!
//! The browser hands egui its keys in the right order, but a widget looks for Enter, Tab, Escape or an
//! arrow anywhere among the frame's keys, not at its place between the letters. So when "11 Enter 22"
//! arrives within one frame (fast typing, or a page that draws slowly) the box takes all four digits and
//! then the Enter: "22" lands in the cell above, or is lost with the box that closed.
//!
//! [`step`] runs before each frame, on the browser's raw input. A key that ends or moves what is being
//! typed is the last one of its frame, and so is a mouse button; what came after it waits for the next
//! frame, ahead of the new events. Nothing is dropped and nothing changes places.

use egui::{Context, Event, RawInput};

/// Who has the keys as the frame begins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Something that takes its keys one by one, in order: a page of Docs, a slide, a file list.
    Page,
    /// A text box.
    Box,
    /// Sheets' grid with no cell being typed in.
    Grid,
    /// A cell being typed in, in the grid or the formula bar. `arrows`: an arrow leaves the cell or
    /// picks from a list. `settle`: Enter and Tab depend on what the letters before them brought up
    /// (a formula's suggestions), so those letters are drawn first.
    Cell { arrows: bool, settle: bool },
}

/// [`Place::Box`] while a text box has the keys, else [`Place::Page`]: for an app without cells.
pub fn box_or_page(ctx: &Context) -> Place {
    if ctx.text_edit_focused() { Place::Box } else { Place::Page }
}

/// The tests come first: this hands every key on at once, as before card 430.
pub fn step(_ctx: &Context, _raw: &mut RawInput, _place: Place) {}

/// See [`step`].
pub fn put_back(_ctx: &Context, _events: Vec<Event>) {}
