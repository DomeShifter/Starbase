//! Moving the storage folder (POST /api/storage mode "move"). STUB: the old behaviour.
#![allow(dead_code)]

use std::path::Path;

pub(crate) const JOURNAL: &str = ".starsheets-move";

pub(crate) enum Stage<'a> {
    File(&'a Path),
    Copied,
    Switched,
}

pub(crate) enum Fault {
    Fail(String),
    Crash,
}

#[derive(Debug)]
pub(crate) struct Moved {
    pub(crate) left_behind: Vec<String>,
}

pub(crate) fn move_store(base: &Path, old: &Path, new: &Path, to: &str, hook: &dyn Fn(&Stage) -> Result<(), Fault>) -> Result<Moved, String> {
    let entries: Vec<std::fs::DirEntry> =
        std::fs::read_dir(old).map_err(|e| e.to_string())?.flatten().filter(|e| e.file_name() != ".starsheets-root").collect();
    let clash: Vec<String> = entries
        .iter()
        .map(|e| e.file_name())
        .filter(|n| new.join(n).exists() && old.join(n) != new)
        .map(|n| n.to_string_lossy().into_owned())
        .collect();
    if !clash.is_empty() {
        return Err(format!("That folder already has {} in it. Choose an empty folder, or tidy it first.", clash.join(", ")));
    }
    for e in entries {
        if e.path() == new || new.starts_with(e.path()) {
            continue;
        }
        if hook(&Stage::File(&e.path())).is_err() {
            return Err("Copying to the new folder failed; nothing was removed.".into());
        }
        let to_path = new.join(e.file_name());
        if std::fs::rename(e.path(), &to_path).is_err() {
            let status = std::process::Command::new("cp").arg("-a").arg(e.path()).arg(&to_path).status().map_err(|e| e.to_string())?;
            if !status.success() {
                return Err("Copying to the new folder failed; nothing was removed.".into());
            }
            let _ = if e.path().is_dir() { std::fs::remove_dir_all(e.path()) } else { std::fs::remove_file(e.path()) };
        }
    }
    write_root(base, to).map_err(|e| e.to_string())?;
    Ok(Moved { left_behind: Vec::new() })
}

pub(crate) fn write_root(base: &Path, to: &str) -> std::io::Result<()> {
    std::fs::write(base.join(".starsheets-root"), format!("{to}\n"))
}

pub(crate) fn recover(_base: &Path) -> Option<String> {
    None
}

#[cfg(test)]
static INJECT: std::sync::Mutex<Vec<(std::path::PathBuf, usize)>> = std::sync::Mutex::new(Vec::new());

/// Tests: the move under `base` fails as it copies its `nth` file.
#[cfg(test)]
pub(crate) fn inject_failure(base: &Path, nth: usize) {
    INJECT.lock().unwrap_or_else(|e| e.into_inner()).push((base.to_path_buf(), nth));
}

/// The route's hook: nothing outside tests.
pub(crate) fn injected(base: &Path, s: &Stage, n: &std::sync::atomic::AtomicUsize) -> Result<(), Fault> {
    #[cfg(test)]
    if let Stage::File(_) = s {
        let k = n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        if INJECT.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(b, at)| b == base && *at == k) {
            return Err(Fault::Fail("a test stopped it".into()));
        }
    }
    let _ = (base, s, n);
    Ok(())
}
