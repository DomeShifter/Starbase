//! Card 331 B4: moving the storage folder copies everything first, checks the copy, switches,
//! and only then removes the old copy. A failure or a stop halfway leaves the old folder whole
//! and in use, and removes only the half-made copies in the new folder.

use crate::storemove::{self, Fault, Stage};
use crate::tests::{app, post};
use serde_json::json;
use std::path::{Path, PathBuf};

fn base() -> PathBuf {
    let dir = crate::testapp::temp_folder("starsheets-move");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// James's files in `root`: a person's folder with nested files, the hidden data, a top file.
fn seed(root: &Path) {
    std::fs::create_dir_all(root.join("alice/Work/Deep")).unwrap();
    std::fs::create_dir_all(root.join(".starsheets")).unwrap();
    std::fs::write(root.join(".starsheets/users.json"), b"[]").unwrap();
    std::fs::write(root.join("alice/budget.xlsx"), b"budget bytes").unwrap();
    std::fs::write(root.join("alice/Work/notes.md"), b"notes").unwrap();
    std::fs::write(root.join("alice/Work/Deep/photo.jpg"), vec![7u8; 70_000]).unwrap();
    std::fs::write(root.join("top.txt"), b"top").unwrap();
}

/// Every file under `root` (not hidden at the top) with its bytes, sorted.
fn files(root: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.push((p.strip_prefix(root).unwrap().to_string_lossy().into_owned(), std::fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

fn seeded_files() -> Vec<(String, Vec<u8>)> {
    let b = base();
    seed(&b);
    let f = files(&b);
    let _ = std::fs::remove_dir_all(&b);
    f
}

/// Through the route: a copy that fails partway (the 3rd file) leaves every old file where it
/// was, the old folder still chosen, the new folder holding only what was there before, and a
/// message that says so (not "OK", not "nothing was removed" after removing things).
#[tokio::test]
async fn a_failure_mid_copy_leaves_the_old_folder_whole_and_in_use() {
    let app = app(false);
    seed(&app.base);
    let before = files(&app.base);
    std::fs::create_dir_all(app.base.join("Elsewhere")).unwrap();
    std::fs::write(app.base.join("Elsewhere/theirs.txt"), b"already here").unwrap();
    storemove::inject_failure(&app.base, 3);
    let g = post(&app, "10.33.1.4", "/api/storage", "", json!({"folder": "Elsewhere", "mode": "move"})).await;
    let said = g.json["error"].as_str().unwrap_or_default().to_string();
    assert_eq!(g.status, 400, "{:?}", g.json);
    assert!(g.json.get("ok").is_none(), "{:?}", g.json);
    assert!(said.contains("still in the old folder") && !said.contains("nothing was removed"), "{said}");
    assert_eq!(crate::chosen_root(&app.base), None, "the old folder stays in use");
    // The server's own notes (.starsheets/*) may change during a request; James's files may not.
    let keep = |(p, _): &(String, Vec<u8>)| !p.starts_with("Elsewhere/") && (!p.starts_with(".starsheets/") || p == ".starsheets/users.json");
    let after: Vec<_> = files(&app.base).into_iter().filter(keep).collect();
    let want: Vec<_> = before.into_iter().filter(keep).collect();
    assert!(want.len() >= 5, "{want:?}");
    assert_eq!(after, want, "every old file is still where it was, same bytes");
    assert_eq!(files(&app.base.join("Elsewhere")), vec![("theirs.txt".to_string(), b"already here".to_vec())], "only the half-made copies went");
    assert!(!app.base.join(storemove::JOURNAL).exists());
    let _ = std::fs::remove_dir_all(&app.base);
}

/// A stop after the copy but before the switch: on restart the old folder is still the one in
/// use, with every file, and the copy in the new folder is removed.
#[test]
fn a_stop_before_the_switch_keeps_the_old_folder() {
    let b = base();
    seed(&b);
    let before = files(&b);
    let new = b.join("Moved");
    std::fs::create_dir_all(&new).unwrap();
    let r =
        storemove::move_store(&b, &b, &new, "Moved", &|_| false, &|s: &Stage| if matches!(s, Stage::Copied) { Err(Fault::Crash) } else { Ok(()) });
    assert!(r.is_err(), "the stop happened");
    // Restart.
    storemove::recover(&b);
    assert_eq!(crate::chosen_root(&b), None, "the old folder stays in use");
    let after: Vec<_> = files(&b).into_iter().filter(|(p, _)| !p.starts_with("Moved/")).collect();
    assert_eq!(after, before, "every old file is still there");
    assert!(files(&new).is_empty(), "the partial copy was removed");
    assert!(!b.join(storemove::JOURNAL).exists());
    let _ = std::fs::remove_dir_all(&b);
}

/// A stop after the switch: the new folder is in use with every file; restart removes the old copy.
#[test]
fn a_stop_after_the_switch_finishes_on_restart() {
    let b = base();
    let old = b.join("Old");
    seed(&old);
    std::fs::write(b.join(".starsheets-root"), "Old\n").unwrap();
    let new = b.join("New");
    std::fs::create_dir_all(&new).unwrap();
    let r =
        storemove::move_store(&b, &old, &new, "New", &|_| false, &|s: &Stage| if matches!(s, Stage::Switched) { Err(Fault::Crash) } else { Ok(()) });
    assert!(r.is_err(), "the stop happened");
    assert_eq!(crate::chosen_root(&b).as_deref(), Some("New"));
    assert_eq!(files(&new), seeded_files(), "the full copy is there before anything is removed");
    storemove::recover(&b);
    assert_eq!(files(&new), seeded_files());
    assert!(files(&old).is_empty(), "the old copy is removed after restart");
    assert!(!b.join(storemove::JOURNAL).exists());
    let _ = std::fs::remove_dir_all(&b);
}

/// A move that works: every file arrives with its bytes and modified time, links stay links,
/// the root switches, the old copy goes, and the base folder's own settings stay put.
#[test]
fn a_successful_move_takes_everything() {
    let b = base();
    seed(&b);
    std::os::unix::fs::symlink("budget.xlsx", b.join("alice/link.xlsx")).unwrap();
    std::fs::write(b.join(".starsheets-backup.json"), b"{}").unwrap();
    let when = std::fs::metadata(b.join("alice/budget.xlsx")).unwrap().modified().unwrap();
    // The new folder is inside a folder of the old one: that folder itself stays.
    std::fs::create_dir_all(b.join("Archive/Here")).unwrap();
    std::fs::write(b.join("Archive/keep.txt"), b"keep").unwrap();
    let new = b.join("Archive/Here");
    let r = storemove::move_store(&b, &b, &new, "Archive/Here", &|_| false, &|_: &Stage| Ok(()));
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(crate::chosen_root(&b).as_deref(), Some("Archive/Here"));
    // The server restarts after a move; the start removes the old copy once it is checked again.
    storemove::recover(&b);
    let mut want = seeded_files();
    want.push(("alice/link.xlsx".into(), b"budget bytes".to_vec()));
    want.sort();
    assert_eq!(files(&new), want);
    assert!(std::fs::symlink_metadata(new.join("alice/link.xlsx")).unwrap().file_type().is_symlink());
    assert_eq!(std::fs::metadata(new.join("alice/budget.xlsx")).unwrap().modified().unwrap(), when);
    assert!(!b.join("alice").exists() && !b.join("top.txt").exists() && !b.join(".starsheets").exists(), "the old copy went");
    assert_eq!(std::fs::read(b.join("Archive/keep.txt")).unwrap(), b"keep");
    assert!(b.join(".starsheets-backup.json").is_file(), "backup settings belong to the base folder");
    assert!(!b.join(storemove::JOURNAL).exists());
    let _ = std::fs::remove_dir_all(&b);
}

/// Review round 2: a stop halfway leaves a partial copy and the move note; if the chosen folder
/// then names the new folder anyway (changed by hand, or an older "use"), the next start checks
/// the copy again, finds it incomplete, and keeps every old file and the old folder in use.
#[test]
fn r2_a_partial_copy_with_a_marker_keeps_the_old_files() {
    let b = base();
    let old = b.join("Old");
    seed(&old);
    std::fs::write(b.join(".starsheets-root"), "Old\n").unwrap();
    let new = b.join("New");
    std::fs::create_dir_all(&new).unwrap();
    let n = std::cell::Cell::new(0);
    let r = storemove::move_store(&b, &old, &new, "New", &|_| false, &|s: &Stage| {
        if matches!(s, Stage::File) {
            n.set(n.get() + 1);
            if n.get() == 3 {
                return Err(Fault::Crash);
            }
        }
        Ok(())
    });
    assert!(r.is_err(), "the stop happened");
    assert!(b.join(storemove::JOURNAL).exists(), "the move note is left");
    std::fs::write(b.join(".starsheets-root"), "New\n").unwrap();
    storemove::recover(&b);
    assert_eq!(files(&old), seeded_files(), "every old file is kept");
    assert_eq!(crate::chosen_root(&b).as_deref(), Some("Old"), "the old folder is in use again");
    assert!(files(&new).is_empty(), "only the partial copy went");
    let _ = std::fs::remove_dir_all(&b);
}

/// Crashes the move (or a recovery) at its `at`-th step: the hook stops it as if killed there.
struct Crasher {
    n: std::cell::Cell<usize>,
    at: usize,
    fired: std::cell::Cell<bool>,
}

impl Crasher {
    fn new(at: usize) -> Self {
        Crasher { n: std::cell::Cell::new(0), at, fired: std::cell::Cell::new(false) }
    }
    fn hook(&self, _: &Stage) -> Result<(), Fault> {
        let k = self.n.get() + 1;
        self.n.set(k);
        if k == self.at {
            self.fired.set(true);
            return Err(Fault::Crash);
        }
        Ok(())
    }
}

/// A base folder with James's files in Old (chosen) and an empty New.
fn old_and_new() -> (PathBuf, PathBuf, PathBuf) {
    let b = base();
    seed(&b.join("Old"));
    std::fs::write(b.join(".starsheets-root"), "Old\n").unwrap();
    std::fs::create_dir_all(b.join("New")).unwrap();
    (b.clone(), b.join("Old"), b.join("New"))
}

/// After a clean restart: exactly one complete copy, the one in use, nothing lost, no note left,
/// and another restart changes nothing.
fn assert_one_complete_copy(b: &Path, old: &Path, new: &Path, case: &str) {
    storemove::recover(b);
    let active = match crate::chosen_root(b).as_deref() {
        Some("Old") => old.to_path_buf(),
        Some("New") => new.to_path_buf(),
        other => panic!("{case}: no known folder in use: {other:?}"),
    };
    let other = if active == old { new } else { old };
    assert_eq!(files(&active), seeded_files(), "{case}: no file of James's is lost (the folder in use is complete)");
    assert!(files(other).is_empty(), "{case}: exactly one copy is left: {:?}", files(other));
    assert!(!b.join(storemove::JOURNAL).exists(), "{case}: the move note is gone");
    let snap = (files(old), files(new), crate::chosen_root(b));
    assert_eq!(storemove::recover(b), None, "{case}: a second recovery does nothing");
    assert_eq!((files(old), files(new), crate::chosen_root(b)), snap, "{case}: a second recovery changes nothing");
}

/// Review round 3: a crash after EVERY step of a move and of the recovery after it (and a crash
/// of that recovery itself, at each of its steps): a restart always ends with exactly one
/// complete copy, in use, with every file. Round 2's hole was a crash partway through removing
/// the old copy, after which recovery removed the complete new copy.
#[test]
fn r3_every_crash_point_keeps_one_complete_copy() {
    // The steps of an uninterrupted move plus the restart that finishes it.
    let (b, old, new) = old_and_new();
    let c = Crasher::new(usize::MAX);
    assert!(storemove::move_store(&b, &old, &new, "New", &|_| false, &|s: &Stage| c.hook(s)).is_ok());
    let in_move = c.n.get();
    storemove::recover_with(&b, &|s: &Stage| c.hook(s));
    let total = c.n.get();
    assert!(in_move >= 7 && total > in_move + 5, "the hook sees every step: {in_move} in the move, {total} in all");
    assert_one_complete_copy(&b, &old, &new, "no crash");
    let _ = std::fs::remove_dir_all(&b);

    let mut cases = 0;
    for k in 1..=total {
        // j = 0: the first restart runs to the end; j >= 1: it is cut short at its j-th step too.
        for j in 0.. {
            let (b, old, new) = old_and_new();
            let c = Crasher::new(k);
            let _ = storemove::move_store(&b, &old, &new, "New", &|_| false, &|s: &Stage| c.hook(s));
            if !c.fired.get() {
                storemove::recover_with(&b, &|s: &Stage| c.hook(s));
            }
            assert!(c.fired.get(), "crash point {k} was reached");
            let mut again = false;
            if j > 0 {
                let r = Crasher::new(j);
                storemove::recover_with(&b, &|s: &Stage| r.hook(s));
                again = r.fired.get();
            }
            if j == 0 || again {
                assert_one_complete_copy(&b, &old, &new, &format!("crash at step {k}, then the restart crashed at step {j}"));
                cases += 1;
            }
            let _ = std::fs::remove_dir_all(&b);
            if j > 0 && !again {
                break;
            }
        }
    }
    eprintln!("r3: {cases} crash points tested ({total} steps)");
    assert!(cases > total, "{cases}");
}

/// Review round 3, SWITCHED: a save that reached the old folder after the switch (before the
/// restart) makes the copies differ; the restart removes nothing, keeps the old folder (it has
/// the later change) in use, and the new copy stays too.
#[test]
fn r3_a_late_save_into_the_old_folder_keeps_both_copies() {
    let (b, old, new) = old_and_new();
    assert!(storemove::move_store(&b, &old, &new, "New", &|_| false, &|_: &Stage| Ok(())).is_ok());
    // A save writes a side file and renames it over (so the hard link to the copy is not changed).
    std::fs::write(old.join("alice/budget.tmp"), b"saved late").unwrap();
    std::fs::rename(old.join("alice/budget.tmp"), old.join("alice/budget.xlsx")).unwrap();
    storemove::recover(&b);
    assert_eq!(crate::chosen_root(&b).as_deref(), Some("Old"), "the folder with the later save is in use");
    assert_eq!(std::fs::read(old.join("alice/budget.xlsx")).unwrap(), b"saved late");
    assert!(!files(&new).is_empty(), "the new copy is kept too");
    assert!(!b.join(storemove::JOURNAL).exists());
    let _ = std::fs::remove_dir_all(&b);
}

/// Review round 2: switching to a folder ("use") is refused while a move note is there.
#[tokio::test]
async fn r2_use_is_refused_during_a_move() {
    let app = app(false);
    seed(&app.base.join("Other"));
    std::fs::write(app.base.join(storemove::JOURNAL), b"{}").unwrap();
    let g = post(&app, "10.33.1.5", "/api/storage", "", json!({"folder": "Other", "mode": "use"})).await;
    assert_eq!(g.status, 400, "{:?}", g.json);
    assert!(g.json["error"].as_str().unwrap_or_default().contains("didn't finish"), "{:?}", g.json);
    assert_eq!(crate::chosen_root(&app.base), None, "the folder in use is unchanged");
    let _ = std::fs::remove_dir_all(&app.base);
}

/// Card 407: with a shared drive the person is not in, no error names it or anything in it, and
/// still says what went wrong: here a copy that doesn't match, whose clean-up then fails too.
#[test]
fn a_failed_move_names_nothing_inside_a_hidden_top_folder() {
    let go = |hidden: &dyn Fn(&str) -> bool| {
        let b = base();
        let (old, new) = (b.join("Old"), b.join("New"));
        std::fs::create_dir_all(old.join("+x/Plans")).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(old.join("+x/Plans/a.csv"), b"one").unwrap();
        let copy = new.join("+x/Plans/a.csv");
        let step = std::cell::Cell::new(0);
        let said = storemove::move_store(&b, &old, &new, "New", hidden, &|_: &Stage| {
            if step.get() == 0 && copy.exists() {
                // The copy differs from the file it was made from.
                std::fs::remove_file(&copy).unwrap();
                std::fs::write(&copy, b"two").unwrap();
                step.set(1);
            } else if step.get() == 1 && !copy.exists() {
                // Something lands in the half-made copy while it is taken away.
                std::fs::write(copy.with_file_name("late"), b"x").unwrap();
                step.set(2);
            }
            Ok(())
        })
        .unwrap_err();
        assert_eq!(step.get(), 2, "both faults happened: {said}");
        assert_eq!(std::fs::read(old.join("+x/Plans/a.csv")).unwrap(), b"one", "the old folder is whole");
        let _ = std::fs::remove_dir_all(&b);
        said
    };
    let said = go(&|_| false);
    assert!(said.contains("the copy of a.csv doesn't match") && said.contains("from the new folder (+x)"), "control: {said}");
    let said = go(&|top| top == "+x");
    for name in ["a.csv", "Plans", "+x"] {
        assert!(!said.contains(name), "it names {name}: {said}");
    }
    let unseen = crate::driveview::UNSEEN;
    assert!(said.contains(&format!("the copy of {unseen} doesn't match")) && said.contains(&format!("from the new folder ({unseen})")), "{said}");
}
