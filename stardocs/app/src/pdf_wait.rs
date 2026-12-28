//! Card 625: a PDF, or a print, asked for before the colour emoji font is there waits for it. At
//! most [`LONGEST`]; then, or when the font can't be had, emoji are black and white and a line says so.

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::Value;
use wordcraft_engine::Session;
use wordcraft_ui_egui::{PdfAsk, WordApp};

use crate::bundled_fonts::EmojiFont;
use crate::without_names_window::{HELD, make_pdf};

/// Seconds a PDF waits.
const LONGEST: f64 = 10.0;
const BAR: &str = "pdf-wait";

struct Held {
    /// The document it was asked for.
    document: u64,
    id: String,
    params: Value,
    /// What it is made from: the document as it was then, without its suggestions.
    copy: Rc<Session>,
    /// When it was first seen waiting (egui's seconds).
    since: Option<f64>,
}

/// The PDF that waits: one, so a second press doesn't make a second file. One without names (card 628) waits beside
/// it, so that neither comes instead of the other. They are made in the order they were asked for.
#[derive(Clone, Default)]
pub struct PdfWait(Rc<RefCell<Vec<Held>>>);

impl PdfWait {
    /// For [`wordcraft_ui_egui::Services::hold_pdf`]: keeps the command when the document has an emoji
    /// and the font isn't there.
    pub fn hold(&self, ask: PdfAsk<'_>, font: EmojiFont) -> bool {
        let hold = ask.emoji && font != EmojiFont::Here;
        if hold {
            let mut held = self.0.borrow_mut();
            let since = held.iter().find_map(|h| h.since);
            held.retain(|h| h.document == ask.document && (h.id == HELD) != (ask.id == HELD));
            held.push(Held { document: ask.document, id: ask.id.to_string(), params: ask.params.clone(), copy: ask.copy.clone(), since });
        }
        hold
    }

    /// Once a frame, after the font's fetch was looked at: says that the PDF is being prepared, and makes it
    /// when it can be made. With another document or version on the page it isn't made: it would be the wrong one.
    pub fn tick(&self, app: &mut WordApp, ctx: &egui::Context, font: EmojiFont) {
        use starbase_design::ui::message_bar;
        let now = ctx.input(|i| i.time);
        let since = {
            let mut held = self.0.borrow_mut();
            let Some(h) = held.first_mut() else { return };
            if h.document != app.session.document_id() {
                held.clear();
                message_bar::say(ctx, BAR, "The document on the page changed, so no PDF was made", None);
                return;
            }
            let Some(since) = h.since else {
                // A font that failed before is asked for again in the next frame.
                message_bar::say_until_closed(ctx, BAR, if is_print(&h.id) { "Preparing to print…" } else { "Preparing the PDF…" });
                h.since = Some(now);
                ctx.request_repaint();
                return;
            };
            since
        };
        let left = since + LONGEST - now;
        if matches!(font, EmojiFont::Coming | EmojiFont::NotAsked) && left > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left.min(0.5)));
            return;
        }
        message_bar::clear(ctx, BAR);
        let mut said: Vec<String> = Vec::new();
        for h in self.0.take() {
            // The same about both is said once.
            let line = Self::make(app, h, font).filter(|l| !said.contains(l));
            said.extend(line);
        }
        // All in one message: a second one would take the place of the first.
        if let [first, _, ..] = said.as_mut_slice()
            && !first.ends_with('.')
        {
            first.push('.');
        }
        if !said.is_empty() {
            message_bar::say(ctx, BAR, &said.join(" "), None);
        }
    }

    /// Gives what is to be said about it.
    fn make(app: &mut WordApp, h: Held, font: EmojiFont) -> Option<String> {
        let colour = font == EmojiFont::Here;
        if !colour {
            wordcraft_fonts::FontDb::global().set_color_emoji_missing(true);
        }
        let print = is_print(&h.id);
        let nameless = h.id == HELD;
        let made = if nameless { make_pdf(app, &h.copy, &h.params) } else { app.run_held_pdf(&h.id, h.params, h.copy).map(drop) };
        if let Err(e) = made {
            log::warn!("{}: {e}", h.id);
            app.status(e.clone());
            // Its window is closed by now.
            nameless.then_some(e)
        } else if !colour {
            let what = if print { "they print" } else { "they are" };
            let place = if print { "" } else { " in the PDF" };
            Some(format!("Couldn't load the colour emoji, so {what} in black and white{place}"))
        } else {
            None
        }
    }
}

fn is_print(id: &str) -> bool {
    id.starts_with("ui.print")
}
