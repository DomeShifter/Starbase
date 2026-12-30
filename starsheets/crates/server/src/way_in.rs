//! Card 695: an owner who forgot the password, or lost the phone for two-step sign-in, gets back
//! in with a one-time code from the machine. `starsheets-server way-in [username]` makes the code
//! and leaves only its SHA-256 in STORE/.starsheets/way-in.json; the sign-in page sends the code
//! with a new password (`POST /api/way-in`, accounts/session.rs).
//!
//! The command is another process than the server, and the store lock works inside one process
//! only: it never writes users.json (or anything but its own file). Nothing in the server says
//! whether a code is waiting, and no code goes in the log.

use std::io::{self, Write as _};
use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde_json::{Map, Value, json};

use crate::store::{Store, now, random_hex};
use crate::{auth, devices, log, twostep};

/// How long a code is good, in seconds.
pub(crate) const GOOD_FOR: f64 = 900.0;
/// Characters in a code (about 70 bits).
const LEN: usize = 16;
/// The one answer to a wrong code, one that has run out and one that was never made.
pub(crate) const WRONG: &str = "That code isn't right or has run out.";

/// The password is saved, the earlier sign-ins are still there.
pub(crate) const NOT_ENDED: &str = "Your new password is saved, but your other devices may not all be signed out: that couldn't be saved. Change your password once more to sign them out.";

/// The answer when the password is saved and the new sign-in isn't: with all that the page would
/// have said after signing in (`note`, and the single sign-on `link`).
pub(crate) fn only_saved(note: Option<&str>, link: Option<&Value>) -> String {
    let mut said = match note {
        Some(note) => format!("{note} Sign in with the new password first."),
        None => "Your new password is saved. Sign in with it.".to_string(),
    };
    if let Some(l) = link {
        let text = |k: &str| l[k].as_str().unwrap_or("");
        let who = if text("who").is_empty() { String::new() } else { format!(": {}", text("who")) };
        said += &format!(" This account also opens with {}{who}. Not yours? Remove the link after signing in.", text("provider"));
    }
    said
}

fn path(store: &Store) -> PathBuf {
    store.meta().join("way-in.json")
}

fn is_owner(u: &Map<String, Value>) -> bool {
    u.get("owner").and_then(Value::as_bool) == Some(true)
}

/// `starsheets-server way-in [username]`, for the store the server would use: the words to print.
pub(crate) fn command(store: &Store, who: Option<&str>) -> Result<String, String> {
    let (username, code) = make(store, who)?;
    let shown: Vec<&str> = (0..LEN).step_by(4).filter_map(|i| code.get(i..i + 4)).collect();
    Ok(format!(
        "Code for {username}: {}\n\nIt works once, for {} minutes. On Starbase's sign-in page, choose \"Run this server and can't get in?\",\nthen type the code and a new password. That also turns two-step sign-in off for {username} and signs out their other devices.",
        shown.join("-"),
        (GOOD_FOR / 60.0) as u32,
    ))
}

/// Makes a code for an owner and keeps its hash, over an earlier one: (username, code).
fn make(store: &Store, who: Option<&str>) -> Result<(String, String), String> {
    let folder = store.root.display();
    if !store.spaces {
        return Err("Sign-in is off on this server (STARBASE_AUTH), so nobody needs a code.".into());
    }
    // Read plainly: the server's own reading may repair or note things, which only the server may do.
    let none =
        || format!("There are no accounts in {folder}. Run this where the server runs, with the same settings: STORE says where its files are.");
    let bytes = std::fs::read(store.meta().join("users.json")).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => none(),
        _ => format!("Can't read the accounts in {folder}: {e}"),
    })?;
    let damaged = || format!("The list of accounts in {folder} is damaged.");
    let all: Map<String, Value> = serde_json::from_slice(&bytes).map_err(|_| damaged())?;
    if !crate::store::usable(&auth::users_path(store), &all) {
        return Err(damaged());
    }
    let users = auth::accounts(&all);
    if users.is_empty() {
        return Err(none());
    }
    let owners: Vec<(String, String)> = users.iter().filter(|u| is_owner(u)).map(|u| (auth::to_user(u).username, auth::id_of(u))).collect();
    let names = owners.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ");
    let (username, id) = match (who.map(|w| w.trim().to_lowercase()), owners.as_slice()) {
        (_, []) => return Err(format!("No account in {folder} is an owner's.")),
        (Some(w), _) => {
            owners.iter().find(|(name, _)| *name == w).ok_or(format!("{w:?} is not an owner in {folder}. A code is only for an owner: {names}."))?
        }
        (None, [one]) => one,
        (None, _) => return Err(format!("There is more than one owner: {names}. Say which one: starsheets-server way-in USERNAME")),
    };
    let code = devices::random_code(LEN);
    let kept = json!({ "user": username, "id": id, "code": auth::token_hash(&code), "until": now() + GOOD_FOR });
    write(store, &kept).map_err(|e| format!("The code couldn't be saved in {}: {e}. Nothing was changed.", store.meta().display()))?;
    Ok((username.clone(), code))
}

/// Whole or not at all, readable by the server's user alone. `docker exec --user 0` runs this as
/// root while the server is somebody else: the file is then given to whom the folder belongs to.
fn write(store: &Store, kept: &Value) -> io::Result<()> {
    let tmp = store.meta().join(format!("way-in.{}.tmp", random_hex(8)));
    let done = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp).and_then(|mut f| {
        f.write_all(kept.to_string().as_bytes())?;
        let (mine, folder) = (f.metadata()?, std::fs::metadata(store.meta())?);
        // SAFETY: geteuid takes nothing, changes nothing and can't fail.
        let root = unsafe { libc::geteuid() } == 0;
        if root && mine.uid() != folder.uid() {
            std::os::unix::fs::fchown(&f, Some(folder.uid()), Some(folder.gid()))?;
        }
        // A full disk may only show here.
        f.sync_all()?;
        std::fs::rename(&tmp, path(store))
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// The code's file. One that is there and can't be read (made for another user than the server's) is
/// told in the log, once until it can be read again; the page's answer stays [`WRONG`].
fn read_kept(store: &Store) -> Option<Vec<u8>> {
    static TOLD: Mutex<Option<PathBuf>> = Mutex::new(None);
    let file = path(store);
    let read = std::fs::read(&file);
    let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    let before = told.as_ref() == Some(&file);
    match &read {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            if !before {
                log::note(
                    store,
                    &format!("{} can't be read: {e}. Does {} belong to the user the server runs as?", file.display(), store.meta().display()),
                );
                *told = Some(file);
            }
        }
        _ if before => *told = None,
        _ => {}
    }
    read.ok()
}

/// Uses up the code: the owner it was made for gets the password `hash` was made from, and two-step
/// sign-in goes off. Under the store lock (the slow hash was made outside it). An error: the answer
/// to give; only the one who typed the right code gets another than [`WRONG`].
pub(crate) fn enter(store: &Store, typed: &str, hash: String) -> Result<auth::User, (u16, String)> {
    let wrong = || (401, WRONG.to_string());
    let kept: Map<String, Value> = read_kept(store).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let text = |k: &str| kept.get(k).and_then(Value::as_str).unwrap_or("");
    let left = kept.get("until").and_then(Value::as_f64).unwrap_or(0.0) - now();
    let right = crate::same(auth::token_hash(&devices::clean_code(typed)).as_bytes(), text("code").as_bytes());
    // More time left than a code ever has: the clock was set back.
    if !right || left <= 0.0 || left > GOOD_FOR {
        return Err(wrong());
    }
    let users = auth::load_to_change(store).map_err(|why| (503, why))?;
    let user = users.iter().find(|u| is_owner(u) && auth::to_user(u).username == text("user") && auth::id_of(u) == text("id")).ok_or_else(wrong)?;
    // Used up first: a code that can't be taken away would work twice.
    std::fs::remove_file(path(store))
        .map_err(|_| (500, "The code couldn't be used up, so nothing was changed. Is the server's folder read-only?".to_string()))?;
    twostep::password_alone(store, &auth::to_user(user).username, hash)
        .map_err(|_| (500, "Your new password couldn't be saved. Make a new code and try again.".to_string()))
}

#[cfg(test)]
#[path = "way_in_tests.rs"]
mod tests;
