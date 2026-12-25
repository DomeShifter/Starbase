//! A person's own spelling words ("my dictionary"): one list per account on the server, shared by
//! every app and browser. Stored next to the other per-person settings (`people/<name>.words.json`),
//! at most `MAX_WORDS`: `words` = the words by key (small letters, sorted), `more` = how each was typed
//! and when. The rules are the apps' own (`starbase_spell::own_words`). Every change reads, edits and
//! writes under one lock, so two quick additions never lose one, and the file is replaced atomically
//! (`Store::save_json`).

use std::fs;
use std::io;
use std::sync::Mutex;

use serde_json::{Map, Value, json};

use starbase_spell::own_words::{self, Change, Did, Entry, MAX_WORDS, Take, Words};

use crate::store::Store;

/// What the person is told when their list can't be read. Never an empty list, and never a "no" to the word.
pub const UNREADABLE: &str = "Your dictionary can't be read right now, so nothing in it was changed. Try again later.";

static LOCK: Mutex<()> = Mutex::new(());

fn path(store: &Store, username: &str) -> std::path::PathBuf {
    store.meta().join("people").join(format!("{username}.words.json"))
}

/// Why a call is refused: the status and what the person is told. 400 = no to the word itself (the
/// apps then drop it); anything else = unknown, and the apps keep what they have.
pub type Refused = (u16, String);

/// The words of `username`. Only a file that doesn't exist is an empty list: one that can't be read,
/// or holds something else, is refused, so nothing is written over it.
pub fn list(store: &Store, username: &str) -> Result<Words, Refused> {
    read(store, username).map(|(words, _)| words)
}

/// [`list`], and the whole file it came from: a newer server may keep more in it than this one knows,
/// and that is written back as it was.
fn read(store: &Store, username: &str) -> Result<(Words, Map<String, Value>), Refused> {
    let file = path(store, username);
    let unreadable = |why: &str| {
        eprintln!("A dictionary can't be read ({why}); it is left alone.");
        (503, UNREADABLE.to_string())
    };
    let map = store.try_load_json(&file).map_err(|e| unreadable(&e.to_string()))?;
    let Some(words) = map.get("words") else {
        return match fs::symlink_metadata(&file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok((Words::new(), map)),
            _ => Err(unreadable("damaged")),
        };
    };
    let words = own_words::from_parts(words, map.get("more")).ok_or_else(|| unreadable("damaged"))?;
    Ok((words, map))
}

fn write(store: &Store, username: &str, words: &Words, mut file: Map<String, Value>) -> io::Result<()> {
    fs::create_dir_all(store.meta().join("people"))?;
    let (list, more) = own_words::to_parts(words);
    file.insert("words".into(), json!(list));
    file.insert("more".into(), Value::Object(more));
    store.save_json(&path(store, username), &Value::Object(file))
}

fn not_saved(e: io::Error) -> Refused {
    eprintln!("A dictionary couldn't be saved: {e}");
    (500, "Your dictionary couldn't be saved, so nothing in it was changed. Try again.".into())
}

/// Makes one change under the lock: all of it or nothing, in one write. Gives the new list and what
/// was really done.
pub fn change(store: &Store, username: &str, change: &Change) -> Result<(Words, Did), Refused> {
    for e in &change.add {
        e.check().map_err(|why| (400, why.to_string()))?;
    }
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut words, file) = read(store, username)?;
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let did = own_words::apply(&mut words, change, Some(&today));
    if !did.added.is_empty() || !did.removed.is_empty() {
        write(store, username, &words, file).map_err(not_saved)?;
    }
    Ok((words, did))
}

/// Adds one word (the route of older pages); adding a word already there is fine.
pub fn add(store: &Store, username: &str, word: &str) -> Result<Words, Refused> {
    let (words, did) = change(store, username, &Change { remove: vec![], add: vec![Entry::new(word)] })?;
    if did.left_out > 0 {
        return Err((400, format!("Your dictionary is full ({MAX_WORDS} words). Remove some first.")));
    }
    Ok(words)
}

/// Merges a list of words (the route of older pages). Words that can't be kept are skipped, and so
/// are any past the cap. Returns the new list and how many were added.
pub fn import(store: &Store, username: &str, incoming: &[String]) -> Result<(Words, usize), Refused> {
    let add = incoming.iter().map(|w| Entry::new(w)).filter(|e| e.check().is_ok()).collect();
    change(store, username, &Change { remove: vec![], add }).map(|(words, did)| (words, did.added.len()))
}

/// Removes one word (the route of older pages). Returns the new list (unchanged when it wasn't there).
pub fn remove(store: &Store, username: &str, word: &str) -> Result<Words, Refused> {
    change(store, username, &Change { remove: vec![Take::Word(word.into())], add: vec![] }).map(|(words, _)| words)
}

/// A request that waited while its account was removed: it must not make the file again.
pub fn still_there(store: &Store, username: &str) -> Result<(), Refused> {
    if crate::auth::users(store).iter().any(|u| u.username == username) { Ok(()) } else { Err((401, "Please sign in.".into())) }
}

/// After the account is removed: the list goes too. Under the lock, so a save under way can't bring
/// it back.
pub fn forget(store: &Store, username: &str) {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _ = fs::remove_file(path(store, username));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(w: &Words) -> Vec<&str> {
        w.keys().map(String::as_str).collect()
    }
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
        assert_eq!(keys(&w), ["apple", "zebra"]);
        assert_eq!(w["zebra"].text, "Zebra", "as it was typed first");
        assert_eq!(keys(&list(&s, "ann").unwrap()), ["apple", "zebra"]);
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
        assert_eq!(keys(&list(&s, "ann").unwrap()), ["kanban"]);
        assert_eq!(keys(&list(&s, "bob").unwrap()), ["gridcraft"]);
        assert!(remove(&s, "ann", "Kanban").unwrap().is_empty());
        assert_eq!(keys(&list(&s, "bob").unwrap()), ["gridcraft"]);
        assert!(remove(&s, "ann", "nothing").unwrap().is_empty());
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
        assert_eq!((keys(&w), added), (vec!["a", "b", "c"], 2));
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
        assert_eq!(list(&s, "ann").unwrap().len(), 16);
    }

    /// Removing an account waits for a save under way, and a save that waited for the removal finds
    /// nobody to save for.
    #[test]
    fn s634_a_removed_account_leaves_no_dictionary_behind() {
        let s = std::sync::Arc::new(store());
        add(&s, "ann", "kanban").unwrap();
        let saving = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let gone = {
            let s = s.clone();
            std::thread::spawn(move || forget(&s, "ann"))
        };
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(path(&s, "ann").exists(), "it waits for the save");
        drop(saving);
        gone.join().unwrap();
        assert!(!path(&s, "ann").exists());
        assert_eq!(still_there(&s, "ann").unwrap_err().0, 401);
    }
}
