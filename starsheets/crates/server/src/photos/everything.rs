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
    let got = tokio::task::spawn_blocking(move || {
        let svc = super::service(&a.store)?;
        let user = me.as_ref().map(|u| u.username.clone()).unwrap_or_default();
        let (reply, t, hit) = library::answer(&a, &svc, me.as_ref(), stars, &sort, desc, since.as_deref());
        Some((reply, t, hit, library::waiting(&svc), user))
    })
    .await;
    let Ok(got) = got else { return error(500, "server error") };
    let Some((reply, t, hit, waiting, user)) = got else {
        return send_json(
            &json!({"folder": "", "sub": true, "all": true, "role": "view", "enabled": true, "can_enable": false, "can_disable": false, "photos": [], "waiting": 0, "repaired": super::repair_note(&app.store)}),
            200,
        );
    };
    let t1 = Instant::now();
    let (body, rows) = match reply {
        Reply::Full { stamp, photos } => {
            let n = photos.len();
            (
                json!({"folder": "", "sub": true, "all": true, "full": true, "gen": stamp, "role": "view", "enabled": true, "can_enable": false, "can_disable": false, "photos": photos, "waiting": waiting, "repaired": super::repair_note(&app.store)}),
                n,
            )
        }
        Reply::Changes { stamp, changed, removed } => {
            let n = changed.len() + removed.len();
            (json!({"all": true, "full": false, "gen": stamp, "changed": changed, "removed": removed, "waiting": waiting}), n)
        }
    };
    let out = send_json(&body, 200);
    // One line per request (card 188 step 0): where a slow list spends its time.
    eprintln!(
        "photos all=1 user={user} rows={rows} waiting={waiting} kept={hit} access_ms={} seen_ms={} rows_ms={} json_ms={} tags_ms={} send_ms={} total_ms={}",
        t.access_ms,
        t.seen_ms,
        t.rows_ms,
        t.json_ms,
        t.tags_ms,
        t1.elapsed().as_millis(),
        t0.elapsed().as_millis()
    );
    out
}
