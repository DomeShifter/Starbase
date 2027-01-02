//! People over HTTP (docs/photos-api.md, "People"). Faces come from the face worker (ml.rs) and
//! are grouped in faces.rs. Everyone sees only the faces in pictures they may see right now, and
//! a group shows up only when they can see at least one of its pictures.
//!
//! - `GET /api/photos/people`: `{"on", "can_toggle", "forced", "note", "missing", "model",
//!   "progress": {"done", "all", "faces"}, "people": [card], "groups": [card]}`; a card is
//!   `{"id", "name", "count", "cover": {"id", "v", "box": [x, y, w, h]}}` (box 0..1 of the
//!   thumbnail). `people` are named (by name), `groups` unnamed (biggest first; the first 300,
//!   `?groups=N` for N, `groups_total` = how many there are). A face with neither a person nor
//!   a group is a one-face entry `f<face id>`: it opens, is named, merged or assigned like a group. `questions`:
//!   "Same person?" ([`MAX_QUESTIONS`]): `{"face", "person", "name", "a": face, "b": face}`
//!   (`a` the borderline face, `b` the person's cover face), `"faces"` how many faces it asks
//!   about: with more than three the card has no Yes.
//! - `GET /api/photos/people/ID`: `{"id", "name", "faces": [{"face", "id", "v", "box"}], "photos", "waiting"}`.
//! - `GET /api/photos/people/face/FACE/FILE[?v=]`: face FACE (in picture FILE) as a square
//!   [`FACE_PX`] JPEG, cut from the big thumbnail so it is sharp (`v` = the cover's content tag).
//! - `POST /api/photos/people/ID/name` `{"name"}`; `/merge` `{"into": ID}`; `/remove` `{"face"}`
//!   or `{"faces": [..]}` (out of a person: back to the unnamed groups, never that person again);
//!   `/same` `{"shown", "yes"}` and `/same/open` (the answer to a question about person ID, for
//!   exactly the faces shown: same_faces.rs). A merge and a yes answer also return `"merge"`: the
//!   merge record, for undo (people_merge.rs).
//! - `POST /api/photos/people/merge` `{"ids": [..], "into": ID}`, `POST
//!   /api/photos/people/merges/ID/undo`, `GET /api/photos/people/ID/alike`: people_merge.rs.
//! - `POST /api/photos/people/ID/ignore` or `/notface` `{"faces": [..]}` (none: the whole
//!   group): out of People into the "Ignored" or "Not faces" lists (`GET /api/photos/people`
//!   `"ignored"`, `"notfaces"`: faces as in a group, newest first, at most [`MAX_MARKED`]; the
//!   counts in `"ignored_count"`, `"notfaces_count"`). Nothing is deleted.
//! - `POST /api/photos/people/faces/ignore` or `/notface` `{"faces": [..]}`: the same by face
//!   ids, wherever those faces are now (a group page uses it: its group may be gone already).
//! - `POST /api/photos/people/marked/ACT` `{"faces": [..]}` on those lists: `unignore` (back to
//!   the unnamed groups), `isface` (likewise, for "not a face"), `regroup` (ignored faces lose
//!   their old group and are grouped again), `assign` `{"faces", "into": ID}` (to a person or a
//!   group, which becomes a person).
//! - `GET|POST /api/photos/faces` `{"on": bool}`: face recognition on or off (the server's owner;
//!   `STARBASE_PHOTOS_FACES` overrides).
//! - `GET /api/photos/faces/FILE`: the faces in picture FILE (the viewer's Info panel), only when
//!   the caller may see FILE (404 otherwise): `{"on", "people": [{"id", "name", "face", "pic",
//!   "v", "box"}], "unnamed": n}`: named people (by name, one face each), and how many other faces.
//! - `POST /api/photos/faces/models` (owner, `ml` builds): download the missing model files from
//!   their pinned URLs (SHA-256 checked) into the models folder; progress in `"download"`
//!   `{"busy", "file", "got", "total", "error"}`, `"can_download"` says whether the button applies.
//!
//! Names are per account: a name someone gives is shown only to them (faces.rs, `person_names`),
//! so nobody ever sees another account's names. Faces and their groups are kept by picture
//! content, so the faces of a picture two accounts can see show up for both, each with their own
//! name (or unnamed). Deferred hardening: grouping and merges are still one set for the whole
//! server (anyone who can see one of a group's pictures may merge it or take a face out).

use std::collections::{BTreeSet, HashMap, HashSet};

use axum::body::Body;
use axum::http::Response;
use serde_json::{Value, json};

use super::albums::{Seen, seen};
use super::faces::{self, Face, Who};
use super::people_record::{self, Action};
use super::routes::tag;
use super::service;
use crate::{App, Shared, auth, blocking, error, send_json, sharing};

const MAX_NAME: usize = 80;
/// Unnamed entries sent with one list; `?groups=N` asks for more (up to [`MAX_GROUPS_ASKED`]),
/// and `groups_total` says how many there are, so none is ever hidden by the page size.
const GROUPS_PAGE: usize = 300;
const MAX_GROUPS_ASKED: usize = 100_000;
/// "Same person?" questions sent with one list; `?questions=N` asks for more (see all), and
/// `questions_total` says how many there are.
const QUESTIONS_PAGE: usize = 20;
/// The most faces of the asked-about group a question shows.
const GROUP_FACES: usize = super::same_faces::CARD;
/// The most faces taken out in one go.
const MAX_REMOVE: usize = 500;
/// Most faces `people/faces/ignore|notface` takes at once: today's app hides a whole person
/// there in one call (card 240 review), so it is not held to [`MAX_REMOVE`].
const MAX_MARK: usize = 100_000;
/// The most faces listed in each of "Ignored" and "Not faces".
const MAX_MARKED: usize = 500;
/// The most parts of one press undone at once.
const MAX_SENDS: usize = 1000;

/// The owner's "Download face models": fetches the missing pinned model files in the background.
fn fetch(a: &App, owner: bool) -> Answer {
    if !owner {
        return Err(error(403, "Only the server's owner can download the face models."));
    }
    let s = svc(a)?;
    if !cfg!(feature = "ml") {
        return Err(error(400, "This server was built without face recognition (the `ml` feature), so the models would not be used."));
    }
    s.fetch_models(super::ml::Purpose::Faces).map_err(|e| error(400, &e))?;
    Ok(state(a, owner))
}

/// Whose names: the account name, or "" without sign-in.
pub(super) fn user(me: &Option<auth::User>) -> &str {
    me.as_ref().map_or("", |u| u.username.as_str())
}

/// The pictures I may see, by thumbnail key.
pub(super) type Vis = HashMap<String, Vec<Seen>>;

pub async fn route(app: &Shared, m: &str, p: &[String], q: &HashMap<String, String>, me: Option<auth::User>, body: &[u8]) -> Response<Body> {
    if app.auth && me.is_none() {
        return error(401, "Sign in first.");
    }
    // The People page, or the names in one picture: new faces are grouped after every round now.
    if (p[1] == "people" || p[1] == "faces" && m == "GET" && p.len() == 3)
        && let Some(s) = super::running(&app.store)
    {
        s.ml.people_used();
    }
    let b: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let owner = !app.auth || me.as_ref().is_some_and(|u| u.owner);
    let r = match (p[1].as_str(), m, p.len()) {
        ("faces", "GET", 2) => {
            let me = me.clone();
            blocking(app, move |a| Ok(state_for(a, &me, owner))).await
        }
        ("faces", "POST", 2) => blocking(app, move |a| toggle(a, owner, &b)).await,
        ("faces", "POST", 3) if p[2] == "delete" => {
            let me = me.clone();
            blocking(app, move |a| super::forget::faces_route(a, &me, owner, &b)).await
        }
        ("faces", "POST", 3) if p[2] == "models" => blocking(app, move |a| fetch(a, owner)).await,
        ("faces", "GET", 3) => {
            let id = p[2].clone();
            blocking(app, move |a| in_photo(a, me, &id)).await
        }
        ("people", "GET", 2) => {
            let qwant = q.get("questions").and_then(|n| n.parse::<usize>().ok()).unwrap_or(QUESTIONS_PAGE).clamp(QUESTIONS_PAGE, MAX_GROUPS_ASKED);
            let want = q.get("groups").and_then(|n| n.parse::<usize>().ok()).unwrap_or(GROUPS_PAGE).clamp(GROUPS_PAGE, MAX_GROUPS_ASKED);
            // Card 312 S2b: a read only (the faces index has its own lock; who may see what is the
            // kept view, `visible`), so it runs WITHOUT the store lock: Photos opening no longer
            // holds everyone's files up while every picture is checked.
            let a = app.clone();
            super::routes::off(move || list(&a, me, owner, want, qwant)).await
        }
        ("people", "GET", 3) => {
            let id = p[2].clone();
            let lists = q.get("lists").is_none_or(|v| v != "0");
            let once = q.get("copies").is_some_and(|v| v == "1");
            blocking(app, move |a| open(a, me, &id, lists, once)).await
        }
        ("people", "POST", 3) if p[2] == "merge" => blocking(app, move |a| super::people_merge::merge(a, me, &b)).await,
        ("people", "POST", 3) if p[2] == "undo" => blocking(app, move |a| undo_sent(a, me, &b)).await,
        ("people", "POST", 5) if p[3] == "same" && p[4] == "open" => {
            let id = p[2].clone();
            blocking(app, move |a| super::same_faces::open(a, me, &id, &b)).await
        }
        ("people", "POST", 5) if p[2] == "merges" && p[4] == "undo" => {
            let id = p[3].clone();
            blocking(app, move |a| super::people_merge::undo(a, me, &id)).await
        }
        ("people", "GET", 4) if p[3] == "faces" || p[3] == "photos" => {
            let (id, q) = (p[2].clone(), q.clone());
            if p[3] == "faces" {
                blocking(app, move |a| super::people_page::faces_page(a, me, &id, &q)).await
            } else {
                blocking(app, move |a| super::people_page::photos_page(a, me, &id, &q)).await
            }
        }
        ("people", "GET", 4) if p[3] == "alike" => {
            let id = p[2].clone();
            blocking(app, move |a| super::people_merge::alike(a, me, &id)).await
        }
        ("people", "POST", 4) if p[2] == "faces" => {
            let act = p[3].clone();
            blocking(app, move |a| mark_faces(a, me, &act, &b)).await
        }
        ("people", "POST", 4) if p[2] == "marked" => {
            let act = p[3].clone();
            blocking(app, move |a| marked(a, me, &act, &b)).await
        }
        ("people", "POST", 4) => {
            let (id, act) = (p[2].clone(), p[3].clone());
            blocking(app, move |a| change(a, me, &id, &act, &b)).await
        }
        _ => return error(404, "not found"),
    };
    match r {
        Some(Ok(v)) => send_json(&v, 200),
        Some(Err(e)) => e,
        None => error(500, "the server is busy"),
    }
}

pub(super) type Answer = Result<Value, Response<Body>>;

pub(super) fn svc(a: &App) -> Result<std::sync::Arc<super::Photos>, Response<Body>> {
    service(&a.store).ok_or_else(|| error(503, "Photos aren't available on this server."))
}

fn state(a: &App, owner: bool) -> Value {
    let Some(s) = service(&a.store) else { return json!({"on": false, "note": "Photos aren't available on this server."}) };
    let model = s.face_model().to_string();
    let (done, all, nfaces) = s.face_progress(&model);
    let (redone, reall) = s.with_db(|ix| faces::recheck_progress(ix, &model));
    let missing: Vec<Value> = if owner {
        s.missing_models(super::ml::Purpose::Faces)
            .iter()
            .map(|m| json!({"file": m.file, "what": m.what, "licence": m.licence, "url": m.url}))
            .collect()
    } else {
        Vec::new()
    };
    let d = s.ml.dl.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let fetchable = !missing.is_empty() && s.missing_models(super::ml::Purpose::Faces).iter().all(|m| m.get.is_some());
    let mut v = json!({
        "can_download": owner && cfg!(feature = "ml") && (fetchable || d.busy),
        "download": if owner { json!({"busy": d.busy, "file": d.file, "got": d.got, "total": d.total, "error": d.error}) } else { Value::Null },
        "on": s.faces_on(),
        "can_toggle": owner && s.ml.cfg.forced.is_none(),
        "forced": s.ml.cfg.forced.is_some(),
        "note": s.ml.note(),
        "missing": missing,
        "models": if owner { Value::String(s.models_dir().display().to_string()) } else { Value::Null },
        "model": model,
        "progress": {"done": done, "all": all, "faces": nfaces, "recheck": {"done": redone, "all": reall}},
    });
    // The time left for the People page's scan line, from the same rate as the Photos home line (card 194).
    let left = if done < all { all - done } else { reall.saturating_sub(redone) };
    let eta = s.ml.bg.per_minute(super::progress::Kind::Faces).and_then(|r| super::progress::minutes_left(left, r));
    v["progress"]["eta"] = json!(eta.map(super::progress::round_eta));
    v
}

/// [`state`] with the progress counted over the pictures `me` may see (card 245): another
/// account's library never shows in the numbers.
fn state_for(a: &App, me: &Option<auth::User>, owner: bool) -> Value {
    let mut v = state(a, owner);
    if let Some(s) = service(&a.store) {
        let vis = visible(a, &s, me);
        let model = crate::mounts::face_model(&a.store, me.as_ref(), s.face_model());
        scope_progress(&s, &model, &vis, &mut v);
    }
    v
}

/// Replaces `v["progress"]` with the counts over the thumbnails in `vis` only.
fn scope_progress(s: &super::Photos, model: &str, vis: &Vis, v: &mut Value) {
    let thumbs = vis.keys().cloned().collect();
    let Ok((done, all, found, rechecked)) = s.with_db(|ix| faces::progress_in(ix, model, &thumbs)) else { return };
    v["progress"] = json!({"done": done, "all": all, "faces": found, "recheck": {"done": rechecked, "all": done}});
    // The time left, from the same rate as the Photos home line (card 194).
    let left = if done < all { all - done } else { done - rechecked };
    let eta = s.ml.bg.per_minute(super::progress::Kind::Faces).and_then(|r| super::progress::minutes_left(left, r));
    v["progress"]["eta"] = json!(eta.map(super::progress::round_eta));
}

fn toggle(a: &App, owner: bool, b: &Value) -> Answer {
    if !owner {
        return Err(error(403, "Only the server's owner can turn face recognition on or off."));
    }
    let s = svc(a)?;
    if s.ml.cfg.forced.is_some() {
        return Err(error(400, "STARBASE_PHOTOS_FACES decides this on this server."));
    }
    let on = b["on"].as_bool().ok_or_else(|| error(400, "Send {\"on\": true} or false."))?;
    s.with_db(|ix| super::choices::change(ix, &s.meta, None, || faces::set_setting(ix, "faces", if on { "on" } else { "off" })))
        .map_err(|e| error(500, &e))?;
    s.ml.poke();
    Ok(state(a, owner))
}

/// The pictures I may see, by thumbnail key.
pub(super) fn visible(a: &App, s: &super::Photos, me: &Option<auth::User>) -> Vis {
    // Read before the sharing snapshot, so a change (or a watcher report) made meanwhile throws
    // this answer away.
    let counts = super::visible::Visible::counts(a);
    // Card 312 S2b: the kept view (built again the moment a share, account, id or settings file
    // changes), not a fresh build per call: each people request (a Hide of many groups sends one
    // per group) no longer builds the whole view again under the store lock.
    let acc = sharing::Access::cached(&a.store, a.auth, me.as_ref(), false);
    let by_path: HashMap<&str, &str> = acc.file_paths.iter().map(|(id, p)| (p.as_str(), id.as_str())).collect();
    // Each picture's check is remembered per account until something changes who may see what
    // (card 257, vis_cache.rs); the count is read before anything is checked.
    // Card 345 S3/S4: People's pictures are the library, by the one rule (visible.rs).
    let pick: Vec<(String, String)> = s
        .with_db(faces::thumb_paths)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(thumb, path)| Some((thumb, by_path.get(path.as_str())?.to_string())))
        .collect();
    let mut out: Vis = HashMap::new();
    for (thumb, v) in super::visible::Visible::library_kept(a, &acc, s, me, counts, pick) {
        out.entry(thumb).or_default().push(v);
    }
    out
}

pub(super) fn face_json(f: &Face, vis: &Vis) -> Option<Value> {
    let (id, _, _) = vis.get(&f.thumb)?.first()?;
    Some(json!({"face": f.id, "id": id, "v": tag(&f.thumb), "box": f.bx, "suggest": f.suggest.map(|p| Who::Person(p).key()), "grp": f.grp}))
}

/// Each person, group and loose face I may see: its pictures (file ids) and cover face.
pub(super) type Entries = HashMap<Who, (BTreeSet<String>, Option<Value>)>;

pub(super) fn entries(all: &[Face], vis: &Vis) -> Entries {
    let mut groups: Entries = HashMap::new();
    for f in all {
        let (Some(who), Some(pics)) = (Who::of(f), vis.get(&f.thumb)) else { continue };
        let g = groups.entry(who).or_default();
        g.0.extend(pics.iter().map(|p| p.0.clone()));
        if g.1.is_none() {
            g.1 = face_json(f, vis);
        }
    }
    groups
}

/// A card of the list: `{"id", "name", "count", "cover"}` (`name` the caller's, or "").
pub(super) fn card(who: Who, pics: &BTreeSet<String>, cover: Option<Value>, names: &HashMap<i64, String>) -> Value {
    let name = match who {
        Who::Person(p) => names.get(&p).cloned().unwrap_or_default(),
        Who::Group(_) | Who::Loose(_) => String::new(),
    };
    json!({"id": who.key(), "name": name, "count": pics.len(), "cover": cover})
}

/// One "Same person?" question and what orders it.
pub(super) struct Cand {
    /// Pictures the asked-about group covers.
    pub(super) count: usize,
    /// How alike the group and the person are (-1 when unknown).
    pub(super) sim: f32,
    pub(super) face: i64,
    pub(super) q: Value,
}

/// Biggest group first, then the closest match, then the lowest face id, so the order (and the
/// pages) stay the same between asks.
pub(super) fn order_questions(c: &mut [Cand]) {
    c.sort_by(|x, y| y.count.cmp(&x.count).then_with(|| y.sim.total_cmp(&x.sim)).then_with(|| x.face.cmp(&y.face)));
}

fn list(a: &App, me: Option<auth::User>, owner: bool, want: usize, qwant: usize) -> Answer {
    let s = svc(a)?;
    let vis = visible(a, &s, &me);
    let model = crate::mounts::face_model(&a.store, me.as_ref(), s.face_model());
    let (all, names) = s
        .with_db(|ix| Ok::<_, rusqlite::Error>((faces::faces(ix, &model)?, faces::people(ix, user(&me))?)))
        .map_err(|_| error(500, "couldn't read the faces"))?;
    let mut groups = entries(&all, &vis);
    super::people_page::apply_covers(&s, &me, &all, &vis, &mut groups);
    // "Same person?": one per group (or loose face) and person, while the person shows. Biggest
    // group first, the closest match first among equals (see [`order_questions`]).
    let means = s.with_db(|ix| faces::means(ix, &model, &|t: &str| vis.contains_key(t))).map_err(|_| error(500, "couldn't read the faces"))?;
    let mut in_group: HashMap<i64, Vec<&Face>> = HashMap::new();
    for f in all.iter().filter(|f| f.person.is_none()) {
        if let Some(g) = f.grp {
            in_group.entry(g).or_default().push(f);
        }
    }
    // A face somebody said is not the person is no part of the question about them (card 650).
    let nots: HashSet<(i64, i64)> = s.with_db(faces::not_pairs).map_err(|_| error(500, "couldn't read the faces"))?;
    let mut cands = Vec::new();
    let mut asked = std::collections::HashSet::new();
    for f in &all {
        let (None, Some(p)) = (f.person, f.suggest) else { continue };
        let Some(Some(b)) = groups.get(&Who::Person(p)).map(|g| g.1.clone()) else { continue };
        let Some(a) = face_json(f, &vis) else { continue };
        if asked.insert((f.grp.unwrap_or(-f.id), p)) {
            // How many pictures the asked-about group (or loose face) is in: "14 pictures".
            let who = Who::of(f);
            let count = who.and_then(|w| groups.get(&w)).map_or(1, |g| g.0.len());
            let sim = match (who.and_then(|w| means.get(&w)), means.get(&Who::Person(p))) {
                (Some(x), Some(y)) => faces::similarity(x, y),
                _ => -1.0,
            };
            // Up to three faces of the group: the asked one, then others of it.
            let rest: Vec<Value> = f
                .grp
                .and_then(|g| in_group.get(&g))
                .into_iter()
                .flatten()
                .filter(|o| o.id != f.id && !nots.contains(&(o.id, p)))
                .filter_map(|o| face_json(o, &vis))
                .collect();
            let n = 1 + rest.len();
            let more: Vec<Value> = rest.into_iter().take(GROUP_FACES - 1).collect();
            let q = json!({"face": f.id, "person": Who::Person(p).key(), "name": names.get(&p).cloned().unwrap_or_default(), "count": count, "faces": n, "a": a, "more": more, "b": b});
            cands.push(Cand { count, sim, face: f.id, q });
        }
    }
    let questions_total = cands.len();
    order_questions(&mut cands);
    cands.truncate(qwant);
    let questions: Vec<Value> = cands.into_iter().map(|c| c.q).collect();
    let mut named = Vec::new();
    let mut unnamed = Vec::new();
    for (who, (pics, cover)) in groups {
        let c = card(who, &pics, cover, &names);
        if c["name"] == "" { unnamed.push(c) } else { named.push(c) }
    }
    named.sort_by_key(|c| c["name"].as_str().unwrap_or("").to_lowercase());
    // Biggest first; ties by id so the order (and so the pages) stay the same between asks.
    unnamed.sort_by_key(|c| (std::cmp::Reverse(c["count"].as_u64().unwrap_or(0)), c["id"].as_str().unwrap_or("").to_string()));
    let groups_total = unnamed.len();
    unnamed.truncate(want);
    let mut v_marks = Vec::new();
    let marks = s.with_db(|ix| faces::marked(ix, &model)).map_err(|_| error(500, "couldn't read the faces"))?;
    for (key, st) in [("ignored", faces::IGNORED), ("notfaces", faces::NOT_FACE)] {
        let list: Vec<Value> = marks.iter().filter(|f| f.state == st).filter_map(|f| face_json(f, &vis)).collect();
        v_marks.push((key, list));
    }
    let mut v = state(a, owner);
    scope_progress(&s, &model, &vis, &mut v);
    for (key, mut list) in v_marks {
        v[format!("{key}_count")] = json!(list.len());
        list.truncate(MAX_MARKED);
        v[key] = Value::Array(list);
    }
    v["people"] = Value::Array(named);
    v["groups"] = Value::Array(unnamed);
    v["groups_total"] = json!(groups_total);
    v["questions"] = Value::Array(questions);
    v["questions_total"] = json!(questions_total);
    // Card 332 S6c: choices from the decisions file still being put back (one notice line).
    v["restoring"] = json!(s.with_db(super::decisions_ix::restoring));
    Ok(v)
}

/// The faces in picture `id` (the viewer's Info panel): named people once each (by name), and
/// how many faces are unnamed. 404 when the caller may not see the picture.
fn in_photo(a: &App, me: Option<auth::User>, id: &str) -> Answer {
    let on = svc(a)?.faces_on();
    Ok(looked_at(a, me, id)?.unwrap_or_else(|| json!({"on": on, "people": [], "unnamed": 0})))
}

/// [`in_photo`], or `None` when my People doesn't have the picture, so that nobody could be named in it.
pub(super) fn looked_at(a: &App, me: Option<auth::User>, id: &str) -> Result<Option<Value>, Response<Body>> {
    let s = svc(a)?;
    let acc = sharing::Access::new(&a.store, a.auth, me.as_ref());
    let Some(v) = seen(a, &acc, id) else { return Err(error(404, "No such picture.")) };
    let model = crate::mounts::face_model(&a.store, me.as_ref(), s.face_model());
    let (paths, all, names) = s
        .with_db(|ix| Ok::<_, rusqlite::Error>((faces::thumb_paths(ix)?, faces::faces(ix, &model)?, faces::people(ix, user(&me))?)))
        .map_err(|_| error(500, "couldn't read the faces"))?;
    let thumbs: BTreeSet<String> = paths.into_iter().filter(|(_, p)| *p == v.1).map(|(t, _)| t).collect();
    // Card 331 B13: only what People itself shows (not a share-only picture, not one outside the
    // Photos folders): the same `visible()` rule, so the Info panel never lists a face People hides.
    let shown = visible(a, &s, &me);
    let vis: Vis =
        thumbs.iter().filter(|t| shown.get(*t).is_some_and(|x| x.iter().any(|e| e.0 == v.0))).map(|t| (t.clone(), vec![v.clone()])).collect();
    if vis.is_empty() {
        return Ok(None);
    }
    let mut people: Vec<Value> = Vec::new();
    let mut unnamed = 0;
    let mut done = BTreeSet::new();
    for f in all.iter().filter(|f| vis.contains_key(&f.thumb)) {
        let named = f.person.and_then(|p| names.get(&p).map(|n| (p, n)));
        match (named, face_json(f, &vis)) {
            (Some((p, n)), Some(mut j)) => {
                if done.insert(p) {
                    j["pic"] = j["id"].take();
                    j["id"] = Value::String(Who::Person(p).key());
                    j["name"] = Value::String(n.clone());
                    people.push(j);
                }
            }
            _ => unnamed += 1,
        }
    }
    people.sort_by_key(|c| c["name"].as_str().unwrap_or("").to_lowercase());
    Ok(Some(json!({"on": s.faces_on(), "people": people, "unnamed": unnamed})))
}

/// The faces of `who` I may see (and all of them), or 404.
pub(super) fn faces_of(a: &App, s: &super::Photos, me: &Option<auth::User>, who: Who) -> Result<(Vec<Face>, Vis), Response<Body>> {
    let vis = visible(a, s, me);
    let mine = faces_in(a, s, me, &vis, who)?;
    Ok((mine, vis))
}

/// [`faces_of`] with `vis` worked out already: one query for `who`'s faces (card 257), not all.
pub(super) fn faces_in(a: &App, s: &super::Photos, me: &Option<auth::User>, vis: &Vis, who: Who) -> Result<Vec<Face>, Response<Body>> {
    let model = crate::mounts::face_model(&a.store, me.as_ref(), s.face_model());
    let all = s.with_db(|ix| faces::faces_of(ix, &model, who)).map_err(|_| error(500, "couldn't read the faces"))?;
    // Only faces shown in a picture I may see, so a page is never short of what totals count.
    let mine: Vec<Face> = all.into_iter().filter(|f| vis.get(&f.thumb).is_some_and(|v| !v.is_empty())).collect();
    if mine.is_empty() {
        return Err(error(404, "No such person or group."));
    }
    Ok(mine)
}

pub(super) fn who_of(id: &str) -> Result<Who, Response<Body>> {
    Who::parse(id).ok_or_else(|| error(404, "No such person or group."))
}

fn open(a: &App, me: Option<auth::User>, id: &str, lists: bool, once: bool) -> Answer {
    let s = svc(a)?;
    let who = who_of(id)?;
    let (mine, vis) = faces_of(a, &s, &me, who)?;
    let name = match who {
        Who::Person(p) => s.with_db(|ix| faces::people(ix, user(&me))).ok().and_then(|n| n.get(&p).cloned()).unwrap_or_default(),
        Who::Group(_) | Who::Loose(_) => String::new(),
    };
    let model = crate::mounts::face_model(&a.store, me.as_ref(), s.face_model());
    let (version, sure) = super::people_page::sure_of(&s, &model, who, &mine).map_err(|_| error(500, "couldn't read the faces"))?;
    let (tiles, version) = super::people_page::tiles_of(&s, &model, &me, who, &mine, version, once)?;
    let to_check = tiles.iter().filter(|t| super::people_page::sure_of_tile(t, &mine, &sure) < super::people_page::SURE_LINE).count();
    let rows = super::people_page::pictures(&s, &mine, &vis);
    let mut out = json!({
        "id": who.key(), "name": name, "waiting": 0,
        "faces_total": tiles.len(), "photos_total": rows.len(), "to_check": to_check,
        "sure_line": super::people_page::SURE_LINE, "version": version,
        "cover": super::people_page::cover(&s, &me, who, &mine, &vis),
    });
    if lists {
        // The old whole answer, until the app pages with `people/ID/faces` and `/photos`.
        out["faces"] = mine.iter().filter_map(|f| face_json(f, &vis)).collect();
        out["photos"] = json!(super::people_page::listed(a, &me, &rows));
    }
    Ok(out)
}

/// Face ids in `b` (`"faces"` or `"face"`). More than `max` at once is refused: the app sends
/// them in chunks.
fn face_ids(b: &Value, max: usize) -> Result<Vec<i64>, Response<Body>> {
    match b["faces"].as_array() {
        Some(a) if a.len() > max => Err(error(400, &format!("At most {max} faces at a time."))),
        Some(a) => {
            let mut seen = HashSet::new();
            Ok(a.iter().filter_map(Value::as_i64).filter(|id| seen.insert(*id)).collect())
        }
        None => Ok(b["face"].as_i64().into_iter().collect()),
    }
}

/// The page's own name for this action (`"send"`, people_record.rs), or "".
fn send_name(b: &Value) -> Result<String, Response<Body>> {
    match b["send"].as_str() {
        Some(s) if !good_name(s) => Err(error(400, "\"send\" is 1 to 64 letters and digits.")),
        s => Ok(s.unwrap_or_default().to_string()),
    }
}

fn good_name(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// The answer to an action that was undone before it arrived.
fn undone_before(undone: bool) -> Result<(), Response<Body>> {
    if undone { Err(error(409, "That was undone already.")) } else { Ok(()) }
}

/// `POST people/undo {"sends": [..]}`: undoes what this account's page did under those names (the
/// parts of one press). `{"back", "left", "yes", "early"}`: faces put back, faces left alone because they
/// changed since (`"yes"` of them a Yes that stays), and parts that hadn't arrived (they won't be done when they do).
fn undo_sent(a: &App, me: Option<auth::User>, b: &Value) -> Answer {
    let s = svc(a)?;
    let sends: Vec<String> = b["sends"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    if sends.is_empty() || sends.len() > MAX_SENDS || !sends.iter().all(|s| good_name(s)) {
        return Err(error(400, "Undo what? (\"sends\")"));
    }
    let r = s.with_db(|ix| people_record::undo_sent(ix, user(&me), &sends)).map_err(|_| error(500, "couldn't save"))?;
    s.ml.dirty.store(true, std::sync::atomic::Ordering::Relaxed);
    s.ml.poke();
    Ok(json!({"back": r.back, "left": r.left, "yes": r.yes, "early": r.early}))
}

/// `POST people/faces/ignore|notface {"faces"}`: marks faces by id, wherever they are now (a
/// group page's faces after one of them left: its group may already be gone). Each face must be
/// shown in People and in a picture I may see.
fn mark_faces(a: &App, me: Option<auth::User>, act: &str, b: &Value) -> Answer {
    let s = svc(a)?;
    let st = match act {
        "ignore" => faces::IGNORED,
        "notface" => faces::NOT_FACE,
        _ => return Err(error(404, "not found")),
    };
    let ids = face_ids(b, MAX_MARK)?;
    if ids.is_empty() {
        return Err(error(400, "Which face?"));
    }
    let send = send_name(b)?;
    let vis = visible(a, &s, &me);
    let model = crate::mounts::face_model(&a.store, me.as_ref(), s.face_model());
    let r = s
        .with_db(|ix| {
            let tx = ix.conn().unchecked_transaction()?;
            // Shown in a picture I may see: marked. Already marked so (a call sent again): skipped.
            let shown: HashSet<i64> = faces::faces(ix, &model)?.into_iter().filter(|f| vis.contains_key(&f.thumb)).map(|f| f.id).collect();
            let done: HashSet<i64> =
                faces::marked(ix, &model)?.into_iter().filter(|f| f.state == st && vis.contains_key(&f.thumb)).map(|f| f.id).collect();
            if !ids.iter().all(|id| shown.contains(id) || done.contains(id)) {
                return Ok(None);
            }
            let by = Action { user: user(&me), person: 0, act, send: &send, whole: false };
            let r = people_record::recorded(ix, &by, &ids, |_, ids| faces::mark(ix, ids, st))?;
            tx.commit()?;
            Ok::<_, rusqlite::Error>(Some(r))
        })
        .map_err(|_| error(500, "couldn't save"))?
        .ok_or_else(|| error(404, "That face isn't in People."))?;
    s.ml.dirty.store(true, std::sync::atomic::Ordering::Relaxed);
    s.ml.poke();
    undone_before(r.undone)?;
    Ok(json!({"changed": r.faces.len(), "left": r.theirs, "theirs": r.theirs, "record": r.record}))
}

/// The "Ignored" and "Not faces" lists: undo, group again, or give to a person. Every face must
/// be on the list and in a picture I may see.
fn marked(a: &App, me: Option<auth::User>, act: &str, b: &Value) -> Answer {
    let s = svc(a)?;
    let want = match act {
        "unignore" | "regroup" => faces::IGNORED,
        "isface" => faces::NOT_FACE,
        "assign" => 0,
        _ => return Err(error(404, "not found")),
    };
    let ids = face_ids(b, MAX_REMOVE)?;
    if ids.is_empty() {
        return Err(error(400, "Which face?"));
    }
    let vis = visible(a, &s, &me);
    let model = crate::mounts::face_model(&a.store, me.as_ref(), s.face_model());
    let marks = s.with_db(|ix| faces::marked(ix, &model)).map_err(|_| error(500, "couldn't read the faces"))?;
    let ok = |id: &i64| marks.iter().any(|f| f.id == *id && (want == 0 || f.state == want) && vis.contains_key(&f.thumb));
    if !ids.iter().all(ok) {
        return Err(error(404, "That face isn't on this list."));
    }
    let db_err = |_| error(500, "couldn't save");
    let out = match act {
        "assign" => {
            let into = who_of(b["into"].as_str().unwrap_or(""))?;
            faces_of(a, &s, &me, into)?;
            let p = s
                .with_db(|ix| {
                    let p = match into {
                        Who::Person(p) => p,
                        Who::Group(_) | Who::Loose(_) => faces::name(ix, into, "", "")?,
                    };
                    faces::assign(ix, &ids, p).map(|_| p)
                })
                .map_err(db_err)?;
            json!({"id": Who::Person(p).key()})
        }
        _ => {
            let n = s.with_db(|ix| faces::unmark(ix, &ids, want, act == "regroup")).map_err(db_err)?;
            json!({"changed": n})
        }
    };
    s.ml.dirty.store(true, std::sync::atomic::Ordering::Relaxed);
    s.ml.poke();
    Ok(out)
}

fn change(a: &App, me: Option<auth::User>, id: &str, act: &str, b: &Value) -> Answer {
    let s = svc(a)?;
    let who = who_of(id)?;
    // Remove, Hide and Not a face may be sent again (a lost reply, chunks): the person may have
    // no faces left by then, and that is not an error.
    let (mine, vis) = match faces_of(a, &s, &me, who) {
        // Only "no such person" (404) is expected on a resend; a read failure (500) is passed on.
        Err(r) if r.status() == 404 && matches!(act, "remove" | "ignore" | "notface" | "take" | "confirm" | "unconfirm") => (Vec::new(), Vis::new()),
        r => r?,
    };
    let db_err = |_| error(500, "couldn't save");
    let send = send_name(b)?;
    let out = match act {
        "name" => {
            let n = b["name"].as_str().unwrap_or("").trim().to_string();
            if n.is_empty() || n.chars().count() > MAX_NAME || n.chars().any(char::is_control) {
                return Err(error(400, "A name is 1 to 80 characters."));
            }
            let p = s.with_db(|ix| faces::name(ix, who, user(&me), &n)).map_err(db_err)?;
            json!({"id": Who::Person(p).key()})
        }
        "merge" => {
            let into = who_of(b["into"].as_str().unwrap_or(""))?;
            if into == who {
                return Err(error(400, "That's the same group."));
            }
            faces_of(a, &s, &me, into)?;
            let Some(m) = s.with_db(|ix| faces::merge_told(ix, user(&me), &[who], into)).map_err(db_err)? else {
                return Err(error(409, super::people_merge::TWO));
            };
            json!({"id": Who::Person(m.person).key(), "merge": m.record, "left": m.apart, "theirs": m.apart})
        }
        "ignore" | "notface" => {
            // No faces named: the whole person or group (the faces I may see) in one go, so it
            // stays one hidden group. Named faces: only those still here (checked under the same
            // lock as the change), so a chunk sent again changes nothing and is not refused.
            let named = face_ids(b, MAX_REMOVE)?;
            let mine: HashSet<i64> = mine.iter().map(|f| f.id).collect();
            let st = if act == "ignore" { faces::IGNORED } else { faces::NOT_FACE };
            let from = if let Who::Person(p) = who { p } else { 0 };
            let (r, left) = s
                .with_db(|ix| {
                    let tx = ix.conn().unchecked_transaction()?;
                    let here: HashSet<i64> = faces::ids_of(ix.conn(), who)?.into_iter().collect();
                    let list: Vec<i64> = if named.is_empty() {
                        here.iter().filter(|id| mine.contains(id)).copied().collect()
                    } else {
                        named.iter().filter(|id| mine.contains(id) && here.contains(id)).copied().collect()
                    };
                    let by = Action { user: user(&me), person: from, act, send: &send, whole: named.is_empty() };
                    let r = people_record::recorded(ix, &by, &list, |_, list| faces::mark(ix, list, st))?;
                    tx.commit()?;
                    Ok::<_, rusqlite::Error>((r, named.len().saturating_sub(list.len())))
                })
                .map_err(db_err)?;
            undone_before(r.undone)?;
            let left = match (named.is_empty(), r.record) {
                (true, _) => r.theirs,
                (_, Some(_)) => named.len().saturating_sub(r.faces.len()),
                _ => left + r.theirs,
            };
            json!({"id": who.key(), "changed": r.faces.len(), "left": left, "theirs": r.theirs, "record": r.record})
        }
        "remove" => {
            use super::people_page::MoveTo;
            let mut list = face_ids(b, MAX_REMOVE)?;
            // Card 240: "Sam isn't in these…" on selected pictures: this person's faces in them.
            if let Some(pics) = b["photos"].as_array() {
                if pics.len() > MAX_REMOVE {
                    return Err(error(400, &format!("At most {MAX_REMOVE} pictures at a time.")));
                }
                let pics: HashSet<&str> = pics.iter().filter_map(Value::as_str).collect();
                // Page picture ids are Drive file ids (people_page::pictures), reached through `vis`.
                list.extend(
                    mine.iter().filter(|f| vis.get(&f.thumb).into_iter().flatten().any(|(fid, _, _)| pics.contains(fid.as_str()))).map(|f| f.id),
                );
            }
            // Sent again after a lost answer: its faces have left the pictures, so there is nothing to
            // find any more, but what it did is on record.
            if let Some((record, undone, k)) = s.with_db(|ix| people_record::sent(ix.conn(), user(&me), &send)).map_err(db_err)? {
                undone_before(undone)?;
                let ids: Vec<i64> = k.fix.iter().flat_map(|f| &f.faces).map(|f| f.id).collect();
                let to = k.fix.iter().flat_map(|f| &f.faces).find_map(|f| f.now.person);
                // Counted again from the faces asked about that are still here.
                let from = if let Who::Person(p) = who { p } else { 0 };
                let rest: HashSet<i64> = mine.iter().map(|f| f.id).filter(|i| list.contains(i) && !ids.contains(i)).collect();
                let rest: Vec<i64> = rest.into_iter().collect();
                let theirs = s.with_db(|ix| super::others::theirs(ix.conn(), user(&me), from, true, &rest)).map_err(db_err)?.len();
                let left = face_ids(b, MAX_REMOVE)?.len().saturating_sub(ids.len()).max(theirs);
                return Ok(json!({"id": who.key(), "changed": ids.len(), "faces": ids, "left": left, "theirs": theirs, "record": record,
                                 "moved_to": to.map(|p| Who::Person(p).key())}));
            }
            if list.is_empty() {
                return Err(error(400, "Which face?"));
            }
            // Optional "Who are they?": an existing person, or one by name (this account's
            // person with exactly that name, else a new one, so chunks and resends land together).
            let to = match (b["move_to_person"].as_str(), b["move_to_name"].as_str()) {
                (Some(k), _) => {
                    let t = who_of(k)?;
                    let Who::Person(p) = t else { return Err(error(400, "Choose a named person.")) };
                    if t == who {
                        return Err(error(400, "That's the same person."));
                    }
                    faces_of(a, &s, &me, t)?;
                    Some(MoveTo::Person(p))
                }
                (None, Some(n)) => {
                    let n = n.trim().to_string();
                    if n.is_empty() || n.chars().count() > MAX_NAME || n.chars().any(char::is_control) {
                        return Err(error(400, "A name is 1 to 80 characters."));
                    }
                    Some(MoveTo::Name(n))
                }
                (None, None) => None,
            };
            let mine: HashSet<i64> = mine.iter().map(|f| f.id).collect();
            let asked = list.len();
            let list: Vec<i64> = list.into_iter().filter(|id| mine.contains(id)).collect();
            let (r, left) = s.with_db(|ix| super::people_page::remove_and_move(ix, who, &list, to.as_ref(), user(&me), &send)).map_err(db_err)?;
            undone_before(r.undone)?;
            let left = if r.record.is_some() { asked.saturating_sub(r.faces.len()) } else { left + asked - list.len() };
            json!({"id": who.key(), "changed": r.faces.len(), "faces": r.faces, "left": left, "theirs": r.theirs, "record": r.record,
                   "moved_to": r.to.map(|p| Who::Person(p).key())})
        }
        // Undo is by record now (card 666). A page opened before that sent the faces themselves here,
        // whatever had become of them.
        "take" | "unconfirm" => return Err(error(409, "Reload this page to undo that.")),
        "confirm" => {
            // Card 255: "Yes, this is Sam": faces of this person I may see.
            let Who::Person(p) = who else { return Err(error(400, "Choose a person.")) };
            if b["all"].as_bool() == Some(true) {
                // Card 651: "Confirm all" is gone, as it confirmed faces nobody had looked at. An old open page may still ask.
                return Err(error(400, "Reload this page to confirm faces."));
            }
            let mut list = face_ids(b, MAX_REMOVE)?;
            if list.is_empty() {
                return Err(error(400, "Which face?"));
            }
            // A face that left this person meanwhile is not confirmed, and doesn't stop the others.
            let asked = list.len();
            let mine: HashSet<i64> = mine.iter().map(|f| f.id).collect();
            list.retain(|id| mine.contains(id));
            let (r, here) = s
                .with_db(|ix| {
                    let by = Action { user: user(&me), person: p, act, send: &send, whole: false };
                    let r = people_record::recorded(ix, &by, &list, |_, list| faces::confirm(ix, p, list))?;
                    let here: HashSet<i64> = faces::ids_of(ix.conn(), who)?.into_iter().collect();
                    Ok::<_, rusqlite::Error>((r, list.iter().filter(|id| here.contains(id)).count()))
                })
                .map_err(db_err)?;
            undone_before(r.undone)?;
            if here == 0 && r.record.is_none() {
                return Err(error(404, "That face isn't here."));
            }
            json!({"id": who.key(), "changed": r.faces.len(), "faces": r.faces, "left": asked - here, "record": r.record})
        }
        "cover" => {
            let vis = visible(a, &s, &me);
            return super::people_page::set_cover(&s, &me, who, &mine, &vis, b);
        }
        "same" => {
            let Who::Person(p) = who else { return Err(error(404, "No such person.")) };
            let model = crate::mounts::face_model(&a.store, me.as_ref(), s.face_model());
            super::same_faces::answer(&s, &model, &me, &vis, p, b)?
        }
        _ => return Err(error(404, "not found")),
    };
    s.ml.dirty.store(true, std::sync::atomic::Ordering::Relaxed);
    s.ml.poke();
    Ok(out)
}

/// The side of a face picture: People shows faces up to 128 px, so twice that for HiDPI screens.
pub const FACE_PX: u32 = 256;

/// `GET /api/photos/people/face/FACE/FILE`: anyone who may see picture FILE gets its face FACE.
pub async fn face_image(app: &Shared, me: Option<auth::User>, face: &str, id: String, v: Option<&str>) -> Response<Body> {
    use axum::http::header;
    if app.auth && me.is_none() {
        return error(401, "Sign in first.");
    }
    let Ok(face) = face.parse::<i64>() else { return error(404, "No such face.") };
    // Only the access check and the face's row are read under the store lock; the crop (decode
    // the 1024 thumbnail, cut, encode: tens of ms) runs off it (card 208: done under the lock,
    // every face picture of the People page queued behind every other request, one at a time).
    let found = blocking(app, move |a| -> Result<(std::sync::Arc<super::Photos>, faces::Face, String), Response<Body>> {
        let s = svc(a)?;
        let acc = sharing::Access::with_locked(&a.store, a.auth, me.as_ref());
        if acc.file_role(&id) < sharing::Role::View {
            return Err(error(403, "You don't have access to that."));
        }
        let path = acc.file_paths.get(&id).cloned().ok_or_else(|| error(404, "no such file"))?;
        if !acc.photo_allowed(&a.store, &path) {
            return Err(error(404, "No such picture."));
        }
        let key =
            s.row(&path).filter(|_| s.covers(&path)).and_then(|r| r.thumb_key().map(str::to_string)).ok_or_else(|| error(404, "no such file"))?;
        let model = crate::mounts::face_model(&a.store, me.as_ref(), s.face_model());
        let f = s
            .with_db(|ix| faces::face_in_model(ix, face, &model))
            .ok()
            .flatten()
            .filter(|f| f.thumb == key)
            .ok_or_else(|| error(404, "No such face."))?;
        Ok((s, f, tag(&key).to_string()))
    })
    .await
    .unwrap_or_else(|| Err(error(500, "the server is busy")));
    let (s, f, vtag) = match found {
        Ok(g) => g,
        Err(r) => return r,
    };
    let got = super::routes::off(move || s.face_file(&f, FACE_PX).ok_or_else(|| error(404, "No thumbnail yet.")))
        .await
        .unwrap_or_else(|| Err(error(500, "the server is busy")))
        .map(|b| (b, vtag));
    let (bytes, vtag) = match got {
        Ok(g) => g,
        Err(r) => return r,
    };
    let cache = if v == Some(vtag.as_str()) { "private, max-age=31536000, immutable" } else { "private, no-cache" };
    Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, "image/jpeg")
        .header(header::ETAG, format!("\"{vtag}-face{face}\""))
        .header(header::CACHE_CONTROL, cache)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CONTENT_SECURITY_POLICY, crate::preview::SANDBOX)
        .body(Body::from(bytes))
        .unwrap_or_else(|_| error(500, "server error"))
}
