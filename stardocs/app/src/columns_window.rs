//! Card 631: the window Columns, in the place of WordCraft's. It writes only what the person touches: columns
//! that differ between the chosen pages say "Mixed" and stay, and so does what it doesn't show. What Save does
//! and what the picture shows come from the same function (the engine's `columns::plan`).

use egui::{Context, RichText, Ui, vec2};
use serde_json::{Value, json};
use starbase_design::current::{space, text};
use starbase_design::ui::{
    self, CountField, Dropdown, FormButtons, FormEnd, FormOptions, Look, MenuChoice, PickForm, field_name, list_below, named_field,
};
use wordcraft_engine::cmd::page::apply::{self, SAME, line_length};
use wordcraft_engine::cmd::page::columns::{self, Apply, ColumnsPatch, LEAST, MOST, MOST_SPACE, Piece};
use wordcraft_engine::cmd::page::selection_sectionable;
use wordcraft_ui_egui::WordApp;
use wordcraft_ui_egui::dialogs::Dialog;

use crate::lengths::{self, Units};
use crate::own_windows::OwnWindow;
use crate::shell::target;

const COMMAND: &str = "layout.columns";

/// The window inside its 24 px margins (440 with them).
const WIDTH: f32 = 392.0;
const PICTURE: egui::Vec2 = vec2(84.0, 120.0);
/// The window without its scrolling middle: margins, title, buttons, and a little of the page.
const REST: f32 = 200.0;
const NOTE_HEIGHT: f32 = 22.0;
const SWITCH_HEIGHT: f32 = 28.0;
/// The number before a column's own width.
const NUMBER: f32 = 20.0;
/// Two widths are the same choice within half a point.
const NEAR: f32 = 0.5;
/// Longer than any line of text: what is typed stops where there is no more room.
const LONGEST: f32 = 1584.0;

const CHANGED: &str = "The document has changed. Look at the page, then choose again.";
const NOT_A_SUGGESTION: &str = "This is not a suggestion. It changes the document at once.";

/// The part of "Apply to".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum To {
    Selected,
    /// Every section the selection is in.
    Pages,
    Whole,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Widths {
    Equal,
    Left,
    Right,
    Own,
}

const WIDTHS: [(Widths, &str); 4] =
    [(Widths::Equal, "Equal"), (Widths::Left, "Narrow left"), (Widths::Right, "Narrow right"), (Widths::Own, "Own widths")];

/// Each column's width and the space after it.
type Rows = Vec<(f32, f32)>;

/// Widths the person chose; without a choice each section keeps what it has.
#[derive(Clone, Debug, PartialEq)]
enum Own {
    /// Two columns, the left (`true`) or the right one half as wide as the other.
    Narrow(bool),
    Rows(Rows),
}

/// A length that is being typed in a column's row. What it does is worked out from the rows as they were
/// before, so that a number on the way to another ("1" of "10") moves nothing for good.
struct Typing {
    row: usize,
    /// The space after the column, not its width.
    gap: bool,
    text: String,
    before: Rows,
}

#[derive(Default)]
pub struct ColumnsWindow {
    open: Option<Open>,
    form: PickForm,
    closed: bool,
}

struct Open {
    key: (u64, u64, wordcraft_engine::Selection),
    to: To,
    /// What the person touched, and nothing else.
    count: Option<u32>,
    space: Option<f32>,
    separator: Option<bool>,
    own: Option<Own>,
    typed_count: Option<String>,
    typed_space: Option<String>,
    typing: Option<Typing>,
    more: bool,
    /// The document changed under the window, and Save waits for another look.
    stale: bool,
    shown: Shown,
}

/// What the window shows: worked out anew when the document or a choice changes. `None`: the places differ.
#[derive(Default)]
struct Shown {
    choices: Vec<(To, String)>,
    count: Option<u32>,
    /// Some of it stands in more than one column.
    many: bool,
    space: Option<f32>,
    /// Some of it has columns of the same width, which one space can stand between.
    even: bool,
    separator: Option<bool>,
    widths: Option<Widths>,
    rows: Rows,
    pieces: Vec<Piece>,
    note: Option<String>,
    ready: bool,
}

/// What was clicked or typed in a frame.
enum Act {
    To(To),
    Count(u32),
    TypedCount(String),
    LeftCount,
    TypedSpace(String),
    LeftSpace,
    Separator(bool),
    Widths(Widths),
    TypedRow(usize, bool, String),
    LeftRow,
    More(bool),
}

/// Whether the person may change the columns here.
fn allowed(app: &WordApp) -> bool {
    app.session.why_disabled(COMMAND).is_none()
}

/// Format › Columns › More options.
pub(crate) const WINDOW: OwnWindow = OwnWindow {
    command: "ui.dialog:columns",
    grey: |app| !allowed(app),
    file: |_, _| false,
    is_open: |shell, _| shell.columns.open.is_some(),
    covers: true,
    takes: Some(|d| matches!(d, Dialog::Insert(d) if d.name() == "columns").then(|| json!({}))),
    open: |shell, app, _, _, _| shell.columns.open(app),
};

impl ColumnsWindow {
    fn open(&mut self, app: &mut WordApp) {
        if self.open.is_some() || !allowed(app) {
            return;
        }
        let mut o = Open {
            key: key(app),
            to: To::Whole,
            count: None,
            space: None,
            separator: None,
            own: None,
            typed_count: None,
            typed_space: None,
            typing: None,
            more: false,
            stale: false,
            shown: Shown::default(),
        };
        let choices = choices(app);
        o.to = choices.first().map_or(To::Whole, |(to, _)| *to);
        o.work_out(app);
        o.shown.choices = choices;
        o.more = o.shown.widths != Some(Widths::Equal);
        self.open = Some(o);
    }

    /// Whether the window closed in this frame. What it left of the frame's typing is the page's.
    pub fn just_closed(&self) -> bool {
        self.closed
    }

    /// Draws the window when it is open. Call before the page is drawn. `away`: something else is shown in the
    /// document's place (an older version).
    pub fn ui(&mut self, app: &mut WordApp, ctx: &Context, away: bool) {
        self.closed = false;
        let Some(o) = &mut self.open else { return self.form.settle(ctx) };
        let now = key(app);
        if away || o.key.0 != now.0 || !allowed(app) {
            // What was typed for the window in this frame is not for the page.
            ctx.input_mut(|i| drop(ui::split_typing(&mut i.events, 0)));
            return self.close(ctx);
        }
        // A click made on what was there until this frame: Save waits for another look.
        let unseen = o.key != now && o.read_again(app);
        let look = Look::pick(crate::theme::is_dark());
        let units = Units::of(app);
        let options =
            FormOptions { id: "columns", width: WIDTH, title: "Columns", line: "", cross: true, outside_closes: false, enter: true, fill: None };
        let out = self.form.show(
            ctx,
            look,
            &options,
            o,
            |ui, o| {
                let mut acts = Vec::new();
                o.body(ui, look, &units, &mut acts);
                for act in acts {
                    o.act(app, act, &units);
                }
            },
            |o| FormButtons { main: Some(("Save", o.shown.ready && !o.stale && !unseen)), others: vec![("Cancel", true)], left: None },
        );
        target(ctx, "columns:window", out.rect);
        for (end, rect) in &out.places {
            let name = match end {
                FormEnd::Main => "columns:save",
                FormEnd::Cross => "columns:close",
                _ => "columns:cancel",
            };
            target(ctx, name, *rect);
        }
        let close = match out.end {
            None | Some(FormEnd::Outside | FormEnd::Left) => false,
            Some(FormEnd::Main) => o.save(app),
            Some(FormEnd::Cross | FormEnd::Esc | FormEnd::Other(_)) => true,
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
        let s = &o.shown;
        json!({
            "to": format!("{:?}", o.to), "choices": s.choices.iter().map(|(_, l)| l).collect::<Vec<_>>(),
            "count": s.count, "space": s.space, "line": s.separator, "widths": s.widths.map(|w| format!("{w:?}")),
            "rows": s.rows, "more": o.more, "note": o.note(), "save": s.ready && !o.stale,
        })
    }
}

fn key(app: &WordApp) -> (u64, u64, wordcraft_engine::Selection) {
    (app.session.document_id(), app.session.rev(), app.session.sel.clone())
}

fn same<T: PartialEq>(mut all: impl Iterator<Item = T>) -> Option<T> {
    let first = all.next()?;
    all.all(|x| x == first).then_some(first)
}

fn near(mut all: impl Iterator<Item = f32>) -> Option<f32> {
    let first = all.next()?;
    all.all(|x| (x - first).abs() <= SAME).then_some(first)
}

/// What the columns can be set for; the first is what One, Two and Three in the menu do.
fn choices(app: &mut WordApp) -> Vec<(To, String)> {
    let mut out = Vec::new();
    if selection_sectionable(&app.session) {
        out.push((To::Selected, "Selected text only".to_string()));
    }
    let info = apply::info(&mut app.session);
    if info.sections.len() > 1 {
        let here = columns::touched(&app.session);
        let pages = |i: usize| info.sections.get(i).and_then(|x| x.pages);
        let words = match pages(*here.start()).zip(pages(*here.end())) {
            Some(((a, _), (_, b))) if a == b => format!("Only page {a}"),
            Some(((a, _), (_, b))) => format!("Only pages {a}–{b}"),
            None => "Only these pages".into(),
        };
        out.push((To::Pages, words));
    }
    out.push((To::Whole, "Whole document".into()));
    out
}

/// Two columns with `space` between them, one half as wide as the other.
fn narrow(left: bool, room: f32, space: f32) -> Rows {
    let part = (room - space).max(0.0) / 3.0;
    let (a, b) = if left { (part, 2.0 * part) } else { (2.0 * part, part) };
    vec![(a, space), (b, 0.0)]
}

/// The kind of widths a section with several columns has.
fn kind(c: &wordcraft_doc::section::Columns) -> Widths {
    if columns::is_even(c) {
        return Widths::Equal;
    }
    match c.widths[..] {
        [(a, _), (b, _)] if (2.0 * a - b).abs() <= NEAR => Widths::Left,
        [(a, _), (b, _)] if (a - 2.0 * b).abs() <= NEAR => Widths::Right,
        _ => Widths::Own,
    }
}

/// Each column's width and the space after it, also where they are all the same.
fn rows_of(x: &wordcraft_doc::section::SectionProps) -> Rows {
    let c = &x.columns;
    if c.widths.len() > 1 {
        return c.widths.clone();
    }
    let n = c.count.max(1);
    let each = ((line_length(x) - c.space * (n - 1) as f32) / n as f32).max(1.0);
    (1..=n).map(|i| (each, if i < n { c.space } else { 0.0 })).collect()
}

/// After column `i` was changed the next one, or the one before the last, takes what is left of `room`. Where
/// it is at its narrowest, the changed width stops, and then the space after it.
fn balance(rows: &mut Rows, i: usize, room: f32) {
    let last = rows.len().saturating_sub(1);
    let sum: f32 = rows.iter().enumerate().map(|(n, (w, gap))| w + if n < last { *gap } else { 0.0 }).sum();
    let Some(other) = rows.get_mut(if i < last { i + 1 } else { i.saturating_sub(1) }) else { return };
    let wanted = other.0 - (sum - room);
    other.0 = wanted.max(LEAST);
    let mut short = other.0 - wanted;
    if let Some((width, gap)) = rows.get_mut(i) {
        let less = short.min(*width - LEAST).max(0.0);
        *width -= less;
        short -= less;
        if i < last {
            *gap = (*gap - short).max(0.0);
        }
    }
}

impl Open {
    fn apply(&self) -> Apply {
        match self.to {
            To::Selected => Apply::Selection,
            To::Pages => Apply::Section,
            To::Whole => Apply::Document,
        }
    }

    /// The sections as they are.
    fn now(&self, app: &WordApp) -> Vec<Piece> {
        columns::plan(&app.session, self.apply(), &ColumnsPatch::default())
    }

    /// What the choices come to in the sections `now`. Widths of one's own fill the shortest line of text among
    /// them, so they fit everywhere.
    fn patch(&self, now: &[Piece]) -> ColumnsPatch {
        let mut p = ColumnsPatch { count: self.count, space: self.space, separator: self.separator, widths: None };
        let rows = match &self.own {
            Some(Own::Narrow(left)) => {
                let gap = self.space.or_else(|| now.first().map(|x| columns::space_of(&x.old.columns))).unwrap_or_default();
                Some(narrow(*left, room(now), gap))
            }
            Some(Own::Rows(rows)) => Some(rows.clone()),
            None => None,
        };
        if let Some(rows) = rows {
            // Equal ones after all are written as equal ones.
            let like = wordcraft_doc::section::Columns { count: rows.len() as u32, widths: rows.clone(), ..Default::default() };
            if columns::is_even(&like) {
                (p.count, p.space) = (Some(like.count), Some(columns::space_of(&like)));
            } else {
                (p.count, p.space, p.widths) = (None, None, Some(rows));
            }
        } else if !now.iter().any(|x| p.on(&x.old).columns.count > 1) {
            // One column has no space and no line; the choice waits for another number.
            (p.space, p.separator) = (None, None);
        }
        p
    }

    /// The document or the selection isn't the one of the last look: whether what the window is about changed.
    fn read_again(&mut self, app: &mut WordApp) -> bool {
        self.key = key(app);
        let print = |s: &Shown| {
            let olds: Vec<_> = s.pieces.iter().map(|p| (p.section, p.old.columns.clone(), line_length(&p.old))).collect();
            (olds, s.choices.clone())
        };
        let before = print(&self.shown);
        let choices = choices(app);
        if !choices.iter().any(|(to, _)| *to == self.to) {
            // Its text isn't selected any more.
            self.to = choices.first().map_or(To::Whole, |(to, _)| *to);
        }
        self.shown.choices = choices;
        self.work_out(app);
        let changed = print(&self.shown) != before;
        self.stale |= changed;
        changed
    }

    /// Save: whether the window closes.
    fn save(&mut self, app: &mut WordApp) -> bool {
        let what = json!({ "apply": self.apply(), "patch": self.patch(&self.now(app)) });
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
        // Repeat (F4) can do it again elsewhere, without this document's revision.
        app.session.last_command = Some((COMMAND.into(), what));
        true
    }

    fn act(&mut self, app: &WordApp, act: Act, units: &Units) {
        // Pressing Save leaves a field too: that is no choice made after a look at the changed document.
        self.stale &= matches!(act, Act::LeftCount | Act::LeftSpace | Act::LeftRow | Act::More(_));
        match act {
            Act::To(to) => self.to = to,
            Act::Count(n) => {
                self.typed_count = None;
                self.set_count(n);
            }
            Act::TypedCount(text) => {
                match self.read_count(&text) {
                    Some(n) => self.set_count(n),
                    None => self.count = None,
                }
                self.typed_count = Some(text);
            }
            Act::LeftCount => {
                if self.typed_count.as_ref().is_some_and(|t| self.read_count(t).is_some()) {
                    self.typed_count = None;
                }
            }
            Act::TypedSpace(text) => {
                self.space = read_space(&text, units);
                self.typed_space = Some(text);
            }
            Act::LeftSpace => {
                if self.typed_space.as_ref().is_some_and(|t| read_space(t, units).is_some()) {
                    self.typed_space = None;
                }
            }
            Act::Separator(on) => self.separator = Some(on),
            Act::Widths(w) => self.choose(w),
            Act::TypedRow(row, gap, text) => self.type_row(app, row, gap, text, units),
            Act::LeftRow => {
                if self.typing.as_ref().is_some_and(|t| read_row(t, units).is_some()) {
                    self.typing = None;
                }
            }
            Act::More(open) => {
                self.more = open;
                return;
            }
        }
        self.untouch(app);
        self.work_out(app);
        // An emptied field that said Mixed says so again.
        let empty = |t: &Option<String>| t.as_ref().is_some_and(|t| t.trim().is_empty());
        if empty(&self.typed_count) && self.shown.count.is_none() {
            self.typed_count = None;
        }
        if empty(&self.typed_space) && self.shown.space.is_none() {
            self.typed_space = None;
        }
        // One column has no space between: what can't be read there doesn't hold up Save.
        if !self.shown.many && self.space.is_none() {
            self.typed_space = None;
        }
        self.work_out(app);
    }

    /// Another number makes the columns equal again, as far apart as the first two were.
    fn set_count(&mut self, n: u32) {
        if let Some(Own::Rows(rows)) = self.own.take()
            && let Some((_, gap)) = rows.first().filter(|_| rows.len() > 1)
        {
            self.space = Some(*gap);
        }
        self.typing = None;
        self.count = Some(n);
    }

    fn choose(&mut self, w: Widths) {
        self.typing = None;
        self.typed_space = None;
        match w {
            Widths::Equal => {
                if let Some(n) = self.shown.count {
                    self.set_count(n);
                }
            }
            Widths::Left => self.own = Some(Own::Narrow(true)),
            Widths::Right => self.own = Some(Own::Narrow(false)),
            Widths::Own => self.own = Some(Own::Rows(self.shown.rows.clone())),
        }
    }

    fn type_row(&mut self, app: &WordApp, row: usize, gap: bool, text: String, units: &Units) {
        let before = match self.typing.take() {
            Some(t) if t.row == row && t.gap == gap => t.before,
            _ => self.shown.rows.clone(),
        };
        let t = Typing { row, gap, text, before };
        let mut rows = t.before.clone();
        if let (Some(v), Some(to)) = (read_row(&t, units), rows.get_mut(row)) {
            *(if gap { &mut to.1 } else { &mut to.0 }) = v;
            balance(&mut rows, row, room(&self.now(app)));
        }
        self.own = Some(Own::Rows(rows));
        self.typing = Some(t);
    }

    /// `text` as a number of columns: one that can be asked for, or the file's own.
    fn read_count(&self, text: &str) -> Option<u32> {
        let n = text.trim().parse::<u32>().ok()?;
        let own = self.shown.pieces.iter().all(|p| p.old.columns.count == n && columns::is_even(&p.old.columns));
        ((1..=MOST).contains(&n) || own).then_some(n)
    }

    /// Choosing what is there already is no change, also not for the pages of another choice.
    fn untouch(&mut self, app: &WordApp) {
        let now = self.now(app);
        let made = |o: &Open| {
            let p = o.patch(&now);
            now.iter().map(|x| p.on(&x.old).columns).collect::<Vec<_>>()
        };
        let with = made(self);
        let count = self.count.take();
        if made(self) != with {
            self.count = count;
        }
        // Where there is one column only, a choice still waits.
        if with.iter().any(|c| c.count > 1) {
            let space = self.space.take();
            if made(self) != with {
                self.space = space;
            }
            let separator = self.separator.take();
            if made(self) != with {
                self.separator = separator;
            }
        }
    }

    /// What the choices so far would do.
    fn work_out(&mut self, app: &WordApp) {
        let now = self.now(app);
        let patch = self.patch(&now);
        let pieces = columns::plan(&app.session, self.apply(), &patch);
        let count = same(pieces.iter().map(|p| p.new.columns.count.max(1)));
        let several = || pieces.iter().map(|p| &p.new).filter(|x| x.columns.count > 1);
        let even = || several().map(|x| &x.columns).filter(|c| columns::is_even(c));
        let many = several().next().is_some();
        // One column has a space and a line in the file too: they show, in grey.
        let first = pieces.first().map(|p| &p.new.columns);
        let gaps = || several().map(rows_of).flat_map(|r| r.into_iter().rev().skip(1).map(|(_, gap)| gap));
        let space = if !many {
            first.map(columns::space_of)
        } else if even().next().is_some() {
            near(even().map(columns::space_of))
        } else {
            near(gaps())
        };
        let separator = if many { same(several().map(|x| x.columns.separator)) } else { Some(false) };
        let mut widths = if many { same(several().map(|x| kind(&x.columns))) } else { Some(Widths::Equal) };
        let mut rows = Rows::new();
        if count.is_some_and(|n| (2..=MOST).contains(&n))
            && let Some(first) = pieces.first()
        {
            rows = rows_of(&first.new);
            let alike = |x: &Piece| rows_of(&x.new).iter().zip(&rows).all(|(a, b)| (a.0 - b.0).abs() <= SAME && (a.1 - b.1).abs() <= SAME);
            if widths == Some(Widths::Own) && !pieces.iter().all(alike) {
                widths = None;
            }
        }
        if let Some(Own::Rows(own)) = &self.own {
            (widths, rows) = (Some(Widths::Own), own.clone());
        }
        let fits = pieces.iter().all(Piece::fits);
        let bad = self.bad(&Units::of(app));
        let note = if bad.is_some() {
            bad.clone()
        } else if !fits {
            Some(columns::DONT_FIT.to_string())
        } else {
            app.session.doc.settings.track_changes.then(|| NOT_A_SUGGESTION.to_string())
        };
        let ready = fits && bad.is_none() && pieces.iter().any(Piece::changes);
        self.shown = Shown {
            choices: std::mem::take(&mut self.shown.choices),
            count,
            many,
            space,
            even: even().next().is_some() && !matches!(self.own, Some(Own::Rows(_))),
            separator,
            widths,
            rows,
            pieces,
            note,
            ready,
        };
    }

    /// What to type instead, when a field can't be read.
    fn bad(&self, units: &Units) -> Option<String> {
        if self.typed_count.as_ref().is_some_and(|t| self.read_count(t).is_none()) {
            return Some(format!("Type a number between 1 and {MOST}."));
        }
        let gap = self.typing.as_ref().filter(|t| read_row(t, units).is_none()).map(|t| t.gap);
        if gap == Some(false) {
            return Some(format!("Type a width of at least {}.", units.show(LEAST)));
        }
        let wrong = self.typed_space.as_ref().is_some_and(|t| read_space(t, units).is_none());
        (wrong || gap.is_some()).then(|| format!("Type a space between {} and {}.", units.unit.number(0.0, units.decimal), units.show(MOST_SPACE)))
    }

    fn note(&self) -> Option<&str> {
        if self.stale { Some(CHANGED) } else { self.shown.note.as_deref() }
    }

    // ----- Drawing -----

    fn body(&self, ui: &mut Ui, look: &Look, units: &Units, acts: &mut Vec<Act>) {
        ui.spacing_mut().item_spacing = vec2(space::L, 0.0);
        let room = (ui.ctx().content_rect().height() - REST).max(80.0);
        ui::dialog_scroll(ui, ui::window_scroll("columns", room), |ui| {
            let left = ui.available_width() - PICTURE.x - space::L;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(left);
                    self.numbers(ui, look, units, acts);
                    ui.add_space(space::M);
                    self.line(ui, look, acts);
                });
                self.picture(ui, look);
            });
            if self.shown.choices.len() > 1 {
                ui.add_space(space::M);
                self.apply_to(ui, look, acts);
            }
            self.note_line(ui, look);
            self.widths(ui, look, units, acts);
        });
    }

    fn numbers(&self, ui: &mut Ui, look: &Look, units: &Units, acts: &mut Vec<Act>) {
        let s = &self.shown;
        let each = (ui.available_width() - space::L) / 2.0;
        ui.horizontal_top(|ui| {
            named_field(ui, look, "Number of columns", each, true, |ui, width| {
                let words = self.typed_count.clone().unwrap_or_else(|| s.count.map_or(String::new(), |n| n.to_string()));
                let field = CountField {
                    name: "Number of columns",
                    steps: ["One column fewer", "One column more"],
                    words: &words,
                    now: s.count,
                    least: 1,
                    most: MOST,
                    wrong: self.typed_count.as_ref().is_some_and(|t| self.read_count(t).is_none()),
                };
                let out = ui::count_field(ui, look, "columns", width, &field);
                for (rect, name) in out.rects.iter().flatten().zip(["fewer", "count", "more"]) {
                    target(ui.ctx(), &format!("columns:{name}"), *rect);
                }
                acts.extend(out.typed.map(Act::TypedCount));
                if out.left {
                    acts.push(Act::LeftCount);
                }
                acts.extend(out.stepped.map(Act::Count));
            });
            named_field(ui, look, "Space between", each, s.many && s.even, |ui, _| {
                let words = self.typed_space.clone().unwrap_or_else(|| s.space.map_or(String::new(), |v| units.show(v)));
                let wrong = self.typed_space.as_ref().is_some_and(|t| read_space(t, units).is_none());
                let out = ui::length_field(ui, look, "columns_space", "Space between", &words, wrong);
                target(ui.ctx(), "columns:space", out.rect);
                acts.extend(out.typed.map(Act::TypedSpace));
                if out.left {
                    acts.push(Act::LeftSpace);
                }
            });
        });
    }

    fn line(&self, ui: &mut Ui, look: &Look, acts: &mut Vec<Act>) {
        const NAME: &str = "Line between columns";
        let s = &self.shown;
        let width = ui.available_width();
        ui.add_enabled_ui(s.many, |ui| {
            ui.allocate_ui_with_layout(vec2(width, SWITCH_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_size(vec2(width, SWITCH_HEIGHT));
                ui.label(RichText::new(NAME).size(text::BODY).color(look.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = space::S;
                    let mut on = s.separator == Some(true);
                    let r = ui::switch(ui, look, &mut on, NAME);
                    target(ui.ctx(), "columns:line", r.rect);
                    if r.changed() {
                        acts.push(Act::Separator(on));
                    }
                    if s.separator.is_none() {
                        ui.label(RichText::new(ui::MIXED).size(text::BODY).color(look.dim));
                    }
                });
            });
        });
    }

    fn picture(&self, ui: &mut Ui, look: &Look) {
        let Some(x) = self.shown.pieces.first().map(|p| &p.new) else { return };
        let line = line_length(x).max(1.0);
        let mut shares: Rows =
            if x.columns.count > 1 { rows_of(x).into_iter().map(|(w, gap)| (w / line, gap / line)).collect() } else { Rows::new() };
        if x.rtl {
            // The first one stands at the right; the space after a column is then at its left.
            shares.reverse();
            let gaps: Vec<f32> = shares.iter().skip(1).map(|c| c.1).chain([0.0]).collect();
            shares.iter_mut().zip(gaps).for_each(|(c, gap)| c.1 = gap);
        }
        let r = ui::page_picture_columns(ui, look, PICTURE, &crate::page_setup::shape(x), &shares, x.columns.separator);
        target(ui.ctx(), "columns:picture", r.rect);
    }

    fn apply_to(&self, ui: &mut Ui, look: &Look, acts: &mut Vec<Act>) {
        let choices = &self.shown.choices;
        field_name(ui, look, "Apply to");
        let word = choices.iter().find(|(to, _)| *to == self.to).map_or("", |(_, l)| l);
        let r = ui.add(Dropdown::field(look, word, ui.available_width()).name(format!("Apply to: {word}")));
        target(ui.ctx(), "columns:to", r.rect);
        list_below(ui, &r, |ui| {
            ui::shared_style(ui);
            let rows = choices.iter().map(|(to, l)| MenuChoice::new(l, "", *to == self.to)).collect();
            for ((to, _), r) in choices.iter().zip(ui::menu_choices(ui, look, rows)) {
                target(ui.ctx(), &format!("columns:to:{to:?}"), r.rect);
                if r.clicked() {
                    acts.push(Act::To(*to));
                }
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
                let red = words == columns::DONT_FIT;
                let r = ui.label(RichText::new(words).size(text::LIST_META).color(if red { look.danger } else { look.text }));
                target(ui.ctx(), "columns:note", r.rect);
            }
        });
    }

    fn widths(&self, ui: &mut Ui, look: &Look, units: &Units, acts: &mut Vec<Act>) {
        let mut open = self.more;
        let r = ui::fold_row(ui, look, "More", "", &mut open);
        target(ui.ctx(), "columns:options", r.rect);
        if open != self.more {
            acts.push(Act::More(open));
        }
        if !self.more {
            return;
        }
        let s = &self.shown;
        ui.add_space(space::S);
        let word = WIDTHS.iter().find(|(w, _)| Some(*w) == s.widths).map_or(ui::MIXED, |(_, l)| l);
        named_field(ui, look, "Widths", ui.available_width(), !s.rows.is_empty(), |ui, width| {
            let r = ui.add(Dropdown::field(look, word, width).name(format!("Widths: {word}")));
            target(ui.ctx(), "columns:widths", r.rect);
            list_below(ui, &r, |ui| {
                ui::shared_style(ui);
                // One narrow column is a choice between two.
                let kinds: Vec<_> = WIDTHS.iter().filter(|(w, _)| s.rows.len() == 2 || matches!(w, Widths::Equal | Widths::Own)).collect();
                let rows = kinds.iter().map(|(w, l)| MenuChoice::new(l, "", Some(*w) == s.widths)).collect();
                for ((w, _), r) in kinds.iter().zip(ui::menu_choices(ui, look, rows)) {
                    target(ui.ctx(), &format!("columns:widths:{w:?}"), r.rect);
                    if r.clicked() && Some(*w) != s.widths {
                        acts.push(Act::Widths(*w));
                    }
                }
            });
        });
        if s.widths == Some(Widths::Own) {
            ui.add_space(space::M);
            self.rows(ui, look, units, acts);
        }
        ui.add_space(space::XS);
    }

    fn rows(&self, ui: &mut Ui, look: &Look, units: &Units, acts: &mut Vec<Act>) {
        let each = (ui.available_width() - NUMBER - 2.0 * space::S) / 2.0;
        let last = self.shown.rows.len().saturating_sub(1);
        for (i, (w, gap)) in self.shown.rows.iter().enumerate() {
            if i > 0 {
                ui.add_space(space::S);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                ui.vertical(|ui| {
                    ui.set_width(NUMBER);
                    // Level with the words in the fields, whose names stand over the first row only.
                    ui.add_space(if i == 0 { 26.0 } else { 8.0 });
                    ui.label(RichText::new((i + 1).to_string()).size(text::BODY).color(look.dim));
                });
                for (is_gap, name, v) in [(false, "Width", *w), (true, "Space after", *gap)] {
                    if is_gap && i == last {
                        continue;
                    }
                    ui.vertical(|ui| {
                        ui.set_width(each);
                        if i == 0 {
                            field_name(ui, look, name);
                        }
                        self.row_field(ui, look, units, (i, is_gap), &format!("{name} of column {}", i + 1), v, acts);
                    });
                }
            });
        }
    }

    #[allow(clippy::too_many_arguments, reason = "a field is all of these")]
    fn row_field(&self, ui: &mut Ui, look: &Look, units: &Units, at: (usize, bool), name: &str, v: f32, acts: &mut Vec<Act>) {
        let typing = self.typing.as_ref().filter(|t| (t.row, t.gap) == at);
        let words = typing.map_or_else(|| units.show(v), |t| t.text.clone());
        let wrong = typing.is_some_and(|t| read_row(t, units).is_none());
        let key = format!("columns:{}:{}", if at.1 { "gap" } else { "width" }, at.0 + 1);
        let out = ui::length_field(ui, look, &key, name, &words, wrong);
        target(ui.ctx(), &key, out.rect);
        acts.extend(out.typed.map(|text| Act::TypedRow(at.0, at.1, text)));
        if out.left && typing.is_some() {
            acts.push(Act::LeftRow);
        }
    }
}

/// The shortest line of text in the sections.
fn room(now: &[Piece]) -> f32 {
    now.iter().map(|p| line_length(&p.old)).fold(f32::INFINITY, f32::min)
}

fn read_space(text: &str, units: &Units) -> Option<f32> {
    lengths::read(text, 0.0, MOST_SPACE, units.unit)
}

fn read_row(t: &Typing, units: &Units) -> Option<f32> {
    if t.gap { read_space(&t.text, units) } else { lengths::read(&t.text, LEAST, LONGEST, units.unit) }
}
