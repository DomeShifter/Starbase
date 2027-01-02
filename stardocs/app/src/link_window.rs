//! Card 645: the window "Insert link" / "Edit link", in place of WordCraft's.
//!
//! The words to link and a chosen heading are kept as places in the text. When the document changes while the
//! window is open, they are found again from what stayed the same before and after the change; when that leaves
//! two answers, or none, the window says so instead of guessing.

use std::ops::Range;

use egui::{Context, Event, Key, RichText, Ui};
use serde_json::{Value, json};
use starbase_design::current::{space, text};
use starbase_design::half_written::WindowField;
use starbase_design::link_address::clean_url;
use starbase_design::ui::{self, FormButtons, FormEnd, FormOptions, Look, PickForm, SIDE_ROW_H, SideRow};
use wordcraft_doc::{Document, Path, Pos, StoryRef};
use wordcraft_engine::Session;
use wordcraft_ui_egui::{WordApp, dialogs::Dialog};

use crate::own_windows::OwnWindow;
use crate::shell::target;

const COMMAND: &str = "insert.link";
const WIDTH: f32 = 440.0;
/// The window without its list of places, and the least and most the list gets.
const REST: f32 = 400.0;
const LIST: Range<f32> = 102.0..238.0;
const NOTE_HEIGHT: f32 = 18.0;
/// Frames between Ctrl+K and WordCraft asking for its window.
const KEY_FRAMES: u8 = 2;

const TEXT_CHANGED: &str = "The text has changed. Choose it again.";
const HEADING_CHANGED: &str = "That heading has changed. Choose a place again.";
const BOOKMARK_GONE: &str = "That bookmark is gone. Choose a place again.";
const NO_ADDRESS: &str = "That is not a web address.";
const SEVERAL: &str = "The selection has more than one link.";
const FILLED_IN: &str = "The document fills in this text itself, so its link can't be changed here.";
const IN_COLUMNS: &str = "Several separate pieces are selected. Select one piece of text to link it.";
const TOP: &str = "Top of the document";
/// WordCraft's name for the top of the document.
const TOP_ADDRESS: &str = "#_top";

#[derive(Default)]
pub struct LinkWindow {
    open: Option<Open>,
    form: PickForm,
    /// It closed in this frame: what is typed now is for the page.
    closed: bool,
    /// Ctrl+K was pressed: what follows waits for the window it opens.
    waiting: u8,
    held: Vec<Event>,
    /// Whether a column of text was selected when this frame and the one before it began. The command that asks
    /// for the window ends such a selection, and the window opens a frame later.
    in_columns: [bool; 2],
}

struct Open {
    document: u64,
    rev: u64,
    /// The words to link, as places in `text`: a whole link, the selection, or the caret.
    range: Range<usize>,
    text: Text,
    body: Text,
    /// The links the words had when the window opened.
    links: Vec<Option<String>>,
    /// The one link that is being changed.
    old: Option<Old>,
    several: bool,
    /// Why there can be no link here.
    locked: Option<&'static str>,
    /// The words as they are, if they can be shown in one line.
    words: Option<String>,
    typed_text: String,
    typed: String,
    /// What the list is filtered by. A click on a place leaves the list as it is.
    filter: String,
    place: Option<Place>,
    places: Vec<(Place, f32)>,
    /// The chosen place was lost.
    lost: Option<&'static str>,
    /// The words were changed by somebody else, or are gone.
    stale: bool,
    scroll_to_place: bool,
}

/// The link as it was when the window opened.
struct Old {
    address: String,
    place: Option<Place>,
}

#[derive(Clone, Debug, PartialEq)]
enum Place {
    Top,
    Heading {
        text: String,
        level: u64,
        /// Its paragraph, as a place in the body's text.
        at: Range<usize>,
    },
    Bookmark(String),
}

impl Place {
    fn name(&self) -> &str {
        match self {
            Place::Top => TOP,
            Place::Heading { text, .. } => text,
            Place::Bookmark(name) => name,
        }
    }
}

/// The whole text of a story in one piece, and where its paragraphs start in it.
struct Text {
    story: StoryRef,
    all: String,
    starts: Vec<(Path, usize)>,
}

impl Text {
    fn read(doc: &Document, story: StoryRef) -> Text {
        let mut t = Text { story, all: String::new(), starts: Vec::new() };
        for path in doc.para_paths(story) {
            let Some(para) = doc.para(story, &path) else { continue };
            t.starts.push((path, t.all.len()));
            t.all.push_str(&para.text);
            t.all.push('\u{2029}');
        }
        t
    }

    fn at(&self, pos: &Pos) -> Option<usize> {
        let (_, start) = self.starts.iter().find(|(p, _)| *p == pos.path)?;
        (pos.story == self.story).then_some(start + pos.off)
    }

    fn pos(&self, at: usize) -> Option<Pos> {
        let (path, start) = self.starts.get(self.starts.partition_point(|(_, s)| *s <= at).checked_sub(1)?)?;
        Some(Pos { story: self.story, path: path.clone(), off: at - start })
    }

    fn paragraph(&self, path: &Path) -> Option<Range<usize>> {
        let i = self.starts.iter().position(|(p, _)| p == path)?;
        let end = self.starts.get(i + 1).map_or(self.all.len(), |(_, s)| *s);
        Some(self.starts.get(i)?.1..end - '\u{2029}'.len_utf8())
    }

    /// Where `r` of this text is in `new`: the same distance from the start when everything up to its end
    /// stayed, from the end when everything from its start on did. `None` when it changed itself, or when both
    /// hold and don't agree (the same words were put in right beside it).
    fn moved(&self, new: &Text, r: &Range<usize>) -> Option<Range<usize>> {
        let (old, new) = (self.all.as_bytes(), new.all.as_bytes());
        let before = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        let after = old.iter().rev().zip(new.iter().rev()).take_while(|(a, b)| a == b).count();
        let from_start = (r.end <= before).then(|| r.clone());
        let from_end = (r.start + after >= old.len()).then(|| r.start + new.len() - old.len()..r.end + new.len() - old.len());
        match (from_start, from_end) {
            (Some(a), Some(b)) => (a == b).then_some(a),
            (a, b) => a.or(b),
        }
    }
}

/// The links of the characters between two places, in order, each once in a row.
fn links_between(doc: &Document, t: &Text, r: &Range<usize>) -> Vec<Option<String>> {
    let mut out: Vec<Option<String>> = Vec::new();
    for (path, start) in &t.starts {
        let Some(para) = doc.para(t.story, path) else { continue };
        for (run, props) in para.run_ranges() {
            let link = props.link.as_ref().map(ToString::to_string);
            if start + run.start < r.end && start + run.end > r.start && out.last() != Some(&link) {
                out.push(link);
            }
        }
    }
    out
}

/// `r`, which lies in link `link`, made as long as that link is in its first and its last paragraph.
fn whole_link(doc: &Document, t: &Text, r: &Range<usize>, link: &str) -> Range<usize> {
    let mut out = r.clone();
    for (path, start) in &t.starts {
        let Some(para) = doc.para(t.story, path) else { continue };
        let mut piece: Option<Range<usize>> = None;
        let mut pieces = Vec::new();
        for (run, props) in para.run_ranges() {
            if props.link.as_ref().is_some_and(|l| *l == link) {
                let from = piece.take().map_or(start + run.start, |p| p.start);
                piece = Some(from..start + run.end);
            } else {
                pieces.extend(piece.take());
            }
        }
        pieces.extend(piece);
        for p in pieces {
            if p.start <= r.start && r.start < p.end {
                out.start = p.start;
            }
            if p.start < r.end && r.end <= p.end {
                out.end = p.end;
            }
        }
    }
    out
}

/// The link around the caret; at either end of a link it is outside, as for typing.
fn link_at(doc: &Document, pos: &Pos) -> Option<String> {
    let para = doc.para(pos.story, &pos.path)?;
    let before = para.text.get(..pos.off)?.char_indices().next_back()?.0;
    para.text.get(pos.off..).filter(|rest| !rest.is_empty())?;
    let link = para.props_of_char(pos.off).link.as_ref()?;
    (para.props_of_char(before).link.as_ref() == Some(link)).then(|| link.to_string())
}

/// Whether the person may put links in here.
pub fn allowed(app: &WordApp) -> bool {
    app.session.why_disabled(COMMAND).is_none()
}

/// Insert › Link, and Ctrl+K.
pub(crate) const WINDOW: OwnWindow = OwnWindow {
    command: "ui.dialog:link",
    grey: |app| !allowed(app),
    file: |_, _| false,
    is_open: |shell, _| shell.link_window.is_open(),
    covers: true,
    takes: Some(|_, d| matches!(d, Dialog::Link { .. }).then(|| json!({}))),
    open: |shell, app, _, _, _| shell.link_window.open(app),
};

impl LinkWindow {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Before anything reads this frame's keys: what is typed right after Ctrl+K is for the window that it
    /// opens in a moment, not for the selected words. `free`: no other window has the keyboard.
    pub fn begin(&mut self, app: &WordApp, ctx: &Context, free: bool) {
        self.in_columns = [app.session.column_segments().is_some(), self.in_columns[0]];
        if self.waiting > 0 {
            self.held.extend(ctx.input_mut(|i| ui::split_typing(&mut i.events, 0)));
        } else if self.open.is_some() && self.form.is_opening() {
            // It opened after the page was drawn: it isn't there yet to take this typing itself.
            self.form.typed_before(ctx.input_mut(|i| ui::split_typing(&mut i.events, 0)));
        } else if self.open.is_none() && free && allowed(app) {
            let ctrl_k = |e: &Event| {
                matches!(e, Event::Key { key: Key::K, pressed: true, modifiers, .. }
                    if modifiers.command && !modifiers.shift && !modifiers.alt)
            };
            ctx.input_mut(|i| {
                if let Some(at) = i.events.iter().position(ctrl_k) {
                    self.held = ui::split_typing(&mut i.events, at + 1);
                    self.waiting = KEY_FRAMES + 1;
                }
            });
        }
    }

    pub fn open(&mut self, app: &mut WordApp) {
        if self.open.is_none() && allowed(app) {
            self.open = Open::new(app, self.in_columns.contains(&true));
            self.form.typed_before(std::mem::take(&mut self.held));
            self.waiting = 0;
        }
    }

    /// Ctrl+K was pressed: a frame less to wait for its window.
    pub fn wait(&mut self, ctx: &Context) {
        if self.waiting > 0 {
            self.waiting -= 1;
            ctx.request_repaint();
            if self.waiting == 0 {
                // Ctrl+K was not for the page: whoever has the keyboard gets the rest too.
                let held = std::mem::take(&mut self.held);
                ctx.input_mut(|i| drop(i.events.splice(0..0, held)));
            }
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
        if away || o.document != app.session.document_id() || !allowed(app) {
            // What was typed for the window in this frame is not for the page.
            ctx.input_mut(|i| drop(ui::split_typing(&mut i.events, 0)));
            return self.close(ctx);
        }
        o.follow(app);
        let look = Look::pick(crate::theme::is_dark());
        let options = FormOptions {
            id: "link",
            width: WIDTH,
            title: if o.old.is_some() { "Edit link" } else { "Insert link" },
            line: "",
            cross: true,
            outside_closes: false,
            enter: true,
            fill: None,
        };
        let opening = self.form.is_opening();
        let out = self.form.show(
            ctx,
            look,
            &options,
            o,
            |ui, o| o.body(ui, look, opening),
            |o| FormButtons {
                main: Some((if o.old.is_some() { "Save" } else { "Insert" }, o.ready())),
                others: vec![("Cancel", true)],
                left: o.old.as_ref().map(|_| ("Remove link", if o.stale || o.locked.is_some() { Err("") } else { Ok(()) })),
            },
        );
        target(ctx, "link:window", out.rect);
        for (end, rect) in &out.places {
            let name = match end {
                FormEnd::Main => "link:save",
                FormEnd::Left => "link:remove",
                FormEnd::Cross => "link:close",
                _ => "link:cancel",
            };
            target(ctx, name, *rect);
        }
        let close = match out.end {
            None | Some(FormEnd::Outside) => false,
            Some(FormEnd::Main) => o.save(app),
            Some(FormEnd::Left) => o.remove(app),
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
        json!({
            "open": true, "title": if o.old.is_some() { "Edit link" } else { "Insert link" },
            "text": o.words.as_ref().map(|_| &o.typed_text), "address": o.typed,
            "place": o.place.as_ref().map(|p| json!({ "name": p.name() })),
            "places": o.shown().map(|(p, _)| p.name()).collect::<Vec<_>>(),
            "ready": o.ready(), "note": o.note(),
        })
    }
}

/// What the link will go to.
#[derive(Debug, PartialEq)]
enum Goal {
    Nothing,
    /// As it was.
    Same,
    Address(String),
    Place(Place),
}

impl Open {
    fn new(app: &mut WordApp, in_columns: bool) -> Option<Open> {
        let session = &mut app.session;
        let (a, b) = session.sel.ordered();
        let text = Text::read(&session.doc, a.story);
        let body = Text::read(&session.doc, StoryRef::Body);
        let mut range = text.at(&a)?..text.at(&b)?;
        let caret = a == b;
        let mut links = if caret { vec![link_at(&session.doc, &a)] } else { links_between(&session.doc, &text, &range) };
        let link = match &links[..] {
            [Some(one)] => Some(one.clone()),
            _ => None,
        };
        let several = links.len() > 1;
        if let Some(link) = &link {
            range = whole_link(&session.doc, &text, &range, link);
            links = vec![Some(link.clone())];
        }
        let (a, b) = (text.pos(range.start)?, text.pos(range.end)?);
        // A contents list made here is paragraphs of its own after the field; one from Word stands inside it.
        let contents = session.doc.para(a.story, &a.path)?.props.style.as_deref().is_some_and(|s| s.starts_with("TOC"));
        let in_field = contents || session.doc.field_ranges(a.story).iter().any(|f| f.start < b && a <= f.end);
        let locked = if in_columns || session.column_segments().is_some() {
            Some(IN_COLUMNS)
        } else if in_field && (caret || links.iter().any(Option::is_some)) {
            Some(FILLED_IN)
        } else {
            None
        };
        // Breaks, pictures and fields can't stand in a line of text.
        let words = text
            .all
            .get(range.clone())
            .filter(|w| {
                !in_field
                    && !w.contains(|c: char| c == wordcraft_doc::para::OBJ || c == '\u{2028}' || c == '\u{2029}' || (c.is_control() && c != '\t'))
            })
            .map(str::to_string);
        let places = places(session, &body);
        let old = link.map(|address| Old { place: place_of(&session.doc, &body, &places, &address), address });
        let place = old.as_ref().and_then(|o| o.place.clone());
        Some(Open {
            document: session.document_id(),
            rev: session.rev(),
            typed_text: words.clone().unwrap_or_default(),
            typed: match (&place, &old) {
                (Some(p), _) => p.name().to_string(),
                (None, Some(o)) => o.address.clone(),
                (None, None) => String::new(),
            },
            range,
            text,
            body,
            links,
            several,
            locked,
            words,
            filter: String::new(),
            scroll_to_place: place.is_some(),
            place,
            places,
            old,
            lost: None,
            stale: false,
        })
    }

    /// The document isn't the one of the last look: the words and the chosen place are found again in it.
    fn follow(&mut self, app: &mut WordApp) {
        if self.rev == app.session.rev() {
            return;
        }
        self.rev = app.session.rev();
        let session = &mut app.session;
        let text = Text::read(&session.doc, self.text.story);
        let body = Text::read(&session.doc, StoryRef::Body);
        let places = places(session, &body);
        let doc = &session.doc;
        match self.text.moved(&text, &self.range) {
            Some(r) if !self.stale && (r.is_empty() || links_between(doc, &text, &r) == self.links) => self.range = r,
            _ => self.stale = true,
        }
        let again = |place: &Place| match place {
            Place::Heading { text, level, at } => {
                let at = self.body.moved(&body, at)?;
                let now = Place::Heading { text: text.clone(), level: *level, at };
                places.iter().any(|(p, _)| *p == now).then_some(now)
            }
            other => places.iter().any(|(p, _)| p == other).then(|| other.clone()),
        };
        if let Some(place) = &self.place {
            let found = again(place);
            if found.is_none() {
                self.lost = Some(if matches!(place, Place::Heading { .. }) { HEADING_CHANGED } else { BOOKMARK_GONE });
                self.typed.clear();
                self.filter.clear();
            }
            self.place = found;
        }
        if let Some(old) = &mut self.old
            && let Some(place) = &old.place
        {
            old.place = again(place);
        }
        (self.text, self.body, self.places) = (text, body, places);
    }

    fn goal(&self) -> Goal {
        let old = self.old.as_ref();
        if let Some(place) = &self.place {
            return if old.is_some_and(|o| o.place.as_ref() == Some(place)) { Goal::Same } else { Goal::Place(place.clone()) };
        }
        if old.is_some_and(|o| o.place.is_none() && o.address == self.typed) {
            return Goal::Same;
        }
        clean_url(&self.typed).map_or(Goal::Nothing, Goal::Address)
    }

    fn ready(&self) -> bool {
        !self.stale && self.locked.is_none() && self.goal() != Goal::Nothing
    }

    fn note(&self) -> Option<&'static str> {
        if self.stale {
            Some(TEXT_CHANGED)
        } else if self.locked.is_some() {
            self.locked
        } else if self.lost.is_some() {
            self.lost
        } else if !self.typed.trim().is_empty() && self.goal() == Goal::Nothing && self.shown().next().is_none() {
            Some(NO_ADDRESS)
        } else {
            (self.several && self.typed.is_empty()).then_some(SEVERAL)
        }
    }

    /// The places that fit what is typed.
    fn shown(&self) -> impl Iterator<Item = &(Place, f32)> {
        let wanted = self.filter.trim().to_lowercase();
        self.places.iter().filter(move |(p, _)| p.name().to_lowercase().contains(&wanted))
    }

    fn body(&mut self, ui: &mut Ui, look: &Look, opening: bool) {
        if self.words.is_some() {
            let name = ui.label(RichText::new("Text").size(text::NOTE).color(look.dim)).id;
            ui.add_space(space::XS);
            let hint = if self.range.is_empty() { "The words to show" } else { "" };
            let field = ui::text_field(ui, look, "link_text", &mut WindowField(&mut self.typed_text), hint).labelled_by(name);
            target(ui.ctx(), "link:text", field.rect);
            ui.add_space(space::M);
        }
        let name = ui.label(RichText::new("Link").size(text::NOTE).color(look.dim)).id;
        ui.add_space(space::XS);
        let field =
            ui::text_field(ui, look, "link_address", &mut WindowField(&mut self.typed), "Paste a link, or choose a place below").labelled_by(name);
        target(ui.ctx(), "link:address", field.rect);
        if opening {
            field.request_focus();
            // An address that is there already is replaced by what is typed.
            let mut state = egui::TextEdit::load_state(ui.ctx(), field.id).unwrap_or_default();
            let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(self.typed.chars().count()));
            state.cursor.set_char_range(Some(all));
            state.store(ui.ctx(), field.id);
        }
        if field.changed() {
            // What is typed is an address or part of a name, never the place itself.
            (self.place, self.lost) = (None, None);
            self.filter.clone_from(&self.typed);
        }
        ui.add_space(space::XS);
        // Always there, so that the buttons stand still.
        ui.allocate_ui(egui::vec2(ui.available_width(), NOTE_HEIGHT), |ui| {
            ui.set_min_height(NOTE_HEIGHT);
            if let Some(note) = self.note() {
                ui.label(RichText::new(note).size(text::NOTE).color(look.dim));
            }
        });
        ui.add_space(space::S);
        // Nothing fits: no name above nothing. Its line stays, so that the buttons stand still.
        let name = if self.shown().next().is_some() { "In this document" } else { " " };
        ui.label(RichText::new(name).size(text::NOTE).color(look.dim));
        ui.add_space(space::XS);
        if let Some(chosen) = self.list(ui, look) {
            self.typed = chosen.name().to_string();
            (self.place, self.lost) = (Some(chosen), None);
        }
    }

    /// The list of places: the one that was clicked.
    fn list(&mut self, ui: &mut Ui, look: &Look) -> Option<Place> {
        let shown: Vec<&(Place, f32)> = self.shown().collect();
        let room = (ui.ctx().content_rect().height() - REST).clamp(LIST.start, LIST.end);
        let height = room.min(self.places.len() as f32 * SIDE_ROW_H);
        let mut area = egui::ScrollArea::vertical().id_salt("link_places").max_height(height).min_scrolled_height(height).auto_shrink(false);
        if self.scroll_to_place
            && let Some(i) = shown.iter().position(|(p, _)| self.place.as_ref() == Some(p))
        {
            area = area.vertical_scroll_offset((i as f32 * SIDE_ROW_H - height / 2.0).max(0.0));
        }
        let mut chosen = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            area.show_rows(ui, SIDE_ROW_H, shown.len(), |ui, rows| {
                for (i, (place, indent)) in shown.iter().enumerate().skip(rows.start).take(rows.len()) {
                    let row = SideRow {
                        // Without the room that a row keeps for its arrow and icon.
                        indent: indent - 34.0,
                        arrow: None,
                        icon: None,
                        icon_colour: None,
                        busy: false,
                        name: place.name(),
                        note: matches!(place, Place::Bookmark(_)).then_some("Bookmark"),
                        count: None,
                        sub: None,
                        selected: self.place.as_ref() == Some(place),
                        bad: false,
                    };
                    let drawn = ui.push_id(i, |ui| ui::side_row(ui, look, row)).inner.response;
                    if ui.clip_rect().contains(drawn.rect.center()) {
                        target(ui.ctx(), &format!("link:place:{i}:{}", place.name()), drawn.rect);
                    }
                    if drawn.clicked() {
                        chosen = Some(place.clone());
                    }
                }
            });
        });
        self.scroll_to_place = false;
        chosen
    }

    /// Insert or Save: whether the window closes.
    fn save(&mut self, app: &mut WordApp) -> bool {
        if !self.ready() {
            return false;
        }
        let words = self.words.as_deref().unwrap_or_default();
        let retyped = self.words.is_some() && !self.typed_text.trim().is_empty() && self.typed_text != words;
        let mut params = match self.goal() {
            Goal::Nothing => return false,
            Goal::Same if !retyped => return true,
            Goal::Same => json!({ "url": self.old.as_ref().map(|o| &o.address) }),
            Goal::Address(url) => json!({ "url": url }),
            Goal::Place(Place::Top) => json!({ "top": true }),
            Goal::Place(Place::Bookmark(name)) => json!({ "bookmark": name }),
            Goal::Place(Place::Heading { at, .. }) => {
                let Some(pos) = self.body.pos(at.start) else { return false };
                json!({ "heading": pos.path.last() })
            }
        };
        if retyped {
            params["text"] = json!(self.typed_text);
        } else if self.range.is_empty() {
            params["text"] = json!(self.typed.trim());
        }
        self.change(app, COMMAND, params, retyped || self.range.is_empty())
    }

    /// Remove link: whether the window closes.
    fn remove(&mut self, app: &mut WordApp) -> bool {
        !self.stale && self.locked.is_none() && self.old.is_some() && self.change(app, "insert.removeLink", json!({}), false)
    }

    /// Runs `command` on the words. The caret goes back to where it was, unless `types` new ones: then it
    /// stays after them.
    fn change(&mut self, app: &mut WordApp, command: &str, params: Value, types: bool) -> bool {
        let (Some(a), Some(b)) = (self.text.pos(self.range.start), self.text.pos(self.range.end)) else { return false };
        let caret = app.session.sel.clone();
        let before = Text::read(&app.session.doc, caret.focus.story);
        app.canvas.keep_view = true;
        let done = app.run("select.range", json!({ "anchor": a, "focus": b })).and_then(|_| app.run(command, params.clone()));
        app.canvas.keep_view = false;
        // The mark that a heading gets moves what comes after it.
        let after = Text::read(&app.session.doc, caret.focus.story);
        let again = |pos: &Pos| {
            let at = before.at(pos)?;
            after.pos(before.moved(&after, &(at..at))?.start)
        };
        if done.is_err() || !types {
            let (anchor, focus) = (again(&caret.anchor).unwrap_or(caret.anchor), again(&caret.focus).unwrap_or(caret.focus));
            if let Err(e) = app.run("select.range", json!({ "anchor": anchor, "focus": focus })) {
                log::warn!("select.range: {e}");
            }
        }
        if let Err(e) = done {
            log::warn!("{command}: {e}");
            app.status(e);
            return false;
        }
        if params.get("heading").is_some() {
            // Repeat (F4) knows it by its number only, and that may be another heading by then.
            app.session.last_command = None;
        }
        true
    }
}

/// Everything in the document that a link can go to, with how far it is indented.
fn places(session: &mut Session, body: &Text) -> Vec<(Place, f32)> {
    let targets = session.run("link.targets", &json!({})).unwrap_or_default();
    let mut out = vec![(Place::Top, 0.0)];
    let list = |name: &str| targets[name].as_array().cloned().unwrap_or_default();
    for h in list("headings") {
        let block = h["block"].as_u64().and_then(|b| usize::try_from(b).ok());
        let (Some(at), Some(text), Some(level)) = (block.and_then(|b| body.paragraph(&Path::top(b))), h["text"].as_str(), h["level"].as_u64()) else {
            continue;
        };
        let deep = level.clamp(1, 6) as f32 - 1.0;
        out.push((Place::Heading { text: text.to_string(), level, at }, deep * space::L));
    }
    out.extend(list("bookmarks").iter().filter_map(|b| Some((Place::Bookmark(b.as_str()?.to_string()), 0.0))));
    out
}

/// The place in the list that `address` goes to.
fn place_of(doc: &Document, body: &Text, places: &[(Place, f32)], address: &str) -> Option<Place> {
    let name = address.strip_prefix('#')?;
    let find = |wanted: &dyn Fn(&Place) -> bool| places.iter().map(|(p, _)| p).find(|p| wanted(p)).cloned();
    if address == TOP_ADDRESS {
        return Some(Place::Top);
    }
    if let Some(p) = find(&|p| matches!(p, Place::Bookmark(b) if b == name)) {
        return Some(p);
    }
    // A hidden bookmark: the heading it stands in.
    let (_, pos) = doc.bookmarks().into_iter().find(|(n, _)| n == name)?;
    let at = body.at(&pos)?;
    find(&|p| matches!(p, Place::Heading { at: h, .. } if h.start <= at && at <= h.end))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "link_window_tests.rs"]
mod tests;
