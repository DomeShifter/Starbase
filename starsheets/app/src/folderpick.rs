//! The shared folder picker (card #71): one pop-up for every place that asks "which folder?".
//!
//! Layout, top to bottom: title, a "Look in" drop-down (the folders the owner gave you, each by its last name, then Starbase Drive), a
//! clickable breadcrumb, a tall list of folders, a dim "Will use: …" line, then Cancel and a main
//! button that names the folder ("Use 2026"). Click a row to select it; double-click it or click
//! its ▸ to go inside. Keys: ↑ ↓ move, → / Enter go in, ← / Backspace go up, Ctrl+Enter presses
//! the main button, Esc cancels, typing jumps to the first folder starting with the letters.
//!
//! The picker never fetches anything itself. It returns [`Ask::Browse`] when it needs the folders
//! inside a place; the caller answers with [`FolderPick::set_folders`] (straight away for folders
//! it already has, or when the server replies). Every button and row registers a `house::target`
//! under the caller's prefix, and [`FolderPick::snapshot`] gives the state for the test hook.

// Only the web app's Settings uses it so far; the desktop build has no caller yet.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use egui::{Align, Align2, FontId, Key, Layout, RichText, Sense, Ui, vec2};
use serde_json::{Value as Json, json};
use starbase_design::current::{space, text};
use starbase_design::ui as blocks;

use crate::{house, theme};

/// One top-level place you can pick from.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// What the caller knows the place by ("" = your own Starbase Drive in Settings).
    pub id: String,
    /// What the strip and the breadcrumb show.
    pub label: String,
}

/// One folder in the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folder {
    pub name: String,
    /// A dim note at the right ("in use", "shared"), or "".
    pub note: String,
    /// Shows the ▸ arrow (it may have folders inside).
    pub inside: bool,
    /// Why it can't be chosen (greyed out, the reason on hover). You can still go inside.
    pub blocked: Option<String>,
}

impl Folder {
    /// A plain folder that may have folders inside.
    pub fn named(name: impl Into<String>) -> Self {
        Folder { name: name.into(), inside: true, ..Folder::default() }
    }
}

/// What the picker wants from its caller.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// List the folders inside `at` ("a/b", "" = the top) of `place`, then call `set_folders`.
    Browse { place: String, at: String },
    /// The main button: use this folder.
    Use { place: String, at: String },
    /// Cancel, ✕ or Esc: close without choosing.
    Cancel,
}

/// A key the picker reacts to (kept apart from egui so the tests can press them).
#[derive(Clone, Debug, PartialEq)]
pub enum Press {
    Up,
    Down,
    In,
    Out,
    Main,
    Cancel,
    /// Typed letters, with the time (seconds) they came.
    Typed(String, f64),
}

/// Typed letters within this many seconds of each other add up ("ho" → Holidays).
const TYPE_AHEAD: f64 = 1.0;
/// Height of the folder list: about nine rows.
const LIST_HEIGHT: f32 = 360.0;
/// The list never gets smaller than about three rows, however short the window.
const LIST_MIN: f32 = 110.0;
/// Everything in the dialog except the list (padding, title, place line, breadcrumb, note,
/// buttons, gaps) plus the space the dialog keeps from the window edge.
const CHROME: f32 = 330.0;
const WIDTH: f32 = 560.0;

/// A place shown by its last path part ("<user>/starbase-mounts/Work" -> "Work"). When two places end
/// in the same name, the folder it sits in is added ("Work · Photos") so they can be told apart.
pub fn short_name(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path)
}

fn short_places(mut places: Vec<Place>) -> Vec<Place> {
    let names: Vec<String> = places.iter().map(|p| short_name(&p.label).to_string()).collect();
    for (i, place) in places.iter_mut().enumerate() {
        let twice = names.iter().filter(|n| **n == names[i]).count() > 1;
        let path = place.label.trim_end_matches('/');
        let parent = path.rsplit('/').nth(1).filter(|p| !p.is_empty());
        place.label = match (twice, parent) {
            (true, Some(parent)) => format!("{} · {parent}", names[i]),
            _ => names[i].clone(),
        };
    }
    places
}

pub struct FolderPick {
    title: String,
    /// First word of the main button: "Use", "Add", "Move to".
    verb: String,
    /// Prefix of every test target, e.g. "settings:folders:drive".
    prefix: String,
    places: Vec<Place>,
    place: usize,
    at: Vec<String>,
    folders: Vec<Folder>,
    loading: bool,
    selected: Option<usize>,
    /// Why the folder you are in can't be used itself (see [`Self::block_here`]).
    here_blocked: Option<String>,
    typed: String,
    typed_at: f64,
}

impl FolderPick {
    /// A picker looking at `at` ("a/b") in the place with id `place` (the first place when
    /// unknown). Call [`Self::browse`] to get its first [`Ask::Browse`].
    pub fn new(title: &str, verb: &str, prefix: &str, places: Vec<Place>, place: &str, at: &str) -> Self {
        let index = places.iter().position(|p| p.id == place).unwrap_or(0);
        let places = short_places(places);
        FolderPick {
            title: title.to_string(),
            verb: verb.to_string(),
            prefix: prefix.to_string(),
            places,
            place: index,
            at: at.split('/').filter(|s| !s.is_empty()).map(str::to_string).collect(),
            folders: Vec::new(),
            loading: true,
            selected: None,
            here_blocked: None,
            typed: String::new(),
            typed_at: f64::NEG_INFINITY,
        }
    }

    /// Swap in a fresh list of places (the account's folders arrived after the picker opened,
    /// e.g. right after the owner gave this account a server folder). Stays in the same place
    /// when it is still there; true when the list changed.
    pub fn set_places(&mut self, places: Vec<Place>) -> bool {
        let places = short_places(places);
        if places.iter().map(|p| &p.id).eq(self.places.iter().map(|p| &p.id)) {
            return false;
        }
        let id = self.place_id().to_string();
        self.place = places.iter().position(|p| p.id == id).unwrap_or(0);
        self.places = places;
        true
    }

    pub fn place_id(&self) -> &str {
        self.places.get(self.place).map_or("", |p| p.id.as_str())
    }

    fn place_label(&self) -> &str {
        self.places.get(self.place).map_or("", |p| p.label.as_str())
    }

    /// The folder you are in, "a/b" ("" = the top of the place).
    pub fn at(&self) -> String {
        self.at.join("/")
    }

    /// Asks for the folders where the picker is looking now.
    pub fn browse(&self) -> Ask {
        Ask::Browse { place: self.place_id().to_string(), at: self.at() }
    }

    /// The answer to a [`Ask::Browse`]. An answer for somewhere the picker has since left is
    /// dropped, so a slow reply can't fill the wrong list.
    pub fn set_folders(&mut self, place: &str, at: &str, folders: Vec<Folder>) {
        if place == self.place_id() && at == self.at() {
            self.folders = folders;
            self.loading = false;
            self.selected = None;
        }
    }

    /// Marks the folder you are in as unusable (`Some(why)`), e.g. a view-only shared folder or
    /// the folder being moved: with no row selected the main button is then off. Call it right
    /// after [`Self::set_folders`]; going elsewhere clears it.
    pub fn block_here(&mut self, place: &str, at: &str, why: Option<String>) {
        if place == self.place_id() && at == self.at() {
            self.here_blocked = why;
        }
    }

    fn go(&mut self, place: usize, at: Vec<String>) -> Ask {
        (self.place, self.at) = (place, at);
        (self.folders, self.loading, self.selected, self.here_blocked) = (Vec::new(), true, None, None);
        self.browse()
    }

    /// Goes inside folder `i` of the list.
    fn enter(&mut self, i: usize) -> Option<Ask> {
        let name = self.folders.get(i)?.name.clone();
        let mut at = self.at.clone();
        at.push(name);
        Some(self.go(self.place, at))
    }

    /// Goes up one level (nothing at the top of a place).
    fn up(&mut self) -> Option<Ask> {
        let mut at = self.at.clone();
        at.pop()?;
        Some(self.go(self.place, at))
    }

    /// The breadcrumb: the place, then each folder down to where you are.
    pub fn crumbs(&self) -> Vec<String> {
        std::iter::once(self.place_label().to_string()).chain(self.at.iter().cloned()).collect()
    }

    /// The folder the main button would use: the selected row, else the folder you are in.
    fn target(&self) -> Vec<String> {
        let mut at = self.at.clone();
        if let Some(f) = self.selected.and_then(|i| self.folders.get(i)) {
            at.push(f.name.clone());
        }
        at
    }

    /// The main button's words: "Use 2026", "Use Starbase Drive".
    pub fn main_label(&self) -> String {
        let target = self.target();
        format!("{} {}", self.verb, target.last().map_or(self.place_label(), String::as_str))
    }

    /// Whether the main button works: not while loading, not on a greyed-out row.
    pub fn main_on(&self) -> bool {
        !self.loading
            && match self.selected.and_then(|i| self.folders.get(i)) {
                Some(f) => f.blocked.is_none(),
                None => self.here_blocked.is_none(),
            }
    }

    /// "Will use: Starbase Drive › Pictures › 2026".
    pub fn will_use(&self) -> String {
        let parts: Vec<String> = std::iter::once(self.place_label().to_string()).chain(self.target()).collect();
        format!("Will use: {}", parts.join(" › "))
    }

    fn chosen(&self) -> Option<Ask> {
        self.main_on().then(|| Ask::Use { place: self.place_id().to_string(), at: self.target().join("/") })
    }

    /// Selects row `i` (a greyed-out row can't be selected).
    fn select(&mut self, i: usize) {
        if self.folders.get(i).is_some_and(|f| f.blocked.is_none()) {
            self.selected = Some(i);
        }
    }

    /// A key press (see the module docs).
    pub fn press(&mut self, key: Press) -> Option<Ask> {
        let open: Vec<usize> = (0..self.folders.len()).filter(|&i| self.folders[i].blocked.is_none()).collect();
        match key {
            Press::Down => {
                let next = match self.selected {
                    None => open.first(),
                    Some(s) => open.iter().find(|&&i| i > s).or(open.last()),
                };
                self.selected = next.copied();
                None
            }
            Press::Up => {
                let next = match self.selected {
                    None => open.last(),
                    Some(s) => open.iter().rev().find(|&&i| i < s).or(open.first()),
                };
                self.selected = next.copied();
                None
            }
            Press::In => self.selected.and_then(|i| self.enter(i)),
            Press::Out => self.up(),
            Press::Main => self.chosen(),
            Press::Cancel => Some(Ask::Cancel),
            Press::Typed(letters, now) => {
                if now - self.typed_at > TYPE_AHEAD {
                    self.typed.clear();
                }
                self.typed_at = now;
                self.typed.push_str(&letters.to_lowercase());
                let hit = open.iter().find(|&&i| self.folders[i].name.to_lowercase().starts_with(&self.typed));
                if let Some(&i) = hit {
                    self.selected = Some(i);
                }
                None
            }
        }
    }

    /// The state for the test hook.
    pub fn snapshot(&self) -> Json {
        json!({
            "place": self.place_id(),
            "place_label": self.place_label(),
            "places": self.places.iter().map(|p| p.label.clone()).collect::<Vec<_>>(),
            "at": self.at(),
            "crumbs": self.crumbs(),
            "folders": self.folders.iter().map(|f| f.name.clone()).collect::<Vec<_>>(),
            "blocked": self.folders.iter().filter(|f| f.blocked.is_some()).map(|f| f.name.clone()).collect::<Vec<_>>(),
            "loading": self.loading,
            "selected": self.selected.and_then(|i| self.folders.get(i)).map(|f| f.name.clone()),
            "main": self.main_label(),
            "main_on": self.main_on(),
            "here_blocked": self.here_blocked,
            "notes": self.folders.iter().filter(|f| !f.note.is_empty()).map(|f| json!([f.name, f.note])).collect::<Vec<_>>(),
            "will_use": self.will_use(),
        })
    }

    fn keys(&mut self, ctx: &egui::Context) -> Option<Ask> {
        let presses: Vec<Press> = ctx.input(|i| {
            let mut out = Vec::new();
            let cmd = i.modifiers.command;
            for e in &i.events {
                match e {
                    egui::Event::Key { key, pressed: true, .. } => out.push(match key {
                        Key::ArrowUp => Press::Up,
                        Key::ArrowDown => Press::Down,
                        Key::Enter if cmd => Press::Main,
                        Key::ArrowRight | Key::Enter => Press::In,
                        Key::ArrowLeft | Key::Backspace => Press::Out,
                        Key::Escape => Press::Cancel,
                        _ => continue,
                    }),
                    egui::Event::Text(t) if !cmd && t.chars().all(|c| !c.is_control()) && !t.trim().is_empty() => {
                        out.push(Press::Typed(t.clone(), i.time));
                    }
                    _ => {}
                }
            }
            out
        });
        // The picker sits on top of Settings: keep Esc and the arrows from also reaching the window underneath.
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::Key {
                        key: Key::Escape | Key::Backspace | Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight | Key::Enter,
                        ..
                    }
                )
            })
        });
        let mut ask = None;
        for p in presses {
            if let Some(a) = self.press(p) {
                ask = Some(a);
            }
        }
        ask
    }

    /// Draws the picker as a dialog. Returns what the caller should do this frame, if anything.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Ask> {
        let mut ask = self.keys(ctx);
        let mut close = false;
        let title = self.title.clone();
        let p = self.prefix.clone();
        let look = theme::look();
        house::dialog(ctx, &format!("{p}:picker"), WIDTH, &title, Some(&mut close), |ui| {
            house::target(ctx, &format!("{p}:editor"), ui.max_rect());
            if self.places.len() > 1 {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Look in").size(text::BODY).color(theme::text_dim()));
                    let labels: Vec<&str> = self.places.iter().map(|pl| pl.label.as_str()).collect();
                    let mut chosen = self.place;
                    let width = (ui.available_width()).min(320.0);
                    if house::select(ui, &format!("{p}:place"), width, &mut chosen, &labels, &[0]) {
                        ask = Some(self.go(chosen, Vec::new()));
                    }
                });
                ui.add_space(space::S);
            }
            self.crumbs_ui(ui, &p, &mut ask);
            ui.add_space(space::S);
            let list_h = (ctx.content_rect().height() - CHROME).clamp(LIST_MIN, LIST_HEIGHT);
            self.list_ui(ui, look, &p, list_h, &mut ask);
            ui.add_space(space::S);
            house::note(ui, &self.will_use());
            ui.add_space(space::L);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), house::BUTTON_HEIGHT), Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                let main = ui.add_enabled(self.main_on(), blocks::primary_button(look, &self.main_label()));
                house::target(ctx, &format!("{p}:use"), main.rect);
                if main.clicked() {
                    ask = self.chosen();
                }
                let cancel = ui.add(blocks::secondary_button(look, "Cancel"));
                house::target(ctx, &format!("{p}:cancel"), cancel.rect);
                if cancel.clicked() {
                    ask = Some(Ask::Cancel);
                }
            });
        });
        if close {
            ask = Some(Ask::Cancel);
        }
        ask
    }

    /// Draws the picker as the approved Move dialog (shared parts F): "Now in: …", a search box,
    /// a back arrow, the folders (click one to go inside; `current`, the folder the item sits
    /// in, is greyed and marked "Current location"), "+ New folder" (when `new_folder`),
    /// Cancel and "Move here" / "Copy here". Returns what the caller should do this frame.
    pub fn show_move(&mut self, ctx: &egui::Context, now_in: &str, current: &str, search: &mut String, new_folder: bool) -> Option<Ask> {
        use blocks::{PickAction, PickRow, PickView};
        crate::input::note_modal(ctx);
        let p = self.prefix.clone();
        let join = |at: &str, name: &str| [self.place_id(), at, name].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("/");
        let here = self.at();
        // At the top of a place with others beside it, the other places are listed like folders.
        let others: Vec<usize> =
            if self.at.is_empty() && self.places.len() > 1 { (0..self.places.len()).filter(|i| *i != self.place).collect() } else { Vec::new() };
        let mut rows: Vec<PickRow> =
            self.folders.iter().map(|f| PickRow { name: f.name.clone(), current: join(&here, &f.name) == current }).collect();
        rows.extend(others.iter().map(|i| PickRow { name: self.places[*i].label.clone(), current: false }));
        let main = if self.verb.starts_with("Copy") { "Copy here" } else { "Move here" };
        let heading = self.crumbs().last().cloned().unwrap_or_default();
        let view = PickView {
            title: &self.title,
            now_in,
            here: &heading,
            can_back: !self.at.is_empty() || self.place > 0,
            rows: &rows,
            loading: self.loading,
            main,
            main_on: self.main_on(),
            new_folder,
        };
        let out = blocks::folder_picker(ctx, theme::look(), search, &view, &|n, c| crate::icons::icon_in(n, c));
        for (n, r) in &out.targets {
            house::target(ctx, &n.replacen("picker:", &format!("{p}:"), 1), *r);
        }
        let mut ask = None;
        for a in out.actions {
            match a {
                PickAction::Cancel => ask = Some(Ask::Cancel),
                PickAction::Main => ask = self.chosen().or(ask),
                PickAction::Back => ask = if self.at.is_empty() { Some(self.go(0, Vec::new())) } else { self.up() },
                PickAction::Enter(i) if i < self.folders.len() => {
                    search.clear();
                    ask = self.enter(i);
                }
                PickAction::Enter(i) => {
                    search.clear();
                    ask = others.get(i - self.folders.len()).map(|pl| self.go(*pl, Vec::new()));
                }
                PickAction::NewFolder => {}
            }
        }
        ask
    }

    fn crumbs_ui(&mut self, ui: &mut Ui, p: &str, ask: &mut Option<Ask>) {
        let crumbs = self.crumbs();
        let last = crumbs.len() - 1;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = space::XS;
            for (i, c) in crumbs.iter().enumerate() {
                if i > 0 {
                    ui.label(RichText::new("›").size(text::BODY).color(theme::text_dim()));
                }
                let r = if i == last {
                    ui.label(RichText::new(c).size(text::BODY).strong().color(theme::text()))
                } else {
                    // Accent, not house::link's green (design check, card #71).
                    let accent = theme::look().accent;
                    ui.add(egui::Link::new(RichText::new(c).size(text::BODY).color(accent)))
                };
                house::target(ui.ctx(), &format!("{p}:crumb:{i}"), r.rect);
                if i < last && r.clicked() {
                    *ask = Some(self.go(self.place, self.at[..i].to_vec()));
                }
            }
        });
    }

    fn list_ui(&mut self, ui: &mut Ui, look: &blocks::Look, p: &str, height: f32, ask: &mut Option<Ask>) {
        let frame = egui::Frame::new().stroke(egui::Stroke::new(1.0, look.edge)).corner_radius(house::FIELD_RADIUS);
        frame.show(ui, |ui| {
            ui.set_min_height(height);
            egui::ScrollArea::vertical().id_salt((p, "folderpick")).max_height(height).auto_shrink([false, false]).show(ui, |ui| {
                if self.loading {
                    ui.add_space(space::L);
                    ui.vertical_centered(|ui| house::note(ui, "Loading folders…"));
                    return;
                }
                if self.folders.is_empty() {
                    let name = self.crumbs().last().cloned().unwrap_or_default();
                    blocks::empty_state(ui, look, &format!("No folders inside {name}"), &format!("You can use {name} itself."), None);
                    return;
                }
                for i in 0..self.folders.len() {
                    let f = self.folders[i].clone();
                    let row = blocks::list_row(ui, look, "", None, self.selected == Some(i));
                    let rect = row.rect;
                    let ink = if f.blocked.is_some() { look.dim.gamma_multiply(0.7) } else { look.text };
                    let painter = ui.painter_at(rect);
                    let icon = egui::Rect::from_center_size(rect.left_center() + vec2(space::L + 10.0, 0.0), vec2(20.0, 20.0));
                    if let Some(img) = crate::icons::icon_in("folder", ink) {
                        img.paint_at(ui, icon);
                    }
                    let name_at = rect.left_center() + vec2(space::L + 20.0 + space::M, 0.0);
                    painter.text(name_at, Align2::LEFT_CENTER, &f.name, FontId::proportional(text::BODY), ink);
                    let arrow = egui::Rect::from_min_max(rect.right_top() - vec2(40.0, 0.0), rect.right_bottom());
                    if !f.note.is_empty() {
                        let at = arrow.left_center() - vec2(space::S, 0.0);
                        painter.text(at, Align2::RIGHT_CENTER, &f.note, FontId::proportional(text::NOTE), look.dim);
                    }
                    house::target(ui.ctx(), &format!("{p}:browse:{}", f.name), rect);
                    let row = match &f.blocked {
                        Some(why) => row.on_hover_text(why),
                        None => row,
                    };
                    if row.double_clicked() {
                        *ask = self.enter(i);
                        return; // going in empties the list: stop drawing the old rows
                    } else if row.clicked() {
                        self.select(i);
                    }
                    if f.inside {
                        let hit = ui.interact(arrow, ui.scope_id().with(("folderpick-in", i)), Sense::click());
                        let colour = if hit.hovered() { look.text } else { look.dim };
                        match crate::icons::icon_in("chevron_right", colour) {
                            Some(img) => img.paint_at(ui, egui::Rect::from_center_size(arrow.center(), vec2(18.0, 18.0))),
                            None => {
                                painter.text(arrow.center(), Align2::CENTER_CENTER, "▸", FontId::proportional(text::BODY), colour);
                            }
                        }
                        house::target(ui.ctx(), &format!("{p}:open:{}", f.name), arrow);
                        if hit.on_hover_text(format!("Open {}", f.name)).clicked() {
                            *ask = self.enter(i);
                            return;
                        }
                    }
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places() -> Vec<Place> {
        vec![Place { id: String::new(), label: "Starbase Drive".into() }, Place { id: "m1".into(), label: "Media".into() }]
    }

    fn pick() -> FolderPick {
        let mut p = FolderPick::new("Choose a folder for Photos", "Use", "t", places(), "", "Pictures");
        let mut blocked = Folder::named("Locked");
        blocked.blocked = Some("You can only view this folder".into());
        p.set_folders("", "Pictures", vec![Folder::named("2024"), blocked, Folder::named("2026"), Folder::named("Holidays")]);
        p
    }

    #[test]
    fn places_show_their_last_path_part_only() {
        let place = |label: &str| Place { id: label.into(), label: label.into() };
        let shown = |labels: &[&str]| short_places(labels.iter().map(|l| place(l)).collect()).into_iter().map(|p| p.label).collect::<Vec<_>>();
        assert_eq!(shown(&["Starbase Drive", "ann/starbase-mounts/Work", "ann/starbase-mounts/Study/"]), ["Starbase Drive", "Work", "Study"]);
        assert_eq!(shown(&["ann/a/Work", "ann/b/Work", "ann/b/Legacy"]), ["Work · a", "Work · b", "Legacy"]);
        assert_eq!(short_name("Media"), "Media");
    }

    #[test]
    fn breadcrumb_and_labels_follow_the_selection() {
        let mut p = pick();
        assert_eq!(p.crumbs(), ["Starbase Drive", "Pictures"]);
        assert_eq!(p.main_label(), "Use Pictures");
        assert_eq!(p.will_use(), "Will use: Starbase Drive › Pictures");
        p.select(2);
        assert_eq!(p.main_label(), "Use 2026");
        assert_eq!(p.will_use(), "Will use: Starbase Drive › Pictures › 2026");
        assert_eq!(p.press(Press::Main), Some(Ask::Use { place: String::new(), at: "Pictures/2026".into() }));
    }

    #[test]
    fn top_of_a_place_names_the_place() {
        let mut p = FolderPick::new("x", "Add", "t", places(), "m1", "");
        assert_eq!(p.main_label(), "Add Media");
        assert!(!p.main_on(), "greyed out while loading");
        p.set_folders("m1", "", vec![]);
        assert!(p.main_on(), "an empty folder can still be used");
        assert_eq!(p.press(Press::Main), Some(Ask::Use { place: "m1".into(), at: String::new() }));
        assert_eq!(p.press(Press::Out), None, "nothing above the top");
    }

    #[test]
    fn blocked_rows_are_skipped_and_never_chosen() {
        let mut p = pick();
        p.select(1);
        assert_eq!(p.selected, None, "a greyed-out row can't be selected");
        assert_eq!(p.press(Press::Down), None);
        assert_eq!(p.selected, Some(0));
        p.press(Press::Down);
        assert_eq!(p.selected, Some(2), "Down skips the greyed-out row");
        p.press(Press::Up);
        assert_eq!(p.selected, Some(0));
        p.press(Press::Up);
        assert_eq!(p.selected, Some(0), "stays on the first row");
        assert_eq!(p.snapshot()["blocked"], json!(["Locked"]));
    }

    #[test]
    fn a_blocked_here_needs_a_row_and_clears_on_leaving() {
        let mut p = pick();
        let (place, at) = (p.place_id().to_string(), p.at());
        p.block_here(&place, &at, Some("You can only view this folder".into()));
        assert!(!p.main_on(), "nothing selected: the folder you are in can't be used");
        p.select(0);
        assert!(p.main_on(), "a usable row turns the button back on");
        p.press(Press::In);
        assert_eq!(p.snapshot()["here_blocked"], json!(null), "going elsewhere clears it");
        p.block_here(&place, &at, Some("stale".into()));
        assert_eq!(p.snapshot()["here_blocked"], json!(null), "a late block for a folder we left is ignored");
    }

    #[test]
    fn going_in_and_out_asks_for_folders_and_drops_stale_replies() {
        let mut p = pick();
        p.select(2);
        assert_eq!(p.press(Press::In), Some(Ask::Browse { place: String::new(), at: "Pictures/2026".into() }));
        assert_eq!(p.crumbs(), ["Starbase Drive", "Pictures", "2026"]);
        assert_eq!(p.selected, None);
        assert_eq!(p.main_label(), "Use 2026");
        // A late reply for the folder we left is ignored.
        p.set_folders("", "Pictures", vec![Folder::named("old")]);
        assert!(p.folders.is_empty() && p.loading);
        p.set_folders("", "Pictures/2026", vec![Folder::named("Jan")]);
        assert_eq!(p.snapshot()["folders"], json!(["Jan"]));
        assert_eq!(p.press(Press::Out), Some(Ask::Browse { place: String::new(), at: "Pictures".into() }));
        assert_eq!(p.go(1, Vec::new()), Ask::Browse { place: "m1".into(), at: String::new() });
        assert_eq!(p.crumbs(), ["Media"]);
    }

    #[test]
    fn typing_jumps_and_esc_cancels() {
        let mut p = pick();
        p.press(Press::Typed("h".into(), 1.0));
        assert_eq!(p.selected, Some(3));
        p.press(Press::Typed("2".into(), 5.0));
        p.press(Press::Typed("02".into(), 5.2));
        p.press(Press::Typed("6".into(), 5.4));
        assert_eq!(p.selected, Some(2), "2026");
        p.press(Press::Typed("l".into(), 9.0));
        assert_eq!(p.selected, Some(2), "the greyed-out Locked is never jumped to");
        assert_eq!(p.press(Press::Cancel), Some(Ask::Cancel));
    }

    #[test]
    fn places_arriving_late_show_the_look_in_choice() {
        let ctx = egui::Context::default();
        let drive = vec![Place { id: String::new(), label: "Starbase Drive".into() }];
        let mut p = FolderPick::new("x", "Add", "t", drive.clone(), "", "");
        let draw = |p: &mut FolderPick| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                p.show(ui.ctx());
            });
            out.textures_delta.clear();
            house::targets(&ctx).to_string()
        };
        assert!(!draw(&mut p).contains("select:t:place"), "one place: no choice");
        assert!(!p.set_places(drive), "same list: nothing to do");
        let mut both = vec![Place { id: "m1".into(), label: "ada/starbase-mounts/Media".into() }];
        both.push(Place { id: String::new(), label: "Starbase Drive".into() });
        assert!(p.set_places(both));
        assert_eq!(p.place_id(), "", "still in Starbase Drive");
        assert!(draw(&mut p).contains("select:t:place"));
    }

    #[test]
    fn draws_in_light_and_dark_with_targets() {
        let ctx = egui::Context::default();
        let mut p = pick();
        p.select(2);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            assert_eq!(p.show(ui.ctx()), None);
        });
        out.textures_delta.clear();
        let targets = house::targets(&ctx).to_string();
        for t in ["t:use", "t:cancel", "t:crumb:0", "select:t:place", "t:browse:2026", "t:open:2026"] {
            assert!(targets.contains(t), "{t} missing: {targets}");
        }
    }
}
