//! The access check every files, folders and Bin request passes before the store answers it. It runs
//! after the sign-in is worked out (main.rs `handle_inner`) and before [`store::Store::route`]; the rule
//! each request is judged by is its row in routes.rs.

use std::collections::HashMap;

use axum::body::Body;
use axum::http::Response;
use serde_json::{Value, json};

use crate::{
    Shared, activity, auth, blocking, drives, error, hidepath, imports, mounts, photos, place, routes, send_json, sharenotices, sharing, spaces,
    store,
};

/// Checks a files/folders/bin request against what the person may do, fills in where things go
/// by default (their own folder), and answers sharing and star requests itself. Returns the
/// query to use and who asks ([`store::Caller`], the store's only word on it), or the answer to send.
///
/// Card 336 S5: it refuses what it does not know. A request whose route-table row names no rule, or
/// that no arm below judges, stops here; what only the server may say (`who`, `refused`,
/// `can_restore`) and `space` are taken out of what the caller sent before any rule runs; only the Bin's
/// rule then looks at the `space` they asked for.
pub(crate) async fn gate(
    app: &Shared,
    m: &str,
    p: &[String],
    mut q: HashMap<String, String>,
    me: Option<auth::User>,
    body: &[u8],
) -> Result<(HashMap<String, String>, store::Caller), Response<Body>> {
    let Some(rule) = routes::gate(m, p) else { return Err(error(404, "not found")) };
    // Read by the Bin's arm alone, which checks it; no other arm looks at it.
    let asked_space = q.remove("space");
    for k in ["who", "refused", "can_restore"] {
        q.remove(k);
    }
    let mut by = store::Caller::default();
    if !app.auth {
        // Card 310: with sign-in off the place route still answers (one space, "My files").
        if m == "GET" && p.len() == 3 && p[0] == "files" && p[2] == "place" {
            let id = p[1].clone();
            let r = blocking(app, move |app| {
                let a = sharing::Access::new(&app.store, false, None);
                match a.file_paths.get(&id) {
                    Some(path) => send_json(&place::describe(&app.store, &a, path, sharing::Role::Owner), 200),
                    None => error(404, "File not found."),
                }
            })
            .await;
            return Err(r.unwrap_or_else(|| error(503, "busy")));
        }
        // One person with no name, and everything is theirs: nothing refused, and they may restore.
        by.refused = Some(Default::default());
        by.can_restore = true;
        return Ok((q, by));
    }
    let Some(me) = me else { return Err(error(401, "please sign in")) };
    let (p, m) = (p.to_vec(), m.to_string());
    let json: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let r = blocking(app, move |app| -> Result<(HashMap<String, String>, store::Caller), Response<Body>> {
        use sharing::{Item, Role};
        let store = &app.store;
        let _ = spaces::ensure_space(store, &me.username);
        // Card 312 S2: the kept view, not a new build per request (a walk of every id, 100-200 ms
        // on a big library). It is keyed on the access count and the mount table, so a share,
        // member, account or move saved before this request is already in it.
        let a = sharing::Access::cached(store, true, Some(&me), false);
        let need = |have: Role, want: Role| -> Result<(), Response<Body>> {
            if have >= want {
                Ok(())
            } else if have == Role::None {
                Err(error(403, "You don't have access to that."))
            } else if want == Role::Owner {
                Err(error(403, "Only its owner can do that."))
            } else if have == Role::Comment {
                Err(error(403, "You can only comment on that."))
            } else {
                Err(error(403, "You can only view that."))
            }
        };
        let home = me.username.clone();
        // Who started a transfer job (Move/Copy across disks): only they see and cancel it.
        by.who = home.clone();
        let rest: Vec<&str> = p.iter().map(String::as_str).collect();
        let path_q = |q: &HashMap<String, String>, k: &str| store::rel(q.get(k).map(String::as_str)).map_err(|b| error(b.code, &b.msg));
        match (rest.as_slice(), m.as_str()) {
            (["files"], "GET") => {}
            // An upload in pieces (card 193) is checked as an upload when it starts...
            (["files"], "POST") | (["files", "uploads"], "POST") => {
                let mut folder = path_q(&q, "folder")?;
                if folder.is_empty() {
                    folder = home.clone();
                }
                need(a.folder_role(&folder), Role::Edit)?;
                // A picture put into My files under "all of My files" (card 170) shows in the
                // Library straight away (card 181 V1): Photos is switched on for that folder,
                // as opening it would, instead of the upload staying unread until then.
                if q.get("name").is_some_and(|n| photos::media_of(n).is_some_and(|(_, ok)| ok))
                    && mounts::photos_whole_space(store, &me, &folder)
                    && let Some(svc) = photos::service(store)
                    && !svc.covers_own(&folder)
                {
                    // A switch made only for a share is not hers: hers takes it over (card 292).
                    let _ = svc.enable(&folder, &me.username);
                }
                q.insert("folder".into(), folder);
            }
            // Many files as one job (card 189): every id checked here with this one Access. One the
            // person may not change, or one that is gone, fails alone with its reason (the job
            // reports it); the rest go on. `refused` is set only here.
            (["files", "batch"], "POST") => {
                let mut refused = serde_json::Map::new();
                // A move (slice 4): every item's folder too, as one Move checks it.
                let (move_ids, moves) = if json["op"] == "move" { store::batch_move_items(&json) } else { Default::default() };
                let ids: Vec<&str> = if json["op"] == "move" {
                    move_ids.iter().map(String::as_str).collect()
                } else {
                    json["ids"].as_array().into_iter().flatten().filter_map(Value::as_str).collect()
                };
                for id in ids {
                    // Card 303 review 4: a drive file one is not in is judged as a made-up id
                    // (the same rule as sharing::hide_unseen_ids for path and query ids), and if
                    // that passes it fails as a made-up id does in the job, under the asked id.
                    let unseen = sharing::unseen_drive_file(store, Some(&me), id);
                    let fake = if unseen { sharing::no_file_id(store, id) } else { id.to_string() };
                    let role = a.file_role(&fake);
                    if role < Role::Edit {
                        let why =
                            if role == Role::None { "There is no such file, or you don't have access to it." } else { "You can only view that." };
                        refused.insert(id.to_string(), json!(why));
                        continue;
                    }
                    let gone = || json!("It is no longer there.");
                    let Some(folder) = moves.get(id).and_then(|m| m["folder"].as_str()) else {
                        if unseen {
                            refused.insert(id.to_string(), gone());
                        }
                        continue;
                    };
                    let path = a.file_paths.get(&fake).cloned().unwrap_or_default();
                    let why = match store::rel(Some(folder)) {
                        Err(_) => Some("There is no such folder."),
                        Ok(f) if a.folder_role(&f) < Role::Edit => Some("You can't add files to that folder."),
                        // Into someone else's folder: it becomes theirs, so only its owner may.
                        Ok(f) if store::space_of(&f) != store::space_of(&path) && role < Role::Owner => {
                            Some("Only its owner can move it into someone else's folder.")
                        }
                        // Card 303 S2: shared drive rules (the refusal only). Shares end when the
                        // move lands, in the store (sharing::after_move_landed, I2).
                        Ok(f) => a.file_move(&path, &f),
                    };
                    if let Some(why) = why {
                        refused.insert(id.to_string(), json!(why));
                    } else if unseen {
                        refused.insert(id.to_string(), gone());
                    }
                }
                by.refused = Some(refused);
                // Restore-many (card 189 slice 3): names in the person's own Bin, as `bin/restore`.
                if json["op"] == "restore" {
                    by.space = home.clone();
                }
            }
            // Status and cancel: only the person who started the job (`who`, set above).
            (["files", "batch", ..], _) => {}
            // ...and each piece again (access taken away meanwhile stops it). Only the person who
            // started it may add to it (`who`, set above; store/uploads.rs).
            // The list of one's own unfinished uploads (card 193 S4): `who` (set above) filters it.
            (["files", "uploads"], "GET") => {}
            (["files", "uploads", id], _) => {
                if let Some(folder) = store.upload_folder(id) {
                    need(a.folder_role(&folder), Role::Edit)?;
                }
            }
            (["files", id, sub @ ..], _) => {
                let mut role = a.file_role(id);
                let mut path = a.file_paths.get(*id).cloned().unwrap_or_default();
                // Card 303 S2 (I9, index lag): a file moved by hand on the NAS still has its old
                // stored path; it is judged where `path_of` finds it now. In a drive I'm not in:
                // no such file (the server owner too); in one I'm in: my member role there.
                if !path.is_empty() && store.safe_file(&path).is_none() {
                    match sharing::Access::path_for(store, true, Some(&me), id) {
                        None => return Err(error(404, "no such file")),
                        Some(now) if a.in_drive(&now) => {
                            role = a.folder_role(&now);
                            path = now;
                        }
                        _ => {}
                    }
                }
                // Card 303 8b: the server owner holds Owner on an id the index does not list for
                // them (a drive they are not in, or no file at all). Refuse it like a missing
                // file, so they cannot share, mark or read members' files or learn that one exists.
                if path.is_empty() && role > Role::None {
                    return Err(error(404, "no such file"));
                }
                match (sub, m.as_str()) {
                    ([], "GET") => {
                        need(role, Role::View)?;
                        let _ = spaces::note_opened(store, &me, id);
                    }
                    // Viewers see the history and preview versions (James 2026-11-30, card 151);
                    // only editors name or restore. `can_restore` is set here, never from the request.
                    (["versions", ..] | ["history"], "GET") => {
                        need(role, Role::View)?;
                        by.can_restore = role >= Role::Edit;
                    }
                    (["versions", _, "name" | "restore"], "POST") => need(role, Role::Edit)?,
                    ([], "PUT") | (["rename"], "POST") | ([], "DELETE") => need(role, Role::Edit)?,
                    // Card 148 step 2f: a Kanban card's Bin ops: editors bin and restore; delete forever
                    // is the owner's (the store also checks it is the caller's own space).
                    (["kanban", _, "bin" | "restore"], "POST") => need(role, Role::Edit)?,
                    (["kanban", _, "forget"], "POST") => need(role, Role::Owner)?,
                    // Card 340 S2d: a `.doc`/`.rtf`'s first Save in Docs (`docx`) is a copy too: it
                    // goes beside the original only when the person may add files there, else into
                    // their own folder; a folder they picked must take new files.
                    (["copy"] | ["docx"], "POST") => {
                        need(role, Role::View)?;
                        let parent = store::parent_of(&path);
                        let target = match q.get("folder") {
                            Some(f) => store::rel(Some(f)).map_err(|b| error(b.code, &b.msg))?,
                            None if a.folder_role(&parent) >= Role::Edit && !parent.is_empty() => parent,
                            None => home.clone(),
                        };
                        need(a.folder_role(&target), Role::Edit)?;
                        q.insert("folder".into(), target);
                    }
                    (["move"], "POST") => {
                        let target = path_q(&q, "folder")?;
                        need(a.folder_role(&target), Role::Edit)?;
                        // Into someone else's folder: it becomes theirs, so only its owner may.
                        need(role, if store::space_of(&target) == store::space_of(&path) { Role::Edit } else { Role::Owner })?;
                        // Card 303 S2: shared drive rules (the refusal only). Shares end when the
                        // move lands, under the store lock (sharing::after_move_landed, I2).
                        if let Some(why) = a.file_move(&path, &target) {
                            return Err(error(403, why));
                        }
                    }
                    // Activity: anyone who can see the file may read what happened to it.
                    (["activity"], "GET") => {
                        need(role, Role::View)?;
                        // Card 252: a folder it was moved to that this person can't see is not named.
                        let mut all = activity::list(store, id);
                        activity::hide_moves(&mut all, |f| hidepath::shown_folder(store, Some(&me), f));
                        return Err(send_json(&all, 200));
                    }
                    // Card 310: where the file is, in this person's own words (place.rs); the
                    // 252 layer swaps each crumb's `folder` for a stand-in on the way out.
                    (["place"], "GET") => {
                        // A file id is never a path: `..`, `.` or a slash is a bad request.
                        if id.is_empty() || id.contains(['.', '/', '\\']) {
                            return Err(error(400, "That is not a file id."));
                        }
                        need(role, Role::View)?;
                        return Err(send_json(&place::describe(store, &a, &path, role), 200));
                    }
                    (["sharing"], "GET") => {
                        need(role, Role::View)?;
                        let mut reply = sharing::describe(store, Item::File(id), &path, role);
                        // Card 177 B4: a file inside a folder being moved: editors pause and say so.
                        if store.moving_to(&path).is_some() {
                            reply["moving"] = json!(true);
                        }
                        return Err(send_json(&reply, 200));
                    }
                    // "@Name" in a comment: the people named who may open the file get a marker.
                    (["mentions"], "POST") => {
                        need(role, Role::Comment)?;
                        let named: Vec<String> = json
                            .get("users")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .filter_map(|u| u.as_str().map(str::to_string))
                            .take(20)
                            .collect();
                        let (mut recorded, mut no_access) = (Vec::new(), Vec::new());
                        for u in named {
                            if u == me.username {
                                continue;
                            }
                            let Some(user) = auth::users(store).into_iter().find(|x| x.username == u) else { continue };
                            if sharing::file_role(store, true, Some(&user), id) >= Role::View {
                                let _ = spaces::note_mention(store, &u, id, &me.username);
                                recorded.push(u);
                            } else {
                                no_access.push(u);
                            }
                        }
                        return Err(send_json(&json!({ "recorded": recorded, "no_access": no_access }), 200));
                    }
                    // Anyone who can change it may share it; the rules are in sharing::update (card 159).
                    (["sharing"], "POST") => {
                        need(role, Role::View)?;
                        if let Err(b) = store.not_busy(&path) {
                            return Err(error(409, &place::worded_for(&a, b).msg));
                        }
                        return Err(match sharenotices::update_and_tell(store, Item::File(id), &path, &json, role, &me.username) {
                            Ok(skipped) => send_json(&sharing::saved(store, Item::File(id), &path, role, skipped), 200),
                            Err((code, why)) => error(code, &why),
                        });
                    }
                    // External content (IMAGE pictures from the web): blocked in files that
                    // aren't the person's own until they allow it (docs/privacy.md).
                    (["external"], "GET") => {
                        need(role, Role::View)?;
                        let own = store::space_of(&path) == home && spaces::last_change(store, id).is_none_or(|(by, _)| by == home);
                        return Err(send_json(&json!({ "allowed": spaces::external_allowed(store, &me, id, own) }), 200));
                    }
                    (["external"], "POST") => {
                        need(role, Role::View)?;
                        let on = json.get("allow").and_then(Value::as_bool).unwrap_or(false);
                        return Err(match spaces::set_external(store, &me, id, on) {
                            Ok(()) => send_json(&json!({ "allowed": on }), 200),
                            Err(e) => error(500, &e.to_string()),
                        });
                    }
                    // IMPORTRANGE: which sources this file may import from (and who allowed
                    // each); POST {source}: allow one. Only someone who can edit this file and
                    // can at least view the source may (docs/privacy.md).
                    (["imports"], "GET") => {
                        need(role, Role::View)?;
                        let list: Vec<Value> = imports::allows(store, id).into_iter().map(|(s, by)| json!({ "source": s, "by": by })).collect();
                        return Err(send_json(&json!({ "allowed": list }), 200));
                    }
                    (["imports"], "POST") => {
                        need(role, Role::Edit)?;
                        let text = json.get("source").and_then(Value::as_str).unwrap_or_default();
                        let Some(source) = imports::may_allow(store, &me, id, text) else {
                            return Err(error(404, "File not found or you can't open it."));
                        };
                        return Err(match imports::set_allowed(&app.imports, store, id, &source, &me.username) {
                            Ok(()) => {
                                app.rooms.refresh_imports(id, &source);
                                send_json(&json!({ "allowed": true, "source": source }), 200)
                            }
                            Err(e) => error(500, &e.to_string()),
                        });
                    }
                    (["star"], "POST") => {
                        need(role, Role::View)?;
                        let on = json.get("on").and_then(Value::as_bool).unwrap_or(true);
                        return Err(match spaces::set_star(store, &me, &format!("f:{id}"), on) {
                            Ok(()) => send_json(&json!({ "ok": true }), 200),
                            Err(e) => error(500, &e.to_string()),
                        });
                    }
                    _ => need(role, Role::Owner)?,
                }
            }
            (["folders", sub @ ..], _) => {
                let mut path = path_q(&q, "path")?;
                match (sub, m.as_str()) {
                    ([], "POST") => {
                        if path.is_empty() {
                            path = home.clone();
                            q.insert("path".into(), path.clone());
                        }
                        need(a.folder_role(&path), Role::Edit)?;
                    }
                    (["rename"], "POST") | ([], "DELETE") => {
                        need(a.folder_role(&path), Role::Edit)?;
                        // Card 303 S2 (I8): only the drive routes act on a drive's own folder.
                        if a.drive_fixed(&path) {
                            return Err(error(403, sharing::DRIVE_FIXED));
                        }
                        if sub == ["rename"]
                            && let Some(why) = a.not_listed(&path)
                        {
                            return Err(error(403, why));
                        }
                    }
                    (["move"], "POST") => {
                        let to = path_q(&q, "to")?;
                        need(a.folder_role(&to), Role::Edit)?;
                        need(a.folder_role(&path), if store::space_of(&to) == store::space_of(&path) { Role::Edit } else { Role::Owner })?;
                        // Card 303 S2: shared drive rules (the refusal only). Shares end when the
                        // move lands, under the store lock (sharing::after_move_landed, I2).
                        if let Some(why) = a.drive_move(&path, &to) {
                            return Err(error(403, why));
                        }
                    }
                    (["copy"], "POST") => {
                        need(a.folder_role(&path), Role::View)?;
                        if !q.contains_key("to") {
                            q.insert("to".into(), home.clone());
                        }
                        let to = path_q(&q, "to")?;
                        need(a.folder_role(&to), Role::Edit)?;
                        if let Some(why) = a.takes_unseen_drive(&path, &to) {
                            return Err(error(403, why));
                        }
                    }
                    (["sharing" | "star" | "colour"], _) => {
                        // Card 356 S1b (and 303 1b for drives): a folder I can't see answers exactly like one
                        // that doesn't exist, through the one folder check.
                        let found = a.folder_for(sharing::FolderBy::Path(&path), Role::View);
                        let sharing::Folder { id, role, .. } = found.map_err(|sharing::NotFound(why)| error(404, why))?;
                        if sub == ["sharing"] && (path == home || (!path.contains('/') && !path.is_empty())) {
                            return Err(error(400, "Share the folders inside it instead."));
                        }
                        // The folder the page chose (card 471, as store.rs does for the other actions).
                        if sub == ["sharing"] && q.get("id").is_some_and(|want| *want != id) {
                            let name = path.rsplit('/').next().unwrap_or_default();
                            return Err(error(409, &format!("\u{201c}{name}\u{201d} has been moved or renamed since. Its sharing is as it was.")));
                        }
                        return Err(match (sub, m.as_str()) {
                            (["sharing"], "GET") => {
                                need(role, Role::View)?;
                                send_json(&sharing::describe(store, Item::Folder(&id), &path, role), 200)
                            }
                            (["sharing"], "POST") => {
                                need(role, Role::View)?;
                                if let Err(b) = store.not_busy(&path) {
                                    return Err(error(409, &place::worded_for(&a, b).msg));
                                }
                                match sharenotices::update_and_tell(store, Item::Folder(&id), &path, &json, role, &me.username) {
                                    Ok(skipped) => {
                                        // Card 292: people with Photos on see the newly shared folder's pictures now,
                                        // and an un-share takes back what only the share switched on. On its own
                                        // thread: this runs under the store lock (gate), and the switch, recursive
                                        // watch and scan must not; share_changed waits for this lock to be released
                                        // before it reads the share, and this reply does not wait for it.
                                        if let Some(service) = photos::service(store) {
                                            let (id, path) = (id.clone(), path.clone());
                                            std::thread::spawn(move || service.share_changed(&id, &path));
                                        }
                                        send_json(&sharing::saved(store, Item::Folder(&id), &path, role, skipped), 200)
                                    }
                                    Err((code, why)) => error(code, &why),
                                }
                            }
                            (["colour"], "POST") => {
                                need(role, Role::View)?;
                                match spaces::set_colour(store, &me, &id, json.get("colour").and_then(Value::as_str).unwrap_or("")) {
                                    Ok(()) => send_json(&json!({ "ok": true }), 200),
                                    Err(e) => error(500, &e.to_string()),
                                }
                            }
                            (["star"], "POST") => {
                                need(role, Role::View)?;
                                let on = json.get("on").and_then(Value::as_bool).unwrap_or(true);
                                match spaces::set_star(store, &me, &format!("d:{id}"), on) {
                                    Ok(()) => send_json(&json!({ "ok": true }), 200),
                                    Err(e) => error(500, &e.to_string()),
                                }
                            }
                            _ => error(404, "not found"),
                        });
                    }
                    _ => need(a.folder_role(&path), Role::Owner)?,
                }
            }
            // The Bin of the space named in the call (card 148 step 1; the item's space comes back
            // with the delete, so a co-editor's Undo finds it), else the person's own. Whose Bin it is
            // decides what they may do there (store/binroles.rs); the one rule that needs no look at
            // the Bin is here: only the owner of a space deletes in its Bin for good.
            (["bin", ..], _) => {
                // Card 303 S3: `drive=<id>` names a shared drive's Bin (the same as `space=+<id>`);
                // the drive role is checked in the store (Store::bin_who), under the lock.
                let drive = q.get("drive").filter(|d| !d.is_empty()).map(|d| format!("+{d}"));
                let space = match asked_space.as_deref() {
                    _ if drive.is_some() => {
                        let s = drive.clone().unwrap_or_default();
                        if s.contains('/') {
                            return Err(error(400, "which bin?"));
                        }
                        s
                    }
                    Some(s) if !s.is_empty() => {
                        let s = store::rel(Some(s)).map_err(|b| error(b.code, &b.msg))?;
                        if s.is_empty() || s.contains('/') {
                            return Err(error(400, "which bin?"));
                        }
                        s
                    }
                    _ => home.clone(),
                };
                if space != home && m == "DELETE" && !drives::is_drive_space(&space) {
                    return Err(error(403, "Only its owner can delete things there for good."));
                }
                by.space = space;
            }
            (["usage", ..], _) => {
                by.space = home.clone();
            }
            // Transfers: `who` (set above) is the whole check.
            _ if rule == routes::Gate::WhoOnly => {}
            // Nothing above judged it: the store's own answer for what it does not know.
            _ => return Err(error(404, "not found")),
        }
        Ok((q, by))
    })
    .await;
    r.unwrap_or_else(|| Err(error(500, "server error")))
}
