//! Card 702: turning accounts on, the one-time move of what is at the top into people's own
//! folders (see the top of spaces.rs). It happens whole or not at all: whatever can't be moved is
//! named, everything goes back to its place and no account is made, so it can be tried again.
//! Before, one disk connected inside the files folder stopped it half way: the account was made,
//! some files were left hidden in `.moving-…`, and the server never started again.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use super::*;
use crate::store::whole_change::twice;

/// Where things wait while they are moved (`.moving-` and 8 letters of a random number).
const WAITING: &str = ".moving-";

/// Whether everyone has a folder of their own already. A layout.json that can't be read is an
/// error, never "not yet": moving a second time would put everybody's folder into the owner's.
fn migrated(store: &Store) -> io::Result<bool> {
    let layout = try_json_strict(store, &layout_path(store)).map_err(|e| {
        io::Error::new(e.kind(), format!("{} can't be read ({e}). Put a good copy back, for example from a backup.", layout_path(store).display()))
    })?;
    Ok(layout.get("layout").and_then(Value::as_str) == Some("spaces"))
}

/// Makes the server's owner with `make` and gives them what is in the files folder. When that can't
/// be moved there is no account and nothing was moved; `refused` gets why, in words for the person.
/// Call under the store lock.
pub(crate) fn first_owner<E>(store: &Store, make: impl FnOnce() -> Result<User, E>, refused: impl Fn(String) -> E) -> Result<User, E> {
    let checked = migrated(store).and_then(|done| if store.spaces && !done { what_moves(store).map(|_| ()) } else { Ok(()) });
    if let Err(e) = checked {
        eprintln!("The first account was not made: {e}");
        return Err(refused(e.to_string()));
    }
    let user = make()?;
    let Err(e) = migrate(store) else { return Ok(user) };
    eprintln!("The first account was not made: {e}");
    match twice(|| crate::auth::forget_first(store, &user.username)) {
        Ok(()) => Err(refused(e.to_string())),
        Err(also) => {
            eprintln!("The account {:?} could not be taken back: {also}", user.username);
            Err(refused(format!("{e} The account is there all the same. Restart Starbase once this is mended.")))
        }
    }
}

/// Moves a server from before into people's own folders (see the top of spaces.rs). Returns how
/// many things were moved. Safe to call at every start: it does nothing once done. After an error
/// everything is where it was. Call under the store lock.
pub fn migrate(store: &Store) -> io::Result<usize> {
    if !store.spaces || migrated(store)? {
        return Ok(0);
    }
    let users = crate::auth::users(store);
    let Some(owner) = users.iter().find(|u| u.owner).map(|u| u.username.clone()) else { return Ok(0) };
    let names: Vec<String> = users.iter().map(|u| u.username.clone()).collect();
    let (tops, left) = what_moves(store)?;
    let mut index = store.synced_index()?;
    store.synced_folders()?;
    let before = store.before(&index, &["bin.json", "sharing.json"])?;
    let mut steps = Steps::default();
    match move_all(store, &owner, &names, &tops, &index, &mut steps) {
        Ok(moved) => {
            for dir in &steps.emptied {
                let _ = fs::remove_dir(dir);
            }
            for name in left {
                println!(
                    "Left {} where it is: a disk or folder from outside is connected there, and Starbase finds no files in it to move.",
                    store.full(&name).display()
                );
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
            Err(e) if from.is_dir() && !shows_files(store, &name.to_string_lossy(), &BTreeSet::new())? => {
                println!("Left {} where it is: it can't be moved ({e}), and Starbase finds no files in it.", from.display());
            }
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
    save_rewritten(store, rewritten(store, &moves)?)?;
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
        store.save_json(&bin_index, &Value::Object(bins))?;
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
                sharing::set(store, Item::File(id), &share)?;
            }
        }
    }
    store.save_json(&layout_path(store), &json!({ "layout": "spaces", "since": now() as i64, "moved": moves.len() }))?;
    steps.emptied.push(staging);
    Ok(moves.len())
}

enum Step {
    Made(PathBuf),
    Renamed(PathBuf, PathBuf),
}

/// What was done on the disk so far, so that it can be undone.
#[derive(Default)]
struct Steps {
    done: Vec<Step>,
    /// Folders with nothing left in them once all is done.
    emptied: Vec<PathBuf>,
    /// Whether the lists of files may say something new.
    records: bool,
}

/// A rename that never replaces something.
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(test)]
    if super::turn_on_tests::refuses(from) {
        return Err(io::Error::from(io::ErrorKind::PermissionDenied));
    }
    match fs::symlink_metadata(to) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => fs::rename(from, to),
        Err(e) => Err(e),
        Ok(_) => Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("{} is there already", to.display()))),
    }
}

impl Steps {
    fn make(&mut self, dir: &Path) -> io::Result<()> {
        fs::create_dir(dir).map_err(|e| cant_write(dir, &e))?;
        self.done.push(Step::Made(dir.to_path_buf()));
        Ok(())
    }

    fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        rename_new(from, to)?;
        self.done.push(Step::Renamed(from.to_path_buf(), to.to_path_buf()));
        Ok(())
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

/// The names at the top that go into people's folders. A disk or folder connected from outside
/// can't go along: one without files stays where it is, one with files is an error that names it
/// (left at the top nobody would see them). Returns what moves and what stays. Changes nothing.
fn what_moves(store: &Store) -> io::Result<(Vec<OsString>, Vec<String>)> {
    let mounts = crate::mounts::below(&store.root);
    let (mut out, mut left) = (Vec::new(), Vec::new());
    for e in fs::read_dir(&store.root)? {
        let name = e?.file_name();
        let shown = name.to_string_lossy();
        if shown.starts_with('.') {
            continue;
        }
        if let Some(at) = mounts.iter().find(|m| crate::mounts::within(m, &shown)) {
            if shows_files(store, &shown, &mounts)? {
                return Err(io::Error::other(format!(
                    "\"{shown}\" has files in it, and a disk or folder from outside is connected at {at}. With accounts, everyone has a folder of their own, and nobody would see these files. Nothing was changed. Take the line for {at} out of your Docker command or Compose file (-v or volumes), start Starbase again and make the owner's account if there is none yet. Then connect it once more as the Docker guide says under \"Separate Starbase Drive and Photos locations\".",
                    at = store.full(at).display()
                )));
            }
            left.push(shown.into_owned());
            continue;
        }
        out.push(name);
    }
    out.sort();
    Ok((out, left))
}

/// Whether Starbase finds a file in `rel` (or it is one) that would show in Drive. Not counted:
/// people's connected folders (those are in their right place), a disk with another Starbase's
/// files, `lost+found`, and what this server may not read (it never showed that). Any other error
/// is one: a share that doesn't answer isn't empty.
fn shows_files(store: &Store, rel: &str, mounts: &BTreeSet<String>) -> io::Result<bool> {
    let hidden = |e: &io::Error| matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied);
    let unsure = |e: io::Error| io::Error::new(e.kind(), format!("{} can't be looked at: {e}. Nothing was changed.", store.full(rel).display()));
    let full = store.full(rel);
    let kind = match fs::symlink_metadata(&full) {
        Ok(m) => m.file_type(),
        Err(e) if hidden(&e) => return Ok(false),
        Err(e) => return Err(unsure(e)),
    };
    if !kind.is_dir() {
        return Ok(kind.is_file());
    }
    if crate::mounts::private_path(rel) || (mounts.contains(rel) && full.join(".starsheets").is_dir()) {
        return Ok(false);
    }
    let entries = match fs::read_dir(&full) {
        Ok(entries) => entries,
        Err(e) if hidden(&e) => return Ok(false),
        Err(e) => return Err(unsure(e)),
    };
    for e in entries {
        let name = e.map_err(unsure)?.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with('.') && name != "lost+found" && shows_files(store, &join(rel, &name), mounts)? {
            return Ok(true);
        }
    }
    Ok(false)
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
    io::Error::new(e.kind(), format!("Starbase can't write in {} ({e}). Nothing was changed.{}", dir.display(), whose(e)))
}

fn cant_move(from: &Path, e: &io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{} can't be moved into its owner's folder ({e}). Nothing was changed.{}", from.display(), whose(e)))
}

/// What to do about a folder that is somebody else's.
fn whose(e: &io::Error) -> String {
    if e.kind() != io::ErrorKind::PermissionDenied {
        return String::new();
    }
    // SAFETY: both only read this process's own numbers and can't fail.
    let (user, group) = unsafe { (libc::geteuid(), libc::getegid()) };
    format!(
        " Give it to the user Starbase runs as, {user}:{group} inside the container: run chown -R {user}:{group} on that folder, on the machine where it is kept. Then try again."
    )
}

// ---------------------------------------------------------------- left over from before

/// Files an earlier version (or a power cut) left hidden in `.moving-…` come back: to the top, from
/// where [`migrate`] takes them along, or, when everyone has a folder already, into the owner's.
/// A name that is taken gets " (2)"; nothing is replaced. Returns what to say in the log. Call
/// under the store lock, before anything walks the folder.
pub(crate) fn put_back(store: &Store) -> Vec<String> {
    let mut said = Vec::new();
    let Ok(all) = fs::read_dir(&store.root) else { return said };
    let mut left: Vec<PathBuf> =
        all.flatten().filter(|e| ours(&e.file_name()) && e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect();
    if left.is_empty() {
        return said;
    }
    left.sort();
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
            let done = free_name(store, &space, &name.to_string_lossy(), from.is_dir()).and_then(|free| {
                let free = if name.to_str().is_some() { OsString::from(free) } else { name.clone() };
                rename_new(&from, &store.full(&space).join(free))
            });
            match done {
                Ok(()) => n += 1,
                Err(e) => said.push(format!(
                    "{} is still hidden: {}",
                    from.display(),
                    if whose(&e).is_empty() { e.to_string() } else { format!("{e}.{}", whose(&e)) }
                )),
            }
        }
        let _ = fs::remove_dir(&dir);
    }
    if n > 0 {
        said.push(format!(
            "Put back {n} files and folders that were hidden when turning accounts on was cut off. They are in {} again; their older versions and shares may not have come along.",
            store.full(&space).display()
        ));
    }
    said
}

/// A waiting folder this file made, not one somebody gave such a name.
fn ours(name: &OsStr) -> bool {
    name.to_str().and_then(|n| n.strip_prefix(WAITING)).is_some_and(|r| r.len() == 8 && r.bytes().all(|b| b.is_ascii_hexdigit()))
}
