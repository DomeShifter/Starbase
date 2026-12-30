//! Card 336 S4b-3a: the desktop-app sign-in arms of `accounts()` (main.rs): `devices/start`,
//! `devices/poll`, `devices/code`, `devices/approve` and the list of connected desktop apps
//! (`devices` GET, DELETE). devices.rs holds the codes and tokens.
//!
//! The body moved here unchanged; each arm has its own row in the route table (routes.rs, owner
//! `Devices`), and the family row after them keeps answering every other method and longer path
//! with the same 404 `device_api()` gave. `dispatch::route` hands those rows here (card 336 S4b-3b).

use axum::body::Body;
use axum::http::{HeaderMap, Response, header};
use serde_json::{Value, json};
use std::collections::HashMap;

use crate::{
    Ask, Shared, auth, blocking, browser_only, cookie_token, devices, error, field, guard, log, please_sign_in, send_json, setting, store, too_many,
    wrong,
};

/// Every `devices/…` request. `me` is the request's person.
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
    Some(device_api(app, me, &path, m, q, headers, &json, ask).await)
}

/// The connect page's address as the person's browser reaches this server: STARBASE_PUBLIC_URL
/// when set, else the address the app used. Never with the code in it: the person types the code
/// the app shows, so a link someone else sends can't take them straight to "Allow".
fn connect_url(headers: &HeaderMap, ask: Ask) -> String {
    let base = setting("STARBASE_PUBLIC_URL").map(|u| u.trim().trim_end_matches('/').to_string()).filter(|u| !u.is_empty()).unwrap_or_else(|| {
        let host = headers.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("localhost");
        format!("{}://{host}", if ask.secure { "https" } else { "http" })
    });
    format!("{base}/api/connect")
}

/// /api/devices…: desktop sign-in (start, poll; the connect page's code and approve) and the
/// list of connected desktop apps (GET, DELETE). `me`: the request's person, worked out once
/// (card 334 slice 3).
#[allow(clippy::too_many_arguments, reason = "card 334: the request's person, worked out once, passed in")]
async fn device_api(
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
    if !app.auth {
        return error(400, "Sign-in is off on this server, so there is nothing to connect to: open files without signing in.");
    }
    match (path, m) {
        (["devices", "start"], "POST") => {
            if !LIMITS.take(&ip_key("device", ask.ip), guard::DEVICE_IP) {
                return too_many();
            }
            let from = ask.ip.map_or_else(|| "?".to_string(), guard::ip_prefix);
            match devices::WAITING.start(&field(json, "name"), &from, store::now()) {
                Ok((device_code, user_code)) => send_json(
                    &json!({
                        "device_code": device_code,
                        "user_code": devices::show_code(&user_code),
                        "verify_url": connect_url(headers, ask),
                        "expires_in": devices::CODE_SECS,
                        "interval": devices::INTERVAL,
                    }),
                    200,
                ),
                Err(why) => error(429, why),
            }
        }
        (["devices", "poll"], "POST") => {
            if !LIMITS.take(&ip_key("device-poll", ask.ip), guard::DEVICE_POLL_IP) {
                return send_json(&json!({ "error": "slow down", "status": "slow_down" }), 429);
            }
            match devices::WAITING.poll(&field(json, "device_code"), store::now()) {
                devices::Poll::Waiting => send_json(&json!({ "status": "pending", "interval": devices::INTERVAL }), 200),
                devices::Poll::Allowed(token) => {
                    // Made when it was allowed: if the account's devices were removed since (a new
                    // password, the account removed), it no longer works and isn't handed out.
                    let user = blocking(app, move |app| {
                        let username = devices::user_of(&app.store, &token)?;
                        auth::users(&app.store).into_iter().find(|u| u.username == username).map(|u| (u, token))
                    })
                    .await
                    .flatten();
                    match user {
                        Some((user, token)) => send_json(&json!({ "status": "ok", "token": token, "user": user.json() }), 200),
                        None => send_json(&json!({ "status": "denied", "error": "The sign-in was cancelled on the server. Start again." }), 403),
                    }
                }
                devices::Poll::Denied => send_json(&json!({ "status": "denied", "error": "The sign-in wasn't allowed." }), 403),
                devices::Poll::Expired => send_json(&json!({ "status": "expired", "error": "The code ran out. Start again." }), 410),
                devices::Poll::Unknown => send_json(&json!({ "status": "unknown", "error": "No such sign-in. Start again." }), 404),
            }
        }
        // The connect page: what is asking (a signed-in browser session only).
        (["devices", "code"], "GET") => {
            let Some(me) = browser_only(me, headers) else { return please_sign_in(app, headers) };
            let key = format!("device-code:{}", me.username);
            if !LIMITS.can(&key, guard::DEVICE_CODE_USER) {
                return too_many();
            }
            let code = q.get("code").cloned().unwrap_or_default();
            match devices::WAITING.about(&code, store::now()) {
                // Where the request came from and when, so a request someone else started (and
                // sent the code for) stands out: another address than this browser's.
                Some((name, from, made)) => {
                    let here = ask.ip.map_or_else(|| "?".to_string(), guard::ip_prefix);
                    send_json(
                        &json!({
                            "name": name,
                            "code": devices::show_code(&devices::clean_code(&code)),
                            "user": me.json(),
                            "from": from,
                            "same_place": from == here && from != "?",
                            "secs_ago": (store::now() - made).max(0.0).floor(),
                        }),
                        200,
                    )
                }
                None => {
                    LIMITS.take(&key, guard::DEVICE_CODE_USER);
                    wrong(404, "That code isn't right, or it has run out. Start again in the app.").await
                }
            }
        }
        // Allowing (or not) a desktop app: a browser session, from this server's own page (the
        // Origin header must be there; guard.rs checks it is this site's).
        (["devices", "approve"], "POST") => {
            let Some(me) = browser_only(me, headers) else { return please_sign_in(app, headers) };
            if !headers.contains_key(header::ORIGIN) {
                return error(403, "Allow the app from the connect page in your browser.");
            }
            let key = format!("device-code:{}", me.username);
            if !LIMITS.can(&key, guard::DEVICE_CODE_USER) {
                return too_many();
            }
            let allow = json.get("allow").and_then(Value::as_bool).unwrap_or(false);
            // Allowed from a single sign-on session: the device goes when those do.
            let via_sso = cookie_token(headers).is_some_and(|t| auth::sso_session_made(&app.store, &t).is_some());
            let (app2, who) = (app.clone(), me.username.clone());
            let mint = move |name: &str| devices::new_token(&app2.store, &who, name, via_sso).ok();
            match devices::WAITING.answer(&field(json, "code"), store::now(), allow.then_some(&mint as devices::Mint)) {
                Ok(name) => {
                    // Never the token itself.
                    let (who, what) = (me.username.clone(), if allow { "allowed" } else { "refused" });
                    blocking(app, move |a| log::note(&a.store, &format!("{who} {what} a desktop app ({name:?})"))).await;
                    send_json(&json!({ "ok": true }), 200)
                }
                Err(why) => {
                    LIMITS.take(&key, guard::DEVICE_CODE_USER);
                    wrong(404, why).await
                }
            }
        }
        // Connected desktop apps: your own, or (the owner) someone else's (?username=).
        (["devices"], "GET" | "DELETE") => {
            let Some(me) = me else { return please_sign_in(app, headers) };
            let who = q.get("username").cloned().filter(|u| !u.is_empty()).unwrap_or_else(|| me.username.clone());
            if who != me.username && !me.owner {
                return error(403, "Only the owner can do that.");
            }
            let current = guard::device_token(headers).map(|t| devices::hash(&t));
            let token = guard::device_token(headers);
            let (id, deleting) = (q.get("id").cloned().unwrap_or_default(), m == "DELETE");
            let r = blocking(app, move |app| {
                if !deleting {
                    return Ok(Value::Array(devices::list(&app.store, &who, current.as_deref())));
                }
                // "this": the app disconnecting itself.
                let gone = if id == "this" {
                    token.map_or(Ok(false), |t| devices::remove_token(&app.store, &t))
                } else {
                    devices::remove(&app.store, &who, &id)
                };
                if !gone.map_err(|_| (500, "Removing it couldn't be saved. The server's disk may be full."))? {
                    return Err((404, "There's no such device."));
                }
                log::note(&app.store, &format!("{} removed a desktop app of {who}", me.username));
                Ok(json!({ "ok": true }))
            })
            .await;
            match r {
                Some(Ok(v)) => send_json(&v, 200),
                Some(Err((code, why))) => error(code, why),
                None => error(500, "server error"),
            }
        }
        _ => error(404, "not found"),
    }
}
