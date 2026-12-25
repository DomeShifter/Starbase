//! `GET /api/photos?all=1`: every picture the person may see in the Drive that Photos has read
//! (folders where Photos is off have nothing in the index, so they add nothing). Same reply shape
//! as a folder listing, so Photo Mode shows it like any folder. `sort` and `desc` work as there.
//! The list is kept per person and `&since=<stamp>` gets only what changed (library.rs, card 188).

use std::time::Instant;

use axum::body::{Body, Bytes};
use axum::http::Response;
use serde_json::json;

use super::library::{self, Reply, Unreadable};
use super::routes::stars_of;
use crate::{Shared, auth, error, send_json};

/// Card 364 slice 5: the full all-photos reply in three pieces: the head, the list text as it is
/// (the kept, shared copy: never copied again) and the tail. Joined, they are byte for byte one
/// serialise of the whole reply as it was written before (allone_copy_tests.rs).
pub(super) fn full_reply(
    stamp: String,
    photos: Bytes,
    waiting: u64,
    repaired: Option<String>,
    shared: &std::collections::HashMap<String, u64>,
    drives: &std::collections::HashMap<String, u64>,
) -> [Bytes; 3] {
    #[derive(serde::Serialize)]
    struct Head {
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
    }
    #[derive(serde::Serialize)]
    struct Tail<'a> {
        waiting: u64,
        repaired: Option<String>,
        shared_folders: &'a std::collections::HashMap<String, u64>,
        drive_folders: &'a std::collections::HashMap<String, u64>,
    }
    let head = Head { folder: "", sub: true, all: true, full: true, stamp, role: "view", enabled: true, can_enable: false, can_disable: false };
    // `{"folder":…,"can_disable":false}` → `{"folder":…,"can_disable":false,"photos":`
    let mut head = serde_json::to_vec(&head).unwrap_or_default();
    head.pop();
    head.extend_from_slice(b",\"photos\":");
    // `{"waiting":…}` → `,"waiting":…}`
    let mut tail = serde_json::to_vec(&Tail { waiting, repaired, shared_folders: shared, drive_folders: drives }).unwrap_or_default();
    if let Some(b) = tail.first_mut() {
        *b = b',';
    }
    [head.into(), photos, tail.into()]
}

pub(super) async fn list_all(app: &Shared, q: (&str, bool, Option<String>), filt: library::Filter, me: Option<auth::User>) -> Response<Body> {
    let (sort, desc, since) = q;
    let t0 = Instant::now();
    let stars = stars_of(app, me.as_ref()).await;
    let a = app.clone();
    let sort = sort.to_string();
    let got = crate::lockstat::spawn_blocking(move || {
        let svc = super::service(&a.store)?;
        let user = me.as_ref().map(|u| u.username.clone()).unwrap_or_default();
        let (reply, t, hit) = match library::answer(&a, &svc, me.as_ref(), stars, (&sort, desc), since.as_deref(), &filt) {
            Ok(got) => got,
            Err(e) => return Some(Err(e)),
        };
        // Folders shared with me aren't in this list (card 292), but the side menu counts its
        // rows from it: their counts come beside it.
        // Card 364 slice 4c-1: a failed read of those folders is 503 too, never counts of 0.
        let shared = match library::shared_counts(&a, &svc, me.as_ref()) {
            Ok(s) => s,
            Err(e) => return Some(Err(e)),
        };
        // Card 585: the drives' numbers too, apart from the shared folders'.
        let drives = library::drive_counts(&a, me.as_ref());
        Some(Ok((reply, t, hit, library::waiting(&svc), user, (shared, drives))))
    })
    .await;
    let Ok(got) = got else { return error(500, "server error") };
    // Card 364 slice 4c-2: a failed index read is 503, never an empty list.
    let got = match got {
        Some(Err(Unreadable)) => return library::unreadable(),
        Some(Ok(got)) => Some(got),
        None => None,
    };
    let Some((reply, t, hit, waiting, user, (shared, drives))) = got else {
        return send_json(
            &json!({"folder": "", "sub": true, "all": true, "role": "view", "enabled": true, "can_enable": false, "can_disable": false, "photos": [], "waiting": 0, "repaired": super::repair_note(&app.store)}),
            200,
        );
    };
    let t1 = Instant::now();
    let (body, rows) = match reply {
        Reply::Full { stamp, photos, n } => (Vec::from(full_reply(stamp, photos, waiting, super::repair_note(&app.store), &shared, &drives)), n),
        Reply::Changes { stamp, changed, removed } => {
            let n = changed.len() + removed.len();
            let v = json!({"all": true, "full": false, "gen": stamp, "changed": changed, "removed": removed, "waiting": waiting, "shared_folders": shared, "drive_folders": drives});
            (vec![serde_json::to_vec(&v).unwrap_or_default().into()], n)
        }
    };
    let out = crate::send_json_parts(body, 200);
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

/// Card 312 P3 `?all=1&months=1&tz=<seconds east of UTC>`: the timeline's months and how many rows
/// each holds (same rows as the full list: same pictures, a stacked RAW not counted), newest
/// first, "" (No date) last. The app lays the timeline out from this and asks each month as it
/// comes into view.
pub(super) async fn months_all(app: &Shared, tz: i64, filt: library::Filter, me: Option<auth::User>) -> Response<Body> {
    let stars = stars_of(app, me.as_ref()).await;
    let a = app.clone();
    let got = crate::lockstat::spawn_blocking(move || {
        let svc = super::service(&a.store)?;
        Some(library::months(&a, &svc, me.as_ref(), stars, tz, &filt).map(|(stamp, months)| (stamp, months, library::waiting(&svc))))
    })
    .await;
    match got {
        Ok(Some(Err(Unreadable))) => library::unreadable(),
        Ok(Some(Ok((stamp, months, waiting)))) => {
            let total: u64 = months.iter().map(|m| m.1).sum();
            let months: Vec<serde_json::Value> = months.into_iter().map(|(m, n)| json!({"m": m, "n": n})).collect();
            send_json(&json!({"all": true, "gen": stamp, "months": months, "total": total, "waiting": waiting}), 200)
        }
        Ok(None) => send_json(&json!({"all": true, "months": [], "total": 0, "waiting": 0}), 200),
        Err(_) => error(500, "server error"),
    }
}

/// Card 312 P3 `?all=1&month=YYYY-MM&tz=` (`month=` empty: No date): one month's rows, in the
/// order and shape of the full list.
pub(super) async fn month_all(app: &Shared, q: (&str, bool, String, i64), filt: library::Filter, me: Option<auth::User>) -> Response<Body> {
    let (sort, desc, month, tz) = q;
    let stars = stars_of(app, me.as_ref()).await;
    let (a, sort, asked) = (app.clone(), sort.to_string(), month.clone());
    let got = crate::lockstat::spawn_blocking(move || {
        let svc = super::service(&a.store)?;
        Some(library::month_rows(&a, &svc, me.as_ref(), stars, (&sort, desc, &month, tz), &filt))
    })
    .await;
    #[derive(serde::Serialize)]
    struct Month {
        all: bool,
        #[serde(rename = "gen")]
        stamp: String,
        month: String,
        photos: Box<serde_json::value::RawValue>,
    }
    match got {
        Ok(Some(Err(Unreadable))) => library::unreadable(),
        Ok(Some(Ok((stamp, photos, _)))) => {
            crate::send_json_bytes(serde_json::to_vec(&Month { all: true, stamp, month: asked, photos }).unwrap_or_default(), 200)
        }
        Ok(None) => send_json(&json!({"all": true, "photos": []}), 200),
        Err(_) => error(500, "server error"),
    }
}

/// Card 312 P3.4 `?all=1&ids=1&fav=&q=`: the ids of every row that passes the filter, for Select all (no rows).
pub(super) async fn ids_all(app: &Shared, filt: library::Filter, me: Option<auth::User>) -> Response<Body> {
    let stars = stars_of(app, me.as_ref()).await;
    let a = app.clone();
    let got = crate::lockstat::spawn_blocking(move || {
        let svc = super::service(&a.store)?;
        Some(library::row_ids(&a, &svc, me.as_ref(), stars, &filt))
    })
    .await;
    match got {
        Ok(Some(Err(Unreadable))) => library::unreadable(),
        Ok(Some(Ok((stamp, ids)))) => send_json(&json!({"all": true, "gen": stamp, "ids": ids, "total": ids.len()}), 200),
        Ok(None) => send_json(&json!({"all": true, "ids": [], "total": 0}), 200),
        Err(_) => error(500, "server error"),
    }
}
