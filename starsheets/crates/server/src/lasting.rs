//! Card 692: a folder that is lost with the container looks as good as any other until the next
//! update. What the owner is told about it: in the log at every start, in Settings, and when such a
//! folder is chosen for the backups. How it is told: `mounts::fleeting`.

use std::path::Path;

use crate::mounts::{Fleeting, fleeting};

const GUIDE: &str = "The Docker guide has the steps under \"A folder that won't last\".";

fn why(f: Fleeting) -> &'static str {
    match f {
        Fleeting::Container => {
            "it is inside the container, with no folder of the machine connected to it. What is in it is gone when the container is made again, as at every update."
        }
        Fleeting::Unnamed => {
            "it is in a Docker volume without a name. When the container is made again, as at an update, it can start with a new, empty one."
        }
        Fleeting::Memory => "it is in the machine's memory. What is in it is gone after a restart.",
    }
}

/// About the folder everyone's files are in; None when it lasts, or when that can't be told.
/// `base` has the settings and the key of the backups, also when the files are on a disk in it.
pub(crate) fn data_folder(base: &Path, root: &Path) -> Option<String> {
    let (dir, f) = lost(base, root)?;
    let dir = dir.display();
    Some(format!(
        "The data folder {dir} won't last: {} It holds everyone's files or accounts. Copy it to a folder of the machine before you stop or update the container, then connect that folder at {dir}. {GUIDE}",
        why(f)
    ))
}

fn lost<'a>(base: &'a Path, root: &'a Path) -> Option<(&'a Path, Fleeting)> {
    [base, root].into_iter().find_map(|dir| Some((dir, fleeting(dir)?)))
}

/// About the backup folder in use.
pub(crate) fn backup_folder(to: &str) -> Option<String> {
    let f = if to.is_empty() { None } else { fleeting(Path::new(to)) }?;
    Some(format!("The backups in {to} won't last: {} Backups still run. {GUIDE}", why(f)))
}

/// Why `to` can't be chosen for the backups.
pub(crate) fn refuse(to: &str, base: &Path, root: &Path) -> Result<(), String> {
    let Some(f) = fleeting(Path::new(to)) else { return Ok(()) };
    // Making the container again would lose the files with it.
    let first = match lost(base, root) {
        Some((dir, _)) => {
            format!(" First copy {} to a folder of the machine, while the container still runs: it won't last either. {GUIDE}", dir.display())
        }
        None => String::new(),
    };
    Err(format!(
        "Backups in {to} won't last: {} Connect a folder of the machine there, best on another disk (-v /your/folder:/backups in your Docker command, a line under volumes with Compose, a Path on Unraid), and make the container again.{first}",
        why(f)
    ))
}

#[cfg(test)]
#[path = "lasting_tests.rs"]
mod tests;
