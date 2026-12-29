//! Card 628: File > Document details: title, author, subject and keywords, which travel inside the file, and a few
//! numbers. Save sends only the fields that differ from the document; what others change while the window is open is
//! followed, and never written over without having been on the screen.

use egui::Context;
use serde_json::{Map, Value, json};
use starbase_design::days::MONTHS;
use starbase_design::people::author_parts;
use starbase_design::status_bar::thousands;
use starbase_design::ui::version_client::{iso_secs, local};
use starbase_design::ui::{DetailField, DetailsWindow, FormEnd, Look, PickForm, details_window};
use wordcraft_doc::CoreProps;
use wordcraft_ui_egui::WordApp;

use crate::own_windows::OwnWindow;
use crate::server::Link;
use crate::shell::target;

const COMMAND: &str = "file.properties";
const TITLE: &str = "Document details";
const TRAVELS: &str = "These travel inside the file. Whoever gets it can read them.";
const LOOK_ONLY: &str = "You can look at these, not change them.";
const NAMES_LEFT_OUT: &str = "This file asks for names to be left out. Some can still be in it.";
const NOT_KNOWN: &str = "Not known";
/// Author emptied. Every kind of file that Docs saves has who saved it last. What else names somebody isn't looked
/// for: a list of it would be wrong as soon as one thing is missing.
const STILL_NAMED: &str = "Names can still be in this file: each save adds yours as Last saved by, and comments and suggestions carry names. For a copy without names: File > Download > Word, without names.";

const AUTHOR: usize = 1;

/// The fields in the order of the window: the command's name for it, ours, and where the document has it.
type Known = (&'static str, &'static str, fn(&CoreProps) -> &str);
const FIELDS: [Known; 4] = [
    ("title", "Title", |c| &c.title),
    ("author", "Author", |c| &c.creator),
    ("subject", "Subject", |c| &c.subject),
    ("keywords", "Keywords", |c| &c.keywords),
];

#[derive(Default)]
pub struct Details {
    open: Option<Open>,
    form: PickForm,
    /// Its own key or button closed it in this frame: what is typed after that is for the page.
    closed: bool,
    /// How often it was opened.
    openings: u64,
}

struct Open {
    document: u64,
    fields: [Field; 4],
    /// Which fields can be changed.
    editable: [bool; 4],
    counted: Counted,
}

/// A field: what the document has, and what stands in the window.
#[derive(Default)]
struct Field {
    saved: String,
    typed: String,
    /// The document's text changed under what was typed.
    overtaken: bool,
}

/// What the text says, worked out anew when it changes.
#[derive(Default)]
struct Counted {
    /// The revision, and whether notes are counted.
    at: Option<(u64, bool)>,
    pages: u64,
    words: u64,
    comments: usize,
}

/// Whether the person may change the details here. The engine's own answer leaves out a protected document in
/// which some places are free: it refuses the details there only when the command runs.
fn allowed(app: &WordApp) -> bool {
    app.session.why_disabled(COMMAND).is_none() && !wordcraft_engine::cmd::protect::enforced(&app.session.doc)
}

fn editable(app: &WordApp, may: bool) -> [bool; 4] {
    let mut out = [may && allowed(app); 4];
    // Saving leaves the author out again.
    out[AUTHOR] &= !app.session.doc.settings.remove_personal_info;
    out
}

impl Field {
    fn differs(&self) -> bool {
        self.typed != self.saved
    }

    /// The document has `now`: true when that is news for somebody who typed here.
    fn follow(&mut self, now: &str) -> bool {
        if self.saved == now {
            return false;
        }
        let touched = self.differs();
        self.saved = now.to_owned();
        if !touched {
            self.typed.clone_from(&self.saved);
        }
        self.overtaken = self.differs();
        self.overtaken
    }
}

/// File › Document details.
pub(crate) const WINDOW: OwnWindow = OwnWindow {
    command: "stardocs.details",
    grey: |_| false,
    // The page isn't the file.
    file: |link, _| link.is_some_and(Link::previewing),
    is_open: |shell, _| shell.details.is_open(),
    covers: true,
    takes: None,
    open: |shell, app, _, link, _| shell.details.open(app, may_change(link)),
};

/// Whether the person's rights to the file let them change its details.
pub(crate) fn may_change(link: Option<&Link>) -> bool {
    !link.is_some_and(|l| l.view_only() || l.comment_only() || l.previewing())
}

impl Details {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Whether a key or button of its own closed it in this frame: what it left of the typing is the page's.
    pub fn just_closed(&self) -> bool {
        self.closed
    }

    /// `may`: the person's rights to the file let them change it.
    pub fn open(&mut self, app: &WordApp, may: bool) {
        if self.open.is_some() {
            return;
        }
        self.openings += 1;
        let core = &app.session.doc.core;
        let fields = FIELDS.map(|(_, _, get)| Field { saved: get(core).into(), typed: get(core).into(), overtaken: false });
        self.open = Some(Open { document: app.session.document_id(), fields, editable: editable(app, may), counted: Counted::default() });
    }

    /// Draws the window when it is open. Call before the page is drawn.
    pub fn ui(&mut self, app: &mut WordApp, ctx: &Context, may: bool) {
        self.closed = false;
        let Some(o) = &mut self.open else { return self.form.settle(ctx) };
        if o.document != app.session.document_id() {
            // What this frame brings doesn't reach the new one: `AfterWindow::end`.
            return self.close(ctx);
        }
        let news = o.follow(app, may);
        let numbers = o.numbers(app);
        let can_change = o.editable.contains(&true);
        let fields = FIELDS.iter().zip(&mut o.fields).zip(o.editable).enumerate().map(|(i, (((id, name, _), f), editable))| DetailField {
            id,
            name,
            hint: if i == 0 { "The file name stays as it is." } else { "" },
            saved: &f.saved,
            typed: &mut f.typed,
            editable,
            wide: matches!(*id, "title" | "keywords"),
            emptied: if i == AUTHOR { STILL_NAMED } else { "" },
            overtaken: f.overtaken,
        });
        let window = DetailsWindow {
            title: TITLE,
            line: if can_change { TRAVELS } else { LOOK_ONLY },
            opening: self.openings,
            fields: fields.collect(),
            note: if app.session.doc.settings.remove_personal_info { NAMES_LEFT_OUT } else { "" },
            numbers: &numbers,
            wait: news,
        };
        let out = details_window(ctx, Look::pick(crate::theme::is_dark()), &mut self.form, window);
        target(ctx, "details:window", out.rect);
        for (id, rect) in &out.fields {
            target(ctx, &format!("details:{id}"), *rect);
        }
        for (end, rect) in &out.places {
            let name = match end {
                FormEnd::Main if can_change => "details:save",
                FormEnd::Cross => "details:cross",
                FormEnd::Other(_) => "details:cancel",
                _ => "details:close",
            };
            target(ctx, name, *rect);
        }
        let close = match out.end {
            None => false,
            Some(FormEnd::Main) if can_change => o.save(app, may),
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
        let fields: Map<String, Value> = FIELDS.iter().zip(&o.fields).map(|((id, ..), f)| ((*id).into(), json!(f.typed))).collect();
        json!({
            "fields": fields, "editable": o.editable, "pages": o.counted.pages, "words": o.counted.words, "comments": o.counted.comments,
            "overtaken": o.fields.iter().map(|f| f.overtaken && f.differs()).collect::<Vec<_>>(),
        })
    }
}

impl Open {
    /// Takes over what changed in the document and in the person's rights: true when Save has to wait until it
    /// has been on the screen.
    fn follow(&mut self, app: &WordApp, may: bool) -> bool {
        let editable = editable(app, may);
        let mut news = std::mem::replace(&mut self.editable, editable) != editable;
        for ((_, _, get), f) in FIELDS.iter().zip(&mut self.fields) {
            news |= f.follow(get(&app.session.doc.core));
        }
        news
    }

    fn numbers(&mut self, app: &mut WordApp) -> Vec<(&'static str, String)> {
        let at = Some((app.session.rev(), app.session.prefs.count_notes));
        if self.counted.at != at {
            let f = crate::wordcount::figures(app);
            let comments = app.session.run("review.comments", &json!({})).unwrap_or_default();
            // As the Comments panel has them: a card each, with its replies in it, resolved ones too.
            let cards = comments.as_array().map_or(0, |all| all.iter().filter(|c| c["parent"].is_null()).count());
            self.counted = Counted { at, pages: f.pages, words: f.all.words, comments: cards };
        }
        let core = &app.session.doc.core;
        let by = author_parts(&core.last_modified_by).0;
        vec![
            ("Pages", thousands(self.counted.pages)),
            ("Words", thousands(self.counted.words)),
            ("Comments", thousands(self.counted.comments as u64)),
            ("Last saved by", if by.is_empty() { NOT_KNOWN.into() } else { by.into() }),
            ("Last saved", iso_secs(&core.modified).map_or_else(|| NOT_KNOWN.into(), |t| moment(local(t)))),
        ]
    }

    /// Save: whether the window closes.
    fn save(&mut self, app: &mut WordApp, may: bool) -> bool {
        if self.editable != editable(app, may) {
            return false;
        }
        let touched = FIELDS.iter().zip(&self.fields).zip(self.editable).filter(|((_, f), editable)| *editable && f.differs());
        let params: Map<String, Value> = touched.map(|(((id, ..), f), _)| ((*id).into(), json!(f.typed))).collect();
        // The command marks the document as changed whatever it is given.
        if params.is_empty() {
            return false;
        }
        if let Err(e) = app.run(COMMAND, Value::Object(params)) {
            log::warn!("{COMMAND}: {e}");
            app.status(e);
            return false;
        }
        // Repeat (F4) would write these over what somebody changed since.
        app.session.last_command = None;
        true
    }
}

/// "25 Dec 2026 (14:21)"
fn moment((y, m, d, h, min): (i64, i64, i64, i64, i64)) -> String {
    let month = usize::try_from(m - 1).ok().and_then(|m| MONTHS.get(m)).and_then(|m| m.get(..3)).unwrap_or_default();
    format!("{d} {month} {y} ({h:02}:{min:02})")
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "details_tests.rs"]
mod details_tests;
