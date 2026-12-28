//! Card 424: a page's write is never saved as somebody else. The page says whose it is
//! (`starbase_design::page_person`); a request that writes under another person's sign-in is
//! refused here, before its body is read and before any route runs.

use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, Response, header};
use serde_json::json;
use starbase_design::page_person::{ACCOUNT, HEADER, PAGE_ACCOUNT, PERSON, STATUS, refused};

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

/// The refusal of `/api/<p>` when it writes (or lists the person's unfinished uploads), came from somebody else's page, and is not one that
/// works from any page (`Route::any_page`). No header (an old tab, the desktop app, a script),
/// nobody signed in, or sign-in off: not refused here.
pub(crate) fn refusal(app: &App, headers: &HeaderMap, me: Option<&auth::User>, m: &str, p: &[String]) -> Option<Response<Body>> {
    let me = me.filter(|_| app.auth)?;
    // Card 701: the unfinished uploads name a person's files and folders, and the page asks for them
    // again by itself, long after it was opened.
    let own_list = m == "GET" && matches!(p, [f, u] if f == "files" && u == "uploads");
    if !(own_list || routes::is_change(m, p)) || routes::any_page(m, p) {
        return None;
    }
    // What carries a file, a note or a picture's edits is typed or made on the page; the rest is not.
    let saves = matches!(routes::body(m, p), routes::Body::File | routes::Body::PhotosEdit);
    let by_name = headers.get_all(HEADER).iter().find_map(|page| why_not(app, page.as_bytes(), me, saves));
    // Accounts are compared by id too, when the page knows its own.
    let by_account = || {
        let mut said = headers.get_all(PAGE_ACCOUNT).iter().peekable();
        said.peek()?;
        let mine = auth::account_id(&app.store, &me.username);
        said.any(|id| id.as_bytes() != mine.as_bytes()).then(|| refused(&me.name, None, saves))
    };
    let why = by_name.or_else(by_account)?;
    Some(send_json(&json!({ "error": why, "other_person": true }), STATUS))
}

/// Tells the page who was answered: `me` = their username and their own account's id. Only on a reply
/// the browser never keeps: a kept one could name the person who used the browser before.
pub(crate) fn name(resp: &mut Response<Body>, me: Option<(&str, &str)>) {
    let never_kept = resp.headers().get(header::CACHE_CONTROL).is_some_and(|v| v == "no-store");
    let Some((username, id)) = me.filter(|_| never_kept) else { return };
    let Ok(v) = HeaderValue::from_str(username) else { return };
    resp.headers_mut().insert(PERSON, v);
    if let Some(v) = HeaderValue::from_str(id).ok().filter(|v| !v.is_empty()) {
        resp.headers_mut().insert(ACCOUNT, v);
    }
}
