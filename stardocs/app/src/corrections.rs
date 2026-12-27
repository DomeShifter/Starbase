//! Card 627: what WordCraft corrects while the person types, as they chose it on their account
//! (`starbase_design::corrections`). Nothing of it is in the document or kept in this browser, except
//! the person's own abbreviations for as long as WordCraft's list holds them.

use std::cell::RefCell;

use starbase_design::corrections::{ON, chosen};
use wordcraft_engine::cmd::tools::AutoCorrectPrefs as Kept;
use wordcraft_engine::proof;
use wordcraft_ui_egui::WordApp;

/// Once a frame: gives WordCraft the choices in use. They count for what is typed from then on.
pub fn settle(app: &mut WordApp) {
    let c = chosen();
    let kept = &mut app.session.prefs.autocorrect;
    *kept = Kept {
        enabled: c.ticked(ON),
        smart_quotes: c.ticked("quotes"),
        cap_sentences: c.ticked("sentences"),
        cap_cells: c.ticked("sentences"),
        // The person's own abbreviations work with every tick off, so the list itself stays on.
        replace_text: true,
        built_in_words: c.ticked("words"),
        dashes: c.ticked("dashes"),
        fractions: c.ticked("fractions"),
        links: c.ticked("links"),
        bullets: c.ticked("lists"),
        numbering: c.ticked("lists"),
        two_initial_caps: c.ticked("two_capitals"),
        caps_lock: c.ticked("caps_lock"),
        cap_days: c.ticked("days"),
        ordinals: c.ticked("raised"),
        border_lines: c.ticked("lines"),
        bold_italic: c.ticked("emphasis"),
        double_space_period: c.ticked("full_stop"),
        // Undo teaches nothing: what it taught was on lists that nobody could see.
        auto_add_first_letter: false,
        auto_add_initial_caps: false,
        initial_caps_exceptions: two_capitals(),
        entries: std::mem::take(&mut kept.entries),
        removed: std::mem::take(&mut kept.removed),
        ..Kept::default()
    };
}

/// What this browser keeps of WordCraft's corrections: the person's own entries, and the words of the
/// program they took out. Every switch is on the account.
pub fn only_own(kept: &Kept) -> Kept {
    Kept { entries: kept.entries.clone(), removed: kept.removed.clone(), ..Kept::default() }
}

/// The words of My dictionary that begin with two capitals ("CTs"): they are right as they are.
fn two_capitals() -> Vec<String> {
    thread_local! {
        static LAST: RefCell<(Option<u64>, Vec<String>)> = const { RefCell::new((None, Vec::new())) };
    }
    let now = Some(proof::dictionary_generation());
    LAST.with_borrow_mut(|(of, words)| {
        if *of != now {
            *words = crate::words::info().words;
            words.retain(|w| w.chars().take(2).filter(|c| c.is_uppercase()).count() == 2);
            *of = now;
        }
        words.clone()
    })
}

/// The line under My abbreviations in Settings. They are the one thing here that isn't on the account.
pub fn own_line(app: &WordApp) -> String {
    let own = app.session.prefs.autocorrect.entries.len();
    let chosen = chosen();
    if !chosen.ticked(ON) {
        // The row itself adds that they are not used now.
        return if own == 0 {
            "None of your own yet. Yours are kept in this browser".into()
        } else {
            format!("{own} of your own, kept in this browser")
        };
    }
    match (own, chosen.ticked("words")) {
        (0, true) => "None of your own yet, only those from Docs. Yours are kept in this browser".into(),
        (0, false) => "None of your own yet. Yours are kept in this browser. Those from Docs are off".into(),
        (n, true) => format!("{n} of your own, kept in this browser, and those from Docs"),
        (n, false) => format!("{n} of your own, kept in this browser. Those from Docs are off"),
    }
}
