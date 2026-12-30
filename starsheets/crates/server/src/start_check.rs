//! Card 702: at every start, before anything is read or written: can Starbase use its folders? After
//! a move to another machine, a copy or a restore they are often somebody else's, or not connected;
//! the server then looked healthy, or new. It stops where the folder chosen in Settings isn't there
//! (it would start as a new server), where its lists of accounts or files may not be read, and where its own
//! folder can't be made. It changes nothing then and says what to do. Everything else is a line in
//! the log: with records that can't be written, people still signed in and public links mostly go on.

use std::fs;
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use crate::chown::mend;
use crate::storage_api::{ROOT_NOTE, read_root};
use crate::store::Store;

/// A data folder that isn't connected looks like a new server's: only the person can tell.
pub(crate) const HAD_ACCOUNTS: &str = "Did this server have accounts before? Then its disk isn't connected, or the folder .starsheets wasn't copied with the files (cp with * leaves it out)";

/// The lists of accounts and of files; the first three only where people sign in.
const SIGN_IN: [&str; 3] = ["users.json", "sessions.json", "layout.json"];
const NEEDED: [&str; 2] = ["index.json", "folders.json"];

/// The folder the files are in, or why Starbase can't start. `said` gets what is for the log.
pub(crate) fn check(base: &Path, auth: bool, said: &mut Vec<String>) -> Result<PathBuf, String> {
    let stop =
        |why: String| format!("Starbase can't start: {why} Then start Starbase again. The Docker guide has more under \"Starbase doesn't start\".");
    let (root, unseen) = chosen(base, auth, said).map_err(stop)?;
    records(&root, unseen, auth, said).map_err(stop)?;
    readable(base, &root, auth, said).map_err(stop)?;
    said.extend(crate::lasting::data_folder(base, &root));
    Ok(root)
}

/// The folder chosen in Settings, never made here: made anew it would look like a new server. With
/// it the disk's error, when that kept `.starsheets` from being seen.
fn chosen(base: &Path, auth: bool, said: &mut Vec<String>) -> Result<(PathBuf, Option<io::Error>), String> {
    let note = base.join(ROOT_NOTE);
    let sub = match read_root(base) {
        Ok(sub) => sub.unwrap_or_default(),
        // The data folder itself is closed: whether there is a note, or accounts, can't be seen.
        Err(e) if fs::metadata(&note).is_err_and(|e| e.kind() == ErrorKind::PermissionDenied) => {
            return Err(format!("it {}", cant("look into", base, base, &e)));
        }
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
                return Ok((base.to_path_buf(), None));
            }
            return Err(why);
        }
    };
    if sub.is_empty() {
        return Ok((base.to_path_buf(), None));
    }
    let dir = base.join(&sub);
    match fs::metadata(dir.join(".starsheets")) {
        Ok(_) => return Ok((dir, None)),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
        // A disk that hiccups may be back in a moment; `records` stops if it isn't.
        Err(e) if e.kind() != ErrorKind::PermissionDenied => return Ok((dir, Some(e))),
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
    Ok((dir, None))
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

/// Starbase's own records. Only a folder for them that can't be made stops the start, as it always did.
/// `unseen`: a disk's error hid it a moment ago. It is never made then: the disk may have dropped off.
fn records(root: &Path, unseen: Option<io::Error>, auth: bool, said: &mut Vec<String>) -> Result<(), String> {
    let meta = root.join(".starsheets");
    if !meta.is_dir() {
        if let Some(e) = unseen {
            return Err(format!(
                "your files are kept in {}, and its disk gives an error ({e}). Look at the disk and its connection.",
                root.display()
            ));
        }
        return fs::create_dir_all(&meta).map_err(|e| format!("it {} {HAD_ACCOUNTS}: see to that first.", cant_make(root, &e)));
    }
    match try_out(&meta) {
        Ok(()) => folders(root, &meta, said),
        Err(e) if matches!(e.kind(), ErrorKind::StorageFull | ErrorKind::QuotaExceeded) => {
            said.push(format!("The disk or share with {} is full ({e}): nothing can be saved until there is room.", root.display()));
        }
        Err(e) => {
            let new = if auth { "nobody new can sign in, and " } else { "" };
            said.push(format!("Starbase {} Until then {new}saving can fail; files can often still be looked at.", cant("write in", &meta, root, &e)));
        }
    }
    Ok(())
}

/// `.starsheets` can't be made in the data folder.
fn cant_make(root: &Path, e: &io::Error) -> String {
    if root.try_exists().unwrap_or(true) {
        return cant("write in", root, root, e);
    }
    format!("can't make its data folder {} ({e}).{}", root.display(), crate::chown::connect(root, root))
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
    may(dir, libc::W_OK | libc::X_OK)
}

/// The same for the rights `how` (`W_OK` and the like). Something that isn't there is fine.
pub(crate) fn may(at: &Path, how: libc::c_int) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt as _;
    let Ok(path) = std::ffi::CString::new(at.as_os_str().as_bytes()) else { return Ok(()) };
    // SAFETY: `path` is a C string that outlives the call, which only reads it.
    if unsafe { libc::faccessat(libc::AT_FDCWD, path.as_ptr(), how, libc::AT_EACCESS) } == 0 {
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

    /// The disk of the chosen folder dropped off after an error: its empty place is no new server.
    #[test]
    fn records_a_disk_error_hid_are_never_made() {
        let root = crate::testapp::temp_folder("start-unseen");
        let why = records(&root, Some(io::Error::from_raw_os_error(libc::EIO)), true, &mut Vec::new()).unwrap_err();
        assert!(why.contains("disk gives an error (Input/output error") && !root.join(".starsheets").exists(), "{why}");
        records(&root, None, true, &mut Vec::new()).unwrap();
        // The disk is back.
        records(&root, Some(io::Error::from_raw_os_error(libc::EIO)), true, &mut Vec::new()).unwrap();
    }

    /// Card 692: the data folder isn't there, and what it would be made in is the machine's: that is
    /// never the folder to give away.
    #[test]
    fn a_data_folder_that_isnt_there_is_to_be_connected() {
        let e = io::Error::from_raw_os_error(libc::EACCES);
        for root in ["/c692-none", "/c692-none/files", "/mnt/c692-none/files"] {
            let why = cant_make(Path::new(root), &e);
            assert!(!why.contains("chown") && !why.contains("chmod"), "{why}");
            assert!(why.contains(&format!("Connect a folder of the machine at {root}:")), "{why}");
        }
        let there = crate::testapp::temp_folder("start-there");
        let why = cant_make(&there, &e);
        assert!(why.contains(&format!("write in {}", there.display())) && !why.contains("Connect a folder"), "control: {why}");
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
