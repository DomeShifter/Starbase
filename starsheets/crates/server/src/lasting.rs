//! Card 692: a folder that is lost with the container looks as good as any other until the next
//! update. What the owner is told about it: in the log at every start, in Settings, and when such a
//! folder is chosen for the backups. How it is told: `mounts::fleeting`.

use std::path::Path;

/// About the folder everyone's files are in; None when it lasts, or when that can't be told.
pub(crate) fn data_folder(_base: &Path, _root: &Path) -> Option<String> {
    None
}

/// About the backup folder in use.
pub(crate) fn backup_folder(_to: &str) -> Option<String> {
    None
}

/// Why `to` can't be chosen for the backups.
pub(crate) fn refuse(_to: &str, _base: &Path, _root: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
#[path = "lasting_tests.rs"]
mod tests;
