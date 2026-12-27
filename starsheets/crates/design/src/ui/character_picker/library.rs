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
    /// Which characters of `text` take the skin tone, by number ("04": the first and the fifth).
    pub tones: &'static str,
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
    /// Found before other equally good ones, best first. Empty: the entries are in that order themselves.
    pub(super) favourites: Vec<u32>,
    places: HashMap<String, u32>,
}

/// The buttons of the tabs in `tabs.tsv`, in its order.
const ICONS: [&str; 9] = ["–", "±", "Ω", "ə", "é", "£", "→", "■", "Ж"];
/// How many recent ones are kept in each half.
pub const RECENT: usize = 18;
/// The five skin tones Unicode has, light to dark. By their numbers: they only go into a text behind another
/// character, and are never drawn by the fonts of our buttons.
const TONES: std::ops::RangeInclusive<u32> = 0x1F3FB..=0x1F3FF;
const AS_EMOJI: char = '\u{FE0F}';

/// The two halves of the panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Half {
    Emoji,
    #[default]
    Characters,
}

impl Half {
    pub const ALL: [Half; 2] = [Half::Emoji, Half::Characters];

    pub fn other(self) -> Half {
        if self == Half::Emoji { Half::Characters } else { Half::Emoji }
    }

    pub fn name(self) -> &'static str {
        if self == Half::Emoji { "Emoji" } else { "Special characters" }
    }

    pub fn library(self) -> &'static Library {
        if self == Half::Emoji { emoji() } else { special_characters() }
    }

    /// Recent shows these while nothing was used yet ("Often used").
    /// (In a file: the page draws them, not the fonts of our buttons.)
    pub fn often_used(self) -> Vec<u32> {
        match self {
            Half::Emoji => emoji().favourites.iter().copied().take(RECENT).collect(),
            Half::Characters => include_str!("often-used.txt").split_whitespace().filter_map(|t| special_characters().find(t)).collect(),
        }
    }
}

/// `text` without its skin tone and without the sign that only asks for the emoji's picture.
fn plain(text: &str) -> String {
    text.chars().filter(|c| *c != AS_EMOJI && !TONES.contains(&u32::from(*c))).collect()
}

/// The emoji (card 625). Read from the program's own list the first time.
pub fn emoji() -> &'static Library {
    static L: OnceLock<Library> = OnceLock::new();
    L.get_or_init(|| {
        let (mut entries, mut tabs): (Vec<Entry>, Vec<Tab>) = (Vec::new(), Vec::new());
        for line in include_str!("emoji.tsv").lines() {
            let mut f = line.split('\t');
            let text = f.next().unwrap_or_default();
            let mut next = || f.next().unwrap_or_default();
            if text.is_empty() {
                tabs.push(Tab { name: next(), icon: next(), items: Vec::new() });
            } else if let (Some(tab), Ok(i)) = (tabs.last_mut(), u32::try_from(entries.len())) {
                tab.items.push(i);
                entries.push(Entry { text, name: next(), also: next(), words: next(), about: None, tones: next() });
            }
        }
        let places: HashMap<String, u32> = entries.iter().zip(0u32..).map(|(e, i)| (plain(e.text), i)).collect();
        let favourites = include_str!("emoji-favourites.txt").split_whitespace().filter_map(|t| places.get(&plain(t)).copied()).collect();
        Library { entries, tabs, favourites, places }
    })
}

/// The special characters. Read from the program's own lists the first time.
pub fn special_characters() -> &'static Library {
    static L: OnceLock<Library> = OnceLock::new();
    L.get_or_init(|| {
        let entries: Vec<Entry> = include_str!("words.tsv").lines().filter_map(entry).collect();
        let places: HashMap<String, u32> = entries.iter().zip(0u32..).map(|(e, i)| (e.text.to_string(), i)).collect();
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
        Library { entries, tabs, favourites: Vec::new(), places }
    })
}

fn entry(line: &'static str) -> Option<Entry> {
    let mut f = line.split('\t');
    let codes = f.next()?;
    let text: String = codes.split(' ').map(|c| u32::from_str_radix(c, 16).ok().and_then(char::from_u32)).collect::<Option<_>>()?;
    Some(Entry { text: Box::leak(text.into_boxed_str()), name: f.next()?, also: f.next()?, words: f.next()?, about: f.next(), tones: "" })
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
    let n = n.strip_prefix("flag: ").unwrap_or(n);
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

impl Entry {
    /// The text with skin tone `tone` (1 to 5, light to dark; 0 = yellow). Two people get the same one twice.
    pub fn toned(&self, tone: u8) -> std::borrow::Cow<'static, str> {
        let sign = usize::from(tone).checked_sub(1).and_then(|t| TONES.clone().nth(t)).and_then(char::from_u32);
        let Some(tone) = sign.filter(|_| !self.tones.is_empty()) else {
            return self.text.into();
        };
        let takes = |i: usize| self.tones.bytes().any(|d| usize::from(d.wrapping_sub(b'0')) == i);
        let mut out = String::new();
        for (i, c) in self.text.chars().enumerate() {
            // The tone takes the place of the sign that asks for the emoji's picture.
            if c != AS_EMOJI || i.checked_sub(1).is_none_or(|b| !takes(b)) {
                out.push(c);
            }
            if takes(i) {
                out.push(tone);
            }
        }
        out.into()
    }
}

impl Library {
    /// The place of `text` (an emoji: in any skin tone), if it is offered.
    pub fn find(&self, text: &str) -> Option<u32> {
        self.places.get(text).or_else(|| self.places.get(&plain(text)).filter(|_| !self.favourites.is_empty())).copied()
    }

    /// What `query` finds, best first; equally good ones: `recent` first, then our favourites, then the list's own order
    /// (a single character before a ready-made pair). A typed code puts its character first.
    pub fn search(&self, query: &str, recent: &[u32]) -> Vec<u32> {
        let query = query.split_whitespace().collect::<Vec<_>>().join(" ");
        let tokens: Vec<&str> = query.split(' ').filter(|t| !t.is_empty()).collect();
        if tokens.is_empty() {
            return Vec::new();
        }
        let coded = typed_code(&query)
            .and_then(|c| self.find(c.encode_utf8(&mut [0; 4])).filter(|i| self.entries.get(*i as usize).is_some_and(|e| e.text.chars().eq([c]))));
        let mut hits: Vec<_> = self
            .entries
            .iter()
            .zip(0u32..)
            .filter_map(|(e, i)| {
                let r = if Some(i) == coded { 0 } else { rank(e, &query, &tokens)? };
                let place = |list: &[u32]| list.iter().position(|x| *x == i).unwrap_or(usize::MAX);
                Some((r, place(recent), place(&self.favourites), e.about.is_none() && e.text.chars().count() > 1, i))
            })
            .collect();
        hits.sort_unstable();
        hits.into_iter().map(|h| h.4).collect()
    }
}
