//! Spell check in the browser build. DeckCraft's checker reads its dictionaries from disk, so the
//! page fetches the site's shared English files (`/spell/<lang>/spelling.{aff,dic}`, the same ones
//! Sheets uses), hands them to the engine, and keeps the user's words in the account (`/api/words`).
//! Language and on/off are the one Starbase-wide choice Sheets' Settings writes (`starsheets.spell`
//! in this browser): default British English, on. Off = no underlines.

// The desktop program has its own dictionaries folder: only the pure parts are built there.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use deckcraft_engine::spell::{self, Dictionary};
use starbase_spell::Language;

/// The key Sheets' Settings tab writes the choice under (`starsheets/app/src/spellprefs.rs`).
const PREFS_KEY: &str = "starsheets.spell";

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
    let text = web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item(PREFS_KEY).ok().flatten());
    #[cfg(not(target_arch = "wasm32"))]
    let text: Option<String> = None;
    let (on, lang) = read_prefs(text.as_deref());
    serde_json::json!({ "on": on, "lang": lang.code(), "dictionary": spell::dictionary("en-US").is_some(), "words": spell::user_words() })
}

#[cfg(target_arch = "wasm32")]
pub use web::start;

#[cfg(target_arch = "wasm32")]
mod web {
    use super::{PREFS_KEY, install_english, read_prefs, spell};

    /// Reads the choice, then (when on) loads the dictionary and the account's words. Fire and
    /// forget: until it lands nothing is underlined; if it fails nothing is, and the log says why.
    pub fn start(ctx: egui::Context) {
        let text = web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item(PREFS_KEY).ok().flatten());
        let (on, lang) = read_prefs(text.as_deref());
        if !on {
            return;
        }
        // Add to Dictionary: the engine keeps the word in memory, this keeps it in the account.
        // Signed out (401) or offline: it stays in memory for this page only.
        spell::set_add_hook(|word| {
            let word = word.to_string();
            wasm_bindgen_futures::spawn_local(async move {
                if let Err(e) = starbase_spell::web::add(&word).await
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
            let words = starbase_spell::web::list().await.unwrap_or_default();
            // Also what bumps the engine's generation, so underlines are worked out again.
            spell::set_user_words(words);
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
