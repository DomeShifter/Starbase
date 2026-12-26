//! Card 336 S4b-1: the library and folders arms of `accounts()` (main.rs): which folders a person
//! shows in My files / Drive / Photos, the server's folders given to accounts, the home-screen
//! start fields, link previews, the Bin clean-up state, a person's own picture and word list.
//!
//! These arms moved here unchanged; each family has its own row(s) in the route table (routes.rs,
//! owner `Library`), and `dispatch::route` hands those rows here (card 336 S4b-3b; it was `accounts()`). A request that matches none of these
//! arms gets `None`, exactly as it did from `accounts()`.

use axum::body::Body;
use axum::http::{HeaderMap, Response, header};
use serde_json::{Value, json};
use std::collections::HashMap;

use starbase_spell::own_words::{self, Change, Entry, Take};

use crate::guard::{self, LIMITS, ip_key};
use crate::{Ask, Shared, auth, avatar, blocking, error, linkpreview, mounts, photos, please_sign_in, send_json, start_fields, store, words};

/// `library-folders`, `avatar`, `words`, `library-paths`, `server-folders`, `home-start`,
/// `library-roots`, `link-preview` and `bin-purge`. `me` is the request's person.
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
    ask: Ask,
) -> Option<Response<Body>> {
    let path: Vec<&str> = p.iter().map(String::as_str).collect();
    let on = app.auth;
    Some(match (path.as_slice(), m) {
        (["library-folders"], "POST") => {
            let Some(user) = me else { return Some(error(401, "Sign in first.")) };
            let (Some(files), Some(folder)) = (json.get("my_files"), json["folder"].as_str()) else {
                return Some(error(400, "Choose a folder in My files."));
            };
            let Ok(mount) = serde_json::from_value::<Option<String>>(files.clone()) else {
                return Some(error(400, "Choose a location in My files."));
            };
            let folder = folder.to_string();
            blocking(app, move |a| match mounts::browse(&a.store, &user, mount.as_deref(), &folder) {
                Ok(folders) => send_json(&json!(folders), 200),
                Err(why) if why.kind() == std::io::ErrorKind::InvalidInput => error(400, &why.to_string()),
                Err(_) => error(403, "This folder cannot be browsed."),
            })
            .await
            .unwrap_or_else(|| error(500, "server error"))
        }
        // A person's own picture (avatar.rs): anyone signed in sees anyone's, and each person
        // sets or removes only their own (there is no route that names someone else's).
        (["avatar", ..], _) => {
            let Some(user) = me else { return Some(please_sign_in(app, headers)) };
            let (of, many) = (path.get(1).map(|s| (*s).to_owned()), path.len() > 2);
            // The picture is made first, outside the store's lock (it can take a moment).
            let made = if m == "POST" && of.is_none() {
                let (crop, body) = (avatar::Crop::from_query(q), body.to_vec());
                match crate::lockstat::spawn_blocking(move || avatar::make(&body, crop)).await {
                    Ok(Ok(jpeg)) => Some(jpeg),
                    Ok(Err(why)) => return Some(error(400, &why)),
                    Err(_) => return Some(error(500, "server error")),
                }
            } else {
                None
            };
            let m = m.to_string();
            blocking(app, move |app| {
                let store = &app.store;
                match (m.as_str(), of, made) {
                    _ if many => error(404, "not found"),
                    ("POST", None, Some(jpeg)) => match avatar::keep(store, &user.username, &jpeg) {
                        Ok(()) => send_json(&json!({ "ok": true }), 200),
                        Err(why) => error(500, &why),
                    },
                    ("DELETE", None, _) => {
                        avatar::remove(store, &user.username);
                        send_json(&json!({ "ok": true }), 200)
                    }
                    ("GET", Some(of), _) => {
                        if !auth::users(store).iter().any(|u| u.username == of) {
                            return error(404, "No such person.");
                        }
                        let b =
                            Response::builder().header(header::CACHE_CONTROL, "private, no-cache").header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
                        let made = match avatar::get(store, &of) {
                            Some(jpeg) => b.status(200).header(header::CONTENT_TYPE, "image/jpeg").body(Body::from(jpeg)),
                            None => b.status(204).body(Body::empty()),
                        };
                        made.unwrap_or_else(|_| error(500, "server error"))
                    }
                    _ => error(405, "method not allowed"),
                }
            })
            .await
            .unwrap_or_else(|| error(500, "server error"))
        }
        (["words", ..], _) => {
            // Needs an account: the list belongs to the signed-in person.
            let Some(user) = me else { return Some(please_sign_in(app, headers)) };
            let (rest, user, m) = (path[1..].join("/"), user.username, m.to_string());
            let whose = user.clone();
            let r = blocking(app, move |app| words_call(&app.store, &user, &m, &rest, &json)).await;
            // Every answer says whose words these are, so a page never mixes two people's.
            match r {
                Some(Ok(mut v)) => {
                    v["for"] = whose.into();
                    send_json(&v, 200)
                }
                Some(Err((code, why))) => {
                    let mut v = json!({ "error": why, "for": whose });
                    if why == words::DAMAGED {
                        v["damaged"] = true.into();
                    }
                    send_json(&v, code)
                }
                None => error(500, "server error"),
            }
        }
        (["library-paths", ..], "GET" | "POST" | "PATCH" | "DELETE") => {
            // Each account lists its own Drive and Photos folders and controls them itself. My files
            // is always there and never listed; a list holds only added folders (card 170).
            let Some(user) = me else { return Some(error(401, "Sign in first.")) };
            let mode = (path.get(1) == Some(&"photos-mode")).then(|| json["mode"].as_str().and_then(mounts::PhotosMode::parse));
            let (kind, id) = (path.get(1).and_then(|k| mounts::Kind::parse(k)), path.get(2).map(|id| id.to_string()));
            let m = m.to_string();
            let (folder, label) = (json["path"].as_str().map(str::to_string), json["label"].as_str().map(str::to_string));
            let remove_inside = json["remove_inside"].as_bool().unwrap_or(false);
            let check = json["check"].as_bool().unwrap_or(false);
            let (restore_id, at) = (json["id"].as_str().map(str::to_string), json["at"].as_u64().map(|n| n as usize));
            blocking(app, move |a| {
                let store = &a.store;
                let listed = |user: &auth::User| -> Result<Value, std::io::Error> {
                    let one = |kind| -> Result<Value, std::io::Error> {
                        Ok(json!(mounts::library_paths(store, user, kind)?
                            .into_iter()
                            .map(|(entry, root)| json!({"id": entry.id, "path": entry.path, "label": entry.label, "available": matches!(root, mounts::Root::Available(_))}))
                            .collect::<Vec<_>>()))
                    };
                    Ok(json!({
                        "drive": one(mounts::Kind::Drive)?,
                        "photos": one(mounts::Kind::Photos)?,
                        "photos_mode": mounts::photos_mode(store, user).name(),
                        "photos_only": one(mounts::Kind::PhotosOnly)?,
                    }))
                };
                let done = match (m.as_str(), kind, id, mode) {
                    ("GET", None, None, None) => return listed(&user).map_or_else(|e| error(403, &e.to_string()), |v| send_json(&v, 200)),
                    ("POST", None, None, Some(mode)) => mode
                        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "Send {\"mode\": \"all\"} or {\"mode\": \"only\"}."))
                        .and_then(|mode| mounts::set_photos_mode(store, &user, mode))
                        .map(|_| None),
                    // Card 170: `"check": true` runs the same rules without saving (the picker asks on every pick).
                    ("POST", Some(kind), check_id, None) if check => folder
                        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "Send {\"path\": …}."))
                        .and_then(|f| mounts::check_only(store, &user, kind, check_id.as_deref(), &f))
                        .map(|_| None),
                    ("POST", Some(kind), None, None) => folder
                        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "Send {\"path\": ...}."))
                        .and_then(|f| {
                            let label = label.as_deref().unwrap_or("");
                            mounts::add_path_with_options(store, &user, kind, mounts::Add { path: &f, label, remove_inside, id: restore_id.as_deref(), at })
                        })
                        .map(Some),
                    ("PATCH" | "POST", Some(kind), Some(id), None) => {
                        mounts::update_path_with_options(store, &user, kind, &id, folder.as_deref(), label.as_deref(), remove_inside).map(Some)
                    }
                    ("DELETE", Some(kind), Some(id), None) => mounts::remove_path(store, &user, kind, &id).map(|_| None),
                    _ => return error(404, "not found"),
                };
                match done {
                    Ok(changed) => {
                        // Photos follow the list: new folders are scanned, removed ones are only hidden.
                        if !check && (mode.is_some() || kind.is_some_and(mounts::Kind::photos))
                            && let Some(service) = photos::service(store)
                        {
                            service.request_scan(&user.username, true, true);
                        }
                        listed(&user).map_or_else(
                            |e| error(500, &e.to_string()),
                            |mut v| {
                                if let Some(changed) = changed {
                                    v["entry"] = json!(changed.entry);
                                    v["removed"] = json!(changed.removed.iter().map(|(at, e)| json!({"id": e.id, "path": e.path, "label": e.label, "at": at})).collect::<Vec<_>>());
                                }
                                send_json(&v, 200)
                            },
                        )
                    }
                    Err(why) => match (why.kind(), mounts::refusal(&why)) {
                        (std::io::ErrorKind::AlreadyExists, Some(r)) => send_json(
                            &json!({"error": why.to_string(), "would_remove": r.would_remove.iter().map(|e| json!({"id": e.id, "path": e.path, "label": e.label})).collect::<Vec<_>>()}),
                            409,
                        ),
                        (std::io::ErrorKind::InvalidInput, Some(r)) => send_json(&json!({"error": why.to_string(), "inside": r.inside}), 400),
                        (std::io::ErrorKind::InvalidInput, None) => error(400, &why.to_string()),
                        (std::io::ErrorKind::NotFound, _) => error(404, &why.to_string()),
                        (std::io::ErrorKind::PermissionDenied, _) => error(403, &why.to_string()),
                        _ => error(500, "server error"),
                    },
                }
            })
            .await
            .unwrap_or_else(|| error(500, "server error"))
        }
        (["server-folders", ..], "GET" | "POST" | "DELETE") => {
            // Card 116: the owner gives the folders the server was given (bind mounts at
            // <account>/starbase-mounts/<name>) to their accounts. `notice`: anyone's own one-time note.
            let Some(user) = me else { return Some(error(401, "Sign in first.")) };
            let notice = path.get(1) == Some(&"notice");
            if !notice && !user.owner {
                return Some(error(403, "Only the owner of this server can give out server folders."));
            }
            let m = m.to_string();
            let folder = json["path"].as_str().map(str::to_string);
            let access = json["access"].as_str().unwrap_or("change").to_string();
            // Card 116 step 3: one folder can go to several accounts ("to" / "from" an account).
            let to = json["to"].as_str().map(str::to_string);
            let from = json["from"].as_str().map(str::to_string);
            // Card 447: Remove on a row that said Missing.
            let missing = json["missing"].as_bool() == Some(true);
            blocking(app, move |a| {
                let store = &a.store;
                // Never one inside a shared drive, as in the backup settings: its name is for members.
                let given_out = |f: &mounts::ServerFolder| !crate::sharing::drive_top(&f.path);
                let listed = || send_json(&json!({"folders": mounts::server_folders(store).into_iter().filter(given_out).collect::<Vec<_>>()}), 200);
                let done = match (m.as_str(), notice, folder) {
                    ("GET", true, _) => return send_json(&json!({"folders": mounts::notices(store, &user.username)}), 200),
                    ("DELETE", true, _) => mounts::clear_notices(store, &user.username).map(|_| ()),
                    ("GET", false, _) => return listed(),
                    ("POST", false, Some(f)) => mounts::give_folder(store, &f, &access, &user.username, to.as_deref()).map(|_| ()),
                    ("DELETE", false, Some(f)) if missing => mounts::take_missing_folder(store, &f, from.as_deref()),
                    ("DELETE", false, Some(f)) => mounts::take_folder(store, &f, from.as_deref()),
                    _ => return error(400, "Send {\"path\": ...}."),
                };
                match done {
                    Ok(()) if notice => send_json(&json!({"folders": []}), 200),
                    Ok(()) => listed(),
                    Err(why) => match why.kind() {
                        std::io::ErrorKind::InvalidInput => error(400, &why.to_string()),
                        std::io::ErrorKind::NotFound => error(404, "That isn't one of the server's folders."),
                        std::io::ErrorKind::AlreadyExists => error(409, &why.to_string()),
                        _ if store::failed_reads::is_not_saved(&why) => error(503, &why.to_string()),
                        _ => error(500, "server error"),
                    },
                }
            })
            .await
            .unwrap_or_else(|| error(500, "server error"))
        }
        // Card 312 S5b: what the home screen needs to open Photos (whose space, the library roots),
        // the same fields /api/files gives (`start_fields`) without the file tree, so Photos starts
        // before the full list is there. Same sign-in as /api/files; no accounts: no fields, as there.
        (["home-start"], "GET") => {
            let Some(user) = me else {
                return Some(if on { please_sign_in(app, headers) } else { send_json(&json!({}), 200) });
            };
            blocking(app, move |a| send_json(&Value::Object(start_fields(&a.store, &user)), 200)).await.unwrap_or_else(|| error(500, "server error"))
        }
        (["library-roots"], "GET" | "PUT") => {
            let Some(user) = me else { return Some(error(401, "Sign in first.")) };
            let update = if m == "PUT" {
                let parsed = json.get("my_files").zip(json.get("photos")).and_then(|(files, photos)| {
                    Some((
                        serde_json::from_value::<Option<String>>(files.clone()).ok()?,
                        serde_json::from_value::<Option<mounts::PhotosChoice>>(photos.clone()).ok()?,
                    ))
                });
                let Some(parsed) = parsed else { return Some(error(400, "Choose both My files and Photos.")) };
                Some(parsed)
            } else {
                None
            };
            blocking(app, move |a| {
                if let Some((files, photos)) = update {
                    if let Err(why) = mounts::set_roots(&a.store, &user, files.as_deref(), photos) {
                        let status = if why.kind() == std::io::ErrorKind::InvalidInput { 400 } else { 500 };
                        return error(status, &why.to_string());
                    }
                    if let Some(service) = photos::service(&a.store) {
                        service.request_scan(&user.username, true, true);
                    }
                }
                send_json(&mounts::settings(&a.store, &user), 200)
            })
            .await
            .unwrap_or_else(|| error(500, "server error"))
        }
        (["link-preview", "settings"], "GET" | "POST") => {
            // Anyone signed in may read it (the card asks); only the owner changes it.
            let posting = m == "POST";
            if (on && me.is_none()) || (posting && on && me.as_ref().is_none_or(|u| !u.owner)) {
                return Some(error(403, "Only the owner can do that."));
            }
            let want = json.get("on").and_then(Value::as_bool).unwrap_or(false);
            let r =
                blocking(app, move |app| if posting { auth::set_link_preview(&app.store, want) } else { Ok(auth::link_preview(&app.store)) }).await;
            match r {
                Some(Ok(on)) => send_json(&json!({ "on": on }), 200),
                Some(Err(why)) => error(400, &why),
                None => error(500, "server error"),
            }
        }
        (["link-preview"] | ["link-preview", "image"], "GET") => {
            if on && me.is_none() {
                return Some(error(401, "Sign in first."));
            }
            let url = q.get("url").cloned().unwrap_or_default();
            if url.len() > 2048 {
                return Some(error(400, "That address is too long."));
            }
            let enabled = blocking(app, |app| auth::link_preview(&app.store)).await.unwrap_or(false);
            if path.len() == 2 {
                let kind = q.get("kind").cloned().unwrap_or_default();
                let got = if enabled { crate::lockstat::spawn_blocking(move || linkpreview::image(&url, &kind)).await.ok().flatten() } else { None };
                return Some(match got {
                    Some(b) => Response::builder()
                        .status(200)
                        .header(header::CONTENT_TYPE, "image/png")
                        .header(header::CACHE_CONTROL, "private, max-age=86400")
                        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
                        .body(Body::from(b))
                        .unwrap(),
                    None => error(404, "no picture"),
                });
            }
            if !enabled {
                return Some(send_json(&json!({ "state": "off" }), 200));
            }
            let who = me.as_ref().map_or_else(|| ip_key("link-preview", ask.ip), |u| format!("link-preview:{}", u.username));
            if !LIMITS.take(&who, guard::LINK_PREVIEW_USER) {
                return Some(send_json(&json!({ "state": "busy" }), 200));
            }
            let v = crate::lockstat::spawn_blocking(move || linkpreview::preview(&url)).await.unwrap_or_else(|_| json!({ "state": "none" }));
            send_json(&v, 200)
        }
        // The hourly Bin clean-up (card 148 step 0), owner only: GET its state (`paused` after a
        // clock jump, `now` = server time), POST resumes it. Settings > Storage shows these in a later step.
        (["bin-purge"], "GET" | "POST") => {
            if me.as_ref().is_none_or(|u| !u.owner) {
                return Some(error(403, "Only the owner can do that."));
            }
            let posting = m == "POST";
            let r = blocking(app, move |app| {
                let st = if posting { app.store.resume_purge().map(|()| app.store.purge_status()) } else { Ok(app.store.purge_status()) };
                // The server's own time, shown next to Resume (a clock still wrong is visible).
                st.map(|mut st| {
                    st.insert("now".into(), json!(store::now() as i64));
                    st
                })
            })
            .await;
            match r {
                Some(Ok(st)) => send_json(&Value::Object(st), 200),
                Some(Err(e)) => error(500, &e.to_string()),
                None => error(500, "server error"),
            }
        }
        _ => return None,
    })
}

/// One call of `/api/words` (words.rs) for the signed-in `user`.
fn words_call(store: &store::Store, user: &str, m: &str, rest: &str, body: &Value) -> Result<Value, words::Refused> {
    let parts = |w: own_words::Words| {
        let (list, more) = own_words::to_parts(&w);
        json!({ "words": list, "more": more })
    };
    // A change can name the account it belongs to. (The page's header is looked at before this, in
    // page_person.rs.)
    let mine = || match body["for"].as_str() {
        Some(who) if who != user => Err((409, "Someone else is signed in now, so your dictionary was not changed.".to_string())),
        _ => Ok(()),
    };
    match (rest, m) {
        ("", "GET") => words::list(store, user).map(parts),
        ("new", "POST") => mine().and_then(|()| words::start_again(store, user)).map(|(w, made)| {
            let mut v = parts(w);
            v["made"] = json!(made);
            v
        }),
        ("change", "POST") => {
            mine()?;
            let wrong = || (400, "Send {\"for\": …, \"remove\": [...], \"add\": [...]}.".to_string());
            let part = |name: &str| match &body[name] {
                Value::Null => Ok(&[][..]),
                v => v.as_array().map(Vec::as_slice).ok_or_else(wrong),
            };
            let remove = part("remove")?.iter().map(Take::from_json).collect::<Option<_>>().ok_or_else(wrong)?;
            let add = part("add")?.iter().map(Entry::from_json).collect::<Option<_>>().ok_or_else(wrong)?;
            words::change(store, user, &Change { remove, add }).map(|(w, did)| {
                let mut v = parts(w);
                v["did"] = did.to_json();
                v
            })
        }
        ("", "POST") => words::add(store, user, body["word"].as_str().unwrap_or_default()).map(parts),
        ("import", "POST") => {
            let list = body["words"].as_array().ok_or((400, "Send {\"words\": [...]}.".to_string()))?;
            let list: Vec<String> = list.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
            words::import(store, user, &list).map(|(w, added)| {
                let mut v = parts(w);
                v["added"] = added.into();
                v
            })
        }
        // Pages of card 632, and those from before it.
        ("remove", "POST") => words::remove(store, user, body["word"].as_str().unwrap_or_default()).map(parts),
        (w, "DELETE") if !w.is_empty() => words::remove(store, user, w).map(parts),
        _ => Err((405, "method not allowed".to_string())),
    }
}
