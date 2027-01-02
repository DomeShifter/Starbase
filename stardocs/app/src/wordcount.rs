//! The details bar at the bottom of the page (card #238), drawn with the shared
//! `starbase_design::status_bar` part. Left: "Page 2 of 5 · 1,204 words" (the count is a button that
//! opens Tools › Word count; with a selection it reads "11 of 1,204 words" in a pill, in a slot of
//! fixed width so nothing moves). The page is a button too (card 645): it turns into a box for a page
//! number ([`PageBox`]). Right: "Spelling: English (UK) ⌄", a menu that sets the whole
//! document's language (`review.language`, default: true, with Undo, saved in the file).
//!
//! One counting rule: the total is always WordCraft's `cached_status_counts()` (per revision), the
//! same number as Tools › Word count. What it counts: every paragraph of the main text, titles and
//! headings included, numbered-list labels, and tables; never headers or footers. Footnotes,
//! endnotes and text boxes follow the engine's "count notes" option, which Docs switches off at
//! start (as Google Docs counts), and which the Word count window's tick box can turn back on.

use egui::text::{CCursorRange, CharIndex};
use egui::{Event, Id, Key, Rect, Ui, pos2, vec2};
use serde_json::{Value, json};
use starbase_design::half_written::WindowField;
use starbase_design::status_bar::{self as bar, BarLook};
use starbase_design::ui::{Look, MenuChoice, dialog_footer, line_field_at, segmented, tick_box};
use starbase_spell::Language;
use wordcraft_ui_egui::dialogs::Dialog;
use wordcraft_ui_egui::{StatusCount, WordApp};

use crate::own_windows::OwnWindow;

/// The total keeps a short debounce while typing; a selection count is taken at once.
const EVERY: f64 = 0.75;
/// The widest likely count text: its width is the slot's, so the right side never shifts.
const WIDEST: &str = "11,111 of 11,111 characters";

#[derive(Default)]
pub struct WordCount {
    total: Option<(u64, u64)>,
    selected: Selected,
    counted_at: f64,
    rev: u64,
    sel_key: Option<String>,
    /// How long the last total recount took, in ms (test hook: the 100-page measurement).
    pub last_recount_ms: f64,
    /// Tools › Word count's window, while it is open.
    window: Option<Figures>,
    /// Frames in which the page is still to be given the keyboard: egui refuses it to what lay under
    /// a window until the frame after the window's last.
    give_back: u8,
    /// The page number as a box, while somebody types one.
    page_box: Option<PageBox>,
    /// The key that ended the typing, until it is let go: held down it repeats, and the page has the
    /// keyboard by then.
    held: Option<Key>,
}

/// The box's size, and the most digits it takes.
const PAGE_BOX: egui::Vec2 = vec2(44.0, 26.0);
const PAGE_DIGITS: usize = 6;

/// "Page [2] of 5": a click on the page number. Enter goes there; Escape, Tab, Ctrl+F or a click
/// elsewhere ends it with nothing changed.
struct PageBox {
    text: String,
    /// The document it was opened in ([`wordcraft_engine::Session::document_id`]).
    doc: u64,
    /// The whole item on screen: a click in it is not a click elsewhere.
    slot: Rect,
    /// The last pass it was drawn in: covered or hidden since, it has no say over the keys.
    pass: u64,
    /// The key that ended the typing in this frame.
    end: Option<Key>,
}

fn page_box_id() -> Id {
    Id::unique("stardocs_page_box")
}

/// A page number being typed: digits only, whatever is typed or pasted.
struct Digits<'a>(&'a mut String);

impl egui::TextBuffer for Digits<'_> {
    fn is_mutable(&self) -> bool {
        true
    }

    fn as_str(&self) -> &str {
        self.0
    }

    fn insert_text(&mut self, text: &str, at: CharIndex) -> usize {
        let room = PAGE_DIGITS.saturating_sub(self.0.len());
        let digits: String = text.chars().filter(char::is_ascii_digit).take(room).collect();
        self.0.insert_text(&digits, at)
    }

    fn delete_char_range(&mut self, range: std::ops::Range<CharIndex>) {
        self.0.delete_char_range(range);
    }

    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<Digits<'static>>()
    }
}

/// What the selection counts. Never more than the whole document's own figures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Selected {
    /// No text is selected (a caret, or a picture or shape).
    #[default]
    Nothing,
    /// Text is selected in a place the document's figures leave out: a header, or a footnote while
    /// notes are not counted.
    NotCounted,
    Text(Counts),
}

/// Words and characters of a piece of text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub words: u64,
    pub no_spaces: u64,
    pub chars: u64,
}

/// The Word count window's figures: the whole document's, always, and the selection's beside them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Figures {
    pub pages: u64,
    pub all: Counts,
    pub paragraphs: u64,
    pub lines: u64,
    pub selected: Selected,
    /// The revision they were counted at.
    rev: u64,
}

/// The engine's own count: of the selection when text is selected, else of the document.
fn count(app: &mut WordApp) -> Value {
    app.session.run("review.wordCount", &json!({})).unwrap_or_default()
}

fn counts(v: &Value) -> Counts {
    let n = |k: &str| v[k].as_u64().unwrap_or(0);
    Counts { words: n("words"), no_spaces: n("characters"), chars: n("charactersWithSpaces") }
}

/// What the selection counts, in a document that counts `all`.
pub fn selected(app: &mut WordApp, all: Counts) -> Selected {
    if app.session.sel.is_collapsed() || wordcraft_engine::cmd::objects::object_selection(&app.session).is_some() {
        return Selected::Nothing;
    }
    let story = app.session.sel.focus.story;
    if !app.session.counted_stories().contains(&story) {
        return Selected::NotCounted;
    }
    let c = counts(&count(app));
    // A block of whole cells or half lines can cut one word in two.
    Selected::Text(Counts { words: c.words.min(all.words), no_spaces: c.no_spaces.min(all.no_spaces), chars: c.chars.min(all.chars) })
}

/// The Word count window's figures now.
pub fn figures(app: &mut WordApp) -> Figures {
    // The engine counts the selection when there is one: ask with only the caret there.
    let kept = app.session.sel.clone();
    app.session.sel = wordcraft_engine::Selection::caret(kept.focus.clone());
    let v = count(app);
    app.session.sel = kept;
    let n = |k: &str| v[k].as_u64().unwrap_or(0);
    let all = counts(&v);
    Figures { pages: n("pages"), all, paragraphs: n("paragraphs"), lines: n("lines"), selected: selected(app, all), rev: app.session.rev() }
}

/// The bar's text for the chosen unit.
pub fn count_line(unit: StatusCount, total: u64, selected: Option<u64>) -> String {
    let name = if unit == StatusCount::Words { "word" } else { "character" };
    bar::count_text(name, total, selected)
}

/// The hover note: what is really counted, read from the engine's option.
pub fn counted_note(notes: bool) -> &'static str {
    if notes {
        "What is counted: all document text, including titles, headings, lists and tables, plus footnotes and text boxes (switched on in Tools › Word count). Headers and footers are not counted. Same number as Tools › Word count."
    } else {
        "What is counted: all document text, including titles, headings, lists and tables. Headers, footers and footnotes are not counted. Same number as Tools › Word count."
    }
}

fn now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
    }
}

/// What the spelling of the text at the caret is checked with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Checked {
    /// A language of the table.
    By(Language),
    /// The text keeps its language (its name here), for which there is no dictionary.
    NoDictionary(String),
    /// The text is marked to be left alone, or is in no language.
    Off,
}

impl Checked {
    /// The code of the dictionary, for the test hook.
    pub fn code(&self) -> Option<&'static str> {
        if let Checked::By(l) = self { Some(l.code()) } else { None }
    }

    /// What the details bar says.
    pub fn line(&self) -> String {
        match self {
            Checked::By(l) => format!("Spelling: {}", l.label()),
            Checked::NoDictionary(name) => format!("Spelling: {name}, not checked"),
            Checked::Off => "Spelling: Not checked".into(),
        }
    }
}

pub fn caret_checked(app: &WordApp) -> Checked {
    use wordcraft_engine::proof::ProofLang;
    let Some(tag) = wordcraft_engine::packs::caret_language(&app.session) else { return Checked::Off };
    let lang = ProofLang::from_tag(Some(&tag));
    match crate::dict::language_of(lang) {
        Some(l) => Checked::By(l),
        None if lang == ProofLang::Other => Checked::Off,
        None => Checked::NoDictionary(wordcraft_ui_egui::language_display_name(&tag)),
    }
}

/// The most of the list of languages that shows at once; more of them scroll.
const LANGUAGES_HEIGHT: f32 = 320.0;

impl WordCount {
    /// Recount when due: the total on a new revision (debounced), the selection at once when the
    /// selection changed and no button is held (mouse-up / key-up).
    fn update(&mut self, app: &mut WordApp, ctx: &egui::Context) {
        let (now, held) = ctx.input(|i| (i.time, i.pointer.any_down()));
        if self.total.is_none() || app.session.rev() != self.rev {
            let wait = self.counted_at + EVERY - now;
            if self.total.is_none() || wait <= 0.0 {
                let t0 = now_ms();
                let c = app.cached_status_counts();
                self.last_recount_ms = now_ms() - t0;
                self.total = Some((c.words as u64, c.chars as u64));
                self.rev = app.session.rev();
                self.counted_at = now;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            }
        }
        if app.session.sel.is_collapsed() {
            self.selected = Selected::Nothing;
            self.sel_key = None;
        } else if !held {
            let key = format!("{:?}{}{}", app.session.sel, app.session.rev(), app.session.prefs.count_notes);
            if self.sel_key.as_deref() != Some(&key) {
                let c = app.cached_status_counts();
                let all = Counts { words: c.words as u64, no_spaces: c.chars_no_spaces as u64, chars: c.chars as u64 };
                self.selected = selected(app, all);
                self.sel_key = Some(key);
            }
        }
    }

    /// Before anything reads the frame's keys: what ends the page box is taken here, so that neither the
    /// engine nor the page sees it. egui has dropped the box's focus on Escape by now, so the press
    /// itself is what counts.
    pub fn before_keys(&mut self, ctx: &egui::Context) {
        if let Some(k) = self.held {
            let down = ctx.input_mut(|i| {
                i.events.retain(|e| !matches!(e, Event::Key { key, pressed: true, repeat: true, .. } if *key == k));
                i.key_down(k)
            });
            if !down {
                self.held = None;
            }
        }
        let Some(b) = &mut self.page_box else { return };
        let slot = b.slot;
        let found = ctx.input(|i| {
            i.events.iter().enumerate().find_map(|(at, e)| match e {
                Event::Key { key: key @ (Key::Enter | Key::Escape | Key::Tab), pressed: true, .. } => Some((at, Some(*key))),
                Event::Key { key: Key::F, pressed: true, modifiers: m, .. } if m.command && !m.shift && !m.alt => Some((at, None)),
                Event::PointerButton { pos, pressed: true, .. } if !slot.contains(*pos) => Some((at, None)),
                _ => None,
            })
        });
        let has_it = match ctx.memory(|m| m.focused()) {
            Some(id) => id == page_box_id(),
            None => matches!(found, Some((_, Some(Key::Escape)))),
        };
        if !has_it || b.pass + 1 < ctx.cumulative_pass_nr() {
            self.page_box = None;
            return;
        }
        match found {
            Some((at, Some(key))) => {
                b.end = Some(key);
                ctx.input_mut(|i| crate::characters::drop_typing(&mut i.events, at..));
            }
            // A click elsewhere, or Find: that goes its own way, and what was typed before it is dropped.
            Some((at, None)) => {
                self.page_box = None;
                ctx.memory_mut(|m| m.surrender_focus(page_box_id()));
                ctx.input_mut(|i| crate::characters::drop_typing(&mut i.events, ..at));
            }
            None => {}
        }
    }

    /// "Page 2 of 5", or the box in its place. Both take the wider one's room, so nothing beside it moves.
    fn page_item(&mut self, app: &mut WordApp, ui: &mut Ui, look: &BarLook, page: usize, pages: usize) {
        let (label, of) = (format!("Page {page} of {pages}"), format!("of {pages}"));
        let before = bar::slot_width(ui, "Page");
        let width = bar::slot_width(ui, &label).max(before + PAGE_BOX.x + bar::slot_width(ui, &of));
        // The text stands where the bar's text begins, the pill around it reaches further.
        let pad = bar::slot_width(ui, "") / 2.0;
        ui.add_space(-pad);
        let ctx = ui.ctx().clone();
        let slot = if self.page_box.is_some() {
            ui.allocate_exact_size(vec2(width, PAGE_BOX.y), egui::Sense::hover()).0
        } else {
            let r = bar::button_item(ui, look, &label, false, false, width).on_hover_text("Go to a page");
            if r.clicked() {
                let text = page.to_string();
                let mut state = egui::text_edit::TextEditState::default();
                state.cursor.set_char_range(Some(CCursorRange::select_all_str(&text)));
                state.store(&ctx, page_box_id());
                ctx.memory_mut(|m| m.request_focus(page_box_id()));
                // Typed after the click in this same frame: not for the page any more.
                ctx.input_mut(|i| {
                    if let Some(at) = i.events.iter().position(|e| matches!(e, Event::PointerButton { .. })) {
                        crate::characters::drop_typing(&mut i.events, at..);
                    }
                });
                self.page_box = Some(PageBox { text, doc: app.session.document_id(), slot: r.rect, pass: 0, end: None });
                ui.painter().rect_filled(r.rect, 0.0, look.fill);
            }
            r.rect
        };
        crate::shell::target(&ctx, "details bar: page", slot);
        let Some(b) = &mut self.page_box else { return };
        let font = egui::FontId::proportional(bar::TEXT);
        let words = |x: f32, text: &str| ui.painter().text(pos2(x, slot.center().y), egui::Align2::LEFT_CENTER, text, font.clone(), look.text);
        words(slot.left() + pad, "Page");
        let rect = Rect::from_min_size(pos2(slot.left() + before, slot.center().y - PAGE_BOX.y / 2.0), PAGE_BOX);
        words(rect.right() + pad, &of);
        let house = Look::pick(crate::theme::is_dark());
        let r = line_field_at(ui, house, rect, &mut WindowField(&mut Digits(&mut b.text)), page_box_id(), bar::TEXT, "");
        ctx.accesskit_node_builder(r.id, |node| node.set_label("Page number"));
        crate::shell::target(&ctx, "details bar: page box", rect);
        (b.slot, b.pass) = (slot, ctx.cumulative_pass_nr());
        if b.end.take().is_some() {
            // Enter: the only key that comes this far. Without a page number the box stays.
            if let Some(n) = b.text.parse::<usize>().ok().filter(|n| *n > 0) {
                let n = n.min(pages);
                self.page_box = None;
                self.held = Some(Key::Enter);
                crate::shell::run(app, "edit.goto", json!({ "page": n }));
                app.canvas.show_page = Some(n - 1);
                ctx.request_repaint();
            }
        } else if !r.has_focus() {
            // The click that opened it, or one beside the box but in the same item: egui takes the focus away
            // for it. A click elsewhere has closed the box by now; whatever else took the keyboard ends it.
            if ctx.input(|i| i.pointer.any_pressed() || i.pointer.any_click()) {
                r.request_focus();
            } else {
                self.page_box = None;
            }
        }
    }

    /// The bar, as a bottom panel. Call before the page is drawn so it takes its own room.
    pub fn ui(&mut self, app: &mut WordApp, ui: &mut Ui, may_edit: bool) {
        self.update(app, ui.ctx());
        let look = BarLook::from_look(starbase_design::ui::Look::pick(crate::theme::is_dark()));
        let unit = if app.ui.status_count == StatusCount::Words { StatusCount::Words } else { StatusCount::Characters };
        let (words, chars) = self.total.unwrap_or((0, 0));
        let total = if unit == StatusCount::Words { words } else { chars };
        let selected = match self.selected {
            Selected::Text(c) => Some(if unit == StatusCount::Words { c.words } else { c.chars }),
            _ => None,
        };
        let text = count_line(unit, total, selected);
        let pages = app.session.layout().pages.len().max(1);
        let page = app.canvas.viewed_page.map(|p| p + 1).unwrap_or(1).min(pages);
        // The page item is print layout only (spec): web layout has no pages.
        let print = app.run("view.state", json!({})).ok().is_some_and(|v| v["mode"] == "print");
        if self.page_box.as_ref().is_some_and(|b| !print || b.doc != app.session.document_id()) {
            self.page_box = None;
        }
        if let Some(key @ (Key::Escape | Key::Tab)) = self.page_box.as_ref().and_then(|b| b.end) {
            self.page_box = None;
            self.held = Some(key);
            app.canvas.want_focus = true;
            // One more frame at once: only then does the page keep Tab for itself when the key repeats.
            ui.ctx().request_repaint();
        }
        let usual = app.session.prefs.default_language.as_deref().and_then(Language::from_code).unwrap_or_default();
        let checked = caret_checked(app);
        let lang = if let Checked::By(l) = checked { Some(l) } else { None };
        // The row with the tick is the text's own language: en-AU is checked as English (UK), but isn't it.
        let own = wordcraft_engine::packs::caret_language(&app.session).and_then(|t| Language::from_code(&t));
        let notes = app.session.prefs.count_notes;
        let mut open_count = false;
        let mut set_lang = None;
        let mut open_settings = false;
        egui::Panel::bottom("stardocs_details_bar").exact_size(bar::HEIGHT).frame(bar::frame(&look)).show(ui, |ui| {
            bar::status_bar(
                ui,
                &look,
                |ui| {
                    if print {
                        self.page_item(app, ui, &look, page, pages);
                        bar::text_item(ui, &look, "·");
                    }
                    let slot = bar::slot_width(ui, WIDEST);
                    let r = bar::button_item(ui, &look, &text, selected.is_some(), false, slot).on_hover_text(counted_note(notes));
                    crate::shell::target(ui.ctx(), &format!("details bar: {text}"), r.rect);
                    open_count = r.clicked();
                },
                |ui| {
                    let differs = lang.is_some_and(|l| l != usual);
                    let r = bar::menu_item(ui, &look, &checked.line(), differs, 0.0);
                    crate::shell::target(ui.ctx(), "details bar: language", r.rect);
                    egui::Popup::menu(&r).show(|ui| {
                        ui.label(egui::RichText::new("Spelling language for this document").strong());
                        if let Checked::NoDictionary(name) = &checked {
                            let words = format!(
                                "This text is in {name}. There is no dictionary for it, so its spelling isn't checked. It keeps its language."
                            );
                            ui.set_max_width(300.0);
                            // Not the menu's own layout: that stretches text to both edges.
                            let left = egui::Layout::top_down(egui::Align::Min);
                            let r = ui.with_layout(left, |ui| ui.label(egui::RichText::new(words).weak())).inner;
                            crate::shell::target(ui.ctx(), "details bar: no dictionary", r.rect);
                        }
                        egui::ScrollArea::vertical().max_height(LANGUAGES_HEIGHT).show(ui, |ui| {
                            ui.add_enabled_ui(may_edit, |ui| {
                                let house = Look::pick(crate::theme::is_dark());
                                let name = |l: &Language| if *l == usual { format!("{} (your usual)", l.label()) } else { l.label().to_owned() };
                                let rows = Language::all().iter().map(|l| MenuChoice::new(&name(l), "", own == Some(*l))).collect();
                                for (l, item) in Language::all().iter().zip(starbase_design::ui::menu_choices(ui, house, rows)) {
                                    let item =
                                        if may_edit { item } else { item.on_disabled_hover_text("You can view this document but not change it") };
                                    crate::shell::target(ui.ctx(), &format!("details bar language: {}", l.label()), item.rect);
                                    if item.clicked() {
                                        set_lang = Some(*l);
                                    }
                                }
                            });
                        });
                        if differs {
                            ui.label(egui::RichText::new(format!("Your usual is {}.", usual.label())).weak());
                        }
                        ui.separator();
                        ui.add_enabled_ui(may_edit, |ui| {
                            let row = MenuChoice::new("Language for new documents…", "", false);
                            let house = Look::pick(crate::theme::is_dark());
                            open_settings = starbase_design::ui::menu_choices(ui, house, vec![row]).iter().any(egui::Response::clicked);
                        });
                    });
                },
            );
        });
        if open_count {
            crate::shell::run(app, "ui.dialog:wordCount", json!({}));
        }
        if let Some(l) = set_lang {
            let _ = app.session.run("review.language", &json!({"lang": l.code(), "default": true}));
        }
        // Settings opens in Drive for now (as the account menu's Settings row does); its Spelling
        // section holds "Language for new documents".
        #[cfg(target_arch = "wasm32")]
        if open_settings && let Some(w) = web_sys::window() {
            let _ = w.location().set_href(&starbase_design::account::drive_address(starbase_design::account::Action::Settings));
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = open_settings;
    }
}

/// The window's inner width.
const WIDTH: f32 = 360.0;

/// The window's rows: what is counted, and how many.
pub fn rows(f: &Figures) -> Vec<(&'static str, u64)> {
    let mut out = vec![("Pages", f.pages), ("Words", f.all.words)];
    if let Selected::Text(c) = f.selected {
        out.push(("Selected words", c.words));
    }
    out.push(("Characters (no spaces)", f.all.no_spaces));
    if let Selected::Text(c) = f.selected {
        out.push(("Selected characters (no spaces)", c.no_spaces));
    }
    out.push(("Characters (with spaces)", f.all.chars));
    if let Selected::Text(c) = f.selected {
        out.push(("Selected characters (with spaces)", c.chars));
    }
    out.extend([("Paragraphs", f.paragraphs), ("Lines", f.lines)]);
    out
}

/// Tools › Word count (card 622), in the place of WordCraft's window: that one counts the selection alone when
/// there is one.
pub(crate) const WINDOW: OwnWindow = OwnWindow {
    command: "ui.dialog:wordCount",
    grey: |_| false,
    file: |_, _| false,
    is_open: |shell, _| shell.word_count.is_open(),
    covers: false,
    takes: Some(|_, d| matches!(d, Dialog::WordCount { .. }).then(|| serde_json::json!({}))),
    open: |shell, app, _, _, _| shell.word_count.window = Some(figures(app)),
};

impl WordCount {
    pub fn is_open(&self) -> bool {
        self.window.is_some()
    }

    /// Draws the window when it is open. `to_page`: the keyboard goes to the page when it closes, not to a
    /// panel that has it.
    pub fn window(&mut self, app: &mut WordApp, ctx: &egui::Context, to_page: bool) {
        let Some(mut f) = self.window else {
            if self.give_back > 0 {
                self.give_back -= 1;
                app.canvas.want_focus |= to_page;
                ctx.request_repaint();
            }
            return;
        };
        if f.rev != app.session.rev() {
            f = figures(app);
            self.window = Some(f);
        }
        let look = Look::pick(crate::theme::is_dark());
        let modal = egui::Modal::new(egui::Id::unique("stardocs_word_count")).frame(crate::looks::dialog_frame());
        let shown = modal.show(ctx, |ui| {
            ui.set_width(WIDTH);
            crate::looks::title(ui, "Word count");
            ui.add_space(12.0);
            let size = starbase_design::current::text::BODY;
            for (name, n) in rows(&f) {
                let row = ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    ui.label(egui::RichText::new(name).size(size).color(look.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(bar::thousands(n)).size(size).color(look.text));
                    });
                });
                crate::shell::target(ui.ctx(), &format!("word count figure: {name}: {n}"), row.response.rect);
            }
            if f.selected == Selected::NotCounted {
                ui.add_space(4.0);
                let note = "The selected text is in a place that is not counted.";
                ui.label(egui::RichText::new(note).size(size).color(look.dim));
                crate::shell::target(ui.ctx(), "word count: not counted", ui.min_rect());
            }
            ui.add_space(12.0);
            let mut notes = app.session.prefs.count_notes;
            let tick = tick_box(ui, look, &mut notes, egui::RichText::new("Count footnotes and text boxes").size(size).color(look.text));
            crate::shell::target(ui.ctx(), "word count: notes", tick.rect);
            if notes != app.session.prefs.count_notes {
                app.session.prefs.count_notes = notes;
                self.total = None; // the bar's total too
                self.window = Some(figures(app));
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.set_min_height(36.0);
                ui.label(egui::RichText::new("Show in the bar").size(size).color(look.text));
                ui.add_space(8.0);
                let chosen = usize::from(app.ui.status_count != StatusCount::Words);
                let (picked, parts) = segmented(ui, look, &["Words", "Characters"], chosen, &[84.0, 104.0]);
                for (part, name) in parts.iter().zip(["Words", "Characters"]) {
                    crate::shell::target(ui.ctx(), &format!("word count: {name}"), part.rect);
                }
                if let Some(i) = picked {
                    app.ui.status_count = if i == 0 { StatusCount::Words } else { StatusCount::Characters };
                }
            });
            let close = dialog_footer(ui, look, &["Close"], true);
            crate::shell::target(ui.ctx(), "word count: close", close[0].rect);
            close[0].clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter))
        });
        if shown.inner || shown.should_close() {
            self.window = None;
            self.give_back = 3;
            ctx.request_repaint();
        }
    }
}
