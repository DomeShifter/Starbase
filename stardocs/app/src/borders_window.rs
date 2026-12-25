//! Card 624: the windows "Borders and shading" and "Page border". They open on what is there, show
//! what Apply will do ([`crate::borders`] makes the preview and the change with the same functions)
//! and leave alone whatever the person doesn't touch.

use egui::{Color32, Context, RichText, Ui, vec2};
use serde_json::{Value, json};
use starbase_design::current::{size, space, text};
use starbase_design::ui::{
    self, BorderButtons, BorderLine, BorderPick, BorderPreview, Dropdown, LineKind, Look, MenuChoice, PreviewPara, PreviewSpan, list_below,
    menu_below,
};
use wordcraft_doc::para::{OBJ, Paragraph};
use wordcraft_doc::props::{Border, BorderStyle, Rgb};
use wordcraft_doc::styles::StyleSheet;
use wordcraft_engine::{Selection, Session};
use wordcraft_ui_egui::{WordApp, dialogs::Dialog};

use crate::borders::{self, Kind, Paint, Patch, Seen, Sides, State, Target, Words};
use crate::shell::target;

/// The window inside its 24 px margins (440 with them).
const WIDTH: f32 = 392.0;
/// The paper's height, and what the rest of the window needs under and above it.
const PAPER: f32 = 172.0;
const PAPER_LEAST: f32 = 96.0;
const REST: f32 = 500.0;
const NOTE_HEIGHT: f32 = 22.0;
/// The document can't say "no background" over a style's: it is stored as white.
const STYLE_FILL: &str = "A style here has a background. None makes it white.";
/// The words of a paragraph the paper looks at (three lines hold fewer).
const EXCERPT: usize = 400;
/// How many selections keep the choice that was applied to them.
const REMEMBER: usize = 50;

const THICKNESS: [f32; 7] = [0.5, 1.0, 1.5, 2.25, 3.0, 4.5, 6.0];
const LINES: [(BorderStyle, LineKind, &str); 4] = [
    (BorderStyle::Single, LineKind::Solid, "Solid"),
    (BorderStyle::Dashed, LineKind::Dashed, "Dashed"),
    (BorderStyle::Dotted, LineKind::Dotted, "Dotted"),
    (BorderStyle::Double, LineKind::Double, "Double"),
];

type Named = ([u8; 3], &'static str);
/// Docs' own two rows (`COLOURS` in shell.rs) and Sheets' row of pale ones.
const COLOURS: [[Named; 10]; 3] = [
    [
        ([0x00, 0x00, 0x00], "Black"),
        ([0x43, 0x43, 0x43], "Dark grey 4"),
        ([0x66, 0x66, 0x66], "Dark grey 3"),
        ([0x99, 0x99, 0x99], "Dark grey 2"),
        ([0xB7, 0xB7, 0xB7], "Dark grey 1"),
        ([0xCC, 0xCC, 0xCC], "Grey"),
        ([0xD9, 0xD9, 0xD9], "Light grey 1"),
        ([0xEF, 0xEF, 0xEF], "Light grey 2"),
        ([0xF3, 0xF3, 0xF3], "Light grey 3"),
        ([0xFF, 0xFF, 0xFF], "White"),
    ],
    [
        ([0x98, 0x00, 0x00], "Dark red"),
        ([0xFF, 0x00, 0x00], "Red"),
        ([0xFF, 0x99, 0x00], "Orange"),
        ([0xFF, 0xFF, 0x00], "Yellow"),
        ([0x00, 0xFF, 0x00], "Green"),
        ([0x00, 0xFF, 0xFF], "Cyan"),
        ([0x4A, 0x86, 0xE8], "Light blue"),
        ([0x00, 0x00, 0xFF], "Blue"),
        ([0x99, 0x00, 0xFF], "Purple"),
        ([0xFF, 0x00, 0xFF], "Magenta"),
    ],
    [
        ([0xE6, 0xB8, 0xAF], "Pale brick"),
        ([0xF4, 0xCC, 0xCC], "Pale red"),
        ([0xFC, 0xE5, 0xCD], "Pale orange"),
        ([0xFF, 0xF2, 0xCC], "Pale yellow"),
        ([0xD9, 0xEA, 0xD3], "Pale green"),
        ([0xD0, 0xE0, 0xE3], "Pale cyan"),
        ([0xC9, 0xDA, 0xF8], "Pale blue"),
        ([0xCF, 0xE2, 0xF3], "Pale sky blue"),
        ([0xD9, 0xD2, 0xE9], "Pale purple"),
        ([0xEA, 0xD1, 0xDC], "Pale magenta"),
    ],
];

/// The document, its revision and the selection a reading belongs to.
type Key = (u64, u64, Selection);

#[derive(Default)]
pub struct BordersWindow {
    open: Option<Open>,
    /// It closed in the last frame: now the page can have the keyboard back.
    closed: bool,
    /// The switch's choice that was applied to a selection, so the window opens on it again.
    applied: Vec<((u64, Selection), Kind)>,
}

struct Open {
    /// The Page border window.
    page: bool,
    /// The part of "Apply to" the person chose; `None`: the one that comes first.
    kind: Option<Kind>,
    /// Page border: every section.
    whole: bool,
    patch: Patch,
    key: Key,
    shown: Shown,
    /// The text changed under the window, and Apply waits for another look.
    stale: bool,
    /// The colour being mixed, and whether it is the background's.
    custom: Option<(bool, Color32)>,
}

/// What the window shows: read anew when the document, the selection or a choice changes.
#[derive(Default)]
struct Shown {
    /// The parts of the switch (one or none: no switch) and the chosen one.
    parts: Vec<String>,
    part: usize,
    kind: Option<Kind>,
    words: bool,
    /// Before and after the change.
    now: Option<State>,
    next: Option<State>,
    changes: bool,
    /// Whether Remove all has something to do.
    removable: bool,
    print: String,
    paper: BorderPreview,
    note: Option<(String, Option<&'static str>)>,
}

/// What was clicked in a frame.
enum Act {
    Part(usize),
    Border(BorderPick),
    Line(BorderStyle),
    Width(f32),
    Colour(bool, Paint),
    Mix(bool),
    WordBoxes,
    RemoveAll,
    Cancel,
    Apply,
}

impl BordersWindow {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Opens on what the selection has now.
    pub fn open(&mut self, app: &mut WordApp, page: bool) {
        borders::install(&mut app.session);
        let key = key(&app.session);
        let kind = self.applied.iter().find(|(k, _)| *k == (key.0, key.2.clone())).map(|(_, kind)| *kind);
        // The sections' borders differ: a change for all of them must be asked for.
        let whole = page && {
            let all = borders::page_sections(&mut app.session, true);
            let all = borders::page_borders(&app.session.doc, &all);
            all.windows(2).all(|w| w[0] == w[1])
        };
        let mut o = Open { page, kind, whole, patch: Patch::default(), key, shown: Shown::default(), stale: false, custom: None };
        o.read(app);
        self.open = Some(o);
    }

    /// WordCraft's own window for this, by any way that still leads to it: ours opens instead.
    pub fn instead_of_wordcrafts(&mut self, app: &mut WordApp) {
        if let Some(Dialog::Borders { form }) = &app.dialog {
            let page = form.tab == 1;
            app.dialog = None;
            self.open(app, page);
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
        let now = key(&app.session);
        if o.key.0 != now.0 {
            // Another document is open now: these choices were made for the one before.
            (self.open, self.closed) = (None, true);
            ctx.request_repaint();
            return keep_keys(ctx);
        }
        // A click made on what was there until this frame: Apply waits for another look.
        let mut unseen = false;
        if o.key != now {
            let before = std::mem::take(&mut o.shown.print);
            o.key = now;
            o.read(app);
            unseen = o.shown.print != before;
            if unseen {
                o.stale = true;
            }
        }
        // Read before the lists see this frame's Enter: choosing in a list closes it.
        let list_open = egui::Popup::is_any_open(ctx);
        let look = Look::pick(crate::theme::is_dark());
        let allowed = app.session.why_disabled(if o.page { "design.pageBorders" } else { "para.borders" }).is_none();
        let mut acts = Vec::new();
        let mixing = o.custom.is_some();
        let title = if o.page { "Page border" } else { "Borders and shading" };
        let out = ui::pick_dialog(ctx, look, "borders", WIDTH, title, "", |ui| o.body(ui, look, allowed, &mut acts));
        target(ctx, "borders:window", out.rect);
        let on_switch = out.inner;
        if !mixing && !list_open && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            // A button that has the keyboard answers Enter itself.
            let elsewhere = ctx.memory(|m| m.focused()).is_some() && !on_switch;
            if !elsewhere && allowed && o.shown.changes {
                acts.push(Act::Apply);
            }
        }
        if out.dismiss && !mixing {
            acts.push(Act::Cancel);
        }
        o.mix(ctx, look, &mut acts);
        let mut close = false;
        for act in acts {
            match act {
                Act::Cancel => close = true,
                Act::Apply if close || unseen => {}
                Act::Apply => close = self.applied_now(app),
                act => {
                    if let Some(o) = &mut self.open {
                        o.act(app, act);
                    }
                }
            }
        }
        if close {
            // The page takes the keyboard back in the next frame: in this one the window still holds it.
            (self.open, self.closed) = (None, true);
            ctx.request_repaint();
        }
        keep_keys(ctx);
    }

    /// Apply: whether the window closes.
    fn applied_now(&mut self, app: &mut WordApp) -> bool {
        let Some(o) = &mut self.open else { return true };
        let (id, mut params) = if o.page {
            (borders::APPLY_PAGE, json!({ "whole": o.whole, "patch": o.patch }))
        } else {
            (borders::APPLY, json!({ "target": o.shown.kind, "patch": o.patch }))
        };
        let again = params.clone();
        params["expect"] = json!(o.shown.print);
        if let Err(e) = app.run(id, params) {
            log::warn!("{id}: {e}");
            o.read(app);
            o.stale = true;
            app.status(e);
            return false;
        }
        // Repeat (F4) makes this change somewhere else, where the text is another.
        app.session.last_command = Some((id.into(), again));
        if let Some(kind) = o.shown.kind {
            let at = (o.key.0, o.key.2.clone());
            self.applied.retain(|(k, _)| *k != at);
            self.applied.insert(0, (at, kind));
            self.applied.truncate(REMEMBER);
        }
        true
    }

    /// For the test hook.
    pub fn state(&self) -> Value {
        let Some(o) = &self.open else { return Value::Null };
        let s = &o.shown;
        let next = s.next.as_ref();
        json!({
            "page": o.page, "parts": s.parts, "part": s.part, "apply": s.changes,
            "note": s.note.as_ref().map(|(n, _)| n), "sides": next.map(|n| n.sides.map(|x| format!("{x:?}"))),
            "line": next.map(|n| format!("{:?}", n.line)), "width": next.map(|n| format!("{:?}", n.width)),
            "color": next.map(|n| format!("{:?}", n.color)), "background": next.map(|n| format!("{:?}", n.background)),
            "wordBoxes": next.map(|n| n.word_boxes.clone()), "mixing": o.custom.is_some(),
        })
    }
}

/// The keys of this frame are the window's: none reaches the document.
pub(crate) fn keep_keys(ctx: &Context) {
    ctx.input_mut(|i| {
        use egui::Event::{Copy, Cut, Ime, Key, Paste, Text};
        i.events.retain(|e| !matches!(e, Key { .. } | Text(_) | Paste(_) | Copy | Cut | Ime(_)));
    });
}

/// "This section", with the pages that get its border.
fn this_section(s: &mut Session) -> String {
    let here = borders::page_sections(s, false);
    let pages: Vec<usize> = s.layout().pages.iter().zip(1..).filter(|(p, _)| here.contains(&p.section)).map(|(_, n)| n).collect();
    match pages[..] {
        [] => "This section".into(),
        [one] => format!("This section, page {one}"),
        [first, .., last] => format!("This section, pages {first} to {last}"),
    }
}

fn key(s: &Session) -> Key {
    (s.document_id(), s.rev(), s.sel.clone())
}

impl Open {
    fn act(&mut self, app: &mut WordApp, act: Act) {
        self.stale = false;
        match act {
            Act::Part(i) if self.page => self.whole = i == 0,
            Act::Part(i) => self.kind = borders::targets(&app.session).list.get(i).map(|t| t.kind),
            Act::Border(BorderPick::None) => (self.patch.all, self.patch.sides) = (Some(false), [None; 4]),
            Act::Border(BorderPick::Box) => (self.patch.all, self.patch.sides) = (Some(true), [None; 4]),
            Act::Border(BorderPick::Side(i)) => {
                let on = self.shown.next.as_ref().is_some_and(|n| n.own_sides[i] == Seen::One(true));
                self.patch.sides[i] = Some(!on);
            }
            Act::Line(l) => self.patch.line = Some(l),
            Act::Width(w) => self.patch.width = Some(w),
            Act::Colour(true, c) => self.patch.background = Some(c),
            Act::Colour(false, c) => self.patch.color = Some(c),
            Act::Mix(background) => {
                let seen = self.shown.next.as_ref().and_then(|n| if background { n.background.one() } else { n.color.one() }).flatten();
                self.custom = Some((background, seen.map_or(Color32::WHITE, paint)));
            }
            Act::WordBoxes => self.patch.word_boxes = !self.patch.word_boxes,
            Act::RemoveAll if self.page => self.patch = Patch { all: Some(false), ..Patch::default() },
            Act::RemoveAll => self.patch = Patch::remove_all(),
            Act::Cancel | Act::Apply => {}
        }
        self.read(app);
    }

    /// Reads the document and works out what the choices so far would do.
    fn read(&mut self, app: &mut WordApp) {
        self.shown = if self.page { self.read_page(app) } else { self.read_text(app) };
    }

    fn read_text(&self, app: &WordApp) -> Shown {
        let s = &app.session;
        let styles = &s.doc.styles;
        let all = borders::targets(s);
        let part = all.pick(self.kind);
        let Some(t) = all.list.get(part) else { return Shown::default() };
        let words = t.words.as_ref();
        let before = borders::paragraphs(&s.doc, t);
        let mut after = before.clone();
        borders::change(styles, &mut after, words, &self.patch);
        let mut bare = after.clone();
        borders::change(styles, &mut bare, words, &Patch::remove_all());
        let now = borders::state(styles, &before, words);
        let next = borders::state(styles, &after, words);
        let boxes = if words.is_none() && self.patch.border() { borders::boxes_left(styles, &before, &self.patch) } else { Vec::new() };
        let note = self.note(styles, t, &after, &boxes, &next);
        Shown {
            parts: if all.list.len() > 1 { all.list.iter().map(|t| t.label.clone()).collect() } else { Vec::new() },
            part,
            kind: Some(t.kind),
            words: words.is_some(),
            changes: before != after,
            removable: bare != after,
            print: borders::fingerprint(&s.doc, t),
            paper: paper(styles, t, &after),
            note,
            now: Some(now),
            next: Some(next),
        }
    }

    fn read_page(&self, app: &mut WordApp) -> Shown {
        let sections = borders::page_sections(&mut app.session, self.whole);
        let many = app.session.doc.sections().len() > 1;
        let before = borders::page_borders(&app.session.doc, &sections);
        let mut after = before.clone();
        borders::change_page(&mut after, &self.patch);
        let next = borders::page_state(&after);
        let first = after.first().copied().flatten().unwrap_or_default();
        let note = next.borders_differ.then(|| ("These sections have different page borders.".to_string(), None));
        Shown {
            parts: if many { vec!["Whole document".into(), this_section(&mut app.session)] } else { Vec::new() },
            part: usize::from(!self.whole),
            changes: before != after,
            removable: !next.all_off(),
            print: borders::page_fingerprint(&before),
            paper: BorderPreview { page: Some([first.top, first.bottom, first.left, first.right].map(drawn)), ..BorderPreview::default() },
            note,
            now: Some(borders::page_state(&before)),
            next: Some(next),
            ..Shown::default()
        }
    }

    /// The one line under the preview: the first of these that is true.
    fn note(&self, styles: &StyleSheet, t: &Target, after: &[Paragraph], boxes: &[String], next: &State) -> Option<(String, Option<&'static str>)> {
        let plain = |s: &str| Some((s.to_string(), None));
        // None is about the paragraph; after it only a new side makes the boxes worth a line.
        if !boxes.is_empty() && (self.patch.all != Some(false) || !next.all_off()) {
            let gone = self.patch.word_boxes;
            return Some(match (boxes, gone) {
                ([one], false) => (format!("The box around “{}” stays.", short(one)), Some("Remove it")),
                ([one], true) => (format!("The box around “{}” will be removed.", short(one)), Some("Keep it")),
                (more, false) => (format!("{} boxes around words stay.", more.len()), Some("Remove them")),
                (more, true) => (format!("{} boxes around words will be removed.", more.len()), Some("Keep them")),
            });
        }
        let indents = |p: &Paragraph| {
            let r = styles.resolve_para(&p.props);
            (r.indent_left, r.indent_right)
        };
        let apart = t.spots.windows(2).zip(after.windows(2)).any(|(at, p)| borders::follows(&at[0], &at[1]) && indents(&p[0]) != indents(&p[1]));
        if self.patch.all == Some(true) && t.words.is_none() && apart {
            return plain("Paragraphs with different indents get separate boxes.");
        }
        if next.between {
            return plain("Word also shows lines between these paragraphs.");
        }
        if t.words.is_none() && next.borders_differ {
            return plain("These paragraphs have different borders.");
        }
        if next.background == Seen::Mixed {
            return plain(if t.words.is_some() { "These words have different backgrounds." } else { "These paragraphs have different backgrounds." });
        }
        if t.words.is_none() && t.spots.iter().all(|(_, path)| path.cell().is_some()) {
            return plain("This goes around the text, inside the cell.");
        }
        None
    }

    /// Everything under the title; whether the switch has the keyboard.
    fn body(&self, ui: &mut Ui, look: &Look, allowed: bool, acts: &mut Vec<Act>) -> bool {
        ui::shared_style(ui);
        ui.spacing_mut().item_spacing = vec2(space::S, 0.0);
        let mut on_switch = false;
        let mut used = REST;
        if self.shown.parts.len() > 1 {
            label(ui, look, "Apply to");
            let parts: Vec<&str> = self.shown.parts.iter().map(String::as_str).collect();
            let (picked, all) = ui::segmented(ui, look, &parts, self.shown.part, &[]);
            for (i, r) in all.iter().enumerate() {
                target(ui.ctx(), &format!("borders:part:{i}"), r.rect);
                on_switch |= r.has_focus();
            }
            acts.extend(picked.map(Act::Part));
            ui.add_space(space::M);
            used += 18.0 + size::BUTTON_HEIGHT + space::M;
        }
        if self.shown.next.as_ref().is_some_and(|n| n.style_fill) {
            used += NOTE_HEIGHT;
        }
        let room = ui.ctx().content_rect().height() - used;
        let paper = ui::border_preview(ui, look, room.clamp(PAPER_LEAST, PAPER), &self.shown.paper);
        target(ui.ctx(), "borders:paper", paper.response.rect);
        for (i, r) in paper.boxes.iter().enumerate() {
            target(ui.ctx(), &format!("borders:paper:{i}"), *r);
        }
        self.note_line(ui, look, acts);
        label(ui, look, "Border");
        self.border_row(ui, look, acts);
        ui.add_space(space::M);
        self.fields(ui, look, acts);
        self.footer(ui, look, allowed, acts);
        on_switch
    }

    /// Its room is always kept, so nothing under it moves.
    fn note_line(&self, ui: &mut Ui, look: &Look, acts: &mut Vec<Act>) {
        ui.add_space(space::XS);
        let stale = Some(("The text has changed. Check the preview and save again.".to_string(), None));
        let note = if self.stale { &stale } else { &self.shown.note };
        ui.allocate_ui_with_layout(vec2(WIDTH, NOTE_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_size(vec2(WIDTH, NOTE_HEIGHT));
            let Some((words, action)) = note else { return };
            let r = ui.label(RichText::new(words).size(text::LIST_META).color(look.text));
            target(ui.ctx(), "borders:note", r.rect);
            if let Some(action) = action {
                let font = ui::ui_font(ui.style(), text::LIST_META);
                let r = ui.add(ui::text_button(look, action).font(font).min_size(vec2(0.0, NOTE_HEIGHT)).exact_height(NOTE_HEIGHT));
                target(ui.ctx(), "borders:note:action", r.rect);
                if r.clicked() {
                    acts.push(Act::WordBoxes);
                }
            }
        });
        ui.add_space(space::S);
    }

    fn border_row(&self, ui: &mut Ui, look: &Look, acts: &mut Vec<Act>) {
        let Some(next) = &self.shown.next else { return };
        let all = next.all_on();
        // Four lit sides are a box: then only Box is lit.
        let sides = next.sides.map(|s| !all && s == Seen::One(true));
        let lit = BorderButtons { none: next.all_off(), all, sides: (!self.shown.words).then_some(sides) };
        let (picked, buttons) = ui::border_buttons(ui, look, &lit);
        for (name, r) in &buttons {
            target(ui.ctx(), &format!("borders:{}", name.to_lowercase()), r.rect);
        }
        acts.extend(picked.map(Act::Border));
    }

    fn fields(&self, ui: &mut Ui, look: &Look, acts: &mut Vec<Act>) {
        let Some(next) = &self.shown.next else { return };
        let on = !next.all_off();
        ui.horizontal_top(|ui| {
            field(ui, look, "Line", 124.0, on, |ui, w| self.line_field(ui, look, w, next, acts));
            field(ui, look, "Thickness", 104.0, on, |ui, w| self.width_field(ui, look, w, next, acts));
            field(ui, look, "Colour", 148.0, on, |ui, w| {
                let shown = if on { next.color } else { Seen::One(self.patch.color.and_then(Paint::rgb)) };
                colour_field(ui, look, w, &ColourField { name: "Colour", none: "Automatic", shown, background: false }, acts);
            });
        });
        if !self.page {
            ui.add_space(space::M);
            field(ui, look, "Background", 236.0, true, |ui, w| {
                let shown = if next.background == Seen::Nothing { Seen::One(None) } else { next.background };
                colour_field(ui, look, w, &ColourField { name: "Background", none: "None", shown, background: true }, acts);
            });
            if next.style_fill {
                ui.add_space(space::XS);
                let r = ui.label(RichText::new(STYLE_FILL).size(text::LIST_META).color(look.dim));
                target(ui.ctx(), "borders:style-background", r.rect);
            }
        }
    }

    fn line_field(&self, ui: &mut Ui, look: &Look, width: f32, next: &State, acts: &mut Vec<Act>) {
        let shown = if next.line == Seen::Nothing { Seen::One(self.patch.line.unwrap_or(BorderStyle::Single)) } else { next.line };
        let button = match shown.one() {
            Some(s) => Dropdown::field(look, line_name(s), width).line(line_kind(s)).name(format!("Line: {}", line_name(s))),
            None => Dropdown::field(look, "Mixed", width).name("Line: Mixed"),
        };
        let r = ui.add(button);
        target(ui.ctx(), "borders:line", r.rect);
        // The file's own line, if it has another, stays a choice.
        let own = self.shown.now.as_ref().and_then(|n| n.line.one()).filter(|s| LINES.iter().all(|(l, ..)| l != s));
        let mut list: Vec<BorderStyle> = LINES.iter().map(|(s, ..)| *s).collect();
        list.extend(own);
        menu_below(ui, &r, None, |ui| {
            ui::shared_style(ui);
            let rows: Vec<_> = list.iter().map(|s| (line_kind(*s), line_name(*s))).collect();
            let (picked, all) = ui::line_choices(ui, look, &rows, list.iter().position(|s| shown.one() == Some(*s)));
            for ((_, name), r) in rows.iter().zip(&all) {
                target(ui.ctx(), &format!("borders:line:{name}"), r.rect);
            }
            acts.extend(picked.and_then(|i| list.get(i)).map(|s| Act::Line(*s)));
        });
    }

    fn width_field(&self, ui: &mut Ui, look: &Look, width: f32, next: &State, acts: &mut Vec<Act>) {
        let shown = if next.width == Seen::Nothing { Seen::One(self.patch.width.unwrap_or(1.0)) } else { next.width };
        let word = shown.one().map_or("Mixed".into(), points);
        let r = ui.add(Dropdown::field(look, word.as_str(), width).name(format!("Thickness: {word}")));
        target(ui.ctx(), "borders:width", r.rect);
        let mut list = THICKNESS.to_vec();
        if let Some(own) = self.shown.now.as_ref().and_then(|n| n.width.one()).filter(|w| !list.contains(w)) {
            list.push(own);
            list.sort_by(f32::total_cmp);
        }
        list_below(ui, &r, |ui| {
            ui::shared_style(ui);
            let rows = list.iter().map(|w| MenuChoice::new(&points(*w), "", shown.one() == Some(*w))).collect();
            for (w, r) in list.iter().zip(ui::menu_choices(ui, look, rows)) {
                target(ui.ctx(), &format!("borders:width:{w}"), r.rect);
                if r.clicked() {
                    acts.push(Act::Width(*w));
                }
            }
        });
    }

    fn footer(&self, ui: &mut Ui, look: &Look, allowed: bool, acts: &mut Vec<Act>) {
        // Shared words (design's blocks_check): a button says what it does, so Save and not Apply.
        let words = ["Cancel", "Save"];
        let apply = allowed && self.shown.changes;
        let buttons = if self.shown.removable {
            let (left, buttons) = ui::dialog_footer_left_with(ui, look, ui::text_button(look, "Remove all"), &words, apply);
            target(ui.ctx(), "borders:remove-all", left.rect);
            if left.clicked() {
                acts.push(Act::RemoveAll);
            }
            buttons
        } else {
            ui::dialog_footer(ui, look, &words, apply)
        };
        for (r, (name, act)) in buttons.iter().zip([("cancel", Act::Cancel), ("save", Act::Apply)]) {
            target(ui.ctx(), &format!("borders:{name}"), r.rect);
            if r.clicked() {
                acts.push(act);
            }
        }
    }

    /// The Custom colour window over this one.
    fn mix(&mut self, ctx: &Context, look: &Look, acts: &mut Vec<Act>) {
        let Some((background, mut c)) = self.custom else { return };
        let out = ui::pick_dialog(ctx, look, "borders_colour", 280.0, "Custom colour", "", |ui| {
            // egui's own control, in egui's own letters: ours have no sign for its Copy button.
            ui.scope(|ui| {
                ui.reset_style();
                egui::widgets::color_picker::color_picker_color32(ui, &mut c, egui::widgets::color_picker::Alpha::Opaque);
            });
            ui::shared_style(ui);
            let buttons = ui::dialog_footer(ui, look, &["Cancel", "Choose"], true);
            target(ui.ctx(), "borders:mix:cancel", buttons[0].rect);
            target(ui.ctx(), "borders:mix:choose", buttons[1].rect);
            (buttons[0].clicked(), buttons[1].clicked())
        });
        let (cancel, choose) = out.inner;
        self.custom = Some((background, c));
        if choose || ctx.input(|i| i.key_pressed(egui::Key::Enter)) && ctx.memory(|m| m.focused()).is_none() {
            acts.push(Act::Colour(background, Paint::Is(Rgb(c.r(), c.g(), c.b()))));
            self.custom = None;
        } else if cancel || out.dismiss {
            self.custom = None;
        }
    }
}

pub(crate) fn label(ui: &mut Ui, look: &Look, words: &str) {
    ui.label(RichText::new(words).size(text::NOTE).color(look.dim));
    ui.add_space(space::XS);
}

/// A dim name over a field `width` wide.
pub(crate) fn field(ui: &mut Ui, look: &Look, name: &str, width: f32, enabled: bool, draw: impl FnOnce(&mut Ui, f32)) {
    ui.vertical(|ui| {
        ui.set_width(width);
        label(ui, look, name);
        ui.add_enabled_ui(enabled, |ui| draw(ui, width));
    });
}

/// The Colour or the Background field, and what it calls having no colour of its own.
struct ColourField {
    name: &'static str,
    none: &'static str,
    shown: Seen<Option<Rgb>>,
    background: bool,
}

fn colour_field(ui: &mut Ui, look: &Look, width: f32, f: &ColourField, acts: &mut Vec<Act>) {
    let ColourField { name, none, shown, background } = *f;
    let word = match shown.one() {
        Some(Some(c)) => colour_name(c),
        Some(None) => none.to_string(),
        None => "Mixed".into(),
    };
    let button = Dropdown::field(look, word.as_str(), width).name(format!("{name}: {word}"));
    let r = ui.add(match shown.one() {
        Some(Some(c)) => button.dot(look, paint(c)),
        // Automatic is the text's black.
        Some(None) if !background => button.dot(look, Color32::BLACK),
        _ => button,
    });
    let id = name.to_lowercase();
    target(ui.ctx(), &format!("borders:{id}"), r.rect);
    menu_below(ui, &r, None, |ui| {
        ui::shared_style(ui);
        // As wide as the colours; a menu row takes all the width it can get.
        ui.set_width(ui::colour_grid_width(COLOURS.iter().map(|row| row.len()).max().unwrap_or(0)));
        let first = ui::menu_choices(ui, look, vec![MenuChoice::new(none, "", shown.one() == Some(None))]);
        for r in &first {
            target(ui.ctx(), &format!("borders:{id}:{none}"), r.rect);
            if r.clicked() {
                acts.push(Act::Colour(background, Paint::None));
            }
        }
        ui.add_space(space::XS);
        let rows: Vec<&[Named]> = COLOURS.iter().map(|row| row.as_slice()).collect();
        let (picked, all) = ui::colour_grid(ui, look, &rows, shown.one().flatten().map(|Rgb(r, g, b)| [r, g, b]));
        for ((_, name), r) in COLOURS.iter().flatten().zip(&all) {
            target(ui.ctx(), &format!("borders:{id}:{name}"), r.rect);
        }
        if let Some([r, g, b]) = picked {
            acts.push(Act::Colour(background, Paint::Is(Rgb(r, g, b))));
        }
        ui.add_space(space::XS);
        let more = ui::menu_choices(ui, look, vec![MenuChoice::new("Custom colour", "", false)]);
        for r in &more {
            target(ui.ctx(), &format!("borders:{id}:custom"), r.rect);
            if r.clicked() {
                acts.push(Act::Mix(background));
            }
        }
    });
}

// ----- Words and drawings for what the document has -----

fn line_kind(s: BorderStyle) -> LineKind {
    match s {
        BorderStyle::Dashed => LineKind::Dashed,
        BorderStyle::Dotted => LineKind::Dotted,
        BorderStyle::Double => LineKind::Double,
        BorderStyle::Triple => LineKind::Triple,
        BorderStyle::DotDash => LineKind::DashDot,
        BorderStyle::Wave => LineKind::Wavy,
        // The page draws Word's lines of thin and thick strokes as one line too.
        _ => LineKind::Solid,
    }
}

fn line_name(s: BorderStyle) -> &'static str {
    match s {
        BorderStyle::Thick => "Thick",
        BorderStyle::Triple => "Triple",
        BorderStyle::DotDash => "Dot dash",
        BorderStyle::Wave => "Wavy",
        s => LINES.iter().find(|(l, ..)| *l == s).map_or("Thin and thick", |(_, _, name)| name),
    }
}

fn points(w: f32) -> String {
    let w = (w * 100.0).round() / 100.0;
    format!("{w} pt")
}

fn colour_name(c: Rgb) -> String {
    COLOURS.iter().flatten().find(|(rgb, _)| *rgb == [c.0, c.1, c.2]).map_or_else(|| format!("#{}", c.hex()), |(_, n)| (*n).to_string())
}

fn paint(c: Rgb) -> Color32 {
    ui::data_colour([c.0, c.1, c.2])
}

fn drawn(b: Option<Border>) -> Option<BorderLine> {
    let b = b.filter(Border::is_visible)?;
    // Points to pixels, as at 100 %.
    Some(BorderLine { kind: line_kind(b.style), width: b.width * 96.0 / 72.0, colour: b.color.map_or(Color32::BLACK, paint) })
}

/// A few words, cut where a sentence would get too long for its line.
fn short(words: &str) -> String {
    const MOST: usize = 22;
    if words.chars().count() <= MOST {
        return words.into();
    }
    let cut: String = words.chars().take(MOST).collect();
    format!("{}…", cut.trim_end())
}

/// The target's first paragraphs as they will look.
fn paper(styles: &StyleSheet, t: &Target, after: &[Paragraph]) -> BorderPreview {
    let mut paras = Vec::new();
    for (i, p) in after.iter().take(3).enumerate() {
        let joined = matches!((t.spots.get(i..i + 2), after.get(i + 1)), (Some([a, b]), Some(next)) if borders::follows(a, b) && borders::joined(styles, p, next));
        let shown = styles.resolve_para(&p.props).borders.unwrap_or_default();
        let sides: Sides = [shown.top, shown.bottom, shown.left, shown.right];
        paras.push(PreviewPara {
            spans: spans(styles, p, t.words.as_ref()),
            sides: sides.map(drawn),
            fill: borders::para_fill(styles, p).map(paint),
            joined,
        });
    }
    BorderPreview { more: after.len().saturating_sub(paras.len()), paras, page: None }
}

/// The words of `p`, from its start or from a little before the chosen ones.
fn spans(styles: &StyleSheet, p: &Paragraph, words: Option<&Words>) -> Vec<PreviewSpan> {
    let mut from = 0;
    if let Some(w) = words {
        // At most a line of what stands before them.
        let before = p.text.get(..w.edge.start).unwrap_or_default();
        if let Some((cut, _)) = before.char_indices().rev().nth(40) {
            from = before.get(cut..).and_then(|t| t.find(' ')).map_or(cut, |i| cut + i + 1);
        }
    }
    let mut out = Vec::new();
    if from > 0 {
        out.push(PreviewSpan { text: "… ".into(), ..PreviewSpan::default() });
    }
    let mut left = EXCERPT;
    for (r, c) in p.run_ranges() {
        if r.end <= from || left == 0 {
            continue;
        }
        let text: String = p.text.get(r.start.max(from)..r.end).unwrap_or_default().chars().filter(|c| *c != OBJ).take(left).collect();
        let text = text.replace(|c: char| c.is_control(), " ");
        left -= text.chars().count().min(left);
        let shown = styles.resolve_char(p.props.style.as_deref(), c);
        out.push(PreviewSpan { text, line: drawn(shown.border), fill: borders::char_fill(styles, p.props.style.as_deref(), c).map(paint) });
    }
    // Neighbours that look the same are one box.
    out.retain(|s| !s.text.is_empty());
    out.dedup_by(|b, a| {
        let same = a.line == b.line && a.fill == b.fill;
        if same {
            a.text.push_str(&b.text);
        }
        same
    });
    out
}
