//! Search every command (Alt+/) and the keyboard shortcut list (Ctrl+/), one component for all apps.
//!
//! An app builds a `Vec<Command>` from its menus, keeps one [`Palette`], calls
//! [`Palette::keys`] once a frame (it opens the box on Alt+/ or Ctrl+/) and [`Palette::ui`] to
//! draw it. `ui` returns the id of the command the person ran (Enter or a click); the app runs it.
//! Recent commands are listed first. Everything drawn is named for the test hook: [`targets`]
//! gives each control's centre and [`Palette::state`] what is open, typed and listed.

use std::collections::BTreeMap;

use egui::{Align, Color32, Context, Id, Key, KeyboardShortcut, Layout, Modifiers, RichText, Sense, Ui, vec2};

/// One thing the box can run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    /// What the app runs (its own menu id).
    pub id: String,
    /// The words searched and shown, with the menu it lives in: "Format › Bold".
    pub label: String,
    /// "Ctrl+B", or empty.
    pub keys: String,
    /// False greys it out and Enter skips it.
    pub enabled: bool,
    /// One plain sentence saying what it does, or empty. Searched too (Search mode only), and shown
    /// dim under the name when it is what matched.
    pub hint: String,
}

impl Command {
    pub fn new(id: impl Into<String>, label: impl Into<String>, keys: impl Into<String>) -> Self {
        Self { id: id.into(), label: label.into(), keys: keys.into(), enabled: true, hint: String::new() }
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
    pub fn hint(mut self, sentence: impl Into<String>) -> Self {
        self.hint = sentence.into();
        self
    }
}

/// The app's colours and sizes (taken from its own theme, so the box looks like the app).
#[derive(Clone, Copy)]
pub struct Look {
    pub card: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub hover: Color32,
    pub radius: u8,
}

/// Which list is showing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    /// Alt+/: every command, Enter runs it.
    #[default]
    Search,
    /// Ctrl+/: only the commands that have keys; for reading.
    Shortcuts,
}

/// Frames the keyboard is handed back over after the box shuts (see `Palette::give_back`).
const GIVE_BACK_FRAMES: u8 = 3;

pub const SEARCH_KEYS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::ALT, Key::Slash);
pub const SHORTCUT_KEYS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Slash);
const WIDTH: f32 = 560.0;
const ROW: f32 = 36.0;
/// A row that shows its sentence under the name.
pub const ROW_HINT: f32 = 54.0;
const SHOWN: usize = 12;
const KEEP_RECENT: usize = 8;

/// The box's state: open or shut, what was typed, the highlighted row, and the recent ids.
#[derive(Default)]
pub struct Palette {
    mode: Option<Mode>,
    query: String,
    pick: usize,
    focus: bool,
    /// The widget that had the keyboard when the box opened; it gets it back when the box closes.
    before: Option<Id>,
    /// Set when the box shut, with the frames left to try. egui keeps the closed modal's layer on
    /// top for one more pass and drops any focus below it, so one request is undone (the cell
    /// editor or page then ignored typing until clicked): ask again each frame until it holds.
    give_back: Option<(Id, u8)>,
    recents: Vec<String>,
}

/// What the test hook reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub open: bool,
    pub mode: &'static str,
    pub query: String,
    pub pick: usize,
    pub results: Vec<String>,
    /// The sentence shown under each result (same order as `results`), empty where none is shown.
    pub hints: Vec<String>,
    pub recents: Vec<String>,
}

impl Palette {
    pub fn is_open(&self) -> bool {
        self.mode.is_some()
    }

    /// Opens the box (also what a menu entry "Search the menus" calls).
    pub fn open(&mut self, mode: Mode) {
        self.mode = Some(mode);
        self.query.clear();
        self.pick = 0;
        self.focus = true;
    }

    pub fn close(&mut self) {
        self.mode = None;
    }

    /// Gives the keyboard back to the widget that had it, one frame after the box shut. `keys` and
    /// `ui` call it; an app that calls neither while the box is shut calls it every frame.
    pub fn settle(&mut self, ctx: &Context) {
        if let Some((id, left)) = self.give_back.take() {
            if ctx.memory(|m| m.focused()) != Some(id) {
                ctx.memory_mut(|m| m.request_focus(id));
            }
            if left > 0 {
                self.give_back = Some((id, left - 1));
                ctx.request_repaint();
            }
        }
    }

    /// Alt+/ and Ctrl+/. Take them before the app's own keys; `shortcuts_too` is false for apps
    /// that keep their own Ctrl+/ window (Sheets, Docs).
    pub fn keys(&mut self, ctx: &Context, shortcuts_too: bool) {
        self.settle(ctx);
        let (search, list) = ctx.input_mut(|i| (i.consume_shortcut(&SEARCH_KEYS), shortcuts_too && i.consume_shortcut(&SHORTCUT_KEYS)));
        if search {
            self.open(Mode::Search);
        } else if list {
            self.open(Mode::Shortcuts);
        }
    }

    /// Recent ids, newest first (an app may save and restore them).
    pub fn recents(&self) -> &[String] {
        &self.recents
    }
    pub fn set_recents(&mut self, ids: Vec<String>) {
        self.recents = ids;
        self.recents.truncate(KEEP_RECENT);
    }

    /// Notes that `id` ran (a command run from a menu counts too).
    pub fn note_run(&mut self, id: &str) {
        self.recents.retain(|r| r != id);
        self.recents.insert(0, id.to_owned());
        self.recents.truncate(KEEP_RECENT);
    }

    /// The commands the box lists now.
    pub fn found<'a>(&self, commands: &'a [Command]) -> Vec<&'a Command> {
        let mode = self.mode.unwrap_or_default();
        filter(commands, &self.recents, &self.query, mode)
    }

    pub fn state(&self, commands: &[Command]) -> State {
        State {
            open: self.is_open(),
            mode: if self.mode == Some(Mode::Shortcuts) { "shortcuts" } else { "search" },
            query: self.query.clone(),
            pick: self.pick,
            results: if self.is_open() { self.found(commands).iter().take(SHOWN).map(|c| c.label.clone()).collect() } else { Vec::new() },
            hints: if self.is_open() {
                self.found(commands).iter().take(SHOWN).map(|c| shown_hint(c, &self.query, mode_of(self.mode)).to_owned()).collect()
            } else {
                Vec::new()
            },
            recents: self.recents.clone(),
        }
    }

    /// Draws the box when open. Returns the id of a command to run (it is now the newest recent).
    pub fn ui(&mut self, ctx: &Context, look: &Look, commands: &[Command]) -> Option<String> {
        self.settle(ctx);
        let mode = self.mode?;
        if self.focus {
            self.before = ctx.memory(|m| m.focused());
        }
        let seen = self.state(commands);
        // Read the pass number BEFORE data_mut: asking the context inside it re-locks it (a wasm panic).
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(Id::unique("starbase_cmdsearch_state"), (pass, seen)));
        let mut chosen: Option<String> = None;
        let mut quit = false;
        let found: Vec<Command> = self.found(commands).into_iter().take(SHOWN).cloned().collect();
        // The sentence under each name, only where it is what matched (the row is then taller).
        let hints: Vec<String> = found.iter().map(|c| shown_hint(c, &self.query, mode).to_owned()).collect();
        let n = found.len();
        // Arrow keys and Enter are taken before the text box sees them.
        // Every press counts: two Down keys inside one frame (a fast typist, key repeat) move two rows.
        let (downs, ups, enter, esc) = ctx.input_mut(|i| {
            (
                take_presses(i, Key::ArrowDown),
                take_presses(i, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if n > 0 {
            self.pick = (self.pick + downs % n + (n - ups % n)) % n;
        }
        self.pick = self.pick.min(n.saturating_sub(1));
        if esc {
            quit = true;
        }
        if enter
            && mode == Mode::Search
            && let Some(c) = found.get(self.pick)
            && c.enabled
        {
            chosen = Some(c.id.clone());
        }
        let title = if mode == Mode::Search { "Search every command" } else { "Keyboard shortcuts" };
        let hint = if mode == Mode::Search { "Type a command (Alt+/)" } else { "Search shortcuts" };
        let frame = egui::Frame::NONE
            .fill(look.card)
            .inner_margin(egui::Margin::same(24))
            .corner_radius(egui::CornerRadius::same(look.radius.max(8)))
            .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: Color32::from_black_alpha(60) });
        let focus = std::mem::take(&mut self.focus);
        let query = &mut self.query;
        let pick = &mut self.pick;
        let m = egui::Modal::new(Id::unique("starbase_cmdsearch")).frame(frame).show(ctx, |ui| {
            ui.set_width(WIDTH);
            ui.label(RichText::new(title).size(20.0).color(look.text));
            ui.add_space(8.0);
            let r = ui.add(egui::TextEdit::singleline(query).hint_text(hint).desired_width(WIDTH).margin(vec2(10.0, 8.0)));
            // Not from a window that opened over this one (the sign-in box).
            let page_covered = ctx.data(|d| d.get_temp::<bool>(Id::unique("starbase_page_covered"))).unwrap_or(false);
            let covered = page_covered || !ctx.memory(|m| m.allows_interaction(ui.layer_id()));
            if focus || (r.lost_focus() && !covered && !ctx.input(|i| i.key_pressed(Key::Escape))) {
                r.request_focus();
            }
            if r.changed() {
                *pick = 0;
            }
            target(ctx, "cmdsearch:box", r.rect);
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            if mode == Mode::Search && query.trim().is_empty() && !found.is_empty() {
                ui.label(RichText::new("Recent first").size(12.0).color(look.dim));
            }
            let moved = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
            for (i, c) in found.iter().enumerate() {
                let hint = hints[i].as_str();
                let (rect, resp) = ui.allocate_exact_size(vec2(WIDTH, if hint.is_empty() { ROW } else { ROW_HINT }), Sense::click());
                // One highlight: moving the mouse over a row picks it; a resting pointer does not.
                if moved && resp.hovered() && c.enabled {
                    *pick = i;
                }
                let on = i == *pick;
                if on {
                    ui.painter().rect_filled(rect, 4.0, look.hover);
                }
                let colour = if c.enabled { look.text } else { look.dim };
                // A plain row centres its name; a row with a sentence puts the name above it (19 px from the top).
                let mid = if hint.is_empty() { rect.center().y } else { rect.top() + 19.0 };
                ui.painter().text(egui::pos2(rect.left() + 12.0, mid), egui::Align2::LEFT_CENTER, &c.label, egui::FontId::proportional(14.0), colour);
                if !hint.is_empty() {
                    ui.painter().text(
                        egui::pos2(rect.left() + 12.0, rect.top() + 38.0),
                        egui::Align2::LEFT_CENTER,
                        hint,
                        egui::FontId::proportional(12.0),
                        look.dim,
                    );
                }
                ui.painter().text(
                    egui::pos2(rect.right() - 12.0, mid),
                    egui::Align2::RIGHT_CENTER,
                    spaced(&c.keys),
                    egui::FontId::proportional(12.0),
                    look.dim,
                );
                target(ctx, &format!("cmdsearch:row:{i}"), rect);
                if mode == Mode::Search && c.enabled && resp.clicked() {
                    chosen = Some(c.id.clone());
                }
            }
            if found.is_empty() {
                ui.add_space(8.0);
                ui.with_layout(Layout::top_down(Align::Min), |ui: &mut Ui| {
                    ui.label(RichText::new("Nothing matches.").size(13.0).color(look.dim));
                });
            }
        });
        if m.should_close() {
            quit = true;
        }
        if chosen.is_some() || quit {
            self.mode = None;
            self.give_back = self.before.take().map(|id| (id, GIVE_BACK_FRAMES));
            ctx.request_repaint();
        }
        if let Some(id) = &chosen {
            self.note_run(id);
        }
        chosen
    }
}

/// Takes every press of `key` (no modifiers) out of this frame's input and says how many there were.
fn take_presses(i: &mut egui::InputState, key: Key) -> usize {
    let mut count = 0;
    i.events.retain(|e| match e {
        egui::Event::Key { key: k, pressed: true, modifiers, .. } if *k == key && modifiers.matches_logically(Modifiers::NONE) => {
            count += 1;
            false
        }
        _ => true,
    });
    count
}

/// "Ctrl+Shift+V" as "Ctrl + Shift + V"; a "+" key itself ("Ctrl++") stays one key.
pub fn spaced(keys: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut rest = keys;
    while !rest.is_empty() {
        let cut = rest.char_indices().skip(1).find(|&(_, c)| c == '+').map_or(rest.len(), |(i, _)| i);
        out.push(&rest[..cut]);
        rest = rest.get(cut + 1..).unwrap_or("");
    }
    out.join(" + ")
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace() && *c != '+').collect::<String>().to_lowercase()
}

fn mode_of(m: Option<Mode>) -> Mode {
    m.unwrap_or_default()
}

fn has_all(text: &str, words: &[String]) -> bool {
    let text = text.to_lowercase();
    words.iter().all(|w| text.contains(w.as_str()))
}

/// The sentence to show under `c` for `query`: only in Search mode, only when the sentence is part
/// of why it was found (the words are not all in the name itself), else "".
pub fn shown_hint<'a>(c: &'a Command, query: &str, mode: Mode) -> &'a str {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if mode != Mode::Search
        || words.is_empty()
        || c.hint.is_empty()
        || has_all(&c.label, &words)
        || !has_all(&format!("{} {}", c.label, c.hint), &words)
    {
        return "";
    }
    &c.hint
}

/// The commands to list: every word typed must be in the label or its sentence (Search mode; words
/// may be split between them), or the typed keys in the keys ("ctrl b" finds Ctrl+B). Recent ones
/// come first (newest first), then name matches, then sentence matches, the rest in the app's order.
pub fn filter<'a>(commands: &'a [Command], recents: &[String], query: &str, mode: Mode) -> Vec<&'a Command> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let typed_keys = squash(query);
    let mut hits: Vec<&Command> = commands
        .iter()
        .filter(|c| mode == Mode::Search || !c.keys.is_empty())
        .filter(|c| {
            words.is_empty() || {
                let said = if mode == Mode::Search && !c.hint.is_empty() { format!("{} {}", c.label, c.hint) } else { c.label.clone() };
                has_all(&said, &words) || (!c.keys.is_empty() && !typed_keys.is_empty() && squash(&c.keys).contains(&typed_keys))
            }
        })
        .collect();
    if mode == Mode::Search {
        let rank = |c: &Command| recents.iter().position(|r| *r == c.id).unwrap_or(usize::MAX);
        hits.sort_by_key(|c| (rank(c), !shown_hint(c, query, mode).is_empty())); // stable: the app's order within each group
    }
    // One entry per id and label (a command listed under two menus shows once).
    let mut seen = std::collections::BTreeSet::new();
    hits.retain(|c| seen.insert((c.id.clone(), c.label.clone())));
    hits
}

#[derive(Clone, Default)]
struct Targets(BTreeMap<String, (u64, egui::Rect)>);

fn target(ctx: &Context, label: &str, rect: egui::Rect) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Targets>(Id::NULL).0.insert(label.to_owned(), (pass, rect)));
}

/// What the box showed in the latest passes (`open` is false when it was not drawn), for the app's
/// test hook.
pub fn last_state(ctx: &Context) -> State {
    let now = ctx.cumulative_pass_nr();
    match ctx.data(|d| d.get_temp::<(u64, State)>(Id::unique("starbase_cmdsearch_state"))) {
        Some((pass, state)) if pass + 2 >= now => state,
        Some((_, state)) => State { open: false, results: Vec::new(), hints: Vec::new(), query: String::new(), ..state },
        None => State { open: false, mode: "search", query: String::new(), pick: 0, results: Vec::new(), hints: Vec::new(), recents: Vec::new() },
    }
}

/// The box's controls drawn in the latest passes, as (name, centre x, centre y) in points, for the
/// app's test hook `targets` (names start "cmdsearch:").
pub fn targets(ctx: &Context) -> Vec<(String, f32, f32)> {
    let all = ctx.data(|d| d.get_temp::<Targets>(Id::NULL)).unwrap_or_default().0;
    let last = all.values().map(|(p, _)| *p).max().unwrap_or(0);
    all.into_iter().filter(|(_, (p, _))| p + 1 >= last).map(|(k, (_, r))| (k, r.center().x, r.center().y)).collect()
}

#[cfg(test)]
mod tests;
