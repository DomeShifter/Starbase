//! Card 694: removing an account, as the People page asks for it. First what it would do
//! ([`preview`]), then the removal itself ([`remove`]), for the account the owner was shown and by
//! somebody who is still an owner when it happens. What is moved and ended: [`spaces::remove`].

use axum::body::Body;
use axum::http::Response;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io;

use crate::store::Store;
use crate::{Shared, auth, blocking, drives, error, kept_by_name, log, mounts, notes, publiclink, send_json, spaces};

/// What the owner decided about it.
pub(crate) struct Ask<'a> {
    /// The owner who removes: their files and notebooks go to them.
    pub by: &'a str,
    /// The account that was shown (`auth::id_of`); `None` from a page from before card 694.
    pub id: Option<&'a str>,
    /// Their public links stop working. Not said: the links stay, as before card 694.
    pub end_links: bool,
}

/// A refusal: the status and what to tell the owner.
pub(crate) type Refused = (u16, String);

pub(crate) const NOT_OWNER: &str = "Only the owner can do that.";
pub(crate) const SOMEBODY_ELSE: &str = "Somebody else has this username now.";
pub(crate) const CANT: &str = "That person can't be removed.";
const OWN: &str = "You can't remove your own account.";
const MOUNTED: &str = "Detach and remove the account mount directory before removing this account.";

/// Whether a server folder is still attached under this name.
fn mounted(store: &Store, username: &str) -> bool {
    store.spaces
        && auth::clean_username(username).is_ok_and(|name| name == username)
        && store.full(&mounts::account_mount_dir(username)).symlink_metadata().is_ok()
}

/// `GET /api/users/removal?username=`: what removing them would do. Changes nothing.
pub(crate) async fn preview(app: &Shared, me: Option<auth::User>, q: &HashMap<String, String>) -> Response<Body> {
    let Some(me) = me.filter(|u| u.owner) else { return error(403, NOT_OWNER) };
    let who = q.get("username").cloned().unwrap_or_default();
    match blocking(app, move |app| look(&app.store, &who, &me.username)).await {
        Some(Ok(Some(v))) => send_json(&v, 200),
        Some(Ok(None)) => error(404, "There is no account with that username."),
        Some(Err(e)) => {
            eprintln!("what a removal would do can't be told: {e}");
            error(503, "What they have can't be read just now, so nothing can be said about it. Nothing was changed. Try again.")
        }
        None => error(500, "server error"),
    }
}

/// The counts, or why they can't be removed (then no counts). Whatever can't be read is an error,
/// never "none". `None`: no such account.
fn look(store: &Store, username: &str, by: &str) -> io::Result<Option<Value>> {
    let all = auth::accounts(&kept_by_name::whole(store, "users.json")?);
    let Some(them) = all.iter().find(|u| u.get("username").and_then(Value::as_str) == Some(username)) else { return Ok(None) };
    let (id, them) = (auth::id_of(them), auth::to_user(them));
    let mut v = json!({ "username": username, "name": them.name, "id": id });
    let why = if username == by {
        OWN
    } else if them.owner {
        CANT
    } else if mounted(store, username) {
        MOUNTED
    } else {
        ""
    };
    if !why.is_empty() {
        v["why"] = json!(why);
        return Ok(Some(v));
    }
    let (ends, left) = drives::without(store, username)?;
    v["notebooks"] = json!(notes::count(store, username)?);
    // Shared drives aren't theirs: a link they made there stays and isn't counted (nothing says who made it).
    let (links, in_bin) = publiclink::count_of(store, &publiclink::ids_of_person(store, username)?)?;
    v["links"] = json!(links);
    v["links_in_bin"] = json!(in_bin);
    v["drives"] = json!(ends);
    // Drives with nobody left go to the first owner, whoever removes the account (drives.rs).
    let first = all.iter().map(auth::to_user).find(|u| u.owner);
    v["drives_left"] = json!({ "names": left, "to": first.as_ref().map(|u| &u.username), "to_name": first.as_ref().map(|u| &u.name) });
    Ok(Some(v))
}

/// `DELETE /api/users?username=&id=&links=keep|end`.
pub(crate) async fn remove(app: &Shared, me: &auth::User, q: &HashMap<String, String>) -> Response<Body> {
    let end_links = match q.get("links").map(String::as_str) {
        None | Some("keep") => false,
        Some("end") => true,
        Some(_) => return error(400, "Say links=keep or links=end."),
    };
    let (who, id, by) = (q.get("username").cloned().unwrap_or_default(), q.get("id").cloned(), me.username.clone());
    let done = blocking(app, move |app| {
        if who == by {
            return Err((400, OWN.to_string()));
        }
        if mounted(&app.store, &who) {
            return Err((400, MOUNTED.to_string()));
        }
        let gone = spaces::remove(&app.store, &who, &Ask { by: &by, id: id.as_deref(), end_links });
        // Also after an error: the account or some of its access may be gone already.
        app.rooms.recheck_access();
        app.rooms.reread_imports();
        let folder = gone?;
        if let Some(to) = &folder {
            log::note(&app.store, &format!("account {who:?} removed; their folder is now {to:?}"));
        }
        Ok(json!({ "ok": true, "folder": folder }))
    })
    .await;
    match done {
        Some(Ok(v)) => send_json(&v, 200),
        Some(Err((status, why))) => error(status, &why),
        None => error(500, "server error"),
    }
}
