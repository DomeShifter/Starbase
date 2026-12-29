//! Card 694: removing an account, as the People page asks for it. First what it would do
//! ([`preview`]), then the removal itself ([`remove`]), for the account the owner was shown and by
//! somebody who is still an owner when it happens. What is moved and ended: [`spaces::remove`].

use axum::body::Body;
use axum::http::Response;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io;

use crate::store::{Store, space_of};
use crate::{App, Shared, auth, blocking, drives, error, kept_by_name, log, mounts, notes, photolink, publiclink, send_json, spaces};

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
pub(crate) const BUSY: &str = "Something is being copied or moved from or to their folder. Wait until that is done, then try again.";
pub(crate) const HALF_BACK: &str = "Something is only half put back from their Bin or into their folder, and Starbase can't finish that now: a disk may be away. Nothing was changed. Try again when it is there.";
const NO_FOLDER: &str = "There is no such folder without an account.";
const OWN: &str = "You can't remove your own account.";

/// What to do about a folder of the server that is still under `name`. Docker leaves an empty folder behind for each.
fn still_mounted(name: &str) -> String {
    format!(
        "A server folder is still connected inside {name}'s folder. Take it out of the server's Docker settings, then delete the \
         folder \u{201c}{}\u{201d} in {name}'s folder on the server (only empty folders may be left in it) and try again.",
        mounts::DIRECTORY
    )
}

/// How somebody is called in a sentence.
pub(crate) fn called(user: &auth::User) -> &str {
    if user.name.trim().is_empty() { &user.username } else { user.name.trim() }
}

/// Whether a server folder is still attached under this name.
fn mounted(store: &Store, username: &str) -> bool {
    store.spaces
        && auth::clean_username(username).is_ok_and(|name| name == username)
        && store.full(&mounts::account_mount_dir(username)).symlink_metadata().is_ok()
}

/// The names of people who have no account any more but still have a folder, or something else that
/// is kept by name, for an owner to put away.
fn waiting(app: &App) -> io::Result<Vec<String>> {
    if !app.store.spaces {
        return Ok(Vec::new());
    }
    let mut names = spaces::without_account(&app.store, &photolink::own_folders(&app.store))?;
    names.extend(spaces::unfinished_names(&app.store)?);
    names.sort();
    names.dedup();
    Ok(names)
}

/// `GET /api/users/removal?username=`: what removing them would do. Without a name: the folders
/// that wait to be put away. Changes nothing.
pub(crate) async fn preview(app: &Shared, me: Option<auth::User>, q: &HashMap<String, String>) -> Response<Body> {
    let Some(me) = me.filter(|u| u.owner) else { return error(403, NOT_OWNER) };
    let who = q.get("username").cloned();
    let look = move |app: &App| match &who {
        Some(who) => look(&app.store, who, &me.username),
        None => waiting(app).map(|names| Some(json!({ "folders": names }))),
    };
    match blocking(app, look).await {
        Some(Ok(Some(v))) => send_json(&v, 200),
        Some(Ok(None)) => error(404, "There is no account with that username."),
        Some(Err(e)) => {
            eprintln!("what a removal would do can't be told: {e}");
            if e.kind() == io::ErrorKind::InvalidData {
                return error(503, &format!("{e} Nothing was changed."));
            }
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
        OWN.to_string()
    } else if them.owner {
        CANT.to_string()
    } else if mounted(store, username) {
        still_mounted(called(&them))
    } else {
        String::new()
    };
    if !why.is_empty() {
        v["why"] = json!(why);
        return Ok(Some(v));
    }
    let (ends, left, unread) = drives::without(store, username)?;
    v["notebooks"] = json!(notes::count(store, username)?);
    let albums = photolink::albums_preview(store, username, by)?;
    v["albums"] = json!(albums.albums);
    // Somebody else's, that the owner can't pass on.
    v["album_pictures_left"] = json!(albums.left_out);
    // Their list is damaged: it will be put aside, and no album comes along.
    v["albums_damaged"] = json!(albums.aside.is_some());
    // Shared drives aren't theirs: a link they made there stays and isn't counted (nothing says who made it).
    let (links, in_bin) = publiclink::count_of(store, &publiclink::ids_of_person(store, username)?)?;
    v["links"] = json!(links);
    v["links_in_bin"] = json!(in_bin);
    v["drives"] = json!(ends);
    // Their folders: nothing is known about these, and the removal goes on without them.
    v["drives_unread"] = json!(unread);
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
            let them = auth::users(&app.store).into_iter().find(|u| u.username == who);
            return Err((400, still_mounted(them.as_ref().map_or(&who, called))));
        }
        let gone = spaces::remove(&app.store, &who, &Ask { by: &by, id: id.as_deref(), end_links });
        // Also after an error: the account or some of its access may be gone already.
        app.rooms.recheck_access();
        app.rooms.reread_imports();
        let away = gone?;
        if let Some(to) = &away.folder {
            log::note(&app.store, &format!("account {who:?} removed; their folder is now {to:?}"));
        }
        // Only what was done: the counts of the question before are from an earlier moment.
        let mut told = json!({ "ok": true, "folder": away.folder, "bin_to": away.bins, "notebooks": away.notebooks,
            "albums": away.albums.albums, "album_pictures_left": away.albums.left_out, "albums_names_off": away.albums.names_off,
            "drives_left": away.drives_left,
            "drives_to": away.drives_to.map(|u| json!({ "username": u.username, "name": u.name })) });
        if let Some(message) = away.albums.message() {
            told["message"] = json!(message);
        }
        Ok(told)
    })
    .await;
    answer(done)
}

/// `POST /api/users/removal?folder=`: a folder that waits ([`waiting`]) goes to the owner who asks, or
/// to the one who has the folder already (`to`), as the rest of a removal does it. It never touches an account, and can always be asked again. What
/// can't leave its Bin goes along in the folder (`stayed`); `bin_to` = whose Bins got the rest.
pub(crate) async fn put_away(app: &Shared, me: Option<auth::User>, q: &HashMap<String, String>) -> Response<Body> {
    let Some(me) = me.filter(|u| u.owner) else { return error(403, NOT_OWNER) };
    let name = q.get("folder").cloned().unwrap_or_default();
    let done = blocking(app, move |app| {
        let (store, no) = (&app.store, |e: io::Error| (400, e.to_string()));
        if !auth::users(store).iter().any(|u| u.owner && u.username == me.username) {
            return Err((403, NOT_OWNER.to_string()));
        }
        if !waiting(app).map_err(no)?.contains(&name) {
            return Err((404, NO_FOLDER.to_string()));
        }
        if mounted(store, &name) {
            return Err((400, still_mounted(&name)));
        }
        kept_by_name::whole(store, "transfers.json").map_err(no)?;
        if store.transfers_touch(&name) {
            return Err((409, BUSY.to_string()));
        }
        store.finish_half_back(&name).map_err(|_| (409, HALF_BACK.to_string()))?;
        let away =
            spaces::retire_to(store, &name, &me.username, true).map_err(|e| no(io::Error::other(format!("Not everything is put away yet. {e}"))))?;
        let to = away.to.as_ref().unwrap_or(&me);
        // What is in somebody else's Drive isn't this owner's to read: only who has it, and how much stayed.
        let place = away.folder.as_deref().map(space_of);
        let folder = away.folder.as_ref().filter(|_| place == Some(me.username.as_str()));
        let folder_of = (folder.is_none() && place == Some(to.username.as_str())).then(|| json!({ "username": to.username, "name": to.name }));
        let stayed = match &away.folder {
            Some(at) if folder.is_none() && !away.stayed.is_empty() => {
                spaces::hidden_in_words(&store.full(at).join(".bin")).unwrap_or_else(|_| vec!["what was deleted".into()])
            }
            _ => away.stayed,
        };
        log::note(store, &format!("the folder {name:?} had no account; {:?} has it now ({folder:?}), with {stayed:?} still in its Bin", to.username));
        let mut told = json!({ "ok": true, "to": { "username": to.username, "name": to.name }, "folder": folder, "folder_of": folder_of,
            "bin_to": away.bins, "stayed": stayed,
            "albums": away.albums.albums, "album_pictures_left": away.albums.left_out, "albums_names_off": away.albums.names_off });
        // On its own too: the page lists by itself what stayed. `message` has both, for a page from before that.
        if let Some(about) = away.albums.message() {
            told["albums_message"] = json!(about);
        }
        let mut messages: Vec<String> = away.albums.message().into_iter().collect();
        if !stayed.is_empty() {
            let names: Vec<&str> = stayed.iter().filter_map(|path| path.rsplit('/').next()).collect();
            let at = folder.map(|f| format!(" They are in the hidden folder .bin in \u{201c}{f}\u{201d}.")).unwrap_or_default();
            messages.push(format!("These couldn't be moved out of their Bin and stay deleted: {}.{at}", names.join(", ")));
        }
        if !messages.is_empty() {
            told["message"] = json!(messages.join(" "));
        }
        Ok(told)
    })
    .await;
    answer(done)
}

fn answer(done: Option<Result<Value, Refused>>) -> Response<Body> {
    match done {
        Some(Ok(v)) => send_json(&v, 200),
        Some(Err((status, why))) => error(status, &why),
        None => error(500, "server error"),
    }
}
