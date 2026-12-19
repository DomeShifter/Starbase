//! Card 336 S4b-2: the people arms of `accounts()` (main.rs): sign-up settings, two-step sign-in
//! (`me/2fa`, `users/2fa`), a person's own settings and appearance, and the people list (add, reset,
//! remove, unlink single sign-on).
//!
//! These arms moved here unchanged; each has its own row in the route table (routes.rs, owner
//! `People`), and `dispatch::route` hands those rows here (card 336 S4b-3b; it was `accounts()`). A request that matches none of these arms gets
//! `None`, exactly as it did from `accounts()`.

use axum::body::Body;
use axum::http::{HeaderMap, Response};
use serde_json::{Value, json};
use std::collections::HashMap;

use crate::guard::{self, LIMITS};
use crate::{Shared, auth, blocking, error, field, log, mounts, oidc, please_sign_in, send_json, slow, spaces, too_many, twostep, wrong};

/// `signup/settings`, `me/2fa/<what>`, `users/2fa`, `me/settings`, `me/appearance`, `users` and
/// `users/sso`, `users/password`. `me` is the request's person.
#[allow(clippy::too_many_arguments, reason = "card 334: the request's person, worked out once, passed in")]
pub(crate) async fn route(
    app: &Shared,
    me: Option<auth::User>,
    m: &str,
    p: &[String],
    q: &HashMap<String, String>,
    headers: &HeaderMap,
    body: &[u8],
    json: Value,
) -> Option<Response<Body>> {
    let path: Vec<&str> = p.iter().map(String::as_str).collect();
    let signed = !app.auth || me.is_some();
    Some(match (path.as_slice(), m) {
        (["signup", "settings"], "GET" | "POST") => {
            if me.as_ref().is_none_or(|u| !u.owner) {
                return Some(error(403, "Only the owner can do that."));
            }
            let posting = m == "POST";
            let r = blocking(app, move |app| {
                if posting {
                    auth::set_signup(&app.store, json.get("on").and_then(Value::as_bool).unwrap_or(false), &field(&json, "code"))
                } else {
                    Ok(auth::signup(&app.store))
                }
            })
            .await;
            match r {
                Some(Ok(s)) => send_json(&json!({ "on": s.on, "code": s.code }), 200),
                Some(Err(why)) => error(400, &why),
                None => error(500, "server error"),
            }
        }
        (["me", "2fa", what], "POST") => {
            let Some(me) = me else { return Some(please_sign_in(app, headers)) };
            let user_key = format!("login-user:{}", me.username);
            let code = field(&json, "code");
            let who = me.username.clone();
            match *what {
                "start" => match blocking(app, move |app| twostep::start(&app.store, &who, "Starbase")).await {
                    Some(Ok(s)) => send_json(&json!({ "ok": true, "secret": s.secret, "uri": s.uri, "qr": s.qr }), 200),
                    Some(Err(why)) => error(400, &why),
                    None => error(500, "server error"),
                },
                "on" | "off" => {
                    if !LIMITS.can(&user_key, guard::LOGIN_USER) {
                        return Some(too_many());
                    }
                    let on = *what == "on";
                    let r = blocking(app, move |app| {
                        if on {
                            return twostep::turn_on(&app.store, &who, &code).map(Some);
                        }
                        if !twostep::check(&app.store, &who, &code) {
                            return Err("That code isn't right.".to_string());
                        }
                        twostep::turn_off(&app.store, &who).map(|_| None)
                    })
                    .await;
                    match r {
                        Some(Ok(codes)) => send_json(&json!({ "ok": true, "backup_codes": codes }), 200),
                        Some(Err(why)) => {
                            LIMITS.take(&user_key, guard::LOGIN_USER);
                            wrong(400, &why).await
                        }
                        None => error(500, "server error"),
                    }
                }
                _ => error(404, "No such thing."),
            }
        }
        (["users", "2fa"], "DELETE") => {
            if me.as_ref().is_none_or(|u| !u.owner) {
                return Some(error(403, "Only the owner can do that."));
            }
            let who = q.get("username").cloned().unwrap_or_default();
            match blocking(app, move |app| twostep::turn_off(&app.store, &who)).await {
                Some(Ok(())) => send_json(&json!({ "ok": true }), 200),
                Some(Err(why)) => error(400, &why),
                None => error(500, "server error"),
            }
        }
        // Settings that follow the account (card 142 slice 1). Only the signed-in person's own:
        // no route names anyone else, and the server owner has no way to read others'.
        (["me", "settings"], "GET") => {
            let Some(me) = me else { return Some(please_sign_in(app, headers)) };
            match blocking(app, move |app| spaces::settings(&app.store, &me)).await {
                Some(Ok(all)) => send_json(&json!({ "settings": all, "now": spaces::now_millis() }), 200),
                Some(Err(why)) => error(503, why.message()),
                None => error(500, "server error"),
            }
        }
        (["me", "settings"], "POST") => {
            let Some(me) = me else { return Some(please_sign_in(app, headers)) };
            if body.len() > starbase_design::settings::MAX_POST_BYTES {
                return Some(error(413, "Too many settings in one save."));
            }
            // The one place that stops a tab left open from saving one person's choices into
            // another person's account: a save stamped for someone else writes nothing.
            if let Some(owner) = json.get("for").and_then(Value::as_str)
                && owner != me.username
            {
                return Some(error(409, "signed in as someone else"));
            }
            let Some(changes) = json.get("changes").cloned() else {
                return Some(error(400, "Send {\"changes\": {\"name\": {\"v\": value}}}."));
            };
            let now = spaces::now_millis();
            match blocking(app, move |app| spaces::change_settings(&app.store, &me, &changes, now)).await {
                Some(Ok(all)) => send_json(&json!({ "settings": all, "now": now }), 200),
                Some(Err(why @ spaces::SettingsError::Refused(_))) => error(400, why.message()),
                Some(Err(why)) => error(503, why.message()),
                None => error(500, "server error"),
            }
        }
        (["me", "appearance"], "POST") => {
            let Some(me) = me else { return Some(please_sign_in(app, headers)) };
            let word = json.get("scheme").and_then(Value::as_str).unwrap_or("").to_string();
            match blocking(app, move |app| spaces::set_appearance(&app.store, &me, &word)).await {
                Some(Ok(())) => send_json(&json!({ "ok": true }), 200),
                Some(Err(why)) => error(400, &why),
                None => error(500, "Could not save."),
            }
        }
        (["users"], "GET") => {
            if !signed {
                return Some(please_sign_in(app, headers));
            }
            // The owner also sees whom each account is linked to at the identity provider.
            // The provider by name (STARBASE_OIDC_LABEL, else its host) and what it calls the
            // person (email, else username, as at their last sign-in); the raw ids for a tooltip.
            let owner = me.as_ref().is_some_and(|u| u.owner);
            let (issuer, provider) = app.oidc.as_ref().map(|o| (o.cfg.issuer.clone(), o.cfg.provider.clone())).unwrap_or_default();
            let list = blocking(app, move |app| {
                auth::users(&app.store)
                    .iter()
                    .map(|u| {
                        let mut v = u.json();
                        if owner && let Some(l) = auth::link_of(&app.store, &u.username) {
                            let name = if l.iss == issuer { provider.clone() } else { oidc::host_of(&l.iss) };
                            let known = if l.email.is_empty() { l.username.clone() } else { l.email.clone() };
                            v["sso"] = json!({ "issuer": l.iss, "subject": l.sub, "provider": name, "who": known });
                        }
                        if owner {
                            v["password"] = json!(auth::has_password(&app.store, &u.username));
                            v["two_step"] = json!(twostep::is_on(&app.store, &u.username));
                        }
                        v
                    })
                    .collect::<Vec<_>>()
            })
            .await
            .unwrap_or_default();
            send_json(&Value::Array(list), 200)
        }
        (["users", "sso"], "DELETE") => {
            if me.as_ref().is_none_or(|u| !u.owner) {
                return Some(error(403, "Only the owner can do that."));
            }
            let who = q.get("username").cloned().unwrap_or_default();
            let only = app.oidc.as_ref().is_some_and(|o| o.cfg.only);
            let r = blocking(app, move |app| {
                let target = auth::users(&app.store).into_iter().find(|u| u.username == who);
                // With STARBASE_OIDC_ONLY only owners may sign in with a password: anyone else
                // unlinked couldn't sign in at all.
                if only && target.as_ref().is_some_and(|u| !u.owner) {
                    return Err(format!(
                        "This server signs people in through single sign-on only, so {who}'s account must stay linked: without the link they couldn't sign in at all."
                    ));
                }
                if target.is_some() && !auth::has_password(&app.store, &who) {
                    return Err(format!(
                        "{who} has no password, so they sign in only through single sign-on: removing the link would lock them out. They can set a password themselves first (your picture › Sign-in and security › Set a password), then the link can go."
                    ));
                }
                auth::unlink(&app.store, &who)
            })
            .await;
            match r {
                Some(Ok(())) => send_json(&json!({ "ok": true }), 200),
                Some(Err(why)) => error(400, &why),
                None => error(500, "server error"),
            }
        }
        (["users"] | ["users", "password"], "POST" | "DELETE") => {
            let Some(me) = me.filter(|u| u.owner) else { return Some(error(403, "Only the owner can do that.")) };
            let (reset, deleting) = (path.len() == 2, m == "DELETE");
            let who = q.get("username").cloned().unwrap_or_default();
            // A new or reset password is hashed first, outside the store lock.
            let hash = if deleting {
                None
            } else {
                let password = field(&json, "password");
                match slow(move || auth::hash_new(&password)).await {
                    Some(Ok(h)) => Some(h),
                    Some(Err(why)) => return Some(error(400, &why)),
                    None => return Some(error(500, "server error")),
                }
            };
            let r = blocking(app, move |app| {
                if deleting {
                    if who == me.username {
                        return Err("You can't remove your own account.".to_string());
                    }
                    if app.store.spaces
                        && auth::clean_username(&who).is_ok_and(|name| name == who)
                        && app.store.full(&mounts::account_mount_dir(&who)).symlink_metadata().is_ok()
                    {
                        return Err("Detach and remove the account mount directory before removing this account.".to_string());
                    }
                    // Shared drives first (card 303 D13): the name is retired before anything else, so a
                    // retired.json that can't be written stops the removal with the account still there.
                    crate::drives::retire_name(&app.store, &who).map_err(|e| e.to_string())?;
                    // Their notebooks come to the server owner first; if that can't finish, the account stays.
                    // Card 303 1b: a later step that fails says the drive memberships are already gone.
                    let after = |e: String| format!("{e} Their shared drive memberships were already removed.");
                    spaces::notes_to_owner(&app.store, &who).map_err(|e| after(e.to_string()))?;
                    auth::remove(&app.store, &who).map_err(after)?;
                    // Their folder goes to the owner as "Removed – <username>"; their shares go.
                    let moved = spaces::retire(&app.store, &who).map_err(|e| e.to_string())?;
                    app.rooms.recheck_access();
                    app.rooms.reread_imports();
                    if let Some(to) = &moved {
                        log::note(&app.store, &format!("account {who:?} removed; their folder is now {to:?}"));
                    }
                    Ok(json!({ "ok": true, "folder": moved }))
                } else if reset {
                    // A password set by the owner removes the person's single sign-on link: they
                    // link again themselves if they want it.
                    let u = auth::update_hashed(&app.store, &field(&json, "username"), None, None, hash)?;
                    auth::drop_links(&app.store, &u.username)?;
                    Ok(u.json())
                } else {
                    let hash = hash.unwrap_or_default();
                    auth::add_hashed(&app.store, &field(&json, "username"), &field(&json, "name"), hash).map(|u| {
                        let _ = spaces::ensure_space(&app.store, &u.username);
                        u.json()
                    })
                }
            })
            .await;
            match r {
                Some(Ok(v)) => send_json(&v, 200),
                Some(Err(why)) => error(400, &why),
                None => error(500, "server error"),
            }
        }
        _ => return None,
    })
}
