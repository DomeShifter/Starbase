//! People merges over HTTP (docs/photos-api.md, "People"): any entries into one, undo of the
//! caller's latest merge, and the entries most like one (the merge picker's order). The store
//! side (records, savepoints) is in faces.rs.
//!
//! - `POST /api/photos/people/merge` `{"ids": [ID, ..], "into": ID}`: every entry of `ids`
//!   (people `p..`, groups `g..`, loose faces `f..`) into `into`, as ONE merge, all or nothing.
//!   When `into` is a group and one of `ids` is a person, the person is kept (the named one
//!   wins). Every entry must be one the caller may see. Answers `{"person", "merge",
//!   "pictures", "left", "theirs"}`: the person kept, the merge record (for undo), its picture count
//!   and (both numbers) how many entries stayed apart because another account calls them something
//!   else than the kept person; 409 when that leaves nothing to join.
//!   `/ID/merge {"into"}` and a "Same person?" yes go the same way and are undone the same way.
//! - `POST /api/photos/people/merges/ID/undo`: undoes merge ID when it is the caller's latest
//!   one not undone. 404 for another account's (or none), 409 "Can't undo: …" when there is a
//!   newer one, it was undone already, or none of its faces are still with the person
//!   (moved by hand since). Answers `{"person", "back", "left"}`: faces put back, and faces left
//!   alone because they changed since. The records of `remove`, `ignore`, `notface` and `confirm`
//!   are undone here too (people_record.rs), in any order.
//! - `GET /api/photos/people/ID/alike`: every other person, group and loose face the caller
//!   may see, most alike first (cosine of the mean face embeddings, at most
//!   [`faces::MAX_GROUP`] faces each), at most [`MAX_ALIKE`]: `[{"id", "name", "count",
//!   "cover", "sim"}]`.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::faces::{self, Undo, Who};
use super::people::{Answer, card, entries, faces_in, faces_of, svc, user, visible, who_of};
use crate::{App, auth, error};

/// Nothing was joined (others.rs). It names nobody and no name.
pub(super) const TWO: &str = "Someone else has named these as two people.";

/// The most entries merged in one go.
const MAX_MERGE: usize = 500;
/// The most entries `alike` lists.
pub const MAX_ALIKE: usize = 2000;

fn poke(s: &super::Photos) {
    s.ml.dirty.store(true, std::sync::atomic::Ordering::Relaxed);
    s.ml.poke();
}

pub fn merge(a: &App, me: Option<auth::User>, b: &Value) -> Answer {
    let s = svc(a)?;
    let into = who_of(b["into"].as_str().unwrap_or(""))?;
    let Some(ids) = b["ids"].as_array() else { return Err(error(400, "Which ones? (\"ids\")")) };
    if ids.len() > MAX_MERGE {
        return Err(error(400, "Too many at once (500 at most)."));
    }
    let mut froms = Vec::new();
    for id in ids {
        let w = who_of(id.as_str().unwrap_or(""))?;
        if w != into && !froms.contains(&w) {
            froms.push(w);
        }
    }
    if froms.is_empty() {
        return Err(error(400, "Pick at least one other person or group."));
    }
    // Only entries the caller may see (404 like opening them): who may see what is worked out
    // once for all of them (card 257), and a merge never changes it.
    let vis = visible(a, &s, &me);
    for w in froms.iter().chain([&into]) {
        faces_in(a, &s, &me, &vis, *w)?;
    }
    let m = s.with_db(|ix| faces::merge_told(ix, user(&me), &froms, into)).map_err(|_| error(500, "couldn't save"))?;
    let Some(faces::Merged { person: p, record, apart }) = m else { return Err(error(409, TWO)) };
    poke(&s);
    let mine = faces_in(a, &s, &me, &vis, Who::Person(p))?;
    let pics: HashSet<&String> = mine.iter().filter_map(|f| vis.get(&f.thumb)).flatten().map(|v| &v.0).collect();
    Ok(json!({"person": Who::Person(p).key(), "merge": record, "pictures": pics.len(), "left": apart, "theirs": apart}))
}

pub fn undo(a: &App, me: Option<auth::User>, id: &str) -> Answer {
    let s = svc(a)?;
    let id: i64 = id.parse().map_err(|_| error(404, "No such merge."))?;
    let r = s.with_db(|ix| faces::undo_told(ix, user(&me), id)).map_err(|_| error(500, "couldn't save"))?;
    let (r, n) = r;
    let p = match r {
        Undo::Done(p) => p,
        Undo::Gone => return Err(error(404, "No such merge.")),
        Undo::Undone => return Err(error(409, "Can't undo: it was undone already.")),
        Undo::Newer => return Err(error(409, "Can't undo: you merged something else since.")),
        Undo::Changed => return Err(error(409, "Can't undo: changed since.")),
    };
    poke(&s);
    Ok(json!({"person": Who::Person(p).key(), "back": n.back, "left": n.left}))
}

pub fn alike(a: &App, me: Option<auth::User>, id: &str) -> Answer {
    let s = svc(a)?;
    let who = who_of(id)?;
    let (_, vis) = faces_of(a, &s, &me, who)?;
    let model = crate::mounts::face_model(&a.store, me.as_ref(), s.face_model());
    let seen = |t: &str| vis.contains_key(t);
    let (all, names, means) = s
        .with_db(|ix| Ok::<_, rusqlite::Error>((faces::faces(ix, &model)?, faces::people(ix, user(&me))?, faces::means(ix, &model, &seen)?)))
        .map_err(|_| error(500, "couldn't read the faces"))?;
    let Some(mine) = means.get(&who) else { return Ok(json!([])) };
    let mut out: Vec<(f32, Value)> = entries(&all, &vis)
        .into_iter()
        .filter(|(w, _)| *w != who)
        .map(|(w, (pics, cover))| {
            let sim = means.get(&w).map_or(-1.0, |e| faces::similarity(mine, e));
            let mut c = card(w, &pics, cover, &names);
            c["sim"] = json!((sim * 1000.0).round() / 1000.0);
            (sim, c)
        })
        .collect();
    // Most alike first; ties by id so the order stays put.
    out.sort_by(|x, y| y.0.total_cmp(&x.0).then_with(|| x.1["id"].as_str().cmp(&y.1["id"].as_str())));
    out.truncate(MAX_ALIKE);
    Ok(Value::Array(out.into_iter().map(|(_, c)| c).collect()))
}
