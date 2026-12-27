//! A person's own words, the same rules for the server and every app: what counts as one word
//! ([`key`]), what is kept with it ([`Entry`]), and what a change does to the list ([`apply`]).

use std::collections::BTreeMap;

use serde_json::{Map, Value};
use unicode_normalization::UnicodeNormalization;

use crate::{Language, MAX_WORD_CHARS, cut_end, cut_front};

/// Most words an account can keep.
pub const MAX_WORDS: usize = 5000;
/// Most letters of JSON the extras of one word may take.
const MAX_EXTRA: usize = 1000;

/// `word` as spelling compares it: one kind of apostrophe, "é" as one letter.
pub fn plain(word: &str) -> String {
    word.trim().replace('’', "'").nfc().collect()
}

/// What makes two spellings the same word: [`plain`], in small letters.
pub fn key(word: &str) -> String {
    plain(word).to_lowercase().nfc().collect()
}

/// One word as it was typed, and what is known about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub text: String,
    /// `added` (a date), `langs`, and whatever a newer version keeps: passed on as it is.
    pub extra: Map<String, Value>,
}

/// A person's words by [`key`].
pub type Words = BTreeMap<String, Entry>;

impl Entry {
    pub fn new(text: &str) -> Entry {
        Entry { text: text.trim().to_string(), extra: Map::new() }
    }

    pub fn key(&self) -> String {
        key(&self.text)
    }

    /// The same word spelt `text`, with everything known about it.
    pub fn spelt(&self, text: &str) -> Entry {
        Entry { text: text.trim().to_string(), extra: self.extra.clone() }
    }

    /// As it is sent: `{"as": "Fenwick", "added": "2026-12-25"}`.
    pub fn to_json(&self) -> Value {
        let mut m = self.extra.clone();
        m.insert("as".into(), self.text.clone().into());
        Value::Object(m)
    }

    /// Reads [`to_json`](Self::to_json), or a plain word.
    pub fn from_json(v: &Value) -> Option<Entry> {
        if let Some(text) = v.as_str() {
            return Some(Entry::new(text));
        }
        let mut extra = v.as_object()?.clone();
        let text = extra.remove("as")?.as_str()?.trim().to_string();
        Some(Entry { text, extra })
    }

    /// Why this can't be kept, in words.
    pub fn check(&self) -> Result<(), &'static str> {
        let k = self.key();
        let date = |v: &Value| v.is_null() || v.as_str().is_some_and(|d| d.len() == 10 && d.bytes().all(|b| b.is_ascii_digit() || b == b'-'));
        let tags = |v: &Value| v.as_array().is_some_and(|a| a.iter().all(Value::is_string));
        if k.is_empty() {
            Err("Type a word first.")
        } else if self.text.chars().count().max(k.chars().count()) > MAX_WORD_CHARS {
            Err("That word is too long (64 letters at most).")
        } else if k.chars().any(char::is_control) {
            Err("That isn't a word.")
        } else if !self.extra.get("added").is_none_or(date)
            || !self.extra.get("langs").is_none_or(tags)
            || Value::Object(self.extra.clone()).to_string().len() > MAX_EXTRA
        {
            Err("That word came with details that can't be kept.")
        } else {
            Ok(())
        }
    }
}

/// A word to take out: any spelling of it, or only while it is still what `like` says (Undo never
/// takes what somebody else put there since).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Take {
    Word(String),
    Like(Entry),
}

impl Take {
    pub fn key(&self) -> String {
        match self {
            Take::Word(w) => key(w),
            Take::Like(e) => e.key(),
        }
    }

    pub(crate) fn fits(&self, there: &Entry) -> bool {
        match self {
            Take::Word(_) => true,
            Take::Like(e) => e.text == there.text && e.extra.iter().all(|(k, v)| there.extra.get(k).unwrap_or(&Value::Null) == v),
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            Take::Word(w) => w.clone().into(),
            Take::Like(e) => e.to_json(),
        }
    }

    pub fn from_json(v: &Value) -> Option<Take> {
        match v {
            Value::String(w) => Some(Take::Word(w.clone())),
            _ => Entry::from_json(v).map(Take::Like),
        }
    }
}

/// One change of the list: first out, then in, all of it or nothing. An edit is one change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub remove: Vec<Take>,
    pub add: Vec<Entry>,
}

/// What a change really did, with everything that was known about the words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Did {
    pub removed: Vec<Entry>,
    pub added: Vec<Entry>,
    /// Words that did not fit any more ([`MAX_WORDS`]).
    pub left_out: usize,
}

impl Did {
    /// Undo: the reverse of what was done, never of what was asked. `added` is said for every word
    /// put back (`null` = not known), so it is not new again.
    pub fn undo(&self) -> Change {
        let back = |e: &Entry| {
            let mut e = e.clone();
            e.extra.entry("added").or_insert(Value::Null);
            e
        };
        Change { remove: self.added.iter().cloned().map(Take::Like).collect(), add: self.removed.iter().map(back).collect() }
    }

    pub fn to_json(&self) -> Value {
        let all = |l: &[Entry]| l.iter().map(Entry::to_json).collect::<Vec<_>>();
        serde_json::json!({ "removed": all(&self.removed), "added": all(&self.added), "left_out": self.left_out })
    }

    pub fn from_json(v: &Value) -> Did {
        let all = |name: &str| v[name].as_array().map(|a| a.iter().filter_map(Entry::from_json).collect()).unwrap_or_default();
        Did { removed: all("removed"), added: all("added"), left_out: v["left_out"].as_u64().unwrap_or(0) as usize }
    }
}

/// Makes `change` in `list`. A word that is there already stays as it is. `today` = the date of a
/// new word that says nothing about it.
pub fn apply(list: &mut Words, change: &Change, today: Option<&str>) -> Did {
    let mut did = Did::default();
    for t in &change.remove {
        let k = t.key();
        if list.get(&k).is_some_and(|there| t.fits(there)) {
            did.removed.extend(list.remove(&k));
        }
    }
    for e in &change.add {
        let k = e.key();
        if k.is_empty() || list.contains_key(&k) {
            continue;
        }
        if list.len() >= MAX_WORDS {
            did.left_out += 1;
            continue;
        }
        let mut e = e.clone();
        if let Some(day) = today {
            e.extra.entry("added").or_insert_with(|| day.into());
        }
        e.extra.retain(|_, v| !v.is_null());
        did.added.push(e.clone());
        list.insert(k, e);
    }
    did
}

/// The own word that makes `word` right, as it is kept: "Fenwick" for "Fenwicks", "O'Brien" for "O’Brien's".
/// `lang` = the language of the text; without one only the word itself counts.
pub fn own_word<'a>(words: &'a Words, lang: Option<Language>, word: &str) -> Option<&'a Entry> {
    let w = key(word);
    if let Some(e) = words.get(&w) {
        return Some(e);
    }
    let row = lang?.row();
    let bare = row.after.iter().filter_map(|a| cut_end(&w, a)).chain(row.before.iter().filter_map(|b| cut_front(&w, b)));
    if let Some(e) = bare.filter(|b| !b.is_empty()).find_map(|b| own_word(words, lang, b)) {
        return Some(e);
    }
    // One letter with an ending is another word ("bed" is not the plural of anything kept as "b").
    let stem = |(end, add): &(&str, &str)| w.strip_suffix(end).filter(|s| s.chars().count() > 1).and_then(|s| words.get(&format!("{s}{add}")));
    if let Some(e) = row.endings.iter().find_map(stem) {
        return Some(e);
    }
    // "Fenwick-Jones": only when there is no doubt which part is meant.
    let mut own = w.split('-').filter(|p| !p.is_empty() && *p != w).filter_map(|p| own_word(words, lang, p));
    own.next().filter(|e| own.all(|other| other == *e))
}

/// The two parts a list is kept and sent in: `words` (the truth) and `more` (what else is known).
pub fn to_parts(list: &Words) -> (Vec<String>, Map<String, Value>) {
    let mut more = Map::new();
    for (k, e) in list {
        let mut m = e.extra.clone();
        if e.text != *k {
            m.insert("as".into(), e.text.clone().into());
        }
        if !m.is_empty() {
            more.insert(k.clone(), Value::Object(m));
        }
    }
    (list.keys().cloned().collect(), more)
}

/// Reads [`to_parts`]. `None` = this is not a list of words this version understands. Extras of a
/// word that isn't in `words` count for nothing.
pub fn from_parts(words: &Value, more: Option<&Value>) -> Option<Words> {
    let none = Map::new();
    let more = more.map_or(Some(&none), Value::as_object)?;
    let mut list = Words::new();
    for w in words.as_array()? {
        let w = w.as_str()?;
        let k = key(w);
        let mut extra = more.get(w).or_else(|| more.get(&k)).map_or(Some(Map::new()), |m| m.as_object().cloned())?;
        let text = match extra.remove("as") {
            Some(t) => t.as_str().filter(|t| key(t) == k).map(str::to_string),
            None => None,
        };
        list.entry(k.clone()).or_insert(Entry { text: text.unwrap_or(k), extra });
    }
    Some(list)
}

/// `key` with each kind of apostrophe, for a checker that compares letter by letter.
pub fn both_apostrophes(key: &str) -> Vec<String> {
    if key.contains('\'') { vec![key.to_string(), key.replace('\'', "’")] } else { vec![key.to_string()] }
}

#[cfg(test)]
#[path = "own_words_tests.rs"]
mod tests;
