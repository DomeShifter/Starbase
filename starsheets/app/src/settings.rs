//! File › Settings, after Google Sheets' "Settings for this spreadsheet": the locale (how typed
//! dates are read, e.g. 05/08/2026 as 5 August in the UK), the default date, time and number
//! formats new entries get, and how numbers are written (1,234.56 or 1.234,56). They follow the
//! account (card 142 slice 7a; James: for NEW sheets only, [`Follow`]), and are handed to GridCraft's input reader and number display (patches 0026, 0033).
//! The Style tab holds look-and-feel choices (to-do 3 row 6): for now the toolbar background.

use gridcraft_engine::core::Value;
use gridcraft_ui_egui::SheetApp;
use serde::{Deserialize, Serialize};

use crate::house;
use starbase_design::settings_catalogue::{App, Apply, Body, SECTIONS, Setting, Val, Where, first_section, with_state};
use starbase_design::ui::{FrameCfg, settings_frame};

/// Asks for the Settings window (File › Settings), through egui's memory.
pub const REQUEST: &str = "starsheets_settings";

/// This app's own tab in the shared Settings window (card 130), after the account's tabs.
pub const APP_TAB: &str = "This spreadsheet";

/// How numbers are written: label, decimal mark, thousands separator.
const SEPARATORS: &[(&str, char, char)] = &[("1,234.56", '.', ','), ("1.234,56", ',', '.'), ("1 234,56", ',', '\u{202f}'), ("1'234.56", '.', '\'')];

/// Each locale's way of writing numbers (an index into SEPARATORS), in LOCALES order.
const LOCALE_SEPARATORS: &[usize] = &[0, 0, 0, 0, 0, 1, 1, 2, 1, 1, 1, 0];

/// A locale: name, day first?, date, time and date-time formats.
const LOCALES: &[(&str, bool, &str, &str, &str)] = &[
    ("English (United Kingdom)", true, "dd/mm/yyyy", "hh:mm:ss", "dd/mm/yyyy hh:mm:ss"),
    ("English (United States)", false, "m/d/yyyy", "h:mm:ss AM/PM", "m/d/yyyy h:mm:ss"),
    ("English (Ireland)", true, "dd/mm/yyyy", "hh:mm:ss", "dd/mm/yyyy hh:mm:ss"),
    ("English (Australia)", true, "d/mm/yyyy", "h:mm:ss AM/PM", "d/mm/yyyy h:mm:ss"),
    ("English (Canada)", false, "yyyy-mm-dd", "h:mm:ss AM/PM", "yyyy-mm-dd h:mm:ss"),
    ("Deutsch (Deutschland)", true, "dd.mm.yyyy", "hh:mm:ss", "dd.mm.yyyy hh:mm:ss"),
    ("Español (España)", true, "d/m/yyyy", "hh:mm:ss", "d/m/yyyy hh:mm:ss"),
    ("Français (France)", true, "dd/mm/yyyy", "hh:mm:ss", "dd/mm/yyyy hh:mm:ss"),
    ("Italiano (Italia)", true, "dd/mm/yyyy", "hh:mm:ss", "dd/mm/yyyy hh:mm:ss"),
    ("Nederlands (Nederland)", true, "d-m-yyyy", "hh:mm:ss", "d-m-yyyy hh:mm:ss"),
    ("Português (Brasil)", true, "dd/mm/yyyy", "hh:mm:ss", "dd/mm/yyyy hh:mm:ss"),
    ("日本語 (日本)", false, "yyyy/mm/dd", "hh:mm:ss", "yyyy/mm/dd hh:mm:ss"),
];

const DATE_FORMATS: &[&str] = &[
    "dd/mm/yyyy",
    "d/m/yyyy",
    "dd-mm-yyyy",
    "dd.mm.yyyy",
    "m/d/yyyy",
    "mm/dd/yyyy",
    "yyyy-mm-dd",
    "d mmm yyyy",
    "d mmmm yyyy",
    "dd-mmm-yyyy",
    "dddd, d mmmm yyyy",
];
const TIME_FORMATS: &[&str] = &["hh:mm:ss", "hh:mm", "h:mm:ss AM/PM", "h:mm AM/PM"];
/// Default number formats ("" = Automatic, as typed).
const NUMBER_FORMATS: &[(&str, &str)] = &[("Automatic", ""), ("1,000.12", "#,##0.00"), ("1000.12", "0.00"), ("1,000", "#,##0"), ("1000", "0")];
/// The example shown for each choice: 26 September 2008, 15:59:00 (Google's sample).
const SAMPLE: f64 = 39_717.665_972_222_2;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Prefs {
    pub locale: usize,
    pub date: String,
    pub time: String,
    pub number: String,
    /// How numbers are written (an index into SEPARATORS).
    #[serde(default)]
    pub separators: usize,
    /// Style: the toolbar background (None = Google's pale blue), 0xRRGGBB.
    #[serde(default)]
    pub toolbar: Option<u32>,
}

impl Default for Prefs {
    fn default() -> Prefs {
        let (_, _, date, time, _) = LOCALES[0];
        Prefs { locale: 0, date: date.into(), time: time.into(), number: String::new(), separators: 0, toolbar: None }
    }
}

impl Prefs {
    /// The formats a spreadsheet opens with: the account's once it answers (card 142 slice 7a),
    /// else this browser's.
    pub fn load() -> Prefs {
        #[cfg(target_arch = "wasm32")]
        if let Some(t) = starbase_design::settings_view::formats_text() {
            return Prefs::from_json(&t);
        }
        Prefs::default()
    }

    /// Stored words back to a choice (anything unreadable = the defaults, as before). A locale or
    /// number style past the lists (an old or hand-edited value) is the default one, never the
    /// last entry: the account's value may come from anywhere (card 142 slice 7a review).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn from_json(t: &str) -> Prefs {
        let mut p: Prefs = serde_json::from_str(t).unwrap_or_default();
        if p.locale >= LOCALES.len() {
            p.locale = 0;
        }
        if p.separators >= SEPARATORS.len() {
            p.separators = 0;
        }
        p
    }

    /// The account's formats once the engine answers (`None` = not answered); `account` = what
    /// `settings_view::formats_read` gave (`Some(None)` = never chosen or reset: the defaults).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn from_account(account: Option<Option<String>>) -> Option<Prefs> {
        account.map(|t| t.as_deref().map(Prefs::from_json).unwrap_or_default())
    }

    /// To the account when it answers, else this browser (card 142 slice 7a).
    fn save(&self) {
        #[cfg(target_arch = "wasm32")]
        if let Ok(t) = serde_json::to_string(self) {
            starbase_design::settings_view::formats_save(&t);
        }
    }

    /// Hands the locale to GridCraft's input reader and number display.
    pub fn apply(&self, app: &mut SheetApp) {
        let (_, day_first, ..) = LOCALES.get(self.locale).copied().unwrap_or(LOCALES[0]);
        let (_, decimal, group) = SEPARATORS.get(self.separators).copied().unwrap_or(SEPARATORS[0]);
        // Through the sync crate, which remembers it: live editing sends it with each change.
        starsheets_sync::InputLocale {
            day_first,
            date: self.date.clone(),
            time: self.time.clone(),
            number: (!self.number.is_empty()).then(|| self.number.clone()),
            decimal: Some(decimal),
            group: Some(group),
        }
        .apply();
        let _ = app;
        self.apply_style();
        DEFAULTS.with(|d| *d.borrow_mut() = (self.date.clone(), self.time.clone()));
        FOLLOW.with(|f| f.borrow_mut().applied = Some(self.clone()));
    }
}

/// Card 142 slice 7a: when the account's formats are taken. James (10 Dec): they apply to NEW
/// sheets only, so the formats in use change only while no spreadsheet is open (Drive shows,
/// ready for the next one) or once, when the account first answers as the page opens; a
/// spreadsheet already open keeps the formats it opened with (another computer's choice, Reset
/// and Undo reach it at its next opening). Its own Settings Save applies at once, as before.
#[derive(Default)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub struct Follow {
    /// The formats in use (set by [`Prefs::apply`]).
    applied: Option<Prefs>,
    /// The account has answered on this page already.
    answered: bool,
}

impl Follow {
    /// The formats to apply now, if any: `account` = `settings_view::formats_read()`,
    /// `between_sheets` = no spreadsheet is open (Drive shows).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn next(&mut self, account: Option<Option<String>>, between_sheets: bool) -> Option<Prefs> {
        let p = Prefs::from_account(account)?;
        if self.answered && !between_sheets {
            return None;
        }
        self.answered = true;
        (self.applied.as_ref() != Some(&p)).then_some(p)
    }
}

/// Takes the account's formats when [`Follow::next`] says so. Once a frame.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn follow_account(app: &mut SheetApp, between_sheets: bool) {
    #[cfg(target_arch = "wasm32")]
    if let Some(p) = FOLLOW.with(|f| f.borrow_mut().next(starbase_design::settings_view::formats_read(), between_sheets)) {
        p.apply(app);
    }
    let _ = (app, between_sheets);
}

impl Prefs {
    /// Hands the Style choices to the app's drawing (also while the window is open: live preview).
    pub fn apply_style(&self) {
        crate::theme::set_toolbar(self.toolbar.map(rgb));
    }
}

fn rgb(c: u32) -> egui::Color32 {
    egui::Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

thread_local! {
    static FOLLOW: std::cell::RefCell<Follow> = std::cell::RefCell::default();
    /// The default date and time formats, for Format › Number › Date / Time / Date time.
    static DEFAULTS: std::cell::RefCell<(String, String)> = std::cell::RefCell::new(("dd/mm/yyyy".into(), "hh:mm:ss".into()));
}

/// The formats this spreadsheet uses, for the test hook (card 142 slice 7a).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn test_state() -> serde_json::Value {
    let (date, time, _) = default_codes();
    let l = starsheets_sync::InputLocale::current();
    serde_json::json!({"date": date, "time": time, "dayFirst": l.day_first, "decimal": l.decimal})
}

/// The default date, time and date-time format codes (Format › Number uses them).
pub fn default_codes() -> (String, String, String) {
    DEFAULTS.with(|d| {
        let (date, time) = d.borrow().clone();
        let dt = format!("{date} {time}");
        (date, time, dt)
    })
}

fn sample(code: &str) -> String {
    if code.is_empty() {
        return "1000.12".into();
    }
    let v = Value::number(if code.contains('#') || code.starts_with('0') { 1000.12 } else { SAMPLE });
    gridcraft_engine::numfmt::text_function(&v, code, gridcraft_engine::core::date::DateSystem::default()).unwrap_or_else(|_| code.to_string())
}

/// The section the Spelling choices sit in until card 397 slice 2 moves it into the catalogue.
const SPELLING: (&str, &str) = ("spelling", "Spelling");

/// Whether the person is the server's owner (the desktop program has no account).
fn is_owner() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        crate::account::me().is_some_and(|m| m.owner)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

fn program() -> Where {
    // The tests stand in for the browser (the account part is simulated).
    if cfg!(any(target_arch = "wasm32", test)) { Where::Web } else { Where::Desktop }
}

/// GridCraft's input locale is one for the whole program: tests that set it take turns.
#[cfg(test)]
pub(crate) static INPUT_LOCALE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A turn at the program-wide input locale; the default formats come back when it is dropped, even
/// when the test fails (card 397 review of slice 1b).
#[cfg(test)]
pub(crate) struct LocaleTurn(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);

#[cfg(test)]
impl LocaleTurn {
    pub(crate) fn take() -> LocaleTurn {
        LocaleTurn(INPUT_LOCALE.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

#[cfg(test)]
impl Drop for LocaleTurn {
    fn drop(&mut self) {
        Prefs::default().apply(&mut SheetApp::new(gridcraft_engine::Session::new(), gridcraft_ui_egui::Services::default()));
    }
}

/// The owner's Backups window ended on its own Save or Close. That is not this window's Save or
/// Cancel, so Sheets' waiting choices stay: the Sheets part is handed its window back.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn backups_closed(ctx: &egui::Context) {
    match after_backups(with_state(ctx, |s| s.pending_ids())) {
        AfterBackups::HandBack => starbase_design::ui::request_settings_tab(ctx, APP_TAB),
        // Nothing of Sheets waits: the draft parked behind Backups is dropped, so a later hand-back
        // never reuses its old base (card 397 slice 1b review, carried to 1c).
        AfterBackups::DropDraft => ctx.data_mut(|m| {
            m.insert_temp(egui::Id::unique(DROP_PARKED), true);
        }),
    }
}

/// What Sheets' part does when the owner's Backups window ends.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AfterBackups {
    /// A Sheets choice waits for Save: Sheets gets its window back, the choices kept.
    HandBack,
    /// None waits: the parked draft is dropped.
    DropDraft,
}

/// The one rule for [`backups_closed`], from the ids of the choices waiting for Save.
pub(crate) fn after_backups(waiting: Vec<&'static str>) -> AfterBackups {
    if waiting.iter().any(|id| id.starts_with("sheets.")) { AfterBackups::HandBack } else { AfterBackups::DropDraft }
}

/// Set when Backups closed with nothing of Sheets waiting: the parked draft goes.
pub(crate) const DROP_PARKED: &str = "sheets-drop-parked-draft";

#[derive(Default)]
pub struct SettingsWindow {
    draft: Option<Prefs>,
    /// What the window opened with: a choice is "waiting for Save" while the draft differs.
    base: Prefs,
    /// The window is on another part's section (Appearance, Folders...): the draft waits here.
    away: bool,
    /// The Cancel count this part last acted on ([`starbase_design::settings_catalogue::SettingsState`]).
    seen: u64,
    /// The Save count this part last acted on.
    seen_saves: u64,
    /// Spelling tab: the word being added and the pasted words to import.
    new_word: String,
    import: String,
    /// The desktop program's "Check for updates" while the window is open (docs/privacy.md).
    #[cfg(not(target_arch = "wasm32"))]
    updates: bool,
}

impl SettingsWindow {
    /// Whether a draft waits behind another part's section (for the tests).
    #[cfg(test)]
    pub(crate) fn has_parked_draft(&self) -> bool {
        self.draft.is_some() && self.away
    }

    pub fn ui(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        let handed = starbase_design::ui::take_settings_request(ctx, &[APP_TAB]).is_some();
        let asked = ctx.data_mut(|m| m.remove_temp::<bool>(egui::Id::unique(REQUEST))).is_some();
        let (owner, on) = (is_owner(), program());
        let drop_parked = ctx.data_mut(|m| m.remove_temp::<bool>(egui::Id::unique(DROP_PARKED))).is_some();
        if drop_parked && !asked && self.away {
            self.draft = None;
            self.away = false;
            Prefs::load().apply_style();
        }
        if asked || (handed && self.draft.is_none()) {
            // A fresh window. (Handed back from another section with choices waiting: they stay.)
            let base = Prefs::load();
            self.draft = Some(base.clone());
            self.base = base;
            (self.seen, self.seen_saves) = with_state(ctx, |s| {
                s.open();
                (s.cancel_count(), s.save_count())
            });
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.updates = starbase_connect::update_check_on();
            }
        } else if handed {
            let first = first_section(App::Sheets, owner, on);
            with_state(ctx, |s| first.into_iter().for_each(|f| s.select(f)));
        }
        if asked || handed {
            self.away = false;
        }
        if self.draft.is_none() {
            return;
        }
        // The other part's Cancel (or its X) or Save reaches a parked draft through the shared state.
        let mut seen = self.seen;
        let (cancelled, saved, saves) =
            with_state(ctx, |s| (s.cancelled_since(&mut seen), s.take_saved(|id| id.starts_with("sheets.")), s.save_count()));
        self.seen = seen;
        // The other part's Save with nothing of ours waiting still ends the visit: the parked draft
        // (and the base it was compared with) must not come back with the next hand-over.
        let account_saved = self.away && saves != self.seen_saves;
        self.seen_saves = saves;
        if cancelled || !saved.is_empty() || account_saved {
            self.away = false;
            if let (Some(p), false, false) = (self.draft.take(), cancelled, saved.is_empty()) {
                p.save();
                p.apply(app);
            } else {
                Prefs::load().apply_style();
            }
            return;
        }
        if self.away {
            return;
        }
        let Some(d) = self.draft.as_mut() else { return };
        let (new_word, import) = (&mut self.new_word, &mut self.import);
        #[cfg(not(target_arch = "wasm32"))]
        let updates = &mut self.updates;
        #[cfg(not(target_arch = "wasm32"))]
        let mut check_now = false;
        crate::input::note_modal(ctx);
        let look = crate::theme::look();
        let (pending, unsaved, section, mut search) = with_state(ctx, |s| (s.pending_ids(), s.unsaved(), s.section, s.search.clone()));
        let current = section.or_else(|| first_section(App::Sheets, owner, on)).unwrap_or("sheets.formats");
        let cfg = FrameCfg { here: App::Sheets, owner, on, extras: &[SPELLING], pending: &pending };
        let out = settings_frame(ctx, look, &cfg, current, &mut search, unsaved, |ui, e| {
            house::form_style(ui);
            let room = ui.available_height();
            let area = egui::ScrollArea::vertical().id_salt("settings-section").max_height(room).auto_shrink([false, true]);
            let shown = starbase_design::ui::dialog_scroll(ui, area, |ui| match SECTIONS.iter().find(|s| s.id == e.id) {
                Some(sec) if sec.body == Body::Rows => {
                    let ctx = ui.ctx().clone();
                    let rows = starbase_design::ui::section_rows(ui, look, sec, owner, on, |ui, s| {
                        row_control(ui, look, app, d, s);
                        #[cfg(not(target_arch = "wasm32"))]
                        match s.id {
                            "sheets.updates.on" => {
                                starbase_design::ui::switch(ui, look, updates, "Check for updates when Starbase starts switch");
                            }
                            "sheets.updates.now" => check_now = ui.add(house::secondary("Check for updates now")).clicked(),
                            _ => {}
                        }
                    });
                    for (id, r) in rows {
                        house::target(&ctx, &format!("settings:row:{id}"), r);
                    }
                }
                _ if e.id == "spelling" => spelling_tab(ui, new_word, import),
                _ => {}
            });
            house::target(ui.ctx(), "settings:scroll", shown.inner_rect);
        });
        for (name, r) in &out.targets {
            house::target(ctx, name, *r);
            // The old tab names still work (the browser scripts click them).
            if let Some(id) = name.strip_prefix("settings:section:") {
                let tab = match SECTIONS.iter().find(|s| s.id == id).map(|s| s.body) {
                    Some(Body::Old(label)) => Some(label),
                    _ if id == "sheets.formats" => Some(APP_TAB),
                    _ => None,
                };
                if let Some(t) = tab {
                    house::target(ctx, &format!("settings:tab:{t}"), *r);
                }
            }
        }
        // What waits for Save: one entry per group of choices that differs from what the window opened with.
        let formats = (d.locale, &d.date, &d.time, &d.number, d.separators)
            != (self.base.locale, &self.base.date, &self.base.time, &self.base.number, self.base.separators);
        let toolbar = d.toolbar != self.base.toolbar;
        let mut done = None;
        let mut handover = None;
        if let Some(id) = out.picked {
            search.clear();
            match SECTIONS.iter().find(|s| s.id == id).map(|s| s.body) {
                Some(Body::Old(label)) => handover = Some(label),
                _ => with_state(ctx, |s| s.select(id)),
            }
        }
        if out.act.save {
            done = Some(true);
        } else if out.act.cancel || out.act.close {
            done = Some(false);
        }
        self.seen = with_state(ctx, |s| {
            s.search = search;
            for (id, changed) in [("sheets.formats.locale", formats), ("sheets.toolbar.colour", toolbar)] {
                if changed {
                    s.choose(id, Apply::Save, Val::Text("changed".into()));
                } else {
                    s.forget(id);
                }
            }
            match done {
                Some(true) => {
                    s.save();
                    s.take_saved(|id| id.starts_with("sheets."));
                }
                // The X counts as Cancel (card 397 review of slice 1a).
                Some(false) => s.cancel(),
                None => {}
            }
            if done.is_some() { s.cancel_count() } else { self.seen }
        });
        self.seen_saves = with_state(ctx, |s| s.save_count());
        if let Some(label) = handover {
            // Another section: the account's part shows its window on it; the draft waits here.
            self.away = true;
            starbase_design::ui::request_settings_tab(ctx, label);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if check_now {
            app.check_for_updates();
        }
        // Style choices show straight away, before Save (house rule: live preview).
        if let Some(d) = &self.draft {
            d.apply_style();
        }
        match done {
            Some(true) => {
                if let Some(p) = self.draft.take() {
                    p.save();
                    p.apply(app);
                }
                #[cfg(not(target_arch = "wasm32"))]
                if self.updates != starbase_connect::update_check_on() {
                    match starbase_connect::set_update_check(self.updates) {
                        // Turned on: look now, as the next start would.
                        Ok(()) if self.updates => app.start_update_check(),
                        Ok(()) => {}
                        Err(e) => app.message = Some(("Settings".into(), e)),
                    }
                }
            }
            Some(false) => {
                self.draft = None;
                // Back to what was saved.
                Prefs::load().apply_style();
            }
            None => {}
        }
    }
}

/// The Spelling tab: on/off, UK or US English and the account's own words. Changes apply
/// straight away (the words are kept on the server as you add them), so Cancel doesn't undo them.
fn spelling_tab(ui: &mut egui::Ui, new_word: &mut String, import: &mut String) {
    use crate::spelling;
    spelling::request_words();
    let ctx = ui.ctx().clone();
    house::note(ui, "Misspelt words are underlined while you type in a cell. These choices apply straight away.");
    house::gap(ui);
    let (mut p, words, source, error) = spelling::with(|s| (s.prefs, s.words.clone(), s.source, s.error.clone()));
    let r = house::checkbox(ui, &mut p.on, "Check spelling while typing");
    house::target(&ctx, "spell:on", r.rect);
    // Grammar (Docs): blue underlines from the server's checker, while spelling is on.
    let r = ui.add_enabled_ui(p.on, |ui| house::checkbox(ui, &mut p.grammar, "Grammar check (Docs)")).inner;
    house::target(&ctx, "spell:grammar", r.rect);
    house::gap(ui);
    house::label(
        ui,
        "Language for new documents",
        "British English is the default. A document in Docs keeps its own language; this is the one new documents start with. Words with a capital letter (names) are never marked in cells.",
    );
    let mut k = usize::from(p.lang == starbase_spell::Language::EnUs);
    house::select(ui, "spell_lang", ui.available_width(), &mut k, &["British English (UK)", "American English (US)"], &[]);
    p.lang = if k == 1 { starbase_spell::Language::EnUs } else { starbase_spell::Language::EnGb };
    if p != spelling::with(|s| s.prefs) {
        spelling::set_prefs(p);
    }
    house::gap(ui);
    let kept = match source {
        spelling::Source::Local => "My words (kept in this browser: you are not signed in)",
        _ => "My words (kept on your account, in every app)",
    };
    house::label(ui, kept, "Words you added with Add to dictionary. They are never marked.");
    if let Some(e) = error {
        house::note(ui, &e);
    }
    ui.horizontal(|ui| {
        let r = ui.add(house::field(new_word, house::BODY).desired_width(ui.available_width() - 120.0).hint_text("Add a word"));
        house::target(&ctx, "spell:new", r.rect);
        let b = ui.add(house::secondary("Add"));
        house::target(&ctx, "spell:add", b.rect);
        let go = b.clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        if go && !new_word.trim().is_empty() {
            spelling::add_word(new_word);
            new_word.clear();
        }
    });
    let mut gone = None;
    egui::ScrollArea::vertical().id_salt("spell_words").max_height(150.0).auto_shrink([false, true]).show(ui, |ui| {
        if words.is_empty() {
            house::note(ui, "No words yet.");
        }
        for w in &words {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(w).size(house::BODY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = ui.add(house::secondary("Remove"));
                    house::target(&ctx, &format!("spell:remove:{w}"), r.rect);
                    if r.clicked() {
                        gone = Some(w.clone());
                    }
                });
            });
        }
    });
    if let Some(w) = gone {
        spelling::remove_word(&w);
    }
    house::gap(ui);
    house::label(ui, "Import words", "Paste words, one per line (or separated by commas), and press Import.");
    let r = ui.add(egui::TextEdit::multiline(import).desired_rows(3).desired_width(f32::INFINITY).hint_text("kanban\nstarbase"));
    house::target(&ctx, "spell:import-text", r.rect);
    let b = ui.add(house::secondary("Import"));
    house::target(&ctx, "spell:import", b.rect);
    if b.clicked() {
        spelling::import_text(import);
        import.clear();
    }
}

/// The control of one catalogue setting (card 397 slice 1c): the window draws the label and the
/// sentence from the data (`ui::section_rows`); this reads and writes the value. A setting with no
/// arm here draws nothing (the test `s397c_each_section_shows_one_row_per_setting` looks at each
/// row's height).
fn row_control(ui: &mut egui::Ui, look: &starbase_design::ui::Look, app: &mut SheetApp, d: &mut Prefs, s: &Setting) {
    let ctx = ui.ctx().clone();
    let name = format!("{} switch", s.label);
    // A tick box over an "off" switch: shown on while the stored value is not off.
    let tick_off = |ui: &mut egui::Ui, target: &str, off: bool, set: &mut dyn FnMut(bool)| {
        let mut on = !off;
        let r = starbase_design::ui::switch(ui, look, &mut on, &name);
        house::target(&ctx, target, r.rect);
        if on == off {
            set(!on);
        }
    };
    match s.id {
        "sheets.suggest.smartfill" => tick_off(ui, "settings:smartfill", crate::smartfill::off(), &mut |v| crate::smartfill::set_off(v)),
        "sheets.suggest.value" => {
            tick_off(ui, "settings:valuecomplete", crate::smartfill::value_off(), &mut |v| crate::smartfill::set_value_off(app, v))
        }
        "sheets.suggest.formula" => {
            tick_off(ui, "settings:formulasuggest", crate::smartfill::formula_off(), &mut |v| crate::smartfill::set_formula_off(app, v))
        }
        "sheets.formats.locale" => {
            let before = d.locale;
            let locales: Vec<&str> = LOCALES.iter().map(|l| l.0).collect();
            house::select(ui, "set_locale", ui.available_width(), &mut d.locale, &locales, &[]);
            if d.locale != before {
                let (_, _, date, time, _) = LOCALES[d.locale];
                d.date = date.into();
                d.time = time.into();
                d.separators = LOCALE_SEPARATORS.get(d.locale).copied().unwrap_or(0);
            }
        }
        "sheets.formats.date" => format_pick(ui, "set_date", DATE_FORMATS, &mut d.date, &sample),
        "sheets.formats.time" => format_pick(ui, "set_time", TIME_FORMATS, &mut d.time, &sample),
        "sheets.formats.number" => {
            let codes: Vec<&str> = NUMBER_FORMATS.iter().map(|(_, c)| *c).collect();
            format_pick(ui, "set_number", &codes, &mut d.number, &|c: &str| {
                NUMBER_FORMATS.iter().find(|(_, x)| *x == c).map_or("Automatic", |(l, _)| l).to_string()
            });
        }
        "sheets.formats.separators" => {
            let labels: Vec<&str> = SEPARATORS.iter().map(|x| x.0).collect();
            house::select(ui, "set_separators", ui.available_width(), &mut d.separators, &labels, &[]);
        }
        "sheets.toolbar.colour" => toolbar_colour(ui, d),
        _ => {}
    }
}

/// A drop-down of format codes, each shown as the sample date, time or number in that format.
fn format_pick(ui: &mut egui::Ui, id: &str, codes: &[&str], now: &mut String, shown: &dyn Fn(&str) -> String) {
    let labels: Vec<String> = codes.iter().map(|c| shown(c)).collect();
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let mut k = codes.iter().position(|c| *c == now.as_str()).unwrap_or(0);
    if house::select(ui, id, ui.available_width(), &mut k, &refs, &[]) {
        *now = codes[k].to_string();
    }
}

/// The toolbar background: the colour box with its palette.
fn toolbar_colour(ui: &mut egui::Ui, d: &mut Prefs) {
    let now = d.toolbar.map(rgb).unwrap_or(crate::theme::TOOLBAR);
    let shown = match d.toolbar {
        Some(_) => house::hex(now),
        None => "Default (pale blue)".to_string(),
    };
    let field = egui::Button::new(egui::RichText::new(format!("      {shown}")).size(house::BODY).color(crate::theme::text()))
        .right_text(egui::RichText::new("▾").size(house::BODY).color(crate::theme::text_dim()))
        .fill(egui::Color32::WHITE)
        .stroke(egui::Stroke::new(1.0, crate::theme::edge()))
        .corner_radius(egui::CornerRadius::same(house::FIELD_RADIUS))
        .min_size(egui::vec2(240.0, house::FIELD_HEIGHT));
    let r = ui.add(field);
    let swatch = egui::Rect::from_center_size(r.rect.left_center() + egui::vec2(house::M + 9.0, 0.0), egui::vec2(18.0, 18.0));
    ui.painter().rect_filled(swatch, 4, now);
    ui.painter().rect_stroke(swatch, 4, egui::Stroke::new(1.0, crate::theme::divider()), egui::StrokeKind::Inside);
    egui::Popup::menu(&r).id(egui::Id::unique("set_toolbar_colour")).show(|ui| match crate::colourpicker::palette(ui, d.toolbar, false, false) {
        Some(crate::colourpicker::Choice::Colour(c)) => d.toolbar = Some(c),
        Some(crate::colourpicker::Choice::Reset) => d.toolbar = None,
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use gridcraft_engine::core::date::DateSystem;
    use gridcraft_engine::core::parse::{parse_input, set_input_locale};

    use super::INPUT_LOCALE;

    #[test]
    fn a_day_first_locale_reads_dates_day_first() {
        let _turn = INPUT_LOCALE.lock().unwrap_or_else(|e| e.into_inner());
        set_input_locale(true, Some("dd/mm/yyyy"), Some("hh:mm:ss"), Some("dd/mm/yyyy hh:mm:ss"), None);
        let p = parse_input("05/08/1930", DateSystem::default());
        // 5 August 1930 is serial 11175 (8 May would be 11086).
        assert_eq!(p.value.as_f64(), Some(11_175.0));
        assert_eq!(p.format, Some("dd/mm/yyyy"));
        let t = parse_input("15:59", DateSystem::default());
        assert_eq!(t.format, Some("hh:mm:ss"));
        set_input_locale(false, None, None, None, None);
        assert_eq!(parse_input("05/08/1930", DateSystem::default()).value.as_f64(), Some(11_086.0));
    }

    #[test]
    fn a_decimal_comma_reads_and_shows_numbers_the_local_way() {
        use gridcraft_engine::core::parse::{localize_number_text, set_number_separators};
        set_number_separators(',', '.');
        assert_eq!(parse_input("1.234,5", DateSystem::default()).value.as_f64(), Some(1234.5));
        assert_eq!(parse_input("2,25", DateSystem::default()).value.as_f64(), Some(2.25));
        assert_eq!(parse_input("1,5E+20", DateSystem::default()).value.as_f64(), Some(1.5e20));
        assert_eq!(localize_number_text("1,234.50"), "1.234,50");
        set_number_separators('.', ',');
        assert_eq!(localize_number_text("1,234.50"), "1,234.50");
    }

    /// Card 142 slice 7a: the defaults the account means by "never chosen" are exactly what this
    /// app writes for its defaults, so a browser holding them is never asked about them.
    #[test]
    fn s7a_the_account_default_is_this_apps_default() {
        use super::Prefs;
        let mine = serde_json::to_value(Prefs::default()).unwrap();
        assert_eq!(mine, starbase_design::settings_view::formats_default());
        assert_eq!(starbase_design::settings::check("sheets.formats", &mine), Ok(()));
        let us = Prefs {
            locale: 1,
            date: "m/d/yyyy".into(),
            time: "h:mm:ss AM/PM".into(),
            number: "#,##0.00".into(),
            separators: 0,
            toolbar: Some(0x12_34_56),
        };
        let t = serde_json::to_string(&us).unwrap();
        assert_eq!(starbase_design::settings::check("sheets.formats", &serde_json::from_str(&t).unwrap()), Ok(()));
        assert!(Prefs::from_account(Some(Some(t))) == Some(us), "the account's words read back");
        assert!(Prefs::from_account(Some(None)) == Some(Prefs::default()), "never chosen or reset: the defaults");
        assert!(Prefs::from_account(None).is_none(), "not answered: keep what is in use");
    }

    /// Card 142 slice 7a (James, 10 Dec: new sheets only): a spreadsheet already open keeps the
    /// formats it opened with; the account's are taken when the page opens and while Drive shows.
    #[test]
    fn s7a_formats_change_only_between_sheets() {
        use super::{Follow, Prefs};
        let us = Prefs { locale: 1, date: "m/d/yyyy".into(), ..Prefs::default() };
        let de = Prefs { locale: 5, date: "dd.mm.yyyy".into(), separators: 1, ..Prefs::default() };
        let words = |p: &Prefs| Some(Some(serde_json::to_string(p).unwrap()));
        let mut f = Follow { applied: Some(Prefs::default()), answered: false };
        assert!(f.next(None, false).is_none(), "not answered: nothing changes");
        assert!(f.next(words(&us), false) == Some(us.clone()), "the first answer, as the sheet opens");
        f.applied = Some(us.clone());
        assert!(f.next(words(&de), false).is_none(), "another computer's choice: the open sheet keeps its formats");
        assert!(f.next(Some(None), false).is_none(), "a Reset elsewhere: the open sheet keeps its formats");
        assert!(f.next(words(&de), true) == Some(de.clone()), "back in Drive: the next sheet gets the account's");
        f.applied = Some(de.clone());
        assert!(f.next(words(&de), true).is_none(), "nothing new: nothing applied again");
        assert!(f.next(Some(None), true) == Some(Prefs::default()), "Reset reaches the next sheet");
    }

    /// Card 142 slice 7a review: the server keeps only indexes the app offers.
    #[test]
    fn s7a_the_server_limits_are_the_apps_lists() {
        use starbase_design::settings::{FORMATS_LOCALES, FORMATS_SEPARATORS};
        assert_eq!(super::LOCALES.len() as u64, FORMATS_LOCALES);
        assert_eq!(super::SEPARATORS.len() as u64, FORMATS_SEPARATORS);
        assert_eq!(super::LOCALE_SEPARATORS.len(), super::LOCALES.len());
    }

    /// Card 142 slice 7a review: a stored locale or number style past the lists (old or
    /// hand-edited) reads as the default, never the last entry.
    #[test]
    fn s7a_an_unknown_stored_index_is_the_default() {
        use super::Prefs;
        for (k, n) in [("locale", 12), ("locale", 63), ("separators", 4), ("separators", 63), ("separators", 1u64 << 40)] {
            let p = Prefs::from_json(&serde_json::json!({"locale": 0, "date": "dd/mm/yyyy", "time": "hh:mm:ss", "number": "", k: n}).to_string());
            assert_eq!((p.locale, p.separators), (0, 0), "{k} {n}");
        }
        let p = Prefs::from_json(r#"{"locale":11,"date":"d","time":"t","number":"","separators":3}"#);
        assert_eq!((p.locale, p.separators), (11, 3), "the last real entries are kept");
    }

    /// Card 142 slice 7a review: every locale and number style Settings offers, and unknown
    /// stored values, can be chosen and then typed into in a sheet ("1'234.56" crashed typing).
    #[test]
    fn s7a_every_format_choice_can_be_typed_into() {
        use super::{LOCALES, Prefs, SEPARATORS};
        use egui::vec2;
        use egui_kittest::Harness;
        use gridcraft_engine::Session;
        use gridcraft_engine::core::CellRef;
        use gridcraft_ui_egui::{Services, SheetApp};
        let mut stored: Vec<(usize, usize)> = (0..LOCALES.len()).flat_map(|l| (0..SEPARATORS.len()).map(move |s| (l, s))).collect();
        stored.extend([(12, 0), (63, 0), (0, 4), (0, 63)]);
        let _turn = INPUT_LOCALE.lock().unwrap_or_else(|e| e.into_inner());
        for (l, s) in stored {
            let p = Prefs::from_json(
                &serde_json::json!({"locale": l, "date": "dd/mm/yyyy", "time": "hh:mm:ss", "number": "", "separators": s}).to_string(),
            );
            let mut session = Session::new();
            session.new_workbook();
            session.execute("selection.set", serde_json::json!({"cell": "A1"})).unwrap();
            let mut app = SheetApp::new(session, Services::default());
            p.apply(&mut app);
            let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).with_accessibility_check(false).build_ui_state(
                |ui, app: &mut SheetApp| {
                    app.logic(ui.ctx());
                    app.ui(ui);
                },
                app,
            );
            h.run_steps(4);
            h.state_mut().begin_edit(Some(String::new()), false);
            h.run_steps(2);
            let decimal = SEPARATORS[p.separators].1;
            for ch in format!("1234{decimal}5").chars() {
                h.input_mut().events.push(egui::Event::Text(ch.to_string()));
                h.run_steps(1);
            }
            h.key_press(egui::Key::Enter);
            h.run_steps(4);
            let v = h.state().session.active().unwrap().wb.active().unwrap().value(CellRef::parse("A1").unwrap());
            assert_eq!(v.as_f64(), Some(1234.5), "stored locale {l}, separators {s}: {v:?}");
        }
        Prefs::default().apply_style();
        starsheets_sync::InputLocale { decimal: Some('.'), group: Some(','), ..Default::default() }.apply();
        set_input_locale(false, None, None, None, None);
    }

    /// Card 142: every number style in Settings can be typed into ("1'234.56" overflowed the
    /// stack on any number with a decimal point and crashed Sheets).
    #[test]
    fn every_number_style_reads_typed_numbers() {
        use gridcraft_engine::core::parse::set_number_separators;
        // The separators only (per thread): the day-first setting is program-wide, another test's.
        for &(label, decimal, group) in super::SEPARATORS {
            set_number_separators(decimal, group);
            let typed = format!("1234{decimal}5");
            assert_eq!(parse_input(&typed, DateSystem::default()).value.as_f64(), Some(1234.5), "{label}: {typed}");
            assert_eq!(parse_input("42", DateSystem::default()).value.as_f64(), Some(42.0), "{label}");
            assert_eq!(parse_input(label, DateSystem::default()).value.as_f64(), Some(1234.56), "{label}");
        }
        set_number_separators('.', ',');
    }
}
