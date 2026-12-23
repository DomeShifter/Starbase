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

/// What this frame says about copying: its own Ctrl+C and Ctrl+X, a cut an app did itself, and where the
/// document's undo history stood at the end of the two frames before.
#[derive(Clone, Copy, Default)]
struct Frame {
    copy: bool,
    cut: bool,
    marks: Option<(u64, u64)>,
}

fn change(ctx: &Context, f: impl FnOnce(&mut Frame)) {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<Frame>(egui::Id::unique("starbase_copy_out"))));
}

/// Call with the frame's events before the app sees them.
pub fn begin(ctx: &Context, events: &[egui::Event]) {
    change(ctx, |f| {
        f.copy = events.iter().any(|e| matches!(e, egui::Event::Copy));
        f.cut = events.iter().any(|e| matches!(e, egui::Event::Cut));
    });
}

/// Takes the key press of Ctrl+X out: a browser sends it and then the cut itself (as `Event::Cut`), a desktop
/// program only gets the cut. An app that cuts on both takes the text out on the key and then has nothing left
/// to put on the clipboard (Slides).
pub fn cut_once(events: &mut Vec<egui::Event>) {
    events.retain(|e| {
        !matches!(e, egui::Event::Key { key: egui::Key::X, pressed: true, modifiers, .. } if modifiers.command && !modifiers.shift && !modifiers.alt)
    });
}

/// The app cut text in this frame by itself (a menu's Cut).
pub fn note_cut(ctx: &Context) {
    change(ctx, |f| f.cut = true);
}

/// Whether what this frame copied was a cut of text. `mark` counts the document's undo steps: a menu's Copy
/// adds none, a menu's Cut does (Slides hands its text out one frame later). Call once a frame.
pub fn taken(ctx: &Context, mark: u64) -> Taken {
    let mut cut = false;
    change(ctx, |f| {
        let (last, before) = f.marks.unwrap_or((mark, mark));
        cut = f.cut || (!f.copy && (mark != last || last != before));
        f.marks = Some((mark, last));
    });
    if cut { Taken::CutText } else { Taken::Copy }
}

/// The text this frame copied, taken from the drawing library: the last one, as it would.
#[cfg(any(test, target_arch = "wasm32"))]
fn take(ctx: &Context) -> Option<String> {
    let mut last = None;
    ctx.output_mut(|o| {
        o.commands.retain_mut(|c| match c {
            egui::OutputCommand::CopyText(t) => {
                last = Some(std::mem::take(t));
                false
            }
            _ => true,
        });
    });
    last
}

/// Puts what this frame copied on the clipboard. `rich`: the same text with its HTML, from an app that has
/// one. `bridge` copies through the page and says whether the clipboard took it; `write` is the browser's own
/// way, which only https has: plain text goes there, and formatted text the bridge did not take.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn deliver(
    ctx: &Context,
    rich: Option<(String, String)>,
    taken: Taken,
    bridge: impl Fn(&str, Option<&str>) -> bool,
    write: Option<impl FnOnce(String)>,
) {
    let plain = take(ctx);
    let (text, html) = match (rich, plain) {
        (Some((text, html)), _) => (text, Some(html)),
        (None, Some(text)) => (text, None),
        (None, None) => return,
    };
    if (html.is_some() || write.is_none()) && bridge(&text, html.as_deref()) {
        return;
    }
    match write {
        Some(write) => write(text),
        None => say(ctx, taken),
    }
}

/// Call at the end of every frame of the browser's app, after everything that copies.
#[cfg(target_arch = "wasm32")]
pub fn end_frame(ctx: &Context, rich: Option<(String, String)>, taken: Taken) {
    let clipboard = web_sys::window().filter(|w| w.is_secure_context()).map(|w| w.navigator().clipboard());
    let write = clipboard.map(|clipboard| {
        let ctx = ctx.clone();
        move |text: String| {
            let done = wasm_bindgen_futures::JsFuture::from(clipboard.write_text(&text));
            wasm_bindgen_futures::spawn_local(async move {
                if let Err(e) = done.await {
                    log::warn!("copying: {e:?}");
                    say(&ctx, taken);
                }
            });
        }
    });
    deliver(ctx, rich, taken, starbase_clipboard::copy, write);
}
