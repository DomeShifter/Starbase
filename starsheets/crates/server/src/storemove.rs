//! Moving the storage folder (POST /api/storage mode "move", card 331 B4).
//!
//! A written state machine (review round 3). The journal `<base>/.starsheets-move` holds the
//! phase, the old and new folder and the list of top-level names moved. Each phase is written
//! atomically (side file, fsync, rename, fsync of the folder) BEFORE the action it permits, so a
//! stop at any instant leaves a phase whose recovery is safe. `recover` runs at every start,
//! before the storage folder is read, and may be cut short and rerun any number of times.
//!
//! | Phase (journal)  | Written before            | Recovery at start (idempotent)                                         |
//! |------------------|---------------------------|------------------------------------------------------------------------|
//! | COPYING          | the first copy            | old root chosen again (if it was changed); the listed entries of the   |
//! |                  |                           | partial new copy removed; old copy never touched; journal removed       |
//! | VERIFIED         | the root switch           | (the full copy was checked) switch the root to new, write SWITCHED,    |
//! |                  |                           | continue as SWITCHED                                                   |
//! | SWITCHED         | (after the switch)        | new is active; check the copy again: same -> write REMOVING_OLD and    |
//! |                  |                           | continue; differs (a late save went into old, nothing removed yet) ->  |
//! |                  |                           | old chosen again, BOTH copies kept, journal removed                    |
//! | REMOVING_OLD     | the first removal of old  | new is active (root forced to new); keep removing the listed old      |
//! |                  |                           | entries; never check, switch back or touch new; journal removed        |
//! | DONE             | -                         | the journal is gone: nothing to do                                     |
//!
//! The rule: in no phase may recovery remove the only complete copy. Old is complete until
//! REMOVING_OLD, and REMOVING_OLD is only written after new was checked complete (VERIFIED,
//! then checked again in SWITCHED); new is only removed in COPYING, when old is complete and in
//! use. The route stops at SWITCHED and restarts the server: the old copy is removed by the next
//! start, after the server stopped writing to it. While the journal is there, no other change of
//! storage folder ("use" too) is allowed (`busy`).
//!
//! Before COPYING: clash check (nothing of the same name already in the new folder). Copying: a
//! hard link on the same disk, else a real copy that is flushed with its modified time kept;
//! links stay links. Checking: kind, size and bytes (unless the very same file), link targets,
//! nothing missing or extra. A failure (not a stop) in COPYING removes the partial copy at once
//! and says so; a failed switch writes COPYING back first, then does the same.

use serde_json::{Value, json};
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

pub(crate) const JOURNAL: &str = ".starsheets-move";

/// Where a move has got to, for the hook (tests stop or fail it there).
pub(crate) enum Stage {
    /// About to copy a file.
    File,
    /// Everything copied and checked, the switch not yet made.
    Copied,
    /// Switched, the old copy not yet removed.
    Switched,
    /// Any other step just done (a journal phase written, one entry removed...): tests crash here.
    Step,
}

pub(crate) enum Fault {
    /// An error: the move rolls back as it would for a real one.
    Fail(String),
    /// The process stops right here (tests): nothing more happens until `recover`.
    #[cfg_attr(not(test), allow(dead_code))]
    Crash,
}

/// Names in the base folder that belong to the base folder itself, never moved.
fn stays(name: &std::ffi::OsStr) -> bool {
    let n = name.to_string_lossy();
    n == ".starsheets-root" || n.starts_with(".starsheets-root.") || n.starts_with(JOURNAL) || n.starts_with(".starsheets-backup.json")
}

fn rel_of(base: &Path, p: &Path) -> Option<String> {
    p.strip_prefix(base).ok().and_then(|r| r.to_str()).map(str::to_string)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_file_name(format!("{}.tmp", path.file_name().unwrap_or_default().to_string_lossy()));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)?;
    if let Some(dir) = path.parent() {
        let _ = std::fs::File::open(dir).and_then(|d| d.sync_all());
    }
    Ok(())
}

/// Refuses any change of storage folder while a move note is there (a move not finished yet:
/// switching now could make the next start treat a half-made copy as the one in use).
pub(crate) fn busy(base: &Path) -> Result<(), String> {
    if std::fs::symlink_metadata(base.join(JOURNAL)).is_ok() {
        return Err("An earlier move of the storage folder didn't finish. Restart Starbase, then try again.".into());
    }
    Ok(())
}

/// Chooses `to` (inside the base folder) as the storage folder; never leaves the file half-written.
pub(crate) fn write_root(base: &Path, to: &str) -> std::io::Result<()> {
    write_atomic(&base.join(".starsheets-root"), format!("{to}\n").as_bytes())
}

fn plain(e: &Fault) -> String {
    match e {
        Fault::Fail(why) => why.clone(),
        Fault::Crash => "stopped".into(),
    }
}

/// Moves everything in `old` (the folder in use) into `new`, then chooses `to` (= `new` inside
/// `base`). On any failure the old folder stays whole and in use; the error says so plainly.
/// `hidden`: which names at the top of `old` the errors may not give away (nor anything inside
/// them): the shared drives the person asking is not in (card 407).
pub(crate) fn move_store(
    base: &Path,
    old: &Path,
    new: &Path,
    to: &str,
    hidden: &dyn Fn(&str) -> bool,
    hook: &dyn Fn(&Stage) -> Result<(), Fault>,
) -> Result<(), String> {
    busy(base)?;
    let said = |p: &Path| match p.strip_prefix(old).ok().and_then(|r| r.components().next()) {
        Some(top) if hidden(&top.as_os_str().to_string_lossy()) => crate::driveview::UNSEEN.to_string(),
        _ => name_of(p),
    };
    let (Some(from_rel), Some(_)) = (rel_of(base, old), rel_of(base, new)) else {
        return Err("That folder isn't inside the storage area.".into());
    };
    // A folder that is a link into (or holding) the other one: the copy would run into itself.
    if let (Ok(co), Ok(cn)) = (old.canonicalize(), new.canonicalize())
        && (cn.starts_with(&co) != new.starts_with(old) || co.starts_with(&cn) != old.starts_with(new))
    {
        return Err("That folder is a link into the folder in use. Pick another one.".into());
    }
    // Every entry, or no move at all: an unreadable entry is never silently skipped.
    let mut names: Vec<OsString> = Vec::new();
    for e in std::fs::read_dir(old).map_err(|e| format!("The folder in use couldn't be read ({e}). Nothing was moved."))? {
        let e = e.map_err(|e| format!("The folder in use couldn't be read ({e}). Nothing was moved."))?;
        let name = e.file_name();
        let path = old.join(&name);
        if (old == base && stays(&name)) || path == new || new.starts_with(&path) {
            continue;
        }
        names.push(name);
    }
    names.sort();
    // A link counts as there (even one pointing nowhere): never copied over, never removed.
    let clash: Vec<String> = names.iter().filter(|n| std::fs::symlink_metadata(new.join(n)).is_ok()).map(|n| said(&old.join(n))).collect();
    if !clash.is_empty() {
        return Err(format!("That folder already has {} in it. Choose an empty folder, or tidy it first.", clash.join(", ")));
    }
    let j = Journal { from: from_rel, to: to.to_string(), names };
    let names = &j.names;
    let stopped = || Err("stopped".to_string());
    // COPYING: written before the first copy.
    j.write(base, COPYING).map_err(|e| format!("Starbase couldn't make a note of the move ({e}). Nothing was moved."))?;
    if let Err(Fault::Crash) = hook(&Stage::Step) {
        return stopped();
    }
    // VERIFIED: written only once the whole copy is checked, before the switch.
    let copied = copy_all(old, new, names, &said, hook)
        .and_then(|()| j.write(base, VERIFIED).map_err(|e| Fault::Fail(format!("making a note of the move: {e}"))));
    match copied {
        Err(Fault::Crash) => return stopped(),
        Err(f) => return Err(roll_back(base, old, new, &j, &format!("Couldn't copy everything to the new folder ({}).", plain(&f)), &said, hook)),
        Ok(()) => {}
    }
    if let Err(Fault::Crash) = hook(&Stage::Step) {
        return stopped();
    }
    if let Err(e) = write_root(base, to) {
        // Back to COPYING first: a VERIFIED note would make the next start switch to a copy this
        // rollback is about to remove. If even that fails, nothing is removed (both copies whole).
        if j.write(base, COPYING).is_err() {
            return Err(format!(
                "Couldn't switch to the new folder ({e}). The copy there is complete and checked, and the next start of Starbase switches to it; until then your files are all still in the old folder too."
            ));
        }
        return Err(roll_back(base, old, new, &j, &format!("Couldn't switch to the new folder ({e})."), &said, hook));
    }
    if let Err(Fault::Crash) = hook(&Stage::Step) {
        return stopped();
    }
    // Switched. If this note fails, VERIFIED stays, and recovery switches (already done) and goes on.
    let _ = j.write(base, SWITCHED);
    // The old copy is NOT removed here: the server still serves from it until it restarts, so a
    // save in that moment lands there. `recover` at the next start checks the copy again and only
    // then writes REMOVING_OLD and removes the old one (or, if they differ, keeps both).
    if let Err(Fault::Crash) = hook(&Stage::Switched) {
        return stopped();
    }
    Ok(())
}

/// A failure (not a stop) while the journal says COPYING: the partial copy goes, the old folder
/// stays whole and in use. Returns the message for the owner.
fn roll_back(base: &Path, old: &Path, new: &Path, j: &Journal, why: &str, said_of: Naming, hook: &dyn Fn(&Stage) -> Result<(), Fault>) -> String {
    let mut said = format!("{why} Nothing was moved: your files are all still in the old folder, and Starbase keeps using it.");
    match remove_listed(new, old, &j.names, hook) {
        Err(()) => return "stopped".into(),
        Ok(stuck) if stuck.is_empty() => clear(base),
        Ok(stuck) => {
            let stuck: Vec<String> = stuck.iter().map(|n| said_of(&old.join(n))).collect();
            // The journal stays (COPYING): the next start tries again.
            said.push_str(&format!(" Some half-made copies couldn't be removed from the new folder ({}); you can delete those.", stuck.join(", ")));
        }
    }
    said
}

const COPYING: &str = "copying";
const VERIFIED: &str = "verified";
const SWITCHED: &str = "switched";
const REMOVING_OLD: &str = "removing_old";

/// The move note: what moves where. Its phase is passed to `write`.
struct Journal {
    from: String,
    to: String,
    names: Vec<OsString>,
}

impl Journal {
    /// Atomically records `phase` (side file + fsync, rename, fsync of the folder).
    fn write(&self, base: &Path, phase: &str) -> std::io::Result<()> {
        let j = json!({
            "phase": phase,
            "from": self.from,
            "to": self.to,
            "names": self.names.iter().map(|n| Value::from(n.as_bytes().to_vec())).collect::<Vec<_>>(),
        });
        write_atomic(&base.join(JOURNAL), j.to_string().as_bytes())
    }
}

/// What an entry of the old folder is called in an error.
type Naming<'a> = &'a dyn Fn(&Path) -> String;

fn name_of(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Steps 3 and 4: every listed entry copied, then the whole copy checked against the old one.
fn copy_all(old: &Path, new: &Path, names: &[OsString], said: Naming, hook: &dyn Fn(&Stage) -> Result<(), Fault>) -> Result<(), Fault> {
    for n in names {
        copy(&old.join(n), &new.join(n), said, hook)?;
    }
    for n in names {
        same(&old.join(n), &new.join(n), said).map_err(Fault::Fail)?;
    }
    hook(&Stage::Copied)
}

/// Copies `from` to `to` (which must not exist): folders entry by entry, links as links, files as
/// a hard link (same disk) or a flushed copy with the modified time kept.
fn copy(from: &Path, to: &Path, said: Naming, hook: &dyn Fn(&Stage) -> Result<(), Fault>) -> Result<(), Fault> {
    let fail = |what: &str, e: std::io::Error| Fault::Fail(format!("{what} {}: {e}", said(from)));
    let meta = std::fs::symlink_metadata(from).map_err(|e| fail("reading", e))?;
    let kind = meta.file_type();
    if kind.is_symlink() {
        let target = std::fs::read_link(from).map_err(|e| fail("reading the link", e))?;
        std::os::unix::fs::symlink(target, to).map_err(|e| fail("copying the link", e))?;
    } else if kind.is_dir() {
        std::fs::create_dir(to).map_err(|e| fail("making the folder", e))?;
        let mut kids = Vec::new();
        for e in std::fs::read_dir(from).map_err(|e| fail("reading the folder", e))? {
            kids.push(e.map_err(|e| fail("reading the folder", e))?.file_name());
        }
        kids.sort();
        for k in kids {
            copy(&from.join(&k), &to.join(&k), said, hook)?;
        }
        let _ = std::fs::set_permissions(to, meta.permissions());
        if let Ok(d) = std::fs::File::open(to) {
            let _ = d.sync_all();
            if let Ok(t) = meta.modified() {
                let _ = d.set_modified(t);
            }
        }
    } else if kind.is_file() {
        hook(&Stage::File)?;
        match std::fs::hard_link(from, to) {
            Ok(()) => {}
            // Something is there already: never written over.
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(fail("copying", e)),
            // Another disk (or no links there): a real copy into a file made new here.
            Err(_) => {
                let mut src = std::fs::File::open(from).map_err(|e| fail("copying", e))?;
                let mut dst = std::fs::File::options().write(true).create_new(true).open(to).map_err(|e| fail("copying", e))?;
                std::io::copy(&mut src, &mut dst).map_err(|e| fail("copying", e))?;
                dst.set_permissions(meta.permissions()).map_err(|e| fail("copying", e))?;
                if let Ok(t) = meta.modified() {
                    dst.set_modified(t).map_err(|e| fail("copying", e))?;
                }
                dst.sync_all().map_err(|e| fail("copying", e))?;
            }
        }
    } else {
        return Err(Fault::Fail(format!("{} isn't a file or a folder", said(from))));
    }
    hook(&Stage::Step)
}

/// Whether `to` holds exactly what `from` does: kinds, link targets, sizes and bytes (a hard
/// link to the same file on the same disk is the same bytes), and no entry missing or extra.
fn same(from: &Path, to: &Path, said: Naming) -> Result<(), String> {
    let differ = || format!("the copy of {} doesn't match", said(from));
    let a = std::fs::symlink_metadata(from).map_err(|e| e.to_string())?;
    let b = std::fs::symlink_metadata(to).map_err(|_| differ())?;
    let (ka, kb) = (a.file_type(), b.file_type());
    if ka.is_symlink() {
        if !kb.is_symlink() || std::fs::read_link(from).ok() != std::fs::read_link(to).ok() {
            return Err(differ());
        }
    } else if ka.is_dir() {
        if !kb.is_dir() {
            return Err(differ());
        }
        let list = |p: &Path| -> Result<Vec<OsString>, String> {
            let mut v = Vec::new();
            for e in std::fs::read_dir(p).map_err(|e| e.to_string())? {
                v.push(e.map_err(|e| e.to_string())?.file_name());
            }
            v.sort();
            Ok(v)
        };
        let kids = list(from)?;
        if kids != list(to)? {
            return Err(differ());
        }
        for k in kids {
            same(&from.join(&k), &to.join(&k), said)?;
        }
    } else {
        if !kb.is_file() || a.len() != b.len() {
            return Err(differ());
        }
        if (a.dev(), a.ino()) != (b.dev(), b.ino()) && !same_bytes(from, to).map_err(|e| e.to_string())? {
            return Err(differ());
        }
    }
    Ok(())
}

fn same_bytes(a: &Path, b: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    let (mut fa, mut fb) = (std::fs::File::open(a)?, std::fs::File::open(b)?);
    let (mut ba, mut bb) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    loop {
        let n = fa.read(&mut ba)?;
        if n == 0 {
            return Ok(fb.read(&mut bb[..1])? == 0);
        }
        fb.read_exact(&mut bb[..n])?;
        if ba[..n] != bb[..n] {
            return Ok(false);
        }
    }
}

/// DONE: the move note goes, and its removal is flushed (a note coming back after a power cut
/// could act on folders that changed since).
fn clear(base: &Path) {
    let _ = std::fs::remove_file(base.join(JOURNAL));
    let _ = std::fs::File::open(base).and_then(|d| d.sync_all());
}

/// Removes `p` one entry at a time (links as links), calling the hook after each removal.
fn remove_tree(p: &Path, hook: &dyn Fn(&Stage) -> Result<(), Fault>) -> Result<(), Fault> {
    let m = match std::fs::symlink_metadata(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(Fault::Fail(e.to_string())),
        Ok(m) => m,
    };
    if m.file_type().is_dir() {
        let mut kids = Vec::new();
        for e in std::fs::read_dir(p).map_err(|e| Fault::Fail(e.to_string()))? {
            kids.push(e.map_err(|e| Fault::Fail(e.to_string()))?.file_name());
        }
        kids.sort();
        for k in kids {
            remove_tree(&p.join(k), hook)?;
        }
        std::fs::remove_dir(p).map_err(|e| Fault::Fail(e.to_string()))?;
    } else {
        std::fs::remove_file(p).map_err(|e| Fault::Fail(e.to_string()))?;
    }
    hook(&Stage::Step)
}

/// Removes the listed entries in `root` (the partial new copy in COPYING, the old copy in
/// REMOVING_OLD), never `keep` (the other folder) or anything holding it; gone already is fine.
/// Returns the names that couldn't be removed; Err = a stop (tests).
fn remove_listed(root: &Path, keep: &Path, names: &[OsString], hook: &dyn Fn(&Stage) -> Result<(), Fault>) -> Result<Vec<String>, ()> {
    let mut stuck = Vec::new();
    for n in names {
        let p = root.join(n);
        if p == keep || keep.starts_with(&p) {
            stuck.push(n.to_string_lossy().into_owned());
            continue;
        }
        match remove_tree(&p, hook) {
            Ok(()) => {}
            Err(Fault::Crash) => return Err(()),
            Err(Fault::Fail(_)) => stuck.push(n.to_string_lossy().into_owned()),
        }
    }
    Ok(stuck)
}

/// At start-up, before the storage folder is read: carries out the recovery of the journal's
/// phase (table at the top). Safe to cut short and run again. Returns a line for the log.
pub(crate) fn recover(base: &Path) -> Option<String> {
    recover_with(base, &|_: &Stage| Ok(()))
}

/// `recover` with a hook after each step (tests crash it there).
pub(crate) fn recover_with(base: &Path, hook: &dyn Fn(&Stage) -> Result<(), Fault>) -> Option<String> {
    let text = std::fs::read_to_string(base.join(JOURNAL)).ok()?;
    let Ok(j) = serde_json::from_str::<Value>(&text) else {
        return Some(format!("A storage-folder move note ({JOURNAL}) couldn't be read; nothing was changed. Remove it once the files are checked."));
    };
    let (Ok(from), Ok(to)) = (crate::store::rel(j["from"].as_str()), crate::store::rel(j["to"].as_str())) else {
        return Some(format!("A storage-folder move note ({JOURNAL}) couldn't be read; nothing was changed."));
    };
    let Some(list) = j["names"].as_array().filter(|_| from != to) else {
        return Some(format!("A storage-folder move note ({JOURNAL}) couldn't be read; nothing was changed."));
    };
    let names: Vec<OsString> = list.iter().filter_map(|n| serde_json::from_value::<Vec<u8>>(n.clone()).ok()).map(OsString::from_vec).collect();
    if names.len() != list.len() {
        return Some(format!("A storage-folder move note ({JOURNAL}) couldn't be read; nothing was changed."));
    }
    let mut phase = j["phase"].as_str().unwrap_or_default().to_string();
    let at = |r: &str| -> PathBuf { if r.is_empty() { base.to_path_buf() } else { base.join(r) } };
    let (old, new) = (at(&from), at(&to));
    let j = Journal { from, to, names };
    let names = &j.names;
    let stopped = || Some("stopped".to_string());
    let step = || matches!(hook(&Stage::Step), Err(Fault::Crash));
    let except = |what: &str, stuck: Vec<String>| {
        Some(if stuck.is_empty() { format!("{what}.") } else { format!("{what}, except {} (remove those by hand).", stuck.join(", ")) })
    };
    let retry = |what: &str| Some(format!("A storage-folder move: {what}; nothing was removed, and the next start tries again."));

    if phase == COPYING {
        // The copy was never checked: the old folder is the complete one. Choose it again if the
        // root names the new folder (changed by hand), then remove only the partial copy.
        if crate::chosen_root(base).unwrap_or_default() == j.to {
            if write_root(base, &j.from).is_err() {
                return retry("switching back to the old folder failed");
            }
            if step() {
                return stopped();
            }
        }
        let Ok(stuck) = remove_listed(&new, &old, names, hook) else { return stopped() };
        if stuck.is_empty() {
            clear(base);
        }
        return except(
            "A storage-folder move was cut short before the switch: the old folder stays in use and the half-made copy was removed",
            stuck,
        );
    }
    if phase == VERIFIED {
        // The full copy was checked before this note was written: switch, then go on.
        if write_root(base, &j.to).is_err() {
            return retry("switching to the new folder failed");
        }
        if step() {
            return stopped();
        }
        if j.write(base, SWITCHED).is_err() {
            return retry("the move note couldn't be updated");
        }
        if step() {
            return stopped();
        }
        phase = SWITCHED.into();
    }
    if phase == SWITCHED {
        // Nothing of the old copy is removed yet. Check the new copy again first: a save that
        // reached the old folder after the switch (before the restart) makes them differ.
        let differ: Vec<String> =
            names.iter().filter(|n| same(&old.join(n), &new.join(n), &name_of).is_err()).map(|n| n.to_string_lossy().into_owned()).collect();
        if step() {
            return stopped();
        }
        if !differ.is_empty() {
            // Both copies are kept. The old one is chosen again when it is still whole (it has
            // the later changes); otherwise the new one stays in use.
            let old_whole = names.iter().all(|n| std::fs::symlink_metadata(old.join(n)).is_ok());
            if old_whole {
                if write_root(base, &j.from).is_err() {
                    return retry("switching back to the old folder failed");
                }
                if step() {
                    return stopped();
                }
            }
            clear(base);
            return Some(format!(
                "A storage-folder move: the new copy of {} doesn't match the old one (changed after the copy?), so both copies were kept (in {:?} and {:?}); {:?} is in use.",
                differ.join(", "),
                j.from,
                j.to,
                if old_whole { &j.from } else { &j.to }
            ));
        }
        if crate::chosen_root(base).unwrap_or_default() != j.to && write_root(base, &j.to).is_err() {
            return retry("switching to the new folder failed");
        }
        if j.write(base, REMOVING_OLD).is_err() {
            return retry("the move note couldn't be updated");
        }
        if step() {
            return stopped();
        }
        phase = REMOVING_OLD.into();
    }
    if phase == REMOVING_OLD {
        // New is the only complete copy from here on: never checked again, never switched away
        // from, never touched. Only the rest of the old copy is removed.
        if crate::chosen_root(base).unwrap_or_default() != j.to {
            if write_root(base, &j.to).is_err() {
                return Some(
                    "A storage-folder move: choosing the new folder again failed; nothing more was removed, and the next start tries again.".into(),
                );
            }
            if step() {
                return stopped();
            }
        }
        let Ok(stuck) = remove_listed(&old, &new, names, hook) else { return stopped() };
        clear(base);
        return except("A storage-folder move finished: the checked old copy was removed", stuck);
    }
    Some(format!("A storage-folder move note ({JOURNAL}) couldn't be read; nothing was changed. Remove it once the files are checked."))
}

#[cfg(test)]
static INJECT: std::sync::Mutex<Vec<(PathBuf, usize)>> = std::sync::Mutex::new(Vec::new());

/// Tests: the move under `base` fails as it copies its `nth` file.
#[cfg(test)]
pub(crate) fn inject_failure(base: &Path, nth: usize) {
    INJECT.lock().unwrap_or_else(|e| e.into_inner()).push((base.to_path_buf(), nth));
}

/// The route's hook: nothing outside tests.
pub(crate) fn injected(base: &Path, s: &Stage, n: &std::sync::atomic::AtomicUsize) -> Result<(), Fault> {
    #[cfg(test)]
    if let Stage::File = s {
        let k = n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        if INJECT.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(b, at)| b == base && *at == k) {
            return Err(Fault::Fail("a test stopped it".into()));
        }
    }
    let _ = (base, s, n);
    Ok(())
}
