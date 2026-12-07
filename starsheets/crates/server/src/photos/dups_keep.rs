//! Duplicates > Exact copies: which copy to keep, "Keep all" and "Clear many" (card 302, part B).
//!
//! - Keep rule (James, 7 Dec): the copy with the most details (date, place, camera, the sidecar's
//!   included: the index reads it), then the oldest file, then one not in an upload inbox (a
//!   folder named "Inbox" or "... Inbox"), then folder A-Z. The best copy's reason line says why.
//! - `POST /api/photos/duplicates/keepall` / `unkeepall` `{key, ids}`: hides (or shows again) a
//!   group kept on purpose, per person, in the Look-alikes "Not duplicates" store as rows
//!   (`x:<group key>`, file id). A group stays hidden only while every copy in it is marked, so a
//!   new copy brings it back.
//! - `POST /api/photos/duplicates/keepmany` `{groups: [{keep, others, files: {id: [size,
//!   modified]}}]}` (at most 100): Keep in each group (details added, others to the Bin, never
//!   deleted, the kept copy never binned). A group whose files changed since the list was loaded
//!   is refused with a message and left alone. `undomany` `{groups: [{keep, etag, binned}]}`
//!   puts every one back.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use axum::{body::Body, http::Response};
use rusqlite::params;
use serde_json::{Value, json};

use super::index::{Index, Row, Side};
use super::service;
use crate::{App, Shared, auth, blocking, error, send_json};

/// At most this many groups in one Clear many (one page of the list).
pub const MAX_GROUPS: usize = 100;

/// What the Exact copies keep rule looks at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExactRank {
    pub taken: bool,
    pub place: bool,
    pub camera: bool,
    pub mtime_ns: i64,
    pub folder: String,
    pub name: String,
}

impl ExactRank {
    pub fn of(r: &Row) -> ExactRank {
        ExactRank {
            taken: r.meta.taken.is_some(),
            place: r.meta.lat.is_some() && r.meta.lon.is_some(),
            camera: r.meta.make.is_some() || r.meta.model.is_some(),
            mtime_ns: r.mtime_ns,
            folder: r.folder.clone(),
            name: r.name.clone(),
        }
    }
    fn details(&self) -> u8 {
        u8::from(self.taken) + u8::from(self.place) + u8::from(self.camera)
    }
}

/// A folder people upload into (a phone's "Inbox", "Camera Inbox"): its copy is the one to bin.
pub fn is_inbox(folder: &str) -> bool {
    let last = folder.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_lowercase();
    last == "inbox" || last.ends_with(" inbox")
}

/// `Less` when `a` is the better copy to keep (sorts best first).
pub fn exact_order(a: &ExactRank, b: &ExactRank) -> Ordering {
    b.details()
        .cmp(&a.details())
        .then(a.mtime_ns.cmp(&b.mtime_ns))
        .then(is_inbox(&a.folder).cmp(&is_inbox(&b.folder)))
        .then_with(|| a.folder.cmp(&b.folder))
        .then_with(|| a.name.cmp(&b.name))
}

/// The best copy's reason line: what it has that the next copy lacks, else why it won.
pub fn exact_reason(best: &ExactRank, next: Option<&ExactRank>) -> String {
    let Some(n) = next else { return "Only copy".into() };
    if best.details() > n.details() {
        if best.place && !n.place {
            return "Has place".into();
        }
        if best.taken && !n.taken {
            return "Has date".into();
        }
        if best.camera && !n.camera {
            return "Has camera details".into();
        }
        return "Most details".into();
    }
    if best.mtime_ns < n.mtime_ns {
        return "Oldest file".into();
    }
    if !is_inbox(&best.folder) && is_inbox(&n.folder) {
        return "Not in an upload inbox".into();
    }
    "Same as the others".into()
}

/// Sorts a group best first; returns each copy's reason line (best: why; others "Same file").
pub fn rank_group(v: &mut [&Row]) -> Vec<String> {
    v.sort_by(|a, b| exact_order(&ExactRank::of(a), &ExactRank::of(b)));
    let ranks: Vec<ExactRank> = v.iter().map(|r| ExactRank::of(r)).collect();
    (0..v.len()).map(|i| if i == 0 { exact_reason(&ranks[0], ranks.get(1)) } else { "Same file".into() }).collect()
}

fn mark(key: &str) -> String {
    format!("x:{key}")
}

/// The groups `user` kept on purpose: group key -> the file ids marked.
pub fn kept_all(ix: &Index, user: &str) -> rusqlite::Result<HashMap<String, HashSet<String>>> {
    let mut s = ix.conn().prepare("SELECT a, b FROM lookalike_dismissed WHERE user = ?1 AND a LIKE 'x:%'")?;
    let rows = s.query_map([user], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out: HashMap<String, HashSet<String>> = HashMap::new();
    for r in rows {
        let (a, b) = r?;
        out.entry(a[2..].to_string()).or_default().insert(b);
    }
    Ok(out)
}

/// Marks (or, `on` false, unmarks) group `key` with these file ids as kept on purpose.
pub fn keep_all(ix: &Index, user: &str, key: &str, ids: &[String], on: bool) -> rusqlite::Result<usize> {
    if !on {
        return ix.conn().execute("DELETE FROM lookalike_dismissed WHERE user = ?1 AND a = ?2", params![user, mark(key)]);
    }
    let mut n = 0;
    for id in ids {
        n += ix.conn().execute("INSERT OR IGNORE INTO lookalike_dismissed(user, a, b) VALUES (?1, ?2, ?3)", params![user, mark(key), id])?;
    }
    Ok(n)
}

/// Hidden while every copy is marked: a new copy (a new file id) brings the group back.
pub fn is_hidden(kept: &HashMap<String, HashSet<String>>, key: &str, ids: &[&str]) -> bool {
    kept.get(key).is_some_and(|m| ids.iter().all(|id| m.contains(*id)))
}

pub(super) async fn route(app: &Shared, m: &str, what: &str, me: Option<auth::User>, body: &[u8]) -> Response<Body> {
    if m != "POST" {
        return error(405, "use POST");
    }
    if app.auth && me.is_none() {
        return error(401, "sign in first");
    }
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    match what {
        "keepall" | "unkeepall" => {
            let on = what == "keepall";
            let Some(key) = v["key"].as_str().map(str::to_string).filter(|k| !k.is_empty() && k.len() <= 64) else {
                return error(400, "Say which group.");
            };
            let ids: Vec<String> = v["ids"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).take(1000).collect();
            if on && ids.len() < 2 {
                return error(400, "Say which copies.");
            }
            let who = me.map(|u| u.username).unwrap_or_default();
            let a = app.clone();
            match super::routes::off(move || service(&a.store).map(|svc| svc.with_db(|ix| keep_all(ix, &who, &key, &ids, on)))).await.flatten() {
                Some(Ok(n)) => send_json(&json!({ "changed": n }), 200),
                Some(Err(_)) => error(500, "server error"),
                None => error(503, super::NOT_SET_UP),
            }
        }
        "keepmany" | "undomany" => {
            let undo = what == "undomany";
            let groups: Vec<Value> = v["groups"].as_array().cloned().unwrap_or_default();
            if groups.is_empty() || groups.len() > MAX_GROUPS {
                return error(400, &format!("Send 1 to {MAX_GROUPS} groups."));
            }
            let done = blocking(app, move |a| many(a, me.as_ref(), &groups, undo)).await;
            let Some((reply, saved)) = done else { return error(500, "server error") };
            let app2 = app.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if let Some(s) = service(&app2.store) {
                    for (path, side) in saved {
                        if s.covers(&path) {
                            let _ = s.edits_saved(&path, &side);
                        }
                    }
                }
            })
            .await;
            send_json(&reply, 200)
        }
        _ => error(404, "not found"),
    }
}

/// The message of a refused Keep/Undo (its reply body's "error").
fn refusal(r: Response<Body>) -> String {
    let status = r.status();
    body_error(r).unwrap_or_else(|| format!("It couldn't be done ({status})."))
}

fn body_error(r: Response<Body>) -> Option<String> {
    // Error replies are small JSON bodies built in memory; this runs on a blocking thread.
    let bytes = tokio::runtime::Handle::current().block_on(axum::body::to_bytes(r.into_body(), 64 * 1024)).ok()?;
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    v["error"].as_str().map(str::to_string)
}

/// Copy `id` is still the file the list showed: same size, same modified second.
fn unchanged(a: &App, me: Option<&auth::User>, id: &str, want: &Value) -> Result<(), String> {
    let l = super::edits::look(a, me, id).map_err(refusal)?;
    let name = crate::store::base_of(&l.path).to_string();
    let md = l.file.as_ref().and_then(|f| f.metadata().ok()).ok_or_else(|| format!("{name} can't be read any more."))?;
    use std::os::unix::fs::MetadataExt;
    let (size, secs) = (md.len(), md.mtime());
    if want[0].as_u64() != Some(size) || want[1].as_i64() != Some(secs) {
        return Err(format!("{name} changed since the list was loaded, so this group was left as it was."));
    }
    Ok(())
}

type Saved = Vec<(String, Side)>;

fn many(a: &App, me: Option<&auth::User>, groups: &[Value], undo: bool) -> (Value, Saved) {
    let (mut done, mut refused, mut saved) = (Vec::new(), Vec::new(), Vec::new());
    for g in groups {
        let Some(keep) = g["keep"].as_str() else {
            refused.push(json!({"keep": null, "error": "Say which copy to keep."}));
            continue;
        };
        let result = if undo {
            super::keep_merge::undo_now(a, me, keep, g)
        } else {
            let others: Vec<&str> = g["others"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            // The best copy is never binned; every copy (kept too) must be as the list showed it.
            let check = if others.is_empty() || others.contains(&keep) {
                Err("Nothing to bin in this group.".to_string())
            } else {
                std::iter::once(keep).chain(others.iter().copied()).try_for_each(|id| unchanged(a, me, id, &g["files"][id]))
            };
            match check {
                Err(why) => {
                    refused.push(json!({"keep": keep, "error": why}));
                    continue;
                }
                Ok(()) => super::keep_merge::keep_now(a, me, keep, g),
            }
        };
        match result {
            Ok((reply, s)) => {
                saved.extend(s);
                done.push(json!({"keep": keep, "reply": reply}));
            }
            Err(r) => refused.push(json!({"keep": keep, "error": refusal(r)})),
        }
    }
    (json!({"done": done, "refused": refused}), saved)
}
