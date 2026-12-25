//! What the character picker can offer: the characters with their names, search words and tabs
//! (`words.tsv` and `tabs.tsv`, written by `build_words.py`), and the search through them.
use std::collections::HashMap;
use std::sync::OnceLock;

/// One character (or a ready-made pair such as χ²).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub text: &'static str,
    pub name: &'static str,
    /// Our own words for it, with spaces between: they count as much as the name.
    pub also: &'static str,
    /// More words to find it by.
    pub words: &'static str,
    /// Nobody can see this character: what it is for, shown beside its name.
    pub about: Option<&'static str>,
}

/// One tab: its name, what its button shows, and its characters (places in [`Library::entries`]).
#[derive(Debug)]
pub struct Tab {
    pub name: &'static str,
    pub icon: &'static str,
    pub items: Vec<u32>,
}

/// A list to pick from. The order of `entries` is the order of equally good finds.
#[derive(Debug)]
pub struct Library {
    pub entries: Vec<Entry>,
    pub tabs: Vec<Tab>,
    places: HashMap<&'static str, u32>,
}

/// The buttons of the tabs in `tabs.tsv`, in its order.
const ICONS: [&str; 9] = ["–", "±", "Ω", "ə", "é", "£", "→", "■", "Ж"];
/// Recent shows these while nothing was used yet ("Often used").
/// (In a file: the page draws them, not the fonts of our buttons.)
pub fn often_used() -> Vec<&'static str> {
    include_str!("often-used.txt").split_whitespace().collect()
}

/// The special characters. Read from the program's own lists the first time.
pub fn special_characters() -> &'static Library {
    static L: OnceLock<Library> = OnceLock::new();
    L.get_or_init(|| {
        let entries: Vec<Entry> = include_str!("words.tsv").lines().filter_map(entry).collect();
        let places: HashMap<&'static str, u32> = entries.iter().zip(0u32..).map(|(e, i)| (e.text, i)).collect();
        let tabs = include_str!("tabs.tsv")
            .lines()
            .zip(ICONS)
            .filter_map(|(l, icon)| {
                let (name, items) = l.split_once('\t')?;
                let mut items: Vec<u32> = items.split(' ').filter_map(|t| places.get(t).copied()).collect();
                if name == "Punctuation" {
                    items.extend(entries.iter().zip(0u32..).filter(|(e, _)| e.about.is_some()).map(|(_, i)| i));
                }
                Some(Tab { name, icon, items })
            })
            .collect();
        Library { entries, tabs, places }
    })
}

fn entry(line: &'static str) -> Option<Entry> {
    let mut f = line.split('\t');
    let codes = f.next()?;
    let text: String = codes.split(' ').map(|c| u32::from_str_radix(c, 16).ok().and_then(char::from_u32)).collect::<Option<_>>()?;
    Some(Entry { text: Box::leak(text.into_boxed_str()), name: f.next()?, also: f.next()?, words: f.next()?, about: f.next() })
}

/// "U+2260", or "U+0078 U+0304" for a pair.
pub fn code(text: &str) -> String {
    text.chars().map(|c| format!("U+{:04X}", u32::from(c))).collect::<Vec<_>>().join(" ")
}

/// The character a typed code means: `U+00B0`, `0x00B0` or `00B0` (then four to six figures).
pub fn typed_code(query: &str) -> Option<char> {
    let q = query.trim();
    let marked = ["U+", "u+", "0x", "0X"].iter().find_map(|p| q.strip_prefix(p));
    let hex = marked.unwrap_or(q);
    let right =
        hex.chars().all(|c| c.is_ascii_hexdigit()) && if marked.is_some() { (1..=6).contains(&hex.len()) } else { (4..=6).contains(&hex.len()) };
    right.then(|| u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)).flatten()
}

/// How `token` occurs in `text` at the beginning of a word: as a whole word, or as a beginning.
fn occurs(text: &str, token: &str) -> Option<bool> {
    let mut found = None;
    let mut before = None;
    for (i, c) in text.char_indices() {
        if !before.is_some_and(char::is_alphanumeric) {
            let mut rest = text[i..].chars();
            if token.chars().all(|t| rest.next().is_some_and(|r| r.to_lowercase().eq(t.to_lowercase()))) {
                if rest.next().is_none_or(|n| !n.is_alphanumeric()) {
                    return Some(true);
                }
                found = Some(false);
            }
        }
        before = Some(c);
    }
    found
}

/// The name without the words everybody leaves out: "degree sign" is "degree", "Greek letter chi" is "chi".
fn short(name: &str) -> &str {
    let n = ["Greek letter ", "phonetic letter "].iter().find_map(|p| name.strip_prefix(p)).unwrap_or(name);
    [" sign", " mark"].iter().find_map(|p| n.strip_suffix(p)).unwrap_or(n)
}

/// How well `e` answers `query` (0 = best), or `None`: every typed word must begin a word of the
/// name or the search words. The whole name, a whole word of the name (or of ours for it), a whole
/// search word, then beginnings in the same order. A mark that is put on another character is
/// never found by its name before a character of its own.
fn rank(e: &Entry, query: &str, tokens: &[&str]) -> Option<u8> {
    if e.text == query {
        return Some(0);
    }
    let (mut whole_name, mut whole, mut in_name) = (true, true, true);
    for t in tokens {
        let (name, word) = (occurs(e.name, t).max(occurs(e.also, t)), occurs(e.words, t));
        if name.is_none() && word.is_none() {
            return None;
        }
        whole_name &= name == Some(true);
        whole &= name == Some(true) || word == Some(true);
        in_name &= name.is_some();
    }
    let (query, name) = (query.to_lowercase(), e.name.to_lowercase());
    Some(match () {
        () if name.starts_with("combining") => 4 + u8::from(!whole),
        () if name == query || short(e.name).to_lowercase() == query => 1,
        () if whole_name => 2,
        () if whole => 3,
        () if name.starts_with(&query) => 5,
        () if in_name => 6,
        () => 7,
    })
}

impl Library {
    /// The place of `text`, if it is offered.
    pub fn find(&self, text: &str) -> Option<u32> {
        self.places.get(text).copied()
    }

    /// What `query` finds, best first; equally good ones: `recent` first, then the list's own order
    /// (a single character before a ready-made pair). A typed code puts its character first.
    pub fn search(&self, query: &str, recent: &[u32]) -> Vec<u32> {
        let query = query.split_whitespace().collect::<Vec<_>>().join(" ");
        let tokens: Vec<&str> = query.split(' ').filter(|t| !t.is_empty()).collect();
        if tokens.is_empty() {
            return Vec::new();
        }
        let coded = typed_code(&query).and_then(|c| self.find(c.encode_utf8(&mut [0; 4])));
        let mut hits: Vec<_> = self
            .entries
            .iter()
            .zip(0u32..)
            .filter_map(|(e, i)| {
                let r = if Some(i) == coded { 0 } else { rank(e, &query, &tokens)? };
                let recent = recent.iter().position(|x| *x == i).unwrap_or(usize::MAX);
                Some((r, recent, e.about.is_none() && e.text.chars().count() > 1, i))
            })
            .collect();
        hits.sort_unstable();
        hits.into_iter().map(|h| h.3).collect()
    }
}
