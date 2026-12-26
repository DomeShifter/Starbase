//! A person's own spelling words ("my dictionary"): one list per account on the server, shared by
//! every app and browser. Stored next to the other per-person settings (`people/<name>.words.json`),
//! at most `MAX_WORDS`: `words` = the words by key (small letters, sorted), `more` = how each was typed
//! and when. The rules are the apps' own (`starbase_spell::own_words`). Every change reads, edits and
//! writes under one lock, so two quick additions never lose one, and the file is replaced atomically
//! (`Store::save_json`).

use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::{Map, Value, json};

use starbase_spell::own_words::{self, Change, Did, Entry, MAX_WORDS, Take, Words};

use crate::kept_by_name;
use crate::store::Store;

/// What the person is told when their list can't be read. Never an empty list, and never a "no" to the word.
pub const UNREADABLE: &str = "Your dictionary can't be read right now, so nothing in it was changed. Try again later.";

static LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn path(store: &Store, username: &str) -> PathBuf {
    store.meta().join("people").join(format!("{username}.words.json"))
}

/// The same for a file that is there but isn't a list of words: waiting doesn't help ([`start_again`] does).
pub const DAMAGED: &str = "Your dictionary file is damaged, so nothing in it was changed.";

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
    let refuse = |why: &str, said: &str| {
        eprintln!("A dictionary can't be used ({why}); it is left alone.");
        (503, said.to_string())
    };
    let mut map = store.try_load_json(&file).map_err(|e| refuse(&e.to_string(), UNREADABLE))?;
    if !map.contains_key("words") {
        let bytes = match fs::read(&file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((Words::new(), map)),
            r => r.map_err(|e| refuse(&e.to_string(), UNREADABLE))?,
        };
        // Some editors put a byte order mark in front; a blank file holds nothing that could be lost.
        let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
        if text.trim_ascii().is_empty() {
            return Ok((Words::new(), Map::new()));
        }
        map = serde_json::from_slice(text).map_err(|e| refuse(&e.to_string(), DAMAGED))?;
    }
    let words = map.get("words").and_then(|w| own_words::from_parts(w, map.get("more"))).ok_or_else(|| refuse("not a list of words", DAMAGED))?;
    Ok((words, map))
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
    still_there(store, username)?;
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

/// The way out of a damaged file: it is kept aside under a name of its own, never over an earlier
/// one, and an empty dictionary takes its place. A dictionary that can be read is left as it is, so
/// asking twice does no harm; one the storage can't give now is not damaged, and is refused. Gives
/// the words, and whether a new dictionary was made.
pub fn start_again(store: &Store, username: &str) -> Result<(Words, bool), Refused> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    still_there(store, username)?;
    match read(store, username) {
        Err((_, why)) if why == DAMAGED => {}
        r => return r.map(|(words, _)| (words, false)),
    }
    keep_aside(store, username).and_then(|()| write(store, username, &Words::new(), Map::new())).map_err(not_saved)?;
    Ok((Words::new(), true))
}

/// Copies the file to `<name>.damaged-<day>`, or `-2`, `-3`… behind it: only ever to a new name. A
/// whole copy that is there already (a try that failed later on) is enough.
fn keep_aside(store: &Store, username: &str) -> io::Result<()> {
    let file = path(store, username);
    let bytes = fs::read(&file)?;
    if aside(store, username)?.iter().any(|p| fs::read(p).is_ok_and(|b| b == bytes)) {
        return Ok(());
    }
    let first = format!("{}{ASIDE}{}", file.display(), chrono::Utc::now().format("%Y-%m-%d"));
    let mut name = first.clone();
    for n in 2.. {
        match fs::OpenOptions::new().write(true).create_new(true).open(&name) {
            Ok(mut f) => {
                let kept = f.write_all(&bytes).and_then(|()| f.sync_all());
                if kept.is_err() {
                    let _ = fs::remove_file(&name); // half a copy, made just now
                }
                return kept;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => name = format!("{first}-{n}"),
            Err(e) => return Err(e),
        }
    }
    Ok(())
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

    fn keys(w: &Words) -> Vec<&str> {
        w.keys().map(String::as_str).collect()
    }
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

    /// A save that waited while the account was removed finds nobody to save for, whichever of the
    /// two gets the lock first.
    #[test]
    fn s634_a_removed_account_leaves_no_dictionary_behind() {
        let s = std::sync::Arc::new(store());
        add(&s, "ann", "kanban").unwrap();
        let busy = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::auth::remove(&s, "ann").unwrap();
        let (to_save, to_forget) = (s.clone(), s.clone());
        let saving = std::thread::spawn(move || add(&to_save, "ann", "late"));
        let gone = std::thread::spawn(move || forget(&to_forget, "ann"));
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(path(&s, "ann").exists(), "both wait for the lock");
        drop(busy);
        assert_eq!(saving.join().unwrap().map_err(|(code, _)| code), Err(401));
        gone.join().unwrap().unwrap();
        assert!(!path(&s, "ann").exists());
        assert_eq!(start_again(&s, "ann").map_err(|(code, _)| code), Err(401));
    }
}
