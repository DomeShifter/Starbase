//! Card 574: the Spelling section of the ONE Settings window, drawn the same in Sheets and in Docs:
//! spelling on or off, the language, and the person's own words (see, find, add, remove, import).
//! It draws a [`SpellingView`] and gives back what was asked for ([`SpellingAct`]); each app keeps
//! the words its own way and asks the server itself. Nothing here waits for Save.

use super::{Look, secondary_button, text_button};
use crate::current::{radius, size, space, text};
use egui::{Align, Color32, CornerRadius, Layout, Rect, Response, RichText, Stroke, Ui, vec2};

/// What the search box in Settings finds this section by.
pub const SPELLING_WORDS: &[&str] = &["dictionary", "my words", "spelling", "spell check", "grammar", "language", "misspelt", "personal words"];

/// A list longer than this gets a "Find a word" box.
const FIND_FROM: usize = 8;
const LIST_HEIGHT: f32 = 150.0;

/// Where the words shown come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordsKept {
    /// Asked for, no answer yet.
    Loading,
    Account,
    ThisBrowser,
    /// Signed in, but the account's list can't be read now: these are kept in this browser until it can.
    BrowserMeanwhile,
    /// Not signed in: gone when the page closes.
    ThisVisit,
    /// The account's list could not be read: that is not an empty list, and nothing may change it.
    Unread,
}

pub struct SpellingView<'a> {
    pub on: bool,
    pub grammar: bool,
    /// The names of the languages there are dictionaries for (`starbase_spell::Language::ALL`), and
    /// which of them is chosen.
    pub languages: &'a [&'a str],
    pub language: usize,
    /// Sorted.
    pub words: &'a [String],
    pub kept: WordsKept,
    /// What went wrong last, in words.
    pub error: Option<&'a str>,
    /// Trying again would do something ([`SpellingAct::TryAgain`]).
    pub can_retry: bool,
    /// The account's file is damaged: trying again can't help, a new dictionary can.
    pub damaged: bool,
    /// Words an older version kept in this browser without saying whose they are. To pick from while
    /// the account's own list is there: first only how many. Nothing happens to them by itself.
    pub old: &'a [String],
    /// A change is still on its way to the server: Undo waits, so the two can't arrive swapped.
    pub busy: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpellingAct {
    Choices {
        on: bool,
        grammar: bool,
        /// Which of [`SpellingView::languages`].
        language: usize,
    },
    Add(String),
    Remove(String),
    /// Undo the removal the app put in [`SpellingForm::undo`].
    Undo,
    Import(String),
    TryAgain,
    /// Only offered when [`SpellingView::damaged`]: the damaged file is kept aside, an empty dictionary begins.
    StartNew,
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
    new_word: String,
    import: String,
    find: String,
    /// The word just removed: "Undo" puts it back.
    removed: Option<String>,
    /// The app's own number of that removal.
    pub undo: Option<u64>,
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

fn field(value: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(value).font(egui::FontId::proportional(text::BODY)).align(egui::Align2::LEFT_CENTER).margin(vec2(space::S, space::XS))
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
        "British English is the default. A document in Docs keeps its own language; this is the one new documents start with. Words with a capital letter (names) are never marked in cells.",
    );
    (parts.language)(ui, &mut language, view.languages);
    if (on, grammar, language) != (view.on, view.grammar, view.language) {
        acts.push(SpellingAct::Choices { on, grammar, language });
    }
    gap(ui);

    let title = match view.kept {
        WordsKept::ThisBrowser => "My words (kept in this browser: you are not signed in)",
        WordsKept::BrowserMeanwhile => "My words (kept in this browser until your account's list can be read)",
        WordsKept::ThisVisit => "My words (kept until you close this page: you are not signed in)",
        _ => "My words (kept on your account, in every app)",
    };
    label(ui, title, "Words you added with Add to dictionary. They are never marked.");
    if view.kept == WordsKept::Loading || view.busy {
        // An answer does not redraw the window by itself: look again soon.
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
    }
    if view.kept == WordsKept::Loading {
        note(ui, "Reading your words\u{2026}");
        return acts;
    }
    let failure = |ui: &mut Ui, acts: &mut Vec<SpellingAct>| {
        if let Some(e) = view.error {
            ui.add(super::copyable(RichText::new(e).size(text::NOTE).color(look.dim)));
        }
        if view.can_retry {
            let r = ui.add(secondary_button(look, "Try again"));
            target("spell:retry", &r);
            if r.clicked() {
                acts.push(SpellingAct::TryAgain);
            }
        }
        if view.damaged {
            note(
                ui,
                "You can start with an empty dictionary. The damaged file is kept on the server, next to the new one, so its words may still be saved from it.",
            );
            let r = ui.add(secondary_button(look, "Start a new dictionary"));
            target("spell:start-new", &r);
            if r.clicked() {
                acts.push(SpellingAct::StartNew);
            }
        }
    };
    if view.kept == WordsKept::Unread {
        note(ui, "Your words could not be read, so they can't be shown or changed now. Nothing in your dictionary was changed.");
        failure(ui, &mut acts);
        return acts;
    }
    ui.horizontal(|ui| {
        let r = ui.add(field(&mut form.new_word).desired_width(ui.available_width() - 120.0).hint_text("Add a word"));
        target("spell:new", &r);
        let b = ui.add(secondary_button(look, "Add"));
        target("spell:add", &b);
        let go = b.clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        if go && !form.new_word.trim().is_empty() {
            acts.push(SpellingAct::Add(std::mem::take(&mut form.new_word)));
            form.removed = None;
        }
    });
    if view.words.len() > FIND_FROM {
        let r = ui.add(field(&mut form.find).desired_width(ui.available_width() - 120.0).hint_text("Find a word"));
        target("spell:find", &r);
    } else {
        form.find.clear();
    }
    if let Some(w) = form.removed.clone() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Removed \u{201c}{w}\u{201d}.")).size(text::BODY).color(look.text));
            let r = ui.add_enabled(!view.busy, text_button(look, "Undo"));
            target("spell:undo", &r);
            if r.clicked() {
                acts.push(SpellingAct::Undo);
                form.removed = None;
            }
        });
    }
    let plain = |w: &str| w.to_lowercase().replace('\u{2019}', "'");
    let needle = plain(form.find.trim());
    let shown: Vec<&String> = view.words.iter().filter(|w| plain(w).contains(&needle)).collect();
    if shown.is_empty() {
        note(ui, if view.words.is_empty() { "No words yet." } else { "None of your words match." });
    }
    // Its full height also where the pane around it scrolls (egui would give it what is left there: two rows).
    // Only the rows in view are drawn: a dictionary may hold thousands of words.
    let area =
        egui::ScrollArea::vertical().id_salt("spell_words").max_height(LIST_HEIGHT).min_scrolled_height(LIST_HEIGHT).auto_shrink([false, true]);
    area.show_rows(ui, size::BUTTON_HEIGHT, shown.len(), |ui, rows| {
        for w in &shown[rows] {
            ui.allocate_ui_with_layout(vec2(ui.available_width(), size::BUTTON_HEIGHT), Layout::left_to_right(Align::Center), |ui| {
                ui.label(RichText::new(w.as_str()).size(text::BODY));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let r = ui.add(secondary_button(look, "Remove"));
                    target(&format!("spell:remove:{w}"), &r);
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Remove {w}")));
                    if r.clicked() {
                        form.removed = Some((*w).clone());
                        acts.push(SpellingAct::Remove((*w).clone()));
                    }
                });
            });
        }
    });
    // Below the words: it comes and goes by itself, and must not move what somebody is about to click.
    failure(ui, &mut acts);
    gap(ui);
    label(ui, "Import words", "Paste words, one per line (or separated by commas), and press Import.");
    let r = ui.add(egui::TextEdit::multiline(&mut form.import).desired_rows(3).desired_width(f32::INFINITY).hint_text("kanban\nstarbase"));
    target("spell:import-text", &r);
    let b = ui.add(secondary_button(look, "Import"));
    target("spell:import", &b);
    if b.clicked() && !form.import.trim().is_empty() {
        acts.push(SpellingAct::Import(std::mem::take(&mut form.import)));
        form.removed = None;
    }
    if view.kept == WordsKept::Account {
        old_words(ui, parts, form, view.old, &mut acts);
    }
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
