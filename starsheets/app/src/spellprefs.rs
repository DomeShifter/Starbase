//! Spell check preferences of this app (on/off and UK or US English), kept in this browser, and
//! the pure rules for the account's word list: what the old `starsheets_words` list becomes on
//! import, and how many words fit. Each app keeps its own key, so Sheets, Docs and Slides can differ.

// The desktop app has no browser storage and no account: part of this is web-only.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use starbase_spell::{Language, MAX_WORD_CHARS};

/// `localStorage` key of the choice (shared by Sheets, Docs and Slides; follows the account
/// since card 142 slice 6b, `starbase_design::settings_view`).
#[allow(dead_code)]
pub const KEY: &str = starbase_design::settings_view::SPELL_KEY;
/// The old browser-only word list (one word per line), moved to the account the first time.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub const OLD_WORDS_KEY: &str = "starsheets_words";
/// Most words an account can keep (the server's limit, `MAX_WORDS` in its words.rs).
pub const MAX_WORDS: usize = 5000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpellPrefs {
    pub on: bool,
    pub lang: Language,
    /// Grammar check in Docs (blue underlines from the server's checker); only while `on`.
    pub grammar: bool,
}

impl Default for SpellPrefs {
    /// On, British English.
    fn default() -> Self {
        SpellPrefs { on: true, lang: Language::EnGb, grammar: true }
    }
}

impl SpellPrefs {
    pub fn to_json(self) -> String {
        serde_json::json!({ "on": self.on, "lang": self.lang.code(), "grammar": self.grammar }).to_string()
    }

    /// Reads what [`to_json`](Self::to_json) wrote; anything unreadable gives the default.
    pub fn from_json(text: &str) -> SpellPrefs {
        let v: serde_json::Value = serde_json::from_str(text).unwrap_or(serde_json::Value::Null);
        let d = SpellPrefs::default();
        SpellPrefs {
            on: v["on"].as_bool().unwrap_or(d.on),
            lang: v["lang"].as_str().and_then(Language::from_code).unwrap_or(d.lang),
            grammar: v["grammar"].as_bool().unwrap_or(d.grammar),
        }
    }

    /// The choice in use: the account's once it answers (card 142 slice 6b), else this browser's.
    pub fn load() -> SpellPrefs {
        #[cfg(target_arch = "wasm32")]
        if let Some(t) = starbase_design::settings_view::spell_text() {
            return SpellPrefs::from_json(&t);
        }
        SpellPrefs::default()
    }

    /// The account's choice when the engine answers (another computer's, Reset, Undo); `None` =
    /// not answered. `account` = what `settings_view::spell_read` gave.
    pub fn from_account(account: Option<Option<String>>) -> Option<SpellPrefs> {
        account.map(|t| t.as_deref().map(SpellPrefs::from_json).unwrap_or_default())
    }

    /// To the account when it answers, else this browser (card 142 slice 6b).
    pub fn save(self) {
        #[cfg(target_arch = "wasm32")]
        starbase_design::settings_view::spell_save(&self.to_json());
    }
}

/// The words of pasted or old text (one per line, or separated by commas or spaces): trimmed, lower
/// case, no duplicates, no longer than a word can be, and only as many as still fit next to
/// the `have` words the account already keeps.
pub fn import_words(text: &str, have: usize) -> Vec<String> {
    let room = MAX_WORDS.saturating_sub(have);
    let mut out: Vec<String> = Vec::new();
    if room == 0 {
        return out;
    }
    for w in text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let w = w.trim().to_lowercase();
        if w.is_empty() || w.chars().count() > MAX_WORD_CHARS || !w.chars().any(char::is_alphabetic) || out.contains(&w) {
            continue;
        }
        out.push(w);
        if out.len() >= room {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefs_round_trip_and_default() {
        assert_eq!(SpellPrefs::default(), SpellPrefs { on: true, lang: Language::EnGb, grammar: true });
        let p = SpellPrefs { on: false, lang: Language::EnUs, grammar: false };
        assert_eq!(SpellPrefs::from_json(&p.to_json()), p);
        assert_eq!(SpellPrefs::from_json("junk"), SpellPrefs::default());
        assert_eq!(SpellPrefs::from_json(r#"{"lang":"fr"}"#), SpellPrefs::default());
        assert!(!SpellPrefs::from_json(r#"{"on":false}"#).on);
    }

    #[test]
    fn s6b_the_account_answer_wins_once_it_comes() {
        // Card 142 slice 6b: not answered = keep what is in use; answered, never chosen = default.
        assert_eq!(SpellPrefs::from_account(None), None);
        assert_eq!(SpellPrefs::from_account(Some(None)), Some(SpellPrefs::default()));
        let p = SpellPrefs { on: false, lang: Language::EnUs, grammar: true };
        assert_eq!(SpellPrefs::from_account(Some(Some(p.to_json()))), Some(p));
        assert_eq!(KEY, "starsheets.spell", "the same key Docs and Slides read");
    }

    #[test]
    fn import_cleans_and_respects_the_limit() {
        assert_eq!(import_words("Kanban\n kanban \nstarbase, Priya\n\n123\n", 0), vec!["kanban", "starbase", "priya"]);
        assert!(import_words(&"x".repeat(MAX_WORD_CHARS + 1), 0).is_empty());
        let many: String = (0..20).map(|i| format!("w{}x\n", "a".repeat(i + 1))).collect();
        assert_eq!(import_words(&many, MAX_WORDS - 3).len(), 3);
        assert!(import_words("a\nb", MAX_WORDS).is_empty());
    }
}
