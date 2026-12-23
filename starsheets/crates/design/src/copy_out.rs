//! What the app copied in a frame goes to the clipboard here, in Sheets, Docs and Slides alike (card 430).
//!
//! The drawing library's own way needs https, and says nothing when it fails. On plain http the page's copy
//! bridge (`starbase_clipboard::copy`) does it. When the clipboard took nothing the person is told: the next
//! paste would bring something older.

use egui::Context;

/// What was asked for, so that a failure says the right thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    Copy,
    /// Cells or files: they stay where they are until they are pasted.
    CutLater,
    /// Text that is gone from the page already.
    CutText,
}

impl Taken {
    /// The message when the clipboard did not take it.
    pub fn refused(self) -> &'static str {
        match self {
            Taken::Copy => "Couldn't copy, press Ctrl+C again",
            Taken::CutLater => "Couldn't cut, press Ctrl+X again",
            Taken::CutText => "Couldn't cut. Undo brings the text back",
        }
    }
}

/// Says on the message bar that the clipboard did not take it.
pub fn say(ctx: &Context, taken: Taken) {
    crate::ui::message_bar::say(ctx, "clipboard", taken.refused(), None);
}

/// Today's behaviour, for the tests written before the fix.
#[cfg(test)]
pub(crate) fn begin(_ctx: &Context, _events: &[egui::Event]) {}
#[cfg(test)]
pub(crate) fn note_cut(_ctx: &Context) {}
#[cfg(test)]
pub(crate) fn taken(_ctx: &Context, _mark: u64) -> Taken {
    Taken::Copy
}
#[cfg(test)]
pub(crate) fn deliver(
    ctx: &Context,
    rich: Option<(String, String)>,
    _taken: Taken,
    bridge: impl Fn(&str, Option<&str>) -> bool,
    _write: Option<impl FnOnce(String)>,
) {
    if let Some((text, html)) = rich {
        ctx.output_mut(|o| o.commands.clear());
        bridge(&text, Some(&html));
    }
}
