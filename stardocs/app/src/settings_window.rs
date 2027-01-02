//! Card 574: Docs' Settings: the ONE shared Settings window (design crate) over the open document.
//! Docs draws its own section and Spelling with the person's own words; the sections only Drive can
//! draw open there, in a new browser tab. Everything here applies at once, so nothing waits for Save.

use egui::{Context, RichText};
use serde_json::json;
use starbase_design::current::text;
use starbase_design::settings_catalogue::{App, SECTIONS, Where, first_section, with_state};
use starbase_design::ui::{self, Extra, FrameCfg, Look, SPELLING_WORDS, SpellingAct, SpellingForm, SpellingParts, SpellingView, settings_frame};
use starbase_spell::Language;
use starbase_spell::word_sync::Kept;
use wordcraft_ui_egui::WordApp;

use crate::own_windows::OwnWindow;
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
    /// More corrections is open.
    more: bool,
}

/// File › Settings.
pub(crate) const SETTINGS: OwnWindow = OwnWindow {
    command: "stardocs.settings",
    grey: |_| false,
    file: |_, _| false,
    is_open: |shell, _| shell.settings.is_open(),
    covers: true,
    takes: None,
    open: |shell, app, ctx, _, _| {
        if here(app) {
            shell.settings.open(ctx);
        }
    },
};

/// View › Page colour in dark mode: at that row.
pub(crate) const PAGE_COLOUR: OwnWindow = OwnWindow {
    command: "stardocs.pageColour",
    grey: |_| false,
    file: |_, _| false,
    is_open: |shell, _| shell.settings.is_open(),
    covers: true,
    takes: None,
    open: |shell, app, ctx, _, _| {
        if here(app) {
            shell.settings.open_at(ctx, "docs.page", starbase_design::page_dark::ROW);
        }
    },
};

/// Tools › AutoCorrect: at what is corrected while typing. WordCraft's own opens a window with switches of its
/// own; ours are on the account.
pub(crate) const CORRECTIONS: OwnWindow = OwnWindow {
    command: "tools.autocorrect",
    grey: |app| app.session.why_disabled("tools.autocorrect").is_some(),
    file: |_, _| false,
    is_open: |shell, _| shell.settings.is_open(),
    covers: true,
    takes: None,
    open: |shell, _, ctx, _, _| shell.settings.open_at(ctx, "docs.editing", starbase_design::corrections::ROW),
};

/// The desktop program has no settings of its own yet.
fn here(app: &mut WordApp) -> bool {
    let here = cfg!(any(target_arch = "wasm32", test));
    if !here {
        app.status("Settings are in Starbase Drive");
    }
    here
}

impl SettingsWindow {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, ctx: &Context) {
        if self.open {
            return;
        }
        (self.open, self.form, self.more) = (true, SpellingForm::default(), false);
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
        // Before this window: while it is open the keys are its own.
        words::dictionary(ctx);
        let look = Look::pick(crate::theme::is_dark());
        let (_, owner) = starbase_design::account::remembered();
        let (section, mut search) = with_state(ctx, |s| (s.section, s.search.clone()));
        let current = section.or_else(|| first_section(App::Docs, owner, Where::Web)).unwrap_or(SPELLING.id);
        let cfg = FrameCfg { here: App::Docs, owner, on: Where::Web, extras: &[SPELLING], pending: &[] };
        let automatic = self.automatic;
        let (form, more) = (&mut self.form, &mut self.more);
        let own = crate::corrections::own_line(app);
        let mut abbreviations = false;
        let out = settings_frame(ctx, look, &cfg, current, &mut search, 0, |ui, e| {
            ui::form_style(ui, look, look.accent);
            if e.id == SPELLING.id {
                spelling(ui, look, form);
            } else if e.old.is_some() {
                in_drive(ui, look, e.id, e.title);
            } else if let Some(sec) = SECTIONS.iter().find(|s| s.id == e.id) {
                for (id, r) in ui::section_rows(ui, look, sec, owner, Where::Web, |ui, s| {
                    if s.id != starbase_design::corrections::ROW {
                        return row_control(ui, look, s.id, s.label, automatic);
                    }
                    let out = ui::corrections_row(ui, look, s.label, s.sentence, &own, more);
                    abbreviations = out.open;
                    for (name, r) in out.parts {
                        target(ui.ctx(), &format!("settings:corrections-{name}"), r);
                    }
                }) {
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
        if abbreviations {
            // WordCraft's list takes the keyboard, so Settings makes room for it.
            self.open = false;
            if let Err(e) = app.run("tools.autocorrect", json!({})) {
                app.status(e.to_string());
            }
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
        for (name, r) in ui::page_dark_choice(ui, look, crate::theme::is_dark()) {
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
    let dictionary = words::about();
    let old = if words::info().kept == Kept::Server { words::old() } else { Vec::new() };
    let view = SpellingView {
        place: ui::SpellingIn::SheetsAndDocs,
        on,
        grammar,
        languages: &Language::names(),
        language: Language::from_code(&lang).unwrap_or_default().place(),
        dictionary: &dictionary,
        error: None,
        old: &old,
    };
    let parts = SpellingParts {
        look: *look,
        tick: |ui, on, label| ui::tick_box(ui, Look::pick(crate::theme::is_dark()), on, label),
        language: |ui, k, labels| {
            let look = Look::pick(crate::theme::is_dark());
            let shown = RichText::new(labels.get(*k).copied().unwrap_or_default()).size(text::BODY).color(look.text);
            let r = ui::house_dropdown(ui, look, "spell_language", ui.available_width(), true, shown, |ui| {
                let rows = labels.iter().enumerate().map(|(i, l)| ui::MenuChoice::new(l, "", i == *k)).collect();
                for (i, r) in ui::menu_choices(ui, look, rows).iter().enumerate() {
                    target(ui.ctx(), &format!("spell:language:{}", labels[i]), r.rect);
                    if r.clicked() {
                        *k = i;
                    }
                }
            });
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Language for new documents"));
            target(ui.ctx(), "spell:language", r.rect);
        },
        target,
    };
    for act in ui::spelling_section(ui, &parts, form, &view) {
        match act {
            SpellingAct::Choices { on, grammar, language } => {
                let text = json!({ "on": on, "lang": Language::at(language).code(), "grammar": grammar }).to_string();
                starbase_design::settings_view::spell_save(&text);
                PICKED.with(|p| *p.borrow_mut() = Some(text));
            }
            SpellingAct::Dictionary => words::open_dictionary(),
            SpellingAct::AddOld(l) => words::add_old(&l),
            SpellingAct::ForgetOld(l) => words::forget_old(&l),
            SpellingAct::PutBackOld(l) => words::put_back_old(&l),
        }
    }
}
