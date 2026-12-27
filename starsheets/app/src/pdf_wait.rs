//! Card 671: a PDF, or a print, brings along the fonts of the screen. One asked for while a font of
//! the spreadsheet is still coming waits for it. At most [`LONGEST`]; then, or when the font can't be
//! had, it is made as the screen is, and a line says which font is missing.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gridcraft_ui_egui::SheetApp;
use serde_json::Value;

/// Seconds a PDF waits.
const LONGEST: f64 = 10.0;
const BAR: &str = "pdf-wait";

/// How far a web font is on its way from the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    Coming,
    Got,
    Failed,
}

/// The web fonts asked for so far, by the name in the workbook.
#[derive(Clone, Default)]
pub struct WebFonts {
    asked: Rc<RefCell<HashMap<String, Load>>>,
    /// Look for fonts to ask for, though no workbook changed.
    again: Rc<Cell<bool>>,
}

/// The menu name of a web font.
pub fn menu_name(name: &str) -> Option<&'static str> {
    crate::fonts::WEB_FONTS.iter().map(|(menu, _)| *menu).find(|m| m.eq_ignore_ascii_case(name))
}

impl WebFonts {
    pub fn set(&self, name: &str, load: Load) {
        self.asked.borrow_mut().insert(name.to_string(), load);
    }

    pub fn asked(&self, name: &str) -> bool {
        self.asked.borrow().contains_key(name)
    }

    /// Once: a font that failed is to be asked for again.
    pub fn take_again(&self) -> bool {
        self.again.take()
    }

    fn forget_failed(&self) {
        self.asked.borrow_mut().retain(|_, load| *load != Load::Failed);
        self.again.set(true);
    }

    /// `None`: the screen draws in it, or it isn't a web font.
    fn missing(&self, name: &str, ctx: &egui::Context) -> Option<Load> {
        menu_name(name)?;
        let role = gridcraft_ui_egui::fonts::role_key(name, false, false);
        let load = self.asked.borrow().get(name).copied().unwrap_or(Load::Coming);
        // The screen takes a font that has arrived a frame or two later.
        let here = load == Load::Got
            && gridcraft_ui_egui::fonts::is_bound(&role)
            && ctx.fonts(|f| f.definitions().families.contains_key(&egui::FontFamily::Name(role.into())));
        (!here).then_some(load)
    }

    fn all_missing(&self, app: &SheetApp, ctx: &egui::Context) -> Vec<(String, Load)> {
        let mut names = app.used_fonts();
        names.sort();
        names.dedup();
        names.into_iter().filter_map(|n| self.missing(&n, ctx).map(|load| (n, load))).collect()
    }
}

struct Held {
    /// The workbook and the sheet it was asked for.
    of: (u64, usize),
    id: String,
    params: Value,
    /// When it was first seen waiting (egui's seconds).
    since: Option<f64>,
}

/// The PDF that waits: one, so a second press doesn't make a second file.
#[derive(Clone, Default)]
pub struct PdfWait(Rc<RefCell<Option<Held>>>);

fn shown(app: &SheetApp) -> (u64, usize) {
    app.session.active().map_or((0, 0), |d| (d.uid, d.wb.active_sheet()))
}

impl PdfWait {
    /// For `Services::hold_pdf`: keeps the command while a font of the spreadsheet isn't there.
    pub fn hold(&self, app: &SheetApp, id: &str, params: &Value, fonts: &WebFonts, ctx: &egui::Context) -> bool {
        let missing = fonts.all_missing(app, ctx);
        if missing.is_empty() {
            return false;
        }
        if missing.iter().any(|(_, load)| *load == Load::Failed) {
            fonts.forget_failed();
        }
        let of = shown(app);
        let since = self.0.borrow().as_ref().filter(|h| h.of == of).and_then(|h| h.since);
        *self.0.borrow_mut() = Some(Held { of, id: id.to_string(), params: params.clone(), since });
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
            let Some(since) = h.since else {
                message_bar::say_until_closed(ctx, BAR, if is_print(&h.id) { "Preparing to print…" } else { "Preparing the PDF…" });
                h.since = Some(now);
                ctx.request_repaint();
                return;
            };
            since
        };
        let missing = fonts.all_missing(app, ctx);
        let left = since + LONGEST - now;
        if left > 0.0 && missing.iter().any(|(_, load)| *load != Load::Failed) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left.min(0.25)));
            return;
        }
        let Some(h) = self.0.borrow_mut().take() else { return };
        message_bar::clear(ctx, BAR);
        app.run_held_pdf(&h.id, h.params);
        // Only the fonts of what was printed: a workbook lists some that no cell has.
        let used = app.session.print_fonts.used();
        let mut names: Vec<&str> = missing.iter().filter(|(n, _)| used.contains(n)).filter_map(|(n, _)| menu_name(n)).collect();
        names.dedup();
        if let Some(words) = without(&names, is_print(&h.id)) {
            message_bar::say(ctx, BAR, &words, None);
        }
    }
}

fn without(names: &[&str], print: bool) -> Option<String> {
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
