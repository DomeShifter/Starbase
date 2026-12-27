//! The person's own dictionary in the right-click menu on the page (card 634): the rows every app has
//! (`starbase_design::ui::word_menu`), set between WordCraft's own by the dividers of the menu look the page
//! is given (`shell.rs` `MENU_LOOK`): after Add to dictionary on a marked word, before Synonyms on any other.

use std::cell::{Cell, RefCell};

use egui::Ui;
use starbase_design::ui::Look;
use starbase_design::ui::word_menu::{WordHere, WordParts};
use starbase_spell::{Language, word_at};
use wordcraft_ui_egui::WordApp;

use crate::words;

/// The last row WordCraft drew, as far as it says where in the menu we are.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum After {
    #[default]
    Other,
    /// Add to Dictionary: the end of what a marked word has.
    Add,
    /// Paste Special…: the end of cut, copy and paste.
    Paste,
}

thread_local! {
    /// The word an open menu is about, and the language of its text.
    static HERE: RefCell<Option<(WordHere, Option<Language>)>> = const { RefCell::new(None) };
    static AFTER: Cell<After> = const { Cell::new(After::Other) };
}

/// Before the page is drawn: the word an open menu is about.
pub fn before(app: &WordApp, ctx: &egui::Context) {
    AFTER.set(After::Other);
    let open = app.canvas.context_menu_open || egui::Popup::is_any_open(ctx);
    HERE.set(open.then(|| here(app)).flatten());
}

/// The marked word; else the selection when it is one word; else the word at the caret, which a right-click
/// has put under the pointer. Nothing for several words, an equation or a picture.
fn here(app: &WordApp) -> Option<(WordHere, Option<Language>)> {
    use wordcraft_engine::cmd::objects;
    let s = &app.session;
    if s.math.is_some() || objects::selected(s).is_some() || objects::object_selection(s).is_some() {
        return None;
    }
    let lang = wordcraft_engine::packs::caret_language(s).as_deref().and_then(Language::for_tag);
    let issue = app.canvas.context_issue.as_ref().filter(|i| i["kind"] == "spelling").and_then(|i| i["text"].as_str());
    if let Some(word) = issue {
        return Some((WordHere { word: word.into(), marked: true }, lang));
    }
    let (from, to) = s.sel.ordered();
    let word = if from == to {
        let p = s.doc.para_at(&to)?;
        let (a, b) = word_at(&p.text, p.text.get(..to.off)?.chars().count())?;
        p.text.chars().skip(a).take(b - a).collect()
    } else if from.path != to.path {
        // More than one paragraph is no word. This runs every frame while a menu is open: don't read them all.
        return None;
    } else {
        let text = s.selected_text();
        let word = text.trim();
        (word_at(word, 0) == Some((0, word.chars().count()))).then(|| word.to_string())?
    };
    Some((WordHere { word, marked: false }, lang))
}

/// WordCraft draws the row called `label` next.
pub fn row(label: &str) {
    AFTER.set(match label {
        "Add to Dictionary" => After::Add,
        "Paste Special\u{2026}" => After::Paste,
        _ => After::Other,
    });
}

/// WordCraft draws a divider: our rows come before it where they belong. `divider` draws one.
pub fn divider(ui: &mut Ui, divider: fn(&mut Ui)) {
    let after = AFTER.take();
    let marked = after == After::Add;
    let here = if after == After::Other { None } else { HERE.with_borrow(Clone::clone).filter(|(h, _)| h.marked == marked) };
    if let Some((here, lang)) = here {
        if !marked {
            divider(ui);
        }
        let parts = WordParts {
            look: Look::pick(crate::theme::is_dark()),
            icon: &crate::icons::icon,
            target: &|ctx, name, rect| crate::shell::target(ctx, &format!("context: word:{name}"), rect),
        };
        // WordCraft has its own Add to Dictionary.
        if let Some(act) = words::menu_rows(ui, &parts, &here, lang) {
            words::word_act(ui.ctx(), &act);
            ui.close();
        }
    }
    divider(ui);
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "own_word_menu_tests.rs"]
mod tests;
