//! Starbase's thesaurus (card 239): the synonyms Docs shows when a word is double-clicked.
//!
//! The list is one text file, `data/thesaurus/en.tsv` (served at `/spell/<hash>/thesaurus/en.tsv`,
//! so a new list gets a new URL and an old cached copy is never mixed in). One line per word:
//!
//! ```text
//! held<TAB>verb kept in the hand: gripped, clutched | verb organised an event: hosted, staged
//! ```
//!
//! Keys are lower case, UK spelling, inflected forms included (held, running: no re-inflection at
//! run time). `-` (or nothing) after the tab = no entry. Lines starting with `#` are comments.
//! The text is kept as one string and searched in place: a sorted table of line offsets and a
//! binary search, never a hash map (the real list has 10,000 and later 60,000 words).
use std::sync::{Arc, PoisonError, RwLock};

/// The list's path under the spelling data (`data/thesaurus/en.tsv`).
pub const FILE: &str = "thesaurus/en.tsv";

/// One meaning of a word: part of speech, a short label, and its synonyms in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sense {
    pub pos: String,
    pub label: String,
    pub words: Vec<String>,
}

/// A loaded list.
pub struct Thesaurus {
    text: String,
    /// (key start, key end, entry end) per line with an entry, sorted by key.
    index: Vec<(u32, u32, u32)>,
}

impl Thesaurus {
    /// Reads the list. Lines without a tab, comments and empty entries are skipped.
    pub fn parse(text: String) -> Thesaurus {
        let mut index = Vec::new();
        let mut at = 0usize;
        for line in text.split_inclusive('\n') {
            let start = at;
            at += line.len();
            let body = line.trim_end_matches(['\n', '\r']);
            if body.starts_with('#') {
                continue;
            }
            let Some(tab) = body.find('\t') else { continue };
            let entry = body[tab + 1..].trim();
            if entry.is_empty() || entry == "-" {
                continue;
            }
            index.push((start as u32, (start + tab) as u32, (start + body.len()) as u32));
        }
        index.sort_by(|a, b| text[a.0 as usize..a.1 as usize].cmp(&text[b.0 as usize..b.1 as usize]));
        Thesaurus { text, index }
    }

    /// Number of words with an entry.
    pub fn len(&self) -> usize {
        self.index.len()
    }

    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    fn entry(&self, key: &str) -> Option<&str> {
        let i = self.index.binary_search_by(|e| self.text[e.0 as usize..e.1 as usize].cmp(key)).ok()?;
        let e = self.index[i];
        Some(&self.text[e.1 as usize + 1..e.2 as usize])
    }

    /// The meanings of `word` (any case), as the list gives them. Empty = no entry.
    pub fn lookup(&self, word: &str) -> Vec<Sense> {
        let key = word.to_lowercase();
        let Some(entry) = self.entry(&key) else { return Vec::new() };
        entry
            .split('|')
            .filter_map(|sense| {
                let (head, words) = sense.split_once(':')?;
                let head = head.trim();
                let (pos, label) = head.split_once(' ').unwrap_or((head, ""));
                let words: Vec<String> = words.split(',').map(str::trim).filter(|w| !w.is_empty()).map(String::from).collect();
                (!words.is_empty()).then(|| Sense { pos: pos.to_string(), label: label.trim().to_string(), words })
            })
            .collect()
    }
}

/// A clicked word split for the lookup: the word itself and what is kept after it ("'s").
pub fn split_possessive(word: &str) -> (&str, &str) {
    for tail in ["'s", "\u{2019}s"] {
        if let Some(stem) = word.strip_suffix(tail)
            && !stem.is_empty()
        {
            return (stem, &word[stem.len()..]);
        }
    }
    (word, "")
}

/// Whether `word` is one plain word worth a lookup: letters (and inner hyphens or apostrophes) only.
pub fn is_word(word: &str) -> bool {
    let (stem, _) = split_possessive(word);
    !stem.is_empty() && stem.chars().all(|c| c.is_alphabetic() || c == '-') && stem.chars().next().is_some_and(char::is_alphabetic)
}

/// The synonym written in the clicked word's case: "WALK" → "HIKE", "Walk" → "Hike", otherwise
/// as the list gives it.
pub fn match_case(original: &str, synonym: &str) -> String {
    let letters: Vec<char> = original.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        return synonym.to_uppercase();
    }
    if original.chars().next().is_some_and(char::is_uppercase) {
        let mut c = synonym.chars();
        return c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
    }
    synonym.to_string()
}

static LOADED: RwLock<Option<Arc<Thesaurus>>> = RwLock::new(None);

/// The list, once it has arrived (web: fetched after a document opens; desktop and tests: built in).
pub fn get() -> Option<Arc<Thesaurus>> {
    #[cfg(feature = "embed")]
    if LOADED.read().unwrap_or_else(PoisonError::into_inner).is_none() {
        install(Thesaurus::parse(include_str!("../data/thesaurus/en.tsv").to_string()));
    }
    LOADED.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Makes `t` the list every lookup uses.
pub fn install(t: Thesaurus) {
    *LOADED.write().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(t));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Thesaurus {
        Thesaurus::parse(include_str!("../data/thesaurus/en.tsv").to_string())
    }

    #[test]
    fn the_shipped_list_reads() {
        let t = list();
        assert!(t.len() > 17000, "the generated list has about 17,000 entries");
        let held = t.lookup("Held");
        assert_eq!(held[0].pos, "verb");
        assert!(held.iter().any(|s| s.words.iter().any(|w| w == "hosted")));
        assert_eq!(t.lookup("larger")[0].words, ["bigger", "greater"]);
        assert!(t.lookup("ystradfellte").is_empty(), "no entry");
    }

    #[test]
    fn the_shipped_list_is_sorted_and_every_row_parses() {
        let text = include_str!("../data/thesaurus/en.tsv");
        let mut last = "";
        let mut rows = 0;
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let (key, entry) = line.split_once('\t').expect("a tab in every row");
            assert!(last < key, "sorted, no duplicates: {last:?} before {key:?}");
            assert!(!entry.trim().is_empty() && entry.trim() != "-", "no empty rows: {key}");
            for sense in entry.split(" | ") {
                let (head, words) = sense.split_once(": ").unwrap_or_else(|| panic!("label: words in {key}"));
                assert!(head.contains(' '), "pos and label in {key}");
                assert!(!words.is_empty(), "words in {key}");
            }
            last = key;
            rows += 1;
        }
        assert_eq!(rows, list().len(), "every row is indexed");
    }

    #[test]
    fn rows_without_an_entry_and_comments_are_skipped() {
        let t = Thesaurus::parse("# note\nson\t-\nzz\tadj x: a, b\naa\tnoun y: c\nbad line\n".into());
        assert_eq!(t.len(), 2);
        assert!(t.lookup("son").is_empty());
        assert_eq!(t.lookup("aa")[0].words, ["c"]);
        assert_eq!(t.lookup("zz")[0].words, ["a", "b"]);
    }

    #[test]
    fn case_and_possessives() {
        assert_eq!(match_case("Walk", "hike"), "Hike");
        assert_eq!(match_case("WALK", "hike"), "HIKE");
        assert_eq!(match_case("walk", "Hike"), "Hike", "the list's own capitals stay");
        assert_eq!(match_case("I", "me"), "Me");
        assert_eq!(split_possessive("walk's"), ("walk", "'s"));
        assert_eq!(split_possessive("walk\u{2019}s"), ("walk", "\u{2019}s"));
        assert_eq!(split_possessive("walk"), ("walk", ""));
        assert!(is_word("walk's") && is_word("well-known"));
        assert!(!is_word("2024") && !is_word("") && !is_word("two words") && !is_word("-x"));
    }
}
