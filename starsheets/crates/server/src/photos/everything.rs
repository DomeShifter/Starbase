//! `GET /api/photos?all=1`: every picture the person may see in the Drive that Photos has read
//! (folders where Photos is off have nothing in the index, so they add nothing). Same reply shape
//! as a folder listing, so Photo Mode shows it like any folder. `sort` and `desc` work as there.
//! The list is kept per person and `&since=<stamp>` gets only what changed (library.rs, card 188).

use std::time::Instant;

use axum::body::Body;
use axum::http::Response;
use serde_json::json;

use super::library::{self, Reply};
use super::routes::stars_of;
use crate::{Shared, auth, error, send_json};

pub(super) async fn list_all(app: &Shared, sort: &str, desc: bool, since: Option<String>, me: Option<auth::User>) -> Response<Body> {
    let t0 = Instant::now();
    let stars = stars_of(app, me.as_ref()).await;
    let a = app.clone();
    let sort = sort.to_string();
    let got = crate::lockstat::spawn_blocking(move || {
        let svc = super::service(&a.store)?;
        let user = me.as_ref().map(|u| u.username.clone()).unwrap_or_default();
        let (reply, t, hit) = library::answer(&a, &svc, me.as_ref(), stars, &sort, desc, since.as_deref());
        // Folders shared with me aren't in this list (card 292), but the side menu counts its
        // rows from it: their counts come beside it.
        let shared = library::shared_counts(&a, &svc, me.as_ref());
        Some((reply, t, hit, library::waiting(&svc), user, shared))
    })
    .await;
    let Ok(got) = got else { return error(500, "server error") };
    let Some((reply, t, hit, waiting, user, shared)) = got else {
        return send_json(
            &json!({"folder": "", "sub": true, "all": true, "role": "view", "enabled": true, "can_enable": false, "can_disable": false, "photos": [], "waiting": 0, "repaired": super::repair_note(&app.store)}),
            200,
        );
    };
    let t1 = Instant::now();
    let (body, rows) = match reply {
        Reply::Full { stamp, photos, n } => {
            /// The full reply, with the kept list's text put in as it is (no parsed copy).
            #[derive(serde::Serialize)]
            struct Full {
                folder: &'static str,
                sub: bool,
                all: bool,
                full: bool,
                #[serde(rename = "gen")]
                stamp: String,
                role: &'static str,
                enabled: bool,
                can_enable: bool,
                can_disable: bool,
                photos: Box<serde_json::value::RawValue>,
                waiting: u64,
                repaired: Option<String>,
                shared_folders: std::collections::HashMap<String, u64>,
            }
            let full = Full {
                folder: "",
                sub: true,
                all: true,
                full: true,
                stamp,
                role: "view",
                enabled: true,
                can_enable: false,
                can_disable: false,
                photos,
                waiting,
                repaired: super::repair_note(&app.store),
                shared_folders: shared,
            };
            (serde_json::to_vec(&full).unwrap_or_default(), n)
        }
        Reply::Changes { stamp, changed, removed } => {
            let n = changed.len() + removed.len();
            let v = json!({"all": true, "full": false, "gen": stamp, "changed": changed, "removed": removed, "waiting": waiting, "shared_folders": shared});
            (serde_json::to_vec(&v).unwrap_or_default(), n)
        }
    };
    let out = crate::send_json_bytes(body, 200);
    // One line per request (card 188 step 0): where a slow list spends its time.
    eprintln!(
        "photos all=1 user={user} rows={rows} waiting={waiting} kept={hit} access_ms={} seen_ms={} rows_ms={} json_ms={} tags_ms={} send_ms={} total_ms={} {}",
        t.access_ms,
        t.seen_ms,
        t.rows_ms,
        t.json_ms,
        t.tags_ms,
        t1.elapsed().as_millis(),
        t0.elapsed().as_millis(),
        // Card 312: the request's lock wait and hold, on this line instead of a second one.
        crate::lockstat::current()
            .map(|a| {
                a.mark_logged();
                crate::lockstat::fields(&a)
            })
            .unwrap_or_default()
    );
    out
}
