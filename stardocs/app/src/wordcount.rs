//! The details bar at the bottom of the page (card #238), drawn with the shared
//! `starbase_design::status_bar` part. Left: "Page 2 of 5 · 1,204 words" (the count is a button that
//! opens Tools › Word count; with a selection it reads "11 of 1,204 words" in a pill, in a slot of
//! fixed width so nothing moves). Right: "Spelling: English (UK) ⌄", a menu that sets the whole
//! document's language (`review.language`, default: true, with Undo, saved in the file).
//!
//! One counting rule: the total is always WordCraft's `cached_status_counts()` (per revision), the
//! same number as Tools › Word count. What it counts: every paragraph of the main text, titles and
//! headings included, numbered-list labels, and tables; never headers or footers. Footnotes,
//! endnotes and text boxes follow the engine's "count notes" option, which Docs switches off at
//! start (as Google Docs counts), and which the Word count window's tick box can turn back on.

use egui::Ui;
use serde_json::json;
use starbase_design::status_bar::{self as bar, BarLook};
use starbase_spell::Language;
use wordcraft_ui_egui::{StatusCount, WordApp};

/// The total keeps a short debounce while typing; a selection count is taken at once.
const EVERY: f64 = 0.75;
/// The widest likely count text: its width is the slot's, so the right side never shifts.
const WIDEST: &str = "11,111 of 11,111 characters";

#[derive(Default)]
pub struct WordCount {
    total: Option<(u64, u64)>,
    selected: Option<u64>,
    counted_at: f64,
    rev: u64,
    sel_key: Option<String>,
    /// How long the last total recount took, in ms (test hook: the 100-page measurement).
    pub last_recount_ms: f64,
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

/// The language spelling really uses at the caret, as a known dictionary language.
pub fn caret_language(app: &WordApp) -> Option<Language> {
    wordcraft_engine::packs::caret_language(&app.session).and_then(|t| Language::from_code(&t))
}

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
            self.selected = None;
            self.sel_key = None;
        } else if !held {
            let key = format!("{:?}{}", app.session.sel, app.session.rev());
            if self.sel_key.as_deref() != Some(&key) {
                let unit = app.ui.status_count;
                self.selected = app
                    .session
                    .run("review.wordCount", &json!({}))
                    .ok()
                    .and_then(|v| v[if unit == StatusCount::Words { "words" } else { "charactersWithSpaces" }].as_u64());
                self.sel_key = Some(key);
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
        let text = count_line(unit, total, self.selected);
        let pages = app.session.layout().pages.len().max(1);
        let page = app.canvas.viewed_page.map(|p| p + 1).unwrap_or(1).min(pages);
        // The page item is print layout only (spec): web layout has no pages.
        let print = app.run("view.state", json!({})).ok().is_some_and(|v| v["mode"] == "print");
        let usual = app.session.prefs.default_language.as_deref().and_then(Language::from_code).unwrap_or(Language::EnGb);
        let lang = caret_language(app);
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
                        let pr = bar::text_item(ui, &look, &format!("Page {page} of {pages}"));
                        crate::shell::target(ui.ctx(), "details bar: page", pr.rect);
                        bar::text_item(ui, &look, "·");
                    }
                    let slot = bar::slot_width(ui, WIDEST);
                    let r = bar::button_item(ui, &look, &text, self.selected.is_some(), false, slot).on_hover_text(counted_note(notes));
                    crate::shell::target(ui.ctx(), &format!("details bar: {text}"), r.rect);
                    open_count = r.clicked();
                },
                |ui| {
                    let label = format!("Spelling: {} ⌄", lang.map_or("Not checked", Language::label));
                    let differs = lang.is_some_and(|l| l != usual);
                    let r = bar::button_item(ui, &look, &label, false, differs, 0.0);
                    crate::shell::target(ui.ctx(), "details bar: language", r.rect);
                    egui::Popup::menu(&r).show(|ui| {
                        ui.label(egui::RichText::new("Spelling language for this document").strong());
                        for l in Language::ALL {
                            let name = if l == usual { format!("{} (your usual)", l.label()) } else { l.label().to_owned() };
                            let item = ui.add_enabled(may_edit, egui::Button::selectable(lang == Some(l), name));
                            let item = if may_edit { item } else { item.on_disabled_hover_text("You can view this document but not change it") };
                            crate::shell::target(ui.ctx(), &format!("details bar language: {}", l.label()), item.rect);
                            if item.clicked() {
                                set_lang = Some(l);
                            }
                        }
                        if differs {
                            ui.label(egui::RichText::new(format!("Your usual is {}.", usual.label())).weak());
                        }
                        ui.separator();
                        if ui
                            .add_enabled(
                                may_edit,
                                starbase_design::ui::menu_row_button(None, "Language for new documents…", "", ui.visuals().text_color()),
                            )
                            .clicked()
                        {
                            open_settings = true;
                        }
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

/// "Show in the bar: Words / Characters" under Tools › Word count: a strip attached below the
/// WordCraft window while it is open (the window itself is the engine's).
pub fn unit_choice(app: &mut WordApp, ctx: &egui::Context) {
    if !matches!(app.dialog, Some(wordcraft_ui_egui::dialogs::Dialog::WordCount { .. })) {
        return;
    }
    let Some(rect) = ctx.memory(|m| m.area_rect(egui::Id::unique(("dialog", "Word Count")))) else { return };
    // One window with the engine's: the same width, flush under it, the window's own fill and corner
    // radius (rounded at the bottom only). It starts one corner radius up inside the window's bottom
    // padding so the window's rounded corners and bottom edge are covered and the pair reads as one.
    let v = ctx.global_style().visuals.clone();
    let r = v.window_corner_radius;
    let up = f32::from(r.sw.max(r.se));
    let round = egui::CornerRadius { nw: 0, ne: 0, sw: r.sw, se: r.se };
    egui::Area::new(egui::Id::unique("stardocs_wordcount_unit"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(rect.left(), rect.bottom() - up))
        .interactable(true)
        .show(ctx, |ui| {
            ui.set_width(rect.width());
            egui::Frame::new()
                .fill(v.window_fill)
                .shadow(v.window_shadow)
                .corner_radius(round)
                .inner_margin(egui::Margin { left: 24, right: 24, top: 0, bottom: 14 })
                .show(ui, |ui| {
                    ui.set_width(rect.width() - 48.0);
                    ui.add_space(up);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Show in the bar:").size(starbase_design::current::text::BODY));
                        let w = ui.radio_value(
                            &mut app.ui.status_count,
                            StatusCount::Words,
                            egui::RichText::new("Words").size(starbase_design::current::text::BODY),
                        );
                        crate::shell::target(ui.ctx(), "word count: Words", w.rect);
                        let c = ui.radio(
                            app.ui.status_count != StatusCount::Words,
                            egui::RichText::new("Characters").size(starbase_design::current::text::BODY),
                        );
                        crate::shell::target(ui.ctx(), "word count: Characters", c.rect);
                        if c.clicked() {
                            app.ui.status_count = StatusCount::Characters;
                        }
                    });
                });
        });
}
