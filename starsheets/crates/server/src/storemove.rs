//! Moving the storage folder (POST /api/storage mode "move", card 331 B4).
//!
//! James's files are never removed except the old copy, and only after a full copy was checked:
//! 1. clash check (nothing of the same name already in the new folder);
//! 2. a journal `<base>/.starsheets-move` lists what will be copied, before anything is;
//! 3. every top-level entry is copied (a hard link on the same disk, else a real copy that is
//!    flushed to disk with its modified time kept; links stay links);
//! 4. the copy is checked against the old one: kind, size and bytes (unless the very same file),
//!    link targets, and nothing missing;
//! 5. `.starsheets-root` is switched (written to a side file, then renamed over: never half-written)
//!    and the server restarts;
//! 6. at that start, `recover` checks the copy again and only then removes the old copy of each
//!    listed entry, then the journal (a copy that no longer matches: the old folder stays in use).
//!    While the journal is there, no other change of storage folder ("use" too) is allowed.
//!
//! A failure before 5 removes only the listed entries from the new folder (the clash check proved
//! none of them was there before), keeps the old folder in use, and says so. A stop (crash, power)
//! leaves the journal: `recover` at start-up rolls back (before 5) or finishes (after 5).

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
pub(crate) fn move_store(base: &Path, old: &Path, new: &Path, to: &str, hook: &dyn Fn(&Stage) -> Result<(), Fault>) -> Result<(), String> {
    busy(base)?;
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
    let clash: Vec<String> =
        names.iter().filter(|n| std::fs::symlink_metadata(new.join(n)).is_ok()).map(|n| n.to_string_lossy().into_owned()).collect();
    if !clash.is_empty() {
        return Err(format!("That folder already has {} in it. Choose an empty folder, or tidy it first.", clash.join(", ")));
    }
    let journal = json!({
        "from": from_rel,
        "to": to,
        "names": names.iter().map(|n| Value::from(n.as_bytes().to_vec())).collect::<Vec<_>>(),
    });
    write_atomic(&base.join(JOURNAL), journal.to_string().as_bytes())
        .map_err(|e| format!("Starbase couldn't make a note of the move ({e}). Nothing was moved."))?;

    if let Err(f) = copy_all(old, new, &names, hook) {
        if matches!(f, Fault::Crash) {
            return Err("stopped".into());
        }
        let stuck = remove_partial(old, new, &names);
        let mut said = format!(
            "Couldn't copy everything to the new folder ({}). Nothing was moved: your files are all still in the old folder, and Starbase keeps using it.",
            plain(&f)
        );
        if stuck.is_empty() {
            let _ = std::fs::remove_file(base.join(JOURNAL));
        } else {
            said.push_str(&format!(" Some half-made copies couldn't be removed from the new folder ({}); you can delete those.", stuck.join(", ")));
            // The journal stays: the next start tries again.
        }
        return Err(said);
    }
    if let Err(e) = write_root(base, to) {
        let stuck = remove_partial(old, new, &names);
        if stuck.is_empty() {
            let _ = std::fs::remove_file(base.join(JOURNAL));
        }
        return Err(format!(
            "Couldn't switch to the new folder ({e}). Nothing was moved: your files are all still in the old folder, and Starbase keeps using it."
        ));
    }
    // The old copy is NOT removed here: the server still serves from it until it restarts, so a
    // save in that moment lands there. The note stays; `recover` at the next start checks the copy
    // again and only then removes the old one (or, if they differ, keeps the old folder in use).
    if let Err(Fault::Crash) = hook(&Stage::Switched) {
        return Err("stopped".into());
    }
    Ok(())
}

/// Steps 3 and 4: every listed entry copied, then the whole copy checked against the old one.
fn copy_all(old: &Path, new: &Path, names: &[OsString], hook: &dyn Fn(&Stage) -> Result<(), Fault>) -> Result<(), Fault> {
    for n in names {
        copy(&old.join(n), &new.join(n), hook)?;
    }
    for n in names {
        same(&old.join(n), &new.join(n)).map_err(Fault::Fail)?;
    }
    hook(&Stage::Copied)
}

/// Copies `from` to `to` (which must not exist): folders entry by entry, links as links, files as
/// a hard link (same disk) or a flushed copy with the modified time kept.
fn copy(from: &Path, to: &Path, hook: &dyn Fn(&Stage) -> Result<(), Fault>) -> Result<(), Fault> {
    let fail = |what: &str, e: std::io::Error| Fault::Fail(format!("{what} {}: {e}", from.file_name().unwrap_or_default().to_string_lossy()));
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
        for k in kids {
            copy(&from.join(&k), &to.join(&k), hook)?;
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
        return Err(Fault::Fail(format!("{} isn't a file or a folder", from.file_name().unwrap_or_default().to_string_lossy())));
    }
    Ok(())
}

/// Whether `to` holds exactly what `from` does: kinds, link targets, sizes and bytes (a hard
/// link to the same file on the same disk is the same bytes), and no entry missing or extra.
fn same(from: &Path, to: &Path) -> Result<(), String> {
    let differ = || format!("the copy of {} doesn't match", from.file_name().unwrap_or_default().to_string_lossy());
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
            same(&from.join(&k), &to.join(&k))?;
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

/// Removes `p` whatever it is (a link itself, never what it points at); gone already is fine.
fn remove_any(p: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(m) if m.file_type().is_dir() => std::fs::remove_dir_all(p),
        Ok(_) => std::fs::remove_file(p),
    }
}

/// Rolls back: only the listed entries in the new folder (half-made copies), never the old
/// folder or anything holding it. Returns the names that couldn't be removed.
fn remove_partial(old: &Path, new: &Path, names: &[OsString]) -> Vec<String> {
    let mut stuck = Vec::new();
    for n in names {
        let p = new.join(n);
        if p == old || old.starts_with(&p) || remove_any(&p).is_err() {
            stuck.push(n.to_string_lossy().into_owned());
        }
    }
    stuck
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

/// After the switch: the old copy of each listed entry, never the new folder or anything holding it.
fn remove_old(old: &Path, new: &Path, names: &[OsString], hook: &dyn Fn(&Stage) -> Result<(), Fault>) -> Result<Vec<String>, ()> {
    let mut stuck = Vec::new();
    for n in names {
        let p = old.join(n);
        if p == new || new.starts_with(&p) {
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

/// At start-up, before the storage folder is read: a move a stop cut short is rolled back (not
/// switched yet: the half-made copy goes, the old folder stays in use) or finished (switched:
/// the old copy goes). Returns a line for the log.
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
    let at = |r: &str| -> PathBuf { if r.is_empty() { base.to_path_buf() } else { base.join(r) } };
    let (old, new) = (at(&from), at(&to));
    let switched = crate::chosen_root(base).unwrap_or_default() == to;
    if !switched {
        let stuck = remove_partial(&old, &new, &names);
        let _ = std::fs::remove_file(base.join(JOURNAL));
        let what = "A storage-folder move was cut short before the switch: the old folder stays in use and the half-made copy was removed";
        return Some(if stuck.is_empty() { format!("{what}.") } else { format!("{what}, except {} (remove by hand).", stuck.join(", ")) });
    }
    // Switched: the old copy goes only if the new one is checked again, entry by entry, now. An
    // old entry already gone was removed after an earlier check (removal only follows one).
    let mut gone = false;
    let mut differ = Vec::new();
    for n in &names {
        let o = old.join(n);
        if std::fs::symlink_metadata(&o).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
            gone = true;
        } else if same(&o, &new.join(n)).is_err() {
            differ.push(n.to_string_lossy().into_owned());
        }
    }
    if differ.is_empty() {
        let Ok(stuck) = remove_old(&old, &new, &names, hook) else { return Some("stopped".into()) };
        let _ = std::fs::remove_file(base.join(JOURNAL));
        let what = "A storage-folder move finished: the checked old copy was removed";
        return Some(if stuck.is_empty() { format!("{what}.") } else { format!("{what}, except {} (remove by hand).", stuck.join(", ")) });
    }
    if gone {
        // Part of the old copy is already gone (checked then): switching back would hide it.
        // Nothing more is removed; both copies of the rest stay for a person to compare.
        let _ = std::fs::remove_file(base.join(JOURNAL));
        return Some(format!(
            "A storage-folder move: the new copy of {} doesn't match the old one, so both copies were kept (in {from:?} and {to:?}).",
            differ.join(", ")
        ));
    }
    // Nothing removed yet and the copy is incomplete: the old folder is chosen again, whole, and
    // then the half-made copy goes. If switching back fails, nothing is removed and the note stays.
    if write_root(base, &from).is_err() {
        return Some("A storage-folder move: the new copy is incomplete and switching back failed; nothing was removed.".into());
    }
    let stuck = remove_partial(&old, &new, &names);
    let _ = std::fs::remove_file(base.join(JOURNAL));
    let what = "A storage-folder move: the new copy was incomplete, so the old folder is in use again and the half-made copy was removed";
    Some(if stuck.is_empty() { format!("{what}.") } else { format!("{what}, except {} (remove by hand).", stuck.join(", ")) })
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
