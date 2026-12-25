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
    let newer = json!({ "format": 2, "details": { "kept": { "language": "nl" } }, "words": ["kept"] });
    std::fs::write(d.file(), newer.to_string()).unwrap();
    let stored = || serde_json::from_slice::<Value>(&std::fs::read(d.file()).unwrap()).unwrap();
    let holds = |words: &[&str]| {
        let mut want = newer.clone();
        want["words"] = json!(words);
        assert_eq!(stored(), want, "only the words changed");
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
