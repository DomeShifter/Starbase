//! Card 332 slice S5b: the gated move. Low disk refuses with no writes; a bad backup refuses; a
//! read-back mismatch gives `check-failed-*` with the marks untouched; a crash at every step is
//! retried cleanly to one file and one backup copy; a second run is a no-op; a decision file that
//! is already there with lines the index lacks is kept.
use super::decisions_move_tests::{Ph, library, listing, one};
use crate::photos::decisions_move::{FILE, FREE, HOOK, Moved, Step};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Every mark the move must never change (rows of the decision tables, faces' person/hidden/auto).
fn marks(ph: &Ph) -> Vec<String> {
    ph.with_db(|ix| {
        let c = ix.conn();
        let mut out = Vec::new();
        for s in [
            "SELECT * FROM person_names",
            "SELECT * FROM face_not",
            "SELECT * FROM merges",
            "SELECT * FROM lookalike_dismissed",
            "SELECT k, v FROM settings WHERE k LIKE 'cover:%'",
            "SELECT id, person, hidden, auto FROM faces",
            "SELECT * FROM people",
        ] {
            let mut st = c.prepare(&format!("{s} ORDER BY 1, 2")).unwrap();
            let n = st.column_count();
            let rows = st
                .query_map([], |r| (0..n).map(|i| r.get::<_, rusqlite::types::Value>(i)).collect::<rusqlite::Result<Vec<_>>>())
                .unwrap();
            for row in rows {
                out.push(format!("{s}: {:?}", row.unwrap()));
            }
        }
        out
    })
}

fn meta(ph: &Ph) -> PathBuf {
    ph.meta.clone()
}

fn setting(ph: &Ph, k: &str) -> Option<String> {
    ph.with_db(|ix| ix.conn().query_row("SELECT v FROM settings WHERE k = ?1", [k], |r| r.get(0)).ok())
}

fn named(dir: &Path, part: &str) -> Vec<String> {
    listing(dir).into_iter().map(|(n, _)| n).filter(|n| n.contains(part)).collect()
}

fn lines(ph: &Ph) -> i64 {
    one(ph, "SELECT COUNT(*) FROM decision_line")
}

fn hook(f: impl FnMut(Step, &Path) -> bool + 'static) {
    HOOK.with(|h| *h.borrow_mut() = Some(Box::new(f)));
}

fn clear() {
    HOOK.with(|h| *h.borrow_mut() = None);
    FREE.with(|f| f.set(None));
}

fn done(m: Moved) -> crate::photos::decisions_move::Report {
    match m {
        Moved::Done(r) => r,
        other => panic!("expected the move to finish: {other:?}"),
    }
}

/// Low disk: refused, nothing written (settings folder listing, lines, marks); positive control:
/// with room the same run writes the file, a backup copy and lines.
#[tokio::test]
async fn decisions_s5b_low_disk_refuses_with_no_writes() {
    let l = library("s5b-disk", false).await;
    let (dir, lines0, marks0) = (meta(&l.ph), lines(&l.ph), marks(&l.ph));
    let before = listing(&dir);
    FREE.with(|f| f.set(Some(1000)));
    let r = l.ph.move_decisions();
    clear();
    assert!(matches!(&r, Moved::Refused(w) if w.contains("bytes free")), "{r:?}");
    assert_eq!(listing(&dir), before, "nothing written in the settings folder");
    assert_eq!(lines(&l.ph), lines0, "no line written");
    assert_eq!(marks(&l.ph), marks0);
    assert_eq!(setting(&l.ph, "decisions_moved"), None);
    let rep = done(l.ph.move_decisions());
    assert!(rep.ok() && rep.written > 0, "{}", rep.text());
    assert_ne!(listing(&dir), before, "control: with room the move writes");
    assert_eq!(named(&dir, "photos-index-pre332-").len(), 1);
    assert_eq!(marks(&l.ph), marks0, "the move changes no mark");
}

/// A backup copy that fails quick_check: refused, no copy kept, no line, no file.
#[tokio::test]
async fn decisions_s5b_bad_backup_refuses() {
    let l = library("s5b-bad", false).await;
    let (dir, lines0) = (meta(&l.ph), lines(&l.ph));
    let before = listing(&dir);
    hook(|s, p| {
        if s == Step::Vacuumed {
            std::fs::write(p, b"not a database at all, just bytes").unwrap();
        }
        false
    });
    let r = l.ph.move_decisions();
    clear();
    assert!(matches!(&r, Moved::Refused(w) if w.contains("failed its check")), "{r:?}");
    assert_eq!(listing(&dir), before, "no copy, no tmp, no file");
    assert_eq!(lines(&l.ph), lines0);
    assert_eq!(setting(&l.ph, "decisions_backup"), None);
    done(l.ph.move_decisions());
    assert_eq!(named(&dir, "photos-index-pre332-").len(), 1, "control: a good copy is kept");
}

/// The file read back is not what was written: `check-failed-*` kept, no file, setting unset,
/// marks untouched. Case 1 a line lost (the check catches it), case 2 one extra blank line (only
/// the byte compare does). One backup copy over all three runs.
#[tokio::test]
async fn decisions_s5b_read_back_mismatch_gives_check_failed() {
    let l = library("s5b-back", true).await;
    let (dir, marks0) = (meta(&l.ph), marks(&l.ph));
    type Tamper = fn(&mut Vec<u8>);
    let cut: Tamper = |b| {
        let at = b.iter().rposition(|c| *c == b'\n').unwrap();
        b.truncate(at);
    };
    let blank: Tamper = |b| b.extend_from_slice(b"\n");
    for (n, f) in [cut, blank].into_iter().enumerate() {
        hook(move |s, p| {
            if s == Step::TmpWritten {
                let mut b = std::fs::read(p).unwrap();
                f(&mut b);
                std::fs::write(p, b).unwrap();
            }
            false
        });
        let r = l.ph.move_decisions();
        clear();
        let Moved::CheckFailed(rep, kept) = r else { panic!("case {n}: {r:?}") };
        assert!(!rep.ok() && kept.is_file(), "case {n}: {}", rep.text());
        if n == 1 {
            assert!(rep.problems.iter().any(|p| p.contains("read back differs")), "{}", rep.text());
        }
        assert!(!dir.join(FILE).exists(), "case {n}: no decision file");
        assert_eq!(named(&dir, ".check-failed-").len(), n + 1, "every failed text is kept");
        assert_eq!(setting(&l.ph, "decisions_moved"), None);
        assert_eq!(marks(&l.ph), marks0, "case {n}: the index's marks are untouched");
    }
    done(l.ph.move_decisions());
    assert!(dir.join(FILE).is_file(), "control: untampered, the file is put in place");
    assert_eq!(named(&dir, "photos-index-pre332-").len(), 1, "one backup copy only");
    assert_eq!(named(&dir, ".check-failed-").len(), 2, "the failed texts stay");
}

/// A crash at every step, one after another, each run getting one step further: after each, the
/// index is still the source (setting unset, marks the same); the clean run then ends with one
/// file holding every line, one backup copy, no tmp; a further run is a no-op.
#[tokio::test]
async fn decisions_s5b_crash_at_every_step_is_retried_cleanly() {
    let l = library("s5b-crash", true).await;
    let (dir, marks0) = (meta(&l.ph), marks(&l.ph));
    let steps = [Step::Vacuumed, Step::BackupCopied, Step::BackedUp, Step::Settled, Step::TmpWritten, Step::Checked, Step::Renamed];
    for s in steps {
        hook(move |at, _| at == s);
        let r = l.ph.move_decisions();
        clear();
        assert!(matches!(&r, Moved::Refused(w) if w.contains(&format!("{s:?}"))), "{s:?}: {r:?}");
        assert_eq!(setting(&l.ph, "decisions_moved"), None, "{s:?}");
        assert_eq!(marks(&l.ph), marks0, "{s:?}");
        assert!(named(&dir, "photos-index-pre332-").iter().filter(|n| !n.ends_with(".tmp")).count() <= 1, "{s:?}: {:?}", listing(&dir));
        assert_eq!(dir.join(FILE).exists(), s == Step::Renamed, "{s:?}");
    }
    let rep = done(l.ph.move_decisions());
    assert!(rep.ok(), "{}", rep.text());
    assert_eq!(named(&dir, "photos-index-pre332-"), vec![setting(&l.ph, "decisions_backup").unwrap()], "one checked copy, named");
    assert!(named(&dir, ".tmp").is_empty() && named(&dir, ".check-failed-").is_empty(), "{:?}", listing(&dir));
    let text = std::fs::read(dir.join(FILE)).unwrap();
    let head: serde_json::Value = serde_json::from_slice(text.split(|b| *b == b'\n').next().unwrap()).unwrap();
    assert_eq!(head["file"].as_str(), setting(&l.ph, "decisions_moved").as_deref(), "the setting names this file");
    let in_file: BTreeSet<String> =
        text.split(|b| *b == b'\n').skip(1).map(|r| serde_json::from_slice::<serde_json::Value>(r).unwrap()["id"].as_str().unwrap().to_string()).collect();
    let in_ix: BTreeSet<String> = l.ph.with_db(|ix| {
        let mut st = ix.conn().prepare("SELECT id FROM decision_line").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    });
    assert!(!in_ix.is_empty());
    assert_eq!(in_file, in_ix, "every line in the index is in the file");
    assert_eq!(marks(&l.ph), marks0);
    // A second run: a no-op (same folder, same file bytes, no line written).
    let (before, lines0) = (listing(&dir), lines(&l.ph));
    let r = l.ph.move_decisions();
    assert!(matches!(r, Moved::Already), "{r:?}");
    assert_eq!(listing(&dir), before);
    assert_eq!(std::fs::read(dir.join(FILE)).unwrap(), text);
    assert_eq!(lines(&l.ph), lines0);
}

/// A decision file already there (setting unset) holding a line this index lacks: kept as it was,
/// the new text goes to `check-failed-*`. Control: a file holding only the index's own lines (a
/// crash after the rename) is replaced.
#[tokio::test]
async fn decisions_s5b_file_with_foreign_lines_is_kept() {
    let l = library("s5b-foreign", true).await;
    let dir = meta(&l.ph);
    let line: String = l.ph.with_db(|ix| ix.conn().query_row("SELECT line FROM decision_line LIMIT 1", [], |r| r.get(0))).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&line).unwrap();
    v["id"] = serde_json::Value::from("f".repeat(32));
    let theirs = format!("{{\"format\":1}}\n{v}");
    std::fs::write(dir.join(FILE), &theirs).unwrap();
    let r = l.ph.move_decisions();
    assert!(matches!(&r, Moved::CheckFailed(rep, _) if rep.problems.iter().any(|p| p.contains("there already"))), "{r:?}");
    assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), theirs, "their file is kept byte for byte");
    assert_eq!(setting(&l.ph, "decisions_moved"), None);
    std::fs::write(dir.join(FILE), format!("{{\"format\":1}}\n{line}")).unwrap();
    done(l.ph.move_decisions());
    assert!(setting(&l.ph, "decisions_moved").is_some(), "control: our own lines only are replaced");
}
