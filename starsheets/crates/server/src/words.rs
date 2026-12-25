//! A person's own spelling words ("my dictionary"): one list per account on the server, shared by
//! every app and browser. Stored next to the other per-person settings (`people/<name>.words.json`),
//! lower-case, sorted, at most `MAX_WORDS`. Every change reads, edits and writes under one lock, so
//! two quick additions never lose one, and the file is replaced atomically (`Store::save_json`).

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::{Map, Value, json};

use crate::kept_by_name;
use crate::store::Store;

pub const MAX_WORDS: usize = 5000;
pub const MAX_LEN: usize = 64;

/// What the person is told when their list can't be read. Never an empty list, and never a "no" to the word.
pub const UNREADABLE: &str = "Your dictionary can't be read right now, so nothing in it was changed. Try again later.";

/// The same for a file that is there but isn't a list of words: waiting doesn't help.
pub const DAMAGED: &str = "Your dictionary file is damaged, so nothing in it was changed.";

static LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn path(store: &Store, username: &str) -> PathBuf {
    store.meta().join("people").join(format!("{username}.words.json"))
}

/// Why a call is refused: the status and what the person is told. 400 = no to the word itself (the
/// apps then drop it); anything else = unknown, and the apps keep what they have.
pub type Refused = (u16, String);

/// The words of `username`, sorted. Only a file that doesn't exist is an empty list: one that can't
/// be read, or holds something else, is refused, so nothing is written over it.
pub fn list(store: &Store, username: &str) -> Result<Vec<String>, Refused> {
    read(store, username).map(|(words, _)| words)
}

/// [`list`], and the whole file it came from: a newer server may keep more in it than this one knows,
/// and that is written back as it was.
fn read(store: &Store, username: &str) -> Result<(Vec<String>, Map<String, Value>), Refused> {
    let file = path(store, username);
    let refuse = |why: &str, said: &str| {
        eprintln!("A dictionary can't be used ({why}); it is left alone.");
        (503, said.to_string())
    };
    let mut map = store.try_load_json(&file).map_err(|e| refuse(&e.to_string(), UNREADABLE))?;
    if !map.contains_key("words") {
        let bytes = match fs::read(&file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((Vec::new(), map)),
            r => r.map_err(|e| refuse(&e.to_string(), UNREADABLE))?,
        };
        // Some editors put a byte order mark in front; a blank file holds nothing that could be lost.
        let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
        if text.trim_ascii().is_empty() {
            return Ok((Vec::new(), Map::new()));
        }
        map = serde_json::from_slice(text).map_err(|e| refuse(&e.to_string(), DAMAGED))?;
    }
    let words: Option<Vec<String>> =
        map.get("words").and_then(Value::as_array).and_then(|a| a.iter().map(|v| v.as_str().map(str::to_string)).collect());
    let mut words = words.ok_or_else(|| refuse("not a list of words", DAMAGED))?;
    words.sort();
    words.dedup();
    Ok((words, map))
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

/// Asked under the lock: a request that waited while its account was removed must not make the file again.
fn still_there(store: &Store, username: &str) -> Result<(), Refused> {
    match kept_by_name::has_account(store, |u| u == username) {
        Ok(true) => Ok(()),
        Ok(false) => Err((401, "Please sign in.".into())),
        Err(e) => {
            eprintln!("A dictionary wasn't saved: the accounts can't be read ({e}).");
            Err((503, UNREADABLE.into()))
        }
    }
}

fn save(store: &Store, username: &str, words: &[String], file: Map<String, Value>) -> Result<(), Refused> {
    still_there(store, username)?;
    write(store, username, words, file).map_err(not_saved)
}

fn write(store: &Store, username: &str, words: &[String], mut file: Map<String, Value>) -> io::Result<()> {
    fs::create_dir_all(store.meta().join("people"))?;
    file.insert("words".into(), json!(words));
    store.save_json(&path(store, username), &Value::Object(file))
}

fn not_saved(e: io::Error) -> Refused {
    eprintln!("A dictionary couldn't be saved: {e}");
    (500, "Your dictionary couldn't be saved, so nothing in it was changed. Try again.".into())
}

/// Adds one word; adding a word already there is fine. Returns the new list.
pub fn add(store: &Store, username: &str, word: &str) -> Result<Vec<String>, Refused> {
    let w = clean(word).map_err(|why| (400, why.to_string()))?;
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut words, file) = read(store, username)?;
    if let Err(at) = words.binary_search(&w) {
        if words.len() >= MAX_WORDS {
            return Err((400, format!("Your dictionary is full ({MAX_WORDS} words). Remove some first.")));
        }
        words.insert(at, w);
        save(store, username, &words, file)?;
    }
    Ok(words)
}

/// Merges a list of words (the one-time upload of a browser's old words). Words that don't pass
/// `clean` are skipped, and so are any past the cap. Returns the new list and how many were added.
pub fn import(store: &Store, username: &str, incoming: &[String]) -> Result<(Vec<String>, usize), Refused> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut words, file) = read(store, username)?;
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
        save(store, username, &words, file)?;
    }
    Ok((words, added))
}

/// Removes one word. Returns the new list (unchanged when it wasn't there).
pub fn remove(store: &Store, username: &str, word: &str) -> Result<Vec<String>, Refused> {
    let w = word.trim().to_lowercase();
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut words, file) = read(store, username)?;
    let n = words.len();
    // A file changed by hand may hold it with capitals.
    words.retain(|x| x.to_lowercase() != w);
    if words.len() != n {
        save(store, username, &words, file)?;
    }
    Ok(words)
}

/// What stands behind the dictionary's name in the name of a damaged one that was kept aside.
const ASIDE: &str = ".damaged-";

/// Whether `file` is a damaged dictionary of `username`'s, by the whole name this program gives one:
/// the day, and a number from the second on. Never by how it begins: "ann.words.json.damaged-x" may
/// be somebody's username, and their files begin with it.
fn is_aside(file: &str, username: &str) -> bool {
    let Some(rest) = file.strip_prefix(username).and_then(|f| f.strip_prefix(".words.json")).and_then(|f| f.strip_prefix(ASIDE)) else {
        return false;
    };
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    match rest.split('-').collect::<Vec<_>>()[..] {
        [y, m, d] => digits(y, 4) && digits(m, 2) && digits(d, 2),
        [y, m, d, n] => digits(y, 4) && digits(m, 2) && digits(d, 2) && !n.is_empty() && digits(n, n.len()),
        _ => false,
    }
}

/// The damaged ones kept aside. A folder that can't be looked through is an error, never "none".
fn aside(store: &Store, username: &str) -> io::Result<Vec<PathBuf>> {
    let mut all = Vec::new();
    match fs::read_dir(store.meta().join("people")) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
        Ok(dir) => {
            for f in dir {
                let f = f?;
                if is_aside(&f.file_name().to_string_lossy(), username) {
                    all.push(f.path());
                }
            }
        }
    }
    all.sort();
    Ok(all)
}

/// What is there of `username`'s dictionary, the damaged ones kept aside included (kept_by_name.rs).
pub(crate) fn left(store: &Store, username: &str) -> io::Result<Option<String>> {
    let all = [vec![path(store, username)], aside(store, username)?].concat();
    let there: Vec<String> = all.iter().filter_map(|p| kept_by_name::at(store, p)).collect();
    Ok((!there.is_empty()).then(|| there.join(", ")))
}

/// After the account is removed: the dictionary goes, with the damaged ones kept aside. Under the
/// lock, so a save under way can't bring it back. One that can't go doesn't keep the others.
pub(crate) fn forget(store: &Store, username: &str) -> io::Result<()> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let own = kept_by_name::gone(&path(store, username));
    aside(store, username)?.iter().fold(own, |first, p| first.and(kept_by_name::gone(p)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        let dir = crate::testapp::temp_folder("words-test");
        fs::create_dir_all(&dir).unwrap();
        let s = Store { root: dir, keep: 3, spaces: true };
        for u in ["boss", "ann", "bob"] {
            crate::auth::add(&s, u, u, "a-long-enough-password").unwrap();
        }
        s
    }

    /// Taking a dictionary away waits for the change that is being made to it.
    #[test]
    fn s632_a_removal_waits_for_the_word_being_saved() {
        let s = std::sync::Arc::new(store());
        add(&s, "ann", "kept").unwrap();
        let saving = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (s2, (done, is_done)) = (s.clone(), std::sync::mpsc::channel());
        let going = std::thread::spawn(move || {
            let kind = kept_by_name::KINDS.iter().find(|k| k.name == "own words").unwrap();
            let r = (kind.forget)(&s2, "ann");
            done.send(()).unwrap();
            r
        });
        let early = is_done.recv_timeout(std::time::Duration::from_millis(300)).is_ok();
        assert!(!early && path(&s, "ann").exists(), "it went in the middle of a change");
        drop(saving);
        going.join().unwrap().unwrap();
        assert!(!path(&s, "ann").exists());
    }

    #[test]
    fn add_sorts_lowercases_and_ignores_duplicates() {
        let s = store();
        add(&s, "ann", "  Zebra ").unwrap();
        add(&s, "ann", "apple").unwrap();
        let w = add(&s, "ann", "ZEBRA").unwrap();
        assert_eq!(w, ["apple", "zebra"]);
        assert_eq!(list(&s, "ann").unwrap(), ["apple", "zebra"]);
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
        assert_eq!(list(&s, "ann").unwrap(), ["kanban"]);
        assert_eq!(list(&s, "bob").unwrap(), ["gridcraft"]);
        assert_eq!(remove(&s, "ann", "Kanban").unwrap(), Vec::<String>::new());
        assert_eq!(list(&s, "bob").unwrap(), ["gridcraft"]);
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
        assert_eq!(list(&s, "ann").unwrap().len(), 16);
    }
}
