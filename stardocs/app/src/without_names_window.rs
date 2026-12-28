//! Card 628: File > Download > Word, without names, and PDF, without names. The window says what is left out of the copy
//! and what the person has to look at; Download makes it (without_names.rs) from the page as it is at that moment.

use egui::{Context, RichText, Ui};
use serde_json::{Value, json};
use starbase_design::current::{space, text};
use starbase_design::ui::{FormButtons, FormEnd, FormOptions, Look, MessageTone, PickForm, copyable, inline_message, sentence};
use wordcraft_doc::{Document, StoryRef};
use wordcraft_engine::cmd::review;
use wordcraft_engine::layout::emoji::document_has_emoji;
use wordcraft_ui_egui::{PdfAsk, WordApp};

use crate::own_windows::OwnWindow;
use crate::server::Link;
use crate::shell::target;

const WIDTH: f32 = 520.0;
const LINE: &str = "A copy to hand in. The document here stays as it is, names included.";
const OUT: &str = "Left out";
const PROPERTIES: &str = "Description, category, company, the file's own properties, and hidden data from other programs";
/// Only when the document has such fields.
const FIELDS: &str = "The text of fields that show the author, who saved it last, the user, the company, the manager, the description or the category: they are empty in the copy";
const STILL: &str = "Still in it: check these yourself";
const SEEN: &str = "Names you can see: in the text, in comments, in pictures and in the file name";
const UNSEEN: &str = "Names you can't see at once: in hidden text and unused headers and footers, in links, fields, sources, bookmarks, styles, lists and form boxes, in the names and descriptions of pictures, shapes and tables, and in what pictures carry inside";
/// In both formats: a box is tied to a property, but what it shows is text on the page.
const BOXES: &str =
    "What boxes on a cover page show, also the author's and the company's, and what other fields show, such as those of the file's own properties";
/// The first two for a PDF, which holds less: comments only when they are printed, and nothing that isn't on a page.
const SEEN_PDF: &str = "Names you can see: in the text, in pictures and in the file name";
const UNSEEN_PDF: &str = "Names you can't see at once: in links and the bookmarks they lead to, in the descriptions of pictures and shapes, and in what pictures carry inside";
const FILES: &str = "Names in the files inside it, such as a chart's table";
const TITLES: &str = "Title, subject and keywords";
const DATES: &str = "Dates";

/// A PDF that waits for the colour emoji (pdf_wait.rs) is asked for under this name: by [`make_pdf`], never by the
/// ordinary export.
pub const HELD: &str = "stardocs.pdfWithoutNames";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
    Word,
    Pdf,
}

impl Format {
    /// From the menu row's settings.
    pub fn of(p: &Value) -> Format {
        if p.get("ext").and_then(Value::as_str) == Some("pdf") { Format::Pdf } else { Format::Word }
    }

    fn title(self) -> &'static str {
        match self {
            Format::Word => "Word, without names",
            Format::Pdf => "PDF, without names",
        }
    }

    fn ext(self) -> &'static str {
        match self {
            Format::Word => "docx",
            Format::Pdf => "pdf",
        }
    }
}

#[derive(Default)]
pub struct WithoutNames {
    open: Option<Open>,
    form: PickForm,
    closed: bool,
}

struct Open {
    format: Format,
    document: u64,
    /// The revision the numbers are of.
    at: Option<u64>,
    counted: Counted,
    problem: String,
}

/// Who is named in the document's margin, and whether files are inside it.
#[derive(Default, Debug, PartialEq)]
struct Counted {
    comments: usize,
    suggestions: usize,
    /// There are tracked changes of a kind that isn't counted (a table row's, a header's formatting).
    others: bool,
    files: bool,
    /// Fields show an author, a company ... (without_names.rs).
    fields: bool,
}

/// Whether the page shows a document: it may still be on its way, or could not be opened.
pub fn ready(link: Option<&Link>) -> bool {
    link.is_none_or(|l| matches!(l.page_word(), "live" | "older"))
}

/// File › Download › Word, without names, and PDF, without names.
pub(crate) const WINDOW: OwnWindow = OwnWindow {
    command: "stardocs.withoutNames",
    grey: |_| false,
    // No document on the page yet.
    file: |link, _| !ready(link),
    open: |shell, app, _, _, params| shell.without_names.open(app, Format::of(params)),
};

impl WithoutNames {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// As for the other windows of Docs: what this frame still brings is the page's.
    pub fn just_closed(&self) -> bool {
        self.closed
    }

    pub fn open(&mut self, app: &WordApp, format: Format) {
        if self.open.is_none() {
            self.open = Some(Open { format, document: app.session.document_id(), at: None, counted: Counted::default(), problem: String::new() });
        }
    }

    /// Draws the window when it is open. Call before the page is drawn.
    pub fn ui(&mut self, app: &mut WordApp, ctx: &Context, link: Option<&Link>) {
        self.closed = false;
        let Some(o) = &mut self.open else { return self.form.settle(ctx) };
        if o.document != app.session.document_id() || !ready(link) {
            return self.close(ctx);
        }
        if o.at != Some(app.session.rev()) {
            (o.at, o.counted) = (Some(app.session.rev()), Counted::of(app));
        }
        let name = name_of_copy(&crate::download::name(app, link, o.format.ext(), ""));
        let look = Look::pick(crate::theme::is_dark());
        let options = FormOptions {
            id: "without-names",
            width: WIDTH,
            title: o.format.title(),
            line: LINE,
            cross: false,
            outside_closes: true,
            enter: true,
            fill: None,
        };
        // As the ordinary PDF: with comments and suggestions when Print shows them.
        let on_page = o.format == Format::Word || app.session.prefs.print_markup;
        let out = self.form.show(
            ctx,
            look,
            &options,
            o,
            |ui, o| o.body(ui, look, &name, on_page),
            |_| FormButtons { main: Some(("Download", true)), others: vec![("Cancel", true)], left: None },
        );
        target(ctx, "nameless:window", out.rect);
        for (end, rect) in &out.places {
            target(ctx, if *end == FormEnd::Main { "nameless:download" } else { "nameless:cancel" }, *rect);
        }
        let close = match out.end {
            None => false,
            Some(FormEnd::Main) => o.download(app, &name),
            Some(_) => true,
        };
        if close {
            self.close(ctx);
        }
    }

    fn close(&mut self, ctx: &Context) {
        self.open = None;
        self.closed = true;
        self.form.close(ctx);
    }

    /// For the test hook.
    pub fn state(&self) -> Value {
        let Some(o) = &self.open else { return Value::Null };
        let c = &o.counted;
        json!({ "comments": c.comments, "suggestions": c.suggestions, "files": c.files, "fields": c.fields, "pdf": o.format == Format::Pdf, "problem": o.problem })
    }
}

impl Open {
    /// `on_page`: comments and suggestions are in the file.
    fn body(&self, ui: &mut Ui, look: &Look, name: &str, on_page: bool) {
        let heading = |ui: &mut Ui, words: &str| {
            let font = starbase_design::header::bold(ui.ctx(), text::BODY);
            ui.add(copyable(RichText::new(words).font(font).color(look.text)));
        };
        let points = |ui: &mut Ui, points: &[&str]| {
            for p in points {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = space::S;
                    ui.label(RichText::new("•").size(text::BODY).color(look.text));
                    ui.vertical(|ui| sentence(ui, look, p));
                });
            }
        };
        ui.spacing_mut().item_spacing.y = space::XS;
        heading(ui, OUT);
        let names = if on_page { self.counted.words() } else { self.counted.not_shown() };
        let mut out = vec!["Author and Last saved by"];
        out.extend(names.as_deref());
        out.push(PROPERTIES);
        out.extend(self.counted.fields.then_some(FIELDS));
        points(ui, &out);
        ui.add_space(space::S);
        heading(ui, STILL);
        let word = self.format == Format::Word;
        let mut still = vec![if on_page { SEEN } else { SEEN_PDF }, BOXES, if word { UNSEEN } else { UNSEEN_PDF }];
        still.extend((word && self.counted.files).then_some(FILES));
        still.extend([TITLES, DATES]);
        points(ui, &still);
        ui.add_space(space::S);
        sentence(ui, look, &format!("File name: {name}"));
        inline_message(ui, look, MessageTone::Problem, &self.problem);
    }

    /// Download: whether the window closes. It stays to say why there is no file.
    fn download(&mut self, app: &WordApp, name: &str) -> bool {
        let done = match self.format {
            Format::Word => {
                let opts = wordcraft_engine::cmd::file::export_options(&app.session, &json!({}));
                crate::without_names::without_names(&app.session.doc, &opts).and_then(|bytes| crate::download::hand_over(app, name, &bytes))
            }
            Format::Pdf => {
                let markup = app.session.prefs.print_markup;
                let params = json!({ "name": name, "markup": markup });
                let emoji = document_has_emoji(&app.session.doc, markup);
                let ask = PdfAsk { id: HELD, params: &params, document: app.session.document_id(), emoji };
                if app.services.hold_pdf.as_ref().is_some_and(|hold| hold(ask)) { Ok(()) } else { make_pdf(app, &params) }
            }
        };
        self.problem = done.err().unwrap_or_default();
        self.problem.is_empty()
    }
}

/// Another name than the ordinary download has, or somebody hands in the wrong one of the two.
fn name_of_copy(name: &str) -> String {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    format!("{stem} without names.{ext}")
}

/// Makes the PDF that was asked for with `params` (the file's name, and whether comments and suggestions are on the page).
pub fn make_pdf(app: &WordApp, params: &Value) -> Result<(), String> {
    let opts = wordcraft_engine::cmd::file::export_options(&app.session, params);
    let bytes = crate::without_names::pdf_without_names(&app.session.doc, &opts)?;
    crate::download::hand_over(app, params.get("name").and_then(Value::as_str).unwrap_or("document.pdf"), &bytes)
}

impl Counted {
    fn of(app: &WordApp) -> Counted {
        let s = &app.session;
        let stories = std::iter::once(StoryRef::Body).chain(s.doc.parts.keys().map(|k| StoryRef::Part(*k)));
        let texts: usize = stories.map(|story| review::suggestion_groups(s, story).len()).sum();
        // A move is one suggestion with two ends.
        let moves = review::move_changes(s).len().div_ceil(2);
        let suggestions = texts + moves + review::format_changes(s).len();
        Counted {
            comments: s.doc.comments.len(),
            suggestions,
            others: suggestions == 0 && !s.doc.revisions.is_empty(),
            files: files_inside(&s.doc),
            fields: !crate::without_names::fields_with_names(&s.doc).is_empty(),
        }
    }

    /// "2 comments and 1 suggestion"; `None` = there are none.
    fn some(&self) -> Option<String> {
        let some = |n: usize, one: &str| match n {
            0 => None,
            1 => Some(format!("1 {one}")),
            n => Some(format!("{n} {one}s")),
        };
        let suggestions = some(self.suggestions, "suggestion").or_else(|| self.others.then(|| "suggestions".into()));
        match (some(self.comments, "comment"), suggestions) {
            (Some(c), Some(s)) => Some(format!("{c} and {s}")),
            (c, s) => c.or(s),
        }
    }

    fn words(&self) -> Option<String> {
        self.some().map(|on| format!("Names on {on}: they say \"Author\""))
    }

    /// A PDF without them, as the ordinary one.
    fn not_shown(&self) -> Option<String> {
        let accepted = if self.suggestions > 0 || self.others { ". The text is as if the suggestions were accepted" } else { "" };
        self.some().map(|what| format!("{what}, as in the ordinary PDF{accepted}"))
    }
}

/// Whether the file brought others inside it: a chart's workbook, an attached document.
fn files_inside(doc: &Document) -> bool {
    let Some(kept) = doc.passthrough.get("wordcraft:embedded.parts") else { return false };
    let kept = String::from_utf8_lossy(kept);
    kept.lines().filter_map(|l| l.strip_prefix("P\t")).any(|l| {
        let part = l.split('\t').next().unwrap_or_default();
        part.contains("/embeddings/") || [".docx", ".rtf", ".htm", ".html", ".mht", ".mhtml"].iter().any(|e| part.to_ascii_lowercase().ends_with(e))
    })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "without_names_window_tests.rs"]
mod tests;
