//! Card 628: File > Download > Word, without names. The window says what is left out of the copy and what the person
//! has to look at; Download makes it (without_names.rs) from the page as it is at that moment.

use egui::{Context, RichText, Ui};
use serde_json::{Value, json};
use starbase_design::current::{space, text};
use starbase_design::ui::{FormButtons, FormEnd, FormOptions, Look, MessageTone, PickForm, copyable, inline_message, sentence};
use wordcraft_doc::{Document, StoryRef};
use wordcraft_engine::cmd::review;
use wordcraft_ui_egui::WordApp;

use crate::server::Link;
use crate::shell::target;

const WIDTH: f32 = 520.0;
const TITLE: &str = "Word, without names";
const LINE: &str = "A copy to hand in. The document here stays as it is, names included.";
const OUT: &str = "Left out";
const PROPERTIES: &str = "Description, category, company, the file's own properties, and hidden data from other programs";
const STILL: &str = "Still in it: check these yourself";
const SEEN: &str = "Names you can see: in the text, in comments, in pictures and in the file name";
const UNSEEN: &str = "Names you can't see at once: in hidden text and unused headers and footers, in links, fields, sources, bookmarks, styles, lists and form boxes, in the names and descriptions of pictures, shapes and tables, and in what pictures carry inside";
const FILES: &str = "Names in the files inside it, such as a chart's table";
const TITLES: &str = "Title, subject and keywords";
const DATES: &str = "Dates";

#[derive(Default)]
pub struct WithoutNames {
    open: Option<Open>,
    form: PickForm,
    closed: bool,
}

struct Open {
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
}

/// Whether the page shows a document: it may still be on its way, or could not be opened.
pub fn ready(link: Option<&Link>) -> bool {
    link.is_none_or(|l| matches!(l.page_word(), "live" | "older"))
}

impl WithoutNames {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// As for the other windows of Docs: what this frame still brings is the page's.
    pub fn just_closed(&self) -> bool {
        self.closed
    }

    pub fn open(&mut self, app: &WordApp) {
        if self.open.is_none() {
            self.open = Some(Open { document: app.session.document_id(), at: None, counted: Counted::default(), problem: String::new() });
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
        let name = crate::download::name(app, link, "docx", "");
        let look = Look::pick(crate::theme::is_dark());
        let options =
            FormOptions { id: "without-names", width: WIDTH, title: TITLE, line: LINE, cross: false, outside_closes: true, enter: true, fill: None };
        let out = self.form.show(
            ctx,
            look,
            &options,
            o,
            |ui, o| o.body(ui, look, &name),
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
        json!({ "comments": c.comments, "suggestions": c.suggestions, "files": c.files, "problem": o.problem })
    }
}

impl Open {
    fn body(&self, ui: &mut Ui, look: &Look, name: &str) {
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
        let names = self.counted.words();
        let mut out = vec!["Author and Last saved by"];
        out.extend(names.as_deref());
        out.push(PROPERTIES);
        points(ui, &out);
        ui.add_space(space::S);
        heading(ui, STILL);
        let mut still = vec![SEEN, UNSEEN];
        still.extend(self.counted.files.then_some(FILES));
        still.extend([TITLES, DATES]);
        points(ui, &still);
        ui.add_space(space::S);
        sentence(ui, look, &format!("File name: {name}"));
        inline_message(ui, look, MessageTone::Problem, &self.problem);
    }

    /// Download: whether the window closes. It stays to say why there is no file.
    fn download(&mut self, app: &WordApp, name: &str) -> bool {
        let opts = wordcraft_engine::cmd::file::export_options(&app.session, &json!({}));
        let done = crate::without_names::without_names(&app.session.doc, &opts).and_then(|bytes| crate::download::hand_over(app, name, &bytes));
        self.problem = done.err().unwrap_or_default();
        self.problem.is_empty()
    }
}

impl Counted {
    fn of(app: &WordApp) -> Counted {
        let s = &app.session;
        let stories = std::iter::once(StoryRef::Body).chain(s.doc.parts.keys().map(|k| StoryRef::Part(*k)));
        let texts: usize = stories.map(|story| review::suggestion_groups(s, story).len()).sum();
        // A move is one suggestion with two ends.
        let moves = review::move_changes(s).len().div_ceil(2);
        let suggestions = texts + moves + review::format_changes(s).len();
        Counted { comments: s.doc.comments.len(), suggestions, others: suggestions == 0 && !s.doc.revisions.is_empty(), files: files_inside(&s.doc) }
    }

    fn words(&self) -> Option<String> {
        let some = |n: usize, one: &str| match n {
            0 => None,
            1 => Some(format!("1 {one}")),
            n => Some(format!("{n} {one}s")),
        };
        let suggestions = some(self.suggestions, "suggestion").or_else(|| self.others.then(|| "suggestions".into()));
        let on = match (some(self.comments, "comment"), suggestions) {
            (Some(c), Some(s)) => format!("{c} and {s}"),
            (c, s) => c.or(s)?,
        };
        Some(format!("Names on {on}: they say \"Author\""))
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
