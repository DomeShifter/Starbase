//! Starbase's one spell checker, shared by Sheets, Docs, Kanban and Slides (board card #19).
//!
//! The engine is craft-proof (the WordCraft family's Hunspell reader and suggester, the same
//! code Docs already ships). This crate adds what Starbase needs on top:
//! - a [`Language`]: UK English (the default) or US English;
//! - one language's data loaded at a time, from text, so the web build can fetch
//!   `data/<lang>/spelling.{aff,dic}` the first time it is needed ([`Speller::from_hunspell`]);
//!   with the `embed` feature the data is built in instead ([`Speller::embedded`]);
//! - ignore rules ([`Options`]): numbers, web and email addresses, ALL CAPS, and (for Sheets
//!   cells only) Capitalised words;
//! - a modern-words add-on ([`MODERN_WORDS`] plus craft-i18n's supplement) and the user's own
//!   words ([`Speller::set_user_words`]), both matched without regard to case.

pub mod own_words;
pub mod thesaurus;
pub mod web;
pub mod word_lists;
pub mod word_sync;

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use craft_proof::affix::AffixDict;

/// Starbase's own add-on list (`data/modern-words.txt`).
pub const MODERN_WORDS: &str = include_str!("../data/modern-words.txt");

/// craft-i18n's supplement of modern words (`chatgpt`, `emoji`, `livestream`…), one lowercase
/// base form per line.
pub const CRAFT_EXTRA: &str = include_str!("../data/en-us/en-extra.txt");

/// The SCOWL licence texts that must travel with any build that ships the dictionaries.
pub const SCOWL_NOTICE_EN_GB: &str = include_str!("../data/en-gb/LICENCE-SCOWL.txt");
/// See [`SCOWL_NOTICE_EN_GB`].
pub const SCOWL_NOTICE_EN_US: &str = include_str!("../data/en-us/LICENCE-SCOWL.txt");

/// Longest word the checker looks at; longer runs (hashes, pasted junk) are left alone.
pub const MAX_WORD_CHARS: usize = 64;

/// A spelling language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Language {
    /// British English, `-ise` spellings (organise, colour). James's default.
    #[default]
    EnGb,
    /// American English (organize, color).
    EnUs,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::EnGb, Language::EnUs];

    /// BCP 47 tag: `en-GB`, `en-US`.
    pub fn code(self) -> &'static str {
        match self {
            Language::EnGb => "en-GB",
            Language::EnUs => "en-US",
        }
    }

    /// Name for a settings list.
    pub fn label(self) -> &'static str {
        match self {
            Language::EnGb => "English (UK)",
            Language::EnUs => "English (US)",
        }
    }

    /// The name written out, for the drop-downs in Settings.
    pub fn name(self) -> &'static str {
        match self {
            Language::EnGb => "British English (UK)",
            Language::EnUs => "American English (US)",
        }
    }

    /// Parse a stored tag (`en-GB`, `en_gb`, `en-us`…); anything else is `None`.
    pub fn from_code(code: &str) -> Option<Language> {
        match code.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "en-gb" | "en-uk" => Some(Language::EnGb),
            "en-us" | "en" => Some(Language::EnUs),
            _ => None,
        }
    }

    /// Folder of this language's files under `data/` (and under the web build's static
    /// `spell/` folder): `en-gb`, `en-us`.
    pub fn dir(self) -> &'static str {
        match self {
            Language::EnGb => "en-gb",
            Language::EnUs => "en-us",
        }
    }

    /// Paths of the `.aff` and `.dic` files relative to the data folder.
    pub fn data_files(self) -> (String, String) {
        (format!("{}/spelling.aff", self.dir()), format!("{}/spelling.dic", self.dir()))
    }
}

/// What the checker skips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// Words containing a digit (`B2B`, `mp3`, `2nd`).
    pub ignore_numbers: bool,
    /// Web and email addresses (`https://…`, `www.…`, `a@b.org`).
    pub ignore_internet: bool,
    /// Words in capitals (`NASA`, `API`).
    pub ignore_all_caps: bool,
    /// Words starting with a capital (`Proxmox`): taken as names. On in Sheets cells only,
    /// where a cell often holds just a name; off in Docs and Kanban.
    pub skip_capitalised: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { ignore_numbers: true, ignore_internet: true, ignore_all_caps: true, skip_capitalised: false }
    }
}

impl Options {
    /// The Sheets cell setting: as [`Options::default`] plus Capitalised words skipped.
    pub fn sheets_cell() -> Options {
        Options { skip_capitalised: true, ..Options::default() }
    }
}

/// A loaded language plus the add-on and user words.
pub struct Speller {
    lang: Language,
    dict: AffixDict,
    /// Modern words (ours + craft-i18n's), lower case.
    extra: HashSet<String>,
    /// The user's own words: by key ([`own_words::key`]), as they were typed.
    user: HashMap<String, String>,
}

/// Lower-cased word lines of a list (`#` comments and blanks skipped).
fn list_words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_lowercase)
}

impl Speller {
    /// Build from a language's Hunspell `.aff` and `.dic` text (what the browser fetched).
    pub fn from_hunspell(lang: Language, aff: &str, dic: &str) -> Result<Speller, String> {
        let dict = AffixDict::from_hunspell_english(aff, dic, &[])?;
        let extra = list_words(MODERN_WORDS).chain(list_words(CRAFT_EXTRA)).collect();
        Ok(Speller { lang, dict, extra, user: HashMap::new() })
    }

    /// The built-in data for `lang` (feature `embed`, and tests).
    #[cfg(any(test, feature = "embed"))]
    pub fn embedded(lang: Language) -> Speller {
        let (aff, dic) = match lang {
            Language::EnGb => (include_str!("../data/en-gb/spelling.aff"), include_str!("../data/en-gb/spelling.dic")),
            Language::EnUs => (include_str!("../data/en-us/spelling.aff"), include_str!("../data/en-us/spelling.dic")),
        };
        Speller::from_hunspell(lang, aff, dic).expect("the embedded dictionary parses")
    }

    pub fn language(&self) -> Language {
        self.lang
    }

    /// Replace the user's own words (from the account's server-side list).
    pub fn set_user_words<I, S>(&mut self, words: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.user.clear();
        words.into_iter().for_each(|w| self.add_user_word(w.as_ref()));
    }

    /// Add one user word ("Add to dictionary").
    pub fn add_user_word(&mut self, word: &str) {
        let w = own_words::key(word);
        if !w.is_empty() {
            self.user.insert(w, word.trim().to_string());
        }
    }

    /// Is `w` (lower case) in the add-on or user lists, directly or as a simple inflection?
    fn in_lists(&self, w: &str) -> bool {
        let has = |s: &str| self.extra.contains(s) || self.user.contains_key(s);
        if has(w) {
            return true;
        }
        const ENDINGS: [(&str, &str); 10] =
            [("'s", ""), ("s", ""), ("es", ""), ("ies", "y"), ("ed", ""), ("ed", "e"), ("ing", ""), ("ing", "e"), ("er", ""), ("ers", "")];
        ENDINGS.iter().any(|(end, add)| w.strip_suffix(end).is_some_and(|stem| !stem.is_empty() && has(&format!("{stem}{add}"))))
    }

    /// Is `word` spelt right, ignoring the skip rules?
    fn known(&self, word: &str) -> bool {
        let w = own_words::plain(word);
        if self.dict.check(&w) || self.in_lists(&w.to_lowercase()) {
            return true;
        }
        // Possessive: James's, Starbase's.
        if let Some(base) = w.strip_suffix("'s").or_else(|| w.strip_suffix("'S"))
            && !base.is_empty()
            && self.known(base)
        {
            return true;
        }
        // Hyphenated: right when every part is.
        if w.contains('-') {
            let parts: Vec<&str> = w.split('-').filter(|p| !p.is_empty()).collect();
            return parts.len() > 1 && parts.iter().all(|p| self.known(p));
        }
        false
    }

    /// Is `word` spelt right under `opts` (skipped words count as right)?
    pub fn is_correct(&self, word: &str, opts: &Options) -> bool {
        skipped(word, opts) || self.known(word)
    }

    /// Byte ranges of the misspelt words in `text`.
    pub fn check(&self, text: &str, opts: &Options) -> Vec<Range<usize>> {
        let addresses = if opts.ignore_internet { address_ranges(text) } else { Vec::new() };
        craft_proof::words(text)
            .into_iter()
            .filter(|&(a, b)| !addresses.iter().any(|r| r.start <= a && b <= r.end))
            .filter(|&(a, b)| !self.is_correct(&text[a..b], opts))
            .map(|(a, b)| a..b)
            .collect()
    }

    /// Up to `n` suggestions for `word`, best first: the dictionary's, then close add-on and
    /// user words.
    pub fn suggest(&self, word: &str, n: usize) -> Vec<String> {
        if n == 0 || word.chars().count() > MAX_WORD_CHARS {
            return Vec::new();
        }
        // Add-on and user words close to `word` (two edits at most), nearest first.
        let lower: Vec<char> = word.to_lowercase().chars().collect();
        let mut near: Vec<(usize, &String)> = self
            .user
            .iter()
            .chain(self.extra.iter().map(|w| (w, w)))
            .filter_map(|(k, c)| {
                let d = distance(&lower, &k.chars().collect::<Vec<_>>(), 2);
                (d <= 2).then_some((d, c))
            })
            .collect();
        near.sort();
        let near: Vec<(usize, String)> = near.into_iter().map(|(d, c)| (d, match_case(word, c))).collect();
        // One edit away (a typo of the user's own or a modern word) comes before the dictionary.
        let mut out: Vec<String> = near.iter().filter(|(d, _)| *d <= 1).map(|(_, c)| c.clone()).collect();
        // Single words first: Hunspell also offers splits ("col our" for "colour" in en-US).
        let (one, split): (Vec<String>, Vec<String>) = self.dict.suggest(word, n).into_iter().partition(|s| !s.contains(' '));
        let two = near.into_iter().filter(|(d, _)| *d == 2).map(|(_, c)| c);
        for s in one.into_iter().chain(two).chain(split) {
            if !out.iter().any(|o| o.eq_ignore_ascii_case(&s)) {
                out.push(s);
            }
        }
        out.truncate(n);
        out
    }
}

/// `w` with `like`'s capitalisation (first letter or all caps).
fn match_case(like: &str, w: &str) -> String {
    let letters: Vec<char> = like.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        return w.to_uppercase();
    }
    let mut cs = w.chars();
    match (like.chars().next(), cs.next()) {
        (Some(l), Some(f)) if l.is_uppercase() => f.to_uppercase().chain(cs).collect(),
        _ => w.to_string(),
    }
}

/// Is `word` skipped by `opts` (or by its length)?
pub fn skipped(word: &str, opts: &Options) -> bool {
    if word.chars().count() > MAX_WORD_CHARS || !word.chars().any(char::is_alphabetic) {
        return true;
    }
    if opts.ignore_numbers && word.chars().any(|c| c.is_ascii_digit()) {
        return true;
    }
    let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
    if opts.ignore_all_caps && letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        return true;
    }
    opts.skip_capitalised && letters.first().is_some_and(|c| c.is_uppercase())
}

/// Byte ranges of the whitespace-separated tokens that look like web or email addresses.
fn address_ranges(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = None;
    let mut push = |a: usize, b: usize| {
        let t = text[a..b].trim_matches(|c: char| matches!(c, '(' | ')' | '<' | '>' | '"' | ',' | ';'));
        let l = t.to_ascii_lowercase();
        let email = t.split_once('@').is_some_and(|(u, d)| !u.is_empty() && d.contains('.'));
        if l.contains("://") || l.starts_with("www.") || email {
            out.push(a..b);
        }
    };
    for (i, c) in text.char_indices() {
        match (start, c.is_whitespace()) {
            (None, false) => start = Some(i),
            (Some(s), true) => {
                push(s, i);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        push(s, text.len());
    }
    out
}

/// Damerau-Levenshtein distance between `a` and `b`, stopping early above `max`.
fn distance(a: &[char], b: &[char], max: usize) -> usize {
    if a.len().abs_diff(b.len()) > max {
        return max + 1;
    }
    let w = b.len() + 1;
    let mut d = vec![0usize; (a.len() + 1) * w];
    for i in 0..=a.len() {
        d[i * w] = i;
    }
    for (j, v) in d.iter_mut().enumerate().take(w) {
        *v = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (d[(i - 1) * w + j] + 1).min(d[i * w + j - 1] + 1).min(d[(i - 1) * w + j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(d[(i - 2) * w + j - 2] + 1);
            }
            d[i * w + j] = v;
        }
    }
    d[a.len() * w + b.len()]
}

#[cfg(test)]
mod tests;
