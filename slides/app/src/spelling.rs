//! Spell check in the browser build. DeckCraft's checker reads its dictionaries from disk, so the
//! page fetches the site's shared English files (`/spell/<lang>/spelling.{aff,dic}`, the same ones
//! Sheets uses), hands them to the engine, and keeps the user's words in the account (`/api/words`).
//! Language and on/off are the one Starbase-wide choice Sheets' Settings writes (`starsheets.spell`
//! in this browser): default British English, on. Off = no underlines.

// The desktop program has its own dictionaries folder: only the pure parts are built there.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use deckcraft_engine::spell::{self, Dictionary};
use starbase_spell::Language;

/// Card 142 slice 6b: the choice follows the account. A page waits this long (seconds) for the
/// account to answer before starting from this browser's own choice.
pub const WAIT_FOR_ACCOUNT: f64 = 4.0;

/// What to start the checker with now, if anything: `started` = what it last started with,
/// `account` = `settings_view::spell_read()` (`None` = not answered), `waited` = the wait is
/// over, `here` = this browser's own stored choice. The account's answer wins as soon as it
/// comes; a change to it starts again with the new language. Off after on can't unload the
/// dictionary in an open deck (the engine has no unload): it applies from the next opening.
pub fn to_start(
    started: Option<(bool, Language)>,
    account: Option<Option<String>>,
    waited: bool,
    here: impl FnOnce() -> Option<String>,
) -> Option<(bool, Language)> {
    let want = match (account, started) {
        (Some(a), _) => read_prefs(a.as_deref()),
        (None, None) if waited => read_prefs(here().as_deref()),
        _ => return None,
    };
    match started {
        None => Some(want),
        Some(s) if s != want && want.0 && (!s.0 || s.1 != want.1) => Some(want),
        _ => None,
    }
}

/// English tags a deck can carry (lower case: the engine's lookup ignores case). The chosen
/// language answers for all of them, so UK or US is the account's choice, not each deck's.
const ENGLISH_TAGS: &[&str] = &["en", "en-us", "en-gb", "en-au", "en-ca", "en-nz", "en-ie", "en-za", "en-in"];

/// On/off and language, as Sheets wrote them. Anything unreadable gives the default (on, UK).
pub fn read_prefs(text: Option<&str>) -> (bool, Language) {
    let v: serde_json::Value = text.and_then(|t| serde_json::from_str(t).ok()).unwrap_or(serde_json::Value::Null);
    (v["on"].as_bool().unwrap_or(true), v["lang"].as_str().and_then(Language::from_code).unwrap_or(Language::EnGb))
}

/// Gives the engine the parsed files for every English tag.
pub fn install_english(aff: &[u8], dic: &[u8]) {
    spell::install_for(ENGLISH_TAGS, Dictionary::parse(aff, dic));
}

/// What the test hook reports: the choice, whether a dictionary is installed and the user's words.
pub fn state() -> serde_json::Value {
    #[cfg(target_arch = "wasm32")]
    let text = starbase_design::settings_view::spell_text();
    #[cfg(not(target_arch = "wasm32"))]
    let text: Option<String> = None;
    let (on, lang) = read_prefs(text.as_deref());
    // What the checker was started with on this page (card 142 slice 6b), null = not yet.
    #[cfg(target_arch = "wasm32")]
    let started = web::STARTED.get().map(|(on, l)| serde_json::json!({ "on": on, "lang": l.code() }));
    #[cfg(not(target_arch = "wasm32"))]
    let started: Option<serde_json::Value> = None;
    serde_json::json!({ "on": on, "lang": lang.code(), "started": started, "dictionary": spell::dictionary("en-US").is_some(), "words": spell::user_words() })
}

#[cfg(target_arch = "wasm32")]
pub use web::follow;

#[cfg(target_arch = "wasm32")]
mod web {
    use super::{Language, WAIT_FOR_ACCOUNT, install_english, spell, to_start};
    use starbase_design::page_person;
    use starbase_spell::word_sync::Op;
    use std::cell::Cell;

    thread_local! {
        /// What the checker was last started with on this page.
        pub(super) static STARTED: Cell<Option<(bool, Language)>> = const { Cell::new(None) };
    }

    /// Once a frame (card 142 slice 6b): starts the checker with the account's choice once it
    /// answers (or this browser's after [`WAIT_FOR_ACCOUNT`]), and again when it changes.
    pub fn follow(ctx: &egui::Context) {
        let started = STARTED.get();
        let waited = ctx.input(|i| i.time) >= WAIT_FOR_ACCOUNT;
        let here = || starbase_design::scheme::stored(starbase_design::settings_view::SPELL_KEY);
        if let Some(p) = to_start(started, starbase_design::settings_view::spell_read(), waited, here) {
            STARTED.set(Some(p));
            start(ctx.clone(), p);
        } else if started.is_none() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// Loads the dictionary and the account's words when `on`. Fire and forget: until it lands
    /// nothing is underlined; if it fails nothing is, and the log says why.
    fn start(ctx: egui::Context, (on, lang): (bool, Language)) {
        if !on {
            return;
        }
        // Add to Dictionary: the engine keeps the word in memory, this keeps it in the account.
        // Signed out (401) or offline: it stays in memory for this page only, and nothing is sent
        // before the page knows whose it is.
        spell::set_add_hook(|word| {
            if page_person::current().is_none() {
                return;
            }
            let op = Op::Add(word.to_string());
            wasm_bindgen_futures::spawn_local(async move {
                if let Err(e) = starbase_spell::web::send(&op, page_person::other).await
                    && !e.signed_out()
                {
                    log::warn!("couldn't keep the word in the account: {e}");
                }
            });
        });
        wasm_bindgen_futures::spawn_local(async move {
            match starbase_spell::web::fetch_dictionary_files(lang).await {
                Ok((aff, dic)) => install_english(aff.as_bytes(), dic.as_bytes()),
                Err(e) => log::warn!("no spelling dictionary: {e}"),
            }
            let words = starbase_spell::web::send(&Op::Read, page_person::other).await;
            // Also what bumps the engine's generation, so underlines are worked out again.
            spell::set_user_words(words.unwrap_or_else(|_| spell::user_words()));
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB_AFF: &[u8] = include_bytes!("../../../starsheets/crates/spell/data/en-gb/spelling.aff");
    const GB_DIC: &[u8] = include_bytes!("../../../starsheets/crates/spell/data/en-gb/spelling.dic");
    const US_AFF: &[u8] = include_bytes!("../../../starsheets/crates/spell/data/en-us/spelling.aff");
    const US_DIC: &[u8] = include_bytes!("../../../starsheets/crates/spell/data/en-us/spelling.dic");

    #[test]
    fn s6b_starts_with_the_account_choice_once_it_answers() {
        let off_us = Some(Some(r#"{"on":false,"lang":"en-US","grammar":true}"#.to_string()));
        let us = Some(Some(r#"{"on":true,"lang":"en-US"}"#.to_string()));
        // This browser's choice (off) must not be what starts the checker before the wait is over.
        let never = || -> Option<String> { Some(r#"{"on":false}"#.into()) };
        // Not answered, still waiting: nothing yet. Answered: the account's (default when never chosen).
        assert_eq!(to_start(None, None, false, never), None);
        assert_eq!(to_start(None, Some(None), false, never), Some((true, Language::EnGb)));
        assert_eq!(to_start(None, off_us.clone(), false, never), Some((false, Language::EnUs)));
        // The wait is over with no answer (signed out): this browser's own choice.
        assert_eq!(to_start(None, None, true, || Some(r#"{"on":true,"lang":"en-US"}"#.into())), Some((true, Language::EnUs)));
        // Started: a new language or on again starts again; the same, or off, does nothing.
        let gb = Some((true, Language::EnGb));
        assert_eq!(to_start(gb, us.clone(), false, never), Some((true, Language::EnUs)));
        assert_eq!(to_start(Some((false, Language::EnUs)), us, false, never), Some((true, Language::EnUs)));
        assert_eq!(to_start(gb, Some(None), false, never), None);
        assert_eq!(to_start(gb, off_us, false, never), None);
        assert_eq!(to_start(gb, None, true, never), None);
    }

    #[test]
    fn prefs_default_and_read() {
        assert_eq!(read_prefs(None), (true, Language::EnGb));
        assert_eq!(read_prefs(Some("junk")), (true, Language::EnGb));
        assert_eq!(read_prefs(Some(r#"{"on":false,"lang":"en-US"}"#)), (false, Language::EnUs));
    }

    // The engine's Hunspell reader is a subset: do the shared SCOWL files survive it?
    const COMMON: &str = "the be to of and a in that have it for not on with he as you do at this but his by from they we say her she or an will my one all would there their what so up out if about who get which go me when make can like time no just him know take people into year your good some could them see other than then now look only come its over think also back after use two how our work first well way even new want because any these give day most us colour colours coloured organised organise organisation running runs runner children children's isn't don't can't travelled travelling aardvark centre theatre favourite behaviour grey programme honour neighbour analyse realise metre licence defence Monday January London English British Slide slides presentation presentations title subtitle bullet paragraph template background transition animation image picture chart table column row layout design theme font text size bold italic underline align left right centre paste copy cut undo redo insert delete select present notes speaker audience meeting project report budget quarter customer market strategy team goal plan result summary introduction conclusion question answer example reason problem solution benefit feature update version release process system service product company business manager director employee training review feedback schedule agenda agreement already between before during without through against another because";

    #[test]
    fn en_gb_false_alarms_on_common_words() {
        let d = Dictionary::parse(GB_AFF, GB_DIC);
        let bad: Vec<&str> = COMMON.split_whitespace().filter(|w| !spell::is_correct(&d, w)).collect();
        let n = COMMON.split_whitespace().count();
        eprintln!("en-GB: {} of {n} common words flagged: {bad:?}", bad.len());
        assert!(bad.is_empty(), "false alarms on {} of {n} common words: {bad:?}", bad.len());
        for w in ["wrld", "teh", "color", "organize"] {
            assert!(!d.check(w), "{w} should be flagged in en-GB");
        }
        assert!(d.check("colour") && d.check("organised"));
        assert!(!d.suggest("teh", 5).is_empty());
    }

    #[test]
    fn en_us_flags_uk_spellings() {
        let d = Dictionary::parse(US_AFF, US_DIC);
        assert!(d.check("color") && d.check("organized"));
        assert!(!d.check("colour"));
    }

    #[test]
    fn install_answers_to_any_english_tag() {
        install_english(GB_AFF, GB_DIC);
        assert!(spell::dictionary("en-US").is_some_and(|d| d.check("colour")));
        assert!(spell::dictionary("EN-gb").is_some_and(|d| !d.check("wrld")));
    }
}
