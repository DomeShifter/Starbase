//! Card 293 S3: the one "New" popup every app uses to make a file (Kanban board, notebook,
//! document, spreadsheet, presentation). Name (pre-filled and selected, Enter creates), Save in +
//! Change… (the shared folder picker), Start from (template cards, only where the host gives
//! some), a clash note, a view-only note, Cancel / ✕ / Esc that make nothing, and Create.
//!
//! Like the Share window it does no network: it draws [`NewState`] and reports [`NewEvent`]s. The
//! host sends [`NewAsk::query`] (`POST api/new`, card 293 S2) on [`NewEvent::Create`], then calls
//! [`NewState::failed`] or closes the popup and opens the file. The idempotency token is the
//! host's (random, made once per popup) and stays the same for every retry of this popup.

use super::folder_browse::{Ask, FolderBrowse, Place};
use super::{
    BIG_DIALOG_NARROW, DIALOG_RADIUS, Look, PickAction, PickRow, PickView, folder_picker, primary_button, secondary_button, text_field,
    warning_colour,
};
use crate::current::{space, text};
use crate::half_written::WindowField;
use egui::{Color32, CornerRadius, FontId, Frame, Key, Margin, Rect, RichText, Sense, Stroke, Ui, vec2};

/// After this many seconds of Creating the popup says it is still trying.
pub const SLOW_AFTER: f64 = 8.0;
/// The host gives up on the request after this many seconds and calls [`NewState::failed`].
pub const GIVE_UP_AFTER: f64 = 30.0;
pub const SLOW: &str = "Starbase is slow to answer. Still trying…";
pub const OFFLINE: &str = "Could not reach Starbase. Nothing was lost: press Create to try again.";
/// [`OFFLINE`] where the button reads Save.
pub const OFFLINE_SAVE: &str = "Could not reach Starbase. Nothing was lost: press Save to try again.";
/// The popup gave up while the open document was still being saved, so nothing was asked of Starbase yet.
pub const STILL_SAVING: &str = "This template is still being saved. Press Create to try again.";
/// [`STILL_SAVING`] for Save as template.
pub const STILL_SAVING_DOCUMENT: &str = "This document is still being saved. Press Save to try again.";
pub const NEW_TAB: &str = "Opens in a new tab";
/// The popup's width on a wide window; below [`BIG_DIALOG_NARROW`] it fills the window.
pub const NEW_DIALOG_WIDTH: f32 = 540.0;
const GUTTER: f32 = 16.0;
const CARD_H: f32 = 148.0;
const PREVIEW_H: f32 = 64.0;
/// The popup's height without its cards, with a note and an error in it.
const AROUND_CARDS: f32 = 460.0;
/// Template descriptions show this many lines (then an ellipsis).
const BLURB_ROWS: usize = 2;
/// Names on the cards, the same.
const NAME_ROWS: usize = 2;

/// What is being made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewKind {
    Board,
    Notebook,
    Document,
    Spreadsheet,
    Presentation,
}

impl NewKind {
    pub const ALL: [NewKind; 5] = [NewKind::Board, NewKind::Notebook, NewKind::Document, NewKind::Spreadsheet, NewKind::Presentation];

    pub fn title(self) -> &'static str {
        match self {
            NewKind::Board => "New Kanban board",
            NewKind::Notebook => "New notebook",
            NewKind::Document => "New document",
            NewKind::Spreadsheet => "New spreadsheet",
            NewKind::Presentation => "New presentation",
        }
    }

    /// The kind's default name: the shared one (`starbase_templates::names`).
    pub fn default_name(self) -> &'static str {
        starbase_templates::names::default_stem(self.api())
    }

    /// `kind=` in `api/new`.
    pub fn api(self) -> &'static str {
        match self {
            NewKind::Board => "board",
            NewKind::Notebook => "notes",
            NewKind::Document => "doc",
            NewKind::Spreadsheet => "sheet",
            NewKind::Presentation => "slides",
        }
    }

    /// The ending the server adds: the shared one (`starbase_templates::names`).
    pub fn ending(self) -> &'static str {
        starbase_templates::names::ending(self.api()).unwrap_or("")
    }
}

/// One "Start from" card the host offers (a template). Blank is added by the popup itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    /// `template=` in `api/new`; "" = Blank.
    pub key: String,
    pub name: String,
    pub blurb: String,
    /// The card's small picture (PNG bytes); none = a page with a few lines (Blank stays empty).
    pub preview: Option<&'static [u8]>,
}

impl Choice {
    pub fn new(key: &str, name: &str, blurb: &str) -> Self {
        Choice { key: key.into(), name: name.into(), blurb: blurb.into(), preview: None }
    }

    pub fn with_preview(mut self, png: Option<&'static [u8]>) -> Self {
        self.preview = png;
        self
    }

    pub fn blank() -> Self {
        Choice::new("", "Blank", "An empty page")
    }
}

/// What the popup is open for (card 629). The name, the place, the picker, the clash note, the errors
/// and the token work the same for all three.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Purpose {
    /// A new file: Blank or one of the view's choices.
    #[default]
    New,
    /// Save as template: `key` names the file it is made from (`template=`).
    SaveTemplate { key: String },
    /// A new file from this one template.
    From(Choice),
}

pub const TEMPLATE_LINE: &str = "Comments are left out. Everything else in the file is kept.";

/// What the message bar says after Save as template; `name` without its ending.
pub fn template_saved(name: &str) -> String {
    format!("Saved as a template: “{name}”. To use it, right-click it in Drive and choose New document from it.")
}

impl Purpose {
    /// Save as template, or a new file from it: `id` is the file on the server.
    pub fn file_key(id: &str) -> String {
        format!("file:{id}")
    }

    fn saves_template(&self) -> bool {
        matches!(self, Purpose::SaveTemplate { .. })
    }

    /// The main button's word.
    pub fn verb(&self) -> &'static str {
        if self.saves_template() { "Save" } else { "Create" }
    }

    /// The words when Starbase did not answer: [`OFFLINE`], naming the button that is there.
    pub fn offline(&self) -> &'static str {
        if self.saves_template() { OFFLINE_SAVE } else { OFFLINE }
    }

    /// The words when the open document's own save took too long: [`STILL_SAVING`].
    pub fn still_saving(&self) -> &'static str {
        if self.saves_template() { STILL_SAVING_DOCUMENT } else { STILL_SAVING }
    }
}

/// What the host knows about the place and the choices (redrawn every frame).
pub struct NewView<'a> {
    /// "My files › Home projects"; empty = no "Save in" row (notebooks have no folder).
    pub place_words: &'a str,
    /// "Home projects" (for the notes).
    pub place_name: &'a str,
    /// Names already in that folder (from its listing), for the clash note.
    pub taken: &'a [String],
    /// The place is view-only: Some(owner's display name, "" when unknown).
    pub view_only: Option<&'a str>,
    /// The default place was view-only, so the popup fell back to My files: its name.
    pub fell_back_from: Option<&'a str>,
    /// Templates (Blank is added first). Empty = no "Start from" row (Kanban, Notes).
    pub choices: &'a [Choice],
    /// Show "Opens in a new tab" (opened from inside a file).
    pub new_tab: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Editing,
    /// Create was pressed at this time (`ctx.input().time`).
    Creating {
        since: f64,
    },
    /// The request failed: the words show above the footer, Create works again.
    Failed(String),
}

/// The request the host sends.
#[derive(Clone, Debug, PartialEq)]
pub struct NewAsk {
    pub kind: NewKind,
    /// The stem (no ending), trimmed.
    pub name: String,
    pub place: String,
    pub folder: String,
    /// "" = Blank.
    pub template: String,
    /// `as=template`: a template is made of `template`, not a new file from it.
    pub as_template: bool,
    pub token: String,
}

impl NewAsk {
    /// `api/new?kind=…&name=…&folder=…[&template=…][&as=template]&token=…` (POST, no body).
    pub fn query(&self) -> String {
        let mut q = format!("api/new?kind={}&name={}&folder={}", self.kind.api(), enc(&self.name), enc(&self.folder));
        if !self.template.is_empty() {
            q += &format!("&template={}", enc(&self.template));
        }
        if self.as_template {
            q += "&as=template";
        }
        q + &format!("&token={}", enc(&self.token))
    }
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub enum NewEvent {
    Create(NewAsk),
    Cancel,
    /// Change… was pressed: call [`NewState::open_picker`] and answer its [`Ask::Browse`].
    Change,
    /// The picker wants a folder listing: answer with `state.picker.set_folders`.
    Browse(Ask),
    /// "+ New folder" in the picker.
    NewFolder,
    /// Save here: the popup now saves in this place / folder (the host updates the view's words).
    Chosen {
        place: String,
        folder: String,
    },
    Picked(usize),
    NameEdited,
}

pub struct NewOut {
    pub events: Vec<NewEvent>,
    pub targets: Vec<(String, Rect)>,
    pub name_id: Option<egui::Id>,
    pub change_id: Option<egui::Id>,
    pub card_ids: Vec<egui::Id>,
}

/// The popup's own state (the host keeps it while the popup is open).
pub struct NewState {
    pub kind: NewKind,
    pub purpose: Purpose,
    pub name: String,
    pub name_touched: bool,
    /// Index into Blank + the view's choices.
    pub picked: usize,
    pub token: String,
    /// The token the popup opened with; a changed ask gets `<token0>-<n>` (see `try_create`).
    token0: String,
    /// The last ask sent (name, place, folder, template) and how many fresh tokens were made.
    sent: Option<[String; 4]>,
    retries: u32,
    pub place: String,
    pub folder: String,
    pub phase: Phase,
    pub picker: Option<FolderBrowse>,
    pub picker_search: String,
    opened: bool,
    focus_change: bool,
}

impl NewState {
    /// A popup for `kind` saving in `folder` of `place`, with the host's random `token`.
    pub fn new(kind: NewKind, place: &str, folder: &str, token: &str) -> Self {
        NewState {
            kind,
            purpose: Purpose::New,
            name: kind.default_name().into(),
            name_touched: false,
            picked: 0,
            token: token.into(),
            token0: token.into(),
            sent: None,
            retries: 0,
            place: place.into(),
            folder: folder.into(),
            phase: Phase::Editing,
            picker: None,
            picker_search: String::new(),
            opened: false,
            focus_change: false,
        }
    }

    /// The same popup for a template (card 629), with `name` in the name field.
    pub fn with_purpose(mut self, purpose: Purpose, name: &str) -> Self {
        self.purpose = purpose;
        self.name = name.into();
        self
    }

    /// "Save as template", or the kind's "New document".
    pub fn title(&self) -> &'static str {
        if self.purpose.saves_template() { "Save as template" } else { self.kind.title() }
    }

    /// The ending the file gets.
    pub fn ending(&self) -> &'static str {
        if self.purpose.saves_template() { starbase_templates::names::TEMPLATE_ENDING } else { self.kind.ending() }
    }

    pub fn creating(&self) -> bool {
        matches!(self.phase, Phase::Creating { .. })
    }

    /// The request failed (server words, or [`OFFLINE`]): name, place, template and token kept.
    pub fn failed(&mut self, words: &str) {
        self.phase = Phase::Failed(words.into());
    }

    /// Picks card `i` (0 = Blank). An untouched name follows the template's name.
    pub fn pick(&mut self, i: usize, choices: &[Choice]) {
        if i > choices.len() || self.purpose != Purpose::New {
            return;
        }
        self.picked = i;
        if !self.name_touched {
            self.name = if i == 0 { self.kind.default_name().into() } else { choices[i - 1].name.clone() };
        }
    }

    /// Opens the folder picker ("Save in") at the current folder; answer the returned ask.
    pub fn open_picker(&mut self, places: Vec<Place>) -> Ask {
        let b = FolderBrowse::new("Save in", "Save in", "new:picker", places, &self.place, &self.folder);
        let ask = b.browse();
        self.picker = Some(b);
        self.picker_search.clear();
        ask
    }

    /// The red words for a bad name, if any.
    pub fn name_problem(&self) -> Option<String> {
        name_problem(self.kind, &self.name)
    }

    fn ask(&self, choices: &[Choice]) -> NewAsk {
        let template = match &self.purpose {
            Purpose::SaveTemplate { key } => key.clone(),
            Purpose::From(c) => c.key.clone(),
            Purpose::New if self.picked == 0 => String::new(),
            Purpose::New => choices.get(self.picked - 1).map(|c| c.key.clone()).unwrap_or_default(),
        };
        NewAsk {
            kind: self.kind,
            name: self.name.trim().into(),
            place: self.place.clone(),
            folder: self.folder.clone(),
            template,
            as_template: self.purpose.saves_template(),
            token: self.token.clone(),
        }
    }

    /// Create pressed: one request, then nothing more until it answers.
    fn try_create(&mut self, view: &NewView<'_>, now: f64, events: &mut Vec<NewEvent>) {
        if self.creating() || self.name_problem().is_some() || view.view_only.is_some() {
            return;
        }
        // A retry after a lost reply keeps its token (the server answers the first file again). But
        // once the name, place, folder or template was changed, the server must see a NEW ask, or it
        // would answer with the first file's reply for the old choices.
        let ask = self.ask(view.choices);
        let now_ask = [ask.name.clone(), ask.place.clone(), ask.folder.clone(), ask.template.clone()];
        if self.sent.as_ref().is_some_and(|s| *s != now_ask) {
            self.retries += 1;
            self.token = format!("{}-{}", self.token0, self.retries);
        }
        self.sent = Some(now_ask);
        self.phase = Phase::Creating { since: now };
        events.push(NewEvent::Create(NewAsk { token: self.token.clone(), ..ask }));
    }
}

/// "Type a name", "A name can't contain / or \", "That name is too long (N characters at most)".
pub fn name_problem(_kind: NewKind, name: &str) -> Option<String> {
    // The server's own rule and words (card 340): the popup refuses exactly what the server would.
    starbase_templates::names::problem(name).map(str::to_string)
}

/// The name as the server stores it: `: * ? " < > |` become "-", direction marks go, leading dots
/// and spaces go ("." or ".." leave nothing: the kind's default name), as the store's `clean_name`.
pub fn clean_stem(kind: NewKind, name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .filter(|c| !matches!(*c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}'))
        .map(|c| if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || (c as u32) < 0x20 { '-' } else { c })
        .collect();
    let s = s.trim_start_matches(['.', ' ']);
    if s.is_empty() && !name.trim().is_empty() { kind.default_name().to_string() } else { s.trim_end().to_string() }
}

/// The name the server will give when `name` is already in the folder: "Garden jobs (2)".
/// `ending` is the one the file gets: a template has its own.
pub fn clash_name(kind: NewKind, ending: &str, name: &str, taken: &[String]) -> Option<String> {
    let cleaned = clean_stem(kind, name);
    let stem = cleaned.as_str();
    let has = |s: &str| {
        let full = format!("{s}{ending}").to_lowercase();
        taken.iter().any(|t| t.to_lowercase() == full)
    };
    if stem.is_empty() || !has(stem) {
        return None;
    }
    (2..).map(|n| format!("{stem} ({n})")).find(|s| !has(s))
}

type Icon<'i> = &'i dyn Fn(&str, Color32) -> Option<egui::Image<'static>>;

/// "My files › Work › 2026 › Plans" shortened to fit `room` px: the middle folders go first
/// ("My files › … › Plans"), then the start ("… › Plans"); the last folder always stays.
pub fn fit_place(words: &str, room: f32, width: &dyn Fn(&str) -> f32) -> String {
    const SEP: &str = " \u{203a} ";
    if width(words) <= room {
        return words.to_string();
    }
    let parts: Vec<&str> = words.split(SEP).collect();
    if parts.len() > 2 {
        let mid = format!("{}{SEP}\u{2026}{SEP}{}", parts[0], parts[parts.len() - 1]);
        if width(&mid) <= room {
            return mid;
        }
    }
    match parts.last() {
        Some(last) if parts.len() > 1 => format!("\u{2026}{SEP}{last}"),
        _ => words.to_string(),
    }
}

fn note_line(ui: &mut Ui, icon: Icon<'_>, name: &str, colour: Color32, words: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        if let Some(img) = icon(name, colour) {
            ui.add(img.fit_to_exact_size(vec2(16.0, 16.0)));
        }
        ui.label(RichText::new(words).size(text::NOTE).color(colour));
    });
}

/// Draws the popup (and its picker when open). `icon(name, colour)` gives "close", "folder",
/// "check", "error", "warning", "info" and the picker's icons.
pub fn new_dialog(ctx: &egui::Context, look: &Look, state: &mut NewState, view: &NewView<'_>, icon: Icon<'_>) -> NewOut {
    let mut out = NewOut { events: Vec::new(), targets: Vec::new(), name_id: None, change_id: None, card_ids: Vec::new() };
    let screen = ctx.content_rect();
    let narrow = screen.width() < BIG_DIALOG_NARROW;
    let dark = look.dialog == Look::DARK.dialog;
    let now = ctx.input(|i| i.time);
    let picker_open = state.picker.is_some();
    let esc = ctx.input(|i| i.key_pressed(Key::Escape));
    let enter = !picker_open && ctx.input(|i| i.key_pressed(Key::Enter));
    let creating = state.creating();
    let problem = state.name_problem();
    let can_create = problem.is_none() && view.view_only.is_none() && !creating;
    let (pad, radius) = if narrow { (GUTTER, 0) } else { (space::XL, DIALOG_RADIUS) };
    let inner_w = if narrow { screen.width() - 2.0 * pad } else { NEW_DIALOG_WIDTH - 2.0 * pad };
    let frame = Frame::new()
        .fill(look.dialog)
        .inner_margin(Margin::same(pad as i8))
        .corner_radius(CornerRadius::same(radius))
        .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: Color32::from_black_alpha(60) });
    let mut close_rect = Rect::NOTHING;
    let mut keep_focus: Vec<egui::Id> = Vec::new();
    let modal = egui::Modal::new(egui::Id::unique("starbase_new_dialog")).frame(frame).backdrop_color(super::scrim()).show(ctx, |ui| {
        ui.set_width(inner_w);
        if narrow {
            ui.set_min_height(screen.height() - 2.0 * pad);
        }
        let top = ui.cursor().min;
        // Title, with room for ✕ at the right (drawn last so Tab reaches it last).
        ui.horizontal(|ui| {
            ui.set_min_height(32.0);
            let t = ui.label(RichText::new(state.title()).size(text::TITLE).color(look.text));
            out.targets.push((format!("new:title:{}", state.title()), t.rect));
            close_rect = Rect::from_min_size(egui::pos2(top.x + inner_w - 32.0, top.y), vec2(32.0, 32.0));
        });
        ui.add_space(space::M);
        ui.label(RichText::new("Name").size(text::LABEL).color(look.text));
        ui.add_space(space::XS);
        let r = ui.add_enabled_ui(!creating, |ui| text_field(ui, look, "new_name", &mut WindowField(&mut state.name), "Name")).inner;
        out.name_id = Some(r.id);
        out.targets.push(("new:name".into(), r.rect));
        if r.changed() {
            state.name_touched = true;
            out.events.push(NewEvent::NameEdited);
        }
        if !state.opened {
            state.opened = true;
            r.request_focus();
            let mut s = egui::TextEdit::load_state(ctx, r.id).unwrap_or_default();
            let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(state.name.chars().count()));
            s.cursor.set_char_range(Some(all));
            s.store(ctx, r.id);
        }
        if let Some(words) = &problem {
            ui.add_space(space::XS);
            note_line(ui, icon, "error", look.danger, words);
        } else if let Some(second) = clash_name(state.kind, state.ending(), &state.name, view.taken) {
            ui.add_space(space::XS);
            let words =
                format!("“{}” is already in {}. {} makes a second one called “{second}”.", state.name.trim(), view.place_name, state.purpose.verb());
            note_line(ui, icon, "warning", warning_colour(dark), &words);
        }
        // No place words = the file has no folder (a notebook, card 311): no "Save in" row.
        if !view.place_words.is_empty() {
            ui.add_space(space::L);
            ui.label(RichText::new("Save in").size(text::LABEL).color(look.text));
            ui.add_space(space::XS);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let c = ui.add_enabled(!creating, secondary_button(look, "Change…"));
                    out.change_id = Some(c.id);
                    out.targets.push(("new:change".into(), c.rect));
                    if state.focus_change {
                        state.focus_change = false;
                        c.request_focus();
                    }
                    if c.clicked() {
                        out.events.push(NewEvent::Change);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = space::S;
                        if let Some(img) = icon("folder", look.dim) {
                            ui.add(img.fit_to_exact_size(vec2(18.0, 18.0)));
                        }
                        let room = (ui.available_width() - 18.0 - space::S).max(0.0);
                        let words = fit_place(view.place_words, room, &|t: &str| {
                            ui.fonts_mut(|f| f.layout_no_wrap(t.to_string(), FontId::proportional(text::BODY), look.text).size().x)
                        });
                        let l = ui.add(egui::Label::new(RichText::new(&words).size(text::BODY).color(look.text)).truncate());
                        out.targets.push(("new:place".into(), l.rect));
                        out.targets.push((format!("new:place-text:{words}"), l.rect));
                    });
                });
            });
            if let Some(from) = view.fell_back_from {
                ui.add_space(space::XS);
                note_line(ui, icon, "info", look.dim, &format!("You can only view “{from}”, so this goes in My files."));
            }
            if let Some(owner) = view.view_only {
                let owner = if owner.is_empty() { "the owner" } else { owner };
                ui.add_space(space::XS);
                let words = format!("You can only view “{}”. Ask {owner} for edit access, or choose another place with Change…", view.place_name);
                note_line(ui, icon, "error", look.danger, &words);
            }
        }
        let from = match &state.purpose {
            Purpose::New => (!view.choices.is_empty()).then_some("Start from"),
            Purpose::From(_) => Some("Template"),
            Purpose::SaveTemplate { .. } => None,
        };
        if let Some(words) = from {
            ui.add_space(space::L);
            ui.label(RichText::new(words).size(text::LABEL).color(look.text));
            ui.add_space(space::XS);
            let count = if state.purpose == Purpose::New { view.choices.len() + 1 } else { 1 };
            if count <= 2 * per_row(narrow) {
                cards(ui, look, state, view, icon, inner_w, narrow, &mut out);
            } else {
                // Many templates of one's own: only the cards scroll, so the buttons stay in the window.
                let row = CARD_H + space::M;
                let room = (screen.height() - AROUND_CARDS).clamp(row, 2.5 * row);
                egui::ScrollArea::vertical().id_salt("new_cards").max_height(room).auto_shrink([false, true]).show(ui, |ui| {
                    cards(ui, look, state, view, icon, inner_w, narrow, &mut out);
                });
            }
        }
        if state.purpose.saves_template() {
            ui.add_space(space::L);
            let l = ui.label(RichText::new(TEMPLATE_LINE).size(text::LABEL).color(look.dim));
            out.targets.push(("new:template-line".into(), l.rect));
        }
        // The error after Create, and the slow line.
        if let Phase::Failed(words) = &state.phase {
            ui.add_space(space::M);
            Frame::new().stroke(Stroke::new(1.0, look.danger)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(space::S as i8)).show(
                ui,
                |ui| {
                    ui.set_width(ui.available_width());
                    note_line(ui, icon, "error", look.danger, words);
                },
            );
        }
        if let Phase::Creating { since } = state.phase
            && now - since >= SLOW_AFTER
        {
            ui.add_space(space::S);
            note_line(ui, icon, "info", look.dim, SLOW);
            ctx.request_repaint();
        } else if creating {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        // Footer: pinned to the bottom on a narrow window.
        let footer_h = rhythm_footer();
        if narrow {
            let room = top.y + screen.height() - 2.0 * pad - footer_h - ui.cursor().top();
            ui.add_space(room.max(space::L));
            ui.separator();
        } else {
            ui.add_space(space::L);
        }
        ui.horizontal(|ui| {
            ui.set_min_height(40.0);
            if view.new_tab {
                ui.label(RichText::new(NEW_TAB).size(text::NOTE).color(look.dim));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                let create = ui.add_enabled(can_create, primary_button(look, state.purpose.verb()));
                out.targets.push(("new:create".into(), create.rect));
                if create.clicked() {
                    state.try_create(view, now, &mut out.events);
                }
                if creating {
                    ui.add(egui::Spinner::new().size(16.0).color(look.accent));
                }
                let cancel = ui.add_enabled(!creating, secondary_button(look, "Cancel"));
                keep_focus.push(cancel.id);
                out.targets.push(("new:cancel".into(), cancel.rect));
                if cancel.clicked() {
                    out.events.push(NewEvent::Cancel);
                }
            });
        });
        // ✕ last in Tab order.
        let x = ui.interact(close_rect, ui.scope_id().with("new_close"), Sense::click());
        x.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !creating, "Close"));
        if let Some(img) = icon("close", look.dim) {
            img.paint_at(ui, Rect::from_center_size(close_rect.center(), vec2(20.0, 20.0)));
        }
        keep_focus.push(x.id);
        out.targets.push(("new:close".into(), close_rect));
        if x.clicked() && !creating {
            out.events.push(NewEvent::Cancel);
        }
        out.targets.push(("new:dialog".into(), Rect::from_min_max(top, ui.min_rect().max)));
    });
    // Enter creates unless a card, Cancel or ✕ has the key (they act on it themselves).
    let focused = ctx.memory(|m| m.focused());
    let on_other = focused.is_some_and(|f| out.card_ids.contains(&f) || keep_focus.contains(&f) || Some(f) == out.change_id);
    if enter && !on_other && !state.creating() {
        state.try_create(view, now, &mut out.events);
    }
    if !picker_open && !creating {
        // Esc always; a click on the dimmed page only while the name is untouched.
        if esc || (modal.backdrop_response.clicked() && !state.name_touched) {
            out.events.push(NewEvent::Cancel);
        }
    }
    out.events.dedup();
    if picker_open {
        picker(ctx, look, state, view, icon, esc, &mut out);
    }
    out
}

/// Cards beside each other.
fn per_row(narrow: bool) -> usize {
    if narrow { 2 } else { 4 }
}

fn rhythm_footer() -> f32 {
    40.0 + 2.0 * space::S
}

#[allow(clippy::too_many_arguments)]
fn cards(ui: &mut Ui, look: &Look, state: &mut NewState, view: &NewView<'_>, icon: Icon<'_>, inner_w: f32, narrow: bool, out: &mut NewOut) {
    let all: Vec<Choice> = match &state.purpose {
        Purpose::From(c) => vec![c.clone()],
        _ => std::iter::once(Choice::blank()).chain(view.choices.iter().cloned()).collect(),
    };
    let blank_first = state.purpose == Purpose::New;
    let per_row = per_row(narrow);
    let gap = space::M;
    let w = ((inner_w - gap * (per_row as f32 - 1.0)) / per_row as f32).floor();
    let mut go: Option<usize> = None;
    let creating = state.creating();
    for (row, chunk) in all.chunks(per_row).enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (j, c) in chunk.iter().enumerate() {
                let i = row * per_row + j;
                let (rect, r) = ui.allocate_exact_size(vec2(w, CARD_H), if creating { Sense::hover() } else { Sense::click() });
                let picked = state.picked == i;
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, !creating, picked, &c.name));
                out.card_ids.push(r.id);
                out.targets.push((format!("new:card:{}", c.name), rect));
                paint_card(ui, look, icon, rect, c, blank_first && i == 0, picked, r.hovered() || r.has_focus());
                if r.clicked() {
                    state.pick(i, view.choices);
                    out.events.push(NewEvent::Picked(i));
                }
                if r.gained_focus() {
                    r.scroll_to_me(None);
                }
                if r.has_focus() {
                    // Keep egui's own arrow-key focus walk off this card: we move the focus ourselves.
                    ui.memory_mut(|m| {
                        m.set_focus_lock_filter(r.id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() })
                    });
                    let step = ui.input_mut(|inp| {
                        let next = inp.consume_key(egui::Modifiers::NONE, Key::ArrowRight) || inp.consume_key(egui::Modifiers::NONE, Key::ArrowDown);
                        let back = inp.consume_key(egui::Modifiers::NONE, Key::ArrowLeft) || inp.consume_key(egui::Modifiers::NONE, Key::ArrowUp);
                        next as i32 - back as i32
                    });
                    if step != 0 {
                        go = Some((i as i32 + step).clamp(0, all.len() as i32 - 1) as usize);
                    }
                }
            }
        });
        ui.add_space(gap);
    }
    if let Some(g) = go {
        ui.memory_mut(|m| m.request_focus(out.card_ids[g]));
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_card(ui: &Ui, look: &Look, icon: Icon<'_>, rect: Rect, c: &Choice, blank: bool, picked: bool, hot: bool) {
    let p = ui.painter();
    let fill = if picked {
        look.selected
    } else if hot {
        look.hover
    } else {
        look.card
    };
    let stroke = if picked { Stroke::new(2.0, look.accent) } else { Stroke::new(1.0, look.edge) };
    p.rect(rect, CornerRadius::same(8), fill, stroke, egui::StrokeKind::Inside);
    // The preview: a page with a few lines (Blank stays empty).
    let page = Rect::from_min_size(rect.min + vec2(space::S, space::S), vec2(rect.width() - 2.0 * space::S, PREVIEW_H));
    p.rect(page, CornerRadius::same(4), Color32::WHITE, Stroke::new(1.0, look.edge), egui::StrokeKind::Inside);
    let tex = c.preview.and_then(|b| preview_texture(ui.ctx(), &c.key, b));
    if let Some(tex) = &tex {
        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        p.image(tex.id(), page.shrink(1.0), uv, Color32::WHITE);
    } else if !blank {
        let ink = Color32::from_gray(150);
        let mut y = page.top() + 12.0;
        for (n, frac) in [0.4, 0.75, 0.6, 0.75, 0.5].iter().enumerate() {
            let colour = if n == 0 { look.accent } else { ink };
            p.rect_filled(Rect::from_min_size(egui::pos2(page.left() + 12.0, y), vec2((page.width() - 24.0) * frac, 4.0)), 2.0, colour);
            y += 9.0;
        }
    }
    if picked && let Some(img) = icon("check", look.accent) {
        img.paint_at(ui, Rect::from_center_size(page.right_top() + vec2(-12.0, 12.0), vec2(18.0, 18.0)));
    }
    let x = rect.left() + space::S;
    let name_y = page.bottom() + space::S;
    let wrap = rect.width() - 2.0 * space::S;
    // A long name of somebody's own file: two lines, then an ellipsis, and one line under it.
    let mut job = egui::text::LayoutJob::simple(c.name.clone(), FontId::proportional(text::BODY), look.text, wrap);
    job.wrap.max_rows = NAME_ROWS;
    job.wrap.overflow_character = Some('\u{2026}');
    let name = p.layout_job(job);
    let (name_h, long) = (name.size().y, name.rows.len() > 1);
    p.galley(egui::pos2(x, name_y), name, look.text);
    // The description wraps to two lines and only then ends in an ellipsis (card 293 S7).
    let mut job = egui::text::LayoutJob::simple(c.blurb.clone(), FontId::proportional(text::NOTE), look.dim, wrap);
    job.wrap.max_rows = if long { 1 } else { BLURB_ROWS };
    job.wrap.break_anywhere = false;
    job.wrap.overflow_character = Some('\u{2026}');
    let blurb = p.layout_job(job);
    p.with_clip_rect(rect.shrink(1.0)).galley(egui::pos2(x, name_y + name_h + 2.0), blurb, look.dim);
}

/// The card's picture, decoded once per template and kept in the context.
fn preview_texture(ctx: &egui::Context, key: &str, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique(("new_dialog_preview", key));
    if let Some(t) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return t;
    }
    let tex = decode_png(bytes).map(|img| ctx.load_texture(format!("new_preview_{key}"), img, egui::TextureOptions::LINEAR));
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}

pub(crate) fn decode_png(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let px = &buf[..info.buffer_size()];
    let size = [info.width as usize, info.height as usize];
    match info.color_type {
        png::ColorType::Rgb => Some(egui::ColorImage::from_rgb(size, px)),
        png::ColorType::Rgba => Some(egui::ColorImage::from_rgba_unmultiplied(size, px)),
        _ => None,
    }
}

fn picker(ctx: &egui::Context, look: &Look, state: &mut NewState, view: &NewView<'_>, icon: Icon<'_>, esc: bool, out: &mut NewOut) {
    let Some(b) = &state.picker else { return };
    let rows: Vec<PickRow> = b.folders.iter().map(|f| PickRow { name: f.name.clone(), current: false, blocked: None, picked: false }).collect();
    let here = b.crumbs().join(" › ");
    let pv = PickView {
        title: "Save in",
        now_in: view.place_words,
        here: &here,
        can_back: !b.at.is_empty(),
        rows: &rows,
        loading: b.loading,
        main: "Save here",
        main_on: b.main_on(),
        new_folder: true,
        error: None,
        note: None,
    };
    let mut search = std::mem::take(&mut state.picker_search);
    let mut actions = folder_picker(ctx, look, &mut search, &pv, icon).actions;
    state.picker_search = search;
    if esc {
        actions.push(PickAction::Cancel);
    }
    for a in actions {
        let Some(b) = state.picker.as_mut() else { break };
        match a {
            PickAction::Back => {
                if let Some(ask) = b.up() {
                    out.events.push(NewEvent::Browse(ask));
                }
            }
            PickAction::Enter(i) => {
                if let Some(ask) = b.enter(i) {
                    out.events.push(NewEvent::Browse(ask));
                }
            }
            PickAction::NewFolder => out.events.push(NewEvent::NewFolder),
            PickAction::Main => {
                if let Some(Ask::Use { place, at }) = b.chosen() {
                    (state.place, state.folder) = (place.clone(), at.clone());
                    out.events.push(NewEvent::Chosen { place, folder: at });
                    state.picker = None;
                    state.focus_change = true;
                }
            }
            PickAction::Cancel => {
                state.picker = None;
                state.focus_change = true;
            }
            // The New popup never shows a load error, so it has no "Try again".
            PickAction::Retry => {}
        }
    }
}
