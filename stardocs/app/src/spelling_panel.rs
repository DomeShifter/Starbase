//! Tools › Spelling and grammar (card 621): Docs' side of the panel in the design crate
//! (`starbase_design::ui::proof_panel`). WordCraft keeps the list of mistakes and changes the text; here is
//! which mistake is on the screen, when that may change, and what each press does.
//!
//! What is on the screen is what is changed: before anything is done the mistake is read again at the
//! cursor, and if it isn't what was drawn, nothing happens and the panel shows what is there now.
//! Answers that come in late (a dictionary, the grammar checker) change the count, never what is shown.

use serde_json::{Value, json};
use starbase_design::ui::{
    Look, PROOF_PANEL_ID, ProofAct, ProofFinding, ProofGap, ProofIcons, ProofPart, ProofState, ProofStop, ProofSuggestion, ProofView, proof_keys,
    proof_panel,
};
use wordcraft_doc::{Pos, StoryRef};
use wordcraft_engine::cmd::review::{Checked, Finding, Findings, Step, finding_at, ignored_count};
use wordcraft_engine::layout::para::host_spell::language_tag;
use wordcraft_engine::proof::ProofLang;
use wordcraft_ui_egui::{WordApp, language_display_name, proofing_heading, proofing_hint, suggestion_label};

use crate::dict::Dictionary;

pub const CANT_CHANGE: &str = "You can view this document but not change it";
pub const ONLY_COMMENT: &str = "You can comment on this document but not change it";
/// So long after the last key in the page the panel follows (seconds).
const PAUSE: f64 = 0.5;
/// Of each frame, so much goes to counting, and to looking for the next mistake (milliseconds).
const COUNT_MS: f64 = 6.0;
const STEP_MS: f64 = 40.0;
/// Suggestions asked for; the panel shows the first few.
const SUGGESTIONS: usize = 12;

/// How the grammar checker outside is doing (grammar.rs says so; the desktop app has none).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser's checker and the tests"))]
pub enum Grammar {
    /// There is none, or it is switched off: nothing waits for it.
    #[default]
    None,
    Answering,
    /// It can't be asked now: no connection, an error, signed out.
    Failing,
}

thread_local! {
    static GRAMMAR: std::cell::Cell<Grammar> = const { std::cell::Cell::new(Grammar::None) };
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser's checker and the tests"))]
pub fn set_grammar(g: Grammar) {
    GRAMMAR.with(|c| c.set(g));
}

/// The mistake on the screen.
struct Shown {
    key: u64,
    finding: Finding,
    suggestions: Vec<ProofSuggestion>,
}

/// What the document and the cursor were when the panel last looked.
#[derive(Clone, PartialEq)]
struct Stamp {
    rev: u64,
    anchor: Pos,
    focus: Pos,
}

impl Stamp {
    fn of(app: &WordApp) -> Stamp {
        let s = &app.session;
        Stamp { rev: s.rev(), anchor: s.sel.anchor.clone(), focus: s.sel.focus.clone() }
    }
}

/// A menu or a list is open. The page's right-click menu isn't one of egui's own.
fn menu_open(app: &WordApp, ctx: &egui::Context) -> bool {
    egui::Popup::is_any_open(ctx) || app.canvas.context_menu_open
}

/// Who had the keyboard when a search was found to need more than one frame.
struct Keyboard {
    focus: Option<egui::Id>,
    /// A window or an open menu over the document, or Print.
    window: bool,
}

impl Keyboard {
    fn held_now(app: &WordApp, ctx: &egui::Context) -> Keyboard {
        let window = app.dialog.is_some() || crate::shell::printing(app) || ctx.memory(|m| m.top_modal_layer().is_some()) || menu_open(app, ctx);
        Keyboard { focus: ctx.memory(|m| m.focused()), window }
    }

    /// Whether another box, window or menu has got it since: not the page, and nothing in the panel.
    fn went_elsewhere(&self, app: &WordApp, ctx: &egui::Context, st: &ProofState) -> bool {
        let now = Keyboard::held_now(app, ctx);
        let page = app.canvas.widget_id.map(|(id, _)| id);
        (now.window && !self.window) || now.focus.is_some_and(|id| now.focus != self.focus && Some(id) != page && !st.owns(id))
    }
}

/// A search for the next (true) or previous mistake.
struct Going {
    forward: bool,
    /// The document and the cursor when it was asked for.
    asked_at: Stamp,
    /// Set once it goes on into another frame.
    keyboard: Option<Keyboard>,
}

#[derive(Default)]
pub struct SpellingPanel {
    open: bool,
    st: ProofState,
    findings: Findings,
    shown: Option<Shown>,
    stamp: Option<Stamp>,
    going: Option<Going>,
    last_key: u64,
    document: u64,
    /// The document's last change, and when it was seen.
    edited: (u64, f64),
    /// One of Docs' windows is over the document, and whether the panel had the keyboard before it came.
    covered: bool,
    had_keyboard: bool,
    /// The longest count so far, in milliseconds, for the test hook.
    counting: f64,
    /// For the test hook: (open, width, pushed over the page).
    pub side: (bool, f32, bool),
}

/// Milliseconds, for keeping a frame short.
pub(crate) fn now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    return js_sys::Date::now();
    #[cfg(not(target_arch = "wasm32"))]
    {
        thread_local!(static START: std::time::Instant = std::time::Instant::now());
        START.with(|s| s.elapsed().as_secs_f64() * 1000.0)
    }
}

/// For a test of a search that takes long: it gets no further until it is let go.
#[cfg(test)]
pub fn hold_search(on: bool) {
    HELD.with(|c| c.set(on));
}

#[cfg(test)]
thread_local!(static HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

/// Goes on for `ms`, and always at least once.
pub(crate) fn budget(ms: f64) -> impl FnMut() -> bool {
    let (start, mut first) = (now_ms(), true);
    #[cfg(test)]
    let held = HELD.with(std::cell::Cell::get);
    #[cfg(not(test))]
    let held = false;
    move || !held && (std::mem::take(&mut first) || now_ms() - start < ms)
}

/// With no mistake left: `None` while something is still to come, else what was left out.
fn finished(c: &Checked, grammar: Grammar, has: &dyn Fn(ProofLang) -> Dictionary) -> Option<Option<ProofGap>> {
    let state: Vec<Dictionary> = c.langs.iter().map(|l| has(*l)).collect();
    let waits = c.grammar_waiting > 0;
    if !c.complete || state.contains(&Dictionary::Loading) || (waits && grammar == Grammar::Answering) {
        return None;
    }
    Some(if state.contains(&Dictionary::Failed) {
        Some(ProofGap::Dictionary)
    } else if state.contains(&Dictionary::None) {
        Some(ProofGap::Language)
    } else if waits && grammar == Grammar::Failing {
        Some(ProofGap::Grammar)
    } else {
        c.too_long.then_some(ProofGap::TooLong)
    })
}

/// Which part of the document the cursor's text is.
fn part(app: &WordApp) -> ProofPart {
    let s = &app.session;
    if s.sel.focus.story != StoryRef::Body {
        return ProofPart::Aside;
    }
    let text = |st: StoryRef| s.doc.para_paths(st).iter().any(|p| s.doc.para(st, p).is_some_and(|p| p.text.chars().any(char::is_alphanumeric)));
    if s.doc.shown_stories().into_iter().any(|st| st != StoryRef::Body && text(st)) { ProofPart::Main } else { ProofPart::Whole }
}

/// Says why something wasn't done, in the bar at the bottom: Docs has no status line.
pub fn say(ctx: &egui::Context, why: &str) {
    starbase_design::ui::message_bar::say(ctx, "spelling", why, None);
}

impl SpellingPanel {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Spelling and grammar was asked for (the menu, the button, F7): opens it, or goes to the next mistake.
    pub fn ask(&mut self, app: &WordApp) {
        if !self.open {
            *self = SpellingPanel { open: true, document: app.session.document_id(), last_key: self.last_key, ..Default::default() };
        }
        self.go(app, true);
    }

    fn go(&mut self, app: &WordApp, forward: bool) {
        self.going = Some(Going { forward, asked_at: Stamp::of(app), keyboard: None });
    }

    /// Before the app reads its keys: the panel's own are taken out.
    pub fn keys(&mut self, app: &WordApp, ctx: &egui::Context) {
        if self.open && app.dialog.is_none() && !menu_open(app, ctx) {
            proof_keys(ctx, &mut self.st);
        }
    }

    /// Whether a window that stood over the document has just closed and the keyboard comes back here: the panel
    /// had it before. The menu that opens a window takes it from both, so that alone says nothing.
    pub fn back_from_window(&mut self, app: &WordApp, ctx: &egui::Context, covered: bool) -> bool {
        let closed = std::mem::replace(&mut self.covered, covered) && !covered;
        if covered || !self.open {
            return false;
        }
        if closed && self.had_keyboard {
            self.st.take_keyboard();
            return true;
        }
        if self.st.holds_keyboard() {
            self.had_keyboard = true;
        } else if app.canvas.focused || ctx.memory(|m| m.focused()).is_some() {
            self.had_keyboard = false;
        }
        false
    }

    /// Shuts the panel: the cursor goes behind the words that were shown, with nothing selected, so that
    /// the next letter doesn't replace them.
    pub fn close(&mut self, app: &mut WordApp) {
        if !self.open {
            return;
        }
        if self.shown.is_some() && app.session.document_id() == self.document {
            let end = app.session.sel.ordered().1.clone();
            app.session.sel = wordcraft_engine::Selection::caret(end);
        }
        *self = SpellingPanel { last_key: self.last_key, ..Default::default() };
        app.canvas.want_focus = true;
    }

    /// The keyboard is the panel's from now on, also while it still looks for the first mistake.
    pub fn take_keyboard(&mut self) {
        self.st.take_keyboard();
    }

    pub fn has_keyboard(&self) -> bool {
        self.open && self.st.holds_keyboard()
    }

    /// Another panel takes its place, and the keyboard: as [`Self::close`], but the page doesn't get it.
    pub fn give_way(&mut self, app: &mut WordApp, ctx: &egui::Context) {
        if let Some(id) = ctx.memory(|m| m.focused()).filter(|id| self.st.owns(*id)) {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        self.close(app);
        app.canvas.want_focus = false;
        app.canvas.focused = false;
    }

    /// Reads the mistake at the cursor. `asked`: by a press of ours, so it counts as another one.
    fn read(&mut self, app: &WordApp, asked: bool) {
        let was = self.stamp.replace(Stamp::of(app));
        let Some(f) = finding_at(&app.session) else {
            self.shown = None;
            return;
        };
        if let Some(old) = self.shown.as_mut().filter(|_| !asked) {
            // Someone typed elsewhere: the same words in the same sentence, maybe in another place.
            let o = &old.finding;
            let same = o.text == f.text && o.sentence == f.sentence && o.marked == f.marked && o.message == f.message && o.spelling == f.spelling;
            let edited = was.is_some_and(|w| w.rev != app.session.rev());
            if same && (edited || (o.start == f.start && o.end == f.end)) {
                old.finding = f;
                return;
            }
        }
        self.last_key += 1;
        let suggestions =
            f.suggestions(SUGGESTIONS).into_iter().map(|w| ProofSuggestion { label: suggestion_label(&w, &f.text), words: w }).collect();
        self.shown = Some(Shown { key: self.last_key, finding: f, suggestions });
    }

    /// Keeps up with the document: a step under way, a click or a change in the page, the count.
    fn follow(&mut self, app: &mut WordApp, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let at = Stamp::of(app);
        if self.edited.0 != at.rev {
            self.edited = (at.rev, now);
        }
        if let Some(going) = self.going.take() {
            // The cursor or the text moved meanwhile, or another box or window was opened: that is where the
            // person is now. It keeps the keyboard, and what it is about stays selected.
            let left = going.keyboard.as_ref().is_some_and(|k| k.went_elsewhere(app, ctx, &self.st));
            if going.asked_at == at && !left {
                match self.findings.step(&app.session, going.forward, &mut budget(STEP_MS)) {
                    Step::Found(a, b) => {
                        app.session.sel = wordcraft_engine::Selection { anchor: a, focus: b };
                        app.canvas.scroll_to_caret = true;
                        self.read(app, true);
                        self.st.take_keyboard();
                    }
                    Step::Nothing => {
                        self.stamp = Some(at);
                        self.shown = None;
                        self.st.take_keyboard();
                    }
                    Step::NotYet => {
                        // The menu it was asked from may still be closing: from then on any menu is another.
                        let now = Keyboard::held_now(app, ctx);
                        let keyboard = Some(match going.keyboard {
                            Some(k) => Keyboard { window: k.window && now.window, ..k },
                            None => now,
                        });
                        self.going = Some(Going { keyboard, ..going });
                        ctx.request_repaint();
                    }
                }
            }
        } else if self.stamp.as_ref() != Some(&at) {
            let typing = self.stamp.as_ref().is_some_and(|s| s.rev != at.rev) && !self.st.holds_keyboard();
            let wait = self.edited.1 + PAUSE - now;
            if typing && wait > 0.0 {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            } else {
                self.read(app, false);
            }
        }
        let from = now_ms();
        if !self.findings.check(&app.session, &mut budget(COUNT_MS)) {
            ctx.request_repaint();
        }
        self.counting = self.counting.max(now_ms() - from);
    }

    fn view(&self, app: &WordApp) -> ProofView {
        let count = self.findings.count();
        if let Some(s) = &self.shown {
            let f = &s.finding;
            let lang = language_tag(f.lang);
            let hint = |id| proofing_hint(id, &f.text).unwrap_or_default();
            let ignore = if f.spelling { "review.ignoreOnce" } else { "review.ignoreGrammar" };
            return ProofView::Finding(Box::new(ProofFinding {
                key: s.key,
                heading: proofing_heading(f.spelling, &f.message),
                sentence: f.sentence.clone(),
                marked: f.marked.clone(),
                words: f.text.clone(),
                suggestions: s.suggestions.clone(),
                grammar: !f.spelling,
                lang_name: language_display_name(&lang),
                lang,
                at: self.findings.place(&app.session).zip(count).map(|(at, of)| (at.saturating_sub(1), of)),
                hints: [hint(ignore), hint("review.ignoreAll"), hint("review.addToDictionary")],
            }));
        }
        let c = self.findings.checked();
        match count {
            Some(n) if n > 0 => ProofView::Elsewhere { left: c.complete.then_some(n) },
            Some(_) if self.going.is_none() && c.complete && !c.has_text => ProofView::NoText,
            Some(_) if self.going.is_none() => finished(&c, GRAMMAR.with(std::cell::Cell::get), &crate::dict::dictionary_for)
                .map_or(ProofView::Checking, |gap| ProofView::Finished { ignored: ignored_count(&app.session), gap, part: part(app) }),
            _ => ProofView::Checking,
        }
    }

    fn act(&mut self, app: &mut WordApp, ctx: &egui::Context, act: ProofAct) {
        let (key, id, params) = match act {
            ProofAct::Step(by) => return self.go(app, by > 0),
            ProofAct::Close => return self.close(app),
            ProofAct::Undo | ProofAct::Redo => {
                self.run(app, ctx, if act == ProofAct::Undo { "edit.undo" } else { "edit.redo" }, json!({}));
                self.read(app, true);
                app.canvas.scroll_to_caret = true;
                self.st.take_keyboard();
                return;
            }
            ProofAct::Change(key, words) => (key, "review.applySuggestion", json!({"text": words})),
            ProofAct::Ignore(key) => (key, "review.ignoreOnce", json!({})),
            ProofAct::IgnoreAll(key) => (key, "review.ignoreAll", json!({})),
            ProofAct::AddToDictionary(key) => {
                let f = self.shown.as_ref().map(|s| &s.finding);
                let lang = f.map(|f| language_tag(f.lang)).unwrap_or_default();
                (key, "review.addToDictionary", json!({"word": f.map(|f| f.text.as_str()), "lang": lang}))
            }
        };
        // What was on the screen is still what is at the cursor, or nothing is done.
        let same = self.shown.as_ref().is_some_and(|s| s.key == key && finding_at(&app.session).as_ref() == Some(&s.finding));
        if !same {
            self.read(app, true);
            self.st.take_keyboard();
            return;
        }
        if self.run(app, ctx, id, params) {
            self.go(app, true);
        }
    }

    /// Runs a command of the engine; the keyboard stays with the panel.
    fn run(&mut self, app: &mut WordApp, ctx: &egui::Context, id: &str, params: Value) -> bool {
        let r = app.run(id, params);
        app.canvas.want_focus = false;
        if let Err(e) = &r {
            log::warn!("{id}: {e}");
            say(ctx, e);
        }
        r.is_ok()
    }

    /// The panel, in the place of Comments. `refused`: why this person can't change the document.
    pub fn ui(&mut self, app: &mut WordApp, ui: &mut egui::Ui, refused: Option<&str>) {
        if !self.open {
            self.side.0 = false;
            return;
        }
        let ctx = ui.ctx().clone();
        if app.session.document_id() != self.document || refused.is_some() {
            self.close(app);
            return;
        }
        crate::shell::restore_side(&ctx, PROOF_PANEL_ID);
        self.follow(app, &ctx);
        let area = ui.available_rect_before_wrap();
        let room = starbase_design::ui::side_room(&ctx, PROOF_PANEL_ID, area.width(), true);
        if room > 0.0 {
            egui::Panel::right("stardocs_spelling_room").exact_size(room).frame(egui::Frame::NONE).show_separator_line(false).show(ui, |_| ());
        }
        let look = Look::pick(crate::theme::is_dark());
        let icon = |name| crate::icons::icon(name);
        let icons = ProofIcons {
            up: icon("keyboard_arrow_up"),
            down: icon("keyboard_arrow_down"),
            ignore: icon("close"),
            add: icon("add"),
            check: icon("check"),
        };
        let view = self.view(app);
        let mut open = true;
        let out = proof_panel(&ctx, look, area, &mut open, &mut self.st, &view, icons);
        self.side = (true, out.side.width, out.side.pushed);
        crate::shell::target(&ctx, "spelling:panel", out.side.rect);
        for (stop, rect) in &out.stops {
            let name = match stop {
                ProofStop::Suggestion(i) => format!("suggestion{i}"),
                other => format!("{other:?}").to_lowercase(),
            };
            crate::shell::target(&ctx, &format!("spelling:{name}"), *rect);
        }
        if out.side.changed {
            crate::shell::save_side(&ctx, PROOF_PANEL_ID);
        }
        if self.st.holds_keyboard() {
            app.canvas.want_focus = false;
        }
        if let Some(act) = out.act {
            self.act(app, &ctx, act);
            ctx.request_repaint();
        }
    }

    /// What the test hook and the tests see.
    pub fn state(&self, app: &WordApp) -> Value {
        if !self.open {
            return json!({"open": false});
        }
        let view = match self.view(app) {
            ProofView::Finding(f) => {
                json!({"is": "finding", "words": f.words, "heading": f.heading, "lang": f.lang, "at": f.at.map(|(a, n)| [a + 1, n]),
                "suggestions": f.suggestions.iter().map(|s| s.label.clone()).collect::<Vec<_>>(), "sentence": f.sentence})
            }
            ProofView::Elsewhere { left } => json!({"is": "elsewhere", "left": left}),
            ProofView::Checking => json!({"is": "checking"}),
            ProofView::Finished { ignored, gap, part } => {
                json!({"is": "finished", "ignored": ignored, "gap": gap.map(|g| format!("{g:?}")), "part": format!("{part:?}")})
            }
            ProofView::NoText => json!({"is": "nothing"}),
        };
        json!({"open": true, "view": view, "typed": self.st.typed(), "keyboard": self.st.holds_keyboard(), "countMs": self.counting, "width": self.side.1})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One question decides what "can't check" is, whatever the language is called.
    #[test]
    fn what_was_left_out_is_asked_per_language() {
        let (odd, en) = (ProofLang::Pl, ProofLang::EnGb);
        let c = Checked { complete: true, grammar_waiting: 0, langs: vec![en, odd], too_long: false, has_text: true };
        let has = |odd_is: Dictionary| move |l: ProofLang| if l == odd { odd_is } else { Dictionary::Ready };
        assert_eq!(finished(&c, Grammar::None, &has(Dictionary::Ready)), Some(None));
        assert_eq!(finished(&c, Grammar::None, &has(Dictionary::Loading)), None);
        assert_eq!(finished(&c, Grammar::None, &has(Dictionary::Failed)), Some(Some(ProofGap::Dictionary)));
        assert_eq!(finished(&c, Grammar::None, &has(Dictionary::None)), Some(Some(ProofGap::Language)));
        let waiting = Checked { grammar_waiting: 2, ..c.clone() };
        let all = has(Dictionary::Ready);
        assert_eq!(finished(&waiting, Grammar::Answering, &all), None);
        assert_eq!(finished(&waiting, Grammar::Failing, &all), Some(Some(ProofGap::Grammar)));
        assert_eq!(finished(&waiting, Grammar::None, &all), Some(None), "no checker: nothing was left out");
        assert_eq!(finished(&Checked { complete: false, ..c.clone() }, Grammar::None, &all), None);
        assert_eq!(finished(&Checked { too_long: true, ..c }, Grammar::None, &all), Some(Some(ProofGap::TooLong)));
    }
}
