//! The help box under the cell while a formula is typed (card 642). Line 1: the function the caret
//! is in, with the part being typed in bold. Line 2: the answer so far or, while there is none,
//! what that part means. The arrow, or F1, opens what the function does, an example and all its
//! parts. The layer's own hint is off (`UiState::function_hint`, upstream.md row 0157).

use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Color32, Context, FontId, Galley, Id, Pos2, Rect, Sense, Vec2, pos2, vec2};
use gridcraft_engine::formula::FormulaLocale;
use gridcraft_ui_egui::SheetApp;
use gridcraft_ui_egui::editor::EditState;
use gridcraft_ui_egui::formula_bar::{BarLayout, function_description, function_signature};

use crate::calcpreview::{Asked, CalcPreview, Found};
use crate::house;
use crate::theme;

mod help;
pub mod scan;

use help::Help;
use scan::Signature;

const SIZE: f32 = 12.5;
const LINE: f32 = 18.0;
const PAD: f32 = 10.0;
/// Above the first line and below the last.
const PAD_Y: f32 = 5.0;
/// Between the cell and the box.
const GAP: f32 = 4.0;
/// The arrow's button.
const ARROW: f32 = 20.0;
/// The widest the box gets, and the least width once it is open.
const WIDEST: f32 = 430.0;
const OPEN_LEAST: f32 = 300.0;
/// Between the names of the parts and what they mean.
const COLUMN: f32 = 14.0;

/// The box and what it needs from one frame to the next.
#[derive(Default)]
pub struct FormulaBox {
    calc: CalcPreview,
    /// Where the box was last drawn, and whether its arrow was there.
    last: Option<(Rect, bool)>,
    /// What egui did about clicks outside a text field, while we change it for a frame.
    shielded: Option<egui::SurrenderFocusOn>,
    /// Whether the page keeps F1 from the browser at the moment.
    f1_ours: bool,
}

/// What the box says.
struct Said {
    call: Option<Called>,
    label: String,
    value: Option<String>,
}

/// The function the caret is in.
struct Called {
    signature: Signature,
    /// The language the formula is typed in: how the function is spelled and its parts are parted.
    locale: FormulaLocale,
    /// Which of its parts is being typed.
    now: Option<usize>,
    help: Option<&'static Help>,
    one_line: String,
}

impl FormulaBox {
    /// Just before the formula bar and the grid: a click on the box leaves the keyboard with the
    /// formula, and F1 is the arrow's key.
    pub fn before(&mut self, ctx: &Context) {
        let Some((rect, arrow)) = self.last else { return };
        // egui takes the keyboard from a text field at any click beside it. A tap brings its place
        // along with the click, so look at the events too.
        let on_it = ctx.input(|i| {
            let at = |p: Pos2| rect.contains(p);
            i.pointer.interact_pos().is_some_and(at)
                || i.pointer.press_origin().is_some_and(at)
                || i.events.iter().any(|e| match e {
                    egui::Event::PointerButton { pos, .. } | egui::Event::Touch { pos, .. } => at(*pos),
                    _ => false,
                })
        });
        if on_it {
            ctx.options_mut(|o| {
                self.shielded = Some(std::mem::replace(&mut o.input_options.surrender_focus_on, egui::SurrenderFocusOn::Never));
            });
        }
        if arrow && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F1)) {
            crate::smartfill::set_help_open(!crate::smartfill::help_open());
        }
    }

    /// After the grid: draws the box.
    pub fn ui(&mut self, app: &SheetApp, ctx: &Context) {
        if let Some(was) = self.shielded.take() {
            ctx.options_mut(|o| o.input_options.surrender_focus_on = was);
        }
        self.last = self.draw(app, ctx);
        let ours = self.last.is_some_and(|(_, arrow)| arrow);
        if ours != self.f1_ours {
            self.f1_ours = ours;
            keep_f1(ours);
        }
        if self.last.is_none() {
            ctx.data_mut(|d| d.remove::<serde_json::Value>(shown_id()));
        }
    }

    fn draw(&mut self, app: &SheetApp, ctx: &Context) -> Option<(Rect, bool)> {
        let Some(ed) = app.editor.as_ref().filter(|e| e.is_formula()) else {
            self.calc.clear();
            return None;
        };
        // The list of names stands in the same place; a dialog comes first.
        if !ed.autocomplete.is_empty() || app.dialog.is_some() || app.message.is_some() || crate::input::modal_showing(ctx) {
            return None;
        }
        let open = crate::smartfill::help_open() && !picking(ctx, self.last.map(|l| l.0));
        let said = self.say(app, ctx, ed, open)?;
        let room = Room::find(app, ctx)?;
        let look = Paper::new(ctx, &said, open, room.bounds.width());
        let (rect, up) = room.place(vec2(look.width, look.head() + look.more_height), look.head())?;
        show(ctx, &said, &look, rect, up, open);
        note(ctx, &said, open, rect);
        Some((rect, said.call.is_some()))
    }

    fn say(&mut self, app: &SheetApp, ctx: &Context, ed: &EditState, open: bool) -> Option<Said> {
        let (from, to) = (ed.caret.min(ed.anchor), ed.caret.max(ed.anchor));
        let before: String = ed.text.chars().take(to).collect();
        let place = scan::place(&before, ed.locale.list_separator());
        let call = place.call.as_ref().and_then(|c| Called::find(&c.name, c.arg, ed.locale));

        // Straight after a bracket or a comma the new part is explained: no answer is worked out.
        let hidden = place.fresh && call.is_some() && from == to;
        let answers = match app.session.active().filter(|d| d.uid == ed.doc && !hidden && !crate::smartfill::answer_off()) {
            Some(d) => {
                let sheet = ed.sheet_in(&d.wb)?;
                let selected = (to > from && from >= 1).then_some((from, to));
                self.calc.answers(ctx, d, Asked { cell: ed.cell, sheet, text: ed.text.clone(), locale: ed.locale, selected })
            }
            None => Some(crate::calcpreview::Answers { whole: Found::Nothing, part: None }),
        };
        let so_far = |v: String| ("Answer so far:".to_string(), Some(v));
        let explained = |c: &Called| (c.explain(place.call.as_ref().is_some_and(|p| p.empty) && !open), None);
        let (label, value) = match (answers, &call) {
            (Some(crate::calcpreview::Answers { part: Some(v), .. }), _) => ("Selected part:".into(), Some(v)),
            (_, Some(c)) if place.fresh => explained(c),
            (Some(a), c) => match (a.whole, c) {
                (Found::Answer(v), _) => so_far(v),
                (_, Some(c)) => explained(c),
                (Found::PartMissing, None) => so_far("a part is missing".into()),
                (Found::Nothing, None) => return None,
            },
            // A slow one waits for a pause in the typing.
            (None, _) => so_far("…".into()),
        };
        Some(Said { call, label, value })
    }
}

impl Called {
    fn find(name: &str, arg: usize, locale: FormulaLocale) -> Option<Called> {
        let name = locale.canonical_name(name);
        let signature = Signature::parse(&function_signature(name)?)?;
        let help = help::ALL.get(name);
        let one_line = help.map(|h| h.about.clone()).or_else(|| function_description(name)).unwrap_or_default();
        Some(Called { now: signature.token_at(arg), signature, locale, help, one_line })
    }

    /// The explanation being typed at the moment.
    fn part(&self) -> Option<usize> {
        self.help?.part_for(self.signature.tokens.get(self.now?)?)
    }

    /// Line 2 without an answer: the function (`start`) or the part being typed.
    fn explain(&self, start: bool) -> String {
        let part = self.part().and_then(|i| self.help?.parts.get(i)).filter(|_| !start);
        part.map_or_else(|| self.one_line.clone(), |p| p.text.clone())
    }
}

/// Whether a range is being picked with the mouse: an open box folds, so that the cells under it
/// can be reached.
fn picking(ctx: &Context, own: Option<Rect>) -> bool {
    ctx.input(|i| i.pointer.is_decidedly_dragging() && i.pointer.press_origin().is_some_and(|p| own.is_none_or(|r| !r.contains(p))))
}

/// Where the box may stand.
struct Room {
    /// What it keeps clear of: the text being typed, or the formula bar.
    beside: Rect,
    bounds: Rect,
}

impl Room {
    fn find(app: &SheetApp, ctx: &Context) -> Option<Room> {
        let cells = app.grid.cells_rect?;
        if let Some(editor) = cell_editor(ctx) {
            return Some(Room { beside: editor, bounds: cells });
        }
        // Another sheet is shown, or the cell is scrolled away: under the formula bar, if it is there.
        let bar = BarLayout::get(ctx).field;
        (app.session.prefs.formula_bar && bar.is_positive()).then(|| Room { beside: bar, bounds: Rect::from_min_max(bar.min, cells.max) })
    }

    /// The top left corner for a box of `size` and whether it stands above; the height it gets,
    /// `least` or more. None where a very long formula leaves no room beside it.
    fn place(&self, size: Vec2, least: f32) -> Option<(Rect, bool)> {
        let below = self.bounds.bottom() - (self.beside.bottom() + GAP);
        let above = self.beside.top() - GAP - self.bounds.top();
        let up = size.y > below && (above >= size.y || above > below);
        let height = size.y.min(if up { above } else { below });
        if height < least {
            return None;
        }
        let left = self.beside.left().min(self.bounds.right() - size.x).max(self.bounds.left());
        let top = if up { self.beside.top() - GAP - height } else { self.beside.bottom() + GAP };
        Some((Rect::from_min_size(pos2(left, top), vec2(size.x, height)), up))
    }
}

/// The editor in the cell, when the layer drew it in this frame or the last.
fn cell_editor(ctx: &Context) -> Option<Rect> {
    let frame = ctx.cumulative_frame_nr();
    ctx.data(|d| {
        let (shown, at) = d.get_temp::<(bool, u64)>(Id::unique("gridcraft.cell_editor.shown"))?;
        (shown && at + 1 >= frame).then(|| d.get_temp::<Rect>(Id::unique("gridcraft.cell_editor.rect")))?
    })
}

/// Everything laid out: the box's size is known before it is placed.
struct Paper {
    one: Option<Arc<Galley>>,
    two: Arc<Galley>,
    /// Texts of the opened part, from its top left corner.
    more: Vec<(Vec2, Arc<Galley>)>,
    width: f32,
    more_height: f32,
}

impl Paper {
    fn new(ctx: &Context, said: &Said, open: bool, room: f32) -> Paper {
        let widest = WIDEST.min(room - 8.0).max(120.0);
        let inner = widest - 2.0 * PAD;
        let p = house::palette();
        let look = theme::look();
        let (text, dim, accent) = (look.text, look.dim, theme::rgb(p.accent));
        let lay = |runs: &[(&str, FontId, Color32)], width: f32| {
            let mut job = LayoutJob { wrap: TextWrapping { max_width: width, ..Default::default() }, ..Default::default() };
            for (t, font, color) in runs {
                job.append(t, 0.0, TextFormat { line_height: Some(LINE), valign: egui::Align::Center, ..TextFormat::simple(font.clone(), *color) });
            }
            ctx.fonts_mut(|f| f.layout_job(job))
        };
        let (plain, medium, bold) = (plain(), medium(), bold());

        let one = said.call.as_ref().map(|c| {
            let mut runs = vec![(format!("{}(", c.locale.function_name(&c.signature.name)), plain.clone(), dim)];
            for (i, t) in c.signature.tokens.iter().enumerate() {
                if i > 0 {
                    runs.push((format!("{} ", c.locale.list_separator()), plain.clone(), dim));
                }
                let now = c.now == Some(i);
                runs.push((t.shown.clone(), if now { bold.clone() } else { plain.clone() }, if now { accent } else { dim }));
            }
            runs.push((")".into(), plain.clone(), dim));
            let runs: Vec<_> = runs.iter().map(|(t, f, c)| (t.as_str(), f.clone(), *c)).collect();
            lay(&runs, inner - ARROW - 6.0)
        });
        let two = match &said.value {
            Some(v) => lay(&[(&format!("{}  ", said.label), plain.clone(), dim), (v, bold.clone(), text)], inner),
            None => lay(&[(&said.label, plain.clone(), dim)], inner),
        };
        let mut width = (one.as_ref().map_or(0.0, |g| g.size().x + ARROW + 6.0)).max(two.size().x) + 2.0 * PAD;

        let mut more = Vec::new();
        let mut y = 0.0;
        if let Some(c) = said.call.as_ref().filter(|_| open) {
            width = width.max(OPEN_LEAST.min(widest));
            let mut add = |x: f32, y: &mut f32, g: Arc<Galley>| {
                width = width.max(x + g.size().x + 2.0 * PAD);
                let h = g.size().y;
                more.push((vec2(x, *y), g));
                *y += h;
            };
            y += PAD;
            add(0.0, &mut y, lay(&[(&c.one_line, plain.clone(), text)], inner));
            if let Some(h) = c.help {
                if !h.example.is_empty() {
                    y += 10.0;
                    add(0.0, &mut y, lay(&[("Example", medium.clone(), dim)], inner));
                    add(0.0, &mut y, lay(&[(&h.example, plain.clone(), text)], inner));
                    add(0.0, &mut y, lay(&[(&h.example_says, plain.clone(), dim)], inner));
                }
                if !h.parts.is_empty() {
                    y += 14.0;
                }
                let now = c.part();
                let names: Vec<_> = h
                    .parts
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        // The dots stand behind the last of the parts that come again.
                        let again = p.repeats && h.parts.get(i + 1).is_none_or(|n| !n.repeats);
                        let name = if again { format!("{}, …", p.name) } else { p.name.clone() };
                        let (font, colour) = if now == Some(i) { (&bold, accent) } else { (&medium, dim) };
                        lay(&[(&name, font.clone(), colour)], inner * 0.45)
                    })
                    .collect();
                let column = names.iter().map(|g| g.size().x).fold(0.0, f32::max) + COLUMN;
                for (i, (p, name)) in h.parts.iter().zip(names).enumerate() {
                    let top = y;
                    let mut name_end = top;
                    add(0.0, &mut name_end, name);
                    add(column, &mut y, lay(&[(&p.text, plain.clone(), if now == Some(i) { text } else { dim })], inner - column));
                    y = y.max(name_end);
                }
            }
            y += 8.0;
        }
        Paper { one, two, more, width: width.min(widest).ceil(), more_height: y }
    }

    fn head(&self) -> f32 {
        self.one.as_ref().map_or(0.0, |g| g.size().y) + self.two.size().y + 2.0 * PAD_Y
    }
}

fn plain() -> FontId {
    gridcraft_ui_egui::theme::ui_font(SIZE)
}

fn medium() -> FontId {
    gridcraft_ui_egui::theme::ui_bold(SIZE)
}

fn bold() -> FontId {
    FontId::new(SIZE, egui::FontFamily::Name(gridcraft_ui_egui::theme::CELL_BOLD.into()))
}

/// Draws the box at `rect`, above the cell when it opens `up`, and answers the arrow.
fn show(ctx: &Context, said: &Said, paper: &Paper, rect: Rect, up: bool, open: bool) {
    let head = paper.head();
    let look = theme::look();
    let line = theme::rgb(house::palette().line);
    // Above the grid and its panels, but not among the tooltips: those get their own colours.
    let area = egui::Area::new(Id::unique("starsheets_formula_box")).fixed_pos(rect.min).order(egui::Order::Foreground).sense(Sense::CLICK);
    area.show(ctx, |ui| {
        ui.set_clip_rect(ctx.content_rect());
        ui.allocate_rect(rect, Sense::CLICK);
        let mut frame = house::card_frame().inner_margin(0).fill(look.dialog);
        if !theme::photo_dark() {
            frame = frame.stroke(egui::Stroke::new(1.0, line));
        }
        // egui draws the border outside the rectangle it is given: it belongs inside the box's own place.
        ui.painter().add(frame.paint(rect.shrink(frame.stroke.width)));

        // The two lines stay beside the cell; the rest opens away from it.
        let (lines, rest) = if up { (rect.bottom() - head, rect.top()) } else { (rect.top(), rect.top() + head) };
        let put = |ui: &mut egui::Ui, at: Pos2, g: &Arc<Galley>| {
            ui.put(Rect::from_min_size(at, g.size()), egui::Label::new(g.clone()).selectable(false).sense(Sense::empty()));
        };
        let mut at = pos2(rect.left() + PAD, lines + PAD_Y);
        if let Some(one) = &paper.one {
            put(ui, at, one);
            at.y += one.size().y;
        }
        put(ui, at, &paper.two);
        if let Some(c) = &said.call {
            arrow(ui, pos2(rect.right() - 6.0 - ARROW, lines + PAD_Y - 1.0), &c.signature.name, open);
        }

        let body = Rect::from_min_size(pos2(rect.left(), rest), vec2(rect.width(), rect.height() - head));
        if open && body.height() > PAD && said.call.is_some() {
            let y = if up { body.bottom() } else { body.top() };
            ui.painter().hline(rect.left() + PAD..=rect.right() - PAD, y, egui::Stroke::new(1.0, line));
            let name = said.call.as_ref().map(|c| c.signature.name.clone());
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(body.shrink2(vec2(0.0, 1.0))));
            egui::ScrollArea::vertical().id_salt(("starsheets_formula_more", name)).max_height(body.height() - 2.0).auto_shrink(false).show(
                &mut inside,
                |ui| {
                    let (all, _) = ui.allocate_exact_size(vec2(body.width(), paper.more_height - 2.0), Sense::empty());
                    for (d, g) in &paper.more {
                        put(ui, all.min + vec2(PAD, 0.0) + *d, g);
                    }
                },
            );
        }
    });
}

/// The arrow at the right of line 1. It never takes the keyboard from the formula.
fn arrow(ui: &mut egui::Ui, at: Pos2, function: &str, open: bool) {
    let rect = Rect::from_min_size(at, Vec2::splat(ARROW));
    let name = format!("How to use {function}");
    let r = ui.interact(rect, ui.scope_id().with("arrow"), Sense::CLICK);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, &name));
    let look = theme::look();
    if r.hovered() || open {
        ui.painter().rect_filled(rect, 4.0, if r.hovered() { look.selected } else { look.hover });
    }
    if let Some(i) = crate::icons::icon_in(if open { "keyboard_arrow_up" } else { "keyboard_arrow_down" }, look.text) {
        i.paint_at(ui, rect.shrink(1.0));
    }
    house::target(ui.ctx(), "formulahelp:arrow", rect);
    if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{name} (F1)")).clicked() {
        crate::smartfill::set_help_open(!open);
        ui.ctx().request_repaint();
    }
}

/// Tells the page whether F1 is ours, so that the browser's own help stays shut (index.html).
#[cfg(target_arch = "wasm32")]
fn keep_f1(ours: bool) {
    if let Some(w) = web_sys::window() {
        let _ = js_sys::Reflect::set(&w, &"__ssFormulaHelp".into(), &ours.into());
    }
}
#[cfg(not(target_arch = "wasm32"))]
fn keep_f1(_ours: bool) {}

fn shown_id() -> Id {
    Id::unique("starsheets_formula_box_shown")
}

/// What the box shows, for the tests.
fn note(ctx: &Context, said: &Said, open: bool, rect: Rect) {
    let now = said.call.as_ref().and_then(|c| c.signature.tokens.get(c.now?)).map(|t| t.name.clone());
    let v = serde_json::json!({
        "function": said.call.as_ref().map(|c| c.signature.name.clone()),
        "part": now,
        "label": said.label,
        "value": said.value,
        "open": open && said.call.is_some(),
        "rect": [rect.left(), rect.top(), rect.right(), rect.bottom()],
    });
    ctx.data_mut(|d| d.insert_temp(shown_id(), v));
}

/// What the box showed in the last frame, if it was there.
#[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code))]
pub fn shown(ctx: &Context) -> Option<serde_json::Value> {
    ctx.data(|d| d.get_temp(shown_id()))
}

#[cfg(test)]
#[path = "formulabox/box_tests.rs"]
mod tests;
