//! Everyone's own folder (sign-in on): `STORE/<username>/`, made when the account is, and the
//! one-time move of a server from before (everything at the top) into those folders. Also each
//! person's starred and recently opened items (`.starsheets/people/<username>.json`).
//!
//! The move, once, when the server's owner exists and `.starsheets/layout.json` doesn't say
//! "spaces" yet: a file at the top goes to the folder of whoever it belonged to (its old sharing
//! owner, if that account still exists), anything else to the server owner's folder. A file deeper
//! in a folder that someone else had made keeps that person as an editor, so nobody loses access.
//! Ids, versions and sharing stay as they are; only paths change. When people have folders of
//! their own and that file is missing, the server says which file to put back.

use std::collections::BTreeSet;
use std::fs;
use std::io;

use serde_json::{Map, Value, json};

use crate::auth::User;
use crate::removal::{self, Ask, Refused};
use crate::sharing::{self, Item, Role};
use crate::store::{Store, join, now};

#[path = "spaces_turn_on.rs"]
mod turn_on;
pub use turn_on::migrate;
pub(crate) use turn_on::{ACCOUNTS_UNREAD, OWN_FOLDERS, both_lists, first_owner, left_behind, put_back, system, without_account};

pub(crate) fn layout_path(store: &Store) -> std::path::PathBuf {
    store.meta().join("layout.json")
}

/// Makes `username`'s own folder if it isn't there.
pub fn ensure_space(store: &Store, username: &str) -> io::Result<()> {
    if store.spaces && !username.is_empty() {
        fs::create_dir_all(store.full(username))?;
    }
    Ok(())
}

/// Removes `username`'s account and puts away what they had ([`retire_to`]). Card 514: every list
/// it changes is read before the first change, so an unreadable or damaged one refuses with nothing changed.
/// Who they are, whether they are an owner and whether `ask.by` still is one come from that one
/// read of the accounts; it is never read again. Their files and notebooks go to `ask.by`
/// (card 694); a shared drive with nobody left goes to the first owner, as drives.rs works it out.
pub(crate) fn remove(store: &Store, username: &str, ask: &Ask) -> Result<Away, Refused> {
    let no = |why: String| (400, why);
    // Strict: a damaged list is an error that names it.
    let read =
        |name: &str| crate::kept_by_name::whole(store, name).and_then(|_| store.read_whole(name)).map(|(_, map)| map).map_err(|e| no(e.to_string()));
    let all = read("users.json")?;
    for name in [
        "sharing.json",
        "index.json",
        "folders.json",
        "bin.json",
        "publiclinks.json",
        "sessions.json",
        "devices.json",
        "locked.json",
        "transfers.json",
    ] {
        read(name)?;
    }
    let accounts = crate::auth::accounts(&all);
    let users: Vec<User> = accounts.iter().map(crate::auth::to_user).collect();
    let first_owner = users.iter().find(|u| u.owner).cloned();
    let first = first_owner.as_ref().map(|u| u.username.as_str()).unwrap_or_default();
    if !users.iter().any(|u| u.owner && u.username == ask.by) {
        return Err((403, removal::NOT_OWNER.into()));
    }
    let at = users.iter().position(|u| u.username == username && !u.owner).ok_or_else(|| no(removal::CANT.into()))?;
    if ask.id.is_some_and(|id| id != crate::auth::id_of(&accounts[at])) {
        return Err((409, removal::SOMEBODY_ELSE.into()));
    }
    if store.transfers_touch(username) {
        return Err((409, removal::BUSY.into()));
    }
    store.finish_half_back(username).map_err(|_| (409, removal::HALF_BACK.into()))?;
    let them = &users[at];
    let others: Vec<String> = users.iter().map(|u| u.username.clone()).filter(|u| u != username).collect();
    let albums = crate::photolink::album_lists_without(store, &others, username)
        .map_err(|e| no(format!("{e} Nothing was changed: the account is still there.")))?;
    // Which links end is worked out before the first change too; files put in by hand get their ids first.
    let linked = if ask.end_links {
        store.synced_index().and_then(|_| crate::publiclink::ids_of_person(store, username)).map_err(|e| no(e.to_string()))?
    } else {
        Default::default()
    };
    // Whoever gets the files has a folder to put them in.
    ensure_space(store, ask.by).map_err(|e| no(e.to_string()))?;
    // Card 691: the dates in their text files stay what they are with another owner.
    if store.spaces {
        store.synced_index().and_then(|index| crate::text_region::keep_all_of(store, &index, username)).map_err(|e| (503, e.to_string()))?;
    }
    // Shared drives first (card 303 D13): the name is retired before anything else, so a
    // retired.json that can't be written stops the removal with the account still there.
    let drives_left = crate::drives::retire_name(store, username, first).map_err(|e| no(e.to_string()))?;
    // Their notebooks come to the owner who removes them first; if that can't finish, the account
    // stays. Card 303 1b: a later step that fails says the drive memberships are already gone.
    let after = |e: String| no(format!("{e} Their shared drive memberships were already removed."));
    let notebooks = crate::notes::hand_over(store, username, &them.name, ask.by).map_err(after)?;
    let after = |e: String| no(format!("{e} Their shared drive memberships were already removed, and any notebooks they had are now yours."));
    // Card 512: off the shared albums while the account is still there. If that can't be saved the
    // account stays, so removing it can be tried again, and no later account with this name is on them.
    crate::photolink::save_album_lists(store, albums).map_err(|e| {
        eprintln!("account {username:?} not removed: a shared album's member list can't be saved: {e}");
        after("Not every shared album they are in could be saved, so the account is still there. Try again.".to_string())
    })?;
    let after = |e: String| {
        no(format!("{e} Their shared drive and shared album memberships were already removed, and any notebooks they had are now yours."))
    };
    // Card 694: the links last, just before the account goes; it stays, so do they.
    let ended = crate::publiclink::end(store, linked).map_err(|e| after(e.to_string()))?;
    // They stay ended whatever goes wrong after this, so an error says so.
    let stopped = if ended.is_some() { format!("Public links to {}'s files have stopped. ", removal::called(them)) } else { String::new() };
    if let Err(e) = crate::auth::remove_from(store, all, username) {
        let back = ended.map_or(Ok(()), |before| crate::publiclink::put_back(store, before));
        return Err(after(match back {
            Ok(()) => e,
            Err(why) => {
                eprintln!("account {username:?} not removed, and its public links can't be put back: {why}");
                format!("{e} Their public links have ended all the same.")
            }
        }));
    }
    // Everybody else, from that one read.
    let left: Vec<User> = users.into_iter().filter(|u| u.username != username).collect();
    let away = retire_among(store, &left, username, ask.by, false).map_err(|e| {
        eprintln!("account {username:?} removed, but not all they had is put away: {e}");
        no(format!("The account is removed, but their files and shares may not all be put away yet. {stopped}{e}"))
    })?;
    Ok(Away { notebooks, drives_left, drives_to: first_owner, ..away })
}

/// Where `username`'s settings are, if there are any (kept_by_name.rs).
pub(crate) fn settings_left(store: &Store, username: &str) -> Option<String> {
    let read_only = prefs_path(store, username);
    crate::kept_by_name::at(store, &read_only)
}

/// After `username`'s account is removed: their settings go. Under the person's lock, so a save
/// already under way can't bring the file back.
pub(crate) fn forget_settings(store: &Store, username: &str) -> io::Result<()> {
    let path = prefs_path(store, username);
    let lock = person_lock(&path);
    let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
    RETIRED.lock().unwrap_or_else(|e| e.into_inner()).insert(path.clone());
    crate::kept_by_name::gone(&path)
}

/// After `username`'s account is removed: everything kept under their name goes (kept_by_name.rs),
/// and their folder goes into the folder of `owner` (who removed it) as "Removed – <username>"
/// (nothing is lost, and the owner decides what to keep). A new account with the same name then
/// starts empty. Also for a folder that waits to be put away: when another owner has it already
/// ([`has_folder`]), the rest goes there too. `anyway`: see [`folder_away`].
pub(crate) fn retire_to(store: &Store, username: &str, owner: &str, anyway: bool) -> io::Result<Away> {
    let accounts = crate::auth::accounts(&crate::kept_by_name::whole(store, "users.json")?);
    let users: Vec<User> = accounts.iter().map(crate::auth::to_user).collect();
    let to = has_folder(store, &users, username)?.map_or(owner, |u| u.username.as_str());
    let away = retire_among(store, &users, username, to, anyway)?;
    Ok(Away { to: users.iter().find(|u| u.username == to).cloned(), ..away })
}

/// The owner in whose files, or Bin, the folder of `who` is since an earlier try. The rest goes to the same
/// one: albums that are somebody else's than their pictures show nothing.
fn has_folder<'a>(store: &Store, users: &'a [User], who: &str) -> io::Result<Option<&'a User>> {
    let noted = moved_to(store, who)?.filter(|at| store.full(at).is_dir());
    Ok(noted.and_then(|at| users.iter().find(|u| u.owner && u.username == crate::store::space_of(&at))))
}

/// [`retire_to`], with everybody who has an account.
fn retire_among(store: &Store, users: &[User], username: &str, owner: &str, anyway: bool) -> io::Result<Away> {
    // Card 514: the account is gone, so something that can't be taken away doesn't stop the rest:
    // the folder must not wait here for a new account with this name. The first error is returned.
    // The albums first, while it is known what was shared with them.
    let albums = crate::photolink::hand_over_albums(store, users, username, owner);
    if let Err(e) = &albums {
        eprintln!("account {username:?} removed, but not its albums: {e}");
    }
    let kept = crate::kept_by_name::forget(store, username, albums.is_err());
    let kept = albums.and_then(|handed| kept.map(|()| handed));
    #[cfg(test)]
    crate::store::crash_point();
    let folder = store.spaces && !username.is_empty() && !owner.is_empty() && owner != username && store.full(username).is_dir();
    let away = if folder { folder_away(store, username, owner, anyway)? } else { finish_removal(store, username)? };
    // While something is still kept under the name it stays listed ([`unfinished_names`]).
    let noted = unfinished(store, username, kept.is_err().then_some(""));
    if let Err(e) = noted {
        eprintln!("{UNFINISHED} can't be saved after the removal of {username:?}: {e}");
    }
    kept.map(|albums| Away { albums, ..away })
}

/// Where what somebody had is now.
#[derive(Debug, Default)]
pub(crate) struct Away {
    /// Who has it after "Put away": not always the one who asked.
    pub to: Option<User>,
    pub folder: Option<String>,
    /// What couldn't leave their Bin and went along in the folder: paths, and how many locked pictures.
    pub stayed: Vec<String>,
    /// Whose Bins got the rest.
    pub bins: BTreeSet<String>,
    pub albums: crate::photolink::Handed,
    /// How many notebooks came with them, without those in the Bin.
    pub notebooks: usize,
    /// How many shared drives were left with nobody: the first owner has those now.
    pub drives_left: usize,
    pub drives_to: Option<crate::auth::User>,
}

/// The folder `from` and its Bin go to `owner`. After an error the folder is where it was, and doing
/// it again goes on from there. Something that can't leave the Bin is an error too, that names it;
/// with `anyway` it goes along in the folder.
fn folder_away(store: &Store, from: &str, owner: &str, anyway: bool) -> io::Result<Away> {
    // Ids first, so the files and folders keep theirs (versions, and shares they gave, stay).
    let mut index = store.synced_index()?;
    store.synced_folders()?;
    crate::text_region::keep_all_of(store, &index, from)?;
    let to = join(owner, &free_name(store, owner, &format!("Removed – {from}"), true)?);
    // The Bin first, then the folder.
    let (stay, bins) = store.hand_over_bin(from, owner, &to)?;
    if !stay.is_empty() && !anyway {
        return Err(io::Error::other(format!("These can't be moved out of their Bin: {}.", stay.join(", "))));
    }
    // Card 514: everything is read before the folder goes.
    let before = store.before(&index, &["bin.json"])?;
    let (lists, stayed) = moved_lists(store, from, &to)?;
    let (was, goes) = (store.full(from), store.full(&to));
    unfinished(store, from, Some(&to))?;
    let moved = fs::rename(&was, &goes);
    // On the disk before the lists say so.
    crate::store::sync_dir(&store.full(owner));
    crate::store::sync_dir(&store.root);
    #[cfg(test)]
    crate::store::crash_point();
    let saved = match moved {
        Ok(()) => save_rewritten(store, lists).map_err(|e| store.take_back(before, &mut index, e, fs::rename(&goes, &was))),
        e => e,
    };
    #[cfg(test)]
    crate::store::crash_point();
    if let Err(e) = saved {
        if was.is_dir() {
            let _ = unfinished(store, from, None);
        }
        return Err(e);
    }
    crate::photolink::folder_moved(store, from, &to);
    noted_follow(store, from, &to);
    Ok(Away { folder: Some(to), stayed, bins, ..Away::default() })
}

/// Lists as they are to be saved: (file, its whole content).
type Lists = Vec<(std::path::PathBuf, Value)>;

/// The lists as they are once the folder `from` is `to`, and where what stayed in its Bin is then:
/// deleted, in the folder's hidden .bin. Its records go: it is in no Bin any more.
fn moved_lists(store: &Store, from: &str, to: &str) -> io::Result<(Lists, Vec<String>)> {
    let mut lists = rewritten(store, &[(from.to_string(), to.to_string())])?;
    let (path, mut bins) = store.read_whole("bin.json")?;
    let theirs = bins.iter().filter_map(|(k, rec)| Some((format!("{to}/.bin/{}", k.strip_prefix(&format!("{from}/"))?), rec)));
    let stayed = crate::store::bin_handover::in_words(store, theirs);
    if !stayed.is_empty() {
        bins.retain(|k, _| crate::store::space_of(k) != from);
        lists.push((path, Value::Object(bins)));
    }
    Ok((lists, stayed))
}

/// Removed people with something still to do: their name, and where their folder goes ("": it is
/// away, or there was none). Written before the folder moves, so that a start after a stop there can
/// bring the lists in line before the first walk gives the files new ids.
const UNFINISHED: &str = "unfinished-removals.json";

fn unfinished(store: &Store, who: &str, to: Option<&str>) -> io::Result<()> {
    crate::kept_by_name::whole(store, UNFINISHED)?;
    let (path, mut all) = store.read_whole(UNFINISHED)?;
    let was = all.clone();
    match to {
        Some("") if all.contains_key(who) => {}
        Some(to) => drop(all.insert(who.to_string(), json!(to))),
        None => drop(all.remove(who)),
    }
    if all == was { Ok(()) } else { store.save_json(&path, &Value::Object(all)) }
}

/// The folder `from` is at `to` now: a folder noted in [`UNFINISHED`] that is it, or in it, is noted there,
/// so that putting away the rest still knows which things are theirs. A damaged list stops nobody's move:
/// it names no folder either way.
pub(crate) fn away_moved(store: &Store, from: &str, to: &str) -> io::Result<()> {
    if from == to {
        return Ok(());
    }
    match crate::kept_by_name::whole(store, UNFINISHED) {
        Ok(all) if all.is_empty() => return Ok(()),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
            eprintln!("{UNFINISHED} is damaged, so it doesn't follow a folder that moved: {e}");
            return Ok(());
        }
        r => r?,
    };
    let (path, mut all) = store.read_whole(UNFINISHED)?;
    let mut changed = false;
    for at in all.values_mut() {
        let Some(rest) = at.as_str().and_then(|p| p.strip_prefix(from)).filter(|rest| rest.is_empty() || rest.starts_with('/')) else { continue };
        *at = json!(format!("{to}{rest}"));
        changed = true;
    }
    if changed { store.save_json(&path, &Value::Object(all)) } else { Ok(()) }
}

/// [`away_moved`] where the move itself is done and stays done.
fn noted_follow(store: &Store, from: &str, to: &str) {
    if let Err(e) = away_moved(store, from, to) {
        eprintln!("{UNFINISHED} doesn't say yet that a folder moved: {e}");
    }
}

/// `was` went to `at` in a Bin, or came back from there: a folder noted in [`UNFINISHED`] is noted in the
/// Bin meanwhile, so that another one made under its old name is never taken for it.
pub(crate) fn away_binned(store: &Store, was: &std::path::Path, at: &std::path::Path) {
    let rel = |p: &std::path::Path| p.strip_prefix(&store.root).ok().and_then(|p| p.to_str()).map(str::to_string);
    if let (Some(was), Some(at)) = (rel(was), rel(at)) {
        noted_follow(store, &was, &at);
    }
}

/// Where the folder of `who` was moved to, while something of theirs still waits.
pub(crate) fn moved_to(store: &Store, who: &str) -> io::Result<Option<String>> {
    let noted = crate::kept_by_name::whole(store, UNFINISHED)?;
    Ok(noted.get(who).and_then(Value::as_str).filter(|to| !to.is_empty()).map(str::to_string))
}

/// The names in [`UNFINISHED`] that nobody has now.
pub(crate) fn unfinished_names(store: &Store) -> io::Result<Vec<String>> {
    let mut names: Vec<String> = crate::kept_by_name::whole(store, UNFINISHED)?.into_iter().map(|(who, _)| who).collect();
    let accounts = crate::auth::accounts(&crate::kept_by_name::whole(store, "users.json")?);
    names.retain(|n| !accounts.iter().any(|u| u["username"] == **n));
    Ok(names)
}

/// The folder of `who` moved, and a stop or an error came before the lists said so: they do now.
/// Not moved after all, or the name is somebody's again: nothing of theirs is touched.
fn finish_removal(store: &Store, who: &str) -> io::Result<Away> {
    let Some(to) = &moved_to(store, who)? else { return Ok(Away::default()) };
    // In a Bin it can only be since the lists said where it went.
    if !store.full(to).is_dir() || to.contains("/.bin/") || somebodys(store, who)? {
        return Ok(Away::default());
    }
    for name in ["index.json", "folders.json", "bin.json"] {
        crate::kept_by_name::whole(store, name)?;
    }
    let (lists, mut stayed) = moved_lists(store, who, to)?;
    save_rewritten(store, lists)?;
    crate::photolink::folder_moved(store, who, to);
    noted_follow(store, who, to);
    if stayed.is_empty() {
        // The lists were saved before the stop: only the folder still says that something stayed, not what.
        stayed = hidden_in_words(&store.full(to).join(".bin"))?;
    }
    Ok(Away { stayed, folder: Some(to.to_string()), ..Away::default() })
}

/// How many things lie in the hidden Bin `dir` that came along with a folder.
pub(crate) fn hidden_in_words(dir: &std::path::Path) -> io::Result<Vec<String>> {
    let entries = match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        r => r?,
    };
    let names = entries.map(|e| e.map(|e| e.file_name())).collect::<io::Result<Vec<_>>>()?;
    Ok(match names.iter().filter(|n| *n != ".sidecars").count() {
        0 => Vec::new(),
        1 => vec!["1 deleted item".into()],
        n => vec![format!("{n} deleted items")],
    })
}

fn somebodys(store: &Store, name: &str) -> io::Result<bool> {
    Ok(store.full(name).symlink_metadata().is_ok() || crate::kept_by_name::has_account(store, |u| u == name)?)
}

/// At the start, before anything walks: [`finish_removal`] for each that is noted. What can't be
/// done now stays noted. Call under the store lock.
pub(crate) fn finish_removals(store: &Store) {
    let finish = |who: &str| -> io::Result<()> {
        let away = finish_removal(store, who)?;
        if let Some(folder) = away.folder.filter(|_| !away.stayed.is_empty()) {
            crate::log::note_once(
                store,
                &format!("{:?} of {who:?} couldn't be moved out of their Bin: in the hidden folder .bin in {folder:?}", away.stayed),
            );
        }
        if !somebodys(store, who)? && !crate::kept_by_name::left_overs(store, who).map_err(io::Error::other)?.is_empty() {
            return Ok(());
        }
        unfinished(store, who, None)
    };
    let all = crate::kept_by_name::whole(store, UNFINISHED).unwrap_or_else(|e| {
        eprintln!("Stopped removals can't be looked at: {e}");
        Map::new()
    });
    for who in all.keys() {
        if let Err(e) = finish(who) {
            eprintln!("The removal of {who:?} isn't finished: {e}");
        }
    }
}

fn free_name(store: &Store, space: &str, name: &str, is_dir: bool) -> io::Result<String> {
    let (stem, ext) = if is_dir { (name.to_string(), String::new()) } else { split_ext(name) };
    for n in 1..10000 {
        let candidate = if n == 1 { name.to_string() } else { format!("{stem} ({n}){ext}") };
        if !store.full(space).join(&candidate).exists() {
            return Ok(candidate);
        }
    }
    Err(io::Error::other("no free name"))
}

fn split_ext(name: &str) -> (String, String) {
    match name.rfind('.') {
        Some(i) if i > 0 => (name[..i].to_string(), name[i..].to_string()),
        _ => (name.to_string(), String::new()),
    }
}

/// For every (top name, new path): the file and folder indexes with the ids at that name (and
/// below) pointing at the new path (and below), in one pass. For [`save_rewritten`].
fn rewritten(store: &Store, moves: &[(String, String)]) -> io::Result<Lists> {
    let one = |file: &str| {
        let (path, mut ids) = store.read_whole(file)?;
        for v in ids.values_mut() {
            let Some(p) = v.as_str() else { continue };
            let (top, tail) = p.split_once('/').map_or((p, None), |(t, r)| (t, Some(r)));
            if let Some((_, new)) = moves.iter().find(|(old, _)| old == top) {
                *v = json!(tail.map_or(new.clone(), |t| format!("{new}/{t}")));
            }
        }
        Ok((path, Value::Object(ids)))
    };
    ["index.json", "folders.json"].into_iter().map(one).collect()
}

fn save_rewritten(store: &Store, lists: Lists) -> io::Result<()> {
    // Each is tried whatever becomes of the other; the first error is returned.
    let mut first = Ok(());
    for (path, ids) in lists {
        first = first.and(store.save_json(&path, &ids));
    }
    first
}

// ---------------------------------------------------------------- who changed what last

fn changed_path(store: &Store) -> std::path::PathBuf {
    store.meta().join("changed.json")
}

/// Notes that `username` saved a change to `file` just now (for Details: "Modified … by …").
/// One journal line per change (card 276: it read, parsed and rewrote the whole file, 3 MB in a
/// big library, on every upload); the whole file is written only when the journal has grown.
/// Who changed a file decides nobody's access, so the kept permission views stay valid.
/// Held by every write of changed.json (lines and whole) and by [`Store::fold_journals`].
pub(crate) static CHANGED_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn note_changed(store: &Store, file: &str, username: &str) -> io::Result<()> {
    // Callers need not hold the store lock: a whole write must not drop a line added meanwhile.
    let _g = CHANGED_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = changed_path(store);
    if store.append_json(&path, file, &json!({ "by": username, "at": now() as i64 }))? {
        store.save_json_unrelated(&path, &Value::Object(store.load_json(&path)))?;
    }
    Ok(())
}

/// Who last changed `file` (username) and when (Unix seconds), where known.
pub fn last_change(store: &Store, file: &str) -> Option<(String, i64)> {
    change_in(&store.load_json(&changed_path(store)), file)
}

/// [`last_change`] from memory while nothing changed, for what is asked at every opening and saving.
pub(crate) fn last_change_kept(store: &Store, file: &str) -> Option<(String, i64)> {
    change_in(&store.load_json_kept(&changed_path(store)), file)
}

fn change_in(all: &Map<String, Value>, file: &str) -> Option<(String, i64)> {
    let v = all.get(file)?;
    Some((v.get("by")?.as_str()?.to_string(), v.get("at").and_then(Value::as_i64).unwrap_or(0)))
}

/// Who last changed each file (file id → username), where known.
pub fn changed_by(store: &Store) -> Map<String, Value> {
    store.load_json(&changed_path(store)).into_iter().filter_map(|(k, v)| Some((k, v.get("by")?.clone()))).collect()
}

// ---------------------------------------------------------------- starred and recent

fn prefs_path(store: &Store, username: &str) -> std::path::PathBuf {
    store.meta().join("people").join(format!("{username}.json"))
}

/// The person's map FOR SHOWING ONLY: a read error gives an empty map. Never let its result
/// reach a write (card 142 slice 0 review round 2: a blip here once fed the Folders lists that
/// were then saved); a change reads inside [`update_prefs`], a check that must not guess uses
/// [`try_prefs`].
pub(crate) fn prefs_for_display(store: &Store, username: &str) -> Map<String, Value> {
    store.load_json(&prefs_path(store, username))
}

/// The person's map, or the read error (only "missing" is empty).
pub(crate) fn try_prefs(store: &Store, username: &str) -> io::Result<Map<String, Value>> {
    store.try_load_json(&prefs_path(store, username))
}

/// The person's map for a read whose answer a browser acts on (settings, card 142 slice 1): as
/// [`try_prefs`], and also an error when the file reads back empty (a save never leaves it so) or
/// is not a JSON object, after one more try. Never an empty map for a file that has content.
pub(crate) fn try_prefs_strict(store: &Store, username: &str) -> io::Result<Map<String, Value>> {
    // Named on its own line: the allow-list test below matches this exact read-only line.
    let read_only = prefs_path(store, username);
    try_json_strict(store, &read_only)
}

/// Any map file read as [`try_prefs_strict`] reads the person's map (card 177 tri-state): Ok(map),
/// Ok(empty) only when the file is missing, Err for a read error, an empty read or damage.
pub(crate) fn try_json_strict(store: &Store, read_only: &std::path::Path) -> io::Result<Map<String, Value>> {
    let (mut p, mut bytes) = store.try_load_json_with_bytes(read_only)?;
    if empty_read(read_only, &bytes) || damaged(&bytes) {
        (p, bytes) = store.try_load_json_with_bytes(read_only)?;
    }
    if empty_read(read_only, &bytes) || damaged(&bytes) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "the settings file is empty or damaged"));
    }
    Ok(p)
}

/// [`starred`] for a check that must not guess (card 319 v3 S4, review r885 M1): a read error is
/// Err, never "no stars".
pub(crate) fn try_starred(store: &Store, user: &User) -> io::Result<Vec<String>> {
    let p = try_prefs_strict(store, &user.username)?;
    match p.get("starred") {
        None => Ok(Vec::new()),
        Some(Value::Array(a)) => Ok(a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()),
        Some(_) => Err(io::Error::new(io::ErrorKind::InvalidData, "the starred list is damaged")),
    }
}

/// An existing file read as 0 bytes: a save never leaves it so, so the READ went wrong.
fn empty_read(path: &std::path::Path, bytes: &[u8]) -> bool {
    bytes.is_empty() && fs::symlink_metadata(path).is_ok()
}

/// Content that is not one JSON object (damaged by hand or a disk fault).
fn damaged(bytes: &[u8]) -> bool {
    !bytes.is_empty() && !matches!(serde_json::from_slice::<Value>(bytes), Ok(Value::Object(_)))
}

/// Person files whose account was removed ([`retire`]): no late save may bring one back.
static RETIRED: std::sync::Mutex<std::collections::BTreeSet<std::path::PathBuf>> = std::sync::Mutex::new(std::collections::BTreeSet::new());

/// One lock per person's file (keyed by its path, so separate stores never share one).
fn person_lock(path: &std::path::Path) -> std::sync::Arc<std::sync::Mutex<()>> {
    static LOCKS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, std::sync::Arc<std::sync::Mutex<()>>>>> =
        std::sync::LazyLock::new(Default::default);
    LOCKS.lock().unwrap_or_else(|e| e.into_inner()).entry(path.to_path_buf()).or_default().clone()
}

/// THE one place a person's file (`people/<username>.json`: stars, folder colours, recent,
/// mentions, the colour scheme, external-content choices) is changed (card 142 slice 0). It takes
/// that person's lock, reads the file fresh, lets `change` edit it, and writes it back whole
/// through [`Store::save_json`] (temp file, flushed, then renamed over). Two saves at once (a star
/// and a folder colour) therefore both survive; before, each read the file, changed its part and
/// wrote everything back, so the slower one silently undid the other. Nothing else may write the
/// file (`only_update_prefs_writes_the_persons_file` checks the source).
pub(crate) fn update_prefs<R>(store: &Store, username: &str, change: impl FnOnce(&mut Map<String, Value>) -> R) -> io::Result<R> {
    try_update_prefs(store, username, |p| Ok(change(p)))
}

/// [`update_prefs`] for a change that may fail: on `Err` nothing is written. A change that
/// leaves the map as it was writes nothing either.
pub(crate) fn try_update_prefs<R>(store: &Store, username: &str, change: impl FnOnce(&mut Map<String, Value>) -> io::Result<R>) -> io::Result<R> {
    let path = prefs_path(store, username);
    let lock = person_lock(&path);
    let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
    // A late save for an account removed since (a file opened just before): nothing comes back.
    if RETIRED.lock().unwrap_or_else(|e| e.into_inner()).contains(&path) {
        if !crate::auth::users(store).iter().any(|u| u.username == username) {
            return Err(io::Error::new(io::ErrorKind::NotFound, format!("{username}'s account was removed; nothing saved")));
        }
        // A new account with the same name: it starts from an empty file.
        RETIRED.lock().unwrap_or_else(|e| e.into_inner()).remove(&path);
    }
    // Only "missing" means empty. Any other read error (a network share blip, EIO) stops here,
    // before `change` runs, so the change is never applied to an empty map and saved over the
    // stars and colours (card 142 slice 0 review, blocker 1). The map `change` edits comes from
    // the SAME read that is checked below (review round 3: a separate later read that came back
    // short was turned into an empty map by the store and saved over everything). It goes
    // through the store, so its generation, journal replay and `.tmp` recovery all still apply.
    let load = || store.try_load_json_with_bytes(&path);
    let empty_read = |bytes: &[u8]| empty_read(&path, bytes);
    let (mut p, mut bytes) = load()?;
    if empty_read(&bytes) || damaged(&bytes) {
        // A short or empty read with no error (a share hiccup) looks damaged too: read once more.
        (p, bytes) = load()?;
    }
    if empty_read(&bytes) {
        return Err(io::Error::other(format!("Couldn't read {username}'s settings just now; nothing changed. Try again.")));
    }
    let set_aside = damaged(&bytes);
    if set_aside {
        // Damaged (by hand or a disk fault; a save never leaves it so): kept aside, never lost.
        // Each damaged copy gets its own name, so an earlier one is never overwritten.
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let mut bad = std::path::PathBuf::from(format!("{}.bad-{stamp}", path.display()));
        let mut n = 1;
        while fs::symlink_metadata(&bad).is_ok() {
            n += 1;
            bad = std::path::PathBuf::from(format!("{}.bad-{stamp}-{n}", path.display()));
        }
        eprintln!("{} is damaged: kept as {} and started again.", path.display(), bad.display());
        fs::rename(&path, &bad)?;
        // The store reads a damaged file with nothing beside it as empty: start from that.
        p = Map::new();
    }
    let before = p.clone();
    let out = change(&mut p)?;
    if p != before {
        fs::create_dir_all(store.meta().join("people"))?;
        // A damaged file set aside may have held mount/library keys: that save always counts.
        if !set_aside && only_view_keys_changed(&before, &p) {
            // Card 334: opening a file, a star, a colour... decide nobody's view, so every
            // person's kept permission view stays (before, each one was thrown away).
            store.save_json_unrelated(&path, &Value::Object(p))?;
        } else {
            store.save_json(&path, &Value::Object(p))?;
        }
    }
    Ok(out)
}

/// Keys of a person's file that only change how things LOOK to that person, never who may see
/// what (card 334). Anything else (the mount key, the chosen library folders, any key added later)
/// still moves the permission count, so a new key is safe by default.
const VIEW_ONLY_KEYS: [&str; 6] = ["opened", "mentions", "starred", "colours", "external", "drive_notices"];

/// Whether every key that differs between `a` and `b` is in [`VIEW_ONLY_KEYS`].
fn only_view_keys_changed(a: &Map<String, Value>, b: &Map<String, Value>) -> bool {
    a.keys().chain(b.keys()).filter(|k| a.get(*k) != b.get(*k)).all(|k| VIEW_ONLY_KEYS.contains(&k.as_str()))
}

/// Tests: puts a whole map in place, through [`update_prefs`].
/// [`retire_to`] the server owner there is now.
#[cfg(test)]
pub fn retire(store: &Store, username: &str) -> io::Result<Option<String>> {
    let owner = sharing::server_owner(store);
    crate::drives::retire_name(store, username, &owner)?;
    crate::notes::hand_over(store, username, username, &owner).map_err(io::Error::other)?;
    retire_to(store, username, &owner, false).map(|away| away.folder)
}

/// [`remove`] as a page from before card 694 asks for it, by the first owner.
#[cfg(test)]
pub fn remove_account(store: &Store, username: &str) -> Result<Option<String>, String> {
    let by = sharing::server_owner(store);
    remove(store, username, &Ask { by: &by, id: None, end_links: false }).map(|away| away.folder).map_err(|(_, why)| why)
}

#[cfg(test)]
pub(crate) fn replace_prefs(store: &Store, username: &str, p: &Map<String, Value>) -> io::Result<()> {
    update_prefs(store, username, |now| *now = p.clone())
}

/// A list inside the person's map, as strings.
fn strings(p: &Map<String, Value>, key: &str) -> Vec<String> {
    p.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

/// An object inside the person's map (empty when missing).
fn object(p: &Map<String, Value>, key: &str) -> Map<String, Value> {
    p.get(key).and_then(Value::as_object).cloned().unwrap_or_default()
}

/// Starred items as "f:<file id>" / "d:<folder id>".
pub fn starred(store: &Store, user: &User) -> Vec<String> {
    strings(&prefs_for_display(store, &user.username), "starred")
}

pub fn set_star(store: &Store, user: &User, item: &str, on: bool) -> io::Result<()> {
    update_prefs(store, &user.username, |p| {
        let mut list = strings(p, "starred");
        list.retain(|i| i != item);
        if on {
            list.insert(0, item.to_string());
        }
        p.insert("starred".into(), json!(list));
    })
}

// ---------------------------------------------------------------- settings that follow you

/// Milliseconds since 1970 on the server's clock: the time a setting is stamped with.
pub(crate) fn now_millis() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Why a settings read or save did not happen, and so which answer the route gives.
#[derive(Debug, PartialEq)]
pub enum SettingsError {
    /// The request was wrong (unknown name, bad value, too large): 400. Nothing saved.
    Refused(String),
    /// What is saved could not be read or is damaged: 503. Nothing saved, nothing guessed.
    Unreadable(String),
}

impl SettingsError {
    pub fn message(&self) -> &str {
        match self {
            SettingsError::Refused(m) | SettingsError::Unreadable(m) => m,
        }
    }
}

/// The `settings` object inside a person's map. Missing = none chosen yet. Anything that is not
/// an object (hand-edited, a disk fault) is an error: it is never treated as empty, which would
/// let a browser think nothing was chosen and fill the account from its own copy.
fn settings_area(p: &Map<String, Value>) -> Result<Map<String, Value>, SettingsError> {
    match p.get("settings") {
        None => Ok(Map::new()),
        Some(Value::Object(o)) => Ok(o.clone()),
        Some(_) => Err(SettingsError::Unreadable("Your saved settings are damaged; nothing changed.".into())),
    }
}

/// The colour scheme chosen before settings had their own area (card 121's `appearance`) is read
/// as `scheme` from the start of time (`t` 0), so any later choice wins. It is never written back.
fn with_legacy(p: &Map<String, Value>, mut shown: Map<String, Value>) -> Map<String, Value> {
    if !shown.contains_key("scheme")
        && let Some(word) = p.get("appearance").and_then(Value::as_str)
        && starbase_design::settings::check("scheme", &json!(word)).is_ok()
    {
        shown.insert("scheme".into(), json!({ "v": word, "t": 0 }));
    }
    shown
}

/// The person's settings, `{name: {"v", "t"}}`, read strictly: a read error, an empty or damaged
/// file, or a damaged entry is an error, never an empty answer (an empty answer means "nothing
/// chosen", and the browser may act on it).
pub fn settings(store: &Store, user: &User) -> Result<Map<String, Value>, SettingsError> {
    let p = try_prefs_strict(store, &user.username)
        .map_err(|e| SettingsError::Unreadable(format!("Couldn't read your settings just now ({e}). Try again.")))?;
    let area = settings_area(&p)?;
    let shown = starbase_design::settings::shown(&area).map_err(SettingsError::Unreadable)?;
    Ok(with_legacy(&p, shown))
}

/// Whether `changes` would have this person's text files read another way.
fn picks_another_region(mut area: Map<String, Value>, changes: &Value, now: u64) -> bool {
    let was = crate::text_region::chosen(&area);
    starbase_design::settings::merge(&mut area, changes, now).is_ok() && crate::text_region::chosen(&area) != was
}

/// Card 691, before [`change_settings`] and without the store lock: another region notes the one the person's text files
/// are read with now, and files put in by hand get their ids for that here.
pub fn before_another_region(store: &Store, user: &User, changes: &Value, now: u64) -> Result<(), SettingsError> {
    if !settings(store, user).is_ok_and(|area| picks_another_region(area, changes, now)) {
        return Ok(());
    }
    let walked = store.rewalk_unlocked(&crate::store::LOCK);
    walked.map(|_| ()).map_err(|e| SettingsError::Unreadable(format!("Couldn't save your settings just now ({e}). Try again.")))
}

/// Saves `changes` (`{name: {"v": value, "t": millis?}}`) to the person's own settings at server
/// time `now` and returns them all, merged. All or nothing: one refused change saves none.
/// The caller holds the store lock, so that no copy or move comes between another region and the notes of the old one.
pub fn change_settings(store: &Store, user: &User, changes: &Value, now: u64) -> Result<Map<String, Value>, SettingsError> {
    let mut why = None;
    let out = try_update_prefs(store, &user.username, |p| {
        let fail = |e: SettingsError, why: &mut Option<SettingsError>| {
            let m = e.message().to_string();
            *why = Some(e);
            io::Error::other(m)
        };
        let mut area = settings_area(p).map_err(|e| fail(e, &mut why))?;
        // A damaged entry anywhere stops the save: nothing is written over or beside it.
        let shown = starbase_design::settings::shown(&area).map_err(|e| fail(SettingsError::Unreadable(e), &mut why))?;
        let was = crate::text_region::chosen(&shown);
        starbase_design::settings::merge(&mut area, changes, now).map_err(|e| fail(SettingsError::Refused(e), &mut why))?;
        if crate::text_region::chosen(&area) != was {
            let kept = crate::text_region::keep_for(store, &user.username, &was);
            kept.map_err(|_| fail(SettingsError::Unreadable(crate::text_region::CHOICE_WAITS.into()), &mut why))?;
        }
        // An empty area is left out, so a save that changes nothing writes nothing.
        if !area.is_empty() || p.contains_key("settings") {
            p.insert("settings".into(), Value::Object(area.clone()));
        }
        Ok(with_legacy(p, starbase_design::settings::shown(&area).map_err(|e| fail(SettingsError::Unreadable(e), &mut why))?))
    });
    match out {
        Ok(m) => Ok(m),
        Err(e) => Err(why.unwrap_or_else(|| SettingsError::Unreadable(format!("Couldn't save your settings just now ({e}). Try again.")))),
    }
}

/// The colour scheme `user` picked in Settings > Appearance ("system", "light" or "dark"; card 121):
/// the account's `scheme` setting (or the older `appearance` choice). `None`: never picked, reset,
/// or unreadable just now.
pub fn appearance(store: &Store, user: &User) -> Option<String> {
    settings(store, user).ok()?.get("scheme")?.get("v")?.as_str().map(str::to_string)
}

/// Saves the colour scheme choice as the account's `scheme` setting. Only the three known words.
pub fn set_appearance(store: &Store, user: &User, scheme: &str) -> Result<(), String> {
    if !matches!(scheme, "system" | "light" | "dark") {
        return Err("Pick system, light or dark.".into());
    }
    change_settings(store, user, &json!({ "scheme": { "v": scheme } }), now_millis()).map(|_| ()).map_err(|e| e.message().to_string())
}

/// Folder colours `user` picked (folder id → "#RRGGBB"). Personal, as in Drive: they only change
/// how the folders look to that person.
pub fn colours(store: &Store, user: &User) -> Map<String, Value> {
    prefs_for_display(store, &user.username).get("colours").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// Sets (or with "" clears) a folder's colour for `user`. Only "#RRGGBB" is kept.
pub fn set_colour(store: &Store, user: &User, folder: &str, colour: &str) -> io::Result<()> {
    let ok = colour.len() == 7 && colour.starts_with('#') && colour[1..].chars().all(|c| c.is_ascii_hexdigit());
    update_prefs(store, &user.username, |p| {
        let mut all = object(p, "colours");
        if ok {
            all.insert(folder.to_string(), json!(colour.to_uppercase()));
        } else {
            all.remove(folder);
        }
        p.insert("colours".into(), Value::Object(all));
    })
}

/// When `user` last opened each file (file id → Unix seconds), newest kept to 100.
pub fn opened(store: &Store, user: &User) -> Map<String, Value> {
    prefs_for_display(store, &user.username).get("opened").and_then(Value::as_object).cloned().unwrap_or_default()
}

pub fn note_opened(store: &Store, user: &User, file: &str) -> io::Result<()> {
    update_prefs(store, &user.username, |p| {
        // Opening a file clears its "mentioned you" marker.
        if let Some(m) = p.get_mut("mentions").and_then(Value::as_object_mut) {
            m.remove(file);
        }
        let mut list: Vec<(String, i64)> =
            object(p, "opened").into_iter().filter_map(|(k, v)| Some((k, v.as_i64()?))).filter(|(k, _)| k != file).collect();
        list.push((file.to_string(), now() as i64));
        list.sort_by_key(|(_, t)| -t);
        list.truncate(100);
        p.insert("opened".into(), Value::Object(list.into_iter().map(|(k, t)| (k, json!(t))).collect()));
    })
}

/// Files where someone mentioned `user` in a comment and they haven't opened it since
/// (file id -> `{by, at}`): the "mentioned you" marker in the file list.
pub fn mentions(store: &Store, user: &User) -> Map<String, Value> {
    prefs_for_display(store, &user.username).get("mentions").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// The most mentions kept per person (oldest dropped first).
const MAX_MENTIONS: usize = 200;

/// Records that `by` mentioned `username` in a comment on `file`.
pub fn note_mention(store: &Store, username: &str, file: &str, by: &str) -> io::Result<()> {
    update_prefs(store, username, |p| {
        let mut m = object(p, "mentions");
        m.insert(file.to_string(), json!({ "by": by, "at": now() as i64 }));
        while m.len() > MAX_MENTIONS {
            let Some(oldest) = m.iter().min_by_key(|(_, v)| v["at"].as_i64().unwrap_or(0)).map(|(k, _)| k.clone()) else { break };
            m.remove(&oldest);
        }
        p.insert("mentions".into(), Value::Object(m));
    })
}

// ---------------------------------------------------------------- external content

/// The most files whose external-content choice is kept per person (oldest dropped first).
const MAX_EXTERNAL: usize = 2000;

/// Whether `user` lets formulas in `file` fetch from the web (IMAGE pictures), as in Excel and
/// Google Sheets: a choice they made ("Allow" in the bar, or a file marked blocked when it came
/// from outside) wins; otherwise only their own files are allowed (`own`: in their own folder
/// and last changed by them). docs/privacy.md, "External content".
pub fn external_allowed(store: &Store, user: &User, file: &str, own: bool) -> bool {
    external_chosen(store, user, file).unwrap_or(own)
}

/// What is kept about it for `user` and `file`, if anything is.
pub fn external_chosen(store: &Store, user: &User, file: &str) -> Option<bool> {
    prefs_for_display(store, &user.username).get("external")?.get(file)?.as_bool()
}

/// [`external_allowed`] for `file`, which is at `path` now: the one rule for the editors and for a copy
/// made from it (card 629).
pub fn external_now(store: &Store, user: &User, file: &str, path: &str) -> bool {
    let own = crate::store::space_of(path) == user.username && last_change(store, file).is_none_or(|(by, _)| by == user.username);
    external_allowed(store, user, file, own)
}

/// Remembers `user`'s choice for `file` (true: allowed; false: blocked until they allow it).
pub fn set_external(store: &Store, user: &User, file: &str, allowed: bool) -> io::Result<()> {
    update_prefs(store, &user.username, |p| {
        let mut all = object(p, "external");
        all.remove(file);
        while all.len() >= MAX_EXTERNAL {
            let Some(first) = all.keys().next().cloned() else { break };
            all.remove(&first);
        }
        all.insert(file.to_string(), json!(allowed));
        p.insert("external".into(), Value::Object(all));
    })
}

#[cfg(test)]
#[path = "spaces_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "spaces_turn_on_tests.rs"]
mod turn_on_tests;
