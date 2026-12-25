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
    assert_eq!((std::fs::read(d.file()).unwrap(), aside()), (whole.clone(), vec![]));
    // Damaged: the answer says so, and only the person's own page can start again.
    let broken = [&whole[..whole.len() - 4], b"other"];
    std::fs::write(d.file(), broken[0]).unwrap();
    assert_eq!(d.ask("GET", "/api/words", &Value::Null).await.json["damaged"], json!(true));
    assert_eq!(start("ann").await.status, 409);
    assert_eq!((std::fs::read(d.file()).unwrap(), aside()), (broken[0].to_vec(), vec![]));
    let got = start("boss").await;
    assert_eq!((got.status, &got.json["words"]), (200, &json!([])), "{:?}", got.json);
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
