//! Card 645: the window in which a comment is written. DeckCraft's own box lost the text on Esc, on a click
//! beside it and on Ctrl+Enter (which started the show); here it goes only when it is sent or cancelled.
//!
//! The place, slide and shape, is fixed when the window opens. What is closed with Esc or the cross is kept
//! per slide, in memory only: the browser asks before the page is left (`unsent`).

use std::cell::Cell;
use std::rc::Rc;

use deckcraft_engine::model::{Shape as Object, ShapeId, ShapeKind, SlideId, find_shape};
use deckcraft_engine::{DocState, Target};
use deckcraft_ui_egui::SlideApp;
use egui::{Context, Event, Key, Modifiers};
use serde_json::{Value, json};
use starbase_design::ui::{self as house, Look, message_bar};

use crate::shell::{Drive, Shell, target};
use crate::waiting::from_keyboard;

const WIDTH: f32 = 440.0;
/// Lines the empty box has.
const ROWS: usize = 4;
/// What the window needs besides the box: title, place, a message, buttons, margins.
const AROUND: f32 = 300.0;
/// How much of an object's words its name shows.
const WORDS: usize = 40;

/// Where a comment goes. Slide ids are given out anew whenever a file is read, so they count only together
/// with the reading they come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    reading: u64,
    slide: SlideId,
    shape: Option<ShapeId>,
}

#[derive(Clone, Debug)]
struct Draft {
    place: Place,
    text: String,
}

/// What stands above the box about a text that came back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Back {
    New,
    Started,
    /// Its own slide can't be found any more.
    Moved,
}

#[derive(Debug)]
struct Open {
    draft: Draft,
    back: Back,
    /// Why it couldn't be sent.
    error: Option<String>,
    /// Which opening this is: egui keeps cursor and undo per box.
    number: u64,
    field: Option<egui::Id>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    Send,
    Keep,
}

#[derive(Default)]
pub(crate) struct CommentWindow {
    open: Option<Open>,
    kept: Vec<Draft>,
    /// Comment was chosen, somewhere.
    wanted: bool,
    /// The key that sends or closes, taken out of this frame's input.
    ask: Option<Ask>,
    /// Ctrl+Enter sent a comment and is still down: its repeats must not start the show.
    held: bool,
    openings: u64,
    /// The window is open: for the page's own listeners (`fullscreen.rs`).
    flag: Rc<Cell<bool>>,
}

fn pressed(e: &Event) -> Option<(Key, Modifiers)> {
    match e {
        Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
        _ => None,
    }
}

fn is_send(e: &Event) -> bool {
    pressed(e).is_some_and(|(k, m)| k == Key::Enter && (m.command || m.ctrl) && !m.alt && !m.shift)
}

fn is_esc(e: &Event) -> bool {
    pressed(e) == Some((Key::Escape, Modifiers::NONE))
}

/// Ctrl+Alt+M, DeckCraft's key for a new comment. DeckCraft runs its command at once, which has no text yet.
fn is_open_key(e: &Event) -> bool {
    pressed(e).is_some_and(|(k, m)| k == Key::M && (m.command || m.ctrl) && m.alt && !m.shift)
}

/// Splits the keyboard's events from `at` on off `events`.
fn split_keys(events: &mut Vec<Event>, at: usize) -> Vec<Event> {
    let (keys, rest): (Vec<_>, Vec<_>) = events.split_off(at.min(events.len())).into_iter().partition(from_keyboard);
    events.extend(rest);
    keys
}

fn cut(words: &str) -> String {
    let line = words.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    if line.chars().count() <= WORDS {
        return line.to_string();
    }
    format!("{}…", line.chars().take(WORDS).collect::<String>().trim_end())
}

/// `the text box "Tea in the garden shed"`.
fn object_name(s: &Object) -> String {
    let kind = match &s.kind {
        _ if s.ph_type().is_some_and(|p| p.is_title()) => "title",
        ShapeKind::Shape if s.text_box || s.ph.is_some() => "text box",
        ShapeKind::Shape => "shape",
        ShapeKind::Picture { .. } => "picture",
        ShapeKind::Group { .. } => "group",
        ShapeKind::Connector { .. } => "line",
        ShapeKind::Table(_) => "table",
        ShapeKind::Chart(_) => "chart",
        ShapeKind::Media(_) => "recording",
        ShapeKind::Ink { .. } => "drawing",
        ShapeKind::Model3d { .. } | ShapeKind::Opaque { .. } => "object",
    };
    let words = s.text.as_ref().map(|t| cut(&t.text())).filter(|t| !t.is_empty()).unwrap_or_else(|| cut(&s.name));
    if words.is_empty() { format!("the {kind}") } else { format!("the {kind} \"{words}\"") }
}

/// What has become of a place.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Found {
    Here {
        number: usize,
        object: Option<String>,
    },
    ObjectGone {
        number: usize,
    },
    SlideGone,
    /// The presentation was read again, or another version is shown.
    OtherReading,
}

fn find(doc: Option<&DocState>, place: Place) -> Found {
    let Some(d) = doc.filter(|d| d.uid == place.reading) else { return Found::OtherReading };
    let Some(at) = d.doc.slide_index(place.slide) else { return Found::SlideGone };
    let number = at + 1;
    match place.shape {
        None => Found::Here { number, object: None },
        Some(id) => match d.doc.slides.get(at).and_then(|s| find_shape(&s.shapes, id)) {
            Some(s) => Found::Here { number, object: Some(object_name(s)) },
            None => Found::ObjectGone { number },
        },
    }
}

impl CommentWindow {
    pub(crate) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser's"))]
    pub(crate) fn flag(&self) -> Rc<Cell<bool>> {
        self.flag.clone()
    }

    pub(crate) fn want(&mut self) {
        self.wanted = true;
    }

    /// There is text that was not sent: the browser asks before the page is left.
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
    pub(crate) fn unsent(&self) -> bool {
        !self.kept.is_empty() || self.open.as_ref().is_some_and(|o| !o.draft.text.trim().is_empty())
    }

    /// Takes this window's keys out of a frame's raw input. `free`: no other window and no show is in the way.
    /// Returns what was typed after such a key: it belongs to the next frame.
    pub(crate) fn keys(&mut self, events: &mut Vec<Event>, free: bool) -> Vec<Event> {
        if self.held {
            let mut held = true;
            events.retain(|e| {
                match e {
                    Event::Key { key: Key::Enter, pressed: false, .. } | Event::WindowFocused(false) => held = false,
                    e if held && is_send(e) => return false,
                    e if pressed(e).is_some() => held = false,
                    _ => {}
                }
                true
            });
            self.held = held;
        }
        if self.is_open() {
            let Some(at) = events.iter().position(|e| is_send(e) || is_esc(e)) else { return Vec::new() };
            self.ask = Some(if is_send(&events[at]) { Ask::Send } else { Ask::Keep });
            events.remove(at);
            return split_keys(events, at);
        }
        let Some(at) = events.iter().position(is_open_key) else { return Vec::new() };
        if !free {
            events.retain(|e| !is_open_key(e));
            return Vec::new();
        }
        if events[..at].iter().any(from_keyboard) {
            // What was typed before it is the slide's: the key itself waits a frame.
            return split_keys(events, at);
        }
        events.remove(at);
        self.wanted = true;
        split_keys(events, at)
    }

    fn close(&mut self, ctx: &Context) -> Option<Open> {
        let open = self.open.take();
        self.flag.set(false);
        if let Some(id) = open.as_ref().and_then(|o| o.field) {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        ctx.request_repaint();
        open
    }

    /// Closes the window and keeps its text.
    fn keep(&mut self, app: &SlideApp, ctx: &Context) {
        let Some(open) = self.close(ctx) else { return };
        let draft = open.draft;
        if draft.text.trim().is_empty() {
            return;
        }
        let words = match find(app.session.active(), draft.place) {
            Found::Here { number, .. } | Found::ObjectGone { number } => format!("Comment kept. Choose Comment on slide {number} to go on."),
            Found::SlideGone | Found::OtherReading => "Comment kept. Choose Comment to go on.".to_string(),
        };
        message_bar::say(ctx, "slides comment", &words, None);
        self.kept.push(draft);
    }

    /// Opens the window for the slide and the object picked now, with the text kept for that slide.
    fn start(&mut self, app: &SlideApp) -> Result<(), &'static str> {
        let doc = app.session.active();
        let Some((d, slide)) = doc.and_then(|d| d.doc.slides.get(d.selection.slide).map(|s| (d, s))) else {
            return Err("There is no slide to comment on.");
        };
        let picked =
            d.selection.shapes.first().copied().filter(|id| matches!(d.selection.target, Target::Slides) && find_shape(&slide.shapes, *id).is_some());
        let here = Place { reading: d.uid, slide: slide.id, shape: picked };
        let same = |k: &Draft| k.place.reading == here.reading && k.place.slide == here.slide;
        let lost = |k: &Draft| {
            let doc = app.session.documents().iter().find(|d| d.uid == k.place.reading);
            matches!(find(doc, k.place), Found::SlideGone | Found::OtherReading)
        };
        let (draft, back) = if let Some(i) = self.kept.iter().position(same) {
            (self.kept.remove(i), Back::Started)
        } else if let Some(i) = self.kept.iter().position(lost) {
            (Draft { place: here, text: self.kept.remove(i).text }, Back::Moved)
        } else {
            (Draft { place: here, text: String::new() }, Back::New)
        };
        self.openings += 1;
        self.open = Some(Open { draft, back, error: None, number: self.openings, field: None });
        self.flag.set(true);
        Ok(())
    }

    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
    pub(crate) fn state(&self, app: &SlideApp) -> Value {
        let place = self.open.as_ref().map(|o| find(app.session.active(), o.draft.place));
        let (slide, object) = match &place {
            Some(Found::Here { number, object }) => (Some(*number), object.clone()),
            Some(Found::ObjectGone { number }) => (Some(*number), None),
            _ => (None, None),
        };
        json!({
            "open": self.is_open(),
            "text": self.open.as_ref().map(|o| o.draft.text.clone()),
            "slide": slide,
            "shape": self.open.as_ref().and_then(|o| o.draft.place.shape).map(|s| s.0),
            "object": object,
            "error": self.open.as_ref().and_then(|o| o.error.clone()),
            "kept": self.kept.len(),
        })
    }
}

/// What was pressed in the window.
#[derive(Default)]
struct Pressed {
    send: bool,
    cancel: bool,
    on_slide: bool,
}

impl Shell {
    /// After the toolbar and the menus are drawn, before DeckCraft. DeckCraft never gets to draw its own
    /// comment box: whatever asked for that one gets this.
    pub(crate) fn comment_ui(&mut self, app: &mut SlideApp, ctx: &Context, drive: Option<&dyn Drive>, dark: bool) {
        if self.take_comment_dialog(app) {
            // Typed after the click that chose Comment: it is for the box.
            let after = ctx.input_mut(|i| {
                let click = i.events.iter().rposition(|e| matches!(e, Event::PointerButton { pressed: false, .. }));
                click.map(|at| split_keys(&mut i.events, at)).unwrap_or_default()
            });
            self.typed_after.extend(after);
        }
        if std::mem::take(&mut self.comment.wanted) && !self.comment.is_open() && self.allowed(app, drive, "comment.add") {
            if let Err(why) = self.comment.start(app) {
                message_bar::say(ctx, "slides comment", why, None);
            }
            ctx.request_repaint();
        }
        let ask = self.comment.ask.take();
        let Some(open) = self.comment.open.as_mut() else { return };
        let place = find(app.session.active(), open.draft.place);
        if place == Found::OtherReading {
            return self.comment.keep(app, ctx);
        }
        let may = !drive.is_some_and(|d| d.view_only());
        let look = Look::pick(dark);
        let (pressed, dismiss) = draw(ctx, look, open, &place, may);
        // The keys were the box's, also in the window's first frame, when DeckCraft doesn't know of it yet.
        ctx.input_mut(|i| i.events.retain(|e| !from_keyboard(e)));
        if pressed.on_slide {
            open.draft.place.shape = None;
        }
        let ready = may && matches!(place, Found::Here { .. }) && !open.draft.text.trim().is_empty();
        if pressed.cancel {
            self.comment.close(ctx);
        } else if ready && (pressed.send || ask == Some(Ask::Send)) {
            self.send_comment(app, ctx, drive, ask == Some(Ask::Send));
        } else if dismiss || ask == Some(Ask::Keep) {
            self.comment.keep(app, ctx);
        }
    }

    /// DeckCraft was asked for its comment box: ours instead.
    pub(crate) fn take_comment_dialog(&mut self, app: &mut SlideApp) -> bool {
        let asked = app.dialog.as_ref().is_some_and(|d| d.id == "comment");
        if asked {
            app.dialog = None;
            self.comment.want();
        }
        asked
    }

    fn send_comment(&mut self, app: &mut SlideApp, ctx: &Context, drive: Option<&dyn Drive>, by_key: bool) {
        let Some(open) = self.comment.open.as_ref() else { return };
        let Place { slide, shape, .. } = open.draft.place;
        let p = json!({"text": open.draft.text.trim(), "slide": slide.0, "id": shape.map(|s| s.0)});
        match self.command(app, drive, "comment.add", p) {
            Ok(_) => {
                self.comment.close(ctx);
                app.ui.pane = Some("comments".into());
                if by_key {
                    let up = self.typed_after.iter().any(|e| matches!(e, Event::Key { key: Key::Enter, pressed: false, .. }));
                    self.typed_after.retain(|e| !is_send(e));
                    self.comment.held = !up;
                }
            }
            Err(e) => {
                let why = e.rsplit_once("`: ").map_or(e.as_str(), |(_, why)| why);
                if let Some(open) = self.comment.open.as_mut() {
                    open.error = Some(format!("The comment couldn't be sent: {why}"));
                }
                ctx.request_repaint();
            }
        }
    }
}

/// Draws the window; returns what was pressed, and whether it was closed with the cross.
fn draw(ctx: &Context, look: &Look, open: &mut Open, place: &Found, may: bool) -> (Pressed, bool) {
    let line = match place {
        Found::Here { number, object: Some(o) } => format!("On slide {number}, {o}"),
        Found::Here { number, object: None } | Found::ObjectGone { number } => format!("On slide {number}"),
        Found::SlideGone | Found::OtherReading => String::new(),
    };
    let mut pressed = Pressed::default();
    let out = house::pick_dialog(ctx, look, "slides_comment", WIDTH, "Comment", &line, |ui| {
        let back = match open.back {
            Back::New => None,
            Back::Started => Some("You had started this comment."),
            Back::Moved => Some("You had started this comment on a slide that can't be found any more. It goes on this one now."),
        };
        if let Some(back) = back {
            house::sentence(ui, look, back);
        }
        let room = (ctx.content_rect().height() - AROUND).max(80.0);
        let salt = format!("slides comment {}", open.number);
        let field = egui::ScrollArea::vertical().id_salt(&salt).max_height(room).show(ui, |ui| {
            ui.set_width(ui.available_width());
            house::text_area_rows(ui, look, &salt, &mut open.draft.text, "Write a comment", ROWS)
        });
        let r = field.inner;
        target(ctx, "comment:box", field.inner_rect);
        if r.changed() {
            open.error = None;
        }
        // The keyboard stays in the box, also after a click beside the window; Tab still reaches the buttons.
        if open.field.replace(r.id).is_none() || ctx.memory(|m| m.focused().is_none()) {
            r.request_focus();
        }
        let why = match place {
            _ if !may => Some("You can't change this presentation now. Your text stays here; you can copy it."),
            Found::SlideGone => Some("That slide is gone. Your text stays here; you can copy it."),
            Found::ObjectGone { .. } => Some("That object is gone. Comment on the slide instead?"),
            _ => open.error.as_deref(),
        };
        if let Some(why) = why {
            house::sentence(ui, look, why);
        }
        if may && matches!(place, Found::ObjectGone { .. }) {
            let b = ui.add(house::secondary_button(look, "Comment on the slide"));
            target(ctx, "comment:on-slide", b.rect);
            pressed.on_slide = b.clicked();
        }
        let ready = may && matches!(place, Found::Here { .. }) && !open.draft.text.trim().is_empty();
        let buttons = house::dialog_footer(ui, look, &["Cancel", "Comment"], ready);
        for (name, b) in ["comment:cancel", "comment:send"].into_iter().zip(&buttons) {
            target(ctx, name, b.rect);
        }
        pressed.cancel = buttons.first().is_some_and(|b| b.clicked());
        pressed.send = buttons.get(1).is_some_and(|b| b.clicked());
    });
    target(ctx, "comment:window", out.rect);
    let corner = egui::vec2(-1.0, 1.0) * (starbase_design::current::space::XL + house::ROUND_BUTTON / 2.0);
    target(ctx, "comment:cross", egui::Rect::from_center_size(out.rect.right_top() + corner, egui::Vec2::ZERO));
    let beside = ctx.input(|i| i.pointer.any_released() && i.pointer.interact_pos().is_some_and(|p| !out.rect.contains(p)));
    (pressed, out.dismiss && !beside)
}
