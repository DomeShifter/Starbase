//! Card 701: the same request sent twice makes one file, one folder.
//!
//! An answer can be lost on the way (a phone that changes network, a proxy that gives up) after
//! the server did the work. The page then asks again, and without help it gets "film (2)". So
//! `POST api/files`, `POST api/folders` and the start of an upload in pieces take
//! `once=<token>`: the answer that made something is kept, and the same person's same token gets
//! it again. Without `once` nothing changes.
//!
//! - A token alone proves little (two parts of a page could number alike): what was asked for
//!   (route, folder, name, size) is kept with it, and must be the same.
//! - An upload in pieces is kept when it is finished, under the token of the start that sent it.
//!   A later start with that token answers with the file's `id`.
//! - An answer whose file or folder is gone by now is not given again: it is made anew.
//! - In memory only, the newest [`KEEP`] per person: a restart forgets them.
//! - Kept and looked up under the store lock (inside [`Store::route`]), so a repeat that comes
//!   while the first is still at work waits for it, and a lost connection can't come between.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use serde_json::Value;

use super::{Bad, Caller, R, Reply, Store, qs};

/// How many answers are kept for each person (the oldest go first).
pub(super) const KEEP: usize = 1024;
/// The longest token.
const LONGEST: usize = 100;

/// Per store folder and person: what was asked for, and the answer.
type Kept = HashMap<(PathBuf, String), VecDeque<(Asked, Value, u16)>>;
static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(Default::default);

/// One request that may come twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Asked {
    pub token: String,
    pub route: &'static str,
    pub folder: String,
    pub name: String,
    pub size: u64,
}

/// The `once` of a request; "" without one.
pub(super) fn token(q: &HashMap<String, String>) -> R<String> {
    let token = qs(q, "once").unwrap_or("");
    if token.len() > LONGEST {
        return Err(Bad::new(400, "the once token is too long"));
    }
    Ok(token.to_string())
}

impl Asked {
    /// `POST api/files` or `POST api/folders` with a token; `None` for every other request.
    pub fn of(method: &str, p: &[String], q: &HashMap<String, String>, body: &[u8]) -> R<Option<Asked>> {
        let (route, folder) = match (method, p) {
            ("POST", [one]) if one == "files" => ("files", "folder"),
            ("POST", [one]) if one == "folders" => ("folders", "path"),
            _ => return Ok(None),
        };
        let said = |k: &str| qs(q, k).unwrap_or("").to_string();
        let asked = Asked { token: token(q)?, route, folder: said(folder), name: said("name"), size: body.len() as u64 };
        Ok((!asked.token.is_empty()).then_some(asked))
    }
}

impl Store {
    /// The answer this person got before to the very same request, while what it names is there.
    pub(super) fn answered_before(&self, by: &str, asked: &Asked) -> Option<Reply> {
        let (v, code) = {
            let kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
            let mine = kept.get(&(self.root.clone(), by.to_string()))?;
            mine.iter().rev().find(|(a, ..)| a == asked).map(|(_, v, code)| (v.clone(), *code))?
        };
        (!self.is_gone(asked, &v)).then_some(Reply::Json(v, code))
    }

    /// The file or folder an answer names was deleted since: "saved" would be untrue now. What can't
    /// be looked at (a network folder that dropped out) is not gone.
    fn is_gone(&self, asked: &Asked, answer: &Value) -> bool {
        if asked.route == "folders" {
            let Some(path) = answer["path"].as_str() else { return false };
            // In a folder that shows nothing it can't be told: that may be the network folder's empty place.
            let absent = self.lstat(path).is_err_and(|e| e.kind() == io::ErrorKind::NotFound);
            return absent && matches!(self.under_empty_folder(path, &mut BTreeMap::new()), Ok(false));
        }
        let Some(id) = answer["id"].as_str().or(answer["existing"].as_str()) else { return false };
        !self.held('f', id) && matches!(self.path_of(id), Ok(None)) && !self.held('f', id)
    }

    /// Keeps the answer to a request that made something (a refusal is not kept: a new try may do
    /// better).
    pub(super) fn keep_answer(&self, by: &str, asked: Asked, answer: &R<Reply>) {
        let Ok(Reply::Json(v, code @ (200 | 201))) = answer else { return };
        if asked.token.is_empty() {
            return;
        }
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        let mine = kept.entry((self.root.clone(), by.to_string())).or_default();
        mine.push_back((asked, v.clone(), *code));
        while mine.len() > KEEP {
            mine.pop_front();
        }
    }

    /// [`Store::route`] for the requests above: the kept answer, or `make`'s, which is then kept.
    pub(super) fn once(&self, by: &Caller, asked: Option<Asked>, make: impl FnOnce() -> R<Reply>) -> R<Reply> {
        let Some(asked) = asked else { return make() };
        if let Some(before) = self.answered_before(&by.who, &asked) {
            return Ok(before);
        }
        let answer = make();
        self.keep_answer(&by.who, asked, &answer);
        answer
    }
}
