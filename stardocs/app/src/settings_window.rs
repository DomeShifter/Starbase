//! Card 574: Docs' Settings: the ONE shared Settings window (design crate) over the open document.
//! Docs draws its own section and Spelling with the person's own words; the sections only Drive can
//! draw open there, in a new browser tab. Everything here applies at once, so nothing waits for Save.

use egui::{Context, RichText};
use serde_json::json;
use starbase_design::current::text;
use starbase_design::settings_catalogue::{App, SECTIONS, Where, first_section, with_state};
use starbase_design::ui::{
    self, Extra, FrameCfg, Look, SPELLING_WORDS, SpellingAct, SpellingForm, SpellingParts, SpellingView, WordsKept, settings_frame,
};
use wordcraft_engine::proof;
use wordcraft_ui_egui::WordApp;

use crate::{shell::target, words};

const SPELLING: Extra = Extra { id: "spelling", title: "Spelling", after: "appearance", words: SPELLING_WORDS };

thread_local! {
    /// A spelling choice just made, for `web.rs` to put in use even when the account doesn't answer.
    static PICKED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// The spelling choice made since this was last asked.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser puts it in use"))]
pub fn take_picked() -> Option<String> {
    PICKED.with(|p| p.borrow_mut().take())
}

#[derive(Default)]
pub struct SettingsWindow {
    open: bool,
    /// It closed in the last frame: now the page can have the keyboard back.
    closed: bool,
    /// What Automatic gives under Measurements (card 627), told by the shell in every frame.
    pub automatic: Option<starbase_design::units::Units>,
    form: SpellingForm,
}

impl SettingsWindow {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, ctx: &Context) {
        if self.open {
            return;
        }
        (self.open, self.form) = (true, SpellingForm::default());
        with_state(ctx, |s| s.open());
        // Another tab or app may have changed the words since this page read them.
        words::ask_read();
    }

    /// Opens the window at one setting.
    pub fn open_at(&mut self, ctx: &Context, section: &'static str, row: &'static str) {
        self.open(ctx);
        with_state(ctx, |s| {
            s.select(section);
            s.scroll_to = Some(row);
        });
    }

    /// Draws the window when it is open. Call before the page is drawn: the keys of a frame with
    /// the window open are the window's, none may reach the document.
    pub fn ui(&mut self, app: &mut WordApp, ctx: &Context) {
        if !self.open {
            if std::mem::take(&mut self.closed) {
                app.canvas.want_focus = true;
            }
            return;
        }
        let look = Look::pick(crate::theme::is_dark());
        let (_, owner) = starbase_design::account::remembered();
        let (section, mut search) = with_state(ctx, |s| (s.section, s.search.clone()));
        let current = section.or_else(|| first_section(App::Docs, owner, Where::Web)).unwrap_or(SPELLING.id);
        let cfg = FrameCfg { here: App::Docs, owner, on: Where::Web, extras: &[SPELLING], pending: &[] };
        let automatic = self.automatic;
        let form = &mut self.form;
        let out = settings_frame(ctx, look, &cfg, current, &mut search, 0, |ui, e| {
            ui::form_style(ui, look, look.accent);
            if e.id == SPELLING.id {
                spelling(ui, look, form);
            } else if e.old.is_some() {
                in_drive(ui, look, e.id, e.title);
            } else if let Some(sec) = SECTIONS.iter().find(|s| s.id == e.id) {
                for (id, r) in ui::section_rows(ui, look, sec, owner, Where::Web, |ui, s| row_control(ui, look, s.id, s.label, automatic)) {
                    target(ui.ctx(), &format!("settings:row:{id}"), r);
                }
            }
        });
        for (name, r) in &out.targets {
            target(ctx, name, *r);
        }
        if let Some(id) = out.picked {
            search.clear();
            with_state(ctx, |s| {
                s.select(id);
                s.scroll_to = out.hit;
            });
        }
        with_state(ctx, |s| s.search = search);
        if out.act.save || out.act.cancel || out.act.close {
            // The page takes the keyboard back in the next frame: in this one the window still holds it.
            (self.open, self.closed) = (false, true);
            ctx.request_repaint();
        }
        ctx.input_mut(|i| {
            use egui::Event::{Copy, Cut, Ime, Key, Paste, Text};
            i.events.retain(|e| !matches!(e, Key { .. } | Text(_) | Paste(_) | Copy | Cut | Ime(_)));
        });
    }
}

fn row_control(ui: &mut egui::Ui, look: &Look, id: &str, label: &str, automatic: Option<starbase_design::units::Units>) {
    if id == "docs.editing.synonyms" {
        let mut on = crate::synonyms::is_on();
        let r = ui::switch(ui, look, &mut on, &format!("{label} switch"));
        target(ui.ctx(), "settings:synonyms", r.rect);
        if r.changed() {
            crate::synonyms::set_on(on);
        }
    } else if id == starbase_design::page_dark::ROW {
        let parts = ui::page_dark_choice(ui, look, crate::theme::is_dark());
        for (name, r) in ["dark", "white"].into_iter().zip(parts) {
            target(ui.ctx(), &format!("settings:page-{name}"), r);
        }
    } else if id == starbase_design::units::ROW {
        for (name, r) in ["auto", "cm", "in"].into_iter().zip(ui::units_choice(ui, look, automatic)) {
            target(ui.ctx(), &format!("settings:units-{name}"), r);
        }
    }
}

/// A section only Drive can draw.
fn in_drive(ui: &mut egui::Ui, look: &Look, id: &str, title: &str) {
    ui.label(RichText::new(format!("{title} opens in Drive, in a new tab. Your document stays open here.")).size(text::BODY).color(look.text));
    let r = ui.add(ui::secondary_button(look, "Open in Drive"));
    target(ui.ctx(), "settings:in-drive", r.rect);
    if r.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(starbase_design::drive::settings_section_link("../", id)));
    }
}

fn spelling(ui: &mut egui::Ui, look: &Look, form: &mut SpellingForm) {
    let (on, lang, grammar) = starbase_design::settings_view::spell_parts(starbase_design::settings_view::spell_text().as_deref());
    let info = words::info();
    let kept = match info.load.as_str() {
        "ok" => WordsKept::Account,
        "signed-out" => WordsKept::ThisVisit,
        "offline" => WordsKept::Unread,
        _ => WordsKept::Loading,
    };
    let list: Vec<String> = words::mine().into_iter().collect();
    let failed = info.error.filter(|_| kept != WordsKept::ThisVisit);
    let view = SpellingView {
        on,
        grammar,
        us: lang == "en-US",
        words: &list,
        kept,
        error: failed.as_deref(),
        can_retry: failed.is_some(),
        // words.rs sends one change at a time, in order.
        busy: false,
    };
    let parts = SpellingParts {
        look: *look,
        tick: |ui, on, label| ui::tick_box(ui, Look::pick(crate::theme::is_dark()), on, label),
        language: |ui, k, labels| {
            if let (Some(i), _) = ui::segmented(ui, Look::pick(crate::theme::is_dark()), labels, *k, &[]) {
                *k = i;
            }
        },
        target,
    };
    for act in ui::spelling_section(ui, &parts, form, &view) {
        match act {
            SpellingAct::Choices { on, grammar, us } => {
                let text = json!({ "on": on, "lang": if us { "en-US" } else { "en-GB" }, "grammar": grammar }).to_string();
                starbase_design::settings_view::spell_save(&text);
                PICKED.with(|p| *p.borrow_mut() = Some(text));
            }
            SpellingAct::Add(w) => proof::add_word(&w.trim().to_lowercase()),
            SpellingAct::Remove(w) => words::forget(&w),
            SpellingAct::Import(t) => {
                for w in starbase_spell::own_words::import_words(&t, list.len()) {
                    proof::add_word(&w);
                }
            }
            SpellingAct::TryAgain => words::ask_read(),
        }
    }
}
