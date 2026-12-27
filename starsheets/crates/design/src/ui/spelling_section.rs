//! Card 574: the Spelling section of the ONE Settings window, drawn the same in Sheets and in Docs:
//! spelling on or off, the language, and the way to the person's own words (the window "My dictionary",
//! [`super::DictionaryWindow`]). It draws a [`SpellingView`] and gives back what was asked for
//! ([`SpellingAct`]). Nothing here waits for Save.

use super::{Look, secondary_button, setting_row, text_button};
use crate::current::{radius, size, space, text};
use egui::{Align, Color32, CornerRadius, Layout, Rect, Response, RichText, Stroke, Ui, vec2};

/// What the search box in Settings finds this section by.
pub const SPELLING_WORDS: &[&str] = &["dictionary", "my words", "spelling", "spell check", "grammar", "language", "misspelt", "personal words"];

const LIST_HEIGHT: f32 = 150.0;

pub struct SpellingView<'a> {
    pub on: bool,
    pub grammar: bool,
    /// The names of the languages there are dictionaries for (`starbase_spell::Language::names`), and
    /// which of them is chosen.
    pub languages: &'a [&'a str],
    pub language: usize,
    /// About "My dictionary": [`super::dictionary_words`].
    pub dictionary: &'a str,
    /// Why there is no list to check with, in words.
    pub error: Option<&'a str>,
    /// Words an older version kept in this browser without saying whose they are. To pick from while
    /// the account's own list is there: first only how many. Nothing happens to them by itself.
    pub old: &'a [String],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpellingAct {
    Choices {
        on: bool,
        grammar: bool,
        /// Which of [`SpellingView::languages`].
        language: usize,
    },
    /// Open the window "My dictionary".
    Dictionary,
    /// Add these of [`SpellingView::old`] to the person's words.
    AddOld(Vec<String>),
    /// Take these of [`SpellingView::old`] out of the browser.
    ForgetOld(Vec<String>),
    /// Undo every [`ForgetOld`](Self::ForgetOld) since the window opened.
    PutBackOld(Vec<String>),
}

/// What is typed in the section while the window is open.
#[derive(Default)]
pub struct SpellingForm {
    /// The old words just forgotten: "Undo" puts them back.
    forgotten: Vec<String>,
    /// Somebody asked to see the old words: they may be another person's.
    show_old: bool,
}

/// The controls each app has its own look for.
pub struct SpellingParts {
    pub look: Look,
    pub tick: fn(&mut Ui, &mut bool, &str) -> Response,
    /// The drop-down with the languages: which is chosen, and the names of all.
    pub language: fn(&mut Ui, &mut usize, &[&str]),
    pub target: fn(&egui::Context, &str, Rect),
}

/// Fields and buttons of a form in a dialog: the house sizes and outlines (`active` outlines the
/// field being typed in).
pub fn form_style(ui: &mut Ui, look: &Look, active: Color32) {
    let st = ui.style_mut();
    st.spacing.item_spacing = vec2(space::S, space::S);
    st.spacing.button_padding = vec2(space::M, space::S);
    st.spacing.interact_size.y = size::FIELD_HEIGHT;
    st.spacing.combo_height = 320.0;
    for ts in [egui::TextStyle::Body, egui::TextStyle::Button] {
        st.text_styles.insert(ts, egui::FontId::proportional(text::BODY));
    }
    let w = &mut st.visuals.widgets;
    for (state, stroke) in [(&mut w.inactive, look.edge), (&mut w.hovered, look.text), (&mut w.active, active), (&mut w.open, active)] {
        state.bg_fill = look.card;
        state.weak_bg_fill = look.card;
        state.bg_stroke = Stroke::new(1.0, stroke);
        state.corner_radius = CornerRadius::same(radius::FIELD);
        state.expansion = 0.0;
    }
    st.visuals.selection.stroke = Stroke::new(2.0, active);
}

/// Draws the section (call [`form_style`] first) and gives back what was asked for.
pub fn spelling_section(ui: &mut Ui, parts: &SpellingParts, form: &mut SpellingForm, view: &SpellingView) -> Vec<SpellingAct> {
    let (look, ctx, mut acts) = (&parts.look, ui.ctx().clone(), Vec::new());
    let target = |name: &str, r: &Response| (parts.target)(&ctx, name, r.rect);
    let note = |ui: &mut Ui, words: &str| ui.label(RichText::new(words).size(text::NOTE).color(look.dim));
    let label = |ui: &mut Ui, words: &str, hint: &str| {
        ui.label(RichText::new(words).size(text::LABEL).strong().color(look.text));
        note(ui, hint);
    };
    let gap = |ui: &mut Ui| ui.add_space(space::L);

    note(ui, "Misspelt words are underlined while you type. These choices apply straight away.");
    gap(ui);
    let (mut on, mut grammar, mut language) = (view.on, view.grammar, view.language);
    target("spell:on", &(parts.tick)(ui, &mut on, "Check spelling while typing"));
    // Grammar (Docs): blue underlines from the server's checker, while spelling is on.
    let r = ui.add_enabled_ui(on, |ui| (parts.tick)(ui, &mut grammar, "Grammar check (Docs)")).inner;
    target("spell:grammar", &r);
    gap(ui);
    label(
        ui,
        "Language for new documents",
        &format!(
            "{} is the default. A document in Docs keeps its own language; this is the one new documents start with. Words with a capital letter (names) are never marked in cells.",
            starbase_spell::Language::default().row().short
        ),
    );
    (parts.language)(ui, &mut language, view.languages);
    if (on, grammar, language) != (view.on, view.grammar, view.language) {
        acts.push(SpellingAct::Choices { on, grammar, language });
    }
    gap(ui);

    // An answer from the server does not redraw the window by itself.
    ctx.request_repaint_after(std::time::Duration::from_millis(500));
    let open = setting_row(ui, look, "My dictionary", view.dictionary, |ui| ui.add(secondary_button(look, "Open")));
    open.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Open My dictionary"));
    target("spell:dictionary", &open);
    if open.clicked() {
        acts.push(SpellingAct::Dictionary);
    }
    if let Some(e) = view.error {
        ui.add(super::copyable(RichText::new(e).size(text::NOTE).color(look.dim)));
    }
    old_words(ui, parts, form, view.old, &mut acts);
    acts
}

/// The words of an older version, to add or to forget: they may be somebody else's, so that is for
/// the person to say.
fn old_words(ui: &mut Ui, parts: &SpellingParts, form: &mut SpellingForm, old: &[String], acts: &mut Vec<SpellingAct>) {
    if old.is_empty() && form.forgotten.is_empty() {
        form.show_old = false;
        return;
    }
    let (look, ctx) = (&parts.look, ui.ctx().clone());
    let button = |ui: &mut Ui, words: &str, name: &str, says: &str| {
        let r = ui.add(secondary_button(look, words));
        (parts.target)(&ctx, name, r.rect);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, says));
        r.clicked()
    };
    ui.add_space(space::L);
    ui.label(RichText::new("Words found in this browser").size(text::LABEL).strong().color(look.text));
    if !form.show_old {
        let what = if old.len() == 1 { "1 word was".to_string() } else { format!("{} words were", old.len()) };
        let why = format!("{what} kept here by an older version, without a note of whose they are. They may be another person's words.");
        ui.label(RichText::new(why).size(text::NOTE).color(look.dim));
        form.show_old = button(ui, "Show words", "spell:old-show", "Show words");
        return;
    }
    let why = "They may be another person's words. Add the ones that are yours to your dictionary, and forget the rest. None is added by itself.";
    ui.label(RichText::new(why).size(text::NOTE).color(look.dim));
    let (mut add, mut forget) = (Vec::new(), Vec::new());
    let area =
        egui::ScrollArea::vertical().id_salt("spell_old_words").max_height(LIST_HEIGHT).min_scrolled_height(LIST_HEIGHT).auto_shrink([false, true]);
    area.show_rows(ui, size::BUTTON_HEIGHT, old.len(), |ui, rows| {
        for w in &old[rows] {
            ui.allocate_ui_with_layout(vec2(ui.available_width(), size::BUTTON_HEIGHT), Layout::left_to_right(Align::Center), |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, "Forget", &format!("spell:old-forget:{w}"), &format!("Forget {w}")) {
                        forget.push(w.clone());
                    }
                    if button(ui, "Add", &format!("spell:old-add:{w}"), &format!("Add {w}")) {
                        add.push(w.clone());
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(w.as_str()).size(text::BODY)).truncate())
                    });
                });
            });
        }
    });
    ui.horizontal(|ui| {
        if old.len() > 1 {
            if button(ui, "Add all", "spell:old-add-all", "Add all words found in this browser") {
                add = old.to_vec();
            }
            if button(ui, "Forget all", "spell:old-forget-all", "Forget all words found in this browser") {
                forget = old.to_vec();
            }
        }
        if !form.forgotten.is_empty() {
            let what = if let [w] = form.forgotten.as_slice() { format!("\u{201c}{w}\u{201d}") } else { format!("{} words", form.forgotten.len()) };
            ui.label(RichText::new(format!("Forgot {what}.")).size(text::BODY).color(look.text));
            let r = ui.add(text_button(look, "Undo"));
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Undo forgetting"));
            (parts.target)(&ctx, "spell:old-undo", r.rect);
            if r.clicked() {
                acts.push(SpellingAct::PutBackOld(std::mem::take(&mut form.forgotten)));
            }
        }
    });
    if !add.is_empty() {
        acts.push(SpellingAct::AddOld(add));
    }
    if !forget.is_empty() {
        form.forgotten.extend(forget.iter().cloned());
        acts.push(SpellingAct::ForgetOld(forget));
    }
}

#[cfg(test)]
#[path = "spelling_section_tests.rs"]
mod tests;
