//! A person's own spelling words ("my dictionary"): one list per account on the server, shared by
//! every app and browser. Stored next to the other per-person settings (`people/<name>.words.json`),
//! lower-case, sorted, at most `MAX_WORDS`. Every change reads, edits and writes under one lock, so
//! two quick additions never lose one, and the file is replaced atomically (`Store::save_json`).

use std::fs;
use std::io;
use std::sync::Mutex;

use serde_json::json;

use crate::store::Store;

pub const MAX_WORDS: usize = 5000;
pub const MAX_LEN: usize = 64;

/// What the person is told when their list can't be read. Never an empty list, and never a "no" to the word.
pub const UNREADABLE: &str = "Your dictionary can't be read right now, so nothing in it was changed. Try again later.";

static LOCK: Mutex<()> = Mutex::new(());

fn path(store: &Store, username: &str) -> std::path::PathBuf {
    store.meta().join("people").join(format!("{username}.words.json"))
}

/// The words of `username`, sorted.
pub fn list(store: &Store, username: &str) -> Vec<String> {
    let mut words: Vec<String> = store
        .load_json(&path(store, username))
        .get("words")
        .and_then(|w| w.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    words.sort();
    words.dedup();
    words
}

/// What a word is stored as, or why it is refused.
pub fn clean(word: &str) -> Result<String, &'static str> {
    let w = word.trim().to_lowercase();
    if w.is_empty() {
        Err("Type a word first.")
    } else if w.chars().count() > MAX_LEN {
        Err("That word is too long (64 letters at most).")
    } else if w.chars().any(char::is_control) {
        Err("That isn't a word.")
    } else {
        Ok(w)
    }
}

fn save(store: &Store, username: &str, words: &[String]) -> io::Result<()> {
    fs::create_dir_all(store.meta().join("people"))?;
    store.save_json(&path(store, username), &json!({ "words": words }))
}

/// Adds one word; adding a word already there is fine. Returns the new list.
pub fn add(store: &Store, username: &str, word: &str) -> Result<Vec<String>, String> {
    let w = clean(word)?;
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut words = list(store, username);
    if let Err(at) = words.binary_search(&w) {
        if words.len() >= MAX_WORDS {
            return Err(format!("Your dictionary is full ({MAX_WORDS} words). Remove some first."));
        }
        words.insert(at, w);
        save(store, username, &words).map_err(|e| e.to_string())?;
    }
    Ok(words)
}

/// Merges a list of words (the one-time upload of a browser's old words). Words that don't pass
/// `clean` are skipped, and so are any past the cap. Returns the new list and how many were added.
pub fn import(store: &Store, username: &str, incoming: &[String]) -> Result<(Vec<String>, usize), String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut words = list(store, username);
    let before = words.len();
    for w in incoming.iter().filter_map(|w| clean(w).ok()) {
        if words.len() >= MAX_WORDS {
            break;
        }
        if let Err(at) = words.binary_search(&w) {
            words.insert(at, w);
        }
    }
    let added = words.len() - before;
    if added > 0 {
        save(store, username, &words).map_err(|e| e.to_string())?;
    }
    Ok((words, added))
}

/// Removes one word. Returns the new list (unchanged when it wasn't there).
pub fn remove(store: &Store, username: &str, word: &str) -> Result<Vec<String>, String> {
    let w = word.trim().to_lowercase();
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut words = list(store, username);
    let n = words.len();
    words.retain(|x| *x != w);
    if words.len() != n {
        save(store, username, &words).map_err(|e| e.to_string())?;
    }
    Ok(words)
}

/// After the account is removed: the list goes too.
pub fn forget(store: &Store, username: &str) {
    let _ = fs::remove_file(path(store, username));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        let dir = crate::testapp::temp_folder("words-test");
        fs::create_dir_all(&dir).unwrap();
        Store { root: dir, keep: 3, spaces: true }
    }

    #[test]
    fn add_sorts_lowercases_and_ignores_duplicates() {
        let s = store();
        add(&s, "ann", "  Zebra ").unwrap();
        add(&s, "ann", "apple").unwrap();
        let w = add(&s, "ann", "ZEBRA").unwrap();
        assert_eq!(w, ["apple", "zebra"]);
        assert_eq!(list(&s, "ann"), ["apple", "zebra"]);
    }

    #[test]
    fn empty_long_and_control_words_are_refused() {
        let s = store();
        assert!(add(&s, "ann", "   ").is_err());
        assert!(add(&s, "ann", &"a".repeat(65)).is_err());
        assert!(add(&s, "ann", &"a".repeat(64)).is_ok());
        assert!(add(&s, "ann", "a\nb").is_err());
    }

    #[test]
    fn remove_and_isolation_between_people() {
        let s = store();
        add(&s, "ann", "kanban").unwrap();
        add(&s, "bob", "gridcraft").unwrap();
        assert_eq!(list(&s, "ann"), ["kanban"]);
        assert_eq!(list(&s, "bob"), ["gridcraft"]);
        assert_eq!(remove(&s, "ann", "Kanban").unwrap(), Vec::<String>::new());
        assert_eq!(list(&s, "bob"), ["gridcraft"]);
        assert_eq!(remove(&s, "ann", "nothing").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn the_cap_stops_adds_and_trims_imports() {
        let s = store();
        let many: Vec<String> = (0..MAX_WORDS + 10).map(|i| format!("w{i}")).collect();
        let (w, added) = import(&s, "ann", &many).unwrap();
        assert_eq!((w.len(), added), (MAX_WORDS, MAX_WORDS));
        assert!(add(&s, "ann", "onemore").is_err());
        assert!(add(&s, "ann", "w1").is_ok(), "a word already there is not a new one");
    }

    #[test]
    fn import_merges_and_skips_bad_words() {
        let s = store();
        add(&s, "ann", "b").unwrap();
        let (w, added) = import(&s, "ann", &["a".into(), "B".into(), "".into(), "c".into()]).unwrap();
        assert_eq!((w, added), (vec!["a".to_string(), "b".into(), "c".into()], 2));
    }

    #[test]
    fn quick_adds_from_many_threads_lose_nothing() {
        let s = std::sync::Arc::new(store());
        let hs: Vec<_> = (0..16)
            .map(|i| {
                let s = s.clone();
                std::thread::spawn(move || add(&s, "ann", &format!("word{i}")).unwrap())
            })
            .collect();
        for h in hs {
            h.join().unwrap();
        }
        assert_eq!(list(&s, "ann").len(), 16);
    }
}
