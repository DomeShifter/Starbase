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
            Taken::CutText => "Couldn't cut. Undo brings it back",
        }
    }
}

/// Says on the message bar that the clipboard did not take it.
pub fn say(ctx: &Context, taken: Taken) {
    crate::ui::message_bar::say(ctx, "clipboard", taken.refused(), None);
}

/// The clipboard took a copy: the message about one it refused goes. Another frame only when there was one:
/// after a big copy a frame costs time.
pub fn took(ctx: &Context) {
    if crate::ui::message_bar::current(ctx).is_some_and(|m| m.owner == "clipboard") {
        crate::ui::message_bar::clear(ctx, "clipboard");
        ctx.request_repaint();
    }
}

/// Said by a button that copies, when the clipboard did not take it.
pub const AGAIN: &str = "Couldn't copy, try again";

/// What became of [`button`]'s copy for `what`, once: whether the clipboard took it. A button says "Copied"
/// only after this. An answer that came while the button was not there is dropped.
pub fn answered(ctx: &Context, what: &'static str) -> Option<bool> {
    let (ok, came): (bool, u64) = ctx.data_mut(|d| d.remove_temp(egui::Id::unique(("starbase_copy_button", what))))?;
    (ctx.cumulative_pass_nr() <= came + 1).then_some(ok)
}

/// The clipboard's answer to [`button`]. What it took is newer than what the app copied before, so a menu's
/// Paste must not bring that.
pub(crate) fn answer(ctx: &Context, what: &'static str, ok: bool) {
    if ok {
        starbase_clipboard::forget();
        took(ctx);
    }
    let now = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("starbase_copy_button", what)), (ok, now)));
    ctx.request_repaint();
}

/// Copies `text` for a button that says itself what became of it ([`answered`]): Copy link and the like.
pub fn button(ctx: &Context, what: &'static str, text: &str) {
    #[cfg(target_arch = "wasm32")]
    match clipboard() {
        Some(c) => {
            let ctx = ctx.clone();
            write(&c, text, move |ok| answer(&ctx, what, ok));
        }
        None => answer(ctx, what, starbase_clipboard::copy(text, None)),
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        ctx.copy_text(text.into());
        answer(ctx, what, true);
    }
}

/// The browser's own clipboard, which only an https page has, and not in every browser.
#[cfg(target_arch = "wasm32")]
fn clipboard() -> Option<web_sys::Clipboard> {
    web_sys::window().filter(|w| w.is_secure_context()).map(|w| w.navigator().clipboard()).filter(|c| !c.is_undefined() && !c.is_null())
}

/// Writes `text` there and tells `done` whether it was taken.
#[cfg(target_arch = "wasm32")]
fn write(clipboard: &web_sys::Clipboard, text: &str, done: impl FnOnce(bool) + 'static) {
    let written = wasm_bindgen_futures::JsFuture::from(clipboard.write_text(text));
    wasm_bindgen_futures::spawn_local(async move {
        done(written.await.inspect_err(|e| log::warn!("copying: {e:?}")).is_ok());
    });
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
///
/// Words marked on the screen take Ctrl+X as well as Ctrl+C, and they cannot be cut: every app and text box gets
/// a Copy instead, so nothing behind the words is cut while the clipboard gets the words (card 578).
pub fn begin(ctx: &Context, events: &mut Vec<egui::Event>) {
    if crate::ui::words_selected(ctx) {
        copy_not_cut(events);
    }
    change(ctx, |f| {
        f.copy = events.iter().any(|e| matches!(e, egui::Event::Copy));
        f.cut = events.iter().any(|e| matches!(e, egui::Event::Cut));
    });
}

/// Makes a Cut a Copy. The key press the browser sends with it goes: Docs cuts by the key when no Cut came along.
/// Shift+Delete is a cut only when the browser says so; alone it stays what the app makes of it.
pub(crate) fn copy_not_cut(events: &mut Vec<egui::Event>) {
    use egui::{Event, Key};
    let cut = events.contains(&Event::Cut);
    events.retain(|e| match e {
        Event::Key { key: Key::X, pressed: true, modifiers: m, .. } => !m.command || m.shift || m.alt,
        Event::Key { key: Key::Delete, pressed: true, modifiers: m, .. } => !(cut && m.shift),
        Event::Key { key: Key::Cut, pressed: true, .. } => false,
        _ => true,
    });
    for e in events.iter_mut().filter(|e| **e == Event::Cut) {
        *e = Event::Copy;
    }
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
        took(ctx);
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
    let write = clipboard().map(|c| {
        let ctx = ctx.clone();
        move |text: String| {
            write(&c, &text, move |ok| if ok { took(&ctx) } else { say(&ctx, taken) });
        }
    });
    deliver(ctx, rich, taken, starbase_clipboard::copy, write);
}

/// Hands out the words marked on the screen that this pass copied: the drawing library adds them when the
/// pass ends, after the app's own [`end_frame`]. Left there they reached the clipboard on https only (card 578).
/// Runs inside the browser's copy event like the rest. Off the web the drawing library's own way does it.
pub(crate) fn marked_words(ctx: &Context) {
    #[cfg(target_arch = "wasm32")]
    end_frame(ctx, None, Taken::Copy);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = ctx;
}
