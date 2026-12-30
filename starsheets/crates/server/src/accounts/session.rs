//! Card 336 S4a: sign-in, sign-up, sign-out, who-am-I, server info and first-owner setup.
//!
//! These arms used to sit in `accounts()` (main.rs). They moved here unchanged; each has its own
//! row in the route table (routes.rs, owner `Session`), and `dispatch::route` hands those rows here (card 336 S4b-3b; it was `accounts()`).
//! A request that matches none of these arms gets `None`, exactly as it did from `accounts()`.

use axum::body::Body;
use axum::http::{HeaderMap, Response, header};
use serde_json::{Value, json};

use crate::guard::{self, LIMITS, ip_key};
use crate::twostep::{self, No};
use crate::{
    App, Ask, LINK_FRESH_SECS, NO_RECORDS, NO_SIGN_INS, Shared, auth, blocking, cookie_reply, cookie_token, error, field, log, opt_field,
    please_sign_in, refused, same, send_json, session_reply, slow, spaces, store, too_many, unread, way_in, wrong,
};

/// `info`, `setup`, `way-in`, `signup`, `login`, `logout` and `me` (POST). `me` is the request's person.
#[allow(clippy::too_many_arguments, reason = "card 334: the request's person, worked out once, passed in")]
pub(crate) async fn route(
    app: &Shared,
    me: Option<auth::User>,
    m: &str,
    p: &[String],
    headers: &HeaderMap,
    json: Value,
    ask: Ask,
) -> Option<Response<Body>> {
    let path: Vec<&str> = p.iter().map(String::as_str).collect();
    let on = app.auth;
    let secure = ask.secure;
    Some(match (path.as_slice(), m) {
        (["info"], "GET") => {
            // Card 518: all from one read, and unread is said.
            let all = match auth::records(&app.store) {
                Ok(all) => all,
                Err(_) if on => return Some(unread(NO_RECORDS)),
                Err(_) => Default::default(),
            };
            let users = auth::accounts(&all);
            let mine = me.as_ref().and_then(|u| auth::entry(&users, &u.username));
            let setup = on && users.is_empty();
            let s = auth::signup_in(&all);
            let sso = app.oidc.as_ref().filter(|_| on).map(|o| {
                let linked = mine.is_some_and(|u| auth::link_in(u).is_some());
                let password = mine.is_some_and(|u| auth::password_in(u).is_some());
                // A session made through single sign-on that has ended: the app renews it at the
                // provider without asking.
                let renew = me.is_none() && cookie_token(headers).is_some_and(|t| auth::session_renewable(&app.store, &t));
                // Signed in through single sign-on just now, with the provider asking who it was
                // (an account with no password may then link another sign-in).
                let fresh = cookie_token(headers)
                    .and_then(|t| auth::fresh_sso_session_made(&app.store, &t))
                    .is_some_and(|made| store::now() - made < LINK_FRESH_SECS);
                // Seconds until this session (made through single sign-on) ends: the app renews it
                // at the provider shortly before, at a quiet moment, so nothing is interrupted.
                let expires_in = cookie_token(headers).and_then(|t| auth::sso_session_expires(&app.store, &t)).map(|e| (e - store::now()).max(0.0).floor());
                json!({ "label": o.cfg.label, "only": o.cfg.only, "owner_group": o.cfg.owner_group.is_some(), "linked": linked, "password": password, "renew": renew, "fresh": fresh, "expires_in": expires_in })
            });
            let only = app.oidc.as_ref().is_some_and(|o| o.cfg.only);
            let signup = on && !setup && s.on && !only;
            send_json(
                &json!({ "location": app.location, "auth": on, "signed_in": !on || me.is_some(), "setup": setup, "had_accounts": setup && auth::had_accounts(&app.store), "signup": signup, "signup_code": signup && !s.code.is_empty(), "user": me.as_ref().map(|u| u.json()), "two_step": mine.is_some_and(twostep::is_on), "appearance": me.as_ref().and_then(|u| spaces::appearance(&app.store, u)), "settings": me.as_ref().and_then(|u| spaces::settings(&app.store, u).ok()), "sso": sso }),
                200,
            )
        }
        (["setup"], "POST") => {
            if !on {
                return Some(error(400, "Sign-in is off on this server."));
            }
            if !LIMITS.take(&ip_key("setup", ask.ip), guard::SETUP_IP) {
                return Some(too_many());
            }
            let (username, name, password, code) = (field(&json, "username"), field(&json, "name"), field(&json, "password"), field(&json, "code"));
            let (u2, n2) = (username.clone(), name.clone());
            let r = blocking(app, move |app| {
                if auth::any_users(&app.store).map_err(|e| (503, e.to_string()))? {
                    return Err((400, "This server already has an owner. Sign in instead.".to_string()));
                }
                if !same(code.trim().as_bytes(), auth::setup_code(&app.store).as_bytes()) {
                    return Err((401, "That setup code isn't right.".to_string()));
                }
                auth::check_new(&app.store, &u2, &n2).map_err(|e| (400, e))
            })
            .await;
            match r {
                Some(Ok(())) => {}
                Some(Err((401, why))) => return Some(wrong(401, &why).await),
                Some(Err((code, why))) => return Some(refused(code, &why)),
                None => return Some(error(500, "server error")),
            }
            let hash = match slow(move || auth::hash_new(&password)).await {
                Some(Ok(h)) => h,
                Some(Err(why)) => return Some(error(400, &why)),
                None => return Some(error(500, "server error")),
            };
            let r = blocking(app, move |app| {
                if auth::any_users(&app.store).map_err(|e| (503, e.to_string()))? {
                    return Err((400, "This server already has an owner. Sign in instead.".to_string()));
                }
                // Files already in the folder become the new owner's, or there is no account (card 702).
                let make = || auth::add_hashed(&app.store, &username, &name, hash).map_err(|e| (400, e));
                let wanted = auth::clean_username(&username).unwrap_or_default();
                let user = spaces::first_owner(&app.store, &wanted, make, |e| (if e == spaces::ACCOUNTS_UNREAD { 503 } else { 400 }, e))?;
                // Only now: until the account is there the code is needed to try again.
                let _ = std::fs::remove_file(app.store.meta().join("setup-code"));
                Ok(session_reply(app, &user, secure, false))
            })
            .await;
            match r {
                Some(Ok(resp)) => resp,
                Some(Err((code, why))) => refused(code, &why),
                None => error(500, "server error"),
            }
        }
        // Card 695: an owner's one-time code, made on the machine (way_in.rs), and a new password.
        (["way-in"], "POST") => {
            if !on {
                return Some(error(400, "Sign-in is off on this server."));
            }
            if !LIMITS.take(&ip_key("way-in", ask.ip), guard::WAY_IN_IP) {
                return Some(too_many());
            }
            let (code, password) = (field(&json, "code"), field(&json, "password"));
            // Before the code is looked at: every try costs the same, and a password that is too
            // short gets the same answer whether or not a code waits.
            let hash = match slow(move || auth::hash_new(&password)).await {
                Some(Ok(h)) => h,
                Some(Err(why)) => return Some(error(400, &why)),
                None => return Some(error(500, "server error")),
            };
            let r = blocking(app, move |app| {
                let user = way_in::enter(&app.store, &code, hash)?;
                log::note(&app.store, &format!("{:?} set a new password with a one-time code; two-step sign-in is off", user.username));
                let ended = auth::end_all_sessions(&app.store, &user.username);
                // The link stays (it may be the only other way in), so who else it lets in is shown.
                let link = app.oidc.as_ref().and_then(|o| {
                    let l = auth::link_of(&app.store, &user.username).filter(|l| l.iss == o.cfg.issuer)?;
                    Some(json!({ "provider": o.cfg.provider, "who": l.known() }))
                });
                let note = ended.is_err().then_some(way_in::NOT_ENDED);
                let t = auth::new_session(&app.store, &user.username).map_err(|_| (500, way_in::only_saved(note, link.as_ref())))?;
                Ok(cookie_reply(&t, auth::SESSION_DAYS * 86400, json!({ "ok": true, "user": user.json(), "link": link, "note": note }), secure))
            })
            .await;
            match r {
                Some(Ok(resp)) => resp,
                Some(Err((401, why))) => wrong(401, &why).await,
                Some(Err((code, why))) => refused(code, &why),
                None => error(500, "server error"),
            }
        }
        (["signup"], "POST") => {
            if !on {
                return Some(error(400, "Sign-in is off on this server."));
            }
            if app.oidc.as_ref().is_some_and(|o| o.cfg.only) {
                return Some(error(403, "This server signs people in through single sign-on only."));
            }
            if !LIMITS.take(&ip_key("signup", ask.ip), guard::SIGNUP_IP) {
                return Some(too_many());
            }
            let (username, name, password, code) = (field(&json, "username"), field(&json, "name"), field(&json, "password"), field(&json, "code"));
            let (u2, n2) = (username.clone(), name.clone());
            let r = blocking(app, move |app| {
                auth::signup_allowed(&app.store, &code)?;
                auth::check_new(&app.store, &u2, &n2).map_err(|e| (400, e))
            })
            .await;
            match r {
                Some(Ok(())) => {}
                Some(Err((401, why))) => return Some(wrong(401, &why).await),
                Some(Err((code, why))) => return Some(refused(code, &why)),
                None => return Some(error(500, "server error")),
            }
            let hash = match slow(move || auth::hash_new(&password)).await {
                Some(Ok(h)) => h,
                Some(Err(why)) => return Some(error(400, &why)),
                None => return Some(error(500, "server error")),
            };
            let r = blocking(app, move |app| {
                // Sign-up could have been turned off meanwhile.
                let all = auth::records(&app.store).map_err(|e| (503, e.to_string()))?;
                auth::signup_in(&all).on.then_some(()).ok_or((403, "This server doesn't let people make their own account.".to_string()))?;
                let user = auth::add_hashed(&app.store, &username, &name, hash).map_err(|e| (400, e))?;
                let _ = spaces::ensure_space(&app.store, &user.username);
                Ok(session_reply(app, &user, secure, false))
            })
            .await;
            match r {
                Some(Ok(resp)) => resp,
                Some(Err((code, why))) => refused(code, &why),
                None => error(500, "server error"),
            }
        }
        (["login"], "POST") => {
            if !on {
                return Some(send_json(&json!({ "ok": true }), 200));
            }
            let (username, password) = (field(&json, "username"), field(&json, "password"));
            let user_key = format!("login-user:{}", username.trim().to_lowercase());
            // Every try counts for the address; only wrong ones for the username.
            if !LIMITS.can(&user_key, guard::LOGIN_USER) || !LIMITS.take(&ip_key("login", ask.ip), guard::LOGIN_IP) {
                return Some(too_many());
            }
            // Card 518: "nobody can tell" is not "wrong": the same 503 for every name, before the
            // (slow) check, and no try is counted for the username.
            let Some(Ok(found)) = blocking(app, move |app| auth::login_hash(&app.store, &username)).await else {
                return Some(unread(NO_SIGN_INS));
            };
            let (hash, user) = found.map_or((None, None), |(u, h)| (Some(h), Some(u)));
            let checked = hash.clone();
            let Some(right) = slow(move || auth::verify(&password, hash.as_deref())).await else { return Some(unread(NO_SIGN_INS)) };
            // STARBASE_OIDC_ONLY: passwords only for owners (a way in when the provider is down).
            // A right password for anyone else gets exactly the answer a wrong one gets, so the
            // sign-in box can't be used to check passwords.
            let only = app.oidc.as_ref().is_some_and(|o| o.cfg.only);
            let code = field(&json, "code");
            match user.filter(|u| right && (u.owner || !only)) {
                Some(user) => {
                    // Under the store lock, on the account as it is now (the check ran outside it).
                    let done = blocking(app, move |app| finish(app, &user, checked, &code, secure)).await;
                    match done {
                        Some(Ok(answer)) => answer,
                        Some(Err(NotIn::Changed)) => wrong(401, "That username or password isn't right.").await,
                        // No code yet is not a wrong try (the sign-in box then asks for it).
                        Some(Err(NotIn::NeedsCode)) => send_json(
                            &json!({ "error": "Enter the 6-digit code from your authenticator app (or a backup code).", "two_step": true }),
                            401,
                        ),
                        // A wrong code counts like a wrong password.
                        Some(Err(NotIn::WrongCode)) => {
                            LIMITS.take(&user_key, guard::LOGIN_USER);
                            wrong(401, "That code isn't right.").await
                        }
                        Some(Err(NotIn::Unsure)) | None => unread(NO_SIGN_INS),
                    }
                }
                None => {
                    LIMITS.take(&user_key, guard::LOGIN_USER);
                    let why = if only {
                        "That username or password isn't right. This server signs people in through single sign-on: use the button above."
                    } else {
                        "That username or password isn't right."
                    };
                    wrong(401, why).await
                }
            }
        }
        (["logout"], "POST") => {
            let mut answer = json!({ "ok": true });
            if let Some(t) = cookie_token(headers) {
                let done = blocking(app, move |app| {
                    let id_token = auth::session_id_token(&app.store, &t);
                    (id_token, auth::end_session(&app.store, &t).is_ok())
                })
                .await;
                let (id_token, saved) = done.unwrap_or_default();
                if !saved {
                    answer["note"] = json!(OUT_NOT_SAVED);
                }
                // Signed in through single sign-on: sign out at the provider too, when it can.
                if let (Some(id_token), Some(o)) = (id_token, app.oidc.clone())
                    && let Ok(Some(url)) = crate::lockstat::spawn_blocking(move || o.logout_url(&id_token)).await
                {
                    answer["logout_url"] = json!(url);
                }
            }
            cookie_reply("", 0, answer, secure)
        }
        (["me"], "POST") => {
            let Some(me) = me else { return Some(please_sign_in(app, headers)) };
            let (mut new_hash, mut checked) = (None, None);
            // A save from older name/colour values (If-Match) is refused: the account was changed on another device.
            if let Some(v) = headers.get(header::IF_MATCH).and_then(|v| v.to_str().ok())
                && (opt_field(&json, "name").is_some() || opt_field(&json, "colour").is_some())
                && v.trim_matches('"') != me.version()
            {
                return Some(send_json(&json!({ "error": "Changed on another device", "user": me.json() }), 409));
            }
            if let Some(new_password) = opt_field(&json, "password") {
                let user_key = format!("login-user:{}", me.username);
                if !LIMITS.can(&user_key, guard::LOGIN_USER) {
                    return Some(too_many());
                }
                let (current, who, token) = (field(&json, "current_password"), me.username.clone(), cookie_token(headers).unwrap_or_default());
                let found = blocking(app, move |app| {
                    let stored = auth::password_now(&app.store, &who);
                    let fresh = auth::fresh_sso_session_made(&app.store, &token).is_some_and(|made| store::now() - made < LINK_FRESH_SECS);
                    (stored, fresh)
                })
                .await;
                let Some((Ok(stored), fresh)) = found else { return Some(unread(NO_RECORDS)) };
                checked = stored.clone();
                if stored.is_none() {
                    // An account made through single sign-on has no password: setting its first
                    // one needs a fresh sign-in at the provider (as linking another sign-in does),
                    // so a stolen session can't add a password that outlives it.
                    if !fresh {
                        return Some(error(
                            403,
                            "To set a password, first confirm who you are at the sign-in service (Your profile › Confirm who you are), then set it within 10 minutes.",
                        ));
                    }
                } else {
                    let Some(right) = slow(move || auth::verify(&current, stored.as_deref())).await else { return Some(unread(NO_RECORDS)) };
                    if !right {
                        LIMITS.take(&user_key, guard::LOGIN_USER);
                        return Some(wrong(400, "Your current password isn't right.").await);
                    }
                }
                new_hash = match slow(move || auth::hash_new(&new_password)).await {
                    Some(Ok(h)) => Some(h),
                    Some(Err(why)) => return Some(error(400, &why)),
                    None => return Some(error(500, "server error")),
                };
            }
            let token = cookie_token(headers).unwrap_or_default();
            let r = blocking(app, move |app| {
                let changed_password = new_hash.is_some();
                // The check ran outside the store lock.
                if changed_password && auth::password_now(&app.store, &me.username).map_err(|e| e.to_string())? != checked {
                    return Err("Your password was changed somewhere else just now. Sign in again first.".to_string());
                }
                // A password changed in a session made through single sign-on keeps the link
                // (whoever did it can sign in at the provider); otherwise the link goes, so
                // someone who learned the old password and linked their own sign-in is cut off.
                // It also stays where nobody could sign in without it (sso::may_lose_link).
                let keep_link = auth::sso_session_made(&app.store, &token).is_some() || super::sso::may_lose_link(app, &me, true).is_err();
                auth::update_hashed(&app.store, &me.username, opt_field(&json, "name").as_deref(), opt_field(&json, "colour").as_deref(), new_hash)
                    .and_then(|u| {
                        if changed_password {
                            // Card 514: this tab gets its new session whatever could not be ended.
                            let ended = auth::sign_out_after_password(&app.store, &u.username, keep_link);
                            match auth::new_session(&app.store, &u.username) {
                                Ok(t) => Ok((u, Some((t, ended)))),
                                Err(e) => Err(ended.err().unwrap_or(e.to_string())),
                            }
                        } else {
                            Ok((u, None))
                        }
                    })
            })
            .await;
            match r {
                // A new password signs out everywhere else; this tab gets a new session.
                Some(Ok((u, Some((t, Ok(())))))) => cookie_reply(&t, auth::SESSION_DAYS * 86400, json!({ "ok": true, "user": u.json() }), secure),
                Some(Ok((_, Some((t, Err(why)))))) => {
                    let mut r = cookie_reply(&t, auth::SESSION_DAYS * 86400, json!({ "error": why }), secure);
                    *r.status_mut() = axum::http::StatusCode::BAD_REQUEST;
                    r
                }
                Some(Ok((u, None))) => send_json(&json!({ "ok": true, "user": u.json() }), 200),
                Some(Err(why)) => refused(400, &why),
                None => error(500, "server error"),
            }
        }
        _ => return None,
    })
}

/// Said on the sign-in page.
const OUT_NOT_SAVED: &str = "You're signed out, but the server couldn't save that. Its disk may be full: tell the person who runs it.";

/// Why a right password does not sign in (yet).
enum NotIn {
    /// The password was changed since it was checked.
    Changed,
    NeedsCode,
    WrongCode,
    /// Nobody can tell now (card 518).
    Unsure,
}

/// The end of a sign-in with a right password (`checked`: its hash), under the store lock.
fn finish(app: &App, user: &auth::User, checked: Option<String>, code: &str, secure: bool) -> Result<Response<Body>, NotIn> {
    let users = auth::load_to_change(&app.store).map_err(|_| NotIn::Unsure)?;
    let now = auth::entry(&users, &user.username).filter(|u| auth::password_in(u) == checked).ok_or(NotIn::Changed)?;
    // Two-step sign-in: a right password is not enough.
    let two_step = twostep::is_on(now);
    // A wrong or missing code writes nothing, so it doesn't use the kept room.
    let _room = app.store.signing_in();
    if two_step {
        if code.trim().is_empty() {
            return Err(NotIn::NeedsCode);
        }
        if !auth::sessions_readable(&app.store) {
            return Err(NotIn::Unsure);
        }
        twostep::check(&app.store, &user.username, code).map_err(|no| match no {
            No::Refused(_) => NotIn::WrongCode,
            No::Unsure(_) => NotIn::Unsure,
        })?;
    }
    Ok(session_reply(app, user, secure, two_step))
}

#[cfg(test)]
#[path = "session_disk_tests.rs"]
mod disk_tests;
