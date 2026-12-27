//! English spelling in Docs from Starbase's shared dictionaries. The dictionaries are no longer
//! built into the app: the web build downloads `/spell/<lang>/spelling.{aff,dic}` (the files
//! Sheets and Slides use, kept by the browser's cache) the first time spelling is on, and the
//! shared checker (crate starbase-spell) marks the English words. Until a dictionary is there no
//! English word is marked (never a page of false red lines). WordCraft keeps grammar, the other
//! languages, Ignore All and the list of own words (`wordcraft_layout::para::host_spell`).

// The loading states are the web build's; the desktop app installs its built-in copies at once.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::ops::Range;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

use starbase_spell::{Language, Speller};
use wordcraft_engine::layout::para::host_spell::{self, HostEnglish, HostSpeller};
use wordcraft_engine::proof::{self, ProofLang};

/// The dictionaries loaded so far, and the own-words list generation they hold.
struct Loaded {
    spellers: Vec<Speller>,
    words_generation: Option<u64>,
}

static LOADED: RwLock<Loaded> = RwLock::new(Loaded { spellers: Vec::new(), words_generation: None });

const BUILT_IN: u8 = 0;
const LOADING: u8 = 1;
const READY: u8 = 2;
const FAILED: u8 = 3;
static STATUS: AtomicU8 = AtomicU8::new(BUILT_IN);
/// The languages whose dictionary could not be fetched.
static FAILED_ONES: RwLock<Vec<Language>> = RwLock::new(Vec::new());

/// Whether words of a language can be checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dictionary {
    Ready,
    Loading,
    Failed,
    /// Starbase has none for it.
    None,
}

/// Is there a dictionary for `lang`? The one place that knows which languages can be checked and where
/// each one's words come from: a language more is a change here, not in what asks.
pub fn dictionary_for(lang: ProofLang) -> Dictionary {
    if !lang.is_english() || STATUS.load(Ordering::Relaxed) == BUILT_IN {
        return if lang.is_proofed() { Dictionary::Ready } else { Dictionary::None };
    }
    let Some(want) = language_of(lang) else { return Dictionary::None };
    if LOADED.read().unwrap_or_else(PoisonError::into_inner).spellers.iter().any(|s| s.language() == want) {
        Dictionary::Ready
    } else if FAILED_ONES.read().unwrap_or_else(PoisonError::into_inner).contains(&want) {
        Dictionary::Failed
    } else {
        Dictionary::Loading
    }
}

/// Where the dictionaries are: `builtin` (not handed to this module), `loading`, `ready` (at
/// least one language is there) or `failed` (none could be fetched: no spelling marks).
pub fn status() -> &'static str {
    match STATUS.load(Ordering::Relaxed) {
        LOADING => "loading",
        READY => "ready",
        FAILED => "failed",
        _ => "builtin",
    }
}

/// The codes of the languages loaded so far (`en-GB`, `en-US`).
pub fn loaded_languages() -> Vec<&'static str> {
    LOADED.read().unwrap_or_else(PoisonError::into_inner).spellers.iter().map(|s| s.language().code()).collect()
}

/// The shared dictionary text in `lang` is checked with ([`Language::for_tag`]): American for `en-US`,
/// British for the other Englishes. `None`: Starbase has none for it.
pub fn language_of(lang: ProofLang) -> Option<Language> {
    Language::for_tag(&host_spell::language_tag(lang))
}

/// The dictionaries a page fetches, the person's usual one first. Only those WordCraft asks this module
/// for: its hook is for English alone (host_spell), another language's words are never asked here.
pub fn to_fetch(usual: Option<&str>) -> Vec<Language> {
    let usual = usual.and_then(Language::from_code).unwrap_or_default();
    let mut all: Vec<Language> = Language::all().iter().copied().filter(|l| ProofLang::from_tag(Some(l.code())).is_english()).collect();
    all.sort_by_key(|l| *l != usual);
    all
}

/// English spelling is this module's from now on; nothing is marked until [`install`].
pub fn start_loading() {
    STATUS.store(LOADING, Ordering::Relaxed);
    host_spell::set_host_english(HostEnglish::Loading);
}

/// A language's dictionary arrived: its words are checked from the next layout on.
pub fn install(speller: Speller) {
    {
        let mut loaded = LOADED.write().unwrap_or_else(PoisonError::into_inner);
        loaded.spellers.retain(|s| s.language() != speller.language());
        loaded.spellers.push(speller);
        loaded.words_generation = None;
    }
    STATUS.store(READY, Ordering::Relaxed);
    host_spell::set_host_english(HostEnglish::Ready(Arc::new(HostSpeller { check: Box::new(check), suggest: Box::new(suggest) })));
}

/// A language could not be fetched. With no dictionary at all English stays unmarked.
pub fn failed(lang: Language, why: &str) {
    log::warn!("spelling: the {} dictionary did not load ({why}); its words are not checked", lang.code());
    FAILED_ONES.write().unwrap_or_else(PoisonError::into_inner).push(lang);
    let _ = STATUS.compare_exchange(LOADING, FAILED, Ordering::Relaxed, Ordering::Relaxed);
}

/// The dictionaries built into the desktop app (it has no server to fetch them from).
#[cfg(not(target_arch = "wasm32"))]
pub fn install_embedded() {
    to_fetch(None).into_iter().rev().for_each(|l| install(Speller::embedded(l)));
}

/// The own words (right-click "Add to Dictionary", the Proofing tab, the account's list) live in
/// WordCraft's list: hand them to the dictionaries whenever that list changed.
fn refresh_own_words() {
    let generation = proof::dictionary_generation();
    if LOADED.read().unwrap_or_else(PoisonError::into_inner).words_generation == Some(generation) {
        return;
    }
    let words = proof::user_dictionary();
    let mut loaded = LOADED.write().unwrap_or_else(PoisonError::into_inner);
    for s in &mut loaded.spellers {
        s.set_user_words(&words);
    }
    loaded.words_generation = Some(generation);
}

/// `f` on the dictionary `lang` is checked with, when it is loaded.
fn with_speller<T>(lang: ProofLang, f: impl FnOnce(&Speller) -> T) -> Option<T> {
    refresh_own_words();
    let want = language_of(lang)?;
    LOADED.read().unwrap_or_else(PoisonError::into_inner).spellers.iter().find(|s| s.language() == want).map(f)
}

/// The Proofing tab's choices, as the shared checker takes them.
fn options(o: &proof::Options) -> starbase_spell::Options {
    starbase_spell::Options {
        ignore_numbers: o.ignore_numbers,
        ignore_internet: o.ignore_internet,
        ignore_all_caps: o.ignore_uppercase,
        skip_capitalised: false,
    }
}

/// The misspelt words of `text` in `lang`. None while that language's dictionary isn't loaded.
pub fn check(text: &str, lang: ProofLang, opts: &proof::Options) -> Vec<Range<usize>> {
    with_speller(lang, |s| s.check(text, &options(opts))).unwrap_or_default()
}

/// Up to `max` suggestions for a word misspelt in `lang`.
pub fn suggest(word: &str, lang: ProofLang, max: usize) -> Vec<String> {
    with_speller(lang, |s| s.suggest(word, max)).unwrap_or_default()
}

/// Is `word` right in the language `tag` (`en-GB`…)? English by the loaded dictionary (right
/// while it loads), other languages by WordCraft. For the test hook.
#[cfg(any(target_arch = "wasm32", test))]
pub fn is_correct(word: &str, tag: Option<&str>) -> bool {
    let lang = ProofLang::from_tag(tag);
    if STATUS.load(Ordering::Relaxed) == BUILT_IN || !lang.is_english() {
        return proof::is_correct_for(word, tag);
    }
    check(word, lang, &proof::Options::default()).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked(text: &str, lang: ProofLang) -> Vec<&str> {
        check(text, lang, &proof::Options::default()).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn s633_the_page_fetches_its_usual_language_first_and_none_it_cannot_use() {
        let codes = |usual| to_fetch(usual).into_iter().map(Language::code).collect::<Vec<_>>();
        starbase_spell::pretend::with(12, || {
            assert_eq!(codes(None), ["en-GB", "en-US"]);
            assert_eq!(codes(Some("en-US")), ["en-US", "en-GB"]);
            assert_eq!(codes(Some("qx-QX")), ["en-GB", "en-US"], "English text in a document still has its dictionary");
            assert_eq!(language_of(ProofLang::from_tag(Some("qx"))).map(Language::code), Some("qx-QX"));
        });
        assert_eq!(language_of(ProofLang::EnAu), Some(Language::EnGb));
        assert_eq!(language_of(ProofLang::from_tag(Some("fr-FR"))), None);
    }

    /// One test: the state is process-wide (and the window tests install the desktop app's
    /// dictionaries in the same process, so "still loading" is tested in WordCraft's host_spell).
    /// Each English is checked with its own dictionary; own words come from WordCraft's list.
    #[test]
    fn english_comes_from_the_shared_dictionaries() {
        let _alone = crate::words::alone_with_the_list();
        let text = "teh colour color wrld";
        install(Speller::embedded(Language::EnGb));
        assert_eq!(status(), "ready");
        assert_eq!(marked(text, ProofLang::EnGb), vec!["teh", "color", "wrld"]);

        install(Speller::embedded(Language::EnUs));
        assert_eq!(marked(text, ProofLang::En), vec!["teh", "colour", "wrld"]);
        assert!(loaded_languages().contains(&"en-GB") && loaded_languages().contains(&"en-US"));
        assert!(suggest("teh", ProofLang::EnGb, 6).contains(&"the".to_string()));
        assert!(!is_correct("wrld", Some("en-GB")) && is_correct("colour", Some("en-GB")) && !is_correct("colour", Some("en-US")));

        proof::add_word("wrld");
        assert_eq!(marked(text, ProofLang::EnGb), vec!["teh", "color"], "an own word is right in every language");
        assert_eq!(marked(text, ProofLang::En), vec!["teh", "colour"]);
        proof::remove_word("wrld");
        assert_eq!(marked(text, ProofLang::EnGb), vec!["teh", "color", "wrld"]);

        // The layout asks through WordCraft's hook: the same marks reach the page.
        match host_spell::host_english() {
            HostEnglish::Ready(h) => assert_eq!((h.check)(text, ProofLang::EnGb, &proof::Options::default()).len(), 3),
            _ => panic!("the host checker is installed"),
        }
    }
}
