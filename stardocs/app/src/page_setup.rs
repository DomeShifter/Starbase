//! Card 630: the window "Page setup". It says which pages it changes, shows them small, and writes
//! only what the person touches: values that differ between the pages show "Mixed" and stay. What
//! Save does and what the picture shows come from the same functions (WordCraft's `page::apply`).

use egui::{Context, RichText, Ui, vec2};
use serde_json::{Value, json};
use starbase_design::current::{space, text};
use starbase_design::half_written::WindowField;
use starbase_design::ui::{self, Dropdown, Look, MenuChoice, PageShape, list_below};
use wordcraft_doc::section::{PageVAlign, SectionProps};
use wordcraft_engine::cmd::page::apply::{self, Info, Patch, Piece, Target};
use wordcraft_geom::{Unit, paper_by_name, paper_name, parse_measure};
use wordcraft_ui_egui::{WordApp, dialogs::Dialog};

use crate::borders_window::{field, keep_keys, label};
use crate::own_windows::OwnWindow;
use crate::shell::target;

pub const COMMAND: &str = "layout.applyPage";

/// The window inside its 24 px margins (440 with them).
const WIDTH: f32 = 392.0;
/// The picture's box, and the fields beside it.
const PICTURE: egui::Vec2 = vec2(148.0, 150.0);
/// The window without its scrolling middle: margins, title, buttons, and a little of the page.
const REST: f32 = 200.0;
const NOTE_HEIGHT: f32 = 22.0;
/// Two lengths are the same choice within half a point.
const NEAR: f32 = 0.5;
/// The shortest and the longest side of a page; margins may be 0.
const LEAST: f32 = 7.2;
const MOST: f32 = 1584.0;

/// The ready margins, the same on all sides (points).
const MARGINS: [(&str, f32); 3] = [("Narrow", 36.0), ("Standard", 2.0 * 72.0 / 2.54), ("Wide", 72.0)];
const BRITISH: [&str; 6] = ["A4", "A3", "A5", "Letter", "Legal", "Envelope DL"];
const AMERICAN: [&str; 8] = ["Letter", "Legal", "Tabloid", "A4", "A3", "A5", "Envelope #10", "Envelope DL"];
const PLACES: [(PageVAlign, &str); 4] =
    [(PageVAlign::Top, "Top"), (PageVAlign::Center, "Middle"), (PageVAlign::Bottom, "Bottom"), (PageVAlign::Justify, "Spread out")];

/// Save stays grey until something is chosen.
const CHANGED: &str = "The document has changed. Look at the page, then choose again.";

/// The part of "Apply to".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum To {
    Whole,
    Selected,
    Table,
    /// The section the cursor is in.
    Pages,
}

/// The fields a length is typed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Len {
    Width,
    Height,
    Top,
    Bottom,
    Left,
    Right,
    Gutter,
}

const LENGTHS: usize = 7;

#[derive(Default)]
pub struct PageSetup {
    open: Option<Open>,
    /// It closed in the last frame: now the page can have the keyboard back.
    closed: bool,
}

struct Open {
    key: (u64, u64, wordcraft_engine::Selection),
    info: Info,
    /// The section the cursor is in.
    here: usize,
    to: To,
    /// What the person touched, and nothing else.
    patch: Patch,
    /// "Custom size" was chosen: width and height as they stand there, `None` where nothing does.
    custom_paper: Option<[Option<f32>; 2]>,
    /// "Custom" margins were chosen.
    custom_margins: bool,
    /// What is typed in a field, until it is left.
    typed: [Option<String>; LENGTHS],
    more: bool,
    /// The document changed under the window, and Save waits for another look.
    stale: bool,
    shown: Shown,
}

/// The settings a set of pages has; `None`: they differ.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Values {
    /// Short side, long side.
    paper: Option<[f32; 2]>,
    wide: Option<bool>,
    top: Option<f32>,
    bottom: Option<f32>,
    left: Option<f32>,
    right: Option<f32>,
    gutter: Option<f32>,
    valign: Option<PageVAlign>,
}

/// What the window shows: worked out anew when the document or a choice changes.
#[derive(Default)]
struct Shown {
    choices: Vec<(To, String)>,
    /// Before and after the change.
    now: Values,
    next: Values,
    mirror: bool,
    pages: Vec<PageShape>,
    note: Option<String>,
    /// Something would change, and it can.
    ready: bool,
}

/// What was clicked or typed in a frame.
enum Act {
    To(To),
    Paper([f32; 2]),
    CustomPaper,
    Wide(bool),
    Margins(f32),
    CustomMargins,
    Typed(Len, String),
    Left(Len),
    Mirror(bool),
    Place(PageVAlign),
    More(bool),
    Cancel,
    Save,
}

/// Whether the person may change the page settings here.
pub fn allowed(app: &WordApp) -> bool {
    app.session.why_disabled(COMMAND).is_none()
}

/// File › Page setup.
pub(crate) const WINDOW: OwnWindow = OwnWindow {
    command: "stardocs.pageSetup",
    grey: |app| !allowed(app),
    file: |_, _| false,
    open: |shell, app, _, _, _| {
        if allowed(app) {
            shell.page_setup.open(app);
        }
    },
};

impl PageSetup {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn open(&mut self, app: &mut WordApp) {
        let mut o = Open {
            key: key(app),
            info: apply::info(&mut app.session),
            here: crate::borders::section_here(&mut app.session),
            to: To::Whole,
            patch: Patch::default(),
            custom_paper: None,
            custom_margins: false,
            typed: Default::default(),
            more: false,
            stale: false,
            shown: Shown::default(),
        };
        o.more = o.info.mirror || o.info.sections.iter().any(|x| x.gutter > 0.0 || x.valign != PageVAlign::Top);
        o.work_out(app);
        self.open = Some(o);
    }

    /// WordCraft's own window for this, by any way that still leads to it: ours opens instead.
    pub fn instead_of_wordcrafts(&mut self, app: &mut WordApp) {
        if matches!(app.dialog, Some(Dialog::PageSetup { .. })) {
            app.dialog = None;
            if allowed(app) {
                self.open(app);
            }
        }
    }

    /// Draws the window when it is open. Call before the page is drawn: the keys of a frame with
    /// the window open are the window's, none may reach the document.
    pub fn ui(&mut self, app: &mut WordApp, ctx: &Context) {
        let Some(o) = &mut self.open else {
            if std::mem::take(&mut self.closed) {
                app.canvas.want_focus = true;
            }
            return;
        };
        let now = key(app);
        if o.key.0 != now.0 {
            // Another document is open now: these choices were made for the one before.
            (self.open, self.closed) = (None, true);
            ctx.request_repaint();
            return keep_keys(ctx);
        }
        // A click made on what was there until this frame: Save waits for another look.
        let unseen = o.key != now && o.read_again(app);
        // Read before the lists see this frame's Enter: choosing in a list closes it.
        let list_open = egui::Popup::is_any_open(ctx);
        let look = Look::pick(crate::theme::is_dark());
        let may = allowed(app);
        let units = Units { unit: app.session.units(), decimal: app.session.region().decimal(), american: app.session.region().uses_letter() };
        let mut acts = Vec::new();
        let out = ui::pick_dialog(ctx, look, "page_setup", WIDTH, "Page setup", "", |ui| o.body(ui, look, &units, may, &mut acts));
        target(ctx, "page:window", out.rect);
        let on_switch = out.inner;
        if !list_open && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            // A button that has the keyboard answers Enter itself; a number field has let go of it.
            if on_switch || ctx.memory(|m| m.focused()).is_none() {
                acts.push(Act::Save);
            }
        }
        if out.dismiss {
            acts.push(Act::Cancel);
        }
        // In the order they were drawn: what was typed is read before Save looks at it.
        let mut close = false;
        for act in acts {
            match act {
                Act::Cancel => close = true,
                Act::Save if close || unseen || !may => {}
                Act::Save => close = o.save(app),
                act => o.act(app, act, &units),
            }
        }
        if close {
            // The page takes the keyboard back in the next frame: in this one the window still holds it.
            (self.open, self.closed) = (None, true);
            ctx.request_repaint();
        }
        keep_keys(ctx);
    }

    /// For the test hook.
    pub fn state(&self) -> Value {
        let Some(o) = &self.open else { return Value::Null };
        let (s, n) = (&o.shown, &o.shown.next);
        json!({
            "to": format!("{:?}", o.to), "choices": s.choices.iter().map(|(_, l)| l).collect::<Vec<_>>(),
            "paper": n.paper, "wide": n.wide, "top": n.top, "bottom": n.bottom, "left": n.left, "right": n.right,
            "gutter": n.gutter, "valign": n.valign, "mirror": s.mirror, "patch": o.patch, "more": o.more,
            "pages": s.pages.len(), "note": o.note(), "save": s.ready,
        })
    }
}

fn key(app: &WordApp) -> (u64, u64, wordcraft_engine::Selection) {
    (app.session.document_id(), app.session.rev(), app.session.sel.clone())
}

/// How lengths are written and which papers come first.
struct Units {
    unit: Unit,
    decimal: char,
    american: bool,
}

impl Units {
    fn show(&self, pt: f32) -> String {
        self.unit.format_with(pt, self.decimal)
    }

    /// "21 × 29.7 cm"
    fn sheet(&self, w: f32, h: f32) -> String {
        format!("{} × {}", self.unit.number(w, self.decimal), self.show(h))
    }
}

/// `text` as a length that field `f` can have.
fn read_length(f: Len, text: &str, unit: Unit) -> Option<f32> {
    let least = if matches!(f, Len::Width | Len::Height) { LEAST } else { 0.0 };
    // 0.25 cm is a hair less than the least side, and 55.88 cm one more than the longest.
    let v = parse_measure(text, unit).filter(|v| (least - 0.2..=MOST + 0.2).contains(v))?;
    Some(v.clamp(least, MOST))
}

fn same<T: PartialEq + Copy>(mut all: impl Iterator<Item = T>) -> Option<T> {
    let first = all.next()?;
    all.all(|x| x == first).then_some(first)
}

fn near(all: impl Iterator<Item = f32> + Clone) -> Option<f32> {
    let first = all.clone().next()?;
    all.into_iter().all(|x| (x - first).abs() <= apply::SAME).then_some(first)
}

fn sides(x: &SectionProps) -> [f32; 2] {
    [x.page_w.min(x.page_h), x.page_w.max(x.page_h)]
}

fn is_wide(x: &SectionProps) -> bool {
    x.page_w > x.page_h
}

impl Values {
    fn of<'a>(all: impl Iterator<Item = &'a SectionProps> + Clone) -> Values {
        let short = near(all.clone().map(|x| sides(x)[0]));
        let long = near(all.clone().map(|x| sides(x)[1]));
        Values {
            paper: short.zip(long).map(|(a, b)| [a, b]),
            wide: same(all.clone().map(is_wide)),
            top: near(all.clone().map(|x| x.margin_top)),
            bottom: near(all.clone().map(|x| x.margin_bottom)),
            left: near(all.clone().map(|x| x.margin_left)),
            right: near(all.clone().map(|x| x.margin_right)),
            gutter: near(all.clone().map(|x| x.gutter)),
            valign: same(all.map(|x| x.valign)),
        }
    }

    /// Width and height as the page stands.
    fn sheet(&self) -> [Option<f32>; 2] {
        let [short, long] = self.paper.map_or([None; 2], |p| p.map(Some));
        if self.wide == Some(true) { [long, short] } else { [short, long] }
    }

    fn margins(&self) -> [Option<f32>; 4] {
        [self.top, self.bottom, self.left, self.right]
    }

    /// The ready choice these margins are.
    fn ready(&self) -> Option<usize> {
        MARGINS.iter().position(|(_, m)| self.margins().iter().all(|v| v.is_some_and(|v| (v - m).abs() <= NEAR)))
    }

    fn mixed(&self) -> bool {
        self.paper.is_none() || self.wide.is_none() || self.margins().contains(&None) || self.gutter.is_none() || self.valign.is_none()
    }
}

/// The name of a paper as the window writes it.
fn paper_label(name: &str) -> String {
    name.replace('#', "")
}

fn shape(x: &SectionProps) -> PageShape {
    PageShape { size: vec2(x.page_w, x.page_h), top: x.margin_top, bottom: x.margin_bottom, left: x.margin_left, right: x.margin_right }
}

/// The page to draw, or two when they differ: an upright and a wide one if there are both.
fn shapes(pieces: &[Piece]) -> Vec<PageShape> {
    let Some(first) = pieces.first() else { return Vec::new() };
    let other = pieces.iter().find(|p| is_wide(&p.new) != is_wide(&first.new)).or_else(|| pieces.iter().find(|p| shape(&p.new) != shape(&first.new)));
    let mut out: Vec<PageShape> = [Some(first), other].into_iter().flatten().map(|p| shape(&p.new)).collect();
    out.sort_by_key(|s| s.size.x > s.size.y);
    out
}

fn count(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

impl Open {
    /// The window's own note, or that the document changed under it.
    fn note(&self) -> Option<&str> {
        if self.stale { Some(CHANGED) } else { self.shown.note.as_deref() }
    }

    fn target(&self) -> Target {
        match self.to {
            To::Whole => Target::Document,
            To::Pages => Target::Section(self.here),
            To::Selected => self.info.selected.map_or(Target::Document, |(a, b)| Target::Blocks(a, b)),
            To::Table => self.info.table.map_or(Target::Document, |(a, b)| Target::Blocks(a, b)),
        }
    }

    /// The document or the selection isn't the one of the last look: whether what the window is
    /// about has changed.
    fn read_again(&mut self, app: &mut WordApp) -> bool {
        self.key = key(app);
        let print = |o: &Open| {
            let sections: Vec<Value> = o
                .info
                .sections
                .iter()
                .map(|x| json!([x.from, x.to, x.wide, x.paper, x.top, x.bottom, x.left, x.right, x.gutter, x.valign]))
                .collect();
            json!([sections, o.info.mirror, o.info.selected, o.info.table, o.here])
        };
        let before = print(self);
        self.info = apply::info(&mut app.session);
        self.here = crate::borders::section_here(&mut app.session);
        let changed = print(self) != before;
        self.stale |= changed;
        self.work_out(app);
        changed
    }

    /// Save: whether the window closes.
    fn save(&mut self, app: &mut WordApp) -> bool {
        if !self.shown.ready || self.stale {
            return false;
        }
        let what = json!({ "target": self.target(), "patch": self.patch });
        let mut params = what.clone();
        (params["document"], params["revision"]) = (json!(self.key.0), json!(self.key.1));
        app.canvas.keep_view = true;
        let done = app.run(COMMAND, params);
        app.canvas.keep_view = false;
        if let Err(e) = done {
            log::warn!("{COMMAND}: {e}");
            self.read_again(app);
            self.stale = true;
            app.status(e);
            return false;
        }
        // Repeat (F4) has no text of its own to change here; the whole document it can do again.
        app.session.last_command = (self.to == To::Whole).then(|| (COMMAND.into(), what));
        true
    }

    fn act(&mut self, app: &WordApp, act: Act, units: &Units) {
        self.stale = false;
        match act {
            Act::To(to) => {
                // What was touched stays touched; a size that was only looked at is the other pages'.
                self.to = to;
                if self.patch.paper.is_none() {
                    self.custom_paper = None;
                    self.forget(&[Len::Width, Len::Height]);
                }
                return self.work_out(app);
            }
            Act::Paper(p) => {
                self.custom_paper = None;
                self.forget(&[Len::Width, Len::Height]);
                self.patch.paper = Some(p);
            }
            Act::CustomPaper => self.custom_paper = Some(self.shown.next.sheet()),
            Act::Wide(wide) => {
                self.patch.landscape = Some(wide);
                // The sheet turns: its width and height change places.
                if let Some([w, h]) = &mut self.custom_paper
                    && w.zip(*h).is_some_and(|(w, h)| w != h && (w > h) != wide)
                {
                    std::mem::swap(w, h);
                    self.forget(&[Len::Width, Len::Height]);
                }
            }
            Act::Margins(m) => {
                self.custom_margins = false;
                self.forget(&[Len::Top, Len::Bottom, Len::Left, Len::Right]);
                (self.patch.top, self.patch.bottom, self.patch.left, self.patch.right) = (Some(m), Some(m), Some(m), Some(m));
            }
            Act::CustomMargins => self.custom_margins = true,
            Act::Typed(f, text) => self.typed(f, text, units.unit),
            Act::Left(f) => {
                if self.typed[f as usize].as_ref().is_some_and(|t| read_length(f, t, units.unit).is_some()) {
                    self.typed[f as usize] = None;
                }
            }
            Act::Mirror(on) => self.patch.mirror = Some(on),
            Act::Place(v) => self.patch.valign = Some(v),
            Act::More(open) => self.more = open,
            Act::Cancel | Act::Save => {}
        }
        self.untouch(app);
        self.work_out(app);
    }

    fn forget(&mut self, fields: &[Len]) {
        for f in fields {
            self.typed[*f as usize] = None;
        }
    }

    fn typed(&mut self, f: Len, text: String, unit: Unit) {
        let v = read_length(f, &text, unit);
        let emptied = text.trim().is_empty();
        let now = self.shown.now;
        let patch = &mut self.patch;
        // An emptied field that said Mixed says so again.
        let mut was = None;
        match f {
            Len::Width | Len::Height => {
                let [w, h] = self.custom_paper.get_or_insert(self.shown.next.sheet());
                *(if f == Len::Width { &mut *w } else { &mut *h }) = v;
                patch.paper = w.zip(*h).map(|(w, h)| [w, h]);
                if let Some((w, h)) = w.zip(*h)
                    && (now.wide.is_some() || patch.landscape.is_some())
                {
                    patch.landscape = Some(w > h);
                }
            }
            Len::Top => (patch.top, was) = (v, now.top),
            Len::Bottom => (patch.bottom, was) = (v, now.bottom),
            Len::Left => (patch.left, was) = (v, now.left),
            Len::Right => (patch.right, was) = (v, now.right),
            Len::Gutter => (patch.gutter, was) = (v, now.gutter),
        }
        let mixed = emptied && was.is_none() && !matches!(f, Len::Width | Len::Height);
        self.typed[f as usize] = (!mixed).then_some(text);
        if !matches!(f, Len::Width | Len::Height | Len::Gutter) {
            self.custom_margins = true;
        }
    }

    /// Choosing what is there already is no change, also not for the pages of another choice.
    fn untouch(&mut self, app: &WordApp) {
        let pieces = apply::plan(&app.session.doc, self.target(), &Patch::default());
        let now = Values::of(pieces.iter().map(|p| &p.old));
        let p = &mut self.patch;
        let close = |a: f32, b: Option<f32>, d: f32| b.is_some_and(|b| (a - b).abs() <= d);
        if p.paper.is_some_and(|a| {
            let (short, long) = (a[0].min(a[1]), a[0].max(a[1]));
            let d = if self.custom_paper.is_some() { apply::SAME } else { NEAR };
            close(short, now.paper.map(|x| x[0]), d) && close(long, now.paper.map(|x| x[1]), d)
        }) {
            p.paper = None;
        }
        if p.landscape.is_some() && p.landscape == now.wide {
            p.landscape = None;
        }
        // A ready choice is the one that is there within half a point, a typed length exactly.
        let d = if self.custom_margins { apply::SAME } else { NEAR };
        for (v, now) in [(&mut p.top, now.top), (&mut p.bottom, now.bottom), (&mut p.left, now.left), (&mut p.right, now.right)] {
            if v.is_some_and(|v| close(v, now, d)) {
                *v = None;
            }
        }
        if p.gutter.is_some_and(|v| close(v, now.gutter, apply::SAME)) {
            p.gutter = None;
        }
        if p.valign.is_some() && p.valign == now.valign {
            p.valign = None;
        }
        if p.mirror == Some(self.info.mirror) {
            p.mirror = None;
        }
    }

    fn choices(&self) -> Vec<(To, String)> {
        let mut out = vec![(To::Whole, "Whole document".to_string())];
        if self.info.selected.is_some() {
            out.push((To::Selected, "Selected text only".into()));
        }
        if self.info.table.is_some() {
            out.push((To::Table, "This table only".into()));
        }
        if self.info.sections.len() > 1 {
            let words = match self.info.sections.get(self.here).and_then(|x| x.pages) {
                Some((a, b)) if a == b => format!("Only page {a}"),
                Some((a, b)) => format!("Only pages {a}–{b}"),
                None => "Only these pages".into(),
            };
            out.push((To::Pages, words));
        }
        out
    }

    /// What the choices so far would do.
    fn work_out(&mut self, app: &WordApp) {
        let choices = self.choices();
        if !choices.iter().any(|(to, _)| *to == self.to) {
            // Its text isn't selected any more.
            (self.to, self.stale) = (To::Whole, true);
        }
        let doc = &app.session.doc;
        let pieces = apply::plan(doc, self.target(), &self.patch);
        let now = Values::of(pieces.iter().map(|p| &p.old));
        let next = Values::of(pieces.iter().map(|p| &p.new));
        let changes = pieces.iter().any(Piece::changes) || self.patch.mirror.is_some();
        let too_large = pieces.iter().any(Piece::too_large);
        let bad = self.bad(app.session.units());
        let note = if too_large {
            Some(apply::TOO_LARGE.to_string())
        } else if let Some(page) = bad {
            Some(limits(page, app))
        } else {
            self.warning(app, &pieces, next, changes)
        };
        self.shown = Shown {
            choices,
            now,
            next,
            mirror: self.patch.mirror.unwrap_or(self.info.mirror),
            pages: shapes(&pieces),
            note,
            ready: changes && !too_large && bad.is_none(),
        };
    }

    /// A field without a usable length; whether it is one of the page's sides.
    fn bad(&self, unit: Unit) -> Option<bool> {
        let fields = [Len::Width, Len::Height, Len::Top, Len::Bottom, Len::Left, Len::Right, Len::Gutter];
        let wrong = |f: &Len| self.typed[*f as usize].as_ref().is_some_and(|t| read_length(*f, t, unit).is_none());
        if fields[..2].iter().any(wrong) {
            return Some(true);
        }
        if fields[2..].iter().any(wrong) {
            return Some(false);
        }
        // One side of a custom size alone is no size.
        matches!(self.custom_paper, Some([Some(_), None] | [None, Some(_)])).then_some(true)
    }

    /// The first of these that is true.
    fn warning(&self, app: &WordApp, pieces: &[Piece], next: Values, changes: bool) -> Option<String> {
        if changes && self.to == To::Whole {
            match self.differently(pieces) {
                Some(0) => return Some("This also changes pages that are set differently.".into()),
                Some(1) => return Some("This also changes 1 page that is set differently.".into()),
                Some(n) => return Some(format!("This also changes {n} pages that are set differently.")),
                None => {}
            }
        }
        let wide = match apply::too_wide(&app.session.doc, pieces) {
            (0, 0) => None,
            (p, 0) => Some(count(p, "picture", "pictures")),
            (0, t) => Some(count(t, "table", "tables")),
            (p, t) => Some(format!("{} and {}", count(p, "picture", "pictures"), count(t, "table", "tables"))),
        };
        if let Some(what) = wide {
            return Some(format!("{what} will be wider than the text."));
        }
        let own_pages = || {
            let (Some(a), Some(b)) = (pieces.first(), pieces.last()) else { return true };
            let start = self.info.sections.get(a.section).map(|x| x.from);
            let end = self.info.sections.get(b.section).map(|x| x.to);
            start == Some(*a.blocks.start()) && end == Some(*b.blocks.end())
        };
        match self.to {
            To::Selected if !own_pages() => return Some("Whole paragraphs move to pages of their own.".into()),
            To::Table if !own_pages() => return Some("The table moves to a page of its own.".into()),
            _ => {}
        }
        if app.session.doc.settings.track_changes {
            return Some("This is not a suggestion. It changes the document at once.".into());
        }
        (self.to == To::Whole && next.mixed()).then(|| "Where pages differ, they keep their own settings.".into())
    }

    /// How many pages will change that were set differently from most, in something touched;
    /// `None`: there are none, 0: their number isn't known.
    fn differently(&self, pieces: &[Piece]) -> Option<usize> {
        let p = &self.patch;
        let tenth = |v: f32| (v * 10.0).round() as i64;
        // What is touched, as a section has it.
        let read = |x: &SectionProps| -> Vec<Option<i64>> {
            let [short, long] = sides(x);
            vec![
                p.paper.map(|_| tenth(short)),
                p.paper.map(|_| tenth(long)),
                p.landscape.map(|_| i64::from(is_wide(x))),
                p.top.map(|_| tenth(x.margin_top)),
                p.bottom.map(|_| tenth(x.margin_bottom)),
                p.left.map(|_| tenth(x.margin_left)),
                p.right.map(|_| tenth(x.margin_right)),
                p.gutter.map(|_| tenth(x.gutter)),
                p.valign.map(|v| i64::from(v == x.valign)),
            ]
        };
        let pages = |i: usize| self.info.sections.get(i).and_then(|x| x.pages);
        let mut kinds: Vec<(Vec<Option<i64>>, usize)> = Vec::new();
        for piece in pieces {
            let (is, n) = (read(&piece.old), pages(piece.section).map_or(1, |(a, b)| b + 1 - a));
            match kinds.iter_mut().find(|(k, _)| *k == is) {
                Some((_, sum)) => *sum += n,
                None => kinds.push((is, n)),
            }
        }
        // The first of equals: most often the start of the document.
        let most = kinds.iter().rev().max_by_key(|(_, n)| *n)?.0.clone();
        let odd: Vec<&Piece> = pieces.iter().filter(|x| x.changes() && read(&x.old) != most).collect();
        if odd.is_empty() {
            return None;
        }
        let mut all: Vec<usize> = odd.iter().filter_map(|x| pages(x.section)).flat_map(|(a, b)| a..=b).collect();
        all.sort_unstable();
        all.dedup();
        Some(all.len())
    }

    // ----- Drawing -----

    /// Everything under the title; whether the switch has the keyboard.
    fn body(&self, ui: &mut Ui, look: &Look, units: &Units, may: bool, acts: &mut Vec<Act>) -> bool {
        ui::shared_style(ui);
        ui.spacing_mut().item_spacing = vec2(space::L, 0.0);
        let room = (ui.ctx().content_rect().height() - REST).max(80.0);
        let on_switch = ui::dialog_scroll(ui, ui::window_scroll("page_setup", room), |ui| self.middle(ui, look, units, acts)).inner;
        // Shared words (design's blocks_check): a button says what it does, so Save and not Apply.
        let buttons = ui::dialog_footer(ui, look, &["Cancel", "Save"], may && self.shown.ready && !self.stale);
        for (r, (name, act)) in buttons.iter().zip([("cancel", Act::Cancel), ("save", Act::Save)]) {
            target(ui.ctx(), &format!("page:{name}"), r.rect);
            if r.clicked() {
                acts.push(act);
            }
        }
        on_switch
    }

    fn middle(&self, ui: &mut Ui, look: &Look, units: &Units, acts: &mut Vec<Act>) -> bool {
        self.apply_to(ui, look, acts);
        ui.add_space(space::L);
        let mut on_switch = false;
        ui.horizontal_top(|ui| {
            let (picture, _) = ui::page_picture(ui, look, PICTURE, &self.shown.pages);
            target(ui.ctx(), "page:picture", picture.rect);
            let width = ui.available_width();
            ui.vertical(|ui| {
                ui.set_width(width);
                self.paper(ui, look, units, acts);
                ui.add_space(space::M);
                on_switch = self.direction(ui, look, acts);
            });
        });
        ui.add_space(space::L);
        self.margins(ui, look, units, acts);
        self.note_line(ui, look);
        self.more(ui, look, units, acts);
        on_switch
    }

    fn apply_to(&self, ui: &mut Ui, look: &Look, acts: &mut Vec<Act>) {
        label(ui, look, "Apply to");
        let choices = &self.shown.choices;
        if let [(_, only)] = &choices[..] {
            ui.label(RichText::new(only).size(text::BODY).color(look.text));
            ui.add_space(space::XS);
            let r = ui.label(RichText::new("To change only some pages, select their text first.").size(text::LIST_META).color(look.dim));
            target(ui.ctx(), "page:to:hint", r.rect);
            return;
        }
        let word = choices.iter().find(|(to, _)| *to == self.to).map_or("", |(_, l)| l);
        let r = ui.add(Dropdown::field(look, word, ui.available_width()).name(format!("Apply to: {word}")));
        target(ui.ctx(), "page:to", r.rect);
        list_below(ui, &r, |ui| {
            ui::shared_style(ui);
            let rows = choices.iter().map(|(to, l)| MenuChoice::new(l, "", *to == self.to)).collect();
            for ((to, _), r) in choices.iter().zip(ui::menu_choices(ui, look, rows)) {
                target(ui.ctx(), &format!("page:to:{to:?}"), r.rect);
                if r.clicked() {
                    acts.push(Act::To(*to));
                }
            }
        });
    }

    fn paper(&self, ui: &mut Ui, look: &Look, units: &Units, acts: &mut Vec<Act>) {
        let next = self.shown.next;
        let known = next.paper.and_then(|[a, b]| paper_name(a, b));
        let custom = self.custom_paper.is_some() || (next.paper.is_some() && known.is_none());
        let word = match known {
            _ if custom => "Custom size".to_string(),
            Some(name) => paper_label(name),
            None => "Mixed".into(),
        };
        label(ui, look, "Paper");
        let width = ui.available_width();
        let r = ui.add(Dropdown::field(look, word.as_str(), width).name(format!("Paper: {word}")));
        target(ui.ctx(), "page:paper", r.rect);
        list_below(ui, &r, |ui| self.paper_menu(ui, look, units, if custom { None } else { known }, custom, acts));
        ui.add_space(space::XS);
        if custom {
            let [w, h] = self.custom_paper.unwrap_or_else(|| next.sheet());
            let each = (width - space::S) / 2.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                self.length(ui, look, units, Len::Width, "Width", each, w, acts);
                self.length(ui, look, units, Len::Height, "Height", each, h, acts);
            });
        } else {
            let words = next.paper.map_or(String::new(), |[a, b]| if next.wide == Some(true) { units.sheet(b, a) } else { units.sheet(a, b) });
            let r = ui.label(RichText::new(words).size(text::LIST_META).color(look.dim));
            target(ui.ctx(), "page:paper:size", r.rect);
        }
    }

    fn paper_menu(&self, ui: &mut Ui, look: &Look, units: &Units, on: Option<&str>, custom: bool, acts: &mut Vec<Act>) {
        ui::shared_style(ui);
        let mut names: Vec<&str> = if units.american { AMERICAN.to_vec() } else { BRITISH.to_vec() };
        // Another size the file has stays a choice.
        let own = self.info.sections.iter().filter_map(|x| paper_name(x.paper[0], x.paper[1]));
        for name in own {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        let sizes: Vec<(&str, f32, f32)> = names.iter().filter_map(|n| paper_by_name(n)).collect();
        let mut rows: Vec<MenuChoice> =
            sizes.iter().map(|(n, w, h)| MenuChoice::new(&paper_label(n), &units.sheet(*w, *h), on == Some(*n))).collect();
        rows.push(MenuChoice::new("Custom size", "", custom));
        let drawn = ui::menu_choices(ui, look, rows);
        for ((name, w, h), r) in sizes.iter().zip(&drawn) {
            target(ui.ctx(), &format!("page:paper:{name}"), r.rect);
            if r.clicked() {
                acts.push(Act::Paper([*w, *h]));
            }
        }
        if let Some(r) = drawn.last() {
            target(ui.ctx(), "page:paper:custom", r.rect);
            if r.clicked() && !custom {
                acts.push(Act::CustomPaper);
            }
        }
    }

    fn direction(&self, ui: &mut Ui, look: &Look, acts: &mut Vec<Act>) -> bool {
        label(ui, look, "Direction");
        let half = ui.available_width() / 2.0;
        let chosen = self.shown.next.wide.map_or(usize::MAX, usize::from);
        let (picked, all) = ui::segmented(ui, look, &["Portrait", "Landscape"], chosen, &[half, half]);
        for (r, name) in all.iter().zip(["portrait", "landscape"]) {
            target(ui.ctx(), &format!("page:{name}"), r.rect);
        }
        acts.extend(picked.map(|i| Act::Wide(i == 1)));
        // Enter on the other part chooses that one, and doesn't save as well.
        all.get(chosen).is_some_and(egui::Response::has_focus)
    }

    fn margins(&self, ui: &mut Ui, look: &Look, units: &Units, acts: &mut Vec<Act>) {
        let next = self.shown.next;
        let ready = if self.custom_margins { None } else { next.ready() };
        let mixed = next.margins().contains(&None);
        let fields = self.custom_margins || (ready.is_none() && !mixed);
        let (word, note) = match ready.and_then(|i| MARGINS.get(i)) {
            Some((name, m)) => (*name, format!("{} on all sides", units.show(*m))),
            None if fields => ("Custom", String::new()),
            None => ("Mixed", String::new()),
        };
        label(ui, look, "Margins");
        let width = ui.available_width();
        let r = ui.add(Dropdown::field(look, word, width).note(look, note).name(format!("Margins: {word}")));
        target(ui.ctx(), "page:margins", r.rect);
        list_below(ui, &r, |ui| {
            ui::shared_style(ui);
            let mut rows: Vec<MenuChoice> =
                MARGINS.iter().enumerate().map(|(i, (n, m))| MenuChoice::new(n, &units.show(*m), ready == Some(i))).collect();
            rows.push(MenuChoice::new("Custom", "", fields));
            let drawn = ui::menu_choices(ui, look, rows);
            for ((name, m), r) in MARGINS.iter().zip(&drawn) {
                target(ui.ctx(), &format!("page:margins:{name}"), r.rect);
                if r.clicked() {
                    acts.push(Act::Margins(*m));
                }
            }
            if let Some(r) = drawn.last() {
                target(ui.ctx(), "page:margins:Custom", r.rect);
                if r.clicked() {
                    acts.push(Act::CustomMargins);
                }
            }
        });
        if fields {
            ui.add_space(space::M);
            let each = (width - 3.0 * space::S) / 4.0;
            let (left, right) = if self.shown.mirror { ("Inside", "Outside") } else { ("Left", "Right") };
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                for (f, name, v) in
                    [(Len::Top, "Top", next.top), (Len::Bottom, "Bottom", next.bottom), (Len::Left, left, next.left), (Len::Right, right, next.right)]
                {
                    self.length(ui, look, units, f, name, each, v, acts);
                }
            });
        }
    }

    /// A field for one length: what is typed in it, else `value` (`None`: Mixed).
    #[allow(clippy::too_many_arguments, reason = "a field is all of these")]
    fn length(&self, ui: &mut Ui, look: &Look, units: &Units, f: Len, name: &str, width: f32, value: Option<f32>, acts: &mut Vec<Act>) {
        field(ui, look, name, width, true, |ui, _| {
            let mut words = self.typed[f as usize].clone().unwrap_or_else(|| value.map_or(String::new(), |v| units.show(v)));
            let r = ui::text_field(ui, look, &format!("page_{f:?}"), &mut WindowField(&mut words), "Mixed");
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
            target(ui.ctx(), &format!("page:{f:?}"), r.rect);
            if r.gained_focus() {
                // A new number goes over the old one.
                let mut state = egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
                let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(words.chars().count()));
                state.cursor.set_char_range(Some(all));
                state.store(ui.ctx(), r.id);
            }
            if r.changed() {
                acts.push(Act::Typed(f, words));
            }
            if r.lost_focus() {
                acts.push(Act::Left(f));
            }
        });
    }

    /// Its room is always kept, so nothing under it moves.
    fn note_line(&self, ui: &mut Ui, look: &Look) {
        ui.add_space(space::S);
        let width = ui.available_width();
        ui.allocate_ui_with_layout(vec2(width, NOTE_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_size(vec2(width, NOTE_HEIGHT));
            if let Some(words) = self.note() {
                let r = ui.label(RichText::new(words).size(text::LIST_META).color(look.text));
                target(ui.ctx(), "page:note", r.rect);
            }
        });
    }

    fn more(&self, ui: &mut Ui, look: &Look, units: &Units, acts: &mut Vec<Act>) {
        let mut open = self.more;
        let r = ui::fold_row(ui, look, "More", "", &mut open);
        target(ui.ctx(), "page:more", r.rect);
        if open != self.more {
            acts.push(Act::More(open));
        }
        if !self.more {
            return;
        }
        ui.add_space(space::S);
        let mut mirror = self.shown.mirror;
        let words = RichText::new("Mirror margins for two-sided printing").size(text::BODY).color(look.text);
        let r = ui::tick_box(ui, look, &mut mirror, words);
        target(ui.ctx(), "page:mirror", r.rect);
        if mirror != self.shown.mirror {
            acts.push(Act::Mirror(mirror));
        }
        if self.to != To::Whole {
            ui.add_space(space::XS);
            let r = ui.label(RichText::new("This is always for the whole document.").size(text::LIST_META).color(look.dim));
            target(ui.ctx(), "page:mirror:whole", r.rect);
        }
        ui.add_space(space::M);
        ui.horizontal_top(|ui| {
            let width = (ui.available_width() - space::L) / 2.0;
            field(ui, look, "Text on the page", width, true, |ui, w| self.place(ui, look, w, acts));
            if self.info.sections.iter().any(|x| x.gutter > 0.0) {
                self.length(ui, look, units, Len::Gutter, "Space for binding", width, self.shown.next.gutter, acts);
            }
        });
        ui.add_space(space::XS);
    }

    fn place(&self, ui: &mut Ui, look: &Look, width: f32, acts: &mut Vec<Act>) {
        let on = self.shown.next.valign;
        let word = PLACES.iter().find(|(v, _)| Some(*v) == on).map_or("Mixed", |(_, w)| w);
        let r = ui.add(Dropdown::field(look, word, width).name(format!("Text on the page: {word}")));
        target(ui.ctx(), "page:place", r.rect);
        list_below(ui, &r, |ui| {
            ui::shared_style(ui);
            let rows = PLACES.iter().map(|(v, w)| MenuChoice::new(w, "", Some(*v) == on)).collect();
            for ((v, name), r) in PLACES.iter().zip(ui::menu_choices(ui, look, rows)) {
                target(ui.ctx(), &format!("page:place:{name}"), r.rect);
                if r.clicked() {
                    acts.push(Act::Place(*v));
                }
            }
        });
    }
}

/// What can be typed, in the person's own units.
fn limits(page: bool, app: &WordApp) -> String {
    let (unit, decimal) = (app.session.units(), app.session.region().decimal());
    let (least, most) = match (unit, page) {
        (Unit::Centimeters, true) => (0.25 * 72.0 / 2.54, 55.8 * 72.0 / 2.54),
        (Unit::Centimeters, false) => (0.0, 55.8 * 72.0 / 2.54),
        (_, true) => (LEAST, MOST),
        (_, false) => (0.0, MOST),
    };
    format!("Type a size between {} and {}.", unit.number(least, decimal), unit.format_with(most, decimal))
}
