//! A dictionary file that can't be read is not an empty dictionary: nothing is written over it, and
//! whoever adds a word is told. Through the real routes.

use super::tests::{Got, cookie_of, owned, post, send};
use super::*;
use std::path::PathBuf;

struct Desk {
    app: Shared,
    ip: String,
    boss: String,
}

impl Desk {
    async fn new() -> Self {
        let (app, ip, boss) = owned().await;
        Self { app, ip, boss }
    }

    fn file(&self) -> PathBuf {
        self.app.store.meta().join("people").join("boss.words.json")
    }

    async fn ask(&self, method: &str, uri: &str, body: &Value) -> Got {
        send(&self.app, &self.ip, method, uri, &self.boss, &[], body.to_string().into_bytes()).await
    }

    fn stored(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.file()).unwrap()).unwrap()
    }

    /// A change as the apps send it, for `boss`.
    async fn change(&self, remove: Value, add: Value) -> Got {
        self.ask("POST", "/api/words/change", &json!({ "for": "boss", "remove": remove, "add": add })).await
    }

    async fn add(&self, word: &str) -> Got {
        self.ask("POST", "/api/words", &json!({ "word": word })).await
    }

    /// Every way to look at the words or change them is refused for the reason `why`, and
    /// never as 400 ("no to this word": the apps then drop it).
    async fn all_refused(&self, case: &str, why: &str) {
        for (method, uri, body) in [
            ("GET", "/api/words", Value::Null),
            ("POST", "/api/words", json!({ "word": "newword" })),
            ("POST", "/api/words/import", json!({ "words": ["newword", "other"] })),
            ("POST", "/api/words/change", json!({ "for": "boss", "remove": ["kept"], "add": [{ "as": "Keep" }] })),
            ("DELETE", "/api/words/kept", Value::Null),
            ("POST", "/api/words/remove", json!({ "word": "kept" })),
        ] {
            let got = self.ask(method, uri, &body).await;
            assert_eq!((got.status, got.json["error"].as_str()), (503, Some(why)), "{case}: {method} {uri}: {:?}", got.json);
        }
    }
}

#[tokio::test]
async fn a_damaged_dictionary_is_left_alone_and_the_add_is_refused() {
    let d = Desk::new().await;
    assert_eq!(d.add("kept").await.json["words"], json!(["kept"]), "control: a first word makes the file");
    let whole = std::fs::read(d.file()).unwrap();
    for damaged in [&whole[..whole.len() - 4], b"[]", b"{}", br#"{"words":"kept"}"#, br#"{"words":["kept",7]}"#] {
        std::fs::write(d.file(), damaged).unwrap();
        d.all_refused(&String::from_utf8_lossy(damaged), words::DAMAGED).await;
        assert_eq!(std::fs::read(d.file()).unwrap(), damaged, "the file is what it was");
    }
    // Mended by hand: every word is there, and adding works again.
    std::fs::write(d.file(), &whole).unwrap();
    assert_eq!(d.add("newword").await.json["words"], json!(["kept", "newword"]));
}

/// The storage gives an error: here the name is a folder, which reads as an error for everybody.
#[tokio::test]
async fn a_dictionary_the_storage_cannot_give_is_not_an_empty_one() {
    let d = Desk::new().await;
    std::fs::create_dir_all(d.file()).unwrap();
    d.all_refused("a read error", words::UNREADABLE).await;
    assert!(d.file().is_dir());
}

#[tokio::test]
async fn no_dictionary_yet_is_an_empty_one() {
    let d = Desk::new().await;
    assert!(!d.file().exists());
    let got = d.ask("GET", "/api/words", &Value::Null).await;
    assert_eq!((got.status, &got.json["words"]), (200, &json!([])));
    assert_eq!(d.ask("DELETE", "/api/words/none", &Value::Null).await.status, 200);
    let got = d.ask("POST", "/api/words/import", &json!({ "words": ["b", "a"] })).await;
    assert_eq!((got.status, &got.json["words"]), (200, &json!(["a", "b"])));
}

/// A word that can't be stored is not a wrong word: the apps drop a word only on 400.
#[tokio::test]
async fn a_failed_write_is_not_a_no_to_the_word() {
    let d = Desk::new().await;
    d.add("kept").await;
    let before = std::fs::read(d.file()).unwrap();
    // The dictionary reads well, but the new one can't be written beside it: a folder has that name.
    std::fs::create_dir(d.file().with_file_name("boss.words.json.tmp")).unwrap();
    let got = d.add("newword").await;
    assert_eq!(got.status, 500, "{:?}", got.json);
    assert!(got.json["error"].as_str().unwrap().contains("couldn't be saved"), "{:?}", got.json);
    assert_eq!(std::fs::read(d.file()).unwrap(), before);
}

/// A newer server may keep more in this file, and an older one runs again after a step back: it
/// keeps the fields it doesn't know, and changes nothing when a word isn't plain text.
#[tokio::test]
async fn what_a_newer_server_wrote_in_the_dictionary_is_not_lost() {
    let d = Desk::new().await;
    d.add("kept").await;
    let newer = json!({ "format": 2, "more": { "kept": { "as": "Kept", "stress": "first" } }, "words": ["kept"] });
    std::fs::write(d.file(), newer.to_string()).unwrap();
    let holds = |words: &[&str]| {
        let now = d.stored();
        assert_eq!((&now["words"], &now["format"], &now["more"]["kept"]), (&json!(words), &newer["format"], &newer["more"]["kept"]));
    };
    assert_eq!(d.add("newword").await.json["words"], json!(["kept", "newword"]));
    holds(&["kept", "newword"]);
    assert_eq!(d.ask("POST", "/api/words/import", &json!({ "words": ["other"] })).await.status, 200);
    holds(&["kept", "newword", "other"]);
    assert_eq!(d.ask("DELETE", "/api/words/newword", &Value::Null).await.json["words"], json!(["kept", "other"]));
    holds(&["kept", "other"]);
    // Words that are more than text: this server can't tell which is which.
    let richer = br#"{"words":["plain",{"word":"Kept","language":"nl"}]}"#;
    std::fs::write(d.file(), richer).unwrap();
    d.all_refused("words that aren't plain text", words::DAMAGED).await;
    assert_eq!(std::fs::read(d.file()).unwrap(), richer);
}

/// Card 634: words are kept as typed, an edit is one request, and the answer says what was really done.
#[tokio::test]
async fn s634_a_change_keeps_words_as_typed_and_says_what_it_did() {
    let d = Desk::new().await;
    let got = d.change(json!([]), json!([{ "as": "Fenwick" }, { "as": "O’Brien", "added": "2026-01-02" }])).await;
    assert_eq!((got.status, &got.json["words"], &got.json["for"]), (200, &json!(["fenwick", "o'brien"]), &json!("boss")), "{:?}", got.json);
    assert_eq!((&got.json["more"]["fenwick"]["as"], got.json["more"]["fenwick"]["added"].as_str().map(str::len)), (&json!("Fenwick"), Some(10)));
    assert_eq!(got.json["more"]["o'brien"], json!({ "as": "O’Brien", "added": "2026-01-02" }));
    // Capitals only, with the other apostrophe.
    let got = d.change(json!(["O'Brien"]), json!([{ "as": "o'brien", "added": "2026-01-02" }])).await;
    assert_eq!(got.json["did"]["removed"], json!([{ "as": "O’Brien", "added": "2026-01-02" }]));
    assert_eq!(d.stored()["more"]["o'brien"], json!({ "added": "2026-01-02" }));
    // An edit into a word that is there, sent again after a lost answer.
    d.add("fenwik").await;
    let edit = || d.change(json!(["fenwik"]), json!([{ "as": "FENWICK" }]));
    let got = edit().await;
    assert_eq!((&got.json["did"]["added"], got.json["did"]["removed"][0]["as"].as_str()), (&json!([]), Some("fenwik")));
    assert_eq!(got.json["more"]["fenwick"]["as"], json!("Fenwick"), "the word there stays as it is");
    let before = std::fs::read(d.file()).unwrap();
    let got = edit().await;
    assert_eq!((got.status, &got.json["did"]), (200, &json!({ "added": [], "removed": [], "left_out": 0 })), "a repeat does no harm");
    assert_eq!(std::fs::read(d.file()).unwrap(), before);
}

#[tokio::test]
async fn s634_a_change_for_somebody_else_or_a_strange_one_changes_nothing() {
    let d = Desk::new().await;
    d.change(json!([]), json!([{ "as": "Kept" }])).await;
    let before = std::fs::read(d.file()).unwrap();
    let cases = [
        (409, json!({ "for": "ann", "remove": ["kept"] })),
        (400, json!({ "for": "boss", "remove": "kept" })),
        (400, json!({ "for": "boss", "remove": ["kept"], "add": [{ "as": "x".repeat(65) }] })),
        (400, json!({ "for": "boss", "remove": ["kept"], "add": [{ "added": "2026-12-25" }] })),
    ];
    for (code, body) in cases {
        let got = d.ask("POST", "/api/words/change", &body).await;
        assert_eq!((got.status, got.json["error"].is_string()), (code, true), "{body}: {:?}", got.json);
        assert_eq!(std::fs::read(d.file()).unwrap(), before, "{body}");
    }
}

/// A page of the version before stays open meanwhile: it knows only words in small letters.
#[tokio::test]
async fn s634_older_pages_never_take_a_words_capitals_away() {
    let d = Desk::new().await;
    d.change(json!([]), json!([{ "as": "Fenwick", "added": "2026-01-02" }, { "as": "NHS" }])).await;
    let kept = d.stored()["more"]["fenwick"].clone();
    assert_eq!(d.add("fenwick").await.json["words"], json!(["fenwick", "nhs"]));
    assert_eq!(d.ask("POST", "/api/words/import", &json!({ "words": ["fenwick", "zed"] })).await.json["added"], json!(1));
    assert_eq!(d.ask("DELETE", "/api/words/nhs", &Value::Null).await.json["words"], json!(["fenwick", "zed"]));
    let now = d.stored();
    assert_eq!((&now["more"]["fenwick"], now["more"].get("nhs")), (&kept, None));
}

#[tokio::test]
async fn s634_the_words_import_and_change_can_be_removed() {
    let d = Desk::new().await;
    d.change(json!([]), json!([{ "as": "import" }, { "as": "change" }])).await;
    assert_eq!(d.ask("DELETE", "/api/words/import", &Value::Null).await.json["words"], json!(["change"]));
    assert_eq!(d.ask("DELETE", "/api/words/change", &Value::Null).await.json["words"], json!([]));
}

/// Review: an empty file, or a whole one with a byte order mark, holds nothing that could be lost by going on.
#[tokio::test]
async fn r632_a_harmless_oddity_does_not_lock_the_dictionary() {
    let d = Desk::new().await;
    d.add("kept").await;
    let whole = std::fs::read(d.file()).unwrap();
    let mut got = vec![];
    assert!(!words::DAMAGED.contains("later"));
    for (what, bytes) in [
        ("empty", vec![]),
        ("blank", b"\xef\xbb\xbf \n".to_vec()),
        ("mark", [b"\xef\xbb\xbf".as_slice(), &whole].concat()),
        ("twice", br#"{"words":["kept","kept"]}"#.to_vec()),
    ] {
        std::fs::write(d.file(), bytes).unwrap();
        got.push((what, d.add("newword").await.status));
    }
    assert_eq!(got, [("empty", 200), ("blank", 200), ("mark", 200), ("twice", 200)]);
}

/// Card 634: the way out of a damaged file. What was in it is kept aside, whole, and never over an
/// earlier one; a file that is fine, or that the storage just can't give, is not touched.
#[tokio::test]
async fn s634_a_new_dictionary_keeps_the_damaged_file_aside() {
    let d = Desk::new().await;
    let here = &d;
    let start = |who: &'static str| async move { here.ask("POST", "/api/words/new", &json!({ "for": who })).await };
    let aside = || {
        let mut all: Vec<(String, Vec<u8>)> = std::fs::read_dir(d.file().parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap())
            .map(|e| (e.file_name().into_string().unwrap(), std::fs::read(e.path()).unwrap_or_default()))
            .filter(|(n, _)| n.contains("damaged"))
            .collect();
        all.sort();
        all
    };
    // Nothing wrong: nothing happens, the words are the answer (also for a press sent twice).
    d.add("kept").await;
    let whole = std::fs::read(d.file()).unwrap();
    let got = start("boss").await;
    assert_eq!((got.status, &got.json["words"], &got.json["for"]), (200, &json!(["kept"]), &json!("boss")), "{:?}", got.json);
    assert_eq!(got.json["made"], json!(false));
    assert_eq!((std::fs::read(d.file()).unwrap(), aside()), (whole.clone(), vec![]));
    // Damaged: the answer says so, and only the person's own page can start again.
    let broken = [&whole[..whole.len() - 4], b"other"];
    std::fs::write(d.file(), broken[0]).unwrap();
    assert_eq!(d.ask("GET", "/api/words", &Value::Null).await.json["damaged"], json!(true));
    assert_eq!(start("ann").await.status, 409);
    assert_eq!((std::fs::read(d.file()).unwrap(), aside()), (broken[0].to_vec(), vec![]));
    let got = start("boss").await;
    assert_eq!((got.status, &got.json["words"], &got.json["made"]), (200, &json!([]), &json!(true)), "{:?}", got.json);
    assert_eq!(d.add("newword").await.json["words"], json!(["newword"]));
    // Again on the same day: both are kept.
    std::fs::write(d.file(), broken[1]).unwrap();
    assert_eq!(start("boss").await.status, 200);
    let kept = aside();
    assert_eq!(kept.iter().map(|(_, b)| b.as_slice()).collect::<Vec<_>>(), broken, "{kept:?}");
    assert!(kept.iter().all(|(n, _)| n.starts_with("boss.words.json.damaged-20") && !n.ends_with(".json")), "{kept:?}");
    // The account goes: so do they.
    words::forget(&d.app.store, "boss").unwrap();
    assert_eq!((d.file().exists(), aside()), (false, vec![]));
    // The storage gives an error: waiting helps, a new dictionary doesn't.
    std::fs::create_dir_all(d.file()).unwrap();
    let got = start("boss").await;
    assert_eq!((got.status, got.json["error"].as_str(), got.json.get("damaged")), (503, Some(words::UNREADABLE), None));
    assert!(d.file().is_dir() && aside().is_empty());
}

/// The damaged file can't be kept aside: then there is no new dictionary either.
#[tokio::test]
async fn s634_no_new_dictionary_when_the_damaged_one_cannot_be_kept() {
    let d = Desk::new().await;
    d.add("kept").await;
    std::fs::write(d.file(), b"{\"words\":[\"kept\"").unwrap();
    // A folder stands where the new file is prepared, so writing it fails: the damaged one stays.
    std::fs::create_dir(d.file().with_file_name("boss.words.json.tmp")).unwrap();
    let got = d.ask("POST", "/api/words/new", &json!({ "for": "boss" })).await;
    assert_eq!(got.status, 500, "{:?}", got.json);
    assert_eq!(std::fs::read(d.file()).unwrap(), b"{\"words\":[\"kept\"");
    // Tried again: the copy that was made is enough, also when it works at last.
    let copies = || {
        let all = std::fs::read_dir(d.file().parent().unwrap()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap());
        all.filter(|n| n.contains(".damaged-")).count()
    };
    assert_eq!(d.ask("POST", "/api/words/new", &json!({ "for": "boss" })).await.status, 500);
    assert_eq!(copies(), 1);
    std::fs::remove_dir(d.file().with_file_name("boss.words.json.tmp")).unwrap();
    assert_eq!(d.ask("POST", "/api/words/new", &json!({ "for": "boss" })).await.status, 200);
    assert_eq!(copies(), 1, "one damaged file, one copy");
}

#[tokio::test]
async fn s634_forgetting_a_dictionary_takes_the_file() {
    let d = Desk::new().await;
    d.add("kept").await;
    words::forget(&d.app.store, "boss").unwrap();
    assert!(!d.file().exists());
    assert_eq!(words::forget(&d.app.store, "boss").map_err(|e| e.kind()), Ok(()), "nothing there is fine");
}

/// Every word can be taken out again, also one that is a name in the address (`import`), by the pages of
/// today and by one that was opened before.
#[tokio::test]
async fn s632_a_word_that_is_part_of_an_address_can_be_removed() {
    let d = Desk::new().await;
    for word in ["import", "remove", "..", "and/or", "o'neil?"] {
        assert_eq!(d.add(word).await.json["words"], json!([word]));
        let got = d.ask("POST", "/api/words/remove", &json!({ "word": word })).await;
        assert_eq!((got.status, &got.json["words"]), (200, &json!([])), "{word}");
    }
    for word in ["import", "remove"] {
        d.add(word).await;
        let got = d.ask("DELETE", &format!("/api/words/{word}"), &Value::Null).await;
        assert_eq!((got.status, &got.json["words"]), (200, &json!([])), "an older page: {word}");
    }
}

/// A reply says which account it answered, by id, and a page's writes are for its own account.
#[tokio::test]
async fn s632_a_reply_says_which_account_it_answered() {
    use starbase_design::page_person::{ACCOUNT, PAGE_ACCOUNT, PERSON, STATUS};
    let d = Desk::new().await;
    let mut seen: Vec<String> = vec![];
    for _ in 0..2 {
        let made = d.ask("POST", "/api/users", &json!({"username": "ann", "name": "Ann", "password": "annpassword"})).await;
        assert_eq!(made.status, 200, "{:?}", made.json);
        let ann = cookie_of(&post(&d.app, &d.ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
        let read = || send(&d.app, &d.ip, "GET", "/api/words", &ann, &[], vec![]);
        let got = read().await;
        assert_eq!((got.status, got.headers[PERSON].to_str().unwrap()), (200, "ann"));
        let id = got.headers[ACCOUNT].to_str().unwrap().to_string();
        assert_eq!(id, crate::auth::account_id(&d.app.store, "ann"));
        for (page, status) in seen.iter().map(|old| (old.clone(), STATUS)).chain([(id.clone(), 200)]) {
            let word = json!({"word": "wrld"}).to_string().into_bytes();
            let got = send(&d.app, &d.ip, "POST", "/api/words", &ann, &[(PAGE_ACCOUNT, page.as_str())], word).await;
            assert_eq!(got.status, status, "{:?}", got.json);
            assert_eq!(read().await.json["words"].as_array().unwrap().len(), usize::from(status == 200));
        }
        seen.push(id);
        assert_eq!(d.ask("DELETE", "/api/users?username=ann", &Value::Null).await.status, 200);
    }
    assert_ne!(seen[0], seen[1]);
}

/// A file changed by hand may hold a word with a capital: it can be removed like any other.
#[tokio::test]
async fn s632_a_word_with_a_capital_in_the_file_can_be_removed() {
    let d = Desk::new().await;
    assert_eq!(d.add("kept").await.status, 200, "control: a first word makes the file");
    std::fs::write(d.file(), br#"{"words": ["Kept", "other"]}"#).unwrap();
    let got = d.ask("POST", "/api/words/remove", &json!({"word": "Kept"})).await;
    assert_eq!((got.status, &got.json["words"]), (200, &json!(["other"])));
}

/// ann with a word of her own, and what `people/` holds of hers.
async fn with_ann() -> (Desk, impl Fn() -> Vec<String>) {
    let d = Desk::new().await;
    crate::auth::add(&d.app.store, "ann", "Ann", "annpassword").unwrap();
    words::add(&d.app.store, "ann", "kept").unwrap();
    let people = d.app.store.meta().join("people");
    let hers = move || {
        let all = std::fs::read_dir(&people).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap());
        let mut all: Vec<String> = all.filter(|n| n.starts_with("ann.")).collect();
        all.sort();
        all
    };
    assert_eq!(hers(), ["ann.words.json"], "control: the dictionary is seen");
    (d, hers)
}

/// A request that waited for its turn while its account was removed: the account goes whole, and the
/// next one of that name starts without a word.
#[tokio::test]
async fn s632_a_word_on_its_way_does_not_bring_a_removed_dictionary_back() {
    let (d, hers) = with_ann().await;
    let s = &d.app.store;
    assert_eq!(d.ask("DELETE", "/api/users?username=ann", &Value::Null).await.status, 200);
    assert_eq!(hers(), [""; 0]);
    // What the waiting requests do when their turn comes.
    let late = [words::add(s, "ann", "late").map(drop), words::import(s, "ann", &["late".into()]).map(drop)];
    assert_eq!(late.map(|r| r.map_err(|(status, _)| status)), [Err(401), Err(401)]);
    assert_eq!(hers(), [""; 0], "the file came back");
    let new = json!({"username": "ann", "name": "Ann", "password": "annpassword"});
    assert_eq!(d.ask("POST", "/api/users", &new).await.status, 200, "the name is free");
    assert!(words::list(s, "ann").unwrap().is_empty());
    assert_eq!(words::add(s, "ann", "mine").unwrap().len(), 1);
}

/// Whether the account is still there can't be read: that is not a no, and nothing is written.
#[tokio::test]
async fn s632_accounts_that_cannot_be_read_are_not_a_removed_account() {
    let (d, _) = with_ann().await;
    let file = d.file().with_file_name("ann.words.json");
    let before = std::fs::read(&file).unwrap();
    let users = d.app.store.meta().join("users.json");
    std::fs::remove_file(&users).unwrap();
    std::fs::create_dir(&users).unwrap();
    crate::store::forget_kept(&users);
    let got = words::add(&d.app.store, "ann", "newword");
    assert_eq!(got.map(|w| w.len()), Err((503, words::UNREADABLE.to_string())));
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

/// A damaged dictionary, and earlier damaged ones kept beside it, go with the account; somebody
/// whose name only begins the same keeps theirs.
#[tokio::test]
async fn s632_a_damaged_dictionary_goes_with_the_account() {
    let (d, hers) = with_ann().await;
    let people = d.app.store.meta().join("people");
    for name in ["ann.words.json", "ann.words.json.damaged-2026-12-25", "ann.words.json.damaged-2026-12-25-2", "anna.words.json.damaged-2026-12-25"] {
        std::fs::write(people.join(name), b"{\"words\":[\"ke").unwrap();
    }
    assert_eq!(hers().len(), 3, "control");
    let got = d.ask("DELETE", "/api/users?username=ann", &Value::Null).await;
    assert_eq!((got.status, hers()), (200, vec![]), "{:?}", got.json);
    assert!(people.join("anna.words.json.damaged-2026-12-25").exists());
    assert!(crate::kept_by_name::no_left_overs(&d.app.store, "ann").is_ok());
}

/// A dictionary, or a damaged one beside it, that can't be deleted: the removal says it is not
/// finished, the rest still goes, and nobody gets the name while the file is there.
#[tokio::test]
async fn s632_a_dictionary_that_cannot_be_deleted_keeps_the_name_taken() {
    for stuck in ["ann.words.json", "ann.words.json.damaged-2026-12-25"] {
        let (d, hers) = with_ann().await;
        let people = d.app.store.meta().join("people");
        let other = people.join("ann.words.json.damaged-2026-12-26");
        std::fs::write(&other, b"{").unwrap();
        // A folder can't be deleted as a file.
        let _ = std::fs::remove_file(people.join(stuck));
        std::fs::create_dir(people.join(stuck)).unwrap();
        let got = d.ask("DELETE", "/api/users?username=ann", &Value::Null).await;
        assert_ne!(got.status, 200, "{stuck}: {:?}", got.json);
        assert_eq!(hers(), [stuck], "the others are gone");
        let new = json!({"username": "ann", "name": "Ann", "password": "annpassword"});
        let got = d.ask("POST", "/api/users", &new).await;
        let why = got.json["error"].as_str().unwrap_or_default().to_string();
        assert!(got.status != 200 && why.contains(&format!(".starsheets/people/{stuck}")), "{stuck}: {} {why}", got.status);
        std::fs::remove_dir(people.join(stuck)).unwrap();
        assert_eq!(d.ask("POST", "/api/users", &new).await.status, 200, "{stuck}: free once it is gone");
    }
}

/// Two people from before whose usernames begin like a damaged dictionary of ann's: removing ann
/// takes none of their files, and they keep working. No new account gets such a name.
#[tokio::test]
async fn s632_removing_an_account_leaves_a_neighbour_with_an_odd_name_alone() {
    let (d, _) = with_ann().await;
    let s = &d.app.store;
    let odd = ["ann.words.json.damaged-x", "ann.words.json.damaged-2026-12"];
    let users = s.meta().join("users.json");
    let mut all = s.load_json(&users);
    for u in odd {
        all["users"].as_array_mut().unwrap().push(json!({"username": u, "name": "Odd", "hash": "h", "id": u}));
    }
    s.save_json(&users, &Value::Object(all)).unwrap();
    for u in odd {
        words::add(s, u, "mine").unwrap();
        let them = crate::auth::users(s).into_iter().find(|x| x.username == u).unwrap();
        crate::spaces::set_star(s, &them, "f:x", true).unwrap();
    }
    let people = s.meta().join("people");
    let theirs = || {
        let mut all: Vec<(String, Vec<u8>)> = std::fs::read_dir(&people)
            .unwrap()
            .map(|e| e.unwrap())
            .filter(|e| odd.iter().any(|u| e.file_name().to_string_lossy().starts_with(u)))
            .map(|e| (e.file_name().into_string().unwrap(), std::fs::read(e.path()).unwrap()))
            .collect();
        all.sort();
        all
    };
    let before = theirs();
    assert_eq!(before.len(), 4, "control: a dictionary and settings each");
    let got = d.ask("DELETE", "/api/users?username=ann", &Value::Null).await;
    assert_eq!(got.status, 200, "{:?}", got.json);
    assert_eq!(theirs(), before, "removing ann took somebody else's files");
    assert!(crate::kept_by_name::no_left_overs(s, "ann").is_ok(), "theirs are not ann's left-overs");
    for u in odd {
        assert!(words::add(s, u, "more").unwrap().keys().eq(["mine", "more"]));
    }
}

#[tokio::test]
async fn s632_no_new_username_looks_like_a_dictionary_file() {
    let d = Desk::new().await;
    for name in ["ann.words.json.damaged-x", "ann.words.json", "Bo.Words.json.damaged-2026-12-25"] {
        let got = d.ask("POST", "/api/users", &json!({"username": name, "name": "Odd", "password": "oddpassword"})).await;
        assert!(got.status != 200 && got.json["error"].as_str().unwrap().contains(".words.json"), "{name}: {} {:?}", got.status, got.json);
    }
    let got = d.ask("POST", "/api/users", &json!({"username": "ann.wordsmith", "name": "Ann", "password": "annpassword"})).await;
    assert_eq!(got.status, 200, "{:?}", got.json);
}
