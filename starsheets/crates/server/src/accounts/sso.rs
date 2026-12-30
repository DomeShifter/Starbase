//! Card 336 S4b-3a: the single sign-on arms of `accounts()` (main.rs): `oidc/login`, `oidc/link`,
//! `oidc/callback` and `oidc/unlink` (oidc.rs does the provider's side).
//!
//! The body moved here unchanged; each arm has its own row in the route table (routes.rs, owner
//! `Sso`), and the family row after them keeps answering every other method and longer path with
//! the same 404 `sso()` gave. `dispatch::route` hands those rows here (card 336 S4b-3b).

use axum::body::Body;
use axum::http::{HeaderMap, Response};
use serde_json::{Value, json};
use std::collections::HashMap;

use crate::{
    App, Ask, LINK_FRESH_SECS, NO_RECORDS, Shared, auth, blocking, cookie_token, error, field, guard, json_with_cookies, named_cookie, oidc,
    oidc_cookie, please_sign_in, refused, see_other, send_json, session_cookies, slow, store, too_many, unread, wrong,
};

/// With STARBASE_OIDC_ONLY only owners may sign in with a password: anyone else without their link
/// couldn't sign in at all. Whatever ends a link (Unlink, the owner's Remove link, a new password from
/// the owner or their own) asks here first; Err says why not. `own`: said to the person whose account it is.
pub(crate) fn may_lose_link(app: &App, user: &auth::User, own: bool) -> Result<(), String> {
    if user.owner || !app.oidc.as_ref().is_some_and(|o| o.cfg.only) {
        return Ok(());
    }
    let only = "This server signs people in through single sign-on only, so";
    Err(if own {
        format!("{only} your account must stay linked.")
    } else {
        format!("{only} {}'s account must stay linked: without the link they couldn't sign in at all.", user.username)
    })
}

/// Every `oidc/…` request. `me` is the request's person.
#[allow(clippy::too_many_arguments, reason = "card 334: the request's person, worked out once, passed in")]
pub(crate) async fn route(
    app: &Shared,
    me: Option<auth::User>,
    m: &str,
    p: &[String],
    q: &HashMap<String, String>,
    headers: &HeaderMap,
    json: Value,
    ask: Ask,
) -> Option<Response<Body>> {
    let path: Vec<&str> = p.iter().map(String::as_str).collect();
    Some(sso(app, me, &path, m, q, headers, &json, ask).await)
}

/// /api/oidc/login, /api/oidc/link, /api/oidc/callback and /api/oidc/unlink (oidc.rs). The
/// browser comes to login and callback itself (links and redirects), so problems are shown by
/// sending it back to StarSheets with `?sso=<what happened>`, which the sign-in box explains.
/// `me`: the request's person, worked out once (card 334 slice 3).
#[allow(clippy::too_many_arguments, reason = "card 334: the request's person, worked out once, passed in")]
async fn sso(
    app: &Shared,
    me: Option<auth::User>,
    path: &[&str],
    m: &str,
    q: &HashMap<String, String>,
    headers: &HeaderMap,
    json: &Value,
    ask: Ask,
) -> Response<Body> {
    use guard::{LIMITS, ip_key};
    let Some(o) = app.oidc.clone().filter(|_| app.auth) else { return error(404, "Single sign-on isn't set up on this server.") };
    let secure = ask.secure || o.cfg.https();
    let who = |next: String| oidc::Start {
        next,
        from: ask.ip.map_or_else(|| "?".to_string(), guard::ip_prefix),
        net: ask.ip.map_or_else(|| "?".to_string(), guard::ip_network),
        ..Default::default()
    };
    let back = |next: &str, what: &str| see_other(&oidc::with_param(next, "sso", what), &[oidc_cookie("", 0, secure)]);
    match (path, m) {
        // ?silent=1: renewing an ended session without asking; ?fresh=1: the provider asks who
        // it is again (oidc.rs, Start).
        (["oidc", "login"], "GET") => {
            let next = q.get("next").and_then(|n| oidc::safe_next(n)).unwrap_or_else(|| o.cfg.base_path());
            if !LIMITS.take(&ip_key("oidc", ask.ip), guard::OIDC_IP) {
                return back(&next, "busy");
            }
            let mut start = who(next.clone());
            start.silent = q.get("silent").is_some_and(|v| v == "1");
            start.fresh = !start.silent && q.get("fresh").is_some_and(|v| v == "1");
            // The session being renewed: this request is a same-site navigation, so its cookie
            // comes along (the provider's redirect back won't bring it).
            start.renew = cookie_token(headers).filter(|_| start.silent);
            let o2 = o.clone();
            match crate::lockstat::spawn_blocking(move || o2.start(start)).await {
                Ok(Ok((url, binding))) => see_other(&url, &[oidc_cookie(&binding, oidc::PENDING_FOR.as_secs(), secure)]),
                Ok(Err(why)) => {
                    eprintln!("Single sign-on: {why}");
                    back(&next, "unreachable")
                }
                Err(_) => back(&next, "failed"),
            }
        }
        // Linking the signed-in account: a POST (so guard.rs's cross-site checks apply) with the
        // account's current password, or, for an account with no password, a fresh sign-in
        // (?fresh=1) through single sign-on in the last LINK_FRESH_SECS. Answers where to send
        // the browser.
        (["oidc", "link"], "POST") => {
            let Some(me) = me else { return please_sign_in(app, headers) };
            let next = json.get("next").and_then(Value::as_str).and_then(oidc::safe_next).unwrap_or_else(|| o.cfg.base_path());
            let user_key = format!("login-user:{}", me.username);
            if !LIMITS.can(&user_key, guard::LOGIN_USER) || !LIMITS.take(&ip_key("oidc", ask.ip), guard::OIDC_IP) {
                return too_many();
            }
            let (name, token) = (me.username.clone(), cookie_token(headers).unwrap_or_default());
            let found = blocking(app, move |app| {
                let hash = auth::password_now(&app.store, &name);
                let fresh = auth::fresh_sso_session_made(&app.store, &token).is_some_and(|made| store::now() - made < LINK_FRESH_SECS);
                (hash, fresh)
            })
            .await;
            let Some((Ok(hash), fresh)) = found else { return unread(NO_RECORDS) };
            let started_with = hash.clone();
            match hash {
                Some(h) => {
                    let current = field(json, "current_password");
                    let Some(right) = slow(move || auth::verify(&current, Some(&h))).await else { return unread(NO_RECORDS) };
                    if !right {
                        LIMITS.take(&user_key, guard::LOGIN_USER);
                        return wrong(400, "Your current password isn't right.").await;
                    }
                }
                None if !fresh => {
                    return error(403, "To link a different sign-in, first confirm who you are at the sign-in service, then link within 10 minutes.");
                }
                None => {}
            }
            let mut start = who(next);
            start.link = Some(me.username);
            start.link_password = started_with;
            let o2 = o.clone();
            match crate::lockstat::spawn_blocking(move || o2.start(start)).await {
                Ok(Ok((url, binding))) => json_with_cookies(json!({ "url": url }), &[oidc_cookie(&binding, oidc::PENDING_FOR.as_secs(), secure)]),
                Ok(Err(why)) => {
                    eprintln!("Single sign-on: {why}");
                    error(502, "The sign-in service couldn't be reached. Try again in a moment.")
                }
                Err(_) => error(500, "server error"),
            }
        }
        (["oidc", "callback"], "GET") => {
            let home = o.cfg.base_path();
            if !LIMITS.take(&ip_key("oidc-back", ask.ip), guard::LOGIN_IP) {
                return back(&home, "busy");
            }
            let state = q.get("state").cloned().unwrap_or_default();
            // Over HTTPS only the __Host- cookie: a sibling site can set the plain one.
            let binding = named_cookie(headers, if secure { oidc::HOST_COOKIE } else { oidc::COOKIE }).unwrap_or_default();
            let Some(pending) = o.take(&state, &binding) else { return back(&home, "expired") };
            // Renewing: the ended session goes, whatever the provider answers (a new one is
            // made if it says yes). Only one that is over for certain (card 518).
            if let Some(t) = pending.start.renew.clone() {
                blocking(app, move |app| {
                    if auth::session_over(&app.store, &t).unwrap_or(false) {
                        let _ = auth::end_session(&app.store, &t);
                    }
                })
                .await;
            }
            if let Some(e) = q.get("error") {
                // Renewing and the provider needs to ask something (signed out there, say): the
                // sign-in box is shown.
                let what = if pending.start.silent {
                    "renew"
                } else if e == "access_denied" {
                    "denied"
                } else {
                    "failed"
                };
                return back(&pending.start.next, what);
            }
            let code = q.get("code").cloned().unwrap_or_default();
            let o2 = o.clone();
            let found = crate::lockstat::spawn_blocking(move || {
                let r = o2.finish(&pending, &code);
                (r, pending)
            })
            .await;
            let (who, id_token, pending) = match found {
                Ok((Ok((who, id_token)), pending)) => (who, id_token, pending),
                Ok((Err(why), pending)) => {
                    eprintln!("Single sign-on failed: {why}");
                    return back(&pending.start.next, "failed");
                }
                Err(_) => return back(&home, "failed"),
            };
            let (next, link, fresh, renewed) =
                (pending.start.next.clone(), pending.start.link.clone(), pending.start.fresh, pending.start.renew.clone());
            let link_password = pending.start.link_password.clone();
            let cfg = o.cfg.clone();
            let r = blocking(app, move |app| {
                // A link belongs to the password it was started with.
                if let Some(name) = link.as_deref()
                    && auth::password_now(&app.store, name).map_err(|_| "failed")? != link_password
                {
                    return Err("expired");
                }
                let user = oidc::account(&app.store, &cfg, &who, link.as_deref())?;
                let sso = auth::SsoSession { id_token: &id_token, secs: cfg.session_hours * 3600, fresh };
                let token = auth::new_session_with(&app.store, &user.username, Some(sso)).map_err(|_| "failed")?;
                // Renewed before it ended (the app does that at a quiet moment): the new session
                // replaces it.
                if let Some(t) = renewed {
                    let _ = auth::end_session(&app.store, &t);
                }
                Ok(token)
            })
            .await;
            match r {
                Some(Ok(token)) => {
                    let mut cookies = vec![oidc_cookie("", 0, secure)];
                    cookies.extend(session_cookies(&token, auth::SESSION_DAYS * 86400, secure));
                    see_other(&next, &cookies)
                }
                Some(Err(what)) => back(&next, what),
                None => back(&next, "failed"),
            }
        }
        (["oidc", "unlink"], "POST") => {
            let Some(me) = me else { return please_sign_in(app, headers) };
            if let Err(why) = may_lose_link(app, &me, true) {
                return error(400, &why);
            }
            match blocking(app, move |app| auth::unlink(&app.store, &me.username)).await {
                Some(Ok(())) => send_json(&json!({ "ok": true }), 200),
                Some(Err(why)) => refused(400, &why),
                None => error(500, "server error"),
            }
        }
        _ => error(404, "not found"),
    }
}
