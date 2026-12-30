//! Card 631: the window Paragraph, in the place of WordCraft's. It shows what the chosen paragraphs have on the
//! page. Paragraphs that differ say "Mixed" and stay, and Save writes only what is changed, in one step.

use std::collections::BTreeMap;

use egui::{Context, RichText, Ui, vec2};
use serde_json::{Map, Value, json};
use starbase_design::current::{space, text};
use starbase_design::ui::{self, FormButtons, FormEnd, FormOptions, Look, PickForm, named_field};
use wordcraft_doc::StoryRef;
use wordcraft_doc::props::{Align, LineSpacing};
use wordcraft_doc::resolve::ResolvedPara;
use wordcraft_engine::cmd::page::apply::SAME;
use wordcraft_engine::cmd::para::selected_on_page;
use wordcraft_ui_egui::WordApp;
use wordcraft_ui_egui::dialogs::Dialog;

use crate::lengths::{self, Units};
use crate::own_windows::OwnWindow;
use crate::shell::target;

const COMMAND: &str = "para.set";

/// The window inside its 24 px margins (480 with them).
const WIDTH: f32 = 432.0;
/// The window without its scrolling middle: margins, title, buttons, and a little of the page.
const REST: f32 = 200.0;
const NOTE_HEIGHT: f32 = 22.0;
/// The longest indent and space (22 inches), in points.
const LONGEST: f32 = 1584.0;
/// How far a first line goes in, or the others, until another length is typed: half an inch.
const FIRST: f32 = 36.0;
/// The least room a line gets when it is first given an exact one.
const LEAST_LINE: f32 = 12.0;
/// Two numbers of lines are the same within this.
const NEAR: f32 = 0.005;
const AUTO: &str = "Auto";

const CHANGED: &str = "The document has changed. Look at the page, then choose again.";

const ALIGN: [(Align, &str); 4] = [(Align::Left, "Left"), (Align::Center, "Centre"), (Align::Right, "Right"), (Align::Justify, "Justified")];

/// How the first line stands to the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum First {
    None,
    Indented,
    Hanging,
}

const FIRSTS: [(First, &str); 3] = [(First::None, "None"), (First::Indented, "Indented"), (First::Hanging, "Hanging")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Single,
    Fifteen,
    Half,
    Double,
    Custom,
    AtLeast,
    Exactly,
}

const LINES: [(Line, &str); 7] = [
    (Line::Single, "Single"),
    (Line::Fifteen, "1.15"),
    (Line::Half, "1.5"),
    (Line::Double, "Double"),
    (Line::Custom, "Custom"),
    (Line::AtLeast, "At least"),
    (Line::Exactly, "Exactly"),
];

/// The space before or after a paragraph.
#[derive(Clone, Copy, Debug)]
enum Gap {
    Auto,
    Points(f32),
}

/// One that is on or off, with the engine's name for it.
struct Switch {
    key: &'static str,
    name: &'static str,
    get: fn(&ResolvedPara) -> bool,
}

const SAME_STYLE: Switch = Switch { key: "contextualSpacing", name: "No space between paragraphs of the same style", get: |p| p.contextual_spacing };
const MIRROR: Switch = Switch { key: "mirrorIndents", name: "Swap left and right on facing pages", get: |p| p.mirror_indents };
const MORE: [Switch; 7] = [
    Switch { key: "keepNext", name: "Keep with next", get: |p| p.keep_next },
    Switch { key: "keepLines", name: "Keep lines together", get: |p| p.keep_lines },
    Switch { key: "pageBreakBefore", name: "Start on a new page", get: |p| p.page_break_before },
    Switch { key: "widowControl", name: "No single lines at the top or bottom of a page", get: |p| p.widow_control },
    MIRROR,
    Switch { key: "suppressHyphens", name: "Don't hyphenate", get: |p| p.suppress_hyphens },
    Switch { key: "suppressLineNumbers", name: "Skip line numbers", get: |p| p.suppress_line_numbers },
];
/// For East Asian text. All are on in a new document but [`NARROW`].
const ASIAN: [Switch; 6] = [
    Switch { key: "kinsoku", name: "Keep punctuation off line starts and ends", get: |p| p.kinsoku },
    Switch { key: "wordWrap", name: "Keep Latin words whole", get: |p| p.word_wrap },
    Switch { key: "overflowPunct", name: "Let punctuation hang past the edge", get: |p| p.overflow_punct },
    Switch { key: NARROW, name: "Narrow punctuation at the start of a line", get: |p| p.top_line_punct },
    Switch { key: "autoSpaceDE", name: "Space between Asian and Latin text", get: |p| p.auto_space_de },
    Switch { key: "autoSpaceDN", name: "Space between Asian text and numbers", get: |p| p.auto_space_dn },
];
const NARROW: &str = "topLinePunct";

/// A field that is typed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Field {
    Left,
    Right,
    Length,
    Before,
    After,
    Value,
}

#[derive(Default)]
pub struct ParagraphWindow {
    open: Option<Open>,
    form: PickForm,
    closed: bool,
}

/// What the person chose, and nothing else.
#[derive(Clone, Default)]
struct Chosen {
    /// As seen on the page, like the indents.
    align: Option<Align>,
    left: Option<f32>,
    right: Option<f32>,
    first: Option<(First, f32)>,
    before: Option<Gap>,
    after: Option<Gap>,
    line: Option<(Line, f32)>,
    rtl: Option<bool>,
    switches: BTreeMap<&'static str, bool>,
}

struct Open {
    key: (u64, u64, wordcraft_engine::Selection),
    /// The chosen paragraphs as they are on the page.
    now: Vec<ResolvedPara>,
    chosen: Chosen,
    typed: BTreeMap<Field, String>,
    /// The document has East Asian text.
    asian: bool,
    more: bool,
    /// The document changed under the window, and Save waits for another look.
    stale: bool,
}

/// What was clicked or typed in a frame.
enum Act {
    Align(Align),
    First(First),
    Line(Line),
    Rtl(bool),
    Switch(&'static str, bool),
    Typed(Field, String),
    Left(Field),
    More(bool),
}

/// Whether the person may change paragraphs here.
fn allowed(app: &WordApp) -> bool {
    app.session.why_disabled(COMMAND).is_none()
}

/// Format › Align and indent › Indentation options, and Line and paragraph spacing › Paragraph.
pub(crate) const WINDOW: OwnWindow = OwnWindow {
    command: "ui.dialog:paragraph",
    grey: |app| !allowed(app),
    file: |_, _| false,
    is_open: |shell, _| shell.paragraph.open.is_some(),
    covers: true,
    takes: Some(|d| match d {
        Dialog::Paragraph { tab, .. } => Some(json!({ "asian": *tab == 2 })),
        _ => None,
    }),
    open: |shell, app, _, _, v| shell.paragraph.open(app, v.get("asian").and_then(Value::as_bool).unwrap_or(false)),
};

impl ParagraphWindow {
    /// `more`: for the East Asian settings, which stand under More.
    fn open(&mut self, app: &WordApp, more: bool) {
        if self.open.is_some() || !allowed(app) {
            return;
        }
        let now = selected_on_page(&app.session);
        if now.is_empty() {
            return;
        }
        let own = |s: &Switch| now.iter().any(|p| (s.get)(p) == (s.key == NARROW));
        let asian = more || ASIAN.iter().any(own) || has_asian_text(app);
        self.open = Some(Open { key: key(app), now, chosen: Chosen::default(), typed: BTreeMap::new(), asian, more, stale: false });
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
        if o.now.is_empty() {
            return self.close(ctx);
        }
        let look = Look::pick(crate::theme::is_dark());
        let units = Units::of(app);
        let options =
            FormOptions { id: "paragraph", width: WIDTH, title: "Paragraph", line: "", cross: true, outside_closes: false, enter: true, fill: None };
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
            |o| FormButtons {
                main: Some(("Save", o.ready(&units) && !unseen)),
                others: vec![("Cancel", true)],
                left: Some(("Tab stops…", if o.unsaved() { Err("Save or cancel first") } else { Ok(()) })),
            },
        );
        target(ctx, "paragraph:window", out.rect);
        for (end, rect) in &out.places {
            let name = match end {
                FormEnd::Main => "paragraph:save",
                FormEnd::Cross => "paragraph:close",
                FormEnd::Left => "paragraph:tabs",
                _ => "paragraph:cancel",
            };
            target(ctx, name, *rect);
        }
        let close = match out.end {
            None | Some(FormEnd::Outside) => false,
            Some(FormEnd::Main) => o.save(app),
            Some(FormEnd::Left | FormEnd::Cross | FormEnd::Esc | FormEnd::Other(_)) => true,
        };
        if close {
            self.close(ctx);
        }
        if out.end == Some(FormEnd::Left)
            && let Err(e) = app.run("ui.dialog", json!({ "name": "tabs" }))
        {
            app.status(e);
        }
    }

    fn close(&mut self, ctx: &Context) {
        self.open = None;
        self.closed = true;
        self.form.close(ctx);
    }

    /// For the test hook.
    pub fn state(&self, app: &WordApp) -> Value {
        let Some(o) = &self.open else { return Value::Null };
        let units = Units::of(app);
        let word = |f| o.words(f, &units);
        let (first, line) = (o.first(), o.line());
        let switches: Map<String, Value> =
            std::iter::once(&SAME_STYLE).chain(&MORE).chain(&ASIAN).map(|s| (s.key.into(), json!(o.switch(s)))).collect();
        json!({
            "align": o.align().map(align_word), "left": word(Field::Left), "right": word(Field::Right),
            "first": first.0.map(|k| format!("{k:?}")), "length": word(Field::Length),
            "before": word(Field::Before), "after": word(Field::After),
            "line": line.0.map(|k| format!("{k:?}")), "value": word(Field::Value),
            "rtl": o.rtl(), "switches": switches, "asian": o.asian, "more": o.more,
            "note": o.note(&units), "save": o.ready(&units), "patch": o.patch(),
        })
    }
}

fn key(app: &WordApp) -> (u64, u64, wordcraft_engine::Selection) {
    (app.session.document_id(), app.session.rev(), app.session.sel.clone())
}

fn has_asian_text(app: &WordApp) -> bool {
    let doc = &app.session.doc;
    let asian = |p: &wordcraft_doc::Paragraph| p.text.chars().any(wordcraft_engine::layout::para::is_east_asian);
    doc.para_paths(StoryRef::Body).iter().any(|at| doc.para(StoryRef::Body, at).is_some_and(asian))
}

fn same<T: PartialEq>(mut all: impl Iterator<Item = T>) -> Option<T> {
    let first = all.next()?;
    all.all(|x| x == first).then_some(first)
}

fn near(mut all: impl Iterator<Item = f32>) -> Option<f32> {
    let first = all.next()?;
    all.all(|x| (x - first).abs() <= SAME).then_some(first)
}

fn align_word(a: Align) -> &'static str {
    ALIGN.iter().find(|(x, _)| *x == a).map_or("Distribute", |(_, l)| l)
}

fn first_of(p: &ResolvedPara) -> (First, f32) {
    let v = p.indent_first;
    (
        if v > SAME {
            First::Indented
        } else if v < -SAME {
            First::Hanging
        } else {
            First::None
        },
        v.abs(),
    )
}

fn line_of(l: LineSpacing) -> (Line, f32) {
    match l {
        LineSpacing::AtLeast(v) => (Line::AtLeast, v),
        LineSpacing::Exactly(v) => (Line::Exactly, v),
        LineSpacing::Multiple(v) => {
            let known = [Line::Single, Line::Fifteen, Line::Half, Line::Double].into_iter().find(|k| (multiple(*k) - v).abs() <= NEAR);
            (known.unwrap_or(Line::Custom), v)
        }
    }
}

/// How many lines a choice stands for.
fn multiple(k: Line) -> f32 {
    match k {
        Line::Fifteen => 1.15,
        Line::Half => 1.5,
        Line::Double => 2.0,
        _ => 1.0,
    }
}

fn spacing((k, v): (Line, f32)) -> LineSpacing {
    match k {
        Line::AtLeast => LineSpacing::AtLeast(v),
        Line::Exactly => LineSpacing::Exactly(v),
        _ => LineSpacing::Multiple(v),
    }
}

fn same_spacing(a: LineSpacing, b: LineSpacing) -> bool {
    match (a, b) {
        (LineSpacing::Multiple(a), LineSpacing::Multiple(b)) => (a - b).abs() <= NEAR,
        (LineSpacing::AtLeast(a), LineSpacing::AtLeast(b)) | (LineSpacing::Exactly(a), LineSpacing::Exactly(b)) => (a - b).abs() <= SAME,
        _ => false,
    }
}

fn before(p: &ResolvedPara) -> Gap {
    if p.before_auto { Gap::Auto } else { Gap::Points(p.space_before) }
}

fn after(p: &ResolvedPara) -> Gap {
    if p.after_auto { Gap::Auto } else { Gap::Points(p.space_after) }
}

fn same_gap(a: Gap, b: Gap) -> bool {
    match (a, b) {
        (Gap::Auto, Gap::Auto) => true,
        (Gap::Points(a), Gap::Points(b)) => (a - b).abs() <= SAME,
        _ => false,
    }
}

impl Open {
    // ----- What the window shows; none where the paragraphs differ -----

    fn rtl_of(&self, p: &ResolvedPara) -> bool {
        self.chosen.rtl.unwrap_or(p.bidi)
    }

    fn rtl(&self) -> Option<bool> {
        same(self.now.iter().map(|p| self.rtl_of(p)))
    }

    /// A paragraph's indents as they are seen, in the direction that is chosen.
    fn sides(&self, p: &ResolvedPara) -> (f32, f32) {
        if self.rtl_of(p) { (p.indent_right, p.indent_left) } else { (p.indent_left, p.indent_right) }
    }

    fn align(&self) -> Option<Align> {
        self.chosen.align.or_else(|| same(self.now.iter().map(|p| p.align.visual(self.rtl_of(p)))))
    }

    fn first(&self) -> (Option<First>, Option<f32>) {
        match self.chosen.first {
            Some((k, v)) => (Some(k), Some(v)),
            None => {
                let kind = same(self.now.iter().map(|p| first_of(p).0));
                (kind, kind.and_then(|_| near(self.now.iter().map(|p| first_of(p).1))))
            }
        }
    }

    fn line(&self) -> (Option<Line>, Option<f32>) {
        match self.chosen.line {
            Some((k, v)) => (Some(k), Some(v)),
            None => {
                let kind = same(self.now.iter().map(|p| line_of(p.line_spacing).0));
                (kind, kind.and_then(|_| near(self.now.iter().map(|p| line_of(p.line_spacing).1))))
            }
        }
    }

    /// The room paragraph `p` needs at its start when its first line goes further out than now, where it has
    /// less and no indent is typed. Without it the line would stand in the margin.
    fn room(&self, p: &ResolvedPara) -> Option<f32> {
        let Some((First::Hanging, by)) = self.chosen.first else { return None };
        let typed = if self.rtl_of(p) { self.chosen.right } else { self.chosen.left };
        let further = p.indent_first > SAME - by;
        (further && typed.is_none() && p.indent_left < by - SAME).then_some(by)
    }

    /// A paragraph's indents, left and right, as Save makes them.
    fn new_sides(&self, p: &ResolvedPara) -> (f32, f32) {
        let (mut left, mut right) = self.sides(p);
        if let Some(by) = self.room(p) {
            *(if self.rtl_of(p) { &mut right } else { &mut left }) = by;
        }
        (self.chosen.left.unwrap_or(left), self.chosen.right.unwrap_or(right))
    }

    fn gap(&self, chosen: Option<Gap>, of: fn(&ResolvedPara) -> Gap) -> Option<Gap> {
        let first = chosen.or_else(|| self.now.first().map(of))?;
        (chosen.is_some() || self.now.iter().all(|p| same_gap(of(p), first))).then_some(first)
    }

    fn switch(&self, s: &Switch) -> Option<bool> {
        self.chosen.switches.get(s.key).copied().or_else(|| same(self.now.iter().map(s.get)))
    }

    /// What stands in a field: what is typed, else the present value; empty where the paragraphs differ.
    fn words(&self, f: Field, units: &Units) -> String {
        if let Some(t) = self.typed.get(&f) {
            return t.clone();
        }
        let length = |v: Option<f32>| v.map_or(String::new(), |v| units.show(v));
        let gap = |g: Option<Gap>| match g {
            None => String::new(),
            Some(Gap::Auto) => AUTO.into(),
            Some(Gap::Points(v)) => points(v, units),
        };
        match f {
            Field::Left => length(near(self.now.iter().map(|p| self.new_sides(p).0))),
            Field::Right => length(near(self.now.iter().map(|p| self.new_sides(p).1))),
            Field::Length => length(self.first().1),
            Field::Before => gap(self.gap(self.chosen.before, before)),
            Field::After => gap(self.gap(self.chosen.after, after)),
            Field::Value => match self.line() {
                (Some(Line::AtLeast | Line::Exactly), Some(v)) => points(v, units),
                (_, Some(v)) => number(v, units),
                _ => String::new(),
            },
        }
    }

    // ----- What Save does -----

    /// The parameters for the engine: what is chosen and isn't so already in every paragraph.
    fn patch(&self) -> Value {
        let (mut props, mut page) = (Map::new(), Map::new());
        let c = &self.chosen;
        let any = |differs: &dyn Fn(&ResolvedPara) -> bool| self.now.iter().any(differs);
        let mut put = |to_page: bool, k: &str, v: Value, on: bool| {
            if on {
                (if to_page { &mut page } else { &mut props }).insert(k.into(), v);
            }
        };
        if let Some(a) = c.align {
            put(true, "align", json!(a), any(&|p| p.align.visual(self.rtl_of(p)) != a));
        }
        if let Some(v) = self.now.iter().find_map(|p| self.room(p)) {
            put(true, "startAtLeast", json!(v), true);
        }
        if let Some(v) = c.left {
            put(true, "left", json!(v), any(&|p| (self.sides(p).0 - v).abs() > SAME));
        }
        if let Some(v) = c.right {
            put(true, "right", json!(v), any(&|p| (self.sides(p).1 - v).abs() > SAME));
        }
        if let Some((k, v)) = c.first {
            let v = match k {
                First::None => 0.0,
                First::Indented => v,
                First::Hanging => -v,
            };
            put(false, "indentFirst", json!(v), any(&|p| (p.indent_first - v).abs() > SAME));
        }
        for (gap, of, name) in [(c.before, before as fn(&ResolvedPara) -> Gap, "spaceBefore"), (c.after, after, "spaceAfter")] {
            let Some(gap) = gap else { continue };
            let on = any(&|p| !same_gap(of(p), gap));
            match gap {
                Gap::Auto => put(false, &format!("{name}Auto"), json!(true), on),
                Gap::Points(v) => put(false, name, json!(v), on),
            }
        }
        if let Some(l) = c.line.map(spacing) {
            put(false, "lineSpacing", json!(l), any(&|p| !same_spacing(p.line_spacing, l)));
        }
        if let Some(rtl) = c.rtl {
            put(false, "bidi", json!(rtl), any(&|p| p.bidi != rtl));
        }
        for s in std::iter::once(&SAME_STYLE).chain(&MORE).chain(&ASIAN) {
            if let Some(on) = c.switches.get(s.key) {
                put(false, s.key, json!(on), any(&|p| (s.get)(p) != *on));
            }
        }
        json!({ "props": props, "onPage": page })
    }

    fn changes(&self) -> bool {
        self.patch().as_object().is_some_and(|p| p.values().any(|v| v.as_object().is_some_and(|m| !m.is_empty())))
    }

    /// Something in the window would be lost by leaving it.
    fn unsaved(&self) -> bool {
        self.changes() || !self.typed.is_empty()
    }

    fn ready(&self, units: &Units) -> bool {
        !self.stale && self.bad(units).is_none() && self.changes()
    }

    /// The document or the selection isn't the one of the last look: whether what the window is about changed.
    fn read_again(&mut self, app: &WordApp) -> bool {
        self.key = key(app);
        let now = selected_on_page(&app.session);
        let changed = now != self.now;
        self.now = now;
        self.stale |= changed;
        changed
    }

    /// The paragraphs that need room, when another one would move with them although its first line stays:
    /// the engine moves every selected paragraph that starts before `startAtLeast`.
    fn apart(&self, app: &WordApp) -> Vec<(wordcraft_doc::Path, f32)> {
        let Some(by) = self.now.iter().find_map(|p| self.room(p)) else { return Vec::new() };
        if !self.now.iter().any(|p| self.room(p).is_none() && p.indent_left < by - SAME) {
            return Vec::new();
        }
        let paths = wordcraft_engine::cmd::selected_paths(&app.session);
        paths.into_iter().zip(&self.now).filter_map(|(at, p)| Some((at, self.room(p)?))).collect()
    }

    /// Save: whether the window closes.
    fn save(&mut self, app: &mut WordApp) -> bool {
        let what = self.patch();
        let mut params = what.clone();
        let each = self.apart(app);
        if !each.is_empty() {
            params["onPage"]["startAtLeast"] = Value::Null;
        }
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
        let (sel, column) = (app.session.sel.clone(), app.session.column.clone());
        for (path, by) in each {
            app.session.sel = wordcraft_engine::Selection::caret(wordcraft_doc::Pos { story: sel.focus.story, path, off: 0 });
            app.session.join_next_undo();
            if let Err(e) = app.run(COMMAND, json!({ "props": {}, "onPage": { "startAtLeast": by } })) {
                log::warn!("{COMMAND}: {e}");
            }
        }
        (app.session.sel, app.session.column) = (sel, column);
        // Repeat (F4) can do it again elsewhere, without this document's revision.
        app.session.last_command = Some((COMMAND.into(), what));
        true
    }

    // ----- What the person does -----

    fn act(&mut self, app: &mut WordApp, act: Act, units: &Units) {
        // Pressing Save leaves a field too: that is no choice made after a look at the changed document.
        self.stale &= matches!(act, Act::Left(_) | Act::More(_));
        match act {
            Act::Align(a) => self.chosen.align = Some(a),
            Act::First(k) => {
                self.typed.remove(&Field::Length);
                // The present length stays, also the other way round.
                let by = self.first().1.filter(|v| *v > SAME).unwrap_or(FIRST);
                self.chosen.first = Some((k, if k == First::None { 0.0 } else { by }));
            }
            Act::Line(k) => {
                self.typed.remove(&Field::Value);
                let old = self.line();
                let v = match (k, old) {
                    (Line::AtLeast | Line::Exactly, (Some(Line::AtLeast | Line::Exactly), Some(v))) => {
                        v.max(if k == Line::Exactly { 0.7 } else { 0.0 })
                    }
                    (Line::AtLeast | Line::Exactly, _) => (crate::shell::read_current(app).size as f32 * 1.2).max(LEAST_LINE),
                    (Line::Custom, (Some(Line::AtLeast | Line::Exactly) | None, _)) => 1.0,
                    (Line::Custom, (_, v)) => v.unwrap_or(1.0),
                    _ => multiple(k),
                };
                self.chosen.line = Some((k, v));
            }
            Act::Rtl(on) => self.chosen.rtl = Some(on),
            Act::Switch(key, on) => drop(self.chosen.switches.insert(key, on)),
            Act::Typed(f, words) => {
                self.set(f, &words, units);
                self.typed.insert(f, words);
                // An emptied field that said Mixed says so again.
                if self.typed.get(&f).is_some_and(|t| t.trim().is_empty()) {
                    let words = self.typed.remove(&f);
                    if !self.words(f, units).is_empty() {
                        self.typed.extend(words.map(|w| (f, w)));
                    }
                }
            }
            Act::Left(f) => {
                if self.typed.get(&f).is_some_and(|t| self.read(f, t, units).is_some()) {
                    self.typed.remove(&f);
                }
            }
            Act::More(open) => self.more = open,
        }
    }

    /// `words` as the length, space or number that field `f` asks for.
    fn read(&self, f: Field, words: &str, units: &Units) -> Option<f32> {
        let (least, most) = self.limits(f);
        match f {
            Field::Left | Field::Right | Field::Length => lengths::read(words, least, most, units.unit),
            Field::Before | Field::After if words.trim().eq_ignore_ascii_case(AUTO) => Some(f32::NAN),
            Field::Value if self.line().0 == Some(Line::Custom) => words.trim().replace(',', ".").parse().ok().filter(|v| (least..=most).contains(v)),
            Field::Before | Field::After | Field::Value => lengths::read(words, least, most, wordcraft_geom::Unit::Points),
        }
    }

    fn limits(&self, f: Field) -> (f32, f32) {
        match (f, self.line().0) {
            (Field::Left | Field::Right, _) => (-LONGEST, LONGEST),
            (Field::Value, Some(Line::Custom)) => (0.06, 132.0),
            (Field::Value, Some(Line::Exactly)) => (0.7, LONGEST),
            _ => (0.0, LONGEST),
        }
    }

    fn set(&mut self, f: Field, words: &str, units: &Units) {
        let v = self.read(f, words, units);
        let gap = v.map(|v| if v.is_nan() { Gap::Auto } else { Gap::Points(v) });
        match f {
            Field::Left => self.chosen.left = v,
            Field::Right => self.chosen.right = v,
            Field::Before => self.chosen.before = gap,
            Field::After => self.chosen.after = gap,
            Field::Length => {
                let kind = self.first().0;
                self.chosen.first = None;
                // A kind that was chosen stays chosen, with the length it has now.
                let by = v.or_else(|| self.first().1.filter(|v| *v > SAME)).unwrap_or(FIRST);
                if v.is_some() || self.first().0 != kind {
                    self.chosen.first = kind.map(|k| (k, by));
                }
            }
            Field::Value => {
                let kind = self.line().0;
                let old = self.chosen.line.take();
                if let Some(v) = v {
                    self.chosen.line = kind.map(|k| (k, v));
                } else if self.line().0 != kind {
                    self.chosen.line = old;
                }
            }
        }
    }

    /// What to type instead, when a field can't be read.
    fn bad(&self, units: &Units) -> Option<String> {
        let (f, _) = self.typed.iter().find(|(f, t)| self.read(**f, t, units).is_none())?;
        let (least, most) = self.limits(*f);
        let what = match f {
            Field::Value if self.line().0 == Some(Line::Custom) => {
                return Some(format!("Type a number of lines between {} and {}.", number(least, units), number(most, units)));
            }
            Field::Value => "line spacing",
            Field::Left | Field::Right => "an indent",
            Field::Length => "a length",
            Field::Before | Field::After => "a space",
        };
        let show = |v: f32| match f {
            Field::Left | Field::Right | Field::Length => units.show(v),
            _ => points(v, units),
        };
        Some(format!("Type {what} between {} and {}.", show(least), show(most)))
    }

    fn note(&self, units: &Units) -> Option<String> {
        if self.stale { Some(CHANGED.into()) } else { self.bad(units) }
    }

    // ----- Drawing -----

    fn body(&self, ui: &mut Ui, look: &Look, units: &Units, acts: &mut Vec<Act>) {
        ui.spacing_mut().item_spacing = vec2(space::M, 0.0);
        let room = (ui.ctx().content_rect().height() - REST).max(80.0);
        ui::dialog_scroll(ui, ui::window_scroll("paragraph", room), |ui| {
            let word = self.align().map_or(ui::MIXED, align_word);
            choice(ui, look, "Alignment", ui.available_width(), "align", word, &ALIGN, self.align(), |a| acts.push(Act::Align(a)));
            ui.add_space(space::L);
            ui::group_heading(ui, look, "Indentation", "");
            self.indents(ui, look, units, acts);
            ui.add_space(space::L);
            ui::group_heading(ui, look, "Spacing", "");
            self.spaces(ui, look, units, acts);
            ui.add_space(space::S);
            self.switch_line(ui, look, &SAME_STYLE, acts);
            self.note_line(ui, look, units);
            self.more(ui, look, acts);
        });
    }

    fn indents(&self, ui: &mut Ui, look: &Look, units: &Units, acts: &mut Vec<Act>) {
        let each = quarter(ui);
        let (first, _) = self.first();
        // On facing pages the left indent of one page is the right one of the next.
        let swap = self.switch(&MIRROR) == Some(true);
        ui.horizontal_top(|ui| {
            for (f, name) in [(Field::Left, if swap { "Inside" } else { "Left" }), (Field::Right, if swap { "Outside" } else { "Right" })] {
                self.field(ui, look, units, f, name, each, true, acts);
            }
            let word = word_of(&FIRSTS, first);
            choice(ui, look, "First line", each, "first", word, &FIRSTS, first, |k| acts.push(Act::First(k)));
            self.field(ui, look, units, Field::Length, "Length", each, first.is_some_and(|k| k != First::None), acts);
        });
    }

    fn spaces(&self, ui: &mut Ui, look: &Look, units: &Units, acts: &mut Vec<Act>) {
        let each = quarter(ui);
        let (line, _) = self.line();
        ui.horizontal_top(|ui| {
            self.field(ui, look, units, Field::Before, "Before", each, true, acts);
            self.field(ui, look, units, Field::After, "After", each, true, acts);
            choice(ui, look, "Line spacing", each, "line", word_of(&LINES, line), &LINES, line, |k| acts.push(Act::Line(k)));
            if matches!(line, Some(Line::Custom | Line::AtLeast | Line::Exactly)) {
                self.field(ui, look, units, Field::Value, "Value", each, true, acts);
            }
        });
    }

    #[allow(clippy::too_many_arguments, reason = "a field is all of these")]
    fn field(&self, ui: &mut Ui, look: &Look, units: &Units, f: Field, name: &str, width: f32, on: bool, acts: &mut Vec<Act>) {
        named_field(ui, look, name, width, on, |ui, _| {
            let wrong = self.typed.get(&f).is_some_and(|t| self.read(f, t, units).is_none());
            let id = format!("{f:?}").to_lowercase();
            let out = ui::length_field(ui, look, &format!("paragraph_{id}"), name, &self.words(f, units), wrong);
            target(ui.ctx(), &format!("paragraph:{id}"), out.rect);
            acts.extend(out.typed.map(|t| Act::Typed(f, t)));
            if out.left {
                acts.push(Act::Left(f));
            }
        });
    }

    fn switch_line(&self, ui: &mut Ui, look: &Look, s: &Switch, acts: &mut Vec<Act>) {
        let (to, rect) = ui::switch_field(ui, look, s.name, self.switch(s));
        target(ui.ctx(), &format!("paragraph:{}", s.key), rect);
        acts.extend(to.map(|on| Act::Switch(s.key, on)));
    }

    /// Its room is always kept, so nothing under it moves.
    fn note_line(&self, ui: &mut Ui, look: &Look, units: &Units) {
        ui.add_space(space::S);
        let width = ui.available_width();
        ui.allocate_ui_with_layout(vec2(width, NOTE_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_size(vec2(width, NOTE_HEIGHT));
            if let Some(words) = self.note(units) {
                let r = ui.label(RichText::new(words).size(text::LIST_META).color(look.text));
                target(ui.ctx(), "paragraph:note", r.rect);
            }
        });
    }

    fn more(&self, ui: &mut Ui, look: &Look, acts: &mut Vec<Act>) {
        let mut open = self.more;
        let r = ui::fold_row(ui, look, "More", "", &mut open);
        target(ui.ctx(), "paragraph:more", r.rect);
        if open != self.more {
            acts.push(Act::More(open));
        }
        if !self.more {
            return;
        }
        ui.add_space(space::S);
        for s in &MORE {
            self.switch_line(ui, look, s, acts);
        }
        ui.add_space(space::M);
        let ways = [(false, "Left to right"), (true, "Right to left")];
        choice(ui, look, "Direction", ui.available_width(), "direction", word_of(&ways, self.rtl()), &ways, self.rtl(), |on| acts.push(Act::Rtl(on)));
        if self.asian {
            ui.add_space(space::L);
            ui::group_heading(ui, look, "East Asian text", "");
            for s in &ASIAN {
                self.switch_line(ui, look, s, acts);
            }
        }
        ui.add_space(space::XS);
    }
}

/// The width of one of four fields side by side.
fn quarter(ui: &Ui) -> f32 {
    (ui.available_width() - 3.0 * space::M) / 4.0
}

fn points(v: f32, units: &Units) -> String {
    wordcraft_geom::Unit::Points.format_with(v, units.decimal)
}

fn number(v: f32, units: &Units) -> String {
    wordcraft_geom::Unit::Points.number(v, units.decimal)
}

fn word_of<T: PartialEq>(all: &[(T, &'static str)], now: Option<T>) -> &'static str {
    all.iter().find(|(k, _)| now.as_ref() == Some(k)).map_or(ui::MIXED, |(_, l)| l)
}

/// A choice with its name over it; `pick` gets another one than there is.
#[allow(clippy::too_many_arguments, reason = "a field is all of these")]
fn choice<T: Copy + PartialEq + std::fmt::Debug>(
    ui: &mut Ui,
    look: &Look,
    name: &str,
    width: f32,
    id: &str,
    word: &str,
    all: &[(T, &'static str)],
    now: Option<T>,
    mut pick: impl FnMut(T),
) {
    named_field(ui, look, name, width, true, |ui, width| {
        let rows: Vec<_> = all.iter().map(|(k, l)| (*l, now == Some(*k))).collect();
        let out = ui::choice_field(ui, look, name, width, word, &rows);
        target(ui.ctx(), &format!("paragraph:{id}"), out.rect);
        for ((k, _), rect) in all.iter().zip(&out.rows) {
            target(ui.ctx(), &format!("paragraph:{id}:{k:?}"), *rect);
        }
        if let Some((k, _)) = out.picked.and_then(|i| all.get(i)).filter(|(k, _)| now != Some(*k)) {
            pick(*k);
        }
    });
}
