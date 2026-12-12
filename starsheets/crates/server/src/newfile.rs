//! `POST api/new` (card 293): a new file from the shared "New" popup.
//!
//! `?kind=doc|sheet|slides|board|notes&name=<stem>&folder=<path>&template=<key>&token=<id>`, no
//! body. The bytes are the server's own (`starbase_templates`: a blank file, or a copy of a
//! template); the file is then made exactly like an upload through `POST api/files` (the same
//! folder checks, " (2)" naming, journal entry, list cache and activity), but it is not marked
//! "from outside". The client's `token` makes a double press or a retry after a lost reply make
//! one file: the same user sending the same token within [`KEEP`] gets the first reply again.

use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, Response, StatusCode, header};
use serde_json::{Value, json};

use crate::{Shared, error, me_of, please_sign_in};

/// How long a token is remembered.
const KEEP: Duration = Duration::from_secs(600);
/// How many tokens are remembered per person (the oldest go first).
const PER_USER: usize = 64;
/// The longest name (before the ending), in characters.
const MAX_NAME: usize = 200;
/// A file name on disk holds at most 255 bytes: leave room for the ending and a " (2)" number,
/// so 200 accented letters (2 bytes each) are refused with the same words, not a failed write.
const MAX_BYTES: usize = 240;
/// How long a second request with a token waits for the first one to finish.
const WAIT: Duration = Duration::from_secs(60);

/// Marks the inner upload made for `api/new`: the server's own content, not "from outside".
/// An extension, so no request from outside can set it.
#[derive(Clone, Copy)]
pub(crate) struct MadeHere;

/// A remembered token: its time and, once the file is made, the reply.
struct Seen {
    token: String,
    at: Instant,
    reply: Option<(u16, Bytes)>,
}

static TOKENS: LazyLock<Mutex<HashMap<String, VecDeque<Seen>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The ending a kind's file gets.
fn ending(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "doc" => "docx",
        "sheet" => "xlsx",
        "slides" => "pptx",
        "board" => "kanban",
        "notes" => "notes",
        _ => return None,
    })
}

/// What a name with nothing usable in it ("." or "..") becomes.
fn default_stem(kind: &str) -> &'static str {
    match kind {
        "doc" => "Untitled document",
        "sheet" => "Untitled spreadsheet",
        "slides" => "Untitled presentation",
        "board" => "Untitled board",
        _ => "Untitled notebook",
    }
}

/// The name the file is made under (before its ending): the store trims leading dots and spaces
/// off a file name, so "." or ".." (which would leave a file called just "docx") get the kind's
/// default name instead.
fn stem_for(kind: &str, name: &str) -> String {
    let s = name.trim().trim_start_matches(['.', ' ']);
    if s.is_empty() { default_stem(kind).to_string() } else { name.trim().to_string() }
}

/// The file's first bytes: the template's copy, or the kind's blank.
fn bytes_for(kind: &str, template: Option<&str>) -> Result<&'static [u8], Response<Body>> {
    use starbase_templates::Kind;
    let want = match kind {
        "doc" => Some(Kind::Document),
        "sheet" => Some(Kind::Spreadsheet),
        "slides" => Some(Kind::Presentation),
        _ => None,
    };
    match template.filter(|t| !t.is_empty() && *t != "blank") {
        Some(key) => {
            let t = starbase_templates::find(key).filter(|t| Some(t.kind) == want).ok_or_else(|| error(404, "no such template"))?;
            starbase_templates::bytes(t.key).ok_or_else(|| error(404, "no such template"))
        }
        None => Ok(match kind {
            "board" => starbase_templates::BLANK_BOARD.as_bytes(),
            "notes" => starbase_templates::BLANK_NOTEBOOK.as_bytes(),
            _ => starbase_templates::blank(want.ok_or_else(|| error(400, "Choose what to make"))?),
        }),
    }
}

/// The popup's words for a name it would not send.
pub(crate) fn name_problem(name: &str) -> Option<&'static str> {
    let name = name.trim();
    if name.is_empty() {
        Some("Type a name")
    } else if name.contains(['/', '\\']) || name.chars().any(char::is_control) {
        Some("A name can't contain / or \\")
    } else if name.chars().count() > MAX_NAME || name.len() > MAX_BYTES {
        Some("That name is too long (200 characters at most)")
    } else {
        None
    }
}

fn reply_of(code: u16, body: Bytes) -> Response<Body> {
    Response::builder()
        .status(code)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(body))
        .unwrap()
}

/// What to do with a token: answer at once (a reply remembered), or go ahead and make the file.
enum Turn {
    Answer(u16, Bytes),
    Make,
}

fn take_turn(who: &str, token: &str) -> Option<Turn> {
    let mut all = TOKENS.lock().unwrap_or_else(|e| e.into_inner());
    let mine = all.entry(who.to_string()).or_default();
    mine.retain(|s| s.at.elapsed() < KEEP);
    match mine.iter().find(|s| s.token == token) {
        Some(Seen { reply: Some((code, body)), .. }) => Some(Turn::Answer(*code, body.clone())),
        Some(_) => None,
        None => {
            if mine.len() >= PER_USER {
                // Never drop one still being made: its twin would make a second file.
                if let Some(i) = mine.iter().position(|s| s.reply.is_some()) {
                    mine.remove(i);
                }
            }
            mine.push_back(Seen { token: token.to_string(), at: Instant::now(), reply: None });
            Some(Turn::Make)
        }
    }
}

/// The first request with this token finished: remember a made file's reply, or forget the
/// token after a refusal so a retry can try again.
fn finish(who: &str, token: &str, made: Option<(u16, Bytes)>) {
    let mut all = TOKENS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mine) = all.get_mut(who) else { return };
    match made {
        Some(r) => {
            if let Some(s) = mine.iter_mut().find(|s| s.token == token) {
                s.reply = Some(r);
            }
        }
        None => mine.retain(|s| s.token != token),
    }
}

pub(crate) async fn handle(app: Shared, req: Request) -> Response<Body> {
    let mut q = HashMap::new();
    for (k, v) in form_urlencoded::parse(req.uri().query().unwrap_or("").as_bytes()) {
        q.entry(k.into_owned()).or_insert_with(|| v.into_owned());
    }
    let me = me_of(&app, req.extensions(), req.headers());
    if app.auth && me.is_none() {
        return please_sign_in(&app, req.headers());
    }
    let who = me.map(|u| u.username).unwrap_or_default();
    let get = |k: &str| q.get(k).map(String::as_str).unwrap_or("");
    let kind = get("kind");
    let Some(ext) = ending(kind) else { return error(400, "Choose what to make") };
    if let Some(words) = name_problem(get("name")) {
        return error(400, words);
    }
    let token = get("token").trim();
    if token.is_empty() || token.len() > 64 {
        return error(400, "Missing token: please try again");
    }
    if kind == "notes" {
        // Notebooks live in Notes' own store, never in Drive (card 311): the token is the
        // request id, so a double press makes one notebook.
        let (name, request) = (get("name").trim().to_string(), token.to_string());
        let sent = json!({ "name": name, "request": request }).to_string().into_bytes();
        let answer =
            crate::blocking(&app, move |a| crate::notes::route(&a.store, &who, "POST", &["notes".to_string()], &HashMap::new(), None, &sent)).await;
        let Some(a) = answer else { return error(500, "server error") };
        let ok = a.code == 200;
        let body = if ok { a.json.to_string() } else { json!({ "error": a.json["error"] }).to_string() };
        return reply_of(if ok { 201 } else { a.code }, Bytes::from(body));
    }
    let body = match bytes_for(kind, q.get("template").map(String::as_str)) {
        Ok(b) => b,
        Err(r) => return r,
    };
    // One request per token makes the file; a twin waits for its reply.
    let started = Instant::now();
    loop {
        match take_turn(&who, token) {
            Some(Turn::Answer(code, b)) => return reply_of(code, b),
            Some(Turn::Make) => break,
            None if started.elapsed() > WAIT => return error(409, "Still being made: please try again"),
            None => tokio::time::sleep(Duration::from_millis(50)).await,
        }
    }
    let folder = get("folder").to_string();
    let name = format!("{}.{ext}", stem_for(kind, get("name")));
    let enc = |s: &str| form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
    let mut uri = format!("/api/files?as_is=1&name={}", enc(&name));
    if !folder.is_empty() {
        uri.push_str(&format!("&folder={}", enc(&folder)));
    }
    let (parts, _) = req.into_parts();
    let mut inner = Request::builder().method(Method::POST).uri(uri).body(Body::from(Bytes::from_static(body))).unwrap();
    *inner.headers_mut() = parts.headers;
    inner.headers_mut().insert(header::CONTENT_LENGTH, HeaderValue::from(body.len()));
    inner.headers_mut().remove(header::CONTENT_TYPE);
    *inner.extensions_mut() = parts.extensions;
    inner.extensions_mut().insert(MadeHere);
    let resp = Box::pin(crate::handle(State(app), inner)).await;
    let (head, b) = resp.into_parts();
    let b = axum::body::to_bytes(b, 1 << 20).await.unwrap_or_default();
    let code = head.status.as_u16();
    if head.status == StatusCode::CREATED {
        finish(&who, token, Some((code, b.clone())));
        return reply_of(code, b);
    }
    finish(&who, token, None);
    if code == 403 {
        // The popup's words, naming the place (its last part).
        let place = folder.trim_end_matches('/').rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or("this folder");
        let was: Value = serde_json::from_slice(&b).unwrap_or(Value::Null);
        let words = match was["error"].as_str() {
            Some(e) if e.starts_with("You can only") => format!("You can only view “{place}”."),
            Some(e) => e.to_string(),
            None => "You don't have access to that.".to_string(),
        };
        return reply_of(403, Bytes::from(json!({"error": words}).to_string()));
    }
    Response::from_parts(head, Body::from(b))
}

#[cfg(test)]
#[path = "newfile_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "newfile_drive_tests.rs"]
mod drive_tests;
