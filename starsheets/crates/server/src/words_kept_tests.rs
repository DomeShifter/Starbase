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
    // The folder of the file is a file, so nothing can be written there.
    std::fs::write(d.app.store.meta().join("people"), b"in the way").unwrap();
    let got = d.add("newword").await;
    assert!(got.status >= 500, "{} {:?}", got.status, got.json);
}
