//! A dictionary file that can't be read is not an empty dictionary: nothing is written over it, and
//! whoever adds a word is told. Through the real routes.

use super::tests::{Got, owned, send};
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

    /// Every way to look at the words or change them is refused as "can't be read", in words, and
    /// never as 400 ("no to this word": the apps then drop it).
    async fn all_refused(&self, case: &str) {
        for (method, uri, body) in [
            ("GET", "/api/words", Value::Null),
            ("POST", "/api/words", json!({ "word": "newword" })),
            ("POST", "/api/words/import", json!({ "words": ["newword", "other"] })),
            ("POST", "/api/words/change", json!({ "for": "boss", "remove": ["kept"], "add": [{ "as": "Keep" }] })),
            ("DELETE", "/api/words/kept", Value::Null),
        ] {
            let got = self.ask(method, uri, &body).await;
            assert_eq!((got.status, got.json["error"].as_str()), (503, Some(words::UNREADABLE)), "{case}: {method} {uri}: {:?}", got.json);
        }
    }
}

#[tokio::test]
async fn a_damaged_dictionary_is_left_alone_and_the_add_is_refused() {
    let d = Desk::new().await;
    assert_eq!(d.add("kept").await.json["words"], json!(["kept"]), "control: a first word makes the file");
    let whole = std::fs::read(d.file()).unwrap();
    for damaged in [&whole[..whole.len() - 4], b"", b"[]", b"{}", br#"{"words":"kept"}"#, br#"{"words":["kept",7]}"#] {
        std::fs::write(d.file(), damaged).unwrap();
        d.all_refused(&String::from_utf8_lossy(damaged)).await;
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
    d.all_refused("a read error").await;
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
}

/// The storage gives an error: here the name is a folder, which reads as an error for everybody.
#[tokio::test]
async fn a_dictionary_the_storage_cannot_give_is_not_an_empty_one() {
    let d = Desk::new().await;
    std::fs::create_dir_all(d.file()).unwrap();
    d.all_refused("a read error").await;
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
    d.all_refused("words that aren't plain text").await;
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
        (400, json!({ "remove": ["kept"] })),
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
