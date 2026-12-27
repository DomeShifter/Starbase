//! Card 568: the panel Styles: which of the title and headings look different from their style, in plain
//! words, and Make it match. What counts as different is in `style_match.rs`.
//!
//! What is on the screen is what is changed: the document must still be the one that was counted, and each
//! heading is read again at the press. Otherwise nothing happens and the counting starts again.

use egui::{Align as Side, Color32, Layout, RichText, Ui, vec2};
use serde_json::{Value, json};
use starbase_design::current::{house, radius, size, space, text};
use starbase_design::ui::{self, Look};
use wordcraft_doc::props::LineSpacing;
use wordcraft_doc::resolve::ResolvedChar;
use wordcraft_doc::{Align, Pos, Rgb, StoryRef, TextColor};
use wordcraft_ui_egui::WordApp;

use crate::spelling_panel::{budget, now_ms};
use crate::style_match::{Counter, Found, HEADINGS, Judge, Judged, Prop, Reason, What, make_match};

pub const ID: &str = "docs-styles";
/// The menu row's command.
pub const COMMAND: &str = "stardocs.styles";
/// So long after the last key in the page it counts again (seconds).
const PAUSE: f64 = 0.5;
/// Of each frame, so much goes to counting (milliseconds).
const COUNT_MS: f64 = 6.0;
pub const SUGGESTING: &str = "Switch to Editing to make headings match";
const PROTECTED: &str = "This document is protected, so its headings can't be changed here";

fn wish() -> egui::Id {
    egui::Id::unique("stardocs_styles_wish")
}

/// Opens the panel at the next frame. Two of the menus with its row have no [`crate::shell::Shell`] at hand.
pub fn ask(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(wish(), true));
    ctx.request_repaint();
}

pub fn take_ask(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.remove_temp::<bool>(wish())).unwrap_or(false)
}

/// Which text was counted: the document, its revision, and how often its whole body was replaced.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stamp {
    document: u64,
    body: u64,
    rev: u64,
}

impl Stamp {
    fn of(app: &WordApp) -> Stamp {
        let s = &app.session;
        Stamp { document: s.document_id(), body: s.ime_body_epoch(), rev: s.rev() }
    }
}

struct Counted {
    at: Stamp,
    found: Found,
    /// The look of each style in words.
    looks: Vec<String>,
}

/// What was pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Show(usize),
    Match(usize),
    All,
}

#[derive(Default)]
pub struct StylesPanel {
    open: bool,
    counted: Option<Counted>,
    counter: Option<(Stamp, Counter)>,
    /// The last revision seen, and when it came.
    edited: (u64, f64),
    /// Counts at once, without waiting for a pause in the typing.
    now: bool,
    /// The longest part of a frame that counting took, and the frames it took, for the test hook.
    counting: (f64, usize),
    side: (f32, bool),
}

impl StylesPanel {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn show(&mut self) {
        if !self.open {
            *self = StylesPanel { open: true, ..Default::default() };
        }
    }

    pub fn close(&mut self) {
        *self = StylesPanel::default();
    }

    /// Keeps the list up with the document. The old one stays until the new one is ready, unless it is
    /// another document or its text was replaced.
    fn follow(&mut self, app: &WordApp, ctx: &egui::Context) {
        let (at, time) = (Stamp::of(app), ctx.input(|i| i.time));
        if self.edited.0 != at.rev {
            self.edited = (at.rev, time);
        }
        if self.counted.as_ref().is_some_and(|c| (c.at.document, c.at.body) != (at.document, at.body)) {
            self.counted = None;
        }
        if self.counted.as_ref().is_some_and(|c| c.at == at) {
            self.counter = None;
            return;
        }
        if self.counter.as_ref().is_none_or(|(of, _)| *of != at) {
            let wait = self.edited.1 + PAUSE - time;
            if self.counted.is_some() && !self.now && wait > 0.0 {
                self.counter = None;
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
                return;
            }
            self.counter = Some((at, Counter::new(&app.session.doc)));
            self.counting = (0.0, 0);
        }
        let from = now_ms();
        let found = self.counter.as_mut().and_then(|(_, c)| c.step(&app.session.doc, &mut budget(COUNT_MS)));
        if let Some(found) = found {
            let judge = Judge::new(&app.session.doc);
            let looks = (0..HEADINGS.len()).map(|i| judge.style_look(i).map(|l| look_words(&l)).unwrap_or_default()).collect();
            self.counted = Some(Counted { at, found, looks });
            (self.counter, self.now) = (None, false);
        } else {
            ctx.request_repaint();
        }
        self.counting = (self.counting.0.max(now_ms() - from), self.counting.1 + 1);
    }

    fn act(&mut self, app: &mut WordApp, act: Act, may: bool) {
        // Ctrl+Z works at once.
        app.canvas.want_focus = true;
        let Some(c) = &self.counted else { return };
        let same_text = c.at == Stamp::of(app);
        let rows = &c.found.rows;
        let done = match act {
            Act::Show(i) => rows.get(i).is_some_and(|r| {
                // Showing changes nothing: after some typing elsewhere the same heading in the same place will do.
                let there = same_text || Judge::new(&app.session.doc).at(&r.path).is_some_and(|j| j.text == r.text && j.style == r.style);
                there && show(app, r)
            }),
            _ if !may || !same_text => false,
            Act::Match(i) => rows.get(i).is_some_and(|r| change(app, std::slice::from_ref(r))),
            Act::All => change(app, &matchable(rows)),
        };
        // Another heading's place by now, or its new look: the list is made again at once.
        if !done || !matches!(act, Act::Show(_)) {
            self.now = true;
        }
    }

    /// The panel, in the place of Comments. `refused`: why this person can't change the document.
    pub fn ui(&mut self, app: &mut WordApp, ui: &mut Ui, refused: Option<&str>) {
        if !self.open {
            return;
        }
        let ctx = ui.ctx().clone();
        crate::shell::restore_side(&ctx, ID);
        self.follow(app, &ctx);
        let area = ui.available_rect_before_wrap();
        let room = ui::side_room(&ctx, ID, area.width(), true);
        if room > 0.0 {
            egui::Panel::right("stardocs_styles_room").exact_size(room).frame(egui::Frame::NONE).show_separator_line(false).show(ui, |_| ());
        }
        let (look, mut open, mut act) = (Look::pick(crate::theme::is_dark()), true, None);
        let why = why_grey(app).filter(|_| refused.is_none());
        let (units, decimal) = (app.session.units(), app.session.region().decimal());
        let length = |pt: f32| units.format_with(pt, decimal);
        let names = |id: &str| app.session.doc.styles.get(id).map_or_else(|| id.to_string(), |s| s.name.clone());
        let draw = Draw { look, counted: self.counted.as_ref(), refused, why, length: &length, names: &names };
        let out = ui::side_panel_on_top(&ctx, look, ID, "Styles", area, &mut open, |ui| draw.body(ui, &mut act));
        self.side = (out.width, out.pushed);
        crate::shell::target(&ctx, "styles:panel", out.rect);
        if let Some(c) = &out.close {
            crate::shell::target(&ctx, "styles:close", c.rect);
        }
        if out.changed {
            crate::shell::save_side(&ctx, ID);
        }
        if let Some(act) = act {
            self.act(app, act, refused.is_none() && why.is_none());
            ctx.request_repaint();
        }
        if !open {
            self.close();
            app.canvas.want_focus = true;
        }
    }

    /// What the test hook and the tests see.
    pub fn state(&self, app: &WordApp) -> Value {
        if !self.open {
            return json!({"open": false});
        }
        let length = |pt: f32| app.session.units().format_with(pt, app.session.region().decimal());
        let list = self.counted.as_ref().map(|c| {
            json!({
                "summary": summary(&c.found),
                "fresh": c.at == Stamp::of(app),
                "used": c.found.used,
                "rows": c.found.rows.iter().map(|r| json!({"style": HEADINGS.get(r.style).map(|h| h.1), "text": r.text, "why": reasons(&r.reasons, &length),
                    "waiting": r.waiting})).collect::<Vec<_>>(),
            })
        });
        json!({"open": true, "list": list, "countMs": self.counting.0, "countFrames": self.counting.1, "width": self.side.0, "pushed": self.side.1})
    }
}

/// Those of `rows` that Make all is for.
fn matchable(rows: &[Judged]) -> Vec<Judged> {
    rows.iter().filter(|r| !r.waiting).cloned().collect()
}

/// The cursor behind the heading, with nothing selected, so that a letter typed next doesn't replace it.
fn show(app: &mut WordApp, row: &Judged) -> bool {
    let Some(off) = app.session.doc.para(StoryRef::Body, &row.path).map(wordcraft_doc::Paragraph::len) else { return false };
    let pos = Pos { story: StoryRef::Body, path: row.path.clone(), off };
    let shown = app.run("caret.set", json!({ "pos": pos })).is_ok();
    app.canvas.scroll_to_caret = true;
    shown
}

/// Why the headings can't be changed by somebody who may edit.
fn why_grey(app: &WordApp) -> Option<&'static str> {
    let settings = &app.session.doc.settings;
    if settings.protection.is_some() || settings.protect_formatting { Some(PROTECTED) } else { settings.track_changes.then_some(SUGGESTING) }
}

/// This goes past the engine's commands, and so past their own refusals.
fn locked(app: &WordApp) -> bool {
    app.session.view.viewing || app.session.view.commenting || why_grey(app).is_some()
}

/// All of `rows`, as one undo step, or nothing.
pub fn change(app: &mut WordApp, rows: &[Judged]) -> bool {
    if locked(app) {
        return false;
    }
    let s = &mut app.session;
    let mut doc = s.doc.clone();
    if !make_match(&mut doc, rows) {
        return false;
    }
    s.checkpoint("Make headings match their style");
    s.doc = doc;
    s.touch();
    true
}

struct Draw<'a> {
    look: &'a Look,
    counted: Option<&'a Counted>,
    refused: Option<&'a str>,
    /// Why Make it match is grey for somebody who may edit.
    why: Option<&'a str>,
    length: &'a dyn Fn(f32) -> String,
    names: &'a dyn Fn(&str) -> String,
}

impl Draw<'_> {
    fn body(&self, ui: &mut Ui, act: &mut Option<Act>) {
        if let Some(words) = self.refused.or(self.why) {
            self.notice(ui, words);
            ui.add_space(space::S);
        }
        let Some(c) = self.counted else {
            self.dim(ui, "Looking through the document…");
            return;
        };
        if c.found.headings() == 0 {
            ui::empty_state(ui, self.look, "No headings yet", "Give a line the style Title or Heading, and it shows here.", None);
            return;
        }
        let rows = &c.found.rows;
        let many = rows.iter().filter(|r| !r.waiting).count();
        if many < 2 || self.refused.is_some() {
            self.list(ui, c, act);
            return;
        }
        ui::with_pinned_footer(
            ui,
            act,
            |ui, act| self.list(ui, c, act),
            |ui, act| {
                ui.separator();
                ui.add_space(space::S);
                let label = match many {
                    n if n < rows.len() => format!("Make {n} match"),
                    2 => "Make both match".into(),
                    n => format!("Make all {n} match"),
                };
                let wide = vec2(ui.available_width(), 0.0);
                self.pressed(ui, ui::primary_button(self.look, &label).min_size(wide), "styles:all", self.why, Act::All, act);
            },
        );
    }

    /// A button that does one thing for one press: the second click of a double click would be for the row
    /// that has moved up under the pointer.
    fn pressed(&self, ui: &mut Ui, pill: ui::Pill, name: &str, off: Option<&str>, does: Act, act: &mut Option<Act>) {
        let mut r = ui.add_enabled(off.is_none(), pill);
        if let Some(why) = off {
            r = r.on_disabled_hover_text(why);
        }
        crate::shell::target(ui.ctx(), name, r.rect);
        if r.clicked() && !r.double_clicked() && !r.triple_clicked() {
            *act = Some(does);
        }
    }

    fn words(&self, ui: &mut Ui, words: RichText) {
        ui.add(egui::Label::new(words).wrap().selectable(false));
    }

    fn dim(&self, ui: &mut Ui, words: &str) {
        self.words(ui, RichText::new(words).size(text::NOTE).color(self.look.dim));
    }

    fn bold(&self, ui: &Ui, words: &str, colour: Color32) -> RichText {
        RichText::new(words).font(starbase_design::header::bold(ui.ctx(), text::BODY)).color(colour)
    }

    fn notice(&self, ui: &mut Ui, words: &str) {
        egui::Frame::new().fill(self.look.hover).corner_radius(radius::PANEL).inner_margin(space::M).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let icon = match words {
                    SUGGESTING => "rate_review",
                    PROTECTED => "info",
                    _ => "visibility",
                };
                if let Some(icon) = crate::icons::icon(icon) {
                    ui.add(icon.tint(self.look.dim));
                }
                self.words(ui, RichText::new(words).size(text::LIST_META).color(self.look.text));
            });
        });
    }

    fn list(&self, ui: &mut Ui, c: &Counted, act: &mut Option<Act>) {
        let dark = crate::theme::is_dark();
        let green = crate::theme::rgb(if dark { house::GREEN_ON_DARK } else { house::GREEN });
        let warn = ui::warning_colour(dark);
        let f = &c.found;
        let line = self.bold(ui, &summary(f), if f.rows.is_empty() { green } else { warn });
        self.words(ui, line);
        ui.add_space(space::S);
        ui.spacing_mut().scroll = ui::scroll_style();
        egui::ScrollArea::vertical().id_salt("styles").auto_shrink([false, false]).show(ui, |ui| {
            let used = |i: usize| f.used.get(i).copied().unwrap_or(0);
            let off = |i: usize| f.rows.iter().filter(|r| r.style == i).count();
            let (odd, fine): (Vec<usize>, Vec<usize>) = (0..HEADINGS.len()).filter(|i| used(*i) > 0).partition(|i| off(*i) > 0);
            for (i, (_, name)) in odd.iter().filter_map(|i| Some((*i, HEADINGS.get(*i)?))) {
                ui.separator();
                ui.add_space(space::S);
                ui.horizontal(|ui| {
                    let name = self.bold(ui, name, self.look.text);
                    self.words(ui, name);
                    ui.with_layout(Layout::right_to_left(Side::Center), |ui| {
                        let count = self.bold(ui, &format!("{} of {}", off(i), used(i)), warn);
                        self.words(ui, count);
                    });
                });
                self.dim(ui, c.looks.get(i).map_or("", String::as_str));
                ui.add_space(space::M);
                for (n, row) in f.rows.iter().enumerate().filter(|(_, r)| r.style == i) {
                    self.row(ui, n, row, act);
                }
            }
            for (i, (_, name)) in fine.iter().filter_map(|i| Some((*i, HEADINGS.get(*i)?))) {
                ui.separator();
                ui.add_space(space::S);
                ui.horizontal_top(|ui| {
                    if let Some(tick) = crate::icons::icon("check") {
                        ui.add(tick.tint(green));
                    }
                    ui.vertical(|ui| {
                        self.words(ui, RichText::new(*name).size(text::BODY).color(self.look.text));
                        let times = if used(i) == 1 { "used once".to_string() } else { format!("used {} times", used(i)) };
                        self.dim(ui, &format!("{} · {times}", c.looks.get(i).map_or("", String::as_str)));
                    });
                });
                ui.add_space(space::S);
            }
        });
    }

    fn row(&self, ui: &mut Ui, n: usize, row: &Judged, act: &mut Option<Act>) {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let mut job =
            egui::text::LayoutJob::simple(row.text.clone(), egui::FontId::new(text::BODY, font.family), self.look.text, ui.available_width());
        job.wrap.max_rows = 2;
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let cut = galley.elided;
        let r = ui.add(egui::Label::new(galley).selectable(false));
        if cut {
            r.on_hover_text(&row.text);
        }
        self.dim(ui, &reasons(&row.reasons, self.length));
        if !row.text_styles.is_empty() {
            let names: Vec<String> = row.text_styles.iter().map(|s| (self.names)(s)).collect();
            self.dim(ui, &format!("Text style: {}", names.join(", ")));
        }
        if row.waiting {
            self.dim(ui, "A formatting change is suggested here");
        }
        ui.add_space(space::XS);
        let small = |pill: ui::Pill| pill.min_size(egui::Vec2::ZERO).exact_height(size::ROW_HEIGHT);
        let (place, _) = ui.allocate_exact_size(vec2(ui.available_width(), size::ROW_HEIGHT), egui::Sense::hover());
        // "Show" has no line round it: its word stands where the lines above start. A place of its own, so that
        // the next heading doesn't move along.
        let place = place.with_min_x(place.left() - space::L);
        let line = &mut ui.new_child(egui::UiBuilder::new().id_salt(("styles", n)).max_rect(place).layout(Layout::left_to_right(Side::Center)));
        self.pressed(line, small(ui::text_button(self.look, "Show")), &format!("styles:show{n}"), None, Act::Show(n), act);
        if self.refused.is_none() && !row.waiting {
            let pill = small(ui::secondary_button(self.look, "Make it match"));
            self.pressed(line, pill, &format!("styles:match{n}"), self.why, Act::Match(n), act);
        }
        ui.add_space(space::M);
    }
}

fn summary(f: &Found) -> String {
    match (f.rows.len(), f.headings()) {
        (0, 1) => "The heading looks like its style".into(),
        (0, all) => format!("All {all} look like their style"),
        (1, all) => format!("1 of {all} looks different from its style"),
        (n, all) => format!("{n} of {all} look different from their style"),
    }
}

/// What the bar says after "Save as my default styles".
pub fn saved_words(f: &Found) -> (String, bool) {
    match f.rows.len() {
        0 => ("Saved as your default styles.".into(), false),
        1 => ("Saved. 1 heading changed by hand was not used.".into(), true),
        n => (format!("Saved. {n} headings changed by hand were not used."), true),
    }
}

/// The nearest of these is a colour's name.
const COLOURS: &[(&str, u32)] = &[
    ("Black", 0x000000),
    ("White", 0xFFFFFF),
    ("Dark grey", 0x434343),
    ("Dark grey", 0x595959),
    ("Grey", 0x808080),
    ("Grey", 0xA5A5A5),
    ("Light grey", 0xD9D9D9),
    ("Dark blue", 0x1F3864),
    ("Dark blue", 0x0F4761),
    ("Dark blue", 0x000080),
    ("Blue", 0x2F5496),
    ("Blue", 0x4472C4),
    ("Blue", 0x0000FF),
    ("Light blue", 0x5B9BD5),
    ("Light blue", 0x4A86E8),
    ("Light blue", 0x9FC5E8),
    ("Teal", 0x156082),
    ("Turquoise", 0x2AA198),
    ("Turquoise", 0x00FFFF),
    ("Green", 0x4EA72E),
    ("Green", 0x00B050),
    ("Green", 0x00FF00),
    ("Dark green", 0x196B24),
    ("Orange", 0xE97132),
    ("Orange", 0xFF9900),
    ("Gold", 0xFFC000),
    ("Yellow", 0xFFFF00),
    ("Dark red", 0x980000),
    ("Red", 0xC00000),
    ("Red", 0xFF0000),
    ("Pink", 0xE91E63),
    ("Pink", 0xFF00FF),
    ("Purple", 0x7030A0),
    ("Purple", 0x9900FF),
    ("Purple", 0xA02B93),
    ("Brown", 0x843C0C),
];

fn colour_name(c: &TextColor) -> &'static str {
    let Rgb(r, g, b) = match c {
        TextColor::Auto => Rgb(0, 0, 0),
        TextColor::Rgb(c) => *c,
    };
    let far = |to: u32| {
        let [_, x, y, z] = to.to_be_bytes();
        [(r, x), (g, y), (b, z)].iter().map(|(a, b)| (i32::from(*a) - i32::from(*b)).pow(2)).sum::<i32>()
    };
    COLOURS.iter().min_by_key(|(_, to)| far(*to)).map_or("Another colour", |(name, _)| name)
}

/// "Calibri 16, bold, dark blue".
fn look_words(l: &ResolvedChar) -> String {
    let mut out = format!("{} {}", l.font, number(l.size));
    let colour = colour_name(&l.color).to_lowercase();
    for (on, word) in [
        (l.bold, "bold"),
        (l.italic, "italic"),
        (l.underline != wordcraft_doc::props::Underline::None, "underlined"),
        (l.caps || l.small_caps, "capitals"),
        (colour != "black", colour.as_str()),
    ] {
        if on {
            out.push_str(", ");
            out.push_str(word);
        }
    }
    out
}

/// At most two decimals, none when they are nought.
fn number(v: f32) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// "16 and 20", "Arial, Calibri and Roboto".
fn joined(all: &[String]) -> String {
    match all {
        [a, b] => format!("{a} and {b}"),
        [head @ .., last] if !head.is_empty() => format!("{} and {last}", head.join(", ")),
        _ => all.concat(),
    }
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_lowercase().chain(c).collect()).unwrap_or_default()
}

/// The differences in one line: "Size 20, not bold, red".
pub fn reasons(all: &[Reason], length: &dyn Fn(f32) -> String) -> String {
    let words: Vec<String> =
        all.iter().enumerate().map(|(i, r)| if i == 0 { one_reason(r, length) } else { lower_first(&one_reason(r, length)) }).collect();
    words.join(", ")
}

fn one_reason(r: &Reason, length: &dyn Fn(f32) -> String) -> String {
    match &r.what {
        What::Fonts(f) if f.len() == 1 => format!("Font {}", f.concat()),
        What::Fonts(f) => format!("Mixed fonts: {}", joined(f)),
        What::Sizes(s) => {
            let s: Vec<String> = s.iter().map(|v| number(*v)).collect();
            if s.len() == 1 { format!("Size {}", s.concat()) } else { format!("Mixed sizes: {}", joined(&s)) }
        }
        What::Switch { on, all } => {
            let word = thing(r.prop);
            let word = if *on { word.to_string() } else { format!("Not {}", lower_first(word)) };
            if *all { word } else { format!("Partly {}", lower_first(&word)) }
        }
        What::Another => format!("Another {}", another(r.prop)),
        What::Colours { now, style, all } => {
            let name = match now.as_slice() {
                [one] if colour_name(one) == colour_name(style) => format!("Another {}", lower_first(colour_name(one))),
                [one] => colour_name(one).to_string(),
                _ => "Mixed colours".into(),
            };
            if *all || now.len() > 1 { name } else { format!("Partly {}", lower_first(&name)) }
        }
        What::Align(a) => match a {
            Align::Left => "Aligned left",
            Align::Center => "Centred",
            Align::Right => "Aligned right",
            Align::Justify | Align::Distribute => "Justified",
        }
        .into(),
        What::Points(v) => points(r.prop, *v, length),
        What::Lines(l) => match l {
            LineSpacing::Multiple(m) if (m - 1.0).abs() < 0.005 => "Single line spacing".into(),
            LineSpacing::Multiple(m) if (m - 2.0).abs() < 0.005 => "Double line spacing".into(),
            LineSpacing::Multiple(m) => format!("{} line spacing", number(*m)),
            LineSpacing::AtLeast(v) => format!("Line spacing at least {} pt", number(*v)),
            LineSpacing::Exactly(v) => format!("Line spacing exactly {} pt", number(*v)),
        },
    }
}

fn thing(p: Prop) -> &'static str {
    match p {
        Prop::Bold => "Bold",
        Prop::Italic => "Italic",
        Prop::Underline => "Underlined",
        Prop::Strike => "Struck through",
        Prop::Capitals => "In capitals",
        Prop::Highlight => "Highlighted",
        Prop::Background => "On a background",
        Prop::Border => "In a border",
        _ => "Different",
    }
}

fn another(p: Prop) -> &'static str {
    match p {
        Prop::Underline => "underline",
        Prop::Capitals => "kind of capitals",
        Prop::Highlight => "highlight colour",
        Prop::Background => "background",
        Prop::Border => "border",
        _ => "look",
    }
}

fn points(p: Prop, v: f32, length: &dyn Fn(f32) -> String) -> String {
    let none = v.abs() < 0.05;
    match p {
        Prop::IndentLeft if none => "Not indented".into(),
        Prop::IndentLeft => format!("Indented {}", length(v)),
        Prop::IndentRight if none => "Not indented on the right".into(),
        Prop::IndentRight => format!("Indented {} on the right", length(v)),
        Prop::IndentFirst if none => "First line not indented".into(),
        Prop::IndentFirst if v < 0.0 => format!("Hanging indent {}", length(-v)),
        Prop::IndentFirst => format!("First line indented {}", length(v)),
        Prop::SpaceBefore if none => "No space before".into(),
        Prop::SpaceBefore => format!("Space before {} pt", number(v)),
        _ if none => "No space after".into(),
        _ => format!("Space after {} pt", number(v)),
    }
}
