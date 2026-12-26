//! Browser side of the spell checker (fetch calls need feature `web`): fetch a language's Hunspell files from the
//! site's shared `/spell/<hash>/<lang>/spelling.{aff,dic}` and call the account's words API
//! (`/api/words`, see the server's `words.rs`). Same origin, so the sign-in cookie goes along.
//! The answer-reading parts are plain functions so they are tested natively; only the actual
//! `fetch` calls exist in the wasm build.

use crate::{Language, Speller};
use serde_json::Value;

/// Where the apps serve the dictionaries from: one copy at the site root, whichever app asks
/// (Docs and Slides live under `/docs/` and `/slides/`, hence the absolute path).
pub const DICT_BASE: &str = "/spell";
/// The account's words API.
pub const WORDS_API: &str = "/api/words";

/// The status of an answer about somebody else than the page's person (`starbase_design::page_person::STATUS`).
pub const OTHER_PERSON: u16 = 422;

/// Why a words call failed. `status` 0 = the server couldn't be reached; 401 = not signed in
/// (the caller keeps its words in memory/localStorage instead).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordsError {
    pub status: u16,
    pub message: String,
}

impl WordsError {
    pub fn signed_out(&self) -> bool {
        self.status == 401
    }

    /// Another account is signed in on this browser than the one the page was loaded for.
    pub fn other_person(&self) -> bool {
        self.status == OTHER_PERSON
    }

    /// No for good: the same request would be refused again. Not signed out, too slow, too early or too
    /// often: those pass.
    pub fn refused(&self) -> bool {
        (400..500).contains(&self.status) && !matches!(self.status, 401 | 408 | 425 | 429) && !self.other_person()
    }

    /// What the person is told when a change of their words failed.
    pub fn said(&self) -> String {
        if self.status == 0 { format!("Your dictionary couldn't be changed: {}.", self.message) } else { self.message.clone() }
    }
}

impl std::fmt::Display for WordsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

include!(concat!(env!("OUT_DIR"), "/dict_hash.rs"));

/// URL of one of a language's files (`aff` or `dic`). The hash of this build's dictionary is in the
/// path, so the server can let the browser keep the file for good: a new dictionary is a new URL.
/// The thesaurus file's URL: under the same build hash, so a new list is never mixed with an old cached one.
pub fn thesaurus_url() -> String {
    format!("{DICT_BASE}/{DICT_HASH}/{}", crate::thesaurus::FILE)
}

pub fn dict_url(lang: Language, ext: &str) -> String {
    format!("{DICT_BASE}/{DICT_HASH}/{}/spelling.{ext}", lang.dir())
}

/// Request body of "add one word" and "remove one word": a word is never part of an address, where some
/// (`import`, `..`) mean something else.
pub fn word_body(word: &str) -> String {
    serde_json::json!({ "word": word }).to_string()
}

/// Request body of the import.
pub fn import_body(words: &[String]) -> String {
    serde_json::json!({ "words": words }).to_string()
}

/// The `words` list of a words-API answer, or the server's error text.
pub fn parse_words(status: u16, body: &str) -> Result<Vec<String>, WordsError> {
    let json: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    if status != 200 {
        let message = json["error"].as_str().map(str::to_string).unwrap_or_else(|| format!("the words list answered {status}"));
        return Err(WordsError { status, message });
    }
    let list = json["words"].as_array().ok_or_else(|| WordsError { status, message: "the words list answer had no words".into() })?;
    Ok(list.iter().filter_map(|w| w.as_str().map(str::to_lowercase)).collect())
}

/// Builds a [`Speller`] from the fetched file texts.
pub fn speller_from(lang: Language, aff: &str, dic: &str) -> Result<Speller, String> {
    Speller::from_hunspell(lang, aff, dic)
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod net {
    use super::*;
    use wasm_bindgen::JsCast;

    async fn request(method: &str, url: &str, body: Option<String>) -> Result<(u16, String), String> {
        ask(method, url, body).await.map(|(status, text, _)| (status, text))
    }

    async fn ask(method: &str, url: &str, body: Option<String>) -> Result<(u16, String, web_sys::Headers), String> {
        let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
        let init = web_sys::RequestInit::new();
        init.set_method(method);
        if let Some(b) = body {
            let headers = web_sys::Headers::new().map_err(js)?;
            headers.set("Content-Type", "application/json").map_err(js)?;
            init.set_headers(&headers);
            init.set_body(&wasm_bindgen::JsValue::from_str(&b));
        }
        let req = web_sys::Request::new_with_str_and_init(url, &init).map_err(js)?;
        let w = web_sys::window().ok_or("no window")?;
        let resp: web_sys::Response = wasm_bindgen_futures::JsFuture::from(w.fetch_with_request(&req))
            .await
            .map_err(|_| "the server can't be reached".to_string())?
            .dyn_into()
            .map_err(js)?;
        let text = wasm_bindgen_futures::JsFuture::from(resp.text().map_err(js)?).await.map_err(js)?;
        Ok((resp.status(), text.as_string().unwrap_or_default(), resp.headers()))
    }

    /// Sends one request of [`crate::word_sync`]. `other` = `starbase_design::page_person::other`: what is
    /// said when the answer is about somebody else than the page's person; nothing of it is used then.
    pub async fn send(op: &crate::word_sync::Op, other: fn(&web_sys::Headers) -> Option<String>) -> Result<Vec<String>, WordsError> {
        use crate::word_sync::Op;
        let (method, url, body) = match op {
            Op::Read => ("GET", WORDS_API.to_string(), None),
            Op::Add(w) => ("POST", WORDS_API.to_string(), Some(word_body(w))),
            Op::Import(l) => ("POST", format!("{WORDS_API}/import"), Some(import_body(l))),
            Op::Remove(w) => ("POST", format!("{WORDS_API}/remove"), Some(word_body(w))),
        };
        let (status, text, headers) = ask(method, &url, body).await.map_err(|message| WordsError { status: 0, message })?;
        match other(&headers).filter(|_| status != OTHER_PERSON) {
            Some(message) => Err(WordsError { status: OTHER_PERSON, message }),
            None => parse_words(status, &text),
        }
    }

    thread_local! {
        static BACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Whether the connection came back since this was last asked. The first call starts listening;
    /// `wake` is called when it comes back.
    pub fn came_back(wake: impl Fn() + 'static) -> bool {
        thread_local! {
            static LISTENING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        }
        if !LISTENING.replace(true)
            && let Some(w) = web_sys::window()
        {
            let f = wasm_bindgen::closure::Closure::<dyn Fn()>::new(move || {
                BACK.set(true);
                wake();
            });
            let _ = w.add_event_listener_with_callback("online", f.as_ref().unchecked_ref());
            f.forget();
        }
        BACK.take()
    }

    /// Fetches a language's Hunspell files as text: (`.aff`, `.dic`). For an engine that has its
    /// own parser (Slides).
    pub async fn fetch_dictionary_files(lang: Language) -> Result<(String, String), String> {
        let get = |ext: &'static str| async move {
            let (status, text) = request("GET", &dict_url(lang, ext), None).await?;
            if status == 200 { Ok(text) } else { Err(format!("the {} dictionary answered {status}", lang.dir())) }
        };
        Ok((get("aff").await?, get("dic").await?))
    }

    /// Fetches and parses a language's dictionary. Lazy: call it the first time a word is checked.
    pub async fn fetch_dictionary(lang: Language) -> Result<Speller, String> {
        let (aff, dic) = fetch_dictionary_files(lang).await?;
        speller_from(lang, &aff, &dic)
    }

    /// Fetches the thesaurus (Docs' synonyms on double-click, card 239). Lazy: after a document opens.
    pub async fn fetch_thesaurus() -> Result<crate::thesaurus::Thesaurus, String> {
        let (status, text) = request("GET", &thesaurus_url(), None).await?;
        if status == 200 { Ok(crate::thesaurus::Thesaurus::parse(text)) } else { Err(format!("the thesaurus answered {status}")) }
    }
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub use net::{came_back, fetch_dictionary, fetch_dictionary_files, fetch_thesaurus, send};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(dict_url(Language::EnGb, "dic"), format!("/spell/{DICT_HASH}/en-gb/spelling.dic"));
        assert_eq!(dict_url(Language::EnUs, "aff"), format!("/spell/{DICT_HASH}/en-us/spelling.aff"));
        assert_eq!(DICT_HASH.len(), 16);
        assert_eq!(thesaurus_url(), format!("/spell/{DICT_HASH}/thesaurus/en.tsv"));
    }

    #[test]
    fn answers() {
        assert_eq!(parse_words(200, r#"{"words":["a","b"]}"#).unwrap(), vec!["a", "b"]);
        let e = parse_words(400, r#"{"error":"Your dictionary is full"}"#).unwrap_err();
        assert_eq!((e.status, e.message.as_str()), (400, "Your dictionary is full"));
        assert!(parse_words(401, "").unwrap_err().signed_out());
        assert!(parse_words(200, "nope").is_err());
        let no = |status| WordsError { status, message: String::new() }.refused();
        assert!([400, 403, 404, 405, 409, 413].into_iter().all(no), "asking again changes nothing");
        assert!(![0, 401, 408, 422, 425, 429, 500, 503].into_iter().any(no), "these pass, or nobody knows");
        assert_eq!(word_body("x"), r#"{"word":"x"}"#);
        assert_eq!(import_body(&["a".into()]), r#"{"words":["a"]}"#);
    }

    #[test]
    fn shipped_files_load() {
        for lang in [Language::EnGb, Language::EnUs] {
            let (aff, dic) = lang.data_files();
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
            let s = speller_from(lang, &std::fs::read_to_string(dir.join(aff)).unwrap(), &std::fs::read_to_string(dir.join(dic)).unwrap());
            assert!(s.is_ok());
        }
    }
}
