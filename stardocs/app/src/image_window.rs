//! Card 631: the window Image options, for one image in the text. It shows the image as it is seen on the page,
//! and Save writes only what is changed, in one step (`image_options.rs`). Shapes keep WordCraft's window.

use std::collections::BTreeMap;

use egui::{Context, RichText, Ui, vec2};
use serde_json::{Map, Value, json};
use starbase_design::current::{space, text};
use starbase_design::ui::{self, FormButtons, FormEnd, FormOptions, Look, PickForm, TypedField, named_field};
use wordcraft_doc::Pos;
use wordcraft_doc::para::{InlineObject, MAX_ALT_TEXT, Wrap};
use wordcraft_engine::cmd::canvas::selected_member;
use wordcraft_engine::cmd::objects::{cropped_original_size, fit_size, moves_with_text, selected};
use wordcraft_engine::cmd::page::apply::SAME;
use wordcraft_geom::{Spin, Unit};
use wordcraft_ui_egui::{WordApp, dialogs::Dialog};

use crate::columns_window::{CHANGED, NOT_A_SUGGESTION};
use crate::image_options::{APPLY, one};
use crate::lengths::{self, Units};
use crate::own_windows::OwnWindow;
use crate::shell::{Mode, WRAPS, target};

const SIZE: &str = "picture.size";

/// The window inside its 24 px margins (480 with them).
const WIDTH: f32 = 432.0;
/// The window without its scrolling middle: margins, title, buttons, and a little of the page.
const REST: f32 = 200.0;
const LINE_HEIGHT: f32 = 32.0;
const NOTE_HEIGHT: f32 = 22.0;
/// The least and the longest side of an image, in points.
const SIDES: (f32, f32) = (1.0, 4000.0);
/// Two angles are the same within this, in degrees.
const NEAR: f32 = 0.005;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Field {
    Width,
    Height,
    Rotation,
}

/// What the image has, or is to have.
#[derive(Clone, Debug, PartialEq)]
struct Facts {
    /// Width and height as they are seen.
    size: (f32, f32),
    spin: Spin,
    wrap: Wrap,
    with_text: bool,
    alt: String,
    decorative: bool,
}

struct Open {
    /// Document and revision of the last look.
    key: (u64, u64, wordcraft_engine::Selection),
    at: Pos,
    object: InlineObject,
    /// It lies on its side: its width is the height one sees.
    on_side: bool,
    now: Facts,
    new: Facts,
    original: Option<(f32, f32)>,
    keep: bool,
    /// Width by height, while the proportions are kept.
    shape: f32,
    /// What stands in a field until it is left, also when it can't be read.
    typed: BTreeMap<Field, String>,
    more: bool,
    /// The image changed since the person last chose something.
    stale: bool,
}

#[derive(Default)]
pub(crate) struct ImageWindow {
    open: Option<Open>,
    form: PickForm,
    closed: bool,
}

/// What a look at the document finds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Seen {
    Same,
    Changed,
    Gone,
}

enum Act {
    Typed(Field, String),
    Left(Field),
    Keep(bool),
    Original,
    Wrap(Wrap),
    Alt(String),
    Flip(Spin),
    WithText(bool),
    Decorative(bool),
    More(bool),
}

/// An image that stands by itself: this window is for it, and not for shapes or what is in a drawing.
fn is_image(app: &WordApp) -> bool {
    selected_member(&app.session).is_none() && matches!(selected(&app.session), Some((_, InlineObject::Image { .. })))
}

/// Format › Image › Image options. Several images at once: only the first would change, so it is grey.
pub(crate) const WINDOW: OwnWindow = OwnWindow {
    command: SIZE,
    grey: |app| app.session.why_disabled(SIZE).is_some() || (is_image(app) && one(&app.session).is_none()),
    file: |_, _| false,
    is_open: |shell, _| shell.image.open.is_some(),
    covers: true,
    takes: Some(|app, d| (d.name() == "pictureSize" && is_image(app)).then(|| json!({}))),
    open: |shell, app, _, _, _| {
        if is_image(app) {
            shell.image.open(app);
        } else {
            crate::shell::run(app, SIZE, json!({}));
        }
    },
};

/// Whether the person may change images here.
fn allowed(app: &WordApp) -> bool {
    app.session.why_disabled(SIZE).is_none()
}

impl ImageWindow {
    fn open(&mut self, app: &WordApp) {
        if self.open.is_none() && allowed(app) {
            self.open = Open::of(app);
        }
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
        let over = away || o.key.0 != now.0 || !allowed(app);
        // A click made on what was there until this frame: Save waits for another look.
        let seen = if over { Seen::Gone } else { o.look_again(app) };
        if seen == Seen::Gone {
            if !over {
                ui::message_bar::say(ctx, "image", CHANGED, None);
            }
            // What was typed for the window in this frame is not for the page.
            ctx.input_mut(|i| drop(ui::split_typing(&mut i.events, 0)));
            return self.close(ctx);
        }
        let look = Look::pick(crate::theme::is_dark());
        let units = Units::of(app);
        let note = o.note(app, &units);
        let opening = self.form.is_opening();
        let options =
            FormOptions { id: "image", width: WIDTH, title: "Image options", line: "", cross: true, outside_closes: false, enter: true, fill: None };
        let out = self.form.show(
            ctx,
            look,
            &options,
            o,
            |ui, o| {
                let mut acts = Vec::new();
                o.body(ui, look, &units, note.as_deref(), opening, &mut acts);
                if !acts.is_empty() {
                    // The words under the fields are of before it.
                    ui.ctx().request_repaint();
                }
                for act in acts {
                    o.act(act, &units);
                }
            },
            |o| FormButtons { main: Some(("Save", o.ready(&units) && seen == Seen::Same)), others: vec![("Cancel", true)], left: None },
        );
        target(ctx, "image:window", out.rect);
        for (end, rect) in &out.places {
            let name = match end {
                FormEnd::Main => "image:save",
                FormEnd::Cross => "image:close",
                _ => "image:cancel",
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
        json!({
            "width": o.words(Field::Width, &units), "height": o.words(Field::Height, &units), "keep": o.keep,
            "original": o.original.map(|(w, h)| units.sheet(w, h)),
            "wrap": format!("{:?}", shown_as(o.new.wrap)), "alt": o.new.alt, "rotation": o.words(Field::Rotation, &units),
            "flipH": o.new.spin.flip_h, "flipV": o.new.spin.flip_v, "withText": o.new.with_text, "decorative": o.new.decorative,
            "more": o.more, "note": o.note(app, &units), "save": o.ready(&units), "patch": o.patch(),
        })
    }
}

fn key(app: &WordApp) -> (u64, u64, wordcraft_engine::Selection) {
    (app.session.document_id(), app.session.rev(), app.session.sel.clone())
}

/// Tight and Through, from Word files, look like Wrap text, as the toolbar has them.
fn shown_as(w: Wrap) -> Wrap {
    if matches!(w, Wrap::Tight | Wrap::Through) { Wrap::Square } else { w }
}

/// The ways to wrap, with the words of the menu and the toolbar.
fn ways() -> Vec<(Wrap, &'static str)> {
    WRAPS.iter().filter_map(|(_, words, name)| Some((serde_json::from_value(json!(name)).ok()?, *words))).collect()
}

fn swap_if(on: bool, (w, h): (f32, f32)) -> (f32, f32) {
    if on { (h, w) } else { (w, h) }
}

fn ratio((w, h): (f32, f32)) -> f32 {
    if w > 0.0 && h > 0.0 { w / h } else { 1.0 }
}

fn degrees(v: f32, units: &Units) -> String {
    format!("{}°", Unit::Points.number(v, units.decimal))
}

fn read_degrees(words: &str) -> Option<f32> {
    let n = words.trim().trim_end_matches('°').trim_end().replace(',', ".").replace('\u{2212}', "-");
    n.parse().ok().filter(|v| (-360.0..=360.0).contains(v))
}

impl Open {
    fn of(app: &WordApp) -> Option<Open> {
        let (at, object) = one(&app.session)?;
        let (w, h, float) = object.frame()?;
        let spin = float.spin();
        let on_side = [90.0, 270.0].iter().any(|d| (spin.deg - d).abs() < NEAR);
        let now = Facts {
            size: swap_if(on_side, (w, h)),
            spin,
            wrap: float.wrap,
            with_text: moves_with_text(float),
            alt: object.alt_text().to_string(),
            decorative: object.is_decorative(),
        };
        Some(Open {
            key: key(app),
            at,
            on_side,
            original: cropped_original_size(&app.session, &object).map(|(w, h)| swap_if(on_side, fit_size(w, h, true))),
            keep: true,
            shape: ratio(now.size),
            typed: BTreeMap::new(),
            more: !spin.is_identity() || now.decorative,
            stale: false,
            new: now.clone(),
            now,
            object,
        })
    }

    /// The image is found at its place and never searched for: the same picture can stand in a document twice.
    fn look_again(&mut self, app: &WordApp) -> Seen {
        let now = key(app);
        if self.key == now {
            return Seen::Same;
        }
        self.key = now;
        match Open::of(app).filter(|new| new.at == self.at) {
            None => Seen::Gone,
            Some(new) if new.object == self.object => Seen::Same,
            Some(new) => {
                let (keep, more) = (self.keep, self.more || new.more);
                *self = Open { keep, more, stale: true, ..new };
                Seen::Changed
            }
        }
    }

    // ----- What the window shows -----

    /// What stands in a field: what is typed, else the value it will have.
    fn words(&self, f: Field, units: &Units) -> String {
        self.typed.get(&f).cloned().unwrap_or_else(|| match f {
            Field::Width => units.show(self.new.size.0),
            Field::Height => units.show(self.new.size.1),
            Field::Rotation => degrees(self.new.spin.deg, units),
        })
    }

    fn read(&self, f: Field, words: &str, units: &Units) -> Option<f32> {
        match f {
            Field::Width | Field::Height => lengths::read(words, SIDES.0, SIDES.1, units.unit),
            Field::Rotation => read_degrees(words),
        }
    }

    /// What to type instead, when a field can't be read or a side would be too long or too short.
    fn bad(&self, units: &Units) -> Option<String> {
        let unread = self.typed.iter().find(|(f, t)| self.read(**f, t, units).is_none()).map(|(f, _)| *f);
        let (least, most) = (units.show(SIDES.0), units.show(SIDES.1));
        match unread {
            Some(Field::Rotation) => return Some("Type a rotation between -360° and 360°.".into()),
            Some(f) => return Some(format!("Type a {} between {least} and {most}.", if f == Field::Width { "width" } else { "height" })),
            None => {}
        }
        let outside = |v: f32| !(SIDES.0..=SIDES.1).contains(&v);
        if self.resized() {
            for (v, name) in [(self.new.size.0, "width"), (self.new.size.1, "height")] {
                if outside(v) {
                    return Some(format!("The {name} must be between {least} and {most}."));
                }
            }
        }
        self.too_long().then(|| "Type at most 10,000 characters.".into())
    }

    fn too_long(&self) -> bool {
        self.new.alt != self.now.alt && self.new.alt.chars().count() > MAX_ALT_TEXT
    }

    fn note(&self, app: &WordApp, units: &Units) -> Option<String> {
        if self.stale {
            return Some(CHANGED.into());
        }
        self.bad(units).or_else(|| (Mode::of(app) == Mode::Suggesting).then(|| NOT_A_SUGGESTION.into()))
    }

    // ----- What Save does -----

    fn resized(&self) -> bool {
        let ((w, h), (w0, h0)) = (self.new.size, self.now.size);
        (w - w0).abs() > SAME || (h - h0).abs() > SAME
    }

    /// The parameters for the command: what differs from the image now.
    fn patch(&self) -> Value {
        let (new, now) = (&self.new, &self.now);
        let mut p = Map::new();
        if self.resized() {
            let (w, h) = swap_if(self.on_side, new.size);
            p.insert("size".into(), json!({ "width": w, "height": h, "lockAspect": false }));
        }
        let (a, b) = (new.spin, now.spin);
        if (a.deg - b.deg).abs() > NEAR || (a.flip_h, a.flip_v) != (b.flip_h, b.flip_v) {
            p.insert("turn".into(), json!({ "degrees": a.deg, "flipH": a.flip_h, "flipV": a.flip_v }));
        }
        if new.wrap != now.wrap {
            p.insert("wrap".into(), json!({ "wrap": new.wrap }));
        }
        if new.wrap != Wrap::Inline && new.with_text != now.with_text {
            p.insert("moveWithText".into(), json!({ "value": new.with_text }));
        }
        let mut alt = Map::new();
        if new.alt != now.alt {
            alt.insert("text".into(), json!(new.alt));
        }
        if new.decorative != now.decorative {
            alt.insert("decorative".into(), json!(new.decorative));
        }
        if !alt.is_empty() {
            p.insert("alt".into(), alt.into());
        }
        p.into()
    }

    fn ready(&self, units: &Units) -> bool {
        !self.stale && self.bad(units).is_none() && self.patch().as_object().is_some_and(|p| !p.is_empty())
    }

    /// Save: whether the window closes.
    fn save(&mut self, app: &mut WordApp) -> bool {
        let mut params = self.patch();
        (params["document"], params["revision"], params["at"]) = (json!(self.key.0), json!(self.key.1), json!(self.at));
        app.canvas.keep_view = true;
        let done = app.run(APPLY, params);
        app.canvas.keep_view = false;
        if let Err(e) = done {
            log::warn!("{APPLY}: {e}");
            self.stale = true;
            app.status(e);
            return false;
        }
        true
    }

    // ----- What the person does -----

    fn act(&mut self, act: Act, units: &Units) {
        // Pressing Save leaves a field too: that is no choice made after a look at the changed document.
        self.stale &= matches!(act, Act::Left(_) | Act::More(_));
        match act {
            Act::Typed(f, words) => {
                if let Some(v) = self.read(f, &words, units) {
                    self.set(f, v, units);
                }
                self.typed.insert(f, words);
            }
            Act::Left(f) => {
                if self.typed.get(&f).is_some_and(|t| self.read(f, t, units).is_some()) {
                    self.typed.remove(&f);
                }
            }
            Act::Keep(on) => {
                self.keep = on;
                self.shape = ratio(self.new.size);
            }
            Act::Original => {
                if let Some(size) = self.original {
                    self.new.size = size;
                    self.shape = ratio(size);
                    self.typed.retain(|f, _| *f == Field::Rotation);
                }
            }
            // Chosen again what it has: Tight and Through stay.
            Act::Wrap(w) => self.new.wrap = if w == shown_as(self.now.wrap) { self.now.wrap } else { w },
            Act::Alt(words) => self.new.alt = words,
            // As the menu's: it mirrors what is on the page, so the angle goes the other way round.
            Act::Flip(by) => {
                self.typed.remove(&Field::Rotation);
                self.new.spin = self.new.spin.within(by);
            }
            Act::WithText(on) => self.new.with_text = on,
            Act::Decorative(on) => self.new.decorative = on,
            Act::More(open) => self.more = open,
        }
    }

    fn set(&mut self, f: Field, v: f32, units: &Units) {
        // What reads as the present value is the present value, to the last digit.
        let side = |v: f32, now: f32| if units.show(v) == units.show(now) { now } else { v };
        let (w0, h0) = self.now.size;
        match f {
            Field::Width => {
                self.new.size.0 = side(v, w0);
                if self.keep {
                    self.new.size.1 = side(v / self.shape, h0);
                    self.typed.remove(&Field::Height);
                }
            }
            Field::Height => {
                self.new.size.1 = side(v, h0);
                if self.keep {
                    self.new.size.0 = side(v * self.shape, w0);
                    self.typed.remove(&Field::Width);
                }
            }
            Field::Rotation => {
                let to = Spin::new(v, self.new.spin.flip_h, self.new.spin.flip_v);
                let same = degrees(to.deg, units) == degrees(self.now.spin.deg, units);
                self.new.spin = Spin { deg: if same { self.now.spin.deg } else { to.deg }, ..to };
            }
        }
    }

    // ----- Drawing -----

    fn body(&self, ui: &mut Ui, look: &Look, units: &Units, note: Option<&str>, opening: bool, acts: &mut Vec<Act>) {
        ui.spacing_mut().item_spacing = vec2(space::M, 0.0);
        let room = (ui.ctx().content_rect().height() - REST).max(80.0);
        ui::dialog_scroll(ui, ui::window_scroll("image", room), |ui| {
            ui::group_heading(ui, look, "Size", "");
            let half = (ui.available_width() - space::M) / 2.0;
            ui.horizontal_top(|ui| {
                self.field(ui, look, units, (Field::Width, "Width"), half, opening, acts);
                self.field(ui, look, units, (Field::Height, "Height"), half, false, acts);
            });
            ui.add_space(space::S);
            switch_line(ui, look, ("keep", "Keep proportions"), self.keep, |on| acts.push(Act::Keep(on)));
            self.original_line(ui, look, units, acts);
            ui.add_space(space::L);
            ui::group_heading(ui, look, "Text", "");
            self.wrap_field(ui, look, acts);
            ui.add_space(space::M);
            self.alt_field(ui, look, acts);
            note_line(ui, look, note);
            self.more(ui, look, units, half, acts);
        });
    }

    fn field(&self, ui: &mut Ui, look: &Look, units: &Units, (f, name): (Field, &str), width: f32, focus: bool, acts: &mut Vec<Act>) {
        named_field(ui, look, name, width, true, |ui, _| {
            let wrong = self.typed.get(&f).is_some_and(|t| self.read(f, t, units).is_none());
            let id = name.to_lowercase();
            let (salt, words) = (format!("image_{id}"), self.words(f, units));
            let out = ui::typed_field(ui, look, &TypedField { id: &salt, name, words: &words, hint: "", wrong, focus });
            target(ui.ctx(), &format!("image:{id}"), out.rect);
            acts.extend(out.typed.map(|t| Act::Typed(f, t)));
            if out.left {
                acts.push(Act::Left(f));
            }
        });
    }

    /// An image that can't be read has none; its room is kept.
    fn original_line(&self, ui: &mut Ui, look: &Look, units: &Units, acts: &mut Vec<Act>) {
        line(ui, LINE_HEIGHT, |ui| {
            let Some((w, h)) = self.original else { return };
            ui.label(RichText::new(format!("Original size: {}", units.sheet(w, h))).size(text::LIST_META).color(look.dim));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let r = ui.add(ui::text_button(look, "Use original size"));
                target(ui.ctx(), "image:original", r.rect);
                if r.clicked() {
                    acts.push(Act::Original);
                }
            });
        });
    }

    fn wrap_field(&self, ui: &mut Ui, look: &Look, acts: &mut Vec<Act>) {
        let (ways, now, name) = (ways(), shown_as(self.new.wrap), "Text wrapping");
        let word = ways.iter().find(|(w, _)| *w == now).map_or("", |(_, l)| *l);
        let rows: Vec<_> = ways.iter().map(|(w, l)| (*l, *w == now)).collect();
        named_field(ui, look, name, ui.available_width(), true, |ui, width| {
            let out = ui::choice_field(ui, look, name, width, word, &rows);
            target(ui.ctx(), "image:wrap", out.rect);
            for ((w, _), rect) in ways.iter().zip(&out.rows) {
                target(ui.ctx(), &format!("image:wrap:{w:?}"), *rect);
            }
            acts.extend(out.picked.and_then(|i| ways.get(i)).filter(|(w, _)| *w != now).map(|(w, _)| Act::Wrap(*w)));
        });
    }

    fn alt_field(&self, ui: &mut Ui, look: &Look, acts: &mut Vec<Act>) {
        named_field(ui, look, "Alt text", ui.available_width(), !self.new.decorative, |ui, _| {
            let hint = "Describe the image for someone who can't see it";
            let f = TypedField { id: "image_alt", name: "Alt text", words: &self.new.alt, hint, wrong: self.too_long(), focus: false };
            let out = ui::words_field(ui, look, &f, 2);
            target(ui.ctx(), "image:alt", out.rect);
            acts.extend(out.typed.map(Act::Alt));
        });
    }

    fn more(&self, ui: &mut Ui, look: &Look, units: &Units, half: f32, acts: &mut Vec<Act>) {
        let mut open = self.more;
        let r = ui::fold_row(ui, look, "More", "", &mut open);
        target(ui.ctx(), "image:more", r.rect);
        if open != self.more {
            acts.push(Act::More(open));
        }
        if !self.more {
            return;
        }
        ui.add_space(space::S);
        self.field(ui, look, units, (Field::Rotation, "Rotation"), half, false, acts);
        ui.add_space(space::S);
        let spin = self.new.spin;
        switch_line(ui, look, ("flipH", "Flip horizontally"), spin.flip_h, |_| acts.push(Act::Flip(Spin::new(0.0, true, false))));
        switch_line(ui, look, ("flipV", "Flip vertically"), spin.flip_v, |_| acts.push(Act::Flip(Spin::new(0.0, false, true))));
        // An image in a line of text always moves with it.
        let inline = self.new.wrap == Wrap::Inline;
        ui.add_enabled_ui(!inline, |ui| {
            switch_line(ui, look, ("withText", "Move with the text"), inline || self.new.with_text, |on| acts.push(Act::WithText(on)));
            ui.label(RichText::new("Off: it stays at this spot on the page").size(text::NOTE).color(look.dim));
        });
        ui.add_space(space::XS);
        let name = "Only decoration, needs no description";
        switch_line(ui, look, ("decorative", name), self.new.decorative, |on| acts.push(Act::Decorative(on)));
        ui.add_space(space::XS);
    }
}

fn switch_line(ui: &mut Ui, look: &Look, (id, name): (&str, &str), on: bool, turned: impl FnOnce(bool)) {
    let (to, rect) = ui::switch_field(ui, look, name, Some(on));
    target(ui.ctx(), &format!("image:{id}"), rect);
    if let Some(on) = to {
        turned(on);
    }
}

/// A line as wide as the window and `height` high, also when nothing stands in it.
fn line(ui: &mut Ui, height: f32, draw: impl FnOnce(&mut Ui)) {
    let size = vec2(ui.available_width(), height);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_size(size);
        draw(ui);
    });
}

/// Its room is always kept, so nothing under it moves.
fn note_line(ui: &mut Ui, look: &Look, note: Option<&str>) {
    ui.add_space(space::S);
    line(ui, NOTE_HEIGHT, |ui| {
        if let Some(words) = note {
            let r = ui.label(RichText::new(words).size(text::LIST_META).color(look.text));
            target(ui.ctx(), "image:note", r.rect);
        }
    });
}
