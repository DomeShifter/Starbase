//! Settings > Storage, `/api/storage`: which folder inside the base folder the files are kept in.
//! Copying the files to another folder is storemove.rs.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use axum::body::Body;
use axum::http::Response;
use serde_json::{Value, json};

use crate::{
    Ask, NO_RECORDS, Shared, auth, blocking, driveview, error, field, guard, lasting, log, mounts, same, send_json, store, storemove, too_many,
    unread, wrong,
};

/// The folder (inside the base folder) chosen to keep files in, from `<base>/.starsheets-root`;
/// None or "" = the base folder itself.
pub(crate) fn chosen_root(base: &Path) -> Option<String> {
    read_root(base).ok().flatten()
}

pub(crate) const ROOT_NOTE: &str = ".starsheets-root";

/// The same, and why it can't be told. None: nothing was ever chosen.
pub(crate) fn read_root(base: &Path) -> std::io::Result<Option<String>> {
    use std::io::{Error, ErrorKind};
    match std::fs::read_to_string(base.join(ROOT_NOTE)) {
        Ok(s) => store::rel(Some(s.trim())).map(Some).map_err(|_| Error::new(ErrorKind::InvalidData, "that isn't the name of a folder")),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Folders inside the base folder someone could choose (not hidden ones), three levels deep.
fn storage_folders(base: &Path) -> Vec<String> {
    fn walk(base: &Path, here: &str, depth: usize, out: &mut Vec<String>) {
        if depth > 3 || out.len() > 500 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(if here.is_empty() { base.to_path_buf() } else { base.join(here) }) else { return };
        let mut dirs: Vec<String> = rd
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.') && n != mounts::DIRECTORY)
            .collect();
        dirs.sort_by_key(|d| d.to_lowercase());
        for d in dirs {
            let p = store::join(here, &d);
            out.push(p.clone());
            walk(base, &p, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    walk(base, "", 1, &mut out);
    out
}

/// Whether a folder already holds StarSheets files (people's accounts).
fn has_starsheets(dir: &Path) -> bool {
    dir.join(".starsheets").join("users.json").is_file()
}

/// GET/POST /api/storage: where files are kept. The server's owner (or, while the server is
/// being set up, whoever has the setup code: `code` in the query or the body; or anyone with
/// sign-in off) can choose another folder inside the base folder: "move" takes everything there
/// (files, versions, bin, accounts), "use" switches to StarSheets files already there. Refused
/// while a spreadsheet is open. The server then restarts itself (exit; Docker starts it again)
/// so nothing still points at the old place.
pub(crate) async fn storage(app: &Shared, m: &str, me: Option<auth::User>, body: &[u8], q: &HashMap<String, String>, ask: Ask) -> Response<Body> {
    let setting_up = match app.auth.then(|| auth::any_users(&app.store)) {
        None => false,
        Some(Ok(any)) => !any,
        Some(Err(_)) => return unread(NO_RECORDS),
    };
    if app.auth && !setting_up && !me.as_ref().is_some_and(|u| u.owner) {
        return error(403, "Only the owner of this server can choose where files are kept.");
    }
    let current = chosen_root(&app.base).unwrap_or_default();
    let json: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    if setting_up {
        let code = if m == "GET" { q.get("code").cloned().unwrap_or_default() } else { field(&json, "code") };
        let right = !code.trim().is_empty()
            && blocking(app, move |a| same(code.trim().as_bytes(), auth::setup_code(&a.store).as_bytes())).await.unwrap_or(false);
        if !right {
            let tried = !q.get("code").is_none_or(|c| c.trim().is_empty()) || !field(&json, "code").trim().is_empty();
            if tried && !guard::LIMITS.take(&guard::ip_key("setup", ask.ip), guard::SETUP_IP) {
                return too_many();
            }
            if m == "GET" {
                // The setup page asks again once the code is typed; until then, no folder list.
                return send_json(
                    &json!({ "location": app.location, "current": current, "folders": [], "has_files": [], "top_has_files": false, "locked": true }),
                    200,
                );
            }
            return wrong(401, "That setup code isn't right.").await;
        }
    }
    if m == "GET" {
        let (base, root) = (app.base.clone(), app.store.root.clone());
        let look = move || (storage_folders(&base), lasting::data_folder(&base, &root));
        let (mut folders, wont_last) = crate::lockstat::spawn_blocking(look).await.unwrap_or_default();
        // People's own folders (and what's in them) are StarSheets' own: never a place to choose.
        let spaces: Vec<String> = auth::users(&app.store).into_iter().map(|u| store::join(&current, &u.username)).collect();
        folders.retain(|f| !spaces.iter().any(|s| f == s || f.starts_with(&format!("{s}/"))));
        // Card 303: shared drives (`+<id>` beside the spaces) are StarSheets' own too, and their
        // names are only for members (D7): never listed here, not even to the server owner.
        folders.retain(|f| {
            let rel = f.strip_prefix(current.as_str()).unwrap_or(f).trim_start_matches('/');
            !rel.split('/').next().is_some_and(|top| top.starts_with('+'))
        });
        // A second copy of the files (a move that failed half way, the old folder kept) holds the
        // drives too, deeper down.
        let view = driveview::DriveView::of(&app.store, me.as_ref().map_or("", |u| u.username.as_str()));
        folders.retain(|f| !view.hides_inside(f));
        let ready: Vec<String> = folders.iter().filter(|f| has_starsheets(&app.base.join(f))).cloned().collect();
        return send_json(
            &json!({
                "location": app.location, "current": current, "folders": folders, "has_files": ready,
                "top_has_files": has_starsheets(&app.base), "wont_last": wont_last,
            }),
            200,
        );
    }
    let Ok(to) = store::rel(json.get("folder").and_then(Value::as_str)) else { return error(400, "That isn't a folder name.") };
    let mode = field(&json, "mode");
    if to == current {
        return send_json(&json!({ "ok": true, "restarting": false }), 200);
    }
    let app2 = app.clone();
    let who = me.map(|u| u.username).unwrap_or_default();
    let r = blocking(app, move |_| -> Result<(), String> {
        if app2.rooms.open_count() > 0 {
            return Err("A spreadsheet is open right now (in some tab, maybe someone else's). Close it and try again in a minute.".into());
        }
        // Review round 2: no switch of any kind while a move is not finished (storemove.rs).
        storemove::busy(&app2.base)?;
        let old = app2.store.root.clone();
        let new = if to.is_empty() { app2.base.clone() } else { app2.base.join(&to) };
        std::fs::create_dir_all(&new).map_err(|e| e.to_string())?;
        match mode.as_str() {
            "use" => {
                if !has_starsheets(&new) && auth::any_users(&app2.store).map_err(|e| e.to_string())? {
                    return Err("There are no Starbase files in that folder to switch to. Choose \"Move my files there\" instead.".into());
                }
                // Card 702: the next start takes a folder without it for a disk that isn't connected.
                std::fs::create_dir_all(new.join(".starsheets")).map_err(|e| e.to_string())?;
            }
            _ => {
                // A folder inside the one in use is fine unless it is StarSheets' own (someone's
                // folder, the bin, the hidden data).
                if let Ok(rest) = new.strip_prefix(&old) {
                    let first = rest.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
                    if first.is_empty() || first.starts_with('.') || auth::users(&app2.store).iter().any(|u| u.username == first) {
                        return Err("That folder belongs to Starbase itself. Pick another one.".into());
                    }
                }
                // Card 331 B4: copy everything, check the copy, switch; the next start checks it
                // again and removes the old copy (storemove.rs). A failure or a stop leaves the old
                // folder whole and in use.
                let n = std::sync::atomic::AtomicUsize::new(0);
                let base = app2.base.clone();
                let view = driveview::DriveView::of(&app2.store, &who);
                let hidden = |top: &str| view.hides(top);
                return storemove::move_store(&app2.base, &old, &new, &to, &hidden, &|s: &storemove::Stage| storemove::injected(&base, s, &n));
            }
        }
        storemove::write_root(&app2.base, &to).map_err(|e| e.to_string())
    })
    .await
    .unwrap_or_else(|| Err("server error".into()));
    match r {
        Ok(()) => {
            log::note(
                &app.store,
                &format!(
                    "files now kept in {:?}; restarting",
                    if json["folder"].as_str().unwrap_or("").is_empty() { "the top folder" } else { json["folder"].as_str().unwrap_or("") }
                ),
            );
            tokio::spawn(async {
                tokio::time::sleep(Duration::from_millis(600)).await;
                std::process::exit(0);
            });
            send_json(&json!({ "ok": true, "restarting": true }), 200)
        }
        Err(why) => error(400, &why),
    }
}

#[cfg(test)]
#[path = "storage_api_tests.rs"]
mod tests;
