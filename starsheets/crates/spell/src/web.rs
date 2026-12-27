//! Browser side of the spell checker (fetch calls need feature `web`): fetch a language's Hunspell files from the
//! site's shared `/spell/<hash>/<lang>/spelling.{aff,dic}` and call the account's words API
//! (`/api/words`, see the server's `words.rs`). Same origin, so the sign-in cookie goes along.
//! The answer-reading parts are plain functions so they are tested natively; only the actual
//! `fetch` calls exist in the wasm build.

use crate::own_words::{Did, from_parts};
use crate::word_sync::{Answer, List};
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
    /// Whose words the server was asked about, when it said so.
    pub who: Option<String>,
    /// The file is there but isn't a list of words: only a new dictionary helps.
    pub damaged: bool,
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
    /// often: those pass. Nor 404 and 405: a server that was put back to an older version doesn't know the
    /// call, and that says nothing about the word.
    pub fn refused(&self) -> bool {
        (400..500).contains(&self.status) && !matches!(self.status, 401 | 404 | 405 | 408 | 425 | 429) && !self.other_person()
    }

    /// What the person is told when a change of their words failed.
    pub fn said(&self) -> String {
        match self.status {
            0 => format!("Your dictionary couldn't be changed: {}.", self.message),
            // The server's own words for it are no sentence.
            _ if self.signed_out() => "You are not signed in any more.".into(),
            _ => self.message.clone(),
        }
    }
}

impl std::fmt::Display for WordsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

include!(concat!(env!("OUT_DIR"), "/dict_hash.rs"));

/// The thesaurus file's URL: with its hash, so a new list is never mixed with an old cached one.
pub fn thesaurus_url() -> String {
    format!("{DICT_BASE}/{}/{}", data_hash("thesaurus"), crate::thesaurus::FILE)
}

/// URL of one of a language's files (`aff` or `dic`). The hash of this build's files for it is in the
/// path, so the server can let the browser keep the file for good: a new dictionary is a new URL.
pub fn dict_url(lang: Language, ext: &str) -> String {
    format!("{DICT_BASE}/{}/{}/spelling.{ext}", data_hash(lang.dir()), lang.dir())
}

/// Reads a words-API answer: the list, or the server's error text.
pub fn parse_answer(status: u16, body: &str) -> Answer {
    let json: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let who = json["for"].as_str().map(str::to_string);
    let error = |message: String| Err(WordsError { status, message, who: who.clone(), damaged: json["damaged"] == true });
    if matches!(status, 404 | 405) {
        return error("The server can't change your dictionary right now.".into());
    }
    if status != 200 {
        return error(json["error"].as_str().map(str::to_string).unwrap_or_else(|| format!("the words list answered {status}")));
    }
    match from_parts(&json["words"], json.get("more")) {
        Some(words) => Ok(List { who, words, did: Did::from_json(&json["did"]), made: json["made"] == true }),
        None => error("the words list answer had no words".into()),
    }
}

/// Builds a [`Speller`] from the fetched files.
pub fn speller_from(lang: Language, aff: &[u8], dic: &[u8]) -> Result<Speller, String> {
    Speller::from_hunspell(lang, aff, dic)
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod net {
    use super::*;
    use crate::word_sync::{Book, Op, Shelf, change_body};
    use wasm_bindgen::JsCast;

    async fn request(method: &str, url: &str, body: Option<String>) -> Result<(u16, String), String> {
        ask(method, url, body).await.map(|(status, text, _)| (status, text))
    }

    async fn ask(method: &str, url: &str, body: Option<String>) -> Result<(u16, String, web_sys::Headers), String> {
        let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
        let resp = respond(method, url, body).await?;
        let text = wasm_bindgen_futures::JsFuture::from(resp.text().map_err(js)?).await.map_err(js)?;
        Ok((resp.status(), text.as_string().unwrap_or_default(), resp.headers()))
    }

    async fn respond(method: &str, url: &str, body: Option<String>) -> Result<web_sys::Response, String> {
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
        wasm_bindgen_futures::JsFuture::from(w.fetch_with_request(&req))
            .await
            .map_err(|_| "the server can't be reached".to_string())?
            .dyn_into()
            .map_err(js)
    }

    /// Sends one request of the [`Book`]. `other` = `starbase_design::page_person::other`: what is said when
    /// the answer is about somebody else than the page's person; nothing of it is used then.
    pub async fn send(op: &Op, other: fn(&web_sys::Headers) -> Option<String>) -> Answer {
        let (method, url, body) = match op {
            Op::Read => ("GET", WORDS_API.to_string(), None),
            Op::Change { who, change } => ("POST", format!("{WORDS_API}/change"), Some(change_body(who, change))),
            Op::New { who } => ("POST", format!("{WORDS_API}/new"), Some(serde_json::json!({ "for": who }).to_string())),
        };
        let failed = |status, message| WordsError { status, message, who: None, damaged: false };
        let (status, text, headers) = ask(method, &url, body).await.map_err(|message| failed(0, message))?;
        match other(&headers).filter(|_| status != OTHER_PERSON) {
            Some(message) => Err(failed(OTHER_PERSON, message)),
            None => parse_answer(status, &text),
        }
    }

    /// This browser's `localStorage`.
    pub struct Browser;

    impl Shelf for Browser {
        fn get(&self, name: &str) -> Option<String> {
            web_sys::window()?.local_storage().ok()??.get_item(name).ok()?
        }

        fn set(&self, name: &str, value: Option<&str>) -> bool {
            let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else { return false };
            match value {
                Some(v) => s.set_item(name, v).is_ok(),
                None => s.remove_item(name).is_ok(),
            }
        }
    }

    /// Runs a function on the app's one book.
    pub type WithBook = fn(&mut dyn FnMut(&mut Book));

    /// Whose page this is (`starbase_design::page_person`: `current`, `account` and `other`).
    #[derive(Clone, Copy)]
    pub struct Page {
        pub current: fn() -> Option<String>,
        pub account: fn() -> Option<String>,
        pub other: fn(&web_sys::Headers) -> Option<String>,
    }

    impl Page {
        fn tell(self, b: &mut Book) {
            if let Some(who) = (self.current)() {
                b.opened_by(&who, (self.account)().as_deref(), &Browser);
            }
        }
    }

    /// Sends what is waiting, one request at a time: an answer starts the next one. `with` runs a
    /// function on the app's book; `answered` is called after each answer (to draw again).
    pub fn pump(with: WithBook, answered: fn(), page: Page) {
        let mut op = None;
        with(&mut |b| {
            page.tell(b);
            op = b.next(&Browser);
        });
        let Some(op) = op else { return };
        wasm_bindgen_futures::spawn_local(async move {
            let mut answer = Some(send(&op, page.other).await);
            with(&mut |b| {
                page.tell(b);
                if let Some(a) = answer.take() {
                    b.answered(a, &Browser);
                }
            });
            answered();
            pump(with, answered, page);
        });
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

    /// Fetches a language's Hunspell files as they are: (`.aff`, `.dic`). For an engine that has its
    /// own parser (Slides).
    pub async fn fetch_dictionary_files(lang: Language) -> Result<(Vec<u8>, Vec<u8>), String> {
        let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
        let get = |ext: &'static str| async move {
            let resp = respond("GET", &dict_url(lang, ext), None).await?;
            if resp.status() != 200 {
                return Err(format!("the {} dictionary answered {}", lang.dir(), resp.status()));
            }
            let bytes = wasm_bindgen_futures::JsFuture::from(resp.array_buffer().map_err(js)?).await.map_err(js)?;
            Ok(web_sys::js_sys::Uint8Array::new(&bytes).to_vec())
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
pub use net::{Browser, Page, came_back, fetch_dictionary, fetch_dictionary_files, fetch_thesaurus, pump, send};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(dict_url(Language::EnGb, "dic"), format!("/spell/{}/en-gb/spelling.dic", data_hash("en-gb")));
        assert_eq!(dict_url(Language::EnUs, "aff"), format!("/spell/{}/en-us/spelling.aff", data_hash("en-us")));
        // The server takes exactly 16 hex digits out of the path; every language has files of its own.
        let hashes: std::collections::HashSet<_> = Language::all().iter().map(|l| data_hash(l.dir())).chain([data_hash("thesaurus")]).collect();
        assert_eq!(hashes.len(), Language::all().len() + 1);
        assert!(hashes.iter().all(|h| h.len() == 16 && *h != data_hash("no such folder")));
        assert_eq!(thesaurus_url(), format!("/spell/{}/thesaurus/en.tsv", data_hash("thesaurus")));
    }

    #[test]
    fn answers() {
        let l = parse_answer(200, r#"{"words":["a","kita"],"more":{"kita":{"as":"Kita"}},"for":"ann","did":{"added":[{"as":"Kita"}]}}"#).unwrap();
        assert_eq!((l.who.as_deref(), l.words["kita"].text.as_str(), l.did.added.len()), (Some("ann"), "Kita", 1));
        assert_eq!(parse_answer(200, r#"{"words":["a"]}"#).unwrap().words.len(), 1, "an older server's answer");
        let e = parse_answer(503, r#"{"error":"Not now","for":"ann"}"#).unwrap_err();
        assert_eq!((e.status, e.message.as_str(), e.who.as_deref()), (503, "Not now", Some("ann")));
        assert!(!e.damaged && parse_answer(503, r#"{"error":"Damaged","damaged":true}"#).unwrap_err().damaged);
        assert!(parse_answer(401, "").unwrap_err().signed_out());
        let no = |status| WordsError { status, message: String::new(), who: None, damaged: false }.refused();
        assert!([400, 403, 409, 413].into_iter().all(no), "asking again changes nothing");
        assert!(![0, 401, 404, 405, 408, 422, 425, 429, 500, 503].into_iter().any(no), "these pass, or nobody knows");
        assert!([404, 405].into_iter().all(|s| parse_answer(s, "").unwrap_err().message.starts_with("The server can't")));
        let made = |body| parse_answer(200, body).unwrap().made;
        assert!(made(r#"{"words":[],"made":true}"#) && !made(r#"{"words":["a"]}"#));
        assert!(parse_answer(200, "nope").is_err() && parse_answer(200, r#"{"words":[7]}"#).is_err());
    }

    #[test]
    fn shipped_files_load() {
        for &lang in Language::all() {
            let (aff, dic) = lang.data_files();
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
            let s = speller_from(lang, &std::fs::read(dir.join(aff)).unwrap(), &std::fs::read(dir.join(dic)).unwrap());
            assert!(s.is_ok());
        }
    }
}
