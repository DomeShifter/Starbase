//! File › Print (card 648): the shared print screen for a presentation. The preview and the PDF come from
//! one list of pages (`deckcraft_engine::pdf::pages`), so what is seen is what is printed. The choices are
//! kept until the presentation is closed, and nothing of them goes into the file.

use std::sync::Arc;

use deckcraft_engine::pdf::{self, PageLayout, PdfOptions};
use deckcraft_engine::render::RenderOpts;
use deckcraft_model::Presentation;
use deckcraft_ui_egui::SlideApp;
use egui::{TextureHandle, TextureId, Ui, Vec2, vec2};
use starbase_design::browser_print::{FAILED, OWNER};
use starbase_design::ui::{Look, PrintAct, PrintScreen, PrintSource, fold_row, message_bar};
use starbase_design::ui::{print_choice, print_note, print_pair, print_range, print_tick};

/// Said when Save as PDF could not make the file.
const NOT_SAVED: &str = "Couldn't make the PDF, try again";
/// Said for Ctrl+P while a comment is being written: the comment stays.
pub(crate) const COMMENT_FIRST: &str = "Not printed: you are still writing a comment. Finish or cancel it, then try again.";
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
pub(crate) const NOT_ADDED: &str = "Not added: go back from Print first, then drop it again.";
const EMPTY: &str = "There are no slides to print";
const ALL_HIDDEN: &str = "Every slide is hidden";
const NOTES_WHERE: &str = "Speaker notes print only with \u{201c}Notes pages\u{201d}.";
/// The picture's longest side in pixels: graphics cards take this, and more isn't seen.
const LONGEST: f32 = 4096.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum What {
    #[default]
    Slides,
    Notes,
    Handouts,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Which {
    #[default]
    All,
    This,
    Some,
}

/// What the person chose, kept until the presentation is closed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Choices {
    pub what: What,
    pub which: Which,
    pub typed: String,
    pub per_page: u8,
    /// An id of `pdf::PAPERS`.
    pub paper: &'static str,
    pub landscape: bool,
    pub hidden: bool,
    pub frame: bool,
    pub header_footer: bool,
}

impl Choices {
    pub(crate) fn new(letter: bool) -> Self {
        Choices {
            what: What::Slides,
            which: Which::All,
            typed: String::new(),
            per_page: 6,
            paper: if letter { "letter" } else { "a4" },
            landscape: false,
            hidden: false,
            frame: true,
            header_footer: true,
        }
    }

    /// The slides to print, from 0, and the hidden ones that were asked for by number and stay out.
    pub(crate) fn slides(&self, doc: &Presentation, current: usize) -> Result<(Vec<usize>, Vec<usize>), String> {
        let count = doc.slides.len();
        if count == 0 {
            return Err(EMPTY.into());
        }
        let stays = |i: &usize| self.hidden || !doc.slides[*i].hidden;
        match self.which {
            Which::All => {
                let slides: Vec<usize> = (0..count).filter(stays).collect();
                if slides.is_empty() { Err(ALL_HIDDEN.into()) } else { Ok((slides, Vec::new())) }
            }
            // Asked for by itself: also when it is hidden.
            Which::This => Ok((vec![current.min(count - 1)], Vec::new())),
            Which::Some => {
                let (slides, out): (Vec<usize>, Vec<usize>) =
                    starbase_design::page_range::read(&self.typed, count, "slide", "slides")?.into_iter().partition(stays);
                if slides.is_empty() { Err(left_out(&out)) } else { Ok((slides, out)) }
            }
        }
    }

    fn options(&self, slides: Vec<usize>) -> PdfOptions {
        PdfOptions {
            layout: match self.what {
                What::Slides => PageLayout::Slides,
                What::Notes => PageLayout::Notes,
                What::Handouts => PageLayout::Handouts { per_page: self.per_page },
            },
            slides: Some(slides),
            include_hidden: true,
            frame_slides: self.frame,
            header_footer: self.header_footer,
            paper: pdf::paper_size(self.paper, self.landscape).unwrap_or((595.28, 841.89)),
            ..Default::default()
        }
    }
}

/// "Slide 3 is hidden and left out".
fn left_out(slides: &[usize]) -> String {
    let n: Vec<String> = slides.iter().map(|i| (i + 1).to_string()).collect();
    match n.as_slice() {
        [one] => format!("Slide {one} is hidden and left out"),
        [first @ .., last] if n.len() <= 6 => format!("Slides {} and {last} are hidden and left out", first.join(", ")),
        _ => format!("{} hidden slides are left out", n.len()),
    }
}

/// The pages for one set of choices.
struct Laid {
    choices: Choices,
    pages: Result<Vec<pdf::Page>, String>,
    options: PdfOptions,
}

/// The screen while it is open. It holds the presentation as it was when it opened: what is seen is what
/// prints, also when somebody else changes a slide meanwhile.
struct Open {
    screen: PrintScreen,
    doc: Arc<Presentation>,
    /// The presentation it is of.
    of: u64,
    current: usize,
    has_notes: bool,
    hidden: usize,
    changed: bool,
    laid: Option<Laid>,
    /// The page in view, with the page and scale it was drawn for.
    picture: Option<(usize, f32, TextureHandle)>,
    /// Pictures drawn (tests count them).
    drawn: u32,
}

impl Open {
    fn new(app: &SlideApp) -> Option<Self> {
        let d = app.session.active()?;
        let doc = d.doc.clone();
        Some(Open {
            screen: PrintScreen::default(),
            has_notes: doc.slides.iter().any(|s| !s.notes_text().trim().is_empty()),
            hidden: doc.slides.iter().filter(|s| s.hidden).count(),
            doc,
            of: d.uid,
            current: d.selection.slide,
            changed: false,
            laid: None,
            picture: None,
            drawn: 0,
        })
    }

    /// The pages for `choices`; laid out again only when a choice changed.
    fn lay(&mut self, choices: &Choices) -> &Laid {
        if self.laid.as_ref().is_none_or(|l| l.choices != *choices) {
            self.picture = None;
            let (options, pages) = match choices.slides(&self.doc, self.current) {
                Ok((slides, _)) => {
                    let options = choices.options(slides);
                    let pages = pdf::pages(&self.doc, &options).map_err(|e| {
                        log::error!("pages to print: {e}");
                        FAILED.to_string()
                    });
                    (options, pages)
                }
                Err(why) => (PdfOptions::default(), Err(why)),
            };
            self.laid = None;
            return self.laid.insert(Laid { choices: choices.clone(), pages, options });
        }
        self.laid.get_or_insert_with(|| Laid { choices: choices.clone(), pages: Err(EMPTY.into()), options: PdfOptions::default() })
    }
}

struct Source<'a> {
    open: &'a mut Open,
    choices: &'a mut Choices,
    more: &'a mut bool,
}

impl PrintSource for Source<'_> {
    fn settings(&mut self, ui: &mut Ui, look: &Look) {
        let c = &mut *self.choices;
        let what = [(What::Slides, "Slides"), (What::Notes, "Notes pages"), (What::Handouts, "Handouts")];
        print_choice(ui, look, "What to print", &what, &mut c.what);
        let which = [(Which::All, "All slides"), (Which::This, "This slide"), (Which::Some, "Some")];
        let chosen = print_choice(ui, look, "Slides", &which, &mut c.which);
        if c.which == Which::Some {
            print_range(ui, look, &mut c.typed, chosen);
            if let Ok((_, out)) = c.slides(&self.open.doc, self.open.current)
                && !out.is_empty()
            {
                print_note(ui, look, &left_out(&out));
            }
        }
        if c.what == What::Handouts {
            let on = [(1, "1"), (2, "2"), (3, "3, with lines for notes"), (4, "4"), (6, "6"), (9, "9")];
            print_choice(ui, look, "Slides on one page", &on, &mut c.per_page);
        }
        if c.what != What::Slides {
            print_pair(
                ui,
                |ui| {
                    print_choice(ui, look, "Paper", &[("a4", "A4"), ("letter", "Letter"), ("a3", "A3"), ("legal", "Legal")], &mut c.paper);
                },
                |ui| {
                    print_choice(ui, look, "Direction", &[(false, "Portrait"), (true, "Landscape")], &mut c.landscape);
                },
            );
        }
        if self.open.hidden > 0 && c.which != Which::This {
            print_tick(ui, look, &format!("Hidden slides ({})", self.open.hidden), &mut c.hidden);
        }
        if c.what != What::Slides {
            print_tick(ui, look, "Line around each slide", &mut c.frame);
        }
        if c.what != What::Notes && self.open.has_notes {
            print_note(ui, look, NOTES_WHERE);
        }
        if c.what != What::Slides {
            fold_row(ui, look, "More", "", self.more);
            if *self.more {
                print_tick(ui, look, "Header and footer", &mut c.header_footer);
            }
        }
    }

    fn pages(&mut self) -> Result<usize, String> {
        self.open.lay(self.choices).pages.as_ref().map(Vec::len).map_err(Clone::clone)
    }

    fn size(&mut self, page: usize) -> Vec2 {
        let laid = self.open.lay(self.choices);
        laid.pages.as_ref().ok().and_then(|p| p.get(page)).map_or(Vec2::splat(1.0), |p| vec2(p.size.0 as f32, p.size.1 as f32))
    }

    fn picture(&mut self, ctx: &egui::Context, page: usize, scale: f32) -> Option<TextureId> {
        self.open.lay(self.choices);
        if let Some((p, s, t)) = &self.open.picture
            && (*p, *s) == (page, scale)
        {
            return Some(t.id());
        }
        let p = self.open.laid.as_ref()?.pages.as_ref().ok()?.get(page)?;
        let longest = p.size.0.max(p.size.1).max(1.0) as f32;
        let fits = scale.min(LONGEST.min(ctx.input(|i| i.max_texture_side) as f32) / longest);
        let img = pdf::page_image(&self.open.doc, p, f64::from(fits), &RenderOpts::default());
        let img = egui::ColorImage::from_rgba_premultiplied([img.width as usize, img.height as usize], &img.pixels);
        let t = ctx.load_texture("print_page", img, egui::TextureOptions::LINEAR);
        let id = t.id();
        self.open.picture = Some((page, scale, t));
        self.open.drawn += 1;
        Some(id)
    }

    fn changed(&self) -> Option<&'static str> {
        self.open.changed.then_some("presentation")
    }
}

/// On its way to opening. The last letters are in the presentation only once DeckCraft has drawn with them,
/// and a box may write on losing the keys, so the copy that is printed is taken after that.
struct Coming {
    /// The box has let go of the keys.
    let_go: bool,
    file: Option<String>,
}

/// The print screen of the window, and what was chosen in it last.
#[derive(Default)]
pub(crate) struct Print {
    open: Option<Open>,
    coming: Option<Coming>,
    choices: Option<Choices>,
    more: bool,
    /// The presentation the choices are for.
    of: Option<String>,
}

impl Print {
    pub(crate) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Asked for, and not there yet: what is typed now waits for it.
    pub(crate) fn is_coming(&self) -> bool {
        self.coming.is_some()
    }

    /// Asks for the screen. `file`: the presentation's id on the server; the choices of another one don't count.
    pub(crate) fn start(&mut self, app: &SlideApp, file: Option<String>) -> Result<(), String> {
        app.session.active().ok_or("no presentation open")?;
        if self.open.is_none() && self.coming.is_none() {
            self.coming = Some(Coming { let_go: false, file });
        }
        Ok(())
    }

    /// Each frame, before anything is drawn: one step towards the open screen.
    pub(crate) fn come(&mut self, app: &SlideApp, ctx: &egui::Context) {
        let Some(mut coming) = self.coming.take() else { return };
        if coming.let_go {
            self.open_now(app, coming.file);
        } else {
            coming.let_go = true;
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            self.coming = Some(coming);
        }
        ctx.request_repaint();
    }

    fn open_now(&mut self, app: &SlideApp, file: Option<String>) {
        let Some(open) = Open::new(app) else { return };
        let of = file.unwrap_or_else(|| open.of.to_string());
        if self.of.as_ref() != Some(&of) {
            (self.choices, self.more, self.of) = (None, false, Some(of));
        }
        self.open = Some(open);
    }

    pub(crate) fn close(&mut self) {
        (self.open, self.coming) = (None, None);
    }

    /// Fonts arrived: the pages are laid out and drawn again.
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "only a browser gets fonts late"))]
    pub(crate) fn fonts_came(&mut self) {
        if let Some(open) = &mut self.open {
            (open.laid, open.picture) = (None, None);
        }
    }

    /// Draws the screen while it is open. `name`: the PDF's name.
    pub(crate) fn ui(&mut self, app: &mut SlideApp, ctx: &egui::Context, dark: bool, name: &str) {
        let Some(open) = &mut self.open else { return };
        let choices = self.choices.get_or_insert_with(|| Choices::new(starbase_design::paper_region::letter_here()));
        // Not its revision: saving raises that too.
        open.changed = app.session.active().is_none_or(|d| d.uid != open.of || !Arc::ptr_eq(&d.doc, &open.doc));
        let mut screen = std::mem::take(&mut open.screen);
        let act = screen.show(ctx, dark, crate::icons::icon, &mut Source { open, choices, more: &mut self.more });
        for (name, rect) in screen.rects() {
            crate::shell::target(ctx, name, *rect);
        }
        open.screen = screen;
        match act {
            None => {}
            Some(PrintAct::Back) => self.close(),
            Some(PrintAct::Refresh) => {
                if let Some(mut new) = Open::new(app) {
                    // The same place in the same screen, with the slides as they are now.
                    new.screen = std::mem::take(&mut open.screen);
                    *open = new;
                }
            }
            Some(act @ (PrintAct::Print | PrintAct::Save)) => {
                let options = open.lay(choices).options.clone();
                let made = pdf::export(&open.doc, &options);
                let done = match made {
                    Ok(bytes) => hand_over(app, act, name, &bytes),
                    Err(e) => Err(e.to_string()),
                };
                if let Err(e) = done {
                    log::error!("print: {e}");
                    message_bar::say(ctx, OWNER, if act == PrintAct::Print { FAILED } else { NOT_SAVED }, None);
                }
            }
        }
    }

    /// For the test hook.
    pub(crate) fn state(&self) -> serde_json::Value {
        let Some(open) = &self.open else { return serde_json::Value::Null };
        let pages = open.laid.as_ref().map(|l| l.pages.as_ref().map(Vec::len).map_err(Clone::clone));
        serde_json::json!({
            "page": open.screen.page() + 1,
            "pages": pages.as_ref().and_then(|p| p.as_ref().ok()),
            "why": pages.as_ref().and_then(|p| p.as_ref().err()),
            "making": open.screen.is_making(),
            "changed": open.changed,
            "drawn": open.drawn,
            "choices": self.choices.as_ref().map(|c| format!("{c:?}")),
        })
    }
}

/// Gives the PDF to the browser's print window or saves it. The desktop program saves it both ways.
fn hand_over(app: &mut SlideApp, act: PrintAct, name: &str, pdf: &[u8]) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    if act == PrintAct::Print {
        starbase_design::browser_print::print(pdf);
        return Ok(());
    }
    let _ = act;
    let download = app.services.download.as_mut().ok_or("downloads are unavailable here")?;
    download(name, pdf);
    Ok(())
}

#[cfg(test)]
#[path = "print_tests.rs"]
mod tests;
