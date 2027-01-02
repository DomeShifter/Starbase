//! Card 702: turning accounts on, the one-time move of what is at the top into people's own
//! folders (see the top of spaces.rs). It happens whole or not at all, except for a power cut in the
//! middle ([`put_back`]: every file is kept, versions and shares may not be): whatever can't be moved is
//! named, everything goes back to its place and no account is made, so it can be tried again.
//! Before, one disk connected inside the files folder stopped it half way: the account was made,
//! some files were left hidden in `.moving-…`, and the server never started again.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use super::*;
use crate::chown::{give_it, mend};
use crate::store::whole_change::twice;

/// Where things wait while they are moved (`.moving-` and 8 letters of a random number).
const WAITING: &str = ".moving-";

/// An empty folder in the waiting folder, made once everyone has a folder of their own: from then on
/// a top folder with a person's name is theirs. A top name with a dot never waits, so none is it.
const PLACING: &str = ".placing";

/// Folders a NAS, Windows or the disk itself keeps at the top of a share: nobody's files.
const SYSTEM: [&str; 7] = ["@eaDir", "#recycle", "#snapshot", "@Recycle", "lost+found", "$RECYCLE.BIN", "System Volume Information"];

pub(crate) fn system(name: &str) -> bool {
    SYSTEM.iter().any(|s| s.eq_ignore_ascii_case(name))
}

/// Whether everyone has a folder of their own already. A layout.json that can't be read is an
/// error, never "not yet": moving a second time would put everybody's folder into the owner's.
fn migrated(store: &Store) -> io::Result<bool> {
    let layout = try_json_strict(store, &layout_path(store)).map_err(|e| {
        io::Error::new(e.kind(), format!(
            "{OWN_FOLDERS}{} can't be read ({e}). Nothing was moved. Put a good copy back, for example from a backup. Without one: if everyone's files are in folders with their usernames already, write {{\"layout\": \"spaces\"}} into it as its only text. Then start Starbase again.",
            layout_path(store).display()
        ))
    })?;
    Ok(layout.get("layout").and_then(Value::as_str) == Some("spaces"))
}

/// Makes the server's owner (`username`) with `make` and gives them what is in the files folder. When that can't
/// be moved there is no account and nothing was moved; `refused` gets why, in words for the person.
/// Call under the store lock.
pub(crate) fn first_owner<E>(
    store: &Store,
    username: &str,
    make: impl FnOnce() -> Result<User, E>,
    refused: impl Fn(String) -> E,
) -> Result<User, E> {
    let checked = migrated(store).and_then(|done| {
        let moves = store.spaces && !done;
        if moves {
            let found = own_folders(store, &[])?;
            if !found.is_empty() {
                return Err(no_layout(store, &found, false));
            }
            what_moves(store, username)?;
        }
        Ok(moves)
    });
    let moves = match checked {
        Ok(moves) => moves,
        Err(e) => {
            eprintln!("The first account was not made: {e}");
            return Err(refused(e.to_string()));
        }
    };
    // There before the account is: cut off between the two, the next start knows the move isn't done.
    let begun = store.full(&format!("{WAITING}{}", crate::store::random_hex(4)));
    if moves && fs::create_dir(&begun).is_ok() {
        crate::store::sync_dir(&store.root);
    }
    let user = make().inspect_err(|_| remove_waiting(&begun))?;
    let Err(e) = move_in(store) else { return Ok(user) };
    eprintln!("The first account was not made: {e}");
    match twice(|| crate::auth::forget_first(store, &user.username)) {
        Ok(()) => {
            remove_waiting(&begun);
            Err(refused(e.to_string()))
        }
        Err(also) => {
            eprintln!("The account {:?} could not be taken back: {also}", user.username);
            Err(refused(format!("{e} The account is there all the same. Restart Starbase once this is mended.")))
        }
    }
}

/// Why nothing was moved while the accounts can't be read.
pub(crate) const ACCOUNTS_UNREAD: &str = "Starbase can't read the accounts right now, so nothing was moved. Try again in a moment.";

/// The same for the log of a server that can't start: a damaged list doesn't mend by itself.
pub(crate) fn both_lists(store: &Store) -> String {
    format!(
        "it can't read the accounts in {}, and {} is missing or doesn't say whether everyone has a folder of their own. Nothing was moved. Put good copies of both files back, from the same backup. Without a good copy of the second one: if everyone's files are in folders with their usernames already, write {{\"layout\": \"spaces\"}} into it as its only text. Then start Starbase again. The Docker guide has more under \"Starbase doesn't start\".",
        crate::auth::users_path(store).display(),
        layout_path(store).display()
    )
}

/// How the text begins when layout.json is missing, can't be read or doesn't say so.
pub(crate) const OWN_FOLDERS: &str = "It looks as if everyone has a folder of their own already, and ";

/// The folders waiting things are in, also an empty one: a move was cut off, and isn't done yet.
fn waiting(store: &Store) -> Vec<PathBuf> {
    let Ok(all) = fs::read_dir(&store.root) else { return Vec::new() };
    let mut out: Vec<PathBuf> = all.flatten().filter(|e| ours(&e.file_name()) && e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect();
    out.sort();
    out
}

/// Whether a move that was cut off had begun to put things in people's own folders.
fn placing(store: &Store) -> bool {
    waiting(store).iter().any(|dir| dir.join(PLACING).is_dir())
}

/// Folders at the top that are people's own already: named after one of `names` with something in
/// it, or with a bin of its own (not one connected from outside), and shared drives.
fn own_folders(store: &Store, names: &[String]) -> io::Result<Vec<String>> {
    let mounts = crate::mounts::below(&store.root);
    // One that can't be looked into may have something in it.
    let filled = |rel: &str| match fs::read_dir(store.full(rel)) {
        Ok(mut entries) => entries.next().is_some(),
        Err(e) => !matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory),
    };
    let mut found = Vec::new();
    for e in fs::read_dir(&store.root)? {
        let name = e?.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || system(&name) {
            continue;
        }
        let bin = join(&name, ".bin");
        if (names.contains(&name) && filled(&name))
            || (store.full(&bin).is_dir() && !mounts.contains(&bin))
            || (name.starts_with('+') && store.full(&join(&name, ".drive.json")).exists())
        {
            found.push(name);
        }
    }
    found.sort();
    Ok(found)
}

/// Which file is missing, what was `found`, and what to do. `rename`: whether they can be folders
/// from before there were accounts.
fn no_layout(store: &Store, found: &[String], rename: bool) -> io::Error {
    let shown = found.iter().take(5).map(|n| format!("{n:?}")).collect::<Vec<_>>().join(", ");
    let there = match found.len() {
        0 => String::new(),
        1..=5 => format!(" In the files folder there is {shown}."),
        n => format!(" In the files folder there is {shown} and {} more.", n - 5),
    };
    let rename = if rename { " If they are folders from before there were accounts, give them other names." } else { "" };
    io::Error::other(format!(
        "{OWN_FOLDERS}{} is missing or doesn't say so.{there} Nothing was moved. Put a good copy of that file back, for example from a backup. Without one: if everyone's files are in folders with their usernames already, write {{\"layout\": \"spaces\"}} into it as its only text.{rename} Then start Starbase again. The Docker guide has more under \"Starbase doesn't start\".",
        layout_path(store).display()
    ))
}

/// Moves a server from before into people's own folders (see the top of spaces.rs). Returns how
/// many things were moved. Safe to call at every start: it does nothing once done. More than one
/// account without layout.json is an error, whatever is there: the first account wrote that file.
/// The owner alone may be one whose move was cut off. After an error everything is where it was.
/// Call under the store lock.
pub fn migrate(store: &Store) -> io::Result<usize> {
    if !store.spaces || migrated(store)? {
        return Ok(0);
    }
    let users = crate::auth::load_to_change(store).map_err(|_| io::Error::other(ACCOUNTS_UNREAD))?;
    let names: Vec<String> = users.iter().map(|u| crate::auth::to_user(u).username).collect();
    if !users.iter().any(|u| crate::auth::to_user(u).owner) {
        return Ok(0);
    }
    let mut found = own_folders(store, &names)?;
    let alone = names.len() <= 1;
    if alone && !waiting(store).is_empty() {
        // Made by the move that was cut off.
        found.retain(|f| !names.contains(f));
    }
    if !alone || !found.is_empty() {
        // One with a bin of its own, or a drive, is not from before; another name wouldn't help.
        return Err(no_layout(store, &found, alone && found.iter().all(|f| names.contains(f))));
    }
    move_in(store)
}

/// The move, for a server that [`migrate`] or [`first_owner`] looked at.
pub(super) fn move_in(store: &Store) -> io::Result<usize> {
    if !store.spaces || migrated(store)? {
        return Ok(0);
    }
    let users: Vec<User> =
        crate::auth::load_to_change(store).map_err(|_| io::Error::other(ACCOUNTS_UNREAD))?.iter().map(crate::auth::to_user).collect();
    let Some(owner) = users.iter().find(|u| u.owner).map(|u| u.username.clone()) else { return Ok(0) };
    let names: Vec<String> = users.iter().map(|u| u.username.clone()).collect();
    let (mut tops, left) = what_moves(store, &owner)?;
    if placing(store) {
        // These have their place already.
        tops.retain(|t| !(names.iter().any(|n| t == n.as_str()) && store.root.join(t).is_dir()));
    }
    let mut index = store.synced_index()?;
    store.synced_folders()?;
    // Card 691: until now every file was the owner's, but for those that have their place already.
    let theirs = |path: &str| placing(store) && names.iter().any(|n| n == crate::store::space_of(path));
    crate::text_region::keep_before_sign_in(store, &index, &owner, |path| !theirs(path))?;
    let before = store.before(&index, &["bin.json", "sharing.json"])?;
    let mut steps = Steps::default();
    match move_all(store, &owner, &names, &tops, &index, &mut steps) {
        Ok(moved) => {
            for dir in &steps.emptied {
                let _ = fs::remove_dir(dir);
            }
            // Of a move that was cut off before this one; only when nothing is left in them.
            waiting(store).iter().for_each(|dir| remove_waiting(dir));
            for line in left {
                println!("{line}");
            }
            Ok(moved)
        }
        Err(e) => {
            let back = steps.back();
            // Nothing written yet: a full disk must not turn this into another error.
            if back.is_ok() && !steps.records { Err(e) } else { Err(store.take_back(before, &mut index, e, back)) }
        }
    }
}

/// The move itself. layout.json is written last: until then every step can be taken back.
fn move_all(
    store: &Store,
    owner: &str,
    names: &[String],
    tops: &[OsString],
    index: &BTreeMap<String, String>,
    steps: &mut Steps,
) -> io::Result<usize> {
    // Old per-file owners, before paths change.
    let old_owner: Vec<(String, String, String)> = index
        .iter()
        .filter_map(|(id, path)| sharing::old_owner(store, id).filter(|o| names.contains(o)).map(|o| (id.clone(), path.clone(), o)))
        .collect();
    // A top-level folder already named after a person would be taken for their own folder:
    // those are moved too (into the owner's folder), so first get them out of the way.
    let staging = store.full(&format!("{WAITING}{}", crate::store::random_hex(4)));
    steps.make(&staging)?;
    let mut waiting = Vec::new();
    for name in tops {
        let from = store.root.join(name);
        match steps.rename(&from, &staging.join(name)) {
            Ok(()) => waiting.push(name),
            // An empty disk, or a folder of the system's: nothing of anybody's is in it.
            Err(e) if from.is_dir() => match look(store, &name.to_string_lossy(), &BTreeSet::new())? {
                Look::Files => return Err(cant_move(&from, &e)),
                Look::Empty => println!("Left {} where it is: it can't be moved ({e}), and Starbase finds no files in it.", from.display()),
                Look::Closed(at) => println!("Left {} where it is. {}", from.display(), closed(&at)),
            },
            Err(e) => return Err(cant_move(&from, &e)),
        }
    }
    for u in names {
        let own = store.full(u);
        let there = own.is_dir();
        if !there {
            steps.make(&own)?;
        }
        if there && u == owner {
            can_write(&own)?;
        }
    }
    // On the disk before anything has its place.
    let begun = staging.join(PLACING);
    steps.make(&begun)?;
    for dir in [&staging, &store.root] {
        crate::store::sync_dir(dir);
    }
    let mut moves: Vec<(String, String)> = Vec::new();
    for name in waiting {
        let from = staging.join(name);
        let shown = name.to_string_lossy();
        // A file at the top goes home to whoever it belonged to.
        let who = old_owner.iter().find(|(_, p, _)| *p == shown).map_or(owner, |(_, _, o)| o);
        let target = free_name(store, who, &shown, from.is_dir())?;
        // A name that isn't proper text keeps its own letters.
        let to = store.full(who).join(if name.to_str().is_some() { OsStr::new(&target) } else { name.as_os_str() });
        steps.rename(&from, &to).map_err(|e| cant_move(&store.root.join(name), &e))?;
        moves.push((shown.into_owned(), join(who, &target)));
    }
    steps.records = true;
    // All at once: a later move must not catch a path an earlier one produced.
    save_rewritten(store, rewritten(store, &moves)?).map_err(cant_save)?;
    // Bin: the old shared bin goes into the owner's bin.
    let old_bin = store.root.join(".bin");
    if old_bin.is_dir() {
        let new_bin = store.full(owner).join(".bin");
        if !new_bin.is_dir() {
            steps.make(&new_bin)?;
        }
        let (bin_index, mut bins) = store.read_whole("bin.json")?;
        for e in fs::read_dir(&old_bin)? {
            let e = e?;
            steps.rename(&e.path(), &new_bin.join(e.file_name())).map_err(|why| cant_move(&e.path(), &why))?;
            let name = e.file_name().to_string_lossy().into_owned();
            if let Some(mut info) = bins.remove(&name) {
                if let Some(o) = info.get("original").and_then(Value::as_str) {
                    info["original"] = json!(join(owner, o));
                }
                bins.insert(format!("{owner}/{name}"), info);
            }
        }
        store.save_json(&bin_index, &Value::Object(bins)).map_err(cant_save)?;
        steps.emptied.push(old_bin);
    }
    // Files someone else made inside the owner's folders: they keep editing them.
    let index = store.synced_index()?;
    for (id, _, o) in &old_owner {
        if let Some(path) = index.get(id)
            && crate::store::space_of(path) != o
        {
            let mut share = sharing::get(store, Item::File(id));
            if !share.people.iter().any(|(p, _)| p == o) {
                share.people.push((o.clone(), Role::Edit));
                sharing::set(store, Item::File(id), &share).map_err(cant_save)?;
            }
        }
    }
    // On the disk before the file that says so: after a power cut that file must not say more than
    // is true.
    steps.flush();
    store.save_json(&layout_path(store), &json!({ "layout": "spaces", "since": now() as i64, "moved": moves.len() })).map_err(cant_save)?;
    steps.emptied.extend([begun, staging]);
    Ok(moves.len())
}

enum Step {
    Made(PathBuf),
    Renamed(PathBuf, PathBuf),
}

/// What was done on the disk so far, so that it can be undone.
#[derive(Default)]
pub(super) struct Steps {
    done: Vec<Step>,
    /// Folders with nothing left in them once all is done.
    emptied: Vec<PathBuf>,
    /// Whether the lists of files may say something new.
    records: bool,
}

/// A rename that never replaces something.
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(test)]
    if let Some(e) = super::turn_on_tests::refuses(from) {
        return Err(e);
    }
    match fs::symlink_metadata(to) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => fs::rename(from, to),
        Err(e) => Err(e),
        Ok(_) => Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("{} is there already", to.display()))),
    }
}

impl Steps {
    pub(super) fn make(&mut self, dir: &Path) -> io::Result<()> {
        // The folder it would be in is the one to mend.
        fs::create_dir(dir).map_err(|e| cant_write(dir.parent().unwrap_or(dir), &e))?;
        self.done.push(Step::Made(dir.to_path_buf()));
        Ok(())
    }

    fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        rename_new(from, to)?;
        self.done.push(Step::Renamed(from.to_path_buf(), to.to_path_buf()));
        Ok(())
    }

    /// Flushes every folder a step took something from or put something in.
    fn flush(&self) {
        let touched = self.done.iter().flat_map(|step| match step {
            Step::Made(dir) => vec![dir.parent()],
            Step::Renamed(from, to) => vec![from.parent(), to.parent()],
        });
        for dir in touched.flatten().collect::<BTreeSet<_>>() {
            crate::store::sync_dir(dir);
        }
    }

    /// Everything back, the last step first. One that fails doesn't stop the others.
    fn back(&mut self) -> io::Result<()> {
        let mut first = Ok(());
        for step in self.done.drain(..).rev() {
            let (from, to) = match step {
                // Only when nothing is in it. Before what was there earlier goes back to its name.
                Step::Made(dir) => {
                    let _ = fs::remove_dir(dir);
                    continue;
                }
                Step::Renamed(from, to) => (from, to),
            };
            let done = twice(|| rename_new(&to, &from));
            if let Err(e) = &done {
                eprintln!("{} could not go back to {}: {e}", to.display(), from.display());
            }
            first = first.and(done);
        }
        first
    }
}

// ---------------------------------------------------------------- what can be moved

const TAKE_OUT: &str = "out of your Docker command or Compose file (-v or volumes), start Starbase again and make the owner's account if there is none yet. Then connect it once more as the Docker guide says under \"Separate Starbase Drive and Photos locations\".";

/// The names at the top that go into people's folders, `owner`'s unless a file was somebody else's.
/// A disk or folder connected from outside can't go along: one without files stays where it is, one
/// with files is an error that names it (left at the top nobody would see them), and so is one at a
/// place things have to go to. Returns what moves and what to say about what stays. Changes nothing.
pub(super) fn what_moves(store: &Store, owner: &str) -> io::Result<(Vec<OsString>, Vec<String>)> {
    let mounts = crate::mounts::below(&store.root);
    let (mut out, mut left, mut nas) = (Vec::new(), Vec::new(), BTreeSet::new());
    for e in fs::read_dir(&store.root)? {
        let name = e?.file_name();
        let shown = name.to_string_lossy();
        if shown.starts_with('.') {
            continue;
        }
        if system(&shown) {
            // Only said, so no error counts here.
            if matches!(look(store, &shown, &mounts), Ok(Look::Files)) {
                nas.insert(format!("\"{shown}\""));
            }
            continue;
        }
        if let Some(at) = mounts.iter().find(|m| crate::mounts::within(m, &shown)) {
            let here = store.full(&shown);
            match look(store, &shown, &mounts)? {
                Look::Files => {
                    return Err(io::Error::other(format!(
                        "\"{shown}\" has files in it, and a disk or folder from outside is connected at {at}. With accounts, everyone has a folder of their own, and nobody would see these files. Nothing was changed. Take the line for {at} {TAKE_OUT}",
                        at = store.full(at).display()
                    )));
                }
                Look::Empty => left.push(format!(
                    "Left {} where it is: a disk or folder from outside is connected there, and Starbase finds no files in it to move.",
                    here.display()
                )),
                Look::Closed(at) => {
                    left.push(format!("Left {} where it is: a disk or folder from outside is connected there. {}", here.display(), closed(&at)));
                }
            }
            continue;
        }
        out.push(name);
    }
    if !nas.is_empty() {
        left.push(format!(
            "Left {} in {} where they are: a NAS or disk keeps its own things there. Drive no longer shows the files in them, now that everyone has a folder of their own. Is one of them yours? Copy it into a person's folder.",
            nas.into_iter().collect::<Vec<_>>().join(", "),
            store.root.display()
        ));
    }
    out.sort();
    let old_bin = store.full(".bin");
    let binned = match fs::read_dir(&old_bin) {
        Ok(mut entries) => entries.next().is_some(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(cant_move(&old_bin, &e)),
    };
    let in_the_way =
        |m: &&String| (**m == owner && (binned || !out.is_empty())) || (binned && (crate::mounts::within(m, ".bin") || **m == join(owner, ".bin")));
    if let Some(at) = mounts.iter().find(in_the_way) {
        let easy =
            if at == owner && !crate::auth::any_users(store).unwrap_or(true) { "The easy way: choose another username. Or take" } else { "Take" };
        return Err(io::Error::other(format!(
            "A disk or folder from outside is connected at {at}. The files that are here already go into the owner's own folder, and Starbase can't move them across that. Nothing was changed. {easy} the line for {at} {TAKE_OUT}",
            at = store.full(at).display()
        )));
    }
    Ok((out, left))
}

/// What a look into a folder at the top gave.
enum Look {
    /// A file that would show in Drive.
    Files,
    Empty,
    /// No file seen, but this folder may not be read.
    Closed(PathBuf),
}

/// Whether Starbase finds a file in `rel` (or it is one) that would show in Drive. Not counted:
/// people's connected folders (those are in their right place), a disk with another Starbase's
/// files, and the folders of a NAS ([`SYSTEM`]). An error that isn't about rights is one: a share
/// that doesn't answer isn't empty.
fn look(store: &Store, rel: &str, mounts: &BTreeSet<String>) -> io::Result<Look> {
    let full = store.full(rel);
    let unsure = |e: io::Error| match e.kind() {
        io::ErrorKind::NotFound => Ok(Look::Empty),
        io::ErrorKind::PermissionDenied => Ok(Look::Closed(full.clone())),
        _ => Err(io::Error::new(
            e.kind(),
            format!("{} can't be looked at: {e}. Nothing was changed. Check that disk or connection, then try again.", full.display()),
        )),
    };
    let kind = match fs::symlink_metadata(&full) {
        Ok(m) => m.file_type(),
        Err(e) => return unsure(e),
    };
    if !kind.is_dir() {
        return Ok(if kind.is_file() { Look::Files } else { Look::Empty });
    }
    if crate::mounts::private_path(rel) || (mounts.contains(rel) && full.join(".starsheets").is_dir()) {
        return Ok(Look::Empty);
    }
    let entries = match open(&full) {
        Ok(entries) => entries,
        Err(e) => return unsure(e),
    };
    let mut found = Look::Empty;
    for e in entries {
        let name = match e {
            Ok(e) => e.file_name(),
            Err(e) => return unsure(e),
        };
        let name = name.to_string_lossy();
        if name.starts_with('.') || system(&name) {
            continue;
        }
        match look(store, &join(rel, &name), mounts)? {
            Look::Files => return Ok(Look::Files),
            Look::Closed(at) if matches!(found, Look::Empty) => found = Look::Closed(at),
            _ => {}
        }
    }
    Ok(found)
}

fn open(dir: &Path) -> io::Result<fs::ReadDir> {
    #[cfg(test)]
    if let Some(e) = super::turn_on_tests::closed(dir) {
        return Err(e);
    }
    fs::read_dir(dir)
}

fn closed(at: &Path) -> String {
    format!("Starbase can't look into {}, so nobody sees the files that may be in it.{} Then start Starbase again.", at.display(), give_it(at))
}

/// At a start, once everyone has a folder: what is at the top all the same, where nobody sees it,
/// for the log. `known` = folders of the server's own (photo index, models). Changes nothing; it can
/// take a while on a slow disk, so nothing waits for it.
pub(crate) fn left_behind(store: &Store, known: &[PathBuf]) -> Vec<String> {
    if !store.spaces || !migrated(store).unwrap_or(false) {
        return Vec::new();
    }
    let real = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let known: Vec<PathBuf> = known.iter().map(|k| real(k)).collect();
    let Ok(all) = fs::read_dir(&store.root) else { return Vec::new() };
    let mut names: Vec<OsString> = all.flatten().map(|e| e.file_name()).collect();
    names.sort();
    // After the names: the folder of an account made meanwhile is known then. Accounts unread
    // or gone: whose folder it is can't be told, so none is named (the start says what is wrong).
    let Some(users) = crate::auth::load_to_change(store).ok().filter(|u| !u.is_empty()) else { return Vec::new() };
    let users: Vec<User> = users.iter().map(crate::auth::to_user).collect();
    let mounts = crate::mounts::below(&store.root);
    let (mut files, mut said) = (Vec::new(), Vec::new());
    for name in names {
        let shown = name.to_string_lossy();
        // "+" and an id: a shared drive.
        let ours = shown.starts_with(['.', '+']) || system(&shown) || users.iter().any(|u| u.username == *shown);
        if ours || known.iter().any(|k| k.starts_with(real(&store.root.join(&name)))) {
            continue;
        }
        match look(store, &shown, &mounts) {
            Ok(Look::Files) => files.push(format!("\"{shown}\"")),
            Ok(Look::Closed(at)) => said.push(closed(&at)),
            Ok(Look::Empty) => {}
            Err(e) => said.push(e.to_string()),
        }
    }
    if !files.is_empty() {
        let more = if files.len() > 5 { format!(" and {} more", files.len() - 5) } else { String::new() };
        files.truncate(5);
        said.push(format!(
            "Nobody sees these in {}: {}{more}. With accounts, everyone has a folder of their own. Move them into a person's folder; a disk or folder from outside is connected as the Docker guide says under \"Separate Starbase Drive and Photos locations\".",
            store.root.display(),
            files.join(", ")
        ));
    }
    said
}

/// Card 694: the folders at the top that were somebody's (the server's lists know what is in them)
/// and have no account now, for an owner to put away. Not a disk or folder from outside, nor one of the
/// server's own (`known`).
pub(crate) fn without_account(store: &Store, known: &[PathBuf]) -> io::Result<Vec<String>> {
    let whole = |name: &str| crate::kept_by_name::whole(store, name);
    let accounts = crate::auth::accounts(&whole("users.json")?);
    let (index, folders, bins) = (whole("index.json")?, whole("folders.json")?, whole("bin.json")?);
    let paths = index.values().chain(folders.values()).filter_map(Value::as_str).chain(bins.keys().map(String::as_str));
    let mut names: BTreeSet<&str> = paths.filter(|p| p.contains('/')).map(crate::store::space_of).collect();
    let mounts = crate::mounts::below(&store.root);
    let real = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    names.retain(|n| {
        let outside = mounts.iter().any(|m| crate::mounts::within(m, n)) || known.iter().any(|k| real(k).starts_with(real(&store.full(n))));
        !n.starts_with('+') && !system(n) && !outside && store.plain_space(n) && !accounts.iter().any(|u| u.get("username") == Some(&json!(n)))
    });
    Ok(names.into_iter().map(str::to_string).collect())
}

/// The owner's folder was there already (Docker makes it, as root, for a folder connected inside
/// it): an owner who can't save anything there is no use.
fn can_write(dir: &Path) -> io::Result<()> {
    let probe = dir.join(format!(".starbase-try-{}", crate::store::random_hex(4)));
    match fs::create_dir(&probe) {
        Ok(()) => fs::remove_dir(&probe),
        Err(e) if matches!(e.kind(), io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem) => Err(cant_write(dir, &e)),
        // A full disk, say: not a reason to refuse the account.
        Err(_) => Ok(()),
    }
}

fn cant_write(dir: &Path, e: &io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("Starbase can't write in {} ({e}). Nothing was changed.{}", dir.display(), whose(dir, e)))
}

fn cant_move(from: &Path, e: &io::Error) -> io::Error {
    // What has to be writable to take it away: the folder it is in, and it when it is one.
    let inside = |p: &&Path| from.is_dir() && p.file_name() != Some(OsStr::new(".bin"));
    let at = from.parent().filter(|p| !inside(p)).unwrap_or(from);
    io::Error::new(e.kind(), format!("{} can't be moved into its owner's folder ({e}). Nothing was changed.{}", from.display(), whose(at, e)))
}

fn cant_save(e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("Starbase couldn't save its own lists ({e}). Nothing was changed."))
}

/// What to do about an error, when there is something.
fn whose(at: &Path, e: &io::Error) -> String {
    match e.kind() {
        io::ErrorKind::PermissionDenied => format!("{} Then try again.", give_it(at)),
        io::ErrorKind::ReadOnlyFilesystem => format!("{} Then try again.", mend(at, at, e)),
        io::ErrorKind::CrossesDevices => " One of the two is on another disk or in a folder connected from outside. Take it out of Starbase's data folder for now. Once Starbase runs with the owner's account, copy it into the owner's folder.".to_string(),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------- left over from before

/// Files an earlier version (or a power cut) left hidden in `.moving-…` come back: to the top, from
/// where [`migrate`] takes them along, or, when everyone has a folder already, into the owner's.
/// A name that is taken gets " (2)"; nothing is replaced. The emptied folder stays until [`migrate`]
/// is done, which knows by it that a move was cut off. Returns what to say in the log. Call
/// under the store lock, before anything walks the folder.
pub(crate) fn put_back(store: &Store) -> Vec<String> {
    let mut said = Vec::new();
    let left = waiting(store);
    if left.is_empty() {
        return said;
    }
    let space = match migrated(store) {
        Ok(false) => String::new(),
        Ok(true) => match crate::auth::users(store).into_iter().find(|u| u.owner) {
            Some(owner) => owner.username,
            None => return vec![format!("Files are still hidden in {}: there is no owner to give them to yet.", store.root.display())],
        },
        Err(e) => return vec![format!("Files are still hidden in {}: {e}", store.root.display())],
    };
    // Fails below, by name, when it can't be made.
    let _ = fs::create_dir_all(store.full(&space));
    let mut n = 0;
    for dir in left {
        let Ok(entries) = fs::read_dir(&dir) else {
            said.push(format!("{} can't be read: files may still be hidden in it.", dir.display()));
            continue;
        };
        for e in entries.flatten() {
            let (from, name) = (e.path(), e.file_name());
            if name == PLACING {
                continue;
            }
            let done = free_name(store, &space, &name.to_string_lossy(), from.is_dir()).and_then(|free| {
                let free = if name.to_str().is_some() { OsString::from(free) } else { name.clone() };
                rename_new(&from, &store.full(&space).join(free))
            });
            match done {
                Ok(()) => n += 1,
                Err(e) => said.push(format!(
                    "{} is still hidden: {}",
                    from.display(),
                    if whose(&dir, &e).is_empty() { e.to_string() } else { format!("{e}.{}", whose(&dir, &e)) }
                )),
            }
        }
        if !space.is_empty() {
            remove_waiting(&dir);
        }
    }
    if n > 0 {
        said.push(format!(
            "Put back {n} files and folders that were hidden when turning accounts on was cut off. They are in {} again; their older versions and shares may not have come along.",
            store.full(&space).display()
        ));
    }
    said
}

/// Removes a waiting folder nothing waits in any more.
fn remove_waiting(dir: &Path) {
    if fs::read_dir(dir).is_ok_and(|all| all.flatten().all(|e| e.file_name() == PLACING)) {
        let _ = fs::remove_dir(dir.join(PLACING));
        let _ = fs::remove_dir(dir);
    }
}

/// A waiting folder this file made, not one somebody gave such a name.
fn ours(name: &OsStr) -> bool {
    name.to_str().and_then(|n| n.strip_prefix(WAITING)).is_some_and(|r| r.len() == 8 && r.bytes().all(|b| b.is_ascii_hexdigit()))
}
