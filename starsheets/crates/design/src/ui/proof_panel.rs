//! The Spelling and grammar panel (card 621), drawn in the shared side panel from plain data: one marked
//! mistake with its sentence, what could be meant, and what to do with it. The app says what is shown
//! ([`ProofView`]) and does what is asked ([`ProofAct`]); nothing here knows a document or a language.
//!
//! The keyboard is the panel's own while one of its rows or its field has it: [`proof_keys`] runs before the
//! app reads its keys, so that a letter typed on a row never lands in the text behind the panel.
//! One press does one thing: a held key and the second click of a double click do nothing, and neither does
//! a key or click that was meant for the mistake shown before.

use super::*;
use crate::half_written::WindowField;
use egui::text::{CCursor, CCursorRange};
use egui::{Event, Id, Key};
use std::ops::Range;

/// The panel's name for its remembered width and its close button.
pub const PROOF_PANEL_ID: &str = "docs-spelling";
pub const PROOF_PANEL_TITLE: &str = "Spelling and grammar";
/// The arrows' names here.
pub const MISTAKE_TIPS: [&str; 2] = ["Previous mistake", "Next mistake"];
/// So many suggestions show at first; the rest come with "More suggestions".
const FIRST_FEW: usize = 6;
/// Characters of the sentence shown on each side of the marked words.
const AROUND: usize = 55;
/// A longer word is shortened in the middle.
const LONG_WORD: usize = 60;
/// The waves on the panel's dark sentence box; on light paper they are the page's own.
const WAVE_DARK: [Color32; 2] = [Color32::from_rgb(0xEE, 0x6A, 0x6A), Color32::from_rgb(0x8A, 0xB4, 0xF8)];
const WAVE_GRAMMAR: Color32 = Color32::from_rgb(0x4A, 0x86, 0xE8);

/// One thing the words could be changed to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProofSuggestion {
    /// What the row says: the words, or `Remove "the"` where the words would go.
    pub label: String,
    /// What is put in the text.
    pub words: String,
}

/// The marked words the cursor is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProofFinding {
    /// Which finding this is: another number means another finding, and everything typed or picked for the
    /// one before is gone.
    pub key: u64,
    pub heading: String,
    /// The sentence as the checker read it, and the marked words in it (bytes).
    pub sentence: String,
    pub marked: Range<usize>,
    /// The marked words as the text has them.
    pub words: String,
    pub suggestions: Vec<ProofSuggestion>,
    /// A grammar finding has only Ignore.
    pub grammar: bool,
    /// The language the words are marked as: its tag, and its name for people.
    pub lang: String,
    pub lang_name: String,
    /// The place in the count and the count, once everything is checked.
    pub at: Option<(usize, usize)>,
    /// What Ignore, Ignore all and Add to dictionary say about themselves.
    pub hints: [String; 3],
}

/// Why not everything could be checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProofGap {
    Language,
    Grammar,
    Dictionary,
    TooLong,
}

/// Which part of the document was gone through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProofPart {
    /// There is only one.
    #[default]
    Whole,
    /// The text, while there are notes, headers or text boxes too.
    Main,
    /// One of those.
    Aside,
}

/// What the panel shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProofView {
    Finding(Box<ProofFinding>),
    /// The cursor is on no marked word, and there are some: how many, once that is known.
    Elsewhere {
        left: Option<usize>,
    },
    Checking,
    Finished {
        ignored: usize,
        gap: Option<ProofGap>,
        part: ProofPart,
    },
    NoText,
}

/// What was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProofAct {
    /// To the mistake before (-1) or after (1) this one.
    Step(i64),
    /// Put these words in place of the marked ones of the finding with this key.
    Change(u64, String),
    Ignore(u64),
    IgnoreAll(u64),
    AddToDictionary(u64),
    Undo,
    Redo,
    Close,
}

/// The panel's icons, from the app's own set.
#[derive(Clone, Default)]
pub struct ProofIcons {
    pub up: Option<egui::Image<'static>>,
    pub down: Option<egui::Image<'static>>,
    pub ignore: Option<egui::Image<'static>>,
    pub add: Option<egui::Image<'static>>,
    pub check: Option<egui::Image<'static>>,
}

/// The things in the panel the keyboard can be on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProofStop {
    Suggestion(usize),
    More,
    Field,
    Change,
    Ignore,
    IgnoreAll,
    Add,
    /// The one button of a page without a finding: Continue or Done.
    Main,
    Close,
    Previous,
    Next,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    Press(ProofStop),
    Undo,
    Redo,
    Next,
    Close,
}

/// What is typed, picked and focused in the panel.
#[derive(Default)]
pub struct ProofState {
    /// Goes up with every other finding shown.
    turn: u64,
    /// What was drawn last: a finding, or which page without one.
    shown: Option<Shown>,
    typed: String,
    words: String,
    more: bool,
    picked: usize,
    /// The panel has the keyboard, on `stop`.
    holds: bool,
    stop: Option<ProofStop>,
    /// The keyboard goes to the first thing to do at the next drawing.
    take: bool,
    /// The whole field is selected, or the cursor is put behind what is in it, once it has the keyboard.
    enter: Option<Enter>,
    field_had: bool,
    asked: Option<Asked>,
    /// The turn that was on screen when the pointer went down.
    pressed_on: Option<u64>,
    /// What was drawn last, in the order Tab goes through it.
    stops: Vec<(ProofStop, Id)>,
    rect: Option<Rect>,
    /// The keyboard went to this: it is scrolled into sight as it is drawn.
    show: Option<ProofStop>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    Finding(u64),
    Elsewhere,
    Checking,
    Finished,
    NoText,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Enter {
    All,
    /// By pointer: all of it, unless some of it was marked by dragging.
    Pointer,
    End,
}

impl ProofState {
    /// The keyboard goes to the first suggestion (or the field, or the one button) at the next drawing.
    pub fn take_keyboard(&mut self) {
        self.take = true;
    }

    /// Whether the keyboard is on something in the panel.
    pub fn holds_keyboard(&self) -> bool {
        self.holds || self.take
    }

    /// Whether the thing `id` is one of the panel's.
    pub fn owns(&self, id: Id) -> bool {
        self.stops.iter().any(|(_, i)| *i == id)
    }

    /// What the field holds now.
    pub fn typed(&self) -> &str {
        &self.typed
    }

    fn changed(&self) -> bool {
        self.typed != self.words
    }

    fn can_change(&self) -> bool {
        self.changed() && !self.typed.is_empty()
    }

    fn id_of(&self, stop: ProofStop) -> Option<Id> {
        self.stops.iter().find(|(s, _)| *s == stop).map(|(_, id)| *id)
    }

    fn go(&mut self, stop: ProofStop) {
        if let ProofStop::Suggestion(i) = stop {
            self.picked = i;
        }
        if stop == ProofStop::Field && self.stop != Some(ProofStop::Field) {
            self.enter = Some(Enter::All);
        }
        self.stop = Some(stop);
    }

    /// Up (-1) and down (1) through the suggestions.
    fn pick(&mut self, by: i64) {
        let list: Vec<ProofStop> = self.stops.iter().map(|(s, _)| *s).filter(|s| matches!(s, ProofStop::Suggestion(_) | ProofStop::More)).collect();
        let Some(at) = list.iter().position(|s| Some(*s) == self.stop) else { return };
        let to = at.saturating_add_signed(by as isize).min(list.len() - 1);
        self.go(list[to]);
    }

    /// Tab (1) and Shift+Tab (-1): the suggestions are one stop.
    fn tab(&mut self, by: i64) {
        let offer = |s: &ProofStop| matches!(s, ProofStop::Suggestion(_) | ProofStop::More);
        let here = self.stop.filter(offer);
        let entry = here.or(self.stops.iter().map(|(s, _)| *s).find(|s| *s == ProofStop::Suggestion(self.picked)));
        let mut ring: Vec<ProofStop> = entry.into_iter().collect();
        ring.extend(self.stops.iter().map(|(s, _)| *s).filter(|s| !offer(s) && (*s != ProofStop::Change || self.can_change())));
        if ring.is_empty() {
            return;
        }
        let at = ring.iter().position(|s| Some(*s) == self.stop).unwrap_or(0) as i64;
        self.go(ring[(at + by).rem_euclid(ring.len() as i64) as usize]);
    }
}

/// Reads the panel's keys and takes them out of the frame's input; call it before the app reads its own.
/// Does nothing while the keyboard is elsewhere, except that a held F7 stays one press.
pub fn proof_keys(ctx: &egui::Context, st: &mut ProofState) {
    ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Key { key: Key::F7, pressed: true, repeat: true, .. })));
    let focused = ctx.memory(|m| m.focused());
    if ctx.input(|i| i.pointer.any_pressed()) {
        let at = ctx.input(|i| i.pointer.interact_pos());
        st.pressed_on = Some(st.turn);
        // A click elsewhere takes the keyboard along.
        if !at.zip(st.rect).is_some_and(|(p, r)| r.contains(p)) {
            (st.holds, st.take) = (false, false);
            if let Some(id) = focused.filter(|id| st.stops.iter().any(|(_, i)| i == id)) {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
            return;
        }
    }
    if let Some(id) = focused {
        match st.stops.iter().find(|(_, i)| *i == id).map(|(s, _)| *s) {
            Some(s) if st.stop.and_then(|s| st.id_of(s)) != Some(id) || !st.holds => {
                st.holds = true;
                st.stop = Some(s);
                if let ProofStop::Suggestion(i) = s {
                    st.picked = i;
                }
            }
            Some(_) => {}
            None => st.holds = false,
        }
    }
    if !st.holds {
        // The keyboard was sent here and is not here yet: what is typed meanwhile belongs to nobody.
        if st.take {
            ctx.input_mut(|i| i.events.retain(|e| !typing(e)));
        }
        return;
    }
    // The text box reads its own keys once it has the keyboard; until then they are read here.
    let in_box = st.stop == Some(ProofStop::Field) && st.id_of(ProofStop::Field) == focused && focused.is_some();
    let mut events = ctx.input_mut(|i| std::mem::take(&mut i.events));
    events.retain(|e| keep(st, e, in_box));
    ctx.input_mut(|i| {
        events.append(&mut i.events);
        i.events = events;
    });
}

fn typing(e: &Event) -> bool {
    matches!(e, Event::Key { pressed: true, .. } | Event::Text(_) | Event::Paste(_) | Event::Copy | Event::Cut | Event::Ime(_))
}

/// Whether this event goes on to the text box or the document.
fn keep(st: &mut ProofState, e: &Event, in_box: bool) -> bool {
    if !typing(e) {
        return true;
    }
    // One press, one action: whatever comes after it in the same frame was meant for what was on screen.
    if st.asked.is_some() {
        return false;
    }
    let on_field = st.stop == Some(ProofStop::Field);
    match e {
        Event::Key { key, repeat, modifiers, .. } => {
            let own = matches!(key, Key::Enter | Key::Escape | Key::Tab | Key::F7);
            if *repeat {
                return in_box && !own;
            }
            let plain = !modifiers.command && !modifiers.ctrl && !modifiers.alt;
            match key {
                Key::F7 if modifiers.is_none() => st.asked = Some(Asked::Next),
                Key::Escape if on_field && st.changed() => {
                    st.typed.clone_from(&st.words);
                    st.enter = Some(Enter::All);
                }
                Key::Escape => st.asked = Some(Asked::Close),
                Key::Tab if plain => st.tab(if modifiers.shift { -1 } else { 1 }),
                Key::Enter if plain && on_field => st.asked = Some(Asked::Press(ProofStop::Change)),
                Key::Enter if plain => st.asked = st.stop.map(Asked::Press),
                _ if own => {}
                _ if in_box => return true,
                Key::Backspace if on_field => drop(st.typed.pop()),
                Key::Space if plain && !on_field => st.asked = st.stop.map(Asked::Press),
                Key::ArrowUp if plain => st.pick(-1),
                Key::ArrowDown if plain => st.pick(1),
                Key::Z if !on_field && modifiers.command && !modifiers.alt => {
                    st.asked = Some(if modifiers.shift { Asked::Redo } else { Asked::Undo });
                }
                Key::Y if !on_field && modifiers.command && !modifiers.alt && !modifiers.shift => st.asked = Some(Asked::Redo),
                // Save, Print and Find are the app's from anywhere.
                Key::S | Key::P | Key::F if modifiers.command && !modifiers.alt && !modifiers.shift => return true,
                _ => {}
            }
            false
        }
        _ if in_box => true,
        Event::Text(t) | Event::Ime(egui::ImeEvent::Commit(t)) => {
            if on_field {
                st.typed.push_str(t);
            } else if !t.trim().is_empty() && st.id_of(ProofStop::Field).is_some() {
                st.typed.clone_from(t);
                st.stop = Some(ProofStop::Field);
            } else {
                return false;
            }
            st.enter = Some(Enter::End);
            false
        }
        _ => false,
    }
}

/// What [`proof_panel`] did this frame.
pub struct ProofOut {
    pub side: SideOut<()>,
    pub act: Option<ProofAct>,
    /// Where each thing was drawn, for the app's target names.
    pub stops: Vec<(ProofStop, Rect)>,
}

/// What the drawing collects.
struct Draw<'a> {
    st: &'a mut ProofState,
    view: &'a ProofView,
    icons: ProofIcons,
    look: &'a Look,
    dark: bool,
    act: Option<ProofAct>,
    drawn: Vec<(ProofStop, Response)>,
    /// A click counts: it began on what is on screen, and it is not the second one of a double click.
    clicks: bool,
}

/// The panel in `area`, as [`side_panel_on_top`]; `open` is the caller's switch, cleared by the ×, Done
/// and Esc.
pub fn proof_panel(
    ctx: &egui::Context,
    look: &Look,
    area: Rect,
    open: &mut bool,
    st: &mut ProofState,
    view: &ProofView,
    icons: ProofIcons,
) -> ProofOut {
    let dark = ctx.global_style().visuals.dark_mode;
    let shown = match view {
        ProofView::Finding(f) => Shown::Finding(f.key),
        ProofView::Elsewhere { .. } => Shown::Elsewhere,
        ProofView::Checking => Shown::Checking,
        ProofView::Finished { .. } => Shown::Finished,
        ProofView::NoText => Shown::NoText,
    };
    if st.shown != Some(shown) {
        let had = st.shown.is_some();
        st.shown = Some(shown);
        st.turn += 1;
        (st.more, st.picked, st.enter, st.field_had) = (false, 0, None, false);
        st.words = if let ProofView::Finding(f) = view { f.words.clone() } else { String::new() };
        st.typed.clone_from(&st.words);
        // What was pressed was meant for what was here before.
        if had && matches!(st.asked, Some(Asked::Press(_))) {
            st.asked = None;
        }
        // The thing the keyboard was on may be gone; it stays in the panel.
        st.take |= st.holds;
        st.stop = None;
    }
    let double = ctx.input(|i| {
        let p = &i.pointer;
        p.button_double_clicked(egui::PointerButton::Primary) || p.button_triple_clicked(egui::PointerButton::Primary)
    });
    let clicks = st.pressed_on == Some(st.turn) && !double;
    let mut d = Draw { st, view, icons, look, dark, act: None, drawn: Vec::new(), clicks };
    let side = side_panel_on_top(ctx, look, PROOF_PANEL_ID, PROOF_PANEL_TITLE, area, open, |ui| d.body(ui));
    if let Some(r) = &side.close {
        let after = d.drawn.iter().position(|(s, _)| matches!(s, ProofStop::Previous | ProofStop::Next)).unwrap_or(d.drawn.len());
        d.drawn.insert(after, (ProofStop::Close, r.clone()));
    }
    let Draw { st, act, drawn, .. } = d;
    let mut act = act;
    let before: Vec<Id> = st.stops.iter().map(|(_, id)| *id).collect();
    st.stops = drawn.iter().map(|(s, r)| (*s, r.id)).collect();
    st.rect = open.then_some(side.rect);
    match st.asked.take() {
        Some(Asked::Undo) => act = Some(ProofAct::Undo),
        Some(Asked::Redo) => act = Some(ProofAct::Redo),
        Some(Asked::Next) => act = Some(ProofAct::Step(1)),
        Some(Asked::Close | Asked::Press(ProofStop::Close)) => act = Some(ProofAct::Close),
        _ => {}
    }
    if side.close.as_ref().is_some_and(Response::clicked) {
        act = Some(ProofAct::Close);
    }
    if act == Some(ProofAct::Close) {
        *open = false;
    }
    if *open {
        hand_over_keyboard(ctx, st, &drawn, &before);
        ring(ctx, look, st, &drawn);
    } else {
        // Closed: nothing of it keeps the keyboard, and nothing is remembered.
        if let Some(id) = ctx.memory(|m| m.focused()).filter(|id| drawn.iter().any(|(_, r)| r.id == *id)) {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        *st = ProofState::default();
    }
    ProofOut { side, act, stops: drawn.iter().map(|(s, r)| (*s, r.rect)).collect() }
}

/// Puts the keyboard where the panel says it is, and keeps egui's own Tab, arrows and Esc off it.
fn hand_over_keyboard(ctx: &egui::Context, st: &mut ProofState, drawn: &[(ProofStop, Response)], before: &[Id]) {
    let first = drawn.iter().map(|(s, _)| *s).find(|s| matches!(s, ProofStop::Suggestion(0) | ProofStop::Field | ProofStop::Main));
    // Something else took it meanwhile (the find box, a dialog): it stays there, unless a press here asked.
    let elsewhere = ctx.memory(|m| m.focused()).is_some_and(|f| !before.contains(&f) && !drawn.iter().any(|(_, r)| r.id == f));
    if elsewhere && !st.take {
        st.holds = false;
    }
    if std::mem::take(&mut st.take) {
        st.holds = true;
        st.stop = None;
        if let Some(first) = first {
            st.go(first);
        }
    }
    if !st.holds {
        return;
    }
    // A thing that is no longer there hands on to the first one; a page with nothing to press keeps the
    // keyboard too, or the next letter would go into the text.
    let id = st.stop.and_then(|s| st.id_of(s)).or_else(|| {
        st.stop = first.or(Some(ProofStop::Close));
        st.stop.and_then(|s| st.id_of(s))
    });
    let Some(id) = id else { return };
    let filter = egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
    let moved = ctx.memory(|m| m.focused()) != Some(id);
    ctx.memory_mut(|m| {
        if moved {
            m.request_focus(id);
        }
        m.set_focus_lock_filter(id, filter);
    });
    if moved {
        st.show = st.stop;
        ctx.request_repaint();
    }
    if st.stop != Some(ProofStop::Field) {
        st.enter = None;
        return;
    }
    if moved || ctx.input(|i| i.pointer.any_down()) {
        return;
    }
    if let Some(enter) = st.enter.take()
        && let Some(mut t) = egui::text_edit::TextEditState::load(ctx, id)
    {
        let end = CCursor::new(st.typed.chars().count());
        let dragged = enter == Enter::Pointer && t.cursor.char_range().is_some_and(|r| !r.is_empty());
        if !dragged {
            let all = CCursorRange::two(CCursor::new(0), end);
            t.cursor.set_char_range(Some(if enter == Enter::End { CCursorRange::one(end) } else { all }));
            t.store(ctx, id);
            ctx.request_repaint();
        }
    }
}

/// A ring around the row or button the keyboard is on; the field draws its own.
fn ring(ctx: &egui::Context, look: &Look, st: &ProofState, drawn: &[(ProofStop, Response)]) {
    if !st.holds || st.stop == Some(ProofStop::Field) {
        return;
    }
    if let Some((stop, r)) = drawn.iter().find(|(s, _)| Some(*s) == st.stop) {
        let round = match stop {
            ProofStop::Change | ProofStop::Main | ProofStop::Close => radius::BUTTON,
            _ => radius::FIELD,
        };
        let clip = ctx.layer_painter(r.layer_id).with_clip_rect(r.interact_rect.expand(2.0));
        clip.rect_stroke(r.rect, CornerRadius::same(round), Stroke::new(2.0, look.accent), egui::StrokeKind::Inside);
    }
}

impl Draw<'_> {
    /// Adds a thing the keyboard can be on. True when it was pressed, by pointer or by key.
    fn stop(&mut self, stop: ProofStop, r: Response) -> bool {
        // A click by a screen reader has no pointer behind it.
        let clicked = r.clicked() && (self.clicks || !r.clicked_by(egui::PointerButton::Primary));
        let pressed = r.enabled() && self.st.asked == Some(Asked::Press(stop));
        self.put(stop, r);
        clicked || pressed
    }

    fn put(&mut self, stop: ProofStop, r: Response) {
        if self.st.show == Some(stop) {
            self.st.show = None;
            r.scroll_to_me(None);
        }
        self.drawn.push((stop, r));
    }

    fn body(&mut self, ui: &mut Ui) {
        match self.view {
            ProofView::Finding(f) => {
                let mut me = self;
                with_pinned_footer(ui, &mut me, |ui, me| me.above(ui, f), |ui, me| me.footer(ui, f));
                // Tab goes through the panel from top to bottom, the arrows last.
                tab_order(&mut me.drawn);
            }
            ProofView::Elsewhere { left } => {
                self.count_row(ui, &left.map_or_else(String::new, |n| format!("{n} left")), true);
                ui.add_space(space::S);
                dim_sentence(ui, self.look, "Click a marked word to see it here.");
                ui.add_space(space::L);
                let r = ui.add(secondary_button(self.look, "Continue"));
                if self.stop(ProofStop::Main, r) {
                    self.act = Some(ProofAct::Step(1));
                }
                tab_order(&mut self.drawn);
            }
            ProofView::Checking => drop(status_page(ui, self.look, None, "Checking…", "", &[])),
            ProofView::Finished { ignored, gap, part } => {
                let (heading, line) = finished_words(*ignored, *gap, *part);
                self.done(ui, heading, &line, gap.is_none());
            }
            ProofView::NoText => self.done(ui, "Nothing to check", "This document has no text.", false),
        }
    }

    fn done(&mut self, ui: &mut Ui, heading: &str, line: &str, check: bool) {
        let icon = self.icons.check.clone().filter(|_| check).map(|i| i.tint(self.look.dim));
        if let Some(r) = status_page(ui, self.look, icon, heading, line, &[("Done", true)]).into_iter().next()
            && self.stop(ProofStop::Main, r)
        {
            self.act = Some(ProofAct::Close);
        }
    }

    fn count_row(&mut self, ui: &mut Ui, text: &str, can_step: bool) {
        let style = FindStepLook {
            button: vec2(size::ROW_HEIGHT, size::ROW_HEIGHT),
            icon: ICON_SIZE,
            radius: radius::FIELD,
            text_size: text::LIST_META,
            spread: true,
        };
        let icons = [self.icons.up.clone(), self.icons.down.clone()];
        let look = self.look;
        let count = |ui: &mut Ui| {
            // The app's own spacing would make the arrows wider than the room kept for them, and the panel with them.
            let s = ui.spacing_mut();
            (s.button_padding, s.item_spacing.x, s.interact_size.y) = (egui::Vec2::ZERO, space::XS, size::ROW_HEIGHT);
            ui.horizontal(|ui| find_step_row(ui, look, style, text, can_step, icons, MISTAKE_TIPS)).inner
        };
        let out = ui.push_id("count", count).inner;
        // Each click on an arrow is a step of its own: it changes nothing, and going on fast is what they are for.
        for (stop, r, by) in [(ProofStop::Previous, out.prev, -1), (ProofStop::Next, out.next, 1)] {
            let pressed = r.enabled() && self.st.asked == Some(Asked::Press(stop));
            if pressed || r.clicked() {
                self.act = Some(ProofAct::Step(by));
            }
            if r.enabled() {
                self.put(stop, r);
            }
        }
    }

    fn above(&mut self, ui: &mut Ui, f: &ProofFinding) {
        ui.spacing_mut().scroll = super::scroll_style();
        let area = egui::ScrollArea::vertical().id_salt(("proof", self.st.turn)).auto_shrink([false, false]);
        dialog_scroll(ui, area, |ui| {
            let look = self.look;
            let count = f.at.map_or_else(String::new, |(at, of)| format!("{} of {of}", at + 1));
            self.count_row(ui, &count, f.at.is_none_or(|(_, of)| of > 1));
            ui.add_space(space::XS);
            ui.add(egui::Label::new(RichText::new(&f.heading).size(text::BODY).color(look.text)).wrap());
            ui.add_space(space::S);
            let r = self.sentence(ui, f);
            if !f.lang_name.is_empty() {
                r.on_hover_text(format!("Checked as {}", f.lang_name));
            }
            ui.add_space(space::M);
            self.suggestions(ui, f);
            ui.add_space(space::M);
            self.change(ui, f);
            ui.add_space(space::S);
        });
    }

    /// The sentence with a wave under the marked words, two lines high or more.
    fn sentence(&self, ui: &mut Ui, f: &ProofFinding) -> Response {
        let (words, marked) = sentence_part(&f.sentence, &f.marked);
        let colour = match (self.dark, f.grammar) {
            (true, grammar) => WAVE_DARK[usize::from(grammar)],
            (false, true) => WAVE_GRAMMAR,
            (false, false) => WAVE_SPELLING,
        };
        Frame::new()
            .fill(self.look.hover)
            .corner_radius(CornerRadius::same(radius::PANEL))
            .inner_margin(Margin::same(space::M as i8))
            .show(ui, |ui| {
                let width = ui.available_width();
                let font = ui_font(ui.style(), text::BODY);
                let line = ui.fonts_mut(|fonts| fonts.row_height(&font));
                let galley = ui.painter().layout(words.clone(), font, self.look.text, width);
                let (rect, r) = ui.allocate_exact_size(vec2(width, galley.size().y.max(2.0 * line)), Sense::hover());
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &words));
                let chars = words[..marked.start].chars().count()..words[..marked.end].chars().count();
                for wave in marked_rects(&galley, chars) {
                    let wave = wave.translate(rect.min.to_vec2());
                    wavy_underline(ui.painter(), wave.with_max_y(wave.max.y + 2.0), colour);
                }
                ui.painter().galley(rect.min, galley, self.look.text);
            })
            .response
    }

    fn label(&self, ui: &mut Ui, words: &str) {
        ui.label(RichText::new(words).size(text::LIST_META).color(self.look.dim));
        ui.add_space(space::XS);
    }

    fn suggestions(&mut self, ui: &mut Ui, f: &ProofFinding) {
        self.label(ui, "Suggestions");
        let look = self.look;
        if f.suggestions.is_empty() {
            ui.label(RichText::new("No suggestions").size(text::BODY).color(look.dim));
            return;
        }
        if self.st.asked == Some(Asked::Press(ProofStop::More)) {
            // By key: on to the first of those that come.
            self.st.asked = None;
            self.st.more = true;
            self.st.go(ProofStop::Suggestion(FIRST_FEW));
        }
        let many = if self.st.more { f.suggestions.len() } else { f.suggestions.len().min(FIRST_FEW) };
        let on = self.st.stop.filter(|_| self.st.holds);
        ui.scope(|ui| {
            row_style(ui, look);
            for (i, s) in f.suggestions.iter().take(many).enumerate() {
                let stop = ProofStop::Suggestion(i);
                let r =
                    ui.push_id(("suggestion", i), |ui| menu_row(ui, look, None, &s.label, if on == Some(stop) { "Enter" } else { "" }, true)).inner;
                if self.stop(stop, r) {
                    self.act = Some(ProofAct::Change(f.key, s.words.clone()));
                }
            }
            if many < f.suggestions.len() {
                let keys = if on == Some(ProofStop::More) { "Enter" } else { "" };
                let r = ui.push_id("more", |ui| menu_row(ui, look, None, "More suggestions", keys, true)).inner;
                if self.stop(ProofStop::More, r) {
                    self.st.more = true;
                    ui.ctx().request_repaint();
                }
            }
        });
    }

    fn change(&mut self, ui: &mut Ui, f: &ProofFinding) {
        self.label(ui, "Change to");
        let look = self.look;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            let button = secondary_button(look, "Change");
            let room = (ui.available_width() - button.width(ui) - space::S).max(60.0);
            let salt = format!("change to {}", self.st.turn);
            let field = ui
                .allocate_ui_with_layout(vec2(room, size::FIELD_HEIGHT), egui::Layout::top_down(egui::Align::Min), |ui| {
                    text_field(ui, look, &salt, &mut WindowField(&mut self.st.typed), "Change to")
                })
                .inner;
            // Coming in by pointer selects the words as well, unless some of them were marked by dragging.
            if field.has_focus() && !self.st.field_had && self.st.stop != Some(ProofStop::Field) {
                self.st.holds = true;
                self.st.stop = Some(ProofStop::Field);
                self.st.enter = Some(Enter::Pointer);
            }
            self.st.field_had = field.has_focus();
            self.put(ProofStop::Field, field);
            let on = self.st.can_change();
            let r = ui.push_id("change", |ui| ui.add_enabled(on, button)).inner;
            let enter = self.st.asked == Some(Asked::Press(ProofStop::Change));
            let clicked = self.stop(ProofStop::Change, r);
            if on && (enter || clicked) {
                self.act = Some(ProofAct::Change(f.key, one_line(&self.st.typed)));
            }
        });
    }

    /// Always as high as three rows, so that Ignore never moves. A later "My dictionary…" row belongs here,
    /// behind Add to dictionary; there is no such window yet, so there is no row.
    fn footer(&mut self, ui: &mut Ui, f: &ProofFinding) {
        let look = self.look;
        ui.spacing_mut().item_spacing.y = 0.0;
        menu_divider(ui, menu_line(self.dark), ui.available_width());
        row_style(ui, look);
        let rows = [
            (ProofStop::Ignore, "Ignore", self.icons.ignore.clone(), ProofAct::Ignore(f.key)),
            (ProofStop::IgnoreAll, "Ignore all", self.icons.ignore.clone(), ProofAct::IgnoreAll(f.key)),
            (ProofStop::Add, "Add to dictionary", self.icons.add.clone(), ProofAct::AddToDictionary(f.key)),
        ];
        for (n, (stop, label, icon, act)) in rows.into_iter().enumerate() {
            if f.grammar && n > 0 {
                ui.allocate_exact_size(vec2(ui.available_width(), MENU_ROW_HEIGHT), Sense::hover());
                continue;
            }
            let icon = icon.map(|i| i.tint(look.text));
            let r = ui.push_id(label, |ui| menu_row(ui, look, icon, label, "", true)).inner.on_hover_text(&f.hints[n]);
            if self.stop(stop, r) {
                self.act = Some(act);
            }
        }
    }
}

/// The order Tab goes in: what is said about the words first, the arrows last.
fn tab_order(drawn: &mut [(ProofStop, Response)]) {
    drawn.sort_by_key(|(s, _)| match s {
        ProofStop::Suggestion(_) | ProofStop::More | ProofStop::Main => 0,
        ProofStop::Field => 1,
        ProofStop::Change => 2,
        ProofStop::Ignore => 3,
        ProofStop::IgnoreAll => 4,
        ProofStop::Add => 5,
        ProofStop::Close => 6,
        ProofStop::Previous | ProofStop::Next => 7,
    });
}

/// The rows of a menu on a panel: closer to the edge, with round corners.
fn row_style(ui: &mut Ui, look: &Look) {
    let width = ui.available_width();
    menu_style(ui, look, width);
    let st = ui.style_mut();
    // An icon and its padding are one row high, and the label stands as far from it as in the menus.
    st.spacing.button_padding = vec2(space::M, (MENU_ROW_HEIGHT - ICON_SIZE) / 2.0);
    st.spacing.icon_spacing = 14.0;
    let w = &mut st.visuals.widgets;
    for state in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        state.corner_radius = CornerRadius::same(radius::FIELD);
    }
}

/// The heading and the line under it when there is nothing left to do.
pub fn finished_words(ignored: usize, gap: Option<ProofGap>, part: ProofPart) -> (&'static str, String) {
    if let Some(gap) = gap {
        let why = match gap {
            ProofGap::Language => "Some text is in a language Starbase can't check.",
            ProofGap::Grammar => "Grammar could not be checked just now.",
            ProofGap::Dictionary => "The dictionary did not load. Reopen the document to try again.",
            ProofGap::TooLong => "Some paragraphs are too long to check.",
        };
        return ("Partly checked", why.to_string());
    }
    let mut line = match part {
        ProofPart::Whole => "No mistakes left.",
        ProofPart::Main => "No mistakes left in the main text.",
        ProofPart::Aside => "No mistakes left in this part.",
    }
    .to_string();
    if ignored > 0 {
        line.push_str(&format!(" You ignored {ignored}."));
    }
    ("All checked", line)
}

/// A pasted line break or tab is a space: a correction stays inside its paragraph.
fn one_line(typed: &str) -> String {
    typed.chars().map(|c| if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') { ' ' } else { c }).collect()
}

/// A sign that belongs to the letter before it: a word is never cut in front of one.
fn joins(c: char) -> bool {
    matches!(c as u32,
        0x300..=0x36F | 0x483..=0x489 | 0x591..=0x5C7 | 0x610..=0x61A | 0x64B..=0x65F | 0x670 | 0x6D6..=0x6ED
        | 0x900..=0x903 | 0x93A..=0x94F | 0x951..=0x957 | 0x981..=0x983 | 0x9BC..=0x9D7 | 0xA01..=0xA4D | 0xB3E..=0xB57
        | 0xBBE..=0xBD7 | 0xE31 | 0xE34..=0xE3A | 0xE47..=0xE4E | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x200C | 0x200D
        | 0x20D0..=0x20FF | 0x302A..=0x302F | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F | 0x1F3FB..=0x1F3FF)
}

/// The first `n` characters of `t`, or a few more, so that no letter is cut from its accents.
fn head(t: &str, n: usize) -> &str {
    let mut joined = false;
    for (count, (at, c)) in t.char_indices().enumerate() {
        if count >= n && !joins(c) && !joined {
            return &t[..at];
        }
        joined = c == '\u{200D}';
    }
    t
}

/// The last `n` characters of `t`, or a few less.
fn tail(t: &str, n: usize) -> &str {
    let skip = t.chars().count().saturating_sub(n);
    &t[head(t, skip).len()..]
}

/// A word that is too long to read, with "…" in its middle.
fn shortened(word: &str) -> String {
    if word.chars().count() <= LONG_WORD { word.to_string() } else { format!("{}…{}", head(word, LONG_WORD / 2), tail(word, LONG_WORD / 2)) }
}

/// Every word of `t` shortened where it has to be, the spaces as they are (a line break as a space).
fn plain(t: &str) -> String {
    t.split_inclusive(char::is_whitespace)
        .map(|w| {
            let word = w.trim_end_matches(char::is_whitespace);
            shortened(word) + &w[word.len()..].replace(|c: char| c.is_control(), " ")
        })
        .collect()
}

/// What of the sentence is shown, and where in it the marked words are: whole words around them, "…" where
/// something is left out. A script without spaces is one long word, and is cut near the marked part.
pub fn sentence_part(sentence: &str, marked: &Range<usize>) -> (String, Range<usize>) {
    let fits = |a: usize| (0..=a.min(sentence.len())).rev().find(|a| sentence.is_char_boundary(*a)).unwrap_or(0);
    let (start, end) = (fits(marked.start), fits(marked.end.max(marked.start)));
    let (before, words, after) = (&sentence[..start], &sentence[start..end], &sentence[end..]);
    let mut out = String::new();
    if before.chars().count() <= AROUND {
        out.push_str(&plain(before));
    } else {
        let near = tail(before, AROUND);
        // From the first whole word on; one long word up to the marked part is cut in itself.
        let whole = before[..before.len() - near.len()].ends_with(char::is_whitespace);
        let from = if whole { Some(near) } else { near.find(char::is_whitespace).map(|i| near[i..].trim_start()) };
        match from.filter(|f| !f.is_empty()) {
            Some(near) => out.push_str(&format!("… {}", plain(near))),
            None if before.ends_with(char::is_whitespace) => out.push_str("… "),
            None => out.push_str(&format!("…{}", tail(before, LONG_WORD / 2))),
        }
    }
    let from = out.len();
    out.push_str(&plain(words));
    let to = out.len();
    if after.chars().count() <= AROUND {
        out.push_str(&plain(after));
    } else {
        let near = head(after, AROUND);
        let whole = after[near.len()..].starts_with(char::is_whitespace);
        let until = if whole { Some(near) } else { near.rfind(char::is_whitespace).map(|i| near[..i].trim_end()) };
        match until {
            Some("") => out.push_str(" …"),
            Some(near) => out.push_str(&format!("{} …", plain(near))),
            None => out.push_str(&format!("{}…", head(after, LONG_WORD / 2))),
        }
    }
    (out, from..to)
}

/// Where the characters `marked` are drawn: one box for every line they are on.
fn marked_rects(galley: &egui::Galley, marked: Range<usize>) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    for at in marked {
        let (here, next) = (galley.pos_from_cursor(CCursor::new(at)), galley.pos_from_cursor(CCursor::new(at + 1)));
        // The last character of a line: its end is the start of the next line.
        let right = if (here.min.y - next.min.y).abs() < 1.0 { next.min.x } else { here.min.x + 4.0 };
        match out.last_mut().filter(|r| (r.min.y - here.min.y).abs() < 1.0) {
            Some(r) => r.max.x = r.max.x.max(right),
            None => out.push(Rect::from_min_max(here.min, egui::pos2(right.max(here.min.x + 4.0), here.max.y))),
        }
    }
    out
}

#[cfg(test)]
#[path = "proof_panel_tests.rs"]
mod tests;
