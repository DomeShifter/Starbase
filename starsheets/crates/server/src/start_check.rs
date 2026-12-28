//! Card 702: at every start, before anything is read or written: can Starbase use its folders? After
//! a move to another machine, a copy or a restore they are often somebody else's, or not connected;
//! the server then looked healthy, or new. It stops only where nobody could use it anyway (tried
//! with the real program: every request, or every sign-in, was refused), changes nothing and says
//! what to do. Whatever some people can do without is a line in the log.

use std::fs;
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use crate::chown::mend;
use crate::storage_api::{ROOT_NOTE, read_root};
use crate::store::Store;

/// Without these every request fails, or (the first three) every sign-in.
const SIGN_IN: [&str; 3] = ["users.json", "sessions.json", "layout.json"];
const NEEDED: [&str; 2] = ["index.json", "folders.json"];

/// The folder the files are in, or why Starbase can't start. `said` gets what is for the log.
pub(crate) fn check(base: &Path, auth: bool, said: &mut Vec<String>) -> Result<PathBuf, String> {
    let stop =
        |why: String| format!("Starbase can't start: {why} Then start Starbase again. The Docker guide has more under \"Starbase doesn't start\".");
    let root = chosen(base, auth, said).map_err(stop)?;
    records(&root, auth, said).map_err(stop)?;
    readable(base, &root, auth, said).map_err(stop)?;
    Ok(root)
}

/// The folder chosen in Settings, never made here: made anew it would look like a new server.
fn chosen(base: &Path, auth: bool, said: &mut Vec<String>) -> Result<PathBuf, String> {
    let note = base.join(ROOT_NOTE);
    let sub = match read_root(base) {
        Ok(sub) => sub.unwrap_or_default(),
        Err(e) => {
            let why = format!(
                "{} says which folder your files are in, and it can't be used ({e}). Its text is the name of that folder inside {}, or nothing when they are in {1} itself.{}",
                note.display(),
                base.display(),
                mend(&note, &note, &e)
            );
            // It went on in the top folder, and has files there: so it does now.
            let going = if auth { base.join(".starsheets/users.json").is_file() } else { base.join(".starsheets").is_dir() || holds_files(base) };
            if going {
                said.push(format!("{why} Until then Starbase uses {}.", base.display()));
                return Ok(base.to_path_buf());
            }
            return Err(why);
        }
    };
    if sub.is_empty() {
        return Ok(base.to_path_buf());
    }
    let dir = base.join(&sub);
    match fs::metadata(dir.join(".starsheets")) {
        Ok(_) => return Ok(dir),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
        Err(e) => return Err(format!("your files are kept in {}, and it can't be looked into ({e}).{}", dir.display(), mend(&dir, &dir, &e))),
    }
    let here = dir.display();
    if !holds_files(&dir) {
        return Err(format!(
            "your files are kept in {here}, and that folder is missing or empty. Connect it again (the -v or volumes line in your Docker command or Compose file). Only if it is meant to be empty: make a folder .starsheets in it."
        ));
    }
    if auth {
        return Err(format!(
            "your files are kept in {here}, and the folder .starsheets is missing there: it holds the accounts. Copy it there too (cp {here}/* leaves it out), or connect the right folder (the -v or volumes line). Only for a server without accounts yet: make a folder .starsheets in it."
        ));
    }
    said.push(format!(
        "{here} has no .starsheets: earlier versions, shares and the bin aren't there. Were the files copied? cp with * leaves it out."
    ));
    Ok(dir)
}

/// Whether anything is in there that isn't the disk's or a NAS's own. One that can't be looked into
/// may hold files.
fn holds_files(dir: &Path) -> bool {
    match fs::read_dir(dir) {
        Ok(entries) => entries.flatten().any(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            !name.starts_with('.') && !crate::spaces::system(&name)
        }),
        Err(e) => !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory),
    }
}

/// Starbase's own records: with sign-in on, no request works when nothing can be written there.
fn records(root: &Path, auth: bool, said: &mut Vec<String>) -> Result<(), String> {
    let meta = root.join(".starsheets");
    if !meta.is_dir() {
        return fs::create_dir_all(&meta).map_err(|e| {
            let near = meta.ancestors().skip(1).find(|a| a.exists()).unwrap_or(root);
            format!("it {}", cant("write in", near, near, &e))
        });
    }
    match try_out(&meta) {
        Ok(()) => folders(root, &meta, said),
        Err(e) => said.push(match verdict(&e, auth) {
            Verdict::Stop => return Err(format!("it {}", cant("write in", &meta, root, &e))),
            Verdict::Full => format!("The disk or share with {} is full ({e}): nothing can be saved until there is room.", root.display()),
            Verdict::Say => format!("Starbase {}", cant("write in", &meta, root, &e)),
        }),
    }
    Ok(())
}

#[derive(Debug, PartialEq)]
enum Verdict {
    Stop,
    Full,
    Say,
}

/// Only what stays so by itself stops the server. On a full disk people must be able to sign in and
/// make room, and a disk that hiccups may be back in a moment.
fn verdict(e: &io::Error, auth: bool) -> Verdict {
    match e.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Verdict::Full,
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem if auth => Verdict::Stop,
        _ => Verdict::Say,
    }
}

/// Really writes a small file: a NAS can refuse what the rights allow.
fn try_out(dir: &Path) -> io::Result<()> {
    let file = dir.join(format!(".starbase-try-{}", crate::store::random_hex(4)));
    let wrote = fs::File::create_new(&file).and_then(|mut f| f.write_all(b"Starbase"));
    // Some shares let nobody delete: Starbase works there, so it isn't asked about.
    let _ = fs::remove_file(&file);
    wrote
}

fn folders(root: &Path, meta: &Path, said: &mut Vec<String>) {
    // Made at the first personal setting: missing is fine.
    for dir in [root.to_path_buf(), meta.join("people")] {
        if let Err(e) = may_write(&dir) {
            said.push(format!("Starbase {}", cant("write in", &dir, &dir, &e)));
        }
    }
}

/// Asks without writing, for what is only said. Only "no" counts.
fn may_write(dir: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt as _;
    let Ok(path) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else { return Ok(()) };
    // SAFETY: `path` is a C string that outlives the call, which only reads it.
    if unsafe { libc::faccessat(libc::AT_FDCWD, path.as_ptr(), libc::W_OK | libc::X_OK, libc::AT_EACCESS) } == 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    if matches!(e.kind(), ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem) { Err(e) } else { Ok(()) }
}

/// Opens every record without reading it.
fn readable(base: &Path, root: &Path, auth: bool, said: &mut Vec<String>) -> Result<(), String> {
    let meta = root.join(".starsheets");
    let closed = |p: &Path| match fs::File::open(p) {
        Err(e) if e.kind() == ErrorKind::PermissionDenied => Some(e),
        _ => None,
    };
    for name in NEEDED.iter().chain(SIGN_IN.iter().filter(|_| auth)) {
        let at = meta.join(name);
        if let Some(e) = closed(&at) {
            return Err(format!("it {}", cant("read", &at, root, &e)));
        }
    }
    let mut shut: Vec<PathBuf> = [&meta, &meta.join("people")]
        .into_iter()
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flat_map(|entries| entries.flatten())
        // Nothing else is opened: a pipe would wait for ever.
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file() || t.is_dir()))
        .map(|e| e.path())
        .chain([crate::backup::settings_path(base)])
        .filter(|p| closed(p).is_some())
        .collect();
    shut.sort();
    let Some(first) = shut.first() else { return Ok(()) };
    let names: Vec<String> = shut.iter().take(5).map(|p| p.display().to_string()).collect();
    let more = if shut.len() > 5 { format!(" and {} more", shut.len() - 5) } else { String::new() };
    said.push(format!(
        "Starbase can't read {}{more}. What is kept there (shares, connected folders, backup settings or the like) doesn't work until it can; a copy you made yourself does no harm.{}",
        names.join(", "),
        mend(first, first.parent().unwrap_or(root), &ErrorKind::PermissionDenied.into())
    ));
    Ok(())
}

fn cant(what: &str, at: &Path, whole: &Path, e: &io::Error) -> String {
    format!("can't {what} {} ({e}).{}", at.display(), mend(at, whole, e))
}

/// People whose own folder can't be written: they can only look at their files.
pub(crate) fn people(store: &Store) -> Option<String> {
    let shut: Vec<(PathBuf, io::Error)> =
        crate::auth::users(store).into_iter().map(|u| store.full(&u.username)).filter_map(|dir| may_write(&dir).err().map(|e| (dir, e))).collect();
    let (dir, e) = shut.first()?;
    let more = if shut.len() > 1 { format!(" The same goes for {} more.", shut.len() - 1) } else { String::new() };
    Some(format!("Starbase {}{more} Whoever's folder it is can look at their files and save nothing.", cant("write in", dir, dir, e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A full disk, or a quota, never keeps the server from starting: somebody has to make room.
    #[test]
    fn only_a_lasting_no_stops_it() {
        for (code, on, off) in [
            (libc::ENOSPC, Verdict::Full, Verdict::Full),
            (libc::EDQUOT, Verdict::Full, Verdict::Full),
            (libc::EACCES, Verdict::Stop, Verdict::Say),
            (libc::EPERM, Verdict::Stop, Verdict::Say),
            (libc::EROFS, Verdict::Stop, Verdict::Say),
            (libc::EIO, Verdict::Say, Verdict::Say),
            (libc::ESTALE, Verdict::Say, Verdict::Say),
        ] {
            let e = io::Error::from_raw_os_error(code);
            assert_eq!((verdict(&e, true), verdict(&e, false)), (on, off), "{e}");
        }
    }

    #[test]
    fn trying_leaves_nothing_behind() {
        let root = crate::testapp::temp_folder("start-check");
        fs::create_dir_all(root.join("ann")).unwrap();
        assert!(may_write(&root.join("ann")).is_ok() && may_write(&root.join("gone")).is_ok());
        try_out(&root).unwrap();
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1, "nothing is left of the try");
        assert_eq!(try_out(&root.join("gone")).unwrap_err().kind(), ErrorKind::NotFound);
    }
}
