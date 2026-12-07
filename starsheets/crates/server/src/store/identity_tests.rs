//! Card 177 step C part 1: the matcher's rules (card177-spec.md D2, D3, D3a, D6, D8), one test
//! per acceptance line it can decide on its own (numbers = the spec's acceptance list).

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use super::identity::*;
use super::random_hex;

const T0: i64 = 1_800_000_000;

fn tmp() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("c177-identity-{}", random_hex(6)));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A NAS file without `serverino` (production): no usable inode.
fn fp(size: u64, mtime: i64, quick: &str) -> Fingerprint {
    Fingerprint { size, mtime: Some(mtime), inode: Some(7), real_inode: false, dev: Some(1), born: None, quick: Some(quick.into()) }
}

/// A real-inode file on device `dev`, born at `born`.
fn real_fp(inode: u64, dev: u64, born: Option<i64>, size: u64, quick: &str) -> Fingerprint {
    Fingerprint { size, mtime: Some(T0), inode: Some(inode), real_inode: true, dev: Some(dev), born, quick: Some(quick.into()) }
}

/// One missing file on its own (callers always go through `match_all`).
fn match_file(m: &Missing, cands: &[Candidate]) -> Verdict {
    match_all(std::slice::from_ref(m), &[], cands).remove(0)
}

fn missing(path: &str, fp: Fingerprint) -> Missing {
    Missing { id: "a1b2c3d4".into(), owner: "ann".into(), last_path: path.into(), gone_since: T0, fp }
}

fn cand(path: &str, appeared: i64, fp: Fingerprint) -> Candidate {
    Candidate { owner: "ann".into(), path: path.into(), appeared: Some(appeared), same_pass: false, anchored: false, fp }
}

#[test]
fn renamed_or_moved_file_is_the_same_file() {
    // Acceptance 1 and 2: same size, time and quick hash, seen a minute after the vanish.
    let m = missing("Money/Budget.xlsx", fp(50_000, T0 - 99, "h1"));
    assert_eq!(match_file(&m, &[cand("Money/Budget 2026.xlsx", T0 + 60, fp(50_000, T0 - 99, "h1"))]), Verdict::Same(0));
    assert_eq!(match_file(&m, &[cand("Old/Budget.xlsx", T0 + 60, fp(50_000, T0 - 99, "h1"))]), Verdict::Same(0));
}

#[test]
fn windows_copy_then_delete_matches_unless_the_copy_has_its_own_anchors() {
    // Acceptance 5: the copy is seen seconds before the original goes.
    let m = missing("A/Report.docx", fp(80_000, T0 - 500, "h"));
    let mut copy = cand("B/Report.docx", T0 - 5, fp(80_000, T0 - 500, "h"));
    assert_eq!(match_file(&m, std::slice::from_ref(&copy)), Verdict::Same(0));
    // Someone starred the copy in between: never merged (D3a iii).
    copy.anchored = true;
    assert_eq!(match_file(&m, &[copy]), Verdict::NotFound(Why::NoneSure));
}

#[test]
fn identical_copies_same_name_wins_else_no_match() {
    // Acceptance 6.
    let m = missing("A/Plan.xlsx", fp(9_000, T0, "h"));
    let same = cand("B/Plan.xlsx", T0 + 10, fp(9_000, T0, "h"));
    let other = cand("B/Plan (2).xlsx", T0 + 10, fp(9_000, T0, "h"));
    assert_eq!(match_file(&m, &[other.clone(), same.clone()]), Verdict::Same(1));
    let other2 = cand("C/Plan v2.xlsx", T0 + 10, fp(9_000, T0, "h"));
    assert_eq!(match_file(&m, &[other, other2]), Verdict::NotFound(Why::Tie));
    // Two with the same name in different folders: still a tie.
    let same2 = cand("C/Plan.xlsx", T0 + 10, fp(9_000, T0, "h"));
    assert_eq!(match_file(&m, &[same, same2]), Verdict::NotFound(Why::Tie));
}

#[test]
fn same_size_and_time_but_other_content_is_not_a_match() {
    // Acceptance 7.
    let m = missing("A/x.bin", fp(9_000, T0, "h1"));
    assert_eq!(match_file(&m, &[cand("A/y.bin", T0 + 10, fp(9_000, T0, "h2"))]), Verdict::NotFound(Why::NoneSure));
    // A hash not read yet never counts as equal.
    let mut unread = fp(9_000, T0, "h1");
    unread.quick = None;
    assert_eq!(match_file(&missing("A/x.bin", unread.clone()), &[cand("A/y.bin", T0, unread)]), Verdict::NotFound(Why::NoneSure));
}

#[test]
fn client_made_inode_alone_never_matches() {
    // Acceptance 8: no `serverino`, equal inode, other content.
    let m = missing("A/x.bin", fp(9_000, T0, "h1"));
    let c = cand("B/x.bin", T0 + 10, fp(9_000, T0, "h2"));
    assert_eq!((m.fp.inode, c.fp.inode), (Some(7), Some(7)));
    assert_eq!(match_file(&m, &[c]), Verdict::NotFound(Why::NoneSure));
}

#[test]
fn real_inode_matches_an_edited_file_and_vetoes_a_lookalike() {
    // Acceptance 9: with `serverino`, edited then moved = same inode, other content: matched.
    let real = |inode, size, quick: &str| real_fp(inode, 3, Some(T0 * 1_000_000_000), size, quick);
    let m = missing("A/x.docx", real(42, 9_000, "old"));
    assert_eq!(match_file(&m, &[cand("B/x.docx", T0 + 10, real(42, 12_000, "new"))]), Verdict::Same(0));
    // Same content on a real-inode mount but another file number: a copy, not this file.
    assert_eq!(match_file(&m, &[cand("B/x.docx", T0 + 10, real(43, 9_000, "old"))]), Verdict::NotFound(Why::NoneSure));
    // Without `serverino` the edited file is not matched (it stays missing).
    let m2 = missing("A/x.docx", fp(9_000, T0, "old"));
    assert_eq!(match_file(&m2, &[cand("B/x.docx", T0 + 10, fp(12_000, T0 + 5, "new"))]), Verdict::NotFound(Why::NoneSure));
}

#[test]
fn another_owners_space_is_never_adopted() {
    // Acceptance 14 (D8).
    let m = missing("A/x.bin", fp(9_000, T0, "h"));
    let mut c = cand("A/x.bin", T0 + 10, fp(9_000, T0, "h"));
    c.owner = "bob".into();
    assert_eq!(match_file(&m, &[c]), Verdict::NotFound(Why::NoneSure));
}

#[test]
fn empty_file_never_matches_by_content() {
    // Acceptance 27.
    let m = missing("A/empty.txt", fp(0, T0, "e"));
    assert_eq!(match_file(&m, &[cand("A/other.txt", T0 + 10, fp(0, T0, "e"))]), Verdict::NotFound(Why::NoneSure));
}

#[test]
fn a_lookalike_two_hours_later_is_outside_the_window() {
    // Acceptance 28: a template with the same size, time, head and tail, copied in 2 hours later.
    let m = missing("A/Form.docx", fp(30_000, T0 - 999, "h"));
    assert_eq!(match_file(&m, &[cand("A/Form.docx", T0 + 7200, fp(30_000, T0 - 999, "h"))]), Verdict::NotFound(Why::NoneSure));
    // Just inside the 10 minutes: matched; seen by the same pass: matched whatever the clock says.
    assert_eq!(match_file(&m, &[cand("A/Form.docx", T0 + WINDOW_SECS, fp(30_000, T0 - 999, "h"))]), Verdict::Same(0));
    let mut c = cand("A/Form.docx", T0 + 7200, fp(30_000, T0 - 999, "h"));
    c.same_pass = true;
    assert_eq!(match_file(&m, &[c]), Verdict::Same(0));
}

#[test]
fn explorer_copy_of_x_follows_the_tie_rule() {
    // Acceptance 29: "X - Copy" keeps X's time; X then deleted.
    let m = missing("A/X.xlsx", fp(20_000, T0 - 900, "h"));
    // The copy made long before the delete: outside the window, no match.
    assert_eq!(match_file(&m, &[cand("A/X - Copy.xlsx", T0 - 3600, fp(20_000, T0 - 900, "h"))]), Verdict::NotFound(Why::NoneSure));
    // The copy appeared inside the window and is the only one: it is taken.
    assert_eq!(match_file(&m, &[cand("A/X - Copy.xlsx", T0 - 30, fp(20_000, T0 - 900, "h"))]), Verdict::Same(0));
    // Two such copies, neither with the old name: tie, no match.
    let two = [cand("A/X - Copy.xlsx", T0 - 30, fp(20_000, T0 - 900, "h")), cand("A/X - Copy (2).xlsx", T0 - 20, fp(20_000, T0 - 900, "h"))];
    assert_eq!(match_file(&m, &two), Verdict::NotFound(Why::Tie));
}

#[test]
fn small_identical_copies_need_a_real_inode() {
    // Acceptance 30: under 4 KiB, only a real inode decides.
    let m = missing("A/note.txt", fp(SMALL_FILE - 1, T0, "h"));
    assert_eq!(match_file(&m, &[cand("B/note.txt", T0 + 10, fp(SMALL_FILE - 1, T0, "h"))]), Verdict::NotFound(Why::NoneSure));
    let real = real_fp(5, 3, Some(T0 * 1_000_000_000), 100, "h");
    assert_eq!(match_file(&missing("A/note.txt", real.clone()), &[cand("B/note.txt", T0 + 10, real)]), Verdict::Same(0));
}

#[test]
fn quick_hash_reads_both_ends_and_survives_a_rename() {
    // D2: first and last 64 KiB plus the size; whole file under 128 KiB.
    let dir = tmp();
    let big: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    fs::write(dir.join("a.bin"), &big).unwrap();
    let h = quick_hash(&dir.join("a.bin")).unwrap();
    fs::rename(dir.join("a.bin"), dir.join("renamed.bin")).unwrap();
    assert_eq!(quick_hash(&dir.join("renamed.bin")).unwrap(), h, "a rename keeps the hash");
    // A change in the middle (not read) keeps it; a change in the tail or the size does not.
    let mut mid = big.clone();
    mid[150_000] ^= 1;
    fs::write(dir.join("mid.bin"), &mid).unwrap();
    assert_eq!(quick_hash(&dir.join("mid.bin")).unwrap(), h);
    let mut tail = big.clone();
    tail[299_999] ^= 1;
    fs::write(dir.join("tail.bin"), &tail).unwrap();
    assert_ne!(quick_hash(&dir.join("tail.bin")).unwrap(), h);
    fs::write(dir.join("short.bin"), &big[..299_999]).unwrap();
    assert_ne!(quick_hash(&dir.join("short.bin")).unwrap(), h);
    // Small file: every byte counts.
    let mut small = big[..100_000].to_vec();
    fs::write(dir.join("s1.bin"), &small).unwrap();
    small[50_000] ^= 1;
    fs::write(dir.join("s2.bin"), &small).unwrap();
    assert_ne!(quick_hash(&dir.join("s1.bin")).unwrap(), quick_hash(&dir.join("s2.bin")).unwrap());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn routine_cycle_is_stat_only() {
    // Acceptance 35 (the rule part): content is read again only when size or time changed.
    let dir = tmp();
    let p = dir.join("f.bin");
    fs::write(&p, vec![1u8; 10_000]).unwrap();
    let mut known = Fingerprint::stat(&p, false).unwrap();
    assert!(known.needs_hash(&known.clone()), "never read yet");
    known.quick = Some(quick_hash(&p).unwrap());
    let now = Fingerprint::stat(&p, false).unwrap();
    assert!(!known.needs_hash(&now), "unchanged: no read");
    fs::write(&p, vec![1u8; 10_001]).unwrap();
    assert!(known.needs_hash(&Fingerprint::stat(&p, false).unwrap()), "size changed: read again");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn fingerprint_record_round_trips_and_reads_old_records() {
    let f = real_fp(9, 3, Some(77), 5, "ab");
    let back: Fingerprint = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
    assert_eq!(back, f);
    let bare: Fingerprint = serde_json::from_str(r#"{"size":5,"mtime":1}"#).unwrap();
    assert_eq!((bare.inode, bare.real_inode, bare.dev, bare.born, bare.quick), (None, false, None, None, None));
}

fn folder(path: &str, kids: &[&str]) -> FolderSeen {
    let children: BTreeSet<String> = kids.iter().map(|k| k.to_string()).collect();
    FolderSeen { owner: "ann".into(), path: path.into(), children, appeared: Some(T0 + 30), ..Default::default() }
}

fn gone_folder(path: &str, kids: &[&str]) -> MissingFolder {
    MissingFolder { id: "f00d".into(), seen: folder(path, kids), gone_since: T0 }
}

fn match_folder(old: &MissingFolder, cands: &[FolderSeen]) -> Verdict {
    match_all_folders(std::slice::from_ref(old), &[], cands).remove(0)
}

fn adopt(f: &mut FolderSeen, names: &[&str]) {
    f.adopted.insert("f00d".into(), names.iter().map(|n| n.to_string()).collect());
}

#[test]
fn folder_rules() {
    // Acceptance 4 and D6.
    let old = gone_folder("Work/Projects", &["a", "b", "c", "d", "e"]);
    // (b) same name under another parent, 4 of 5 children the same.
    assert_eq!(match_folder(&old, &[folder("Archive/Projects", &["a", "b", "c", "d", "z"])]), Verdict::Same(0));
    // ... but only 3 of 5 is not enough.
    assert_eq!(match_folder(&old, &[folder("Archive/Projects", &["a", "b", "c", "y", "z"])]), Verdict::NotFound(Why::NoneSure));
    // (c) renamed in the same parent.
    assert_eq!(match_folder(&old, &[folder("Work/Projects 2026", &["a", "b", "c", "d", "e"])]), Verdict::Same(0));
    // (c) needs at least 3 children.
    let tiny = gone_folder("Work/T", &["a", "b"]);
    assert_eq!(match_folder(&tiny, &[folder("Work/T2", &["a", "b"])]), Verdict::NotFound(Why::NoneSure));
    // A renamed AND moved folder is not matched by names alone.
    assert_eq!(match_folder(&old, &[folder("Other/Renamed", &["a", "b", "c", "d", "e"])]), Verdict::NotFound(Why::NoneSure));
    // Two equally good: tie.
    let two = [folder("X/Projects", &["a", "b", "c", "d", "e"]), folder("Y/Projects", &["a", "b", "c", "d", "e"])];
    assert_eq!(match_folder(&old, &two), Verdict::NotFound(Why::Tie));
    // (a) renamed and moved, with its anchored files adopted: most children came along, so it wins
    // over two name-only lookalikes.
    let mut moved = folder("Z/Anything", &["a", "b", "c", "x"]);
    adopt(&mut moved, &["a", "b"]);
    assert_eq!(match_folder(&old, &[two[0].clone(), two[1].clone(), moved.clone()]), Verdict::Same(2));
    // An anchored or other owner's folder never.
    let mut anchored = two[0].clone();
    anchored.anchored = true;
    assert_eq!(match_folder(&old, &[anchored]), Verdict::NotFound(Why::NoneSure));
    moved.owner = "bob".into();
    assert_eq!(match_folder(&old, &[moved]), Verdict::NotFound(Why::NoneSure));
}

#[test]
fn one_adopted_file_does_not_hand_a_folder_share_to_archive() {
    // Review of #668: a shared folder with 2 anchored files; one is moved into Archive, then the
    // folder is deleted. Archive must not take the folder's identity (and its share). The old
    // test asserted the opposite (any adopted file won); that was the unsafe reading.
    let old = gone_folder("Shared/Team", &["plan.xlsx", "notes.docx"]);
    let mut archive = folder("Archive", &["plan.xlsx", "old1", "old2", "old3", "old4"]);
    adopt(&mut archive, &["plan.xlsx"]);
    assert_eq!(match_folder(&old, &[archive]), Verdict::NotFound(Why::NoneSure));
    // Even a small folder holding 1 of 2 known children is not "most".
    let mut half = folder("Elsewhere", &["plan.xlsx"]);
    adopt(&mut half, &["plan.xlsx"]);
    assert_eq!(match_folder(&old, &[half]), Verdict::NotFound(Why::NoneSure));
    // 2 adopted of 3 known, renamed on the way: most came, so it is the folder.
    let old3 = gone_folder("Shared/Team", &["plan.xlsx", "notes.docx", "c.txt"]);
    let mut moved = folder("Other/Team now", &["plan v2.xlsx", "notes.docx"]);
    adopt(&mut moved, &["plan.xlsx", "notes.docx"]);
    assert_eq!(match_folder(&old3, &[moved]), Verdict::Same(0));
}

#[test]
fn folders_follow_the_time_window() {
    // Review of #668: an old backup folder with the same name and children, there for years,
    // never takes a deleted folder's identity.
    let old = gone_folder("Work/Projects", &["a", "b", "c", "d", "e"]);
    let mut backup = folder("Backup/Projects", &["a", "b", "c", "d", "e"]);
    backup.appeared = Some(T0 - 3 * 365 * 86_400);
    assert_eq!(match_folder(&old, std::slice::from_ref(&backup)), Verdict::NotFound(Why::NoneSure));
    backup.appeared = Some(T0 - WINDOW_SECS - 1);
    assert_eq!(match_folder(&old, std::slice::from_ref(&backup)), Verdict::NotFound(Why::NoneSure));
    backup.appeared = Some(T0 + WINDOW_SECS + 1);
    assert_eq!(match_folder(&old, std::slice::from_ref(&backup)), Verdict::NotFound(Why::NoneSure));
    backup.appeared = Some(T0 + WINDOW_SECS);
    assert_eq!(match_folder(&old, std::slice::from_ref(&backup)), Verdict::Same(0));
    // Adopted files do not lift the window either.
    let mut moved = folder("Z/Anything", &["a", "b", "c"]);
    adopt(&mut moved, &["a", "b", "c"]);
    moved.appeared = Some(T0 - 7200);
    assert_eq!(match_folder(&old, &[moved]), Verdict::NotFound(Why::NoneSure));
}

#[test]
fn a_folder_wanted_by_two_missing_folders_is_a_tie() {
    let a = gone_folder("A/Projects", &["a", "b", "c", "d", "e"]);
    let mut b = gone_folder("B/Projects", &["a", "b", "c", "d", "e"]);
    b.id = "beef".into();
    let c = folder("C/Projects", &["a", "b", "c", "d", "e"]);
    assert_eq!(match_all_folders(&[a, b], &[], &[c]), vec![Verdict::NotFound(Why::Tie); 2]);
}

#[test]
fn reused_inode_never_matches() {
    // Review of #668: ext4 and ZFS hand a freed inode number out again at once. Budget.xlsx is
    // deleted and an unrelated Notes.docx gets its number: no match, small, empty or large.
    let born_old = Some(T0 * 1_000_000_000);
    let born_new = Some((T0 + 20) * 1_000_000_000);
    for size in [0, 100, 50_000] {
        let m = missing("A/Budget.xlsx", real_fp(439_475, 3, born_old, size, "budget"));
        let c = cand("A/Notes.docx", T0 + 20, real_fp(439_475, 3, born_new, size, "notes"));
        assert_eq!(match_file(&m, std::slice::from_ref(&c)), Verdict::NotFound(Why::NoneSure), "size {size}");
        // Birth time not known (old record or a file system without it): the inode alone never
        // decides; small files stay unmatched, others need size, time and hash.
        let mut m2 = m.clone();
        m2.fp.born = None;
        assert_eq!(match_file(&m2, &[c]), Verdict::NotFound(Why::NoneSure), "size {size}, no btime");
    }
    // No birth time, but a large file with the same size, time and hash: content decides.
    let mut m = missing("A/Budget.xlsx", real_fp(9, 3, None, 50_000, "h"));
    m.fp.born = None;
    assert_eq!(match_file(&m, &[cand("B/Budget.xlsx", T0 + 20, real_fp(9, 3, None, 50_000, "h"))]), Verdict::Same(0));
    // ... and an edited one (inode only) does not.
    assert_eq!(match_file(&m, &[cand("B/Budget.xlsx", T0 + 20, real_fp(9, 3, None, 60_000, "h2"))]), Verdict::NotFound(Why::NoneSure));
}

/// A folder for disk tests that is not tmpfs (tmpfs never reuses an inode number, so a reuse
/// test there proves nothing). `None` when only tmpfs is at hand.
#[cfg(target_os = "linux")]
fn disk_dir() -> Option<PathBuf> {
    const TMPFS_MAGIC: u64 = 0x0102_1994;
    let is_tmpfs = |d: &std::path::Path| {
        let c = std::ffi::CString::new(d.as_os_str().as_encoded_bytes()).unwrap();
        let mut st: libc::statfs = unsafe { std::mem::zeroed() };
        // SAFETY: c is a valid C string and st a properly sized out-parameter.
        unsafe { libc::statfs(c.as_ptr(), &mut st) == 0 && st.f_type as u64 == TMPFS_MAGIC }
    };
    for base in [std::env::temp_dir(), std::env::current_dir().ok()?] {
        if !is_tmpfs(&base) {
            let dir = base.join(format!(".c177-identity-{}", random_hex(6)));
            if fs::create_dir_all(&dir).is_ok() {
                return Some(dir);
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
#[test]
fn reused_inode_on_this_disk_is_told_apart() {
    // Review of #668: delete a file, create files until the file system really hands the same
    // inode number out again (checked), and see that the new file is not taken for the old one.
    let Some(dir) = disk_dir() else {
        eprintln!("SKIP: only tmpfs here, inode numbers are never reused");
        return;
    };
    let a = dir.join("Budget.xlsx");
    fs::write(&a, b"").unwrap();
    let old = Fingerprint::stat(&a, true).unwrap();
    // A rename keeps the inode, device and birth time: still the same file.
    fs::rename(&a, dir.join("Budget 2.xlsx")).unwrap();
    let renamed = Fingerprint::stat(&dir.join("Budget 2.xlsx"), true).unwrap();
    let m = missing("A/Budget.xlsx", old.clone());
    let want = if old.born.is_some() { Verdict::Same(0) } else { Verdict::NotFound(Why::NoneSure) };
    assert_eq!(match_file(&m, &[cand("A/Budget 2.xlsx", T0 + 5, renamed)]), want);
    fs::remove_file(dir.join("Budget 2.xlsx")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    let mut reused = None;
    for i in 0..64 {
        let b = dir.join(format!("Notes {i}.docx"));
        fs::write(&b, b"").unwrap();
        let new = Fingerprint::stat(&b, true).unwrap();
        if new.inode == old.inode {
            reused = Some(new);
            break;
        }
    }
    let Some(new) = reused else {
        let _ = fs::remove_dir_all(&dir);
        eprintln!("SKIP: this file system did not reuse the inode number in 64 tries");
        return;
    };
    assert_eq!((new.inode, new.dev), (old.inode, old.dev), "the number really was reused");
    assert_eq!(match_file(&m, &[cand("A/Notes.docx", T0 + 5, new)]), Verdict::NotFound(Why::NoneSure));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn equal_inode_numbers_on_two_devices_mean_nothing() {
    // Review of #668: My files and each server folder are separate mounts; inode 12 on one is
    // not inode 12 on the other, whatever the birth times say.
    let born = Some(T0 * 1_000_000_000);
    let m = missing("A/x.docx", real_fp(12, 1, born, 9_000, "old"));
    assert_eq!(match_file(&m, &[cand("S/x.docx", T0 + 10, real_fp(12, 2, born, 12_000, "new"))]), Verdict::NotFound(Why::NoneSure));
    // Small: never by content, so no match either.
    let m = missing("A/n.txt", real_fp(12, 1, born, 100, "h"));
    assert_eq!(match_file(&m, &[cand("S/n.txt", T0 + 10, real_fp(12, 2, born, 100, "h"))]), Verdict::NotFound(Why::NoneSure));
    // Different numbers on two devices are no veto: a large file moved across mounts still matches
    // by size, time and hash (acceptance 3).
    let m = missing("A/x.docx", real_fp(12, 1, born, 9_000, "h"));
    assert_eq!(match_file(&m, &[cand("S/x.docx", T0 + 10, real_fp(99, 2, Some(1), 9_000, "h"))]), Verdict::Same(0));
}

#[test]
fn one_candidate_wanted_by_two_missing_files_is_a_tie() {
    // Review of #668: A/Plan.xlsx (shared with Bob) and B/Plan.xlsx (shared with Carol) are
    // identical; both go and one Plan.xlsx appears. Which one came back can't be known.
    let a = missing("A/Plan.xlsx", fp(9_000, T0, "h"));
    let mut b = missing("B/Plan.xlsx", fp(9_000, T0, "h"));
    b.id = "e5f6".into();
    let c = cand("C/Plan.xlsx", T0 + 10, fp(9_000, T0, "h"));
    assert_eq!(match_all(&[a.clone(), b.clone()], &[], std::slice::from_ref(&c)), vec![Verdict::NotFound(Why::Tie); 2]);
    // A different file alongside is still matched to its own missing item.
    let mut other = missing("A/Other.xlsx", fp(70_000, T0, "o"));
    other.id = "0707".into();
    let oc = cand("C/Other.xlsx", T0 + 10, fp(70_000, T0, "o"));
    assert_eq!(match_all(&[a, other, b], &[], &[c, oc]), vec![Verdict::NotFound(Why::Tie), Verdict::Same(1), Verdict::NotFound(Why::Tie)]);
}

#[test]
fn early_edge_of_the_window() {
    // Seen 10 minutes and 1 second before the file was first seen gone: no match; at 10 minutes: match.
    let m = missing("A/Form.docx", fp(30_000, T0 - 999, "h"));
    assert_eq!(match_file(&m, &[cand("B/Form.docx", T0 - WINDOW_SECS - 1, fp(30_000, T0 - 999, "h"))]), Verdict::NotFound(Why::NoneSure));
    assert_eq!(match_file(&m, &[cand("B/Form.docx", T0 - WINDOW_SECS, fp(30_000, T0 - 999, "h"))]), Verdict::Same(0));
}

#[test]
fn late_edge_of_the_window() {
    // Review of #668: +600 s matches, +601 s does not (files).
    let m = missing("A/Form.docx", fp(30_000, T0 - 999, "h"));
    assert_eq!(match_file(&m, &[cand("B/Form.docx", T0 + WINDOW_SECS, fp(30_000, T0 - 999, "h"))]), Verdict::Same(0));
    assert_eq!(match_file(&m, &[cand("B/Form.docx", T0 + WINDOW_SECS + 1, fp(30_000, T0 - 999, "h"))]), Verdict::NotFound(Why::NoneSure));
}

#[test]
fn extreme_times_never_pass_the_window() {
    // Review of #668: `(a - b).abs()` overflowed; abs_diff does not.
    let mut m = missing("A/x.bin", fp(9_000, T0, "h"));
    m.gone_since = i64::MIN;
    assert_eq!(match_file(&m, &[cand("B/x.bin", i64::MAX, fp(9_000, T0, "h"))]), Verdict::NotFound(Why::NoneSure));
    m.gone_since = i64::MAX;
    assert_eq!(match_file(&m, &[cand("B/x.bin", i64::MIN, fp(9_000, T0, "h"))]), Verdict::NotFound(Why::NoneSure));
}

#[test]
fn unknown_modified_time_never_counts_as_equal() {
    // Review of #668: a time before 1970 is unknown, never 0.
    let mut old = fp(9_000, 0, "h");
    old.mtime = None;
    let m = missing("A/x.bin", old.clone());
    assert_eq!(match_file(&m, &[cand("B/x.bin", T0 + 10, old)]), Verdict::NotFound(Why::NoneSure));
    let dir = tmp();
    let p = dir.join("old.bin");
    fs::write(&p, b"x").unwrap();
    let f = fs::File::options().write(true).open(&p).unwrap();
    f.set_modified(std::time::UNIX_EPOCH - std::time::Duration::from_secs(100)).unwrap();
    assert_eq!(Fingerprint::stat(&p, false).unwrap().mtime, None);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn unconfirmed_twin_makes_a_tie() {
    // Blocker B1 of the second review: A/Plan.xlsx (shared with Bob) and S/Plan.xlsx (a server
    // folder, shared with Carol) are identical. A is confirmed gone; S has had one "gone" answer
    // (or its folder was never listed). C/Plan.xlsx appears: it may be S, so no match.
    let a = missing("A/Plan.xlsx", fp(9_000, T0, "h"));
    let s_twin = fp(9_000, T0, "h");
    let c = cand("C/Plan.xlsx", T0 + 10, fp(9_000, T0, "h"));
    assert_eq!(match_all(std::slice::from_ref(&a), std::slice::from_ref(&s_twin), std::slice::from_ref(&c)), vec![Verdict::NotFound(Why::Tie)]);
    // Without the twin (S confirmed present) it is A.
    assert_eq!(match_all(std::slice::from_ref(&a), &[], std::slice::from_ref(&c)), vec![Verdict::Same(0)]);
    // An unconfirmed item with other content changes nothing.
    assert_eq!(match_all(std::slice::from_ref(&a), &[fp(9_000, T0, "other")], std::slice::from_ref(&c)), vec![Verdict::Same(0)]);
}

#[test]
fn the_same_path_twice_is_not_a_tie() {
    // Review of #668: a doubled candidate entry never blocks the match.
    let m = missing("A/x.bin", fp(9_000, T0, "h"));
    let c = cand("B/x.bin", T0 + 10, fp(9_000, T0, "h"));
    assert_eq!(match_file(&m, &[c.clone(), c]), Verdict::Same(0));
    let old = gone_folder("Work/Projects", &["a", "b", "c", "d", "e"]);
    let f = folder("Archive/Projects", &["a", "b", "c", "d", "e"]);
    assert_eq!(match_folder(&old, &[f.clone(), f]), Verdict::Same(0));
}

#[test]
fn appeared_means_first_seen_in_a_folder_listed_before() {
    // Threat T3: a server folder opened for the first time lists a months-old Budget.xlsx. Its
    // appearance time is unknown (None), so it is never matched, not even in the same pass.
    let m = missing("Money/Budget.xlsx", fp(50_000, T0 - 99, "h1"));
    let mut c = cand("Server/Budget.xlsx", T0, fp(50_000, T0 - 99, "h1"));
    c.appeared = None;
    c.same_pass = true;
    assert_eq!(match_file(&m, &[c]), Verdict::NotFound(Why::NoneSure));
    // A rename seen by a later listing of a folder listed before: first seen now, same pass.
    let mut r = cand("Money/Budget 2026.xlsx", T0 + 5, fp(50_000, T0 - 99, "h1"));
    r.same_pass = true;
    assert_eq!(match_file(&m, &[r]), Verdict::Same(0));
    // Folders too.
    let old = gone_folder("Work/Projects", &["a", "b", "c", "d", "e"]);
    let mut f = folder("Server/Projects", &["a", "b", "c", "d", "e"]);
    f.appeared = None;
    f.same_pass = true;
    assert_eq!(match_folder(&old, &[f]), Verdict::NotFound(Why::NoneSure));
}

#[test]
fn folder_rule_b_needs_three_children_or_a_moved_file() {
    // Review of #668: Clients/2024 with one child Invoice.pdf never matches Old/2024 on names.
    let old = gone_folder("Clients/2024", &["Invoice.pdf"]);
    assert_eq!(match_folder(&old, &[folder("Old/2024", &["Invoice.pdf"])]), Verdict::NotFound(Why::NoneSure));
    let two = gone_folder("Clients/2024", &["a", "b"]);
    assert_eq!(match_folder(&two, &[folder("Old/2024", &["a", "b"])]), Verdict::NotFound(Why::NoneSure));
    // With the anchored file's id moved in, it is that folder.
    let mut moved = folder("Old/2024", &["Invoice.pdf"]);
    adopt(&mut moved, &["Invoice.pdf"]);
    assert_eq!(match_folder(&old, &[moved]), Verdict::Same(0));
}

#[cfg(unix)]
#[test]
fn symlinks_fifos_and_devices_are_refused() {
    // Review of #668: a symlink candidate pointing at the moved file must not borrow its inode,
    // device and birth time; a FIFO must not block; a device must not be read without limit.
    let dir = tmp();
    let real = dir.join("real.bin");
    fs::write(&real, vec![3u8; 10_000]).unwrap();
    let link = dir.join("link.bin");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert!(Fingerprint::stat(&link, true).is_err(), "symlink stat");
    assert!(quick_hash(&link).is_err(), "symlink hash");
    let fifo = dir.join("pipe");
    let c = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: c is a valid C string.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    assert!(Fingerprint::stat(&fifo, true).is_err(), "fifo stat");
    assert!(quick_hash(&fifo).is_err(), "fifo hash");
    assert!(Fingerprint::stat(std::path::Path::new("/dev/zero"), true).is_err(), "device stat");
    assert!(quick_hash(std::path::Path::new("/dev/zero")).is_err(), "device hash");
    assert!(quick_hash(&dir).is_err(), "folder hash");
    assert!(Fingerprint::stat(&dir, true).is_ok(), "folders are fine");
    // The real file still works. A link can never be a candidate: it has no fingerprint (the
    // `stat(link)` error above), so only the real file can match.
    let m = missing("A/real.bin", Fingerprint::stat(&real, true).unwrap());
    let real_cand = cand("B/real.bin", T0 + 10, Fingerprint::stat(&real, true).unwrap());
    assert_eq!(match_file(&m, &[real_cand]), Verdict::Same(0));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn twin_with_unread_hash_or_unknown_time_is_a_tie() {
    // Blocker B1a of the third review: S/Plan.xlsx (shared with Carol) was anchored a minute ago,
    // so its hash is not read yet. It still counts as a claim on C/Plan.xlsx.
    let a = missing("A/Plan.xlsx", fp(9_000, T0, "h"));
    let c = cand("C/Plan.xlsx", T0 + 10, fp(9_000, T0, "h"));
    let mut unread = fp(9_000, T0, "h");
    unread.quick = None;
    assert_eq!(match_all(std::slice::from_ref(&a), &[unread], std::slice::from_ref(&c)), vec![Verdict::NotFound(Why::Tie)]);
    let mut no_time = fp(9_000, T0, "h");
    no_time.mtime = None;
    assert_eq!(match_all(std::slice::from_ref(&a), &[no_time], std::slice::from_ref(&c)), vec![Verdict::NotFound(Why::Tie)]);
    // Another size rules a twin out even with an unread hash.
    let mut other = fp(9_001, T0, "h");
    other.quick = None;
    assert_eq!(match_all(std::slice::from_ref(&a), &[other], std::slice::from_ref(&c)), vec![Verdict::Same(0)]);
}

#[test]
fn twin_with_another_inode_but_same_content_is_a_tie() {
    // B1a: a phone or Nextcloud moved the twin as delete + create (new inode, same device). A is on
    // device 1, so its inode can't tell and it matches on content; the twin must still count.
    let a = missing("A/Plan.xlsx", real_fp(9, 1, Some(T0 - 500), 9_000, "h"));
    let twin = real_fp(5, 2, Some(T0 - 500), 9_000, "h");
    let c = cand("C/Plan.xlsx", T0 + 10, real_fp(6, 2, Some(T0), 9_000, "h"));
    assert_eq!(match_all(std::slice::from_ref(&a), std::slice::from_ref(&twin), std::slice::from_ref(&c)), vec![Verdict::NotFound(Why::Tie)]);
    assert_eq!(match_all(std::slice::from_ref(&a), &[], std::slice::from_ref(&c)), vec![Verdict::Same(0)]);
}

#[test]
fn templated_folder_with_an_unconfirmed_twin_is_a_tie() {
    // Blocker B1b: Clients/Acme/2024 (shared with Bob) and Clients/Acme/2025 (shared with Carol)
    // hold the same child names. 2024 is confirmed gone; 2025 has had one "gone" answer. "2025 old"
    // appears: it passes rule (c) for both, so it is a tie, never 2024.
    let kids = ["Invoices", "Receipts", "Statements"];
    let gone = gone_folder("Clients/Acme/2024", &kids);
    let twin = gone_folder("Clients/Acme/2025", &kids);
    let c = folder("Clients/Acme/2025 old", &kids);
    assert_eq!(
        match_all_folders(std::slice::from_ref(&gone), std::slice::from_ref(&twin), std::slice::from_ref(&c)),
        vec![Verdict::NotFound(Why::Tie)]
    );
    assert_eq!(match_all_folders(std::slice::from_ref(&gone), &[], std::slice::from_ref(&c)), vec![Verdict::Same(0)]);
    // Rule (b): Acme/2024 gone, Beta/2024 unconfirmed, Archive/2024 appears.
    let gone_b = gone_folder("Clients/Acme/2024", &kids);
    let mut twin_b = gone_folder("Clients/Beta/2024", &kids);
    twin_b.seen.owner = "someone else".into();
    let moved = folder("Archive/2024", &kids);
    assert_eq!(
        match_all_folders(std::slice::from_ref(&gone_b), std::slice::from_ref(&twin_b), std::slice::from_ref(&moved)),
        vec![Verdict::NotFound(Why::Tie)]
    );
    // An unconfirmed folder with other children changes nothing.
    let unrelated = gone_folder("Clients/Acme/Notes", &["x", "y", "z"]);
    assert_eq!(match_all_folders(std::slice::from_ref(&gone), std::slice::from_ref(&unrelated), std::slice::from_ref(&c)), vec![Verdict::Same(0)]);
}

#[test]
fn folder_twin_qualifying_only_under_rule_a_is_a_tie() {
    // B1c of the fourth review: 2024 (Bob, confirmed gone) and 2025 (Carol, one "gone" answer) are
    // templated. Ann renamed 2025 to "2025 old" and removed y1 and y2, so 2025 qualifies only under
    // rule (a) (its anchored file moved in; child-name share 5/7 is below 0.8). Still a claim: Tie.
    let gone = gone_folder("Clients/Acme/2024", &["I", "R", "S", "N", "X"]);
    let mut twin = gone_folder("Clients/Acme/2025", &["I", "R", "S", "N", "X", "y1", "y2"]);
    twin.id = "beef".into();
    let mut c = folder("Clients/Acme/2025 old", &["I", "R", "S", "N", "X"]);
    c.adopted.insert("beef".into(), ["I".to_string()].into_iter().collect());
    assert_eq!(
        match_all_folders(std::slice::from_ref(&gone), std::slice::from_ref(&twin), std::slice::from_ref(&c)),
        vec![Verdict::NotFound(Why::Tie)]
    );
    assert_eq!(match_all_folders(std::slice::from_ref(&gone), &[], std::slice::from_ref(&c)), vec![Verdict::Same(0)]);
}
