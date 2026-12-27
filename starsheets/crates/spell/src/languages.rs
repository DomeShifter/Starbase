//! The languages Starbase can check: ONE table. Every place that offers, stores, fetches or checks a
//! language reads it (the menus, Settings, the settings rules, the server's grammar route, Docs, Slides).
//! A new language is a row here, its files under `data/<dir>/` and a release; no screen changes.

use std::borrow::Cow;

/// How a language's `.aff` and `.dic` files are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    /// ISO 8859-1, as many older Hunspell dictionaries are.
    Latin1,
}

impl Encoding {
    pub fn read(self, bytes: &[u8]) -> Cow<'_, str> {
        match self {
            Encoding::Utf8 => String::from_utf8_lossy(bytes),
            Encoding::Latin1 => bytes.iter().map(|&b| b as char).collect::<String>().into(),
        }
    }
}

/// Which way craft-proof reads the dictionary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reader {
    /// Leaves out flag-based compounding, which English files name and don't need.
    English,
    /// Everything the files say, compounds included.
    General,
}

/// One row of the table.
#[derive(Debug)]
pub struct Row {
    /// BCP 47 tag, as it is stored: `en-GB`.
    pub code: &'static str,
    /// Other spellings of the tag that mean this row (small letters).
    pub also: &'static [&'static str],
    /// In menus: `English (UK)`.
    pub label: &'static str,
    /// Written out, in Settings: `British English (UK)`.
    pub name: &'static str,
    /// In a sentence: `British English`.
    pub short: &'static str,
    /// Folder under `data/` (and under the site's `/spell/`).
    pub dir: &'static str,
    pub encoding: Encoding,
    pub reader: Reader,
    /// Lists of extra words that are right (one a line).
    pub extra: &'static [&'static str],
    /// An own word is also right with an ending: what is taken off, and what comes in its place.
    pub endings: &'static [(&'static str, &'static str)],
    /// What stands against the front of any word (French `l'`), small letters.
    pub before: &'static [&'static str],
    /// What stands against the end of any word (English `'s`), small letters.
    pub after: &'static [&'static str],
    /// Its name for the grammar server; `None`: grammar isn't checked.
    pub grammar: Option<&'static str>,
    /// The grammar server's own spelling rules for it: the dictionary here does spelling.
    pub grammar_spelling: &'static [&'static str],
    /// Its list of synonyms under `data/`.
    pub synonyms: Option<&'static str>,
    /// Tags of a deck's text (small letters) that this dictionary answers for when it is chosen.
    pub deck_tags: &'static [&'static str],
    /// The files, for builds that carry them.
    #[cfg(any(test, feature = "embed"))]
    pub files: (&'static [u8], &'static [u8]),
}

const ENGLISH_ENDINGS: &[(&str, &str)] =
    &[("'s", ""), ("s", ""), ("es", ""), ("ies", "y"), ("ed", ""), ("ed", "e"), ("ing", ""), ("ing", "e"), ("er", ""), ("ers", "")];
/// The chosen English answers for all of them: UK or US is the person's choice, not each deck's.
const ENGLISH_DECKS: &[&str] = &["en", "en-us", "en-gb", "en-au", "en-ca", "en-nz", "en-ie", "en-za", "en-in"];
const ENGLISH_EXTRA: &[&str] = &[crate::MODERN_WORDS, crate::CRAFT_EXTRA];

/// The first row is the default. Of a language with several rows, the first also stands for the
/// regions that have none ([`Language::for_tag`]).
static ROWS: [Row; 2] = [
    Row {
        code: "en-GB",
        also: &["en-uk"],
        label: "English (UK)",
        name: "British English (UK)",
        short: "British English",
        dir: "en-gb",
        encoding: Encoding::Utf8,
        reader: Reader::English,
        extra: ENGLISH_EXTRA,
        endings: ENGLISH_ENDINGS,
        before: &[],
        after: &["'s"],
        grammar: Some("en-GB"),
        grammar_spelling: &["MORFOLOGIK_RULE_EN_GB"],
        synonyms: Some(crate::thesaurus::FILE),
        deck_tags: ENGLISH_DECKS,
        #[cfg(any(test, feature = "embed"))]
        files: (include_bytes!("../data/en-gb/spelling.aff"), include_bytes!("../data/en-gb/spelling.dic")),
    },
    Row {
        code: "en-US",
        also: &["en"],
        label: "English (US)",
        name: "American English (US)",
        short: "US English",
        dir: "en-us",
        encoding: Encoding::Utf8,
        reader: Reader::English,
        extra: ENGLISH_EXTRA,
        endings: ENGLISH_ENDINGS,
        before: &[],
        after: &["'s"],
        grammar: Some("en-US"),
        grammar_spelling: &["MORFOLOGIK_RULE_EN_US"],
        synonyms: Some(crate::thesaurus::FILE),
        deck_tags: ENGLISH_DECKS,
        #[cfg(any(test, feature = "embed"))]
        files: (include_bytes!("../data/en-us/spelling.aff"), include_bytes!("../data/en-us/spelling.dic")),
    },
];

static ALL: [Language; 2] = [Language(&ROWS[0]), Language(&ROWS[1])];

/// A spelling language: a row of the table. The default is the first one, British English.
#[derive(Clone, Copy)]
pub struct Language(&'static Row);

#[allow(non_upper_case_globals, reason = "named as the enum's values were")]
impl Language {
    pub const EnGb: Language = Language(&ROWS[0]);
    pub const EnUs: Language = Language(&ROWS[1]);
}

impl Language {
    /// Every language there is a dictionary for, in the order the menus show them.
    pub fn all() -> &'static [Language] {
        #[cfg(any(test, feature = "pretend"))]
        if let Some(more) = crate::pretend::table() {
            return more;
        }
        &ALL
    }

    #[cfg(any(test, feature = "pretend"))]
    pub(crate) const fn of(row: &'static Row) -> Language {
        Language(row)
    }

    pub fn row(self) -> &'static Row {
        self.0
    }

    /// BCP 47 tag: `en-GB`, `en-US`.
    pub fn code(self) -> &'static str {
        self.0.code
    }

    /// Name for a menu.
    pub fn label(self) -> &'static str {
        self.0.label
    }

    /// The name written out, for the drop-downs in Settings.
    pub fn name(self) -> &'static str {
        self.0.name
    }

    /// The names of all, for a drop-down.
    pub fn names() -> Vec<&'static str> {
        Self::all().iter().map(|l| l.name()).collect()
    }

    /// Where this one stands in [`Language::all`].
    pub fn place(self) -> usize {
        Self::all().iter().position(|l| *l == self).unwrap_or_default()
    }

    /// The language at a place of [`Language::all`]; the default when there is none.
    pub fn at(place: usize) -> Language {
        Self::all().get(place).copied().unwrap_or_default()
    }

    /// Parse a stored tag (`en-GB`, `en_gb`, `en-us`…); anything else is `None`.
    pub fn from_code(code: &str) -> Option<Language> {
        let code = code.trim().replace('_', "-").to_ascii_lowercase();
        Self::all().iter().copied().find(|l| l.0.code.eq_ignore_ascii_case(&code) || l.0.also.contains(&code.as_str()))
    }

    /// The dictionary that checks text with this tag: its own, else the first of the same language
    /// (`en-AU` is checked as British). `None`: Starbase has none for it.
    pub fn for_tag(tag: &str) -> Option<Language> {
        let first = |t: &str| t.trim().split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase();
        Self::from_code(tag).or_else(|| Self::all().iter().copied().find(|l| first(l.0.code) == first(tag)))
    }

    /// Folder of this language's files under `data/` (and under the site's `/spell/`).
    pub fn dir(self) -> &'static str {
        self.0.dir
    }

    /// Paths of the `.aff` and `.dic` files relative to the data folder.
    pub fn data_files(self) -> (String, String) {
        (format!("{}/spelling.aff", self.dir()), format!("{}/spelling.dic", self.dir()))
    }
}

impl Default for Language {
    fn default() -> Self {
        ALL[0]
    }
}

impl PartialEq for Language {
    fn eq(&self, other: &Self) -> bool {
        self.0.code == other.0.code
    }
}

impl Eq for Language {}

impl std::hash::Hash for Language {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.code.hash(state);
    }
}

impl std::fmt::Debug for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Language({})", self.0.code)
    }
}
