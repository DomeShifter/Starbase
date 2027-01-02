//! Card 639: File › Settings in Slides: the ONE shared Settings window (design crate) over the slides, as in
//! Docs. Slides draws Spelling itself; the sections only Drive can draw open there, in a new browser tab.
//! Everything here is kept at once, so nothing waits for Save.

use egui::{Context, RichText, Ui};
use starbase_design::current::text;
use starbase_design::settings_catalogue::{App, Where, with_state};
use starbase_design::ui::{
    self, Extra, FrameCfg, Look, SpellingAct, SpellingForm, SpellingIn, SpellingParts, SpellingView, settings_frame, spelling_section,
};
use starbase_spell::Language;

use crate::{shell::target, spelling};

const SPELLING: Extra = Extra {
    id: "spelling",
    title: "Spelling",
    after: "appearance",
    words: &["dictionary", "my words", "spelling", "spell check", "language", "misspelt", "personal words"],
};

const NOT_READ: &str = "Your choices haven't been read from your account yet, so they can't be changed here. Try again in a moment, or open Settings in Drive if this stays.";

#[derive(Default)]
pub struct SettingsWindow {
    open: bool,
    form: SpellingForm,
}

impl SettingsWindow {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn open(&mut self, ctx: &Context) {
        if self.open {
            return;
        }
        (self.open, self.form) = (false, SpellingForm::default());
        with_state(ctx, |s| {
            s.open();
            s.select(SPELLING.id);
        });
        spelling::read_words();
    }

    /// Draws the window when it is open. `UnderWindow` keeps its keys from the slides.
    pub fn ui(&mut self, ctx: &Context, dark: bool) {
        if !self.open {
            return;
        }
        let look = Look::pick(dark);
        let (_, owner) = starbase_design::account::remembered();
        let (section, mut search) = with_state(ctx, |s| (s.section, s.search.clone()));
        let cfg = FrameCfg { here: App::Slides, owner, on: Where::Web, extras: &[SPELLING], pending: &[] };
        let form = &mut self.form;
        let out = settings_frame(ctx, look, &cfg, section.unwrap_or(SPELLING.id), &mut search, 0, |ui, e| {
            ui::form_style(ui, look, look.accent);
            if e.id == SPELLING.id {
                spelling(ui, look, form);
            } else {
                in_drive(ui, look, e.id, e.title);
            }
        });
        for (name, r) in &out.targets {
            target(ctx, name, *r);
        }
        if let Some(id) = out.picked {
            search.clear();
            with_state(ctx, |s| s.select(id));
        }
        with_state(ctx, |s| s.search = search);
        if out.act.save || out.act.cancel || out.act.close {
            self.open = false;
            ctx.request_repaint();
        }
    }
}

/// A section only Drive can draw.
fn in_drive(ui: &mut Ui, look: &Look, id: &str, title: &str) {
    let words = format!("{title} opens in Drive, in a new tab. Your presentation stays open here.");
    ui.label(RichText::new(words).size(text::BODY).color(look.text));
    let r = ui.add(ui::secondary_button(look, "Open in Drive"));
    target(ui.ctx(), "settings:in-drive", r.rect);
    if r.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(starbase_design::drive::settings_section_link("../", id)));
    }
}

fn languages(ui: &mut Ui, chosen: &mut usize, labels: &[&str]) {
    let look = Look::pick(ui.visuals().dark_mode);
    let shown = RichText::new(labels.get(*chosen).copied().unwrap_or_default()).size(text::BODY).color(look.text);
    let width = ui.available_width();
    let r = ui::house_dropdown(ui, look, "spell_language", width, true, shown, |ui| {
        let rows = labels.iter().enumerate().map(|(i, l)| ui::MenuChoice::new(l, "", i == *chosen)).collect();
        for (i, r) in ui::menu_choices(ui, look, rows).iter().enumerate() {
            target(ui.ctx(), &format!("spell:language:{}", labels[i]), r.rect);
            if r.clicked() {
                *chosen = i;
            }
        }
    });
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Language"));
    target(ui.ctx(), "spell:language", r.rect);
}

fn spelling(ui: &mut Ui, look: &Look, form: &mut SpellingForm) {
    let (on, lang, known) = spelling::chosen();
    let (dictionary, old) = (spelling::about_words(), spelling::old());
    let view = SpellingView {
        place: SpellingIn::Slides { still_marked: !on && spelling::marks_here(), locked: (!known).then_some(NOT_READ) },
        on,
        // Not shown, and not taken from here when a choice is kept: see `spelling::choose`.
        grammar: true,
        languages: &Language::names(),
        language: lang.place(),
        dictionary: &dictionary,
        error: None,
        old: &old,
    };
    let parts = SpellingParts {
        look: *look,
        tick: |ui, on, label| ui::tick_box(ui, Look::pick(ui.visuals().dark_mode), on, label),
        language: languages,
        target,
    };
    for act in spelling_section(ui, &parts, form, &view) {
        match act {
            // Not read any more = nothing is kept, and the section says so in the next frame.
            SpellingAct::Choices { on, language, .. } => {
                spelling::choose(on, Language::at(language));
                ui.ctx().request_repaint();
            }
            SpellingAct::Dictionary => spelling::open_dictionary(),
            SpellingAct::AddOld(l) => spelling::add_old(&l),
            SpellingAct::ForgetOld(l) => spelling::forget_old(&l),
            SpellingAct::PutBackOld(l) => spelling::put_back_old(&l),
        }
    }
}
