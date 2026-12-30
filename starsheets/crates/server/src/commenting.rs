//! Commenters (sharing.rs `Role::Comment`, as in Google Docs): someone who may read a document
//! and add, reply to, resolve and change their own comments, but not change the document.
//!
//! Starbase Docs saves a document whole, comments included (they are parts of the same .docx).
//! A commenter's save is never kept as sent: [`put`] takes every `PUT api/files/<id>` from a
//! commenter and builds the new file from the server's copy, taking only the commenter's own
//! comment changes from what was sent (docx_comments.rs). Every other route that changes a file
//! (rename, restore, delete, move, sharing, new files in a folder shared for commenting, the
//! preview picture, the spreadsheets' live room) needs `Role::Edit`, which a commenter hasn't
//! got. Spreadsheets have no comments here yet: a commenter on one is a viewer.
//!
//! - The save must name the version it was made from (`If-Match`) and that must still be the
//!   server's, else 409: comments are matched by id, which only holds for the same version.
//! - Never answered "saved" in silence for what was left out (cards 482 and 495). A change to somebody
//!   else's comment and nothing to keep: 403, and the page keeps it, unsaved. Else 200, with `"left_out"`
//!   when something was: `{"text": true, "deleted": [], "changed": [], "resolved": []}`: whether the
//!   document's text differed (it is never taken, and never refuses a comment), and the comments (by the
//!   ids sent) whose deletion, change or resolving was not taken. `"no_place"`: the new comments (by the
//!   ids sent) that were kept but whose place in the text could not be told.
//! - `X-Docs-Mode` says how the page was open: `edit` (it may hold text or formatting its person
//!   typed as an editor) is refused before anything is read. A page from before the header doesn't send
//!   it, and doesn't read `"left_out"`: when its text or objects differ from the server's, 403 (a date
//!   Docs brought up to today doesn't count). What can't be told there, and is lost unsaid: blank paragraphs,
//!   spaces, formatting, one picture or symbol put in another's stead, notes, headers and text boxes. In
//!   `comment` mode only other text is named, so pictures, blank paragraphs and spaces are not either.
//! - What is sent may be at most 4 times the server's file plus 1 MB.
//! - The file is read and rebuilt outside the server's store lock (a big document doesn't hold
//!   up everyone else's files); the version is checked again under the lock before writing.
//! - Whose comment is whose: the comments a commenter adds this way are recorded per document in
//!   `STORE/.starsheets/commenting.json` ("owned": id and the date the server gave it); only
//!   those, still carrying that date, may they change or delete. A display name could be copied,
//!   and an id can be used again for someone else's comment after an editor deletes one.
//!   The record is per account (username) and goes when the account is removed ([`forget_person`])
//!   or the file is deleted for good ([`forget_file`]), so a new account of the same name or a
//!   new file can't inherit it.
//! - New comments get the server's ids (docx_comments.rs); when those differ from the ones sent,
//!   the reply's `"ids"` says which (`{"sent": server}`). The program keeps them and names them
//!   in the `X-Comment-Ids` header of every later save (`sent=server,…`), so it never has to
//!   change its own ids or open the document again (and a save already waiting to go out is
//!   read right too).
//! - A comment's author is the commenter's name with their username, so nobody can comment as
//!   someone else by taking their display name. Invisible format characters (Unicode Cf, such as
//!   U+202E, which turns text around) are taken out of the name.
//! - Versions: commenters' saves within 10 minutes of the first of them, with no editor's save
//!   in between, replace each other instead of each keeping a version, so many small comment
//!   saves can't push real versions out of the history (KEEP).
//! - At most [`AT_ONCE`] saves are rebuilt at the same time (more get 503: try again).

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::body::{Body, Bytes};
use axum::http::Response;
use serde_json::{Value, json};

use crate::docx_comments::LeftOut;
use crate::sharing::Role;
use crate::{Shared, auth, error, send_json, sharing, spaces, store};

/// How long a commenter's saves share one version (seconds).
const COALESCE_SECS: u64 = 600;

/// Commenter saves rebuilt at the same time, at most.
const AT_ONCE: usize = 2;

/// The answer to a page that doesn't say how it was open and sent more than comments.
const OLD_PAGE: &str = "This page is from before an update, or you can only comment now. Copy what you typed, then load the page again.";

/// One rebuild under way (see [`AT_ONCE`]); done when dropped.
struct Turn<'a>(&'a AtomicUsize);
impl<'a> Turn<'a> {
    fn take(count: &'a AtomicUsize) -> Option<Turn<'a>> {
        if count.fetch_add(1, Ordering::AcqRel) >= AT_ONCE {
            count.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        Some(Turn(count))
    }
}
impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Unicode's format characters (category Cf): invisible, and some reorder the text around them.
fn is_format_char(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x0600..=0x0605 | 0x061C | 0x06DD | 0x070F | 0x0890..=0x0891 | 0x08E2 | 0x180E
        | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF
        | 0xFFF9..=0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x1343F | 0x1BCA0..=0x1BCA3
        | 0x1D173..=0x1D17A | 0xE0001 | 0xE0020..=0xE007F)
}

/// A display name as a comment's author shows it: without format characters, spaces tidied.
fn clean_name(name: &str) -> String {
    name.chars().filter(|c| !is_format_char(*c)).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The initials Word shows on a comment: the first letter of each word, at most three.
fn initials(name: &str) -> String {
    name.split_whitespace().filter_map(|w| w.chars().next()).flat_map(char::to_uppercase).take(3).collect()
}

enum First {
    NotMine,
    Answer(Response<Body>),
    Go { path: String, version: String, old: Vec<u8>, own: HashMap<u32, String> },
}

fn log_path(a: &crate::App) -> std::path::PathBuf {
    a.store.meta().join("commenting.json")
}

/// A commenter's save of document `file`. `None` when `me` isn't a commenter on it: the request
/// then goes the usual way (and is refused there if they may only view).
pub(crate) async fn put(
    app: &Shared,
    me: Option<auth::User>,
    file: String,
    if_match: Option<String>,
    ids: Option<String>,
    mode: Option<String>,
    body: Bytes,
) -> Option<Response<Body>> {
    if !app.auth {
        return None;
    }
    let me = me?;
    let (me2, file2) = (me.clone(), file.clone());
    let old_page = mode.is_none();
    let first = crate::blocking(app, move |a| {
        // Asked for every save there is, so from the kept view (card 364).
        let role = sharing::Access::cached_now(&a.store, a.auth, Some(&me2)).file_role(&file2);
        if role != Role::Comment {
            return First::NotMine;
        }
        let Some(path) = sharing::Access::path_for(&a.store, a.auth, Some(&me2), &file2) else { return First::Answer(error(404, "no such file")) };
        if !path.to_lowercase().ends_with(".docx") {
            return First::Answer(error(403, "You can only view that."));
        }
        if mode.is_some_and(|m| m != "comment") {
            return First::Answer(error(403, "You can only comment on this document now, so changes to it can't be saved."));
        }
        let fpath = a.store.full(&path);
        let Ok(version) = a.store.version_of(&fpath) else { return First::Answer(error(404, "no such file")) };
        if if_match.as_deref() != Some(version.as_str()) {
            return First::Answer(send_json(&json!({"error": "changed elsewhere", "name": store::base_of(&path)}), 409));
        }
        let log = a.store.load_json(&log_path(a));
        let own: HashMap<u32, String> = log
            .get("owned")
            .and_then(|o| o.get(&file2))
            .and_then(|f| f.get(&me2.username))
            .and_then(Value::as_object)
            .map(|ids| ids.iter().filter_map(|(id, date)| Some((id.parse().ok()?, date.as_str()?.to_string()))).collect())
            .unwrap_or_default();
        match std::fs::read(&fpath) {
            Ok(old) => First::Go { path, version, old, own },
            Err(_) => First::Answer(error(500, "server error")),
        }
    })
    .await;
    let (path, version, old, own) = match first {
        None => return Some(error(500, "server error")),
        Some(First::NotMine) => return None,
        Some(First::Answer(r)) => return Some(r),
        Some(First::Go { path, version, old, own }) => (path, version, old, own),
    };
    if body.len() > old.len().saturating_mul(4).saturating_add(1024 * 1024) {
        return Some(error(413, "That is much bigger than the document: only comments can be saved."));
    }
    // Read and rebuilt outside the store lock, a few at a time.
    let Some(turn) = Turn::take(&app.rooms.building) else { return Some(error(503, "The server is busy saving comments: trying again shortly.")) };
    let shown = clean_name(&me.name);
    let user = clean_name(&me.username);
    let name = if shown.is_empty() || shown == user { user } else { format!("{shown} ({user})") };
    let Some(alias) = parse_ids(ids.as_deref().unwrap_or("")) else {
        return Some(error(400, "bad X-Comment-Ids"));
    };
    let who =
        crate::docx_comments::Me { initials: initials(&name), name, date: chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(), own, alias };
    let merged = crate::lockstat::spawn_blocking(move || {
        let (text, any) = crate::docx_comments::other_text(&old, &body);
        if old_page && any {
            return Err(OLD_PAGE.to_string());
        }
        let merged = crate::docx_comments::merge(&old, &body, &who).map_err(|why| format!("Only your comments can be saved ({why})."))?;
        Ok((merged, text))
    })
    .await;
    drop(turn);
    let (merged, text) = match merged {
        Ok(Ok(m)) => m,
        Ok(Err(why)) => return Some(error(403, &why)),
        Err(_) => return Some(error(500, "server error")),
    };
    let (me2, file2) = (me.clone(), file.clone());
    let r = crate::blocking(app, move |a| {
        // Still a commenter (the share may have changed meanwhile), and still the same version.
        if sharing::file_role(&a.store, a.auth, Some(&me), &file) != Role::Comment {
            return Err(error(403, "You can't comment on that any more."));
        }
        let fpath = a.store.full(&path);
        let now_version = a.store.version_of(&fpath).unwrap_or_default();
        let folder = store::parent_of(&path);
        let name = store::base_of(&path);
        if now_version != version {
            return Err(send_json(&json!({"error": "changed elsewhere", "name": name}), 409));
        }
        let answer = |version: String, left: LeftOut, more: [(&str, Value); 2]| {
            let mut answer = json!({"version": version, "name": name, "folder": folder});
            if text || left != LeftOut::default() {
                answer["left_out"] = json!({"text": text, "deleted": left.deleted, "changed": left.changed, "resolved": left.resolved});
            }
            for (what, list) in more.into_iter().filter(|(_, list)| *list != json!({}) && *list != json!([])) {
                answer[what] = list;
            }
            Ok(answer)
        };
        let Some(merged) = merged else {
            // No comment changes: nothing written.
            return answer(now_version, LeftOut::default(), [("ids", json!({})), ("no_place", json!([]))]);
        };
        let log = log_path(a);
        let mut all = a.store.load_json(&log);
        let last = all.get("runs").and_then(|r| r.get(&file)).cloned().unwrap_or(Value::Null);
        let same_run = last["version"].as_str() == Some(now_version.as_str())
            && last["kept"].as_str() == Some(a.store.newest_kept(&file).as_str())
            && now().saturating_sub(last["at"].as_u64().unwrap_or(0)) < COALESCE_SECS;
        if !same_run && a.store.keep_version_before(&file, &fpath, store::Writer::App).is_err() {
            return Err(error(500, "couldn't keep the earlier version"));
        }
        match a.store.write_over(&fpath, &merged.bytes, Some(&now_version)) {
            Ok(true) => {}
            Ok(false) => return Err(send_json(&json!({"error": "changed elsewhere", "name": name}), 409)),
            Err(_) => return Err(error(500, "couldn't save the document")),
        }
        a.store.note_wrote(&file, &fpath, &merged.bytes);
        let version = a.store.version_of(&fpath);
        let at = if same_run { last["at"].as_u64().unwrap_or_else(now) } else { now() };
        let mut runs = all.get("runs").and_then(Value::as_object).cloned().unwrap_or_default();
        runs.insert(
            file.clone(),
            json!({"by": me.username, "at": at, "version": version.as_deref().unwrap_or_default(), "kept": a.store.newest_kept(&file)}),
        );
        all.insert("runs".into(), Value::Object(runs));
        // Whose comments these are, for their next save.
        let mut owned = all.get("owned").and_then(Value::as_object).cloned().unwrap_or_default();
        let mut by_file = owned.get(&file).and_then(Value::as_object).cloned().unwrap_or_default();
        let ids: serde_json::Map<String, Value> = merged.own.iter().map(|(id, date)| (id.to_string(), json!(date))).collect();
        by_file.insert(me.username.clone(), Value::Object(ids));
        owned.insert(file.clone(), Value::Object(by_file));
        all.insert("owned".into(), Value::Object(owned));
        let _ = a.store.save_json(&log, &Value::Object(all));
        let _ = spaces::note_changed(&a.store, &file, &me.username);
        // The comments are in the file; an empty version would read as somebody else's answer.
        let Ok(version) = version else { return Err(error(500, "couldn't read the saved document")) };
        answer(version, merged.left_out, [("ids", json!(merged.ids)), ("no_place", json!(merged.no_place))])
    })
    .await;
    let mut answer = match r {
        Some(Ok(answer)) => answer,
        Some(Err(refused)) => return Some(refused),
        None => return Some(error(500, "server error")),
    };
    // The comments are saved: the answer goes out whatever becomes of the facts (read outside the lock).
    let a = app.clone();
    if let Ok(Some(facts)) = crate::lockstat::spawn_blocking(move || crate::lastsave::after_save(&a, Some(&me2), &file2)).await {
        answer["last_save"] = facts;
    }
    Some(send_json(&answer, 200))
}

/// The `X-Comment-Ids` header: `sent=server` pairs, comma-separated (`None`: not readable, or more
/// than a commenter can own).
fn parse_ids(h: &str) -> Option<std::collections::BTreeMap<u32, u32>> {
    let mut out = std::collections::BTreeMap::new();
    for pair in h.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = pair.split_once('=')?;
        if out.insert(a.trim().parse().ok()?, b.trim().parse().ok()?).is_some() || out.len() > crate::docx_comments::MAX_OWNED {
            return None;
        }
    }
    Some(out)
}

/// Takes `keep` out of the record (under the store lock), and saves it if anything went.
fn forget_where(store: &store::Store, keep: impl Fn(&str, &str) -> bool) -> std::io::Result<()> {
    let path = store.meta().join("commenting.json");
    let mut all = store.try_load_json(&path)?;
    let mut changed = false;
    if let Some(Value::Object(owned)) = all.get_mut("owned") {
        for (file, people) in owned.iter_mut() {
            if let Value::Object(people) = people {
                let before = people.len();
                people.retain(|who, _| keep(file, who));
                changed |= people.len() != before;
            }
        }
        let before = owned.len();
        owned.retain(|file, people| keep(file, "") && people.as_object().is_some_and(|p| !p.is_empty()));
        changed |= owned.len() != before;
    }
    if let Some(Value::Object(runs)) = all.get_mut("runs") {
        let before = runs.len();
        runs.retain(|file, run| keep(file, "") && keep(file, run["by"].as_str().unwrap_or("")));
        changed |= runs.len() != before;
    }
    if changed { store.save_json(&path, &Value::Object(all)) } else { Ok(()) }
}

/// `username`'s account was removed: which comments were theirs is forgotten (a new account of
/// the same name owns none of them).
pub(crate) fn forget_person(store: &store::Store, username: &str) -> std::io::Result<()> {
    forget_where(store, |_, who| who != username)
}

/// Whether the record (`commenting.json`, read) names `username`.
pub(crate) fn names(all: &serde_json::Map<String, Value>, username: &str) -> bool {
    let any = |what: &str, is: &dyn Fn(&Value) -> bool| all.get(what).and_then(Value::as_object).is_some_and(|m| m.values().any(is));
    any("owned", &|people| people.get(username).is_some()) || any("runs", &|run| run["by"].as_str() == Some(username))
}

/// File `id` was deleted for good: its record goes.
pub(crate) fn forget_file(store: &store::Store, id: &str) {
    let _ = forget_where(store, |file, _| file != id);
}

#[cfg(test)]
#[path = "commenting_tests.rs"]
mod tests;
