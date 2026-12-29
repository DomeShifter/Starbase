//! AI tags over HTTP (docs/photos-api.md, "AI tags"). The tags come from the tags step of the
//! worker (tag_worker.rs) and are stored in the index (tags.rs), apart from people's own labels:
//! an AI tag becomes a label only when someone presses "keep".
//!
//! - `GET /api/photos/tags`: `{"on", "can_toggle", "model", "models": [{"key", "name", "size",
//!   "have"}], "can_download", "download": {"busy", "file", "got", "total", "error"}, "note",
//!   "missing", "progress": {"done", "all", "tags"}}` (`download`, `missing` and `models`' sizes
//!   only for the server's owner). The download state is shared with the face models: one
//!   download runs at a time.
//! - `POST /api/photos/tags` `{"on": bool}` and/or `{"model": "standard"|"light"}` (the owner).
//!   Turning on (once a model is picked, card 110) or picking a model while on starts the
//!   model download at once when the file is missing (card 203).
//! - `POST /api/photos/tags/models` (owner): download the picture model now (once it is here and
//!   descriptive search is on: the text model).
//! - Descriptive search (card 144, describe.rs): the GET answer's `"describe": {"on", "usable",
//!   "can_toggle", "have", "size", "loaded", "note"}`; `POST /api/photos/tags` `{"describe": bool}`
//!   (owner; on also starts the text model's download); `POST /api/photos/tags/describe`
//!   `{"q", "v": [..]}` → `{"q", "found": [{"v", "score"}]}` among the caller's own `v`s, best
//!   first (409 while off, 503 while the model is missing or loading failed).
//! - `GET /api/photos/tags/FILE`: `{"on", "tags": [{"word", "score"}]}` for a picture the caller
//!   may see (the Info answer has the same list as `ai_tags`).
//! - `POST /api/photos/tags/FILE/remove` `{"word"}`: the tag is wrong: it goes for good (never
//!   suggested for that picture again). Needs the right to edit the picture.
//! - `POST /api/photos/tags/FILE/keep` `{"word"}`: copies the tag into the picture's labels
//!   (its XMP sidecar, as the Info panel saves them) and takes it off the suggestions.
//!   Answers `{"labels": [..], "tags": [..]}`.
//!
//! The picture lists carry `"ai": ["word", ..]` on each picture that has tags (only when AI tags
//! are on). Everything is checked against the pictures the caller may see right now, so nobody
//! reads the tags of a picture they can't open.

use std::collections::{HashMap, HashSet};

use axum::body::Body;
use axum::http::Response;
use serde_json::{Value, json};

use super::edits::look;
use super::sidecar::{self, Info};
use super::{Photos, describe, ml, service, tags};
use crate::{App, Shared, auth, blocking, error, send_json};

/// A tag word as people type it: at most this long.
const MAX_WORD: usize = 100;

pub async fn route(app: &Shared, m: &str, p: &[String], me: Option<auth::User>, body: &[u8]) -> Response<Body> {
    if app.auth && me.is_none() {
        return error(401, "Sign in first.");
    }
    let b: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let owner = !app.auth || me.as_ref().is_some_and(|u| u.owner);
    match (m, p.len()) {
        ("GET", 2) => answer(blocking(app, move |a| Ok(state(a, owner))).await),
        ("POST", 2) => answer(blocking(app, move |a| set(a, owner, &b)).await),
        ("POST", 3) if p[2] == "describe" => describe(app, me, b).await,
        ("POST", 3) if p[2] == "delete" => {
            let me = me.clone();
            answer(blocking(app, move |a| super::forget::tags_route(a, &me, owner, &b)).await)
        }
        ("POST", 3) if p[2] == "models" => answer(blocking(app, move |a| fetch(a, owner)).await),
        ("GET", 3) => {
            let id = p[2].clone();
            answer(blocking(app, move |a| of_photo(a, me, &id)).await)
        }
        ("POST", 4) if p[3] == "remove" => {
            let id = p[2].clone();
            answer(blocking(app, move |a| remove(a, me, &id, &b)).await)
        }
        ("POST", 4) if p[3] == "keep" => keep(app, me, p[2].clone(), &b).await,
        ("GET" | "POST", _) => error(404, "not found"),
        _ => error(405, "use GET or POST"),
    }
}

type Answer = Result<Value, Response<Body>>;

fn answer(r: Option<Answer>) -> Response<Body> {
    match r {
        Some(Ok(v)) => send_json(&v, 200),
        Some(Err(e)) => e,
        None => error(500, "the server is busy"),
    }
}

fn svc(a: &App) -> Result<std::sync::Arc<Photos>, Response<Body>> {
    service(&a.store).ok_or_else(|| error(503, "Photos aren't available on this server."))
}

fn state(a: &App, owner: bool) -> Value {
    let Some(s) = service(&a.store) else { return json!({"on": false, "note": "Photos aren't available on this server."}) };
    let current = s.tags_model();
    let (done, all, n) = s.with_db(|ix| tags::progress(ix, current));
    let missing = s.missing_models(ml::Purpose::Tags);
    let d = s.ml.dl.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let models: Vec<Value> = tags::MODELS
        .iter()
        .filter_map(|(key, name)| {
            let f = ml::model_file(name)?;
            let have = s.models_dir().join(f.file).is_file();
            Some(json!({"key": key, "name": f.what, "size": f.get.as_ref().map(|g| g.size), "have": have, "current": *name == current}))
        })
        .collect();
    json!({
        "on": s.tags_on(),
        "can_toggle": owner,
        "model_chosen": s.tags_model_chosen(),
        "model": tags::MODELS.iter().find(|(_, n)| *n == current).map_or("standard", |(k, _)| k),
        "models": models,
        "can_download": owner
            && cfg!(feature = "ml")
            && (d.busy || (!missing.is_empty() && missing.iter().all(|m| m.get.is_some())) || (s.with_db(describe::on) && !s.missing_models(ml::Purpose::Describe).is_empty())),
        "download": if owner { json!({"busy": d.busy, "file": d.file, "got": d.got, "total": d.total, "error": d.error}) } else { Value::Null },
        "note": s.ml.tags.note(),
        "missing": if owner { missing.iter().map(|m| json!({"file": m.file, "what": m.what, "licence": m.licence, "url": m.url})).collect() } else { Vec::new() },
        "progress": {"done": done, "all": all, "tags": n},
        "describe": describe_state(&s, owner),
    })
}

/// Descriptive search (card 144) in the settings answer. Everyone learns whether it is on (the
/// app offers it then); the owner also sees the download and the model's note.
fn describe_state(s: &Photos, owner: bool) -> Value {
    let missing = s.missing_models(ml::Purpose::Describe);
    let size: u64 = ml::REGISTRY.iter().filter(|(_, m)| m.purpose == ml::Purpose::Describe).filter_map(|(_, m)| m.get.as_ref().map(|g| g.size)).sum();
    let switched = s.with_db(describe::on);
    json!({
        "on": switched,
        "usable": switched && s.tags_on() && missing.is_empty(),
        "can_toggle": owner,
        "have": missing.is_empty(),
        "size": size,
        "loaded": owner && s.ml.describe.loaded(),
        "note": if owner { json!(s.ml.describe.note()) } else { Value::Null },
    })
}

/// `POST /api/photos/tags/describe` `{"q": "red car", "v": ["<16 hex>", …]}`: the pictures among
/// `v` (the caller's own list) that match the phrase, best first. Card 398: only pictures the
/// caller can see count, by the rule their All photos list (where the `v`s come from) is built
/// by; any other `v` is answered as one that does not exist.
async fn describe(app: &Shared, me: Option<auth::User>, b: Value) -> Response<Body> {
    let q = b["q"].as_str().unwrap_or_default().to_string();
    let Some(vs) = b["v"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>()) else {
        return error(400, "Send {\"q\": \"...\", \"v\": [...]}.");
    };
    answer(
        blocking(app, move |a| {
            let s = svc(a)?;
            match s.describe_search(&q, &vs, || super::people::visible(a, &s, &me).into_keys().collect()) {
                Ok(found) => Ok(json!({"q": q, "found": found.iter().map(|(v, sc)| json!({"v": v, "score": sc})).collect::<Vec<_>>()})),
                Err(describe::Refused::Off) => Err(error(409, "Descriptive search is off.")),
                Err(describe::Refused::Bad(e)) => Err(error(400, &e)),
                Err(describe::Refused::NotReady(e)) => Err(error(503, &e)),
            }
        })
        .await,
    )
}

fn set(a: &App, owner: bool, b: &Value) -> Answer {
    if !owner {
        return Err(error(403, "Only the server's owner can change AI tags."));
    }
    let s = svc(a)?;
    let (on, model, desc) = (b.get("on"), b.get("model"), b.get("describe"));
    if on.is_none() && model.is_none() && desc.is_none() {
        return Err(error(400, "Send {\"on\": true} or false, and/or {\"model\": \"standard\"} or \"light\"."));
    }
    let size = |m: &Value| m.as_str().filter(|m| tags::MODELS.iter().any(|(k, _)| k == m)).map(String::from);
    let model = model.map(|m| size(m).ok_or_else(|| error(400, "model is \"standard\" or \"light\"."))).transpose()?;
    let on = on.map(|v| v.as_bool().ok_or_else(|| error(400, "on is true or false."))).transpose()?;
    let desc = desc.map(|v| v.as_bool().ok_or_else(|| error(400, "describe is true or false."))).transpose()?;
    // All of it or nothing.
    let set = |ix: &super::index::Index| {
        model.as_deref().map_or(Ok(true), |m| tags::set_model(ix, m))?;
        on.map_or(Ok(()), |on| tags::set_on(ix, on))?;
        desc.map_or(Ok(()), |d| describe::set_on(ix, d))
    };
    s.with_db(|ix| super::choices::change(ix, &s.meta, None, || set(ix))).map_err(|e| error(500, &e))?;
    // Card 203: switching AI tags on (with a model picked, card 110), or picking a model while
    // they are on, starts the download now, so the answer already shows its progress; the worker
    // only got to it after thumbnails, look-alikes and faces. Busy with another download: the
    // "Download model" button stays and the worker tries again later.
    if (on.is_some() || model.is_some()) && cfg!(feature = "ml") && s.tag_model_wanted() {
        let _ = s.clone().fetch_models(ml::Purpose::Tags);
    }
    if let Some(d) = desc {
        if !d {
            s.ml.describe.clear();
        } else if cfg!(feature = "ml") && s.tags_on() && !s.missing_models(ml::Purpose::Describe).is_empty() {
            // Turning it on (with AI tags on) is the owner's go-ahead for the download. Busy with
            // another download, or AI tags still off: the "Download model" button fetches it later.
            let _ = s.clone().fetch_models(ml::Purpose::Describe);
        }
    }
    s.ml.poke();
    Ok(state(a, owner))
}

/// The owner's "Download the picture model".
fn fetch(a: &App, owner: bool) -> Answer {
    if !owner {
        return Err(error(403, "Only the server's owner can download the AI tags model."));
    }
    let s = svc(a)?;
    if !cfg!(feature = "ml") {
        return Err(error(400, "This server was built without the `ml` feature, so the model would not be used."));
    }
    // The picture model first; then, once that is here, descriptive search's text model.
    let purpose = if s.missing_models(ml::Purpose::Tags).is_empty() && s.with_db(describe::on) { ml::Purpose::Describe } else { ml::Purpose::Tags };
    s.fetch_models(purpose).map_err(|e| error(400, &e))?;
    Ok(state(a, owner))
}

fn tag_list(s: &Photos, path: &str) -> Vec<Value> {
    let Some(key) = s.row(path).and_then(|r| r.thumb_key().map(str::to_string)) else { return Vec::new() };
    let model = s.tags_model();
    s.with_db(|ix| tags::tags_of(ix, &key, model)).unwrap_or_default().into_iter().map(|(w, sc)| json!({"word": w, "score": sc})).collect()
}

/// The Info answer's `ai_tags` for the picture at `path` (the caller has been checked): the
/// suggestions, or none while AI tags are off.
pub fn for_info(app: &App, path: &str) -> Value {
    match service(&app.store) {
        Some(s) if s.tags_on() => Value::Array(tag_list(&s, path)),
        _ => json!([]),
    }
}

fn of_photo(a: &App, me: Option<auth::User>, id: &str) -> Answer {
    let s = svc(a)?;
    let l = look(a, me.as_ref(), id)?;
    let on = s.tags_on();
    Ok(json!({"on": on, "tags": if on { tag_list(&s, &l.path) } else { Vec::new() }}))
}

/// The word in `b`, trimmed, if it is a current AI tag of the picture at `path`.
fn word_of(s: &Photos, path: &str, b: &Value) -> Result<(String, String), Response<Body>> {
    let w = b["word"].as_str().map(str::trim).filter(|w| !w.is_empty() && w.chars().count() <= MAX_WORD);
    let w = w.ok_or_else(|| error(400, "Send {\"word\": \"...\"}."))?;
    let key = s.row(path).and_then(|r| r.thumb_key().map(str::to_string)).ok_or_else(|| error(404, "No such picture."))?;
    let model = s.tags_model();
    let have = s.with_db(|ix| tags::tags_of(ix, &key, model)).unwrap_or_default();
    if !have.iter().any(|(x, _)| x == w) {
        return Err(error(404, "That tag isn't suggested for this picture."));
    }
    Ok((key, w.to_string()))
}

fn remove(a: &App, me: Option<auth::User>, id: &str, b: &Value) -> Answer {
    let s = svc(a)?;
    let l = look(a, me.as_ref(), id)?;
    if !l.may_edit {
        return Err(error(403, "You can view this picture but not change its tags."));
    }
    let (key, word) = word_of(&s, &l.path, b)?;
    s.with_db(|ix| tags::remove(ix, &key, &word)).map_err(|_| error(500, "couldn't save"))?;
    Ok(json!({"tags": tag_list(&s, &l.path)}))
}

async fn keep(app: &Shared, me: Option<auth::User>, id: String, b: &Value) -> Response<Body> {
    let (me2, id2, b2) = (me.clone(), id.clone(), b.clone());
    // Under the store lock: who may, the word, and the labels as they are now.
    let first = blocking(app, move |a| -> Result<(String, String, String, Info, String), Response<Body>> {
        let s = svc(a)?;
        let l = look(a, me2.as_ref(), &id2)?;
        if !l.may_edit || l.read_only.is_some() {
            return Err(error(403, "You can't change this picture's details."));
        }
        let (key, word) = word_of(&s, &l.path, &b2)?;
        Ok((l.path.clone(), key, word, l.bytes().map(sidecar::read_info).unwrap_or_default(), l.etag()))
    })
    .await;
    let (path, key, word, mut info, etag) = match first {
        Some(Ok(f)) => f,
        Some(Err(r)) => return r,
        None => return error(500, "the server is busy"),
    };
    let mut labels = info.labels.clone();
    if !labels.iter().any(|l| l.eq_ignore_ascii_case(&word)) {
        info.labels.push(word.clone());
        let new = match info.cleaned() {
            Ok(i) => i,
            Err(e) => return error(400, &format!("Can't add the label: {e}")),
        };
        labels = new.labels.clone();
        let r = super::info::save(app, me.clone(), id, new, Some(etag)).await;
        if r.status().as_u16() != 200 {
            return r;
        }
    }
    let app2 = app.clone();
    let out = crate::lockstat::spawn_blocking(move || -> Answer {
        let s = svc(&app2)?;
        s.with_db(|ix| tags::remove(ix, &key, &word)).map_err(|_| error(500, "couldn't save"))?;
        Ok(json!({"labels": labels, "tags": tag_list(&s, &path)}))
    })
    .await;
    match out {
        Ok(Ok(v)) => send_json(&v, 200),
        Ok(Err(r)) => r,
        Err(_) => error(500, "server error"),
    }
}

/// Adds `"ai"` (the AI tag words) to every picture in a list that has some. Only while AI tags
/// are on. `v` (the thumbnail key's first 16 characters) says which picture is which.
pub async fn attach(app: &Shared, mut photos: Vec<Value>) -> Vec<Value> {
    let app2 = app.clone();
    crate::lockstat::spawn_blocking(move || {
        let Some(s) = service(&app2.store).filter(|s| s.tags_on()) else { return photos };
        let want: HashSet<String> = photos.iter().filter_map(|p| p["v"].as_str().map(str::to_string)).collect();
        let model = s.tags_model();
        let found: HashMap<String, Vec<String>> = s.with_db(|ix| tags::words_by_tag(ix, model, want.iter().map(String::as_str)));
        for p in photos.iter_mut() {
            if let Some(w) = p["v"].as_str().and_then(|v| found.get(v)) {
                p["ai"] = json!(w);
            }
        }
        photos
    })
    .await
    .unwrap_or_default()
}
