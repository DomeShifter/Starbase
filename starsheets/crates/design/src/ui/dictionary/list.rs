//! What the list in "My dictionary" shows, and in which order: worked out once for each change of the
//! words, of what is typed in "Find a word" and of the order, not in every frame.

use std::collections::BTreeSet;

use starbase_spell::word_lists::fold;
use starbase_spell::word_sync::Book;

/// One word of the list.
#[derive(Clone, Debug)]
pub(super) struct Row {
    pub key: String,
    pub text: String,
    fold: String,
    /// "2026-12-25"; empty when nobody knows.
    pub added: String,
    new: bool,
}

/// One line: a word (of [`List::rows`]), or the heading over the words without a date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Item {
    Word(usize),
    Earlier,
}

/// What the rows were made from.
#[derive(Clone, Debug, PartialEq, Eq)]
struct From {
    version: u64,
    newest: bool,
    line: Option<String>,
}

#[derive(Default)]
pub(super) struct List {
    from: Option<From>,
    find: String,
    rows: Vec<Row>,
    pub items: Vec<Item>,
    /// How many words are shown.
    pub shown: usize,
}

impl List {
    /// Brings the list up to date. `line` = the word in the line somebody is typing in (its key, and as it
    /// was): it keeps its place, whatever is found or removed. `true` = something changed.
    pub fn update(&mut self, book: &Book, find: &str, newest: bool, line: Option<(&str, &str)>) -> bool {
        let find = fold(find);
        let from = From { version: book.version(), newest, line: line.map(|(k, _)| k.to_string()) };
        let same = self.from.as_ref() == Some(&from);
        if same && self.find == find {
            return false;
        }
        if !same {
            self.rows = rows(book, line);
            if newest {
                // The words of one day, and those nobody knows the day of, stay from A to Z.
                self.rows.sort_by(|a, b| (b.new, &b.added).cmp(&(a.new, &a.added)));
            }
        }
        self.items = (0..self.rows.len()).map(Item::Word).collect();
        if !find.is_empty() {
            let typed = |i: &Item| self.row(*i).is_some_and(|r| from.line.as_ref() == Some(&r.key));
            self.items.retain(|i| typed(i) || self.row(*i).is_some_and(|r| r.fold.contains(&find)));
            let later = |i: &Item| self.row(*i).is_some_and(|r| !r.fold.starts_with(&find));
            let mut items = std::mem::take(&mut self.items);
            if !newest {
                items.sort_by_key(later);
            }
            self.items = items;
        }
        self.shown = self.items.len();
        let old = |i: &Item| self.row(*i).is_some_and(|r| r.added.is_empty() && !r.new);
        if let Some(at) = self.items.iter().position(old).filter(|_| newest) {
            self.items.insert(at, Item::Earlier);
        }
        (self.from, self.find) = (Some(from), find);
        true
    }

    pub fn row(&self, item: Item) -> Option<&Row> {
        match item {
            Item::Word(i) => self.rows.get(i),
            Item::Earlier => None,
        }
    }

    /// The word of line `at`.
    pub fn at(&self, at: usize) -> Option<&Row> {
        self.items.get(at).and_then(|i| self.row(*i))
    }

    /// The line a word is on.
    pub fn find(&self, key: &str) -> Option<usize> {
        self.items.iter().position(|i| self.row(*i).is_some_and(|r| r.key == key))
    }

    /// The words of these lines.
    pub fn keys(&self, lines: std::ops::Range<usize>) -> BTreeSet<String> {
        lines.filter_map(|i| self.at(i)).map(|r| r.key.clone()).collect()
    }
}

/// All words, from A to Z.
fn rows(book: &Book, line: Option<(&str, &str)>) -> Vec<Row> {
    let row = |key: &str, text: &str, added: &str| Row {
        key: key.to_string(),
        text: text.to_string(),
        fold: fold(text),
        added: added.to_string(),
        new: book.is_new(key),
    };
    let day = |e: &starbase_spell::own_words::Entry| e.extra.get("added").and_then(|d| d.as_str()).unwrap_or_default().to_string();
    let mut rows: Vec<Row> = book.words().iter().map(|(k, e)| row(k, &e.text, &day(e))).collect();
    if let Some((key, text)) = line.filter(|(k, _)| !book.words().contains_key(*k)) {
        rows.push(row(key, text, ""));
    }
    rows.sort_by(|a, b| (&a.fold, &a.key).cmp(&(&b.fold, &b.key)));
    rows
}

/// "2026-12-25" as "25 Dec 2026".
pub(super) fn day_words(iso: &str) -> Option<String> {
    let mut parts = iso.split('-');
    let (y, m, d) = (parts.next()?, parts.next()?.parse::<usize>().ok()?, parts.next()?.parse::<u8>().ok()?);
    Some(format!("{d} {} {y}", crate::days::MONTHS.get(m.checked_sub(1)?)?.get(..3)?))
}
