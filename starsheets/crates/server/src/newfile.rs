//! `POST api/new` (card 293): a new file from the shared "New" popup.
//!
//! `?kind=doc|sheet|slides|board|notes&name=<stem>&folder=<path>&template=<key>&token=<id>`, no
//! body. The bytes are the server's own (`starbase_templates`: a blank file, or a copy of a
//! template); the file is then made exactly like an upload through `POST api/files` (the same
//! folder checks, " (2)" naming, journal entry, list cache and activity), but it is not marked
//! "from outside". The client's `token` makes a double press or a retry after a lost reply make
//! one file: the same user sending the same token within [`KEEP`] gets the first reply again.
//!
//! Card 629, Word files only: `template=file:<id>` starts from a document this person can see (a
//! template of somebody's own), and `as=template` with it makes a template (`.dotx`) instead of a
//! document. Either way it is a copy with a fresh author and dates and without comments
//! ([`template_copy`]); its content from the web stays blocked if it was so in the source.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, Response, StatusCode, header};
use serde_json::{Value, json};
use starbase_templates::English;
use tokio::sync::Semaphore;

use crate::sharing::{Access, Role};
use crate::template_copy::{self, No};
use crate::{Shared, error, me_of, please_sign_in};

/// How long a token is remembered.
const KEEP: Duration = Duration::from_secs(600);
/// How many tokens are remembered per person (the oldest go first).
const PER_USER: usize = 64;
/// How long a second request with a token waits for the first one to finish.
const WAIT: Duration = Duration::from_secs(60);

/// Marks the inner upload made for `api/new`: the server's own content (or a copy of a document whose
/// content this person already allows), not "from outside".
/// An extension, so no request from outside can set it.
#[derive(Clone, Copy)]
pub(crate) struct MadeHere;

/// Marks every inner request of `api/new`, also one with a person's own template: nobody sends this body,
/// it is here already, so it waits for no upload (card 693). An extension, as [`MadeHere`].
#[derive(Clone, Copy)]
pub(crate) struct FromNew;

/// A remembered token: its time and, once the file is made, the reply.
struct Seen {
    token: String,
    at: Instant,
    reply: Option<(u16, Bytes)>,
}

static TOKENS: LazyLock<Mutex<HashMap<String, VecDeque<Seen>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The usual language of `who`, for a document made for them (card 499): the account's `spell`
/// setting. British when none was chosen or it can't be read just now, never a refusal.
pub(crate) async fn usual_english(app: &Shared, who: Option<crate::auth::User>) -> English {
    let Some(who) = who else { return English::default() };
    let lang = crate::blocking(app, move |a| {
        let all = crate::spaces::settings(&a.store, &who).ok()?;
        all.get("spell")?["v"]["lang"].as_str().map(English::of)
    });
    lang.await.flatten().unwrap_or_default()
}

/// The file's first bytes: the template's copy, or the kind's blank.
fn bytes_for(kind: &str, template: Option<&str>, english: English) -> Result<&'static [u8], Response<Body>> {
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
            starbase_templates::bytes_in(t.key, english).ok_or_else(|| error(404, "no such template"))
        }
        None => Ok(match kind {
            "board" => starbase_templates::BLANK_BOARD.as_bytes(),
            "notes" => starbase_templates::BLANK_NOTEBOOK.as_bytes(),
            _ => starbase_templates::blank_in(want.ok_or_else(|| error(400, "Choose what to make"))?, english),
        }),
    }
}

/// A template's file is being moved, or can't be read just now: it may well be there.
pub(crate) const TRY_AGAIN: &str = "That file can't be read just now. Please try again.";

/// The largest document made into a template or used as one: it is read whole, under the store lock.
const MAX_SOURCE: u64 = 64 << 20;

/// One copy is made at a time: each may take a good part of the server's memory.
static TURN: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(1)));

/// How long the next one waits for its turn.
const TURN_WAIT: Duration = Duration::from_secs(10);

/// A document of somebody's own to start from.
struct Source {
    bytes: Vec<u8>,
    /// This person may change it (so they can settle its suggestions themselves).
    can_edit: bool,
    /// Its content from the web is allowed for this person: it is in the copy too.
    external: bool,
}

/// Card 629: the file `id` as `me` may use it; run under the store lock. One that isn't there, is in
/// the Bin or isn't shared with them reads the same: no such template.
fn source(app: &crate::App, me: Option<&crate::auth::User>, id: &str) -> Result<Source, Response<Body>> {
    let store = &app.store;
    let gone = || error(404, "no such template");
    let again = || error(409, TRY_AGAIN);
    let access = Access::cached(store, app.auth, me, false);
    if access.cannot_tell(id) {
        return Err(again());
    }
    let mut role = access.file_role(id);
    let Some(listed) = access.file_paths.get(id).filter(|_| role >= Role::View) else { return Err(gone()) };
    let Some(path) = Access::path_for(store, app.auth, me, id) else {
        // Known to this person, but not found just now: only "there is no such file" is a no.
        return Err(match std::fs::symlink_metadata(store.full(listed)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => gone(),
            _ => again(),
        });
    };
    if access.in_drive(&path) {
        role = access.folder_role(&path);
    }
    if role < Role::View {
        return Err(gone());
    }
    let lower = path.to_lowercase();
    if !lower.ends_with(".docx") && !lower.ends_with(".dotx") {
        return Err(error(400, "Only a Word document (.docx) can be a template."));
    }
    store.not_busy(&path).map_err(|_| again())?;
    let full = store.full(&path);
    if std::fs::metadata(&full).map_err(|_| again())?.len() > MAX_SOURCE {
        return Err(error(413, "A template can't be larger than 64 MB."));
    }
    let bytes = crate::store::read_file(&full).map_err(|_| again())?;
    let external = me.is_none_or(|me| crate::spaces::external_now(store, me, id, &path));
    Ok(Source { bytes, can_edit: role >= Role::Edit, external })
}

/// The new file's bytes, made from the document `id`, and whether its content from the web is allowed.
async fn from_source(app: &Shared, me: Option<crate::auth::User>, id: String, as_template: bool) -> Result<(Bytes, bool), Response<Body>> {
    let who = me.as_ref().map(|u| u.name.clone()).unwrap_or_default();
    let Ok(Ok(turn)) = tokio::time::timeout(TURN_WAIT, TURN.clone().acquire_owned()).await else {
        return Err(error(503, "Starbase is busy just now. Please try again."));
    };
    // The turn goes with the work: a person who leaves does not end it early.
    let read = crate::blocking(app, move |a| (source(a, me.as_ref(), &id), turn)).await;
    let (read, turn) = read.ok_or_else(|| error(500, "server error"))?;
    let Source { bytes, can_edit, external } = read?;
    let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let made = crate::lockstat::spawn_blocking(move || {
        let _turn = turn;
        template_copy::make(&bytes, &who, &now, as_template)
    })
    .await;
    match made.map_err(|_| error(500, "server error"))? {
        Ok(b) => Ok((Bytes::from(b), external)),
        Err(no) => Err(error(422, refusal(no, as_template, can_edit))),
    }
}

/// The words for a document that can't be a template, or can't be used as one.
fn refusal(no: No, as_template: bool, can_edit: bool) -> &'static str {
    match (no, as_template, can_edit) {
        (No::Damaged, true, _) => "This file can't be a template: it has a password or is damaged.",
        (No::Damaged, false, _) => "This template can't be used: it has a password or is damaged.",
        (No::TooLarge, true, _) => "This document is too large to make a template from.",
        (No::TooLarge, false, _) => "This template is too large to make a document from.",
        (No::Signed, true, _) => "This file is signed, so it can't be a template.",
        (No::Signed, false, _) => "This template is signed, so it can't be used.",
        (No::Suggestions, true, true) => "Suggestions are still open. Accept or reject them, then save as template.",
        (No::Suggestions, true, false) => "Suggestions are still open. Ask someone who can change it to settle them.",
        (No::Suggestions, false, true) => "This template has open suggestions. Settle them in the template first.",
        (No::Suggestions, false, false) => "This template has open suggestions. Ask someone who can change it to settle them.",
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
    let who = me.as_ref().map(|u| u.username.clone()).unwrap_or_default();
    let get = |k: &str| q.get(k).map(String::as_str).unwrap_or("");
    let kind = get("kind");
    let Some(ext) = starbase_templates::names::ending(kind) else { return error(400, "Choose what to make") };
    if let Some(words) = starbase_templates::names::problem(get("name")) {
        return error(400, words);
    }
    // Card 629: a document of somebody's own to start from, and whether a template is made.
    let own = q.get("template").and_then(|t| t.strip_prefix("file:")).map(str::to_string);
    let as_template = match (get("as"), &own) {
        ("", _) => false,
        ("template", Some(_)) => true,
        _ => return error(400, "Choose what to save as a template"),
    };
    if own.is_some() && kind != "doc" {
        return error(400, "Only a Word document (.docx) can be a template.");
    }
    let ext = if as_template { starbase_templates::names::TEMPLATE_ENDING } else { ext };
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
    let ready = if own.is_some() {
        None
    } else {
        let english = if kind == "doc" { usual_english(&app, me.clone()).await } else { English::default() };
        match bytes_for(kind, q.get("template").map(String::as_str), english) {
            Ok(b) => Some(Bytes::from_static(b)),
            Err(r) => return r,
        }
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
    // Read after the turn is taken: what the person may see and what the file holds at this moment.
    let (body, made_here) = match (ready, own) {
        (Some(b), _) => (b, true),
        (None, own) => match from_source(&app, me, own.unwrap_or_default(), as_template).await {
            Ok(made) => made,
            Err(r) => {
                finish(&who, token, None);
                return r;
            }
        },
    };
    let folder = get("folder").to_string();
    let name = format!("{}{ext}", starbase_templates::names::stem_for(kind, get("name")));
    let enc = |s: &str| form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
    let mut uri = format!("/api/files?as_is=1&name={}", enc(&name));
    if !folder.is_empty() {
        uri.push_str(&format!("&folder={}", enc(&folder)));
    }
    let (parts, _) = req.into_parts();
    let mut inner = Request::builder().method(Method::POST).uri(uri).body(Body::from(body.clone())).unwrap();
    *inner.headers_mut() = parts.headers;
    inner.headers_mut().insert(header::CONTENT_LENGTH, HeaderValue::from(body.len()));
    inner.headers_mut().remove(header::CONTENT_TYPE);
    *inner.extensions_mut() = parts.extensions;
    inner.extensions_mut().insert(FromNew);
    // Without it the upload is "from outside": its content from the web stays blocked.
    if made_here {
        inner.extensions_mut().insert(MadeHere);
    }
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

#[cfg(test)]
#[path = "usual_language_tests.rs"]
mod usual_language_tests;

#[cfg(test)]
#[path = "newfile_template_tests.rs"]
mod template_tests;
