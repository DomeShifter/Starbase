//! Card 424: a page's write is never saved as somebody else. The page says whose it is
//! (`starbase_design::page_person`); a request that writes under another person's sign-in is
//! refused here, before its body is read and before any route runs.

use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, Response, header};
use serde_json::json;
use starbase_design::page_person::{HEADER, PERSON, STATUS, refused};

use crate::{App, auth, routes, send_json};

/// Whether the page's person is somebody else than `me`. `page`: the username it sent.
fn differs(page: &[u8], me: &auth::User) -> bool {
    page != me.username.as_bytes()
}

/// Why `me` may not act for a page that said it belongs to `page` (`saves`: see `refused`); `None`:
/// it is their own.
/// The names are ones any signed-in person can list (the Share window's `GET /api/users`).
pub(crate) fn why_not(app: &App, page: &[u8], me: &auth::User, saves: bool) -> Option<String> {
    if !differs(page, me) {
        return None;
    }
    let owner = auth::users(&app.store).into_iter().find(|u| u.username.as_bytes() == page);
    Some(refused(&me.name, owner.as_ref().map(|u| u.name.as_str()), saves))
}

/// The refusal of `/api/<p>` when it writes, came from somebody else's page, and is not one that
/// works from any page (`Route::any_page`). No header (an old tab, the desktop app, a script),
/// nobody signed in, or sign-in off: not refused here.
pub(crate) fn refusal(app: &App, headers: &HeaderMap, me: Option<&auth::User>, m: &str, p: &[String]) -> Option<Response<Body>> {
    let me = me.filter(|_| app.auth)?;
    if !routes::is_change(m, p) || routes::any_page(m, p) {
        return None;
    }
    // What carries a file, a note or a picture's edits is typed or made on the page; the rest is not.
    let saves = matches!(routes::body(m, p), routes::Body::File | routes::Body::PhotosEdit);
    let why = headers.get_all(HEADER).iter().find_map(|page| why_not(app, page.as_bytes(), me, saves))?;
    Some(send_json(&json!({ "error": why, "other_person": true }), STATUS))
}

/// Tells the page who was answered. Only on a reply the browser never keeps: a kept one could
/// name the person who used the browser before.
pub(crate) fn name(resp: &mut Response<Body>, me: Option<&str>) {
    let never_kept = resp.headers().get(header::CACHE_CONTROL).is_some_and(|v| v == "no-store");
    if let Some(v) = me.filter(|_| never_kept).and_then(|u| HeaderValue::from_str(u).ok()) {
        resp.headers_mut().insert(PERSON, v);
    }
}
