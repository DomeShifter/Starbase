//! Card 627: the unit in which this person sees lengths (rulers, margins, sizes), kept on the
//! account (`units`). It is only how a length is shown: no document, no paper and no decimal sign
//! follows it. No egui.

use serde_json::Value;
use std::cell::RefCell;

use crate::{settings_sync, settings_view};

/// The account setting: `"auto"`, `"cm"` or `"in"`. Never chosen = automatic.
pub const NAME: &str = "units";
/// Its row in the Settings window.
pub const ROW: &str = "docs.editing.units";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Units {
    /// By the account's English in an English browser, else by the browser's region.
    #[default]
    Auto,
    Cm,
    In,
}

impl Units {
    /// A word this version doesn't know counts as automatic, and stays on the account.
    fn read(v: Option<&Value>) -> Units {
        match v.and_then(Value::as_str) {
            Some("cm") => Units::Cm,
            Some("in") => Units::In,
            _ => Units::Auto,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Units::Auto => "auto",
            Units::Cm => "cm",
            Units::In => "in",
        }
    }
}

thread_local! {
    /// A choice made before the account answered: used at once, kept on the account when it does.
    static EARLY: RefCell<Option<Units>> = const { RefCell::new(None) };
}

/// Signing out: a choice made early on this page is never the next person's.
pub(crate) fn forget_early() {
    EARLY.with(|e| *e.borrow_mut() = None);
}

/// Whether the account that answers (`owner`) is the one the page was loaded for (`page`).
fn theirs(owner: Option<&str>, page: Option<&str>) -> bool {
    owner.is_some() && (page.is_none() || owner == page)
}

fn keep(to: Units) -> bool {
    #[cfg(target_arch = "wasm32")]
    let page = crate::page_person::current();
    #[cfg(not(target_arch = "wasm32"))]
    let page: Option<String> = None;
    theirs(settings_sync::owner().as_deref(), page.as_deref()) && settings_sync::set(NAME, to.word().into()).is_ok()
}

/// The choice in use. Before the account answers: one made on this page, else the browser's copy.
pub fn chosen() -> Units {
    if let Some(early) = EARLY.with(|e| *e.borrow()) {
        if keep(early) {
            forget_early();
        }
        return early;
    }
    Units::read(settings_sync::get_or_kept(NAME).as_ref())
}

pub fn choose(to: Units) {
    // The last click is the one that counts, also when an earlier one still waits.
    let waits = if keep(to) { None } else { Some(to) };
    EARLY.with(|e| *e.borrow_mut() = waits);
}

/// Whether the units of a browser in `language` (`en`, `de-DE`) follow the account's English.
pub fn follows_english(language: &str) -> bool {
    let first = language.split(['-', '_']).next().unwrap_or_default();
    first.is_empty() || first.eq_ignore_ascii_case("en")
}

/// What [`Units::Auto`] gives in a browser in `language`, with this `english` (`en-GB`, `en-US`) on
/// the account. `None` = only Docs, which reads the browser's region, can say.
pub fn automatic(language: &str, english: &str) -> Option<Units> {
    follows_english(language).then(|| if english.eq_ignore_ascii_case("en-US") { Units::In } else { Units::Cm })
}

/// [`automatic`] in this browser, for the person signed in.
pub fn automatic_here() -> Option<Units> {
    #[cfg(target_arch = "wasm32")]
    let language = web_sys::window().and_then(|w| w.navigator().language());
    #[cfg(not(target_arch = "wasm32"))]
    let language = Some(String::new());
    automatic(&language?, &settings_view::spell_parts(settings_view::spell_text().as_deref()).1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings_sync::Local;
    use serde_json::{Map, json};

    #[test]
    fn three_words_are_kept_and_nothing_else() {
        for (word, want) in [("auto", Units::Auto), ("cm", Units::Cm), ("in", Units::In)] {
            let v = Value::from(word);
            assert!(crate::settings::check(NAME, &v).is_ok(), "{word}");
            assert_eq!((Units::read(Some(&v)), want.word()), (want, word));
        }
        for v in [json!("Inches"), json!(""), json!("CM"), json!(1), json!(true), json!(["cm"]), json!({"v": "cm"})] {
            assert!(crate::settings::check(NAME, &v).is_err(), "{v}");
            assert_eq!(Units::read(Some(&v)), Units::Auto, "{v}");
        }
        assert_eq!(Units::read(None), Units::Auto, "never chosen");
        // Every setting takes null: it is how "Reset my settings" is kept.
        assert!(crate::settings::check(NAME, &Value::Null).is_ok());
        assert_eq!(Units::read(Some(&Value::Null)), Units::Auto);
    }

    /// A word of a later version is not sent to this one's pages, and another save leaves it there.
    #[test]
    fn a_word_of_a_later_version_stays_on_the_account() {
        let mut area: Map<String, Value> = Map::from_iter([(NAME.to_string(), json!({"v": "mm", "t": 5}))]);
        assert!(!crate::settings::shown(&area).unwrap().contains_key(NAME));
        crate::settings::merge(&mut area, &json!({"compact": {"v": true}}), 9).unwrap();
        assert_eq!(area[NAME], json!({"v": "mm", "t": 5}));
    }

    #[test]
    fn a_choice_is_used_before_the_account_answers() {
        assert_eq!(chosen(), Units::Auto);
        for to in [Units::In, Units::Cm, Units::Auto, Units::In] {
            choose(to);
            assert_eq!(chosen(), to);
        }
        settings_sync::forget();
        assert_eq!(chosen(), Units::Auto, "signed out: not the next person's");
    }

    /// The person clicked Inches; then the account answers with centimetres from another computer.
    #[test]
    fn the_click_wins_over_what_the_account_said_meanwhile() {
        let mut l = Local::new("ann");
        l.fetched(&json!({"units": {"v": "cm", "t": 50}})).unwrap();
        l.set(NAME, Units::In.word().into(), 40).unwrap();
        assert_eq!(Units::read(l.get(NAME).as_ref()), Units::In, "also with a clock that is behind");
        l.fetched(&json!({"units": {"v": "cm", "t": 50}})).unwrap();
        assert_eq!(Units::read(l.get(NAME).as_ref()), Units::In);
    }

    #[test]
    fn an_early_choice_goes_to_the_pages_own_person_only() {
        assert!(theirs(Some("ann"), Some("ann")) && theirs(Some("ann"), None));
        assert!(!theirs(Some("bob"), Some("ann")) && !theirs(None, Some("ann")) && !theirs(None, None));
    }

    #[test]
    fn automatic_is_known_in_an_english_browser_only() {
        for tag in ["en", "en-GB", "en-US", "en_ZA", "EN-us", ""] {
            assert_eq!((automatic(tag, "en-GB"), automatic(tag, "en-US")), (Some(Units::Cm), Some(Units::In)), "{tag:?}");
        }
        for tag in ["de-DE", "es-MX", "fr", "enm"] {
            assert_eq!((automatic(tag, "en-GB"), automatic(tag, "en-US")), (None, None), "{tag}");
        }
    }
}
