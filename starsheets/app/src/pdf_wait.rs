//! Card 671: a PDF, or a print, brings along the fonts of the screen. One asked for while a font of
//! the spreadsheet is still coming waits for it. At most [`LONGEST`]; then, or when the font can't be
//! had, it is made as the screen is, and a line says which font is missing.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gridcraft_ui_egui::SheetApp;
use serde_json::Value;

/// Seconds a PDF waits.
pub(crate) const LONGEST: f64 = 10.0;
pub(crate) const BAR: &str = "pdf-wait";

/// How far a file of a web font is on its way from the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    Coming,
    Got,
    /// This font has no bold, or no italic: the screen draws those with what there is.
    None,
    Failed,
}

/// One of the four files of a font.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Face {
    pub bold: bool,
    pub italic: bool,
}

impl Face {
    pub const ALL: [Face; 4] = [
        Face { bold: false, italic: false },
        Face { bold: true, italic: false },
        Face { bold: false, italic: true },
        Face { bold: true, italic: true },
    ];

    /// Its file on the server.
    #[cfg(any(target_arch = "wasm32", test))]
    pub fn file(self) -> &'static str {
        match (self.bold, self.italic) {
            (false, false) => "regular",
            (true, false) => "bold",
            (false, true) => "italic",
            (true, true) => "bolditalic",
        }
    }

    /// "Georgia Bold".
    fn of(self, font: &str) -> String {
        format!("{font}{}{}", if self.bold { " Bold" } else { "" }, if self.italic { " Italic" } else { "" })
    }
}

/// The web fonts asked for so far, by the name in the workbook.
#[derive(Clone, Default)]
pub struct WebFonts {
    asked: Rc<RefCell<HashMap<String, HashMap<Face, Load>>>>,
    /// Look for fonts to ask for, though no workbook changed.
    again: Rc<Cell<bool>>,
    /// In a test: what the screen draws in. The set of the screen's fonts is one for all tests.
    #[cfg(test)]
    pub on_screen: Rc<RefCell<Option<Vec<(String, Face)>>>>,
}

/// The menu name of a web font.
pub fn menu_name(name: &str) -> Option<&'static str> {
    crate::fonts::WEB_FONTS.iter().map(|(menu, _)| *menu).find(|m| m.eq_ignore_ascii_case(name))
}

impl WebFonts {
    /// The files of `name` that nobody has asked the server for; the caller does.
    pub fn ask(&self, name: &str) -> Vec<Face> {
        let mut asked = self.asked.borrow_mut();
        let of = asked.entry(name.to_string()).or_default();
        let new: Vec<Face> = Face::ALL.into_iter().filter(|f| !of.contains_key(f)).collect();
        of.extend(new.iter().map(|f| (*f, Load::Coming)));
        new
    }

    /// The server's answer (0: none came).
    pub fn answered(&self, name: &str, face: Face, status: u16) {
        let load = match status {
            200 => Load::Got,
            // Every font has a regular.
            404 if face.bold || face.italic => Load::None,
            _ => Load::Failed,
        };
        self.asked.borrow_mut().entry(name.to_string()).or_default().insert(face, load);
    }

    /// Once: a font that failed is to be asked for again.
    pub fn take_again(&self) -> bool {
        self.again.take()
    }

    fn forget_failed(&self) {
        for of in self.asked.borrow_mut().values_mut() {
            of.retain(|_, load| *load != Load::Failed);
        }
        self.again.set(true);
    }

    /// The files of a web font that the screen can't draw in, though there are such.
    fn missing(&self, name: &str, ctx: &egui::Context) -> Vec<Missing> {
        if menu_name(name).is_none() {
            return Vec::new();
        }
        let asked = self.asked.borrow();
        let load_of = |face| asked.get(name).and_then(|of| of.get(&face)).copied().unwrap_or(Load::Coming);
        // The screen takes a font that has arrived a frame or two later.
        let drawn = |face: Face| {
            #[cfg(test)]
            if let Some(drawn) = &*self.on_screen.borrow() {
                return drawn.contains(&(name.to_string(), face));
            }
            ctx.fonts(|f| gridcraft_ui_egui::fonts::has_web_face(f.definitions(), name, face.bold, face.italic))
        };
        let missing = Face::ALL.into_iter().map(|face| Missing { name: name.to_string(), face, load: load_of(face) });
        missing.filter(|m| m.load != Load::None && !(m.load == Load::Got && drawn(m.face))).collect()
    }

    /// Of the fonts `names`, with a name in it as often as it likes.
    fn all_missing(&self, names: &[String], ctx: &egui::Context) -> Vec<Missing> {
        let mut names: Vec<&String> = names.iter().collect();
        names.sort();
        names.dedup();
        names.iter().flat_map(|n| self.missing(n, ctx)).collect()
    }

    /// How many files of these fonts may still come.
    pub(crate) fn coming(&self, names: &[String], ctx: &egui::Context) -> usize {
        self.all_missing(names, ctx).iter().filter(|m| m.load != Load::Failed).count()
    }

    /// Asks once more for those of these fonts that failed.
    pub(crate) fn try_failed_again(&self, names: &[String], ctx: &egui::Context) {
        if self.all_missing(names, ctx).iter().any(|m| m.load == Load::Failed) {
            self.forget_failed();
        }
    }

    /// Those of these fonts that the print made just now had to do without, in words.
    pub(crate) fn printed_without(&self, app: &SheetApp, names: &[String], ctx: &egui::Context, print: bool) -> Option<String> {
        said_without(app, &self.all_missing(names, ctx), print)
    }
}

/// Only the fonts of what was printed: a workbook lists some that no cell has.
fn said_without(app: &SheetApp, missing: &[Missing], print: bool) -> Option<String> {
    let used = app.session.print_fonts.used();
    let printed = |m: &&Missing| used.iter().any(|(name, bold, italic)| *name == m.name && *bold == m.face.bold && *italic == m.face.italic);
    let mut names: Vec<String> = missing.iter().filter(printed).filter_map(|m| Some(m.face.of(menu_name(&m.name)?))).collect();
    names.dedup();
    without(&names, print)
}

struct Missing {
    name: String,
    face: Face,
    load: Load,
}

struct Held {
    /// The workbook and the sheet it was asked for.
    of: (u64, usize),
    id: String,
    params: Value,
    /// When it was first seen waiting (egui's seconds).
    since: Option<f64>,
    /// What the line at the bottom says. It has an ×, which stops the PDF.
    words: String,
    /// The line was there after the last frame.
    said: bool,
}

/// The PDF or print that waits: one, the last that was asked for.
#[derive(Clone, Default)]
pub struct PdfWait(Rc<RefCell<Option<Held>>>);

fn shown(app: &SheetApp) -> (u64, usize) {
    app.session.active().map_or((0, 0), |d| (d.uid, d.wb.active_sheet()))
}

impl PdfWait {
    /// For `Services::hold_pdf`: keeps the command while a font of the spreadsheet isn't there.
    pub fn hold(&self, app: &SheetApp, id: &str, params: &Value, fonts: &WebFonts, ctx: &egui::Context) -> bool {
        let missing = fonts.all_missing(&app.used_fonts(), ctx);
        if missing.is_empty() {
            // One that waits is made in the next frame.
            return false;
        }
        let of = shown(app);
        let before = self.0.borrow_mut().take().filter(|h| h.of == of);
        if missing.iter().any(|m| m.load == Load::Failed) {
            fonts.forget_failed();
        }
        let words = match (&before, is_print(id)) {
            (Some(b), print) if is_print(&b.id) == print => b.words.clone(),
            (Some(_), true) => "Preparing to print… The PDF asked for just before won't be made".to_string(),
            (Some(_), false) => "Preparing the PDF… The print asked for just before won't be made".to_string(),
            (None, true) => "Preparing to print…".to_string(),
            (None, false) => "Preparing the PDF…".to_string(),
        };
        let since = before.and_then(|b| b.since);
        *self.0.borrow_mut() = Some(Held { of, id: id.to_string(), params: params.clone(), since, words, said: false });
        ctx.request_repaint();
        true
    }

    /// Once a frame: says that the PDF is being prepared, and makes it when it can be made. With another
    /// sheet on the page it isn't made: it would be the wrong one.
    pub fn tick(&self, app: &mut SheetApp, fonts: &WebFonts, ctx: &egui::Context) {
        use starbase_design::ui::message_bar;
        let now = ctx.input(|i| i.time);
        let since = {
            let mut held = self.0.borrow_mut();
            let Some(h) = held.as_mut() else { return };
            if h.of != shown(app) {
                let what = if is_print(&h.id) { "nothing was printed" } else { "no PDF was made" };
                *held = None;
                message_bar::say(ctx, BAR, &format!("Another sheet was opened, so {what}"), None);
                return;
            }
            match message_bar::current(ctx) {
                // Its × was pressed.
                None if h.said => {
                    *held = None;
                    return;
                }
                // Another message has its place for a while.
                Some(m) if m.owner != BAR && h.since.is_some() => h.said = false,
                _ if h.said => {}
                _ => {
                    message_bar::say_until_closed(ctx, BAR, &h.words);
                    h.said = true;
                }
            }
            let Some(since) = h.since else {
                h.since = Some(now);
                ctx.request_repaint();
                return;
            };
            since
        };
        let missing = fonts.all_missing(&app.used_fonts(), ctx);
        let left = since + LONGEST - now;
        if left > 0.0 && missing.iter().any(|m| m.load != Load::Failed) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left.min(0.25)));
            return;
        }
        let Some(h) = self.0.borrow_mut().take() else { return };
        message_bar::clear(ctx, BAR);
        make(app, &h.id, h.params);
        if let Some(words) = said_without(app, &missing, is_print(&h.id)) {
            message_bar::say(ctx, BAR, &words, None);
        }
    }
}

/// Makes the PDF or print of what is entered. The press entered what was typed by then (shell.rs `run_entry_with`); a
/// cell or text box opened since is put aside, for the engine's command would enter it half typed, and stays open
/// as it was.
fn make(app: &mut SheetApp, id: &str, params: Value) {
    let (cell, words, mode) = (app.editor.take(), app.text_box_editor.take(), app.session.mode);
    let typing = cell.is_some() || words.is_some();
    let box_up = app.message.is_some();
    app.run_held_pdf(id, params);
    (app.editor, app.text_box_editor, app.session.mode) = (cell, words, mode);
    // A box would take the keys from the cell that is still open.
    if typing
        && !box_up
        && let Some((title, text)) = app.message.take()
    {
        crate::arrived::say(app, &title, text, None);
    }
}

fn without(names: &[String], print: bool) -> Option<String> {
    let (last, others) = names.split_last()?;
    let place = if print { "the print has" } else { "the PDF has" };
    Some(if others.is_empty() {
        format!("Couldn't load the font {last}, so {place} another font in its place")
    } else {
        format!("Couldn't load the fonts {} and {last}, so {place} another font in their place", others.join(", "))
    })
}

fn is_print(id: &str) -> bool {
    id == "file.print"
}
