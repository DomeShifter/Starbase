//! Synonyms on double-click (card 239): double-click a word while editing and a one-row strip of
//! synonyms appears under it; choosing one swaps the word in one Undo step. "More ›" opens the
//! longer list by meaning; its last row turns the feature off (Tools › Synonyms on double-click
//! turns it back on). Detection lives here in the host: the WordCraft fork is not changed.
//! Words come from `starbase_spell::thesaurus` (no entry = no strip at all).
use egui::{Context, Key, Modifiers, Rect, Ui, pos2, vec2};
use serde_json::json;
use starbase_design::current::{size, text};
use starbase_design::ui::{self, Look, message_bar};
use starbase_spell::thesaurus::{self, Sense};
use wordcraft_ui_egui::WordApp;

/// The message bar's owner name for the swap's and the turn-off's Undo.
pub const OWNER: &str = "docs.synonyms";
/// Stored setting (localStorage): "off" = no strip on double-click.
pub const KEY: &str = "stardocs.synonyms";
/// Clicks on the strip within this long after it appears go to the text underneath.
pub const GUARD_S: f64 = 0.3;
/// The strip waits this long after a double-click, so a triple-click can still select the paragraph.
pub const TRIPLE_WINDOW_S: f64 = 0.35;
/// Synonyms in the strip, then "More ›".
/// Slim padding: the strip is about one line tall (32 pt row + 4 + 4 + 2 edge = 42), as the approved mockup.
const SLIM: egui::Margin = egui::Margin::symmetric(16, 4);
const STRIP_WORDS: usize = 5;
const MORE_SENSES: usize = 3;
const MORE_WORDS: usize = 6;

/// What the last Undo-able action was, for the message bar's Undo.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Undo {
    Swap { depth: usize },
    TurnedOff,
}

#[derive(Default)]
pub struct Synonyms {
    /// A double-click on the page at this time, waiting out the triple-click window.
    pub(crate) pending: Option<f64>,
    /// The strip is up: the word, its meanings and when it appeared.
    pub(crate) open: Option<Open>,
    undo: Option<Undo>,
}

/// Synonyms on double-click is on (the default) for this user.
/// The account's choice once it answers (card 142 slice 7b), else this browser's.
pub fn is_on() -> bool {
    starbase_design::settings_view::read(KEY).unwrap_or_else(|| crate::shell::store::get(KEY)).as_deref() != Some("off")
}

/// To the account when it answers, else this browser (and the account as soon as it answers).
pub fn set_on(on: bool) {
    let word = if on { "on" } else { "off" };
    if !starbase_design::settings_view::write(KEY, word) {
        crate::shell::store::set(KEY, word);
    }
}

pub(crate) struct Open {
    pub(crate) word: String,
    pub(crate) senses: Vec<Sense>,
    pub(crate) at: f64,
    sel: String,
    anchor: Rect,
    /// The pointer moved onto the strip after it appeared (a click before that is aimed at the text).
    pub(crate) moved_onto: bool,
    /// Keyboard: highlighted item (None until Down).
    pub(crate) focus: Option<usize>,
    /// Stage 2: the longer list.
    pub(crate) more: bool,
    pub(crate) rect: Option<Rect>,
    /// Test hook: every choosable word with where it was drawn.
    pub(crate) items: Vec<(String, Rect)>,
}

impl Open {
    fn strip(&self) -> &[String] {
        let w = &self.senses[0].words;
        &w[..w.len().min(STRIP_WORDS)]
    }
    fn has_more(&self) -> bool {
        self.senses.len() > 1 || self.senses[0].words.len() > STRIP_WORDS
    }
    /// Stage 2's choosable words, in order.
    fn more_words(&self) -> Vec<String> {
        self.senses.iter().take(MORE_SENSES).flat_map(|s| s.words.iter().take(MORE_WORDS).cloned()).collect()
    }
}

/// The double-clicked word, if the strip may show for it: Editing or Suggesting, one plain word selected.
fn editable(app: &WordApp) -> bool {
    !app.session.view.viewing && !app.session.view.commenting
}

impl Synonyms {
    /// Test hook: the open strip (null when closed).
    #[cfg(target_arch = "wasm32")]
    pub fn probe(&self) -> serde_json::Value {
        let r4 = |r: &Rect| json!([r.min.x, r.min.y, r.width(), r.height()]);
        match &self.open {
            None => serde_json::Value::Null,
            Some(o) => json!({ "word": o.word, "more": o.more, "focus": o.focus, "moved_onto": o.moved_onto,
                "anchor": r4(&o.anchor), "rect": o.rect.as_ref().map(r4),
                "items": o.items.iter().map(|(w, r)| json!({ "text": w, "rect": r4(r) })).collect::<Vec<_>>() }),
        }
    }

    /// The per-user setting (on unless turned off; read from the store each time, so the Tools menu toggle counts at once).
    pub fn enabled(&self) -> bool {
        is_on()
    }

    pub fn set_enabled(&mut self, on: bool) {
        set_on(on);
    }

    /// Runs before the editor each frame: keys for the strip, the message bar's Undo, detection.
    pub fn before(&mut self, app: &mut WordApp, ctx: &Context) {
        if message_bar::take_action(ctx, OWNER) {
            match self.undo.take() {
                Some(Undo::Swap { depth }) if app.session.undo_labels().len() == depth => crate::shell::run(app, "edit.undo", json!({})),
                Some(Undo::TurnedOff) => self.set_enabled(true),
                _ => {}
            }
        }
        let now = ctx.input(|i| i.time);
        let on_page = |p: Option<egui::Pos2>| p.is_some_and(|p| app.canvas.page_rects.iter().any(|r| r.contains(p)));
        let (double, triple, pos) = ctx.input(|i| {
            (
                i.pointer.button_double_clicked(egui::PointerButton::Primary),
                i.pointer.button_triple_clicked(egui::PointerButton::Primary),
                i.pointer.interact_pos(),
            )
        });
        if triple {
            self.pending = None;
            self.open = None;
        } else if double
            && on_page(pos)
            && editable(app)
            && self.enabled()
            && self.open.as_ref().is_none_or(|o| !o.rect.is_some_and(|r| pos.is_some_and(|p| r.contains(p))))
        {
            self.open = None;
            self.pending = Some(now);
        }
        if let Some(at) = self.pending {
            if now - at >= TRIPLE_WINDOW_S {
                self.pending = None;
                self.try_open(app, now);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(TRIPLE_WINDOW_S - (now - at) + 0.01));
            }
        }
        self.keys(app, ctx);
        // Anything else closes it: the selection changed (typing, a click elsewhere), scrolling, a mode change.
        if let Some(o) = &self.open {
            let scrolled = ctx.input(|i| i.smooth_scroll_delta != egui::Vec2::ZERO);
            if format!("{:?}", app.session.sel.ordered()) != o.sel || scrolled || !editable(app) {
                self.open = None;
            }
        }
    }

    /// Opens the strip if the selection is exactly one word with an entry.
    pub(crate) fn try_open(&mut self, app: &WordApp, now: f64) {
        let word = app.session.selected_text();
        let word = word.trim();
        if !editable(app) || !self.enabled() || app.session.sel.is_collapsed() || !thesaurus::is_word(word) {
            return;
        }
        // Text in a language of ours that has no list of synonyms gets no English ones.
        let lang = wordcraft_engine::packs::caret_language(&app.session).and_then(|t| starbase_spell::Language::for_tag(&t));
        if lang.is_some_and(|l| l.row().synonyms.is_none()) {
            return;
        }
        let Some(t) = thesaurus::get() else { return };
        let senses = t.lookup(thesaurus::split_possessive(word).0);
        if senses.is_empty() {
            return;
        }
        let anchor = app.canvas.mini_anchor.unwrap_or(Rect::from_min_size(pos2(0.0, 0.0), vec2(1.0, 16.0)));
        self.open = Some(Open {
            word: word.to_string(),
            senses,
            at: now,
            sel: format!("{:?}", app.session.sel.ordered()),
            anchor,
            moved_onto: false,
            focus: None,
            more: false,
            rect: None,
            items: Vec::new(),
        });
    }

    fn keys(&mut self, app: &mut WordApp, ctx: &Context) {
        let Some(o) = &mut self.open else { return };
        let key = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let n = if o.more { o.more_words().len() + 1 } else { o.strip().len() + usize::from(o.has_more()) };
        match o.focus {
            None => {
                if key(Key::ArrowDown) {
                    o.focus = Some(0);
                } else if key(Key::Escape) {
                    self.open = None;
                }
            }
            Some(f) => {
                let (next, prev) = if o.more { (Key::ArrowDown, Key::ArrowUp) } else { (Key::ArrowRight, Key::ArrowLeft) };
                if key(next) {
                    o.focus = Some((f + 1).min(n - 1));
                } else if key(prev) {
                    if f == 0 && o.more { o.focus = None } else { o.focus = Some(f.saturating_sub(1)) }
                } else if key(Key::Escape) || (!o.more && key(Key::ArrowUp)) {
                    self.open = None;
                } else if !o.more && f == o.strip().len() && (key(Key::Enter) || key(Key::ArrowDown)) {
                    o.more = true;
                    o.focus = Some(0);
                } else if key(Key::Enter) {
                    let words = if o.more { o.more_words() } else { o.strip().to_vec() };
                    match words.get(f).cloned() {
                        Some(w) => self.swap(app, ctx, &w),
                        None => self.turn_off(ctx),
                    }
                }
            }
        }
    }

    /// Replaces the selected word with `synonym` (case copied), one Undo step; in Suggesting a
    /// tracked deletion + insertion (raw `text.insert` over the selection, as the right-click menu).
    pub(crate) fn swap(&mut self, app: &mut WordApp, ctx: &Context, synonym: &str) {
        let Some(o) = self.open.take() else { return };
        let (stem, tail) = thesaurus::split_possessive(&o.word);
        // A double-click can select the space after the word as well: it stays (only the word is replaced).
        let picked = app.session.selected_text();
        let lead: String = picked.chars().take_while(|c| c.is_whitespace()).collect();
        let trail: String = picked.chars().rev().take_while(|c| c.is_whitespace()).collect::<Vec<_>>().into_iter().rev().collect();
        let new = format!("{}{tail}", thesaurus::match_case(stem, synonym));
        let whole = format!("{lead}{new}{trail}");
        crate::shell::run(app, "text.insert", json!({ "text": whole, "raw": true }));
        self.undo = Some(Undo::Swap { depth: app.session.undo_labels().len() });
        let says = if app.session.doc.settings.track_changes {
            format!("Suggested “{new}” for “{}”", o.word)
        } else {
            format!("Replaced “{}” with “{new}”", o.word)
        };
        message_bar::say(ctx, OWNER, &says, Some("Undo"));
    }

    fn turn_off(&mut self, ctx: &Context) {
        self.open = None;
        self.set_enabled(false);
        self.undo = Some(Undo::TurnedOff);
        message_bar::say(ctx, OWNER, "Synonyms on double-click turned off", Some("Undo"));
    }

    /// Whether a click on the strip counts (300 ms passed and the pointer moved onto it since).
    pub(crate) fn armed(&self, now: f64) -> bool {
        self.open.as_ref().is_some_and(|o| o.moved_onto && now - o.at >= GUARD_S)
    }

    /// Draws the strip (or stage 2) after the editor, and the app-wide message bar.
    pub fn show(&mut self, app: &mut WordApp, ctx: &Context, look: &Look) {
        let now = ctx.input(|i| i.time);
        if let Some(o) = &mut self.open {
            let (pos, moved) = ctx.input(|i| (i.pointer.hover_pos(), i.pointer.delta() != egui::Vec2::ZERO));
            if moved && now - o.at > 0.0 && o.rect.zip(pos).is_some_and(|(r, p)| r.contains(p)) {
                o.moved_onto = true;
            }
            if now - o.at < GUARD_S {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(GUARD_S - (now - o.at) + 0.01));
            }
        }
        let armed = self.armed(now);
        let mut picked = Picked::default();
        if let Some(o) = &mut self.open {
            let view = app.canvas.canvas_rect.unwrap_or(ctx.content_rect());
            let h = size::ROW_HEIGHT + 10.0;
            let below = o.anchor.bottom() + 6.0;
            // No room below the word: above it (the last visible line).
            let y = if below + h > view.bottom() { o.anchor.top() - 6.0 - h } else { below };
            let x = o.anchor.left().clamp(view.left() + 16.0, (view.right() - 16.0 - 160.0).max(view.left() + 16.0));
            let area =
                egui::Area::new(egui::Id::unique("stardocs_synonyms")).order(egui::Order::Foreground).fixed_pos(pos2(x, y)).interactable(armed);
            let inner = area.show(ctx, |ui: &mut Ui| {
                if o.more {
                    ui::raised_box(look.card, look.edge).inner_margin(SLIM).show(ui, |ui| more_list(ui, look, o, armed, &mut picked)).inner
                } else {
                    ui::raised_box(look.card, look.edge)
                        .inner_margin(SLIM)
                        .show(ui, |ui| strip(ui, look, o, armed, view.width() - 32.0, &mut picked))
                        .inner
                }
            });
            o.rect = Some(inner.response.rect);
            o.items = std::mem::take(&mut picked.items);
            if picked.more {
                o.more = true;
                o.focus = None;
            }
        }
        match picked.chosen {
            Some(Some(w)) => self.swap(app, ctx, &w),
            Some(None) => self.turn_off(ctx),
            None => {}
        }
        // A click that does not count (too early, or aimed at the text) goes to the text: the strip closes.
        if !armed
            && self.open.is_some()
            && ctx.input(|i| i.pointer.primary_pressed())
            && self.open.as_ref().and_then(|o| o.rect).is_some_and(|r| ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| r.contains(p)))
        {
            self.open = None;
        }
        let bar = message_bar::show_editor(ctx);
        for (name, r) in
            [("message-bar", bar.bar), ("message-bar:action", bar.action), ("message-bar:second", bar.second), ("message-bar:close", bar.close)]
        {
            if let Some(r) = r {
                crate::shell::target(ctx, name, r);
            }
        }
    }
}

/// What one frame of the strip or list reports back: a click, a wish for the longer list, the button rects.
#[derive(Default)]
struct Picked {
    chosen: Option<Option<String>>,
    more: bool,
    items: Vec<(String, Rect)>,
}

fn strip(ui: &mut Ui, look: &Look, o: &Open, armed: bool, room: f32, out: &mut Picked) {
    ui.horizontal(|ui| {
        let words = o.strip();
        let widths: Vec<f32> = words.iter().map(|w| w.chars().count() as f32 * 8.0 + 24.0).collect();
        let fit = ui::fit_count(&widths, room, 64.0).min(words.len());
        for (i, w) in words.iter().take(fit).enumerate() {
            let shown = thesaurus::match_case(thesaurus::split_possessive(&o.word).0, w);
            let r = ui.add_enabled(armed, ui::quiet_button(look, None, &shown, o.focus == Some(i)));
            out.items.push((shown.clone(), r.rect));
            if r.clicked() {
                out.chosen = Some(Some(w.clone()));
            }
        }
        if o.has_more() || fit < words.len() {
            let r = ui.add_enabled(armed, ui::quiet_button(look, None, "More ›", o.focus == Some(words.len())));
            out.items.push(("More ›".into(), r.rect));
            if r.clicked() {
                out.more = true;
            }
        }
    });
}

fn more_list(ui: &mut Ui, look: &Look, o: &Open, armed: bool, out: &mut Picked) {
    let width = 240.0;
    ui::menu_style(ui, look, width);
    ui.label(egui::RichText::new(&o.word).size(text::BODY).strong().color(look.text));
    ui.label(egui::RichText::new("↓ to choose").size(text::NOTE).color(look.dim));
    let mut n = 0;
    for s in o.senses.iter().take(MORE_SENSES) {
        ui.label(egui::RichText::new(format!("{} · {}", s.pos, s.label)).size(text::NOTE).color(look.dim));
        for w in s.words.iter().take(MORE_WORDS) {
            let shown = thesaurus::match_case(thesaurus::split_possessive(&o.word).0, w);
            let r = ui::menu_row(ui, look, None, &shown, "", armed);
            out.items.push((shown.clone(), r.rect));
            let r = if o.focus == Some(n) { r.highlight() } else { r };
            if r.clicked() {
                out.chosen = Some(Some(w.clone()));
            }
            n += 1;
        }
    }
    ui::menu_divider(ui, look.edge, width);
    let off = ui::menu_row(ui, look, None, "Turn off synonyms on double-click", "", armed);
    out.items.push(("Turn off".into(), off.rect));
    if off.clicked() {
        out.chosen = Some(None);
    }
}
