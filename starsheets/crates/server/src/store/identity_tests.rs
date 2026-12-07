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
    Fingerprint { size, mtime, inode: Some(7), real_inode: false, quick: Some(quick.into()) }
}

fn missing(path: &str, fp: Fingerprint) -> Missing {
    Missing { id: "a1b2c3d4".into(), owner: "ann".into(), last_path: path.into(), gone_since: T0, fp }
}

fn cand(path: &str, appeared: i64, fp: Fingerprint) -> Candidate {
    Candidate { owner: "ann".into(), path: path.into(), appeared, same_pass: false, anchored: false, fp }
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
    let real = |inode, size, quick: &str| Fingerprint { size, mtime: T0, inode: Some(inode), real_inode: true, quick: Some(quick.into()) };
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
    let real = Fingerprint { size: 100, mtime: T0, inode: Some(5), real_inode: true, quick: Some("h".into()) };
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
    let f = Fingerprint { size: 5, mtime: T0, inode: Some(9), real_inode: true, quick: Some("ab".into()) };
    let back: Fingerprint = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
    assert_eq!(back, f);
    let bare: Fingerprint = serde_json::from_str(r#"{"size":5,"mtime":1}"#).unwrap();
    assert_eq!((bare.inode, bare.real_inode, bare.quick), (None, false, None));
}

fn folder(path: &str, kids: &[&str]) -> FolderSeen {
    let children: BTreeSet<String> = kids.iter().map(|k| k.to_string()).collect();
    FolderSeen { owner: "ann".into(), path: path.into(), children, anchored: false, adopted: 0 }
}

#[test]
fn folder_rules() {
    // Acceptance 4 and D6.
    let old = folder("Work/Projects", &["a", "b", "c", "d", "e"]);
    // (b) same name under another parent, 4 of 5 children the same.
    assert_eq!(match_folder(&old, &[folder("Archive/Projects", &["a", "b", "c", "d", "z"])]), Verdict::Same(0));
    // ... but only 3 of 5 is not enough.
    assert_eq!(match_folder(&old, &[folder("Archive/Projects", &["a", "b", "c", "y", "z"])]), Verdict::NotFound(Why::NoneSure));
    // (c) renamed in the same parent.
    assert_eq!(match_folder(&old, &[folder("Work/Projects 2026", &["a", "b", "c", "d", "e"])]), Verdict::Same(0));
    // (c) needs at least 3 children.
    let tiny = folder("Work/T", &["a", "b"]);
    assert_eq!(match_folder(&tiny, &[folder("Work/T2", &["a", "b"])]), Verdict::NotFound(Why::NoneSure));
    // A renamed AND moved folder is not matched by names alone.
    assert_eq!(match_folder(&old, &[folder("Other/Renamed", &["a", "b", "c", "d", "e"])]), Verdict::NotFound(Why::NoneSure));
    // Two equally good: tie.
    let two = [folder("X/Projects", &["a", "b", "c", "d", "e"]), folder("Y/Projects", &["a", "b", "c", "d", "e"])];
    assert_eq!(match_folder(&old, &two), Verdict::NotFound(Why::Tie));
    // (a) adopted files win over names; an anchored or other owner's folder never.
    let mut adopted = folder("Z/Anything", &["q"]);
    adopted.adopted = 2;
    assert_eq!(match_folder(&old, &[two[0].clone(), adopted.clone()]), Verdict::Same(1));
    let mut anchored = two[0].clone();
    anchored.anchored = true;
    assert_eq!(match_folder(&old, &[anchored]), Verdict::NotFound(Why::NoneSure));
    adopted.owner = "bob".into();
    assert_eq!(match_folder(&old, &[adopted]), Verdict::NotFound(Why::NoneSure));
}
