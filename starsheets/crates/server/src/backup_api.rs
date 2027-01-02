//! Settings > Backups, `/api/backup…`: who may ask what, the settings, and starting a backup or a
//! restore. The backups themselves are backup.rs.

use std::path::Path;

use axum::body::Body;
use axum::http::Response;
use serde_json::{Value, json};

use crate::restored_to::{Gets, Names};
use crate::{App, Shared, auth, backup, backup_notice, drives, driveview, error, lasting, log, mounts, send_json, sharing, spaces};

/// /api/backup… (the owner only; anyone with sign-in off): scheduled, encrypted backups in
/// restic's format (see backup.rs).
/// GET backup: settings and how the last one went. GET backup/key: the recovery key.
/// GET backup/notice: whether backups have stopped, and why (backup_notice.rs).
/// GET backup/list: the backups kept. POST backup {to, on, hour, key?}: choose the folder (an empty
/// one is set up; one with backups in it opens with the key given, or this server's key).
/// POST backup {enabled}: turn all new backups on or off, keeping settings and restore access.
/// POST backup/folder {path, included}: put an extra folder (mounts.rs) in the backups or leave it out
/// (GET backup lists them as `folders`). POST backup/run: one now. GET backup/people: whose folders the backups hold. POST
/// backup/restore {id, whose?}: copies a folder out of backup ID into a new folder "Restored from
/// backup <when>" (backup::whose_folder, restore_into): the asker's own, or (the owner) anyone's
/// or "" everyone's; the answer's `to` says into whose files. For a person in that backup's `choose`
/// (GET backup/list) `give` says who gets them: their name, or without it whoever asks. Shared
/// drives the asker is not in are left out, and counted (card 407, James 22 Dec); one drive on its
/// own (`whose` = `+<id>`) only for its Managers, who need not be the server's owner: for that they may also GET backup/list (when the backups were made, no more).
/// GET backup/restoring: how far the restore is that the asker started, or null.
pub(crate) async fn backup_api(app: &Shared, m: &str, p: &[String], me: Option<auth::User>, body: &[u8], if_match: Option<String>) -> Response<Body> {
    let owner = !app.auth || me.as_ref().is_some_and(|u| u.owner);
    let act = (m, p.get(1).map(String::as_str).unwrap_or(""));
    // Someone else may ask only what a drive's Manager may; which drives they manage is read below.
    // Card 704: how far the restore is that the asker started themselves, and nobody else's.
    if act == ("GET", "restoring") && (owner || me.is_some()) {
        return send_json(&backup::how_far(&app.base, me.as_ref().map_or("", |u| u.username.as_str())), 200);
    }
    if !owner && (me.is_none() || !matches!(act, ("GET", "list") | ("POST", "restore"))) {
        return error(403, OWNER_BACKUPS);
    }
    let base = app.base.clone();
    let json: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let what = p.get(1).map(String::as_str).unwrap_or("");
    let work = {
        let app = app.clone();
        let m = m.to_string();
        let what = what.to_string();
        move || -> Result<Value, (u16, String)> {
            let bad = |e: String| (400u16, e);
            // Card 407 (D7): a backup holds every shared drive; its owner reads names only of the
            // drives they are in.
            let view = driveview::DriveView::of(&app.store, me.as_ref().map_or("", |u| u.username.as_str()));
            // Read now, not kept: what a restore copies stays in someone's files.
            let access = sharing::Access::new(&app.store, app.auth, me.as_ref());
            let manages = |space: &str| access.in_drive(space) && access.folder_role(space) == sharing::Role::Owner;
            let whose = json.get("whose").and_then(Value::as_str).map(str::trim);
            let may = owner || if what == "list" { access.manages_a_drive() } else { whose.is_some_and(manages) };
            if !may {
                return Err((403, OWNER_BACKUPS.into()));
            }
            match (m.as_str(), what.as_str()) {
                // Not the owner: when, and nothing about how much there is or what was lost.
                ("GET", "list") if !owner => {
                    let all = backup::list(&base).map_err(|_| bad(CANT_READ_BACKUPS.into()))?;
                    Ok(json!(all.iter().map(|b| json!({ "id": b["id"], "time": b["time"], "label": b["label"] })).collect::<Vec<_>>()))
                }
                ("GET", "") => Ok(backup_settings(&app, &base)),
                ("GET", "notice") => Ok(json!({ "notice": backup_notice::now(&base) })),
                ("POST", "folder") => {
                    let path = json.get("path").and_then(Value::as_str).ok_or_else(|| bad("Which folder?".into()))?;
                    let included = json.get("included").and_then(Value::as_bool).ok_or_else(|| bad("Expected included: true or false.".into()))?;
                    let folder = mounts::set_backup(&app.store, path, included).map_err(|e| match e.kind() {
                        std::io::ErrorKind::NotFound => (404, "That folder isn't one of the extra folders.".to_string()),
                        _ => (500, e.to_string()),
                    })?;
                    log::note(
                        &app.store,
                        &format!("backups: extra folder {} {} the backup", folder.path, if included { "included in" } else { "left out of" }),
                    );
                    Ok(json!({ "ok": true, "folder": folder }))
                }
                ("GET", "key") => Ok(json!({ "key": backup::load(&base).get("key").cloned().unwrap_or(Value::Null) })),
                ("GET", "list") => {
                    let mut all = backup::list_naming(&base, &|n| !view.hides(n)).map_err(bad)?;
                    if let Some(me) = &me {
                        let names = Names::read(&app.store);
                        for b in &mut all {
                            b["choose"] = json!(names.to_choose(made_at(b), &me.username));
                        }
                    }
                    Ok(json!(all))
                }
                ("POST", "") if json.get("enabled").is_some() => {
                    backup_unchanged(&base, &if_match)?;
                    let enabled = json["enabled"].as_bool().ok_or_else(|| bad("Expected a boolean backup setting.".into()))?;
                    backup::update(&base, |s| {
                        let was = s.clone();
                        s.insert("enabled".into(), json!(enabled));
                        backup_notice::count_anew(&was, s);
                    })
                    .map_err(|e| (500, e.to_string()))?;
                    Ok(json!({ "ok": true, "enabled": enabled }))
                }
                ("POST", "") => {
                    backup_unchanged(&base, &if_match)?;
                    // Before a folder is locked with a key that couldn't be saved.
                    backup::settings_readable(&base).map_err(bad)?;
                    let to = json.get("to").and_then(Value::as_str).unwrap_or("").trim().trim_end_matches('/').to_string();
                    let s = backup::load(&base);
                    let mut key = s.get("key").and_then(Value::as_str).map(str::to_string);
                    let given = json.get("key").and_then(Value::as_str).map(backup::clean_key).filter(|k| !k.is_empty());
                    let typed = given.is_some();
                    if typed {
                        key = given;
                    }
                    let key = key.unwrap_or_else(backup::new_key);
                    let hour = json.get("hour").and_then(Value::as_i64).unwrap_or(3).clamp(0, 23);
                    let on = json.get("on").and_then(Value::as_bool).unwrap_or(true);
                    let (mut said, mut outside) = ("saved", false);
                    if s.get("to").and_then(Value::as_str) != Some(to.as_str()) || s.get("key").and_then(Value::as_str) != Some(key.as_str()) {
                        if to.is_empty() {
                            return Err(bad("Choose a folder for the backups.".into()));
                        }
                        // The folder in use stays, wherever it lies (a new key for it, say).
                        if s.get("to").and_then(Value::as_str) != Some(to.as_str()) {
                            backup::path_makes_sense(&to).map_err(bad)?;
                            backup::refuse_among_the_files(&to, &base, &app.store.root).map_err(bad)?;
                            lasting::refuse(&to, &base, &app.store.root).map_err(bad)?;
                            outside = true;
                        }
                        // A typed key is for backups that are there: an empty folder is a disk not
                        // mounted, and new backups must not start on what lies under it.
                        if typed && matches!(backup::found(Path::new(&to)), backup::Found::Empty | backup::Found::Missing) {
                            return Err(bad("There are no backups in that folder. Is the right disk mounted?".into()));
                        }
                        said = backup::prepare(&to, &key).map_err(bad)?;
                    }
                    // Asked before the settings are held: a sleeping disk or a dead share takes its time.
                    let outside = outside.then(|| backup::outside_now(&to));
                    let dev = backup::device(Path::new(&to));
                    backup::update(&base, |s| {
                        let was = s.clone();
                        s.insert("to".into(), json!(to));
                        if let Some(o) = outside {
                            s.insert(backup::OUTSIDE.into(), o);
                        }
                        s.insert("key".into(), json!(key));
                        s.insert("hour".into(), json!(hour));
                        s.insert("on".into(), json!(on));
                        // The disk the folder is on: an emptied folder starts again only there (card 212).
                        if let Some(d) = dev {
                            s.insert("dev".into(), json!(d));
                        }
                        if said == "made" {
                            s.remove("damaged");
                        }
                        backup_notice::count_anew(&was, s);
                    })
                    .map_err(|e| (500, e.to_string()))?;
                    log::note(&app.store, &format!("backups: {said} in {to}, daily at {hour}:00, {}", if on { "on" } else { "off" }));
                    Ok(json!({ "ok": true, "result": said }))
                }
                ("POST", "run") => {
                    let run = backup::start(&base).map_err(bad)?;
                    let app2 = app.clone();
                    std::thread::spawn(move || {
                        let r = run.run(&app2.base, &app2.store.root, "now");
                        log::note(&app2.store, &format!("backup (asked for): {}", r.unwrap_or_else(|e| format!("FAILED: {e}"))));
                    });
                    Ok(json!({ "ok": true, "running": true }))
                }
                ("POST", "restore") => {
                    let id = json.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                    // Its errors name the backups' folder on the server: the owner's to know.
                    let list = backup::list(&base).map_err(|e| bad(if owner { e } else { CANT_READ_BACKUPS.into() }))?;
                    let Some(snap) = list.iter().find(|s| s["id"].as_str() == Some(id.as_str())) else {
                        return Err(bad("That backup isn't there any more.".into()));
                    };
                    let asker = me.as_ref().map(|u| u.username.as_str());
                    // One drive on its own goes back into that drive: its Managers' to do. To anyone
                    // not in it, it is no drive at all.
                    if let Some(drive) = whose.filter(|w| access.in_drive(w) && !manages(w)) {
                        let seen = access.unseen_drive(drive).is_none();
                        return Err(if seen { (403, ONLY_MANAGERS_RESTORE.into()) } else { (404, NO_DRIVE_TO_RESTORE.into()) });
                    }
                    // Past the checks above, someone else's choice is a drive they manage.
                    let whose = backup::whose_folder(asker, true, whose).map_err(|e| (403, e))?;
                    let label = snap["label"].as_str().unwrap_or("");
                    let there = |p: &str| app.store.full(p).exists();
                    // Who gets them, and that something is on its way there, in one go: an account or
                    // drive is removed either before this or not until the restore is done.
                    let held = app.lock.lock().unwrap_or_else(|e| e.into_inner());
                    let theirs = match asker {
                        Some(me) if !whose.is_empty() && !drives::is_drive_space(&whose) => {
                            // One person's files: theirs, or the asker's (restored_to.rs).
                            match Names::read(&app.store).who_gets(&whose, made_at(snap), me) {
                                Gets::Them => true,
                                Gets::Asker => false,
                                Gets::AskerChooses => json.get("give").and_then(Value::as_str) == Some(whose.as_str()),
                            }
                        }
                        _ => !whose.is_empty() && there(&whose),
                    };
                    if theirs && asker.is_some() && !drives::is_drive_space(&whose) {
                        spaces::ensure_space(&app.store, &whose).map_err(|e| (500, e.to_string()))?;
                    }
                    let rel = backup::restore_into(label, &whose, theirs, asker, there);
                    let landing = app.store.landing(&rel, asker.unwrap_or("")).map_err(|e| (500, e.to_string()))?;
                    drop(held);
                    let closed = |path: &str| access.unseen_drive(path).map(str::to_string);
                    let told = backup::tell(&base, asker.unwrap_or(""));
                    let (files, skipped, drives) = backup::restore_telling(&base, &id, &whose, &landing.dir, &closed, &told.progress).map_err(bad)?;
                    let named: Vec<&String> = skipped.iter().take(NAMED).collect();
                    let list = if skipped.is_empty() { None } else { backup::write_left_out(&landing.dir, &skipped) };
                    let rel = landing.land().map_err(|e| {
                        eprintln!("backup {id}: restore: {e}");
                        bad(backup::NOT_LANDED.into())
                    })?;
                    // Whose files they are in now: nobody's own in a shared drive, or with sign-in off.
                    let to = asker.map(|_| crate::store::space_of(&rel)).filter(|to| !drives::is_drive_space(to));
                    log::note(
                        &app.store,
                        &format!("backup {}: restored {files} files into {rel:?}, {} left out", snap["short"].as_str().unwrap_or(""), skipped.len()),
                    );
                    Ok(json!({
                        "ok": true, "folder": rel, "files": files, "to": to, "yours": to.is_some() && to == asker,
                        "skipped": named, "skipped_count": skipped.len(), "skipped_list": list, "drives_left_out": drives,
                    }))
                }
                // Card 212: how much deleting a backup frees, deleting it (no Undo), and starting
                // again in a folder whose backups were deleted outside Starbase.
                ("POST", "frees") => {
                    let id = json.get("id").and_then(Value::as_str).unwrap_or("");
                    let bytes = backup::frees(&base, id).map_err(bad)?;
                    Ok(json!({ "bytes": bytes, "size": backup::human(bytes) }))
                }
                ("POST", "fresh") => {
                    backup::fresh(&base).map_err(|e| (if e == backup::BUSY { 409 } else { 400 }, e))?;
                    log::note(&app.store, "backups: started a new set of backups (the old ones were deleted outside Starbase)");
                    Ok(json!({ "ok": true }))
                }
                ("DELETE", id) if !id.is_empty() => {
                    backup::delete(&base, id).map_err(|e| (if e == backup::BUSY { 409 } else { 400 }, e))?;
                    let who = me.as_ref().map_or("someone", |u| u.username.as_str());
                    log::note(&app.store, &format!("backup {}: deleted by {who}", id.chars().take(8).collect::<String>()));
                    Ok(json!({ "ok": true }))
                }
                // Whose files the backups hold (one folder each), and which of them have an account; a
                // shared drive, by its own name, only for its Managers (nobody else can restore it).
                ("GET", "people") => {
                    let have: Vec<String> = auth::users(&app.store).into_iter().map(|u| u.username).collect();
                    let people = backup::people(&base).map_err(bad)?;
                    Ok(json!(
                        people
                            .iter()
                            .filter(|p| !access.in_drive(p) || manages(p))
                            .map(|p| {
                                let drive = p.strip_prefix('+').and_then(|id| drives::name_of(&app.store, id));
                                json!({ "name": p, "account": have.contains(p), "drive": drive })
                            })
                            .collect::<Vec<_>>()
                    ))
                }
                _ => Err((404, "not found".into())),
            }
        }
    };
    // Backups can be slow (a big NAS folder): off the async threads, and not under the store lock.
    match crate::lockstat::spawn_blocking(work).await {
        Ok(Ok(v)) => send_json(&v, 200),
        // Another device changed the settings first: say so and hand back what is there now.
        // A busy slot is also 409 (card 212), but a plain error: no `current`, so the page never
        // mistakes it for a save refused because another device changed the settings.
        Ok(Err((409, why))) if why != backup::BUSY => {
            let mut v = json!({ "error": why, "current": backup_settings(app, &app.base) });
            v["version"] = v["current"]["version"].clone();
            send_json(&v, 409)
        }
        Ok(Err((code, why))) => error(code, &why),
        Err(_) => error(500, "server error"),
    }
}

/// How many of the files a restore left out the page names itself.
const NAMED: usize = 10;

/// When a backup in the list was made.
fn made_at(b: &Value) -> Option<jiff::Timestamp> {
    b["time"].as_str()?.parse().ok()
}

const OWNER_BACKUPS: &str = "Only the owner of this server can look after backups.";
const CANT_READ_BACKUPS: &str = "The backups can't be read right now. The server's owner can see why.";
const ONLY_MANAGERS_RESTORE: &str =
    "Only the drive's Managers can restore it on its own. Choose \"Everyone's files\" to get back a copy of what is in it.";
/// Not in the drive, or there is no such drive: the same words.
const NO_DRIVE_TO_RESTORE: &str = "That shared drive isn't available to you. Ask one of its Managers to add you, then restore again.";

/// What GET backup answers; `version` is what a save must send back as `If-Match`.
fn backup_settings(app: &App, base: &Path) -> Value {
    let (s, at_work) = backup::beside(|| backup::at_work(base), || backup::load(base));
    let suggest = ["/backups", "/backup"].into_iter().find(|d| Path::new(d).is_dir() && mounts::fleeting(Path::new(d)).is_none()).unwrap_or("");
    json!({
        "version": backup_version(&s),
        "set_up": s.get("to").and_then(Value::as_str).is_some_and(|t| !t.is_empty()),
        "enabled": backup::enabled(&s),
        "on": s.get("on").and_then(Value::as_bool).unwrap_or(false),
        "to": s.get("to").cloned().unwrap_or(json!("")),
        "among_files": backup::lies_among_the_files(s.get("to").and_then(Value::as_str).unwrap_or(""), base, &app.store.root),
        "wont_last": lasting::backup_folder(s.get("to").and_then(Value::as_str).unwrap_or("")),
        "hour": s.get("hour").and_then(Value::as_i64).unwrap_or(3),
        "timezone": jiff::Zoned::now().time_zone().iana_name().unwrap_or("UTC"),
        "running": at_work.is_some(),
        "last": s.get("last").cloned().unwrap_or(Value::Null),
        "last_ok": s.get("last_ok").cloned().unwrap_or(Value::Null),
        // Card 704: what Drive tells the owner, and a cut-off backup from the start.
        "notice": backup_notice::now(base),
        "cut_off": backup_notice::cut_off(&s, jiff::Timestamp::now(), at_work == Some(true)),
        "suggest": suggest,
        // Card 303: never a folder inside a shared drive (its `+<id>` is for members only).
        "folders": mounts::extra_folders(&app.store).into_iter().filter(|f| !sharing::drive_top(&f.path)).collect::<Vec<_>>(),
    })
}

/// The version of the backup choices a window can save (on/off, folder, hour, master switch).
fn backup_version(s: &serde_json::Map<String, Value>) -> String {
    let to = s.get("to").and_then(Value::as_str).unwrap_or("");
    let on = s.get("on").and_then(Value::as_bool).unwrap_or(false).to_string();
    let hour = s.get("hour").and_then(Value::as_i64).unwrap_or(3).to_string();
    auth::fingerprint(&[to, &on, &hour, &backup::enabled(s).to_string()])
}

/// A save that names the version it was made from (`If-Match`) is refused (409) when the settings
/// have changed since. No header = an older client: let it through.
fn backup_unchanged(base: &Path, if_match: &Option<String>) -> Result<(), (u16, String)> {
    match if_match {
        Some(v) if v.trim_matches('"') != backup_version(&backup::load(base)) => Err((409, "Changed on another device".into())),
        _ => Ok(()),
    }
}
