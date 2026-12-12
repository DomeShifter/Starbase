//! "Which of these do I already have" (card 193 slice 2): `POST /api/photos/have`.
//!
//! Body `[{"sha256": "<64 hex>", "size": N}, ...]` (at most [`MAX_ASKED`]); the answer is
//! `{"have": [{"sha256", "size", "name", "folder"}]}`, one entry per hash that is already one of
//! MY pictures (same SHA-256 the Photos index keeps for every picture it has read, same size).
//!
//! - Only my own space counts (never a folder shared with me, never another person's library,
//!   never a bin or a hidden folder, never a server folder given to me). A hash that only
//!   someone else holds is answered exactly like a hash nobody holds.
//! - Reads only: a lookup in the index's hash column per hash (indexed), so a 12,000-picture
//!   library costs one small query per asked hash, never a rescan or a listing of the library.
//! - Pictures only: the index hashes pictures (and videos Photos reads), not other files.

use std::collections::HashMap;

use axum::body::Body;
use axum::http::Response;
use serde_json::{Value, json};

use super::routes::off;
use super::service;
use crate::{Shared, auth, error, send_json, sharing, store};

/// Most hashes in one question; the app asks again for the next lot.
pub const MAX_ASKED: usize = 1000;

fn valid_hash(h: &str) -> bool {
    h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(super) async fn route(app: &Shared, me: Option<auth::User>, body: &[u8]) -> Response<Body> {
    let Ok(Value::Array(asked)) = serde_json::from_slice::<Value>(body) else { return error(400, "send a list of {sha256, size}") };
    if asked.len() > MAX_ASKED {
        return error(413, &format!("ask about at most {MAX_ASKED} files at a time"));
    }
    // hash -> the size the app saw (a hash that is not valid hex, or has no size, matches nothing).
    let mut want: HashMap<String, u64> = HashMap::new();
    for a in &asked {
        let (Some(h), Some(s)) = (a["sha256"].as_str(), a["size"].as_u64()) else { continue };
        let h = h.to_ascii_lowercase();
        if valid_hash(&h) {
            want.entry(h).or_insert(s);
        }
    }
    let a = app.clone();
    let Some(found) = off(move || {
        let svc = service(&a.store)?;
        let mine = me.as_ref().map(|u| u.username.clone()).unwrap_or_else(|| sharing::server_owner(&a.store));
        let mut out: Vec<Value> = Vec::new();
        for (h, size) in &want {
            let rows = svc.db().by_hash(h).unwrap_or_default();
            let mut hit = rows
                .into_iter()
                .filter(|r| r.size == *size)
                .filter(|r| {
                    sharing::owner_of(&a.store, &r.path) == mine
                        && !r.path.split('/').any(|c| c.starts_with('.'))
                        && !crate::mounts::private_path(&r.path)
                })
                .filter(|r| svc.fresh(r))
                .collect::<Vec<_>>();
            hit.sort_by(|x, y| x.folder.cmp(&y.folder).then(x.name.cmp(&y.name)));
            if let Some(r) = hit.first() {
                // Where, as the Drive shows my own folder (my space's name stays out of it).
                let space = store::space_of(&r.folder);
                let folder =
                    if a.store.spaces { r.folder.strip_prefix(space).unwrap_or("").trim_start_matches('/').to_string() } else { r.folder.clone() };
                out.push(json!({"sha256": h, "size": r.size, "name": r.name, "folder": folder}));
            }
        }
        out.sort_by(|x, y| x["sha256"].as_str().cmp(&y["sha256"].as_str()));
        Some(out)
    })
    .await
    .flatten() else {
        return error(503, super::not_set_up());
    };
    send_json(&json!({ "have": found }), 200)
}
