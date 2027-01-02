//! Restoring: a folder copied out of a backup (backup.rs) into a new one.

use rustic_core::{LocalDestination, RestoreOptions};

use super::*;

/// Copies a folder out of backup `id` into `dest` (a new folder), without touching anything else.
/// `inside` is the folder within the files folder ("" = all of it, e.g. "james" = James's own).
/// All of it leaves out the server's own folders at the top (`.starsheets`: accounts, versions);
/// Private mounts are also left in the repository: restoring them under a new parent would
/// lose their account access boundary. Restic can recover both directly. Returns the file count
/// and (card 212) the names of what was left out because its pieces are gone or can't be read.
/// `closed` (card 407): the shared drive the asker is not in that a path in the files folder lies
/// in, if any; nothing of it is copied, and only how many such drives there were is returned.
pub fn restore_skipping(
    base: &Path,
    id: &str,
    inside: &str,
    dest: &Path,
    closed: &dyn Fn(&str) -> Option<String>,
) -> Result<(u64, Vec<String>, usize), String> {
    let s = load(base);
    let to = s.get("to").and_then(Value::as_str).filter(|t| !t.is_empty()).ok_or("Backups aren't set up yet.")?;
    let key = s.get("key").and_then(Value::as_str).unwrap_or("");
    if !is_repository(Path::new(to)) {
        return Err(no_store(to));
    }
    if dest.exists() {
        return Err("That folder exists already.".into());
    }
    let packs = list_packs(Path::new(to), false)?;
    let repo = open(to, key)?.to_indexed().map_err(|e| unreadable("index", e))?;
    let time = repo.get_all_snapshots().ok().and_then(|v| v.into_iter().find(|sn| sn.id.to_string() == id)).map(|sn| sn.time.timestamp().to_string());
    let mark = time.map_or(Value::Null, |t| s.get("damaged").map_or(Value::Null, |d| d[&t].clone()));
    let no_list = || "That backup can't be restored: its list of files was deleted outside Starbase.".to_string();
    let no_list_of = |who: &str| format!("That backup can't be restored for {who}: the list of those files is gone.");
    // What else is lost is looked up below: the pieces may be back since the mark was made.
    let stays = lasting(&mark, |old| old == id);
    if stays["unreadable"] == true {
        return Err(no_list());
    }
    let gone: HashSet<String> = stays["files"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    let (node, names) = top(&repo, id).map_err(|e| if mark["unreadable"] == true { no_list() } else { e })?;
    let node = if inside.is_empty() {
        node
    } else if gone.contains(inside) {
        return Err(no_list_of(inside));
    } else {
        // Looked up first: rustic's own answer for a missing folder is an internal error
        // (a new server whose owner has another name asked for a folder no backup has).
        let missing = || format!("That backup has no files for {inside}.");
        if !names.iter().any(|n| n == inside) {
            return Err(missing());
        }
        let tree = node.subtree.ok_or_else(missing)?;
        repo.node_from_path(tree, Path::new(inside)).map_err(|e| unreadable(inside, e))?
    };
    let sub = |id: &TreeId| repo.get_tree(id).map_err(|e| eprintln!("backup {id}: folder list: {e}"));
    let start = node.subtree.and_then(|id| sub(&id).ok()).ok_or_else(|| if inside.is_empty() { no_list() } else { no_list_of(inside) })?;
    let all = inside.is_empty();
    let visible = move |p: &Path| {
        // Card 407: an old second copy of the files has its own: accounts, versions, the ids.
        if p.components().any(|c| c.as_os_str() == ".starsheets") {
            return false;
        }
        let mut parts = p.components();
        if all && parts.next().is_some_and(|c| c.as_os_str().to_string_lossy().starts_with('.')) {
            return false;
        }
        !parts.next().is_some_and(|c| c.as_os_str() == crate::mounts::DIRECTORY)
    };
    let prefix = if all { String::new() } else { format!("{inside}/") };
    let skipped = std::cell::RefCell::new(BTreeSet::new());
    let (repo_ref, gone, packs, skipped_ref) = (&repo, &gone, &packs, &skipped);
    let drives = std::cell::RefCell::new(BTreeSet::new());
    let drives_ref = &drives;
    let whole = move |p: &Path, n: &Node, no_list: bool| {
        let mut name = format!("{prefix}{}", p.to_string_lossy());
        if let Some(drive) = closed(&name) {
            drives_ref.borrow_mut().insert(drive);
            return false;
        }
        if let Some(first) = name.strip_suffix(REPAIRED).filter(|f| gone.contains(*f)) {
            name = first.to_string();
        }
        let bad = no_list || gone.contains(&name) || lost(repo_ref, packs, n);
        if bad {
            skipped_ref.borrow_mut().insert(if n.is_dir() { name + WHOLE_FOLDER } else { name });
        }
        !bad
    };
    let ls = || Walk::new(start.clone(), sub).filter(|(p, n, no_list)| visible(p) && whole(p, n, no_list.is_some())).map(|(p, n, _)| Ok((p, n)));
    let dest_s = dest.to_string_lossy().into_owned();
    let target = LocalDestination::new(&dest_s, true, false)
        .map_err(|e| went_wrong("The folder for the restored files couldn't be made.", "restore folder", e))?;
    let opts = RestoreOptions::default();
    // rustic can panic on a piece that's gone (card 212): a plain message, never a crash.
    let guard = |f: &mut dyn FnMut() -> Result<(), String>| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| {
            eprintln!("backup {id}: restore panicked");
            Err("That backup couldn't be restored completely: some of its pieces were deleted outside Starbase.".into())
        })
    };
    let mut planned = None;
    guard(&mut || {
        planned = Some(repo.prepare_restore(&opts, ls(), &target, false).map_err(|e| unreadable("plan", e))?);
        Ok(())
    })?;
    let plan = planned.ok_or("That backup couldn't be read.")?;
    let files = plan.stats.files.restore + plan.stats.files.unchanged + plan.stats.files.verified + plan.stats.files.modify;
    let mut plan = Some(plan);
    guard(&mut || repo.restore(plan.take().ok_or("")?, &opts, ls(), &target).map_err(|e| unreadable("restore", e)))?;
    let skipped: Vec<String> = skipped.borrow().iter().cloned().collect();
    let left_out = drives.borrow().len();
    Ok((files, skipped, left_out))
}
