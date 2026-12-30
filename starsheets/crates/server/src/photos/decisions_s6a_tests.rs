//! Card 332 slice S6a-1 (musts from the S5b data review): with a checked pre-332 copy already in
//! the settings folder the move asks that folder only for the decision file's room (not twice the
//! index); free space that can't be told refuses with nothing written; at most the newest three
//! `check-failed-*` texts are kept; T25 the pre-332 copy survives the nightly copies' rotation and
//! `prune_broken`; Undo of a merge made before card 332 still writes its face and name lines.
use super::decisions_move_tests::{Ph, library, listing};
use super::people_merge_tests::{name, post, setup};
use super::*;
use crate::photos::decisions::{Line, heads};
use crate::photos::decisions_move::{FILE, FREE_IN, HOOK, Moved, Step, settle_all};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn setting(ph: &Ph, k: &str) -> Option<String> {
    ph.with_db(|ix| ix.conn().query_row("SELECT v FROM settings WHERE k = ?1", [k], |r| r.get(0)).ok())
}

fn named(dir: &Path, part: &str) -> Vec<String> {
    listing(dir).into_iter().map(|(n, _)| n).filter(|n| n.contains(part)).collect()
}

/// The settings folder's files and sizes, without the local cache folder inside it in tests
/// (its entry size moves as the move's own scratch copy there comes and goes).
fn files(meta: &Path) -> Vec<(String, u64)> {
    listing(meta).into_iter().filter(|(n, _)| n != "photos-cache").collect()
}

fn lines(ph: &Ph) -> i64 {
    ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM decision_line", [], |r| r.get(0))).unwrap()
}

/// The settings folder reports `meta`, every other folder plenty.
fn free_in(meta: &Path, meta_free: Option<u64>) {
    let meta = meta.to_path_buf();
    FREE_IN.with(|h| *h.borrow_mut() = Some(Box::new(move |d: &Path| if d == meta { meta_free } else { Some(u64::MAX) })));
}

fn crash_at(s: Step) {
    HOOK.with(|h| *h.borrow_mut() = Some(Box::new(move |at, _| at == s)));
}

fn clear() {
    HOOK.with(|h| *h.borrow_mut() = None);
    FREE_IN.with(|h| *h.borrow_mut() = None);
}

/// A first run stopped after the backup (crash at `Settled`): the checked copy is there and named.
fn backed_up(ph: &Ph) -> String {
    crash_at(Step::Settled);
    let r = ph.move_decisions();
    clear();
    assert!(matches!(&r, Moved::Refused(w) if w.contains("Settled")), "{r:?}");
    let b = setting(ph, "decisions_backup").expect("the copy is named");
    assert!(ph.meta.join(&b).is_file());
    b
}

/// Must (b): a checked pre-332 copy is there, the settings folder has less than twice the index
/// but room for the file: the move finishes. Control: with room for less than the file, refused
/// with nothing written in the folder.
#[tokio::test]
async fn decisions_s6a_room_with_a_backup_asks_only_the_file_size() {
    let l = library("s6a-room", true).await;
    backed_up(&l.ph);
    let meta = l.ph.meta.clone();
    let index = std::fs::metadata(l.ph.cache.join("index.sqlite")).unwrap().len();
    let before = files(&meta);
    free_in(&meta, Some(10));
    let r = l.ph.move_decisions();
    clear();
    assert!(matches!(&r, Moved::Refused(w) if w.contains("bytes free")), "control: no room for the file: {r:?}");
    assert_eq!(files(&meta), before, "nothing written in the settings folder");
    assert_eq!(setting(&l.ph, "decisions_moved"), None);
    free_in(&meta, Some(index));
    let r = l.ph.move_decisions();
    clear();
    let Moved::Done(rep) = r else { panic!("one index of room is plenty for the file: {r:?}") };
    assert!(rep.ok(), "{}", rep.text());
    assert!(meta.join(FILE).is_file());
    assert!(std::fs::metadata(meta.join(FILE)).unwrap().len() < index, "the file is smaller than the room given");
    assert_eq!(named(&meta, "photos-index-pre332-").len(), 1, "still one backup copy");
}

/// Free space in the settings folder that can't be told: refused with a plain reason, nothing
/// written there, the setting unset; with and without a backup copy already there. Control: told
/// again, the move finishes.
#[tokio::test]
async fn decisions_s6a_free_space_unknown_refuses() {
    let l = library("s6a-unknown", true).await;
    let meta = l.ph.meta.clone();
    for with_backup in [false, true] {
        if with_backup {
            backed_up(&l.ph);
        }
        let (before, lines0) = (files(&meta), lines(&l.ph));
        free_in(&meta, None);
        let r = l.ph.move_decisions();
        clear();
        assert!(matches!(&r, Moved::Refused(w) if w.contains("can't tell how much free space")), "backup {with_backup}: {r:?}");
        assert_eq!(files(&meta), before, "backup {with_backup}: nothing written in the settings folder");
        if !with_backup {
            assert_eq!(lines(&l.ph), lines0, "refused before any line");
        }
        assert_eq!(setting(&l.ph, "decisions_moved"), None);
    }
    free_in(&meta, Some(u64::MAX));
    let r = l.ph.move_decisions();
    clear();
    assert!(matches!(&r, Moved::Done(rep) if rep.ok()), "control: {r:?}");
}

/// A failed check keeps its text, and at most the newest three `check-failed-*` texts stay (the
/// older ones go); other files in the folder are left alone.
#[tokio::test]
async fn decisions_s6a_check_failed_keeps_the_newest_three() {
    let l = library("s6a-cap", true).await;
    let meta = l.ph.meta.clone();
    let old: Vec<String> = (1..=4).map(|i| format!("{FILE}.check-failed-2000010{i}T000000000Z")).collect();
    for n in &old {
        std::fs::write(meta.join(n), b"old text").unwrap();
    }
    std::fs::write(meta.join("other.check-failed-20000101T000000000Z"), b"not ours").unwrap();
    HOOK.with(|h| {
        *h.borrow_mut() = Some(Box::new(|s, p| {
            if s == Step::TmpWritten {
                let mut b = std::fs::read(p).unwrap();
                b.extend_from_slice(b"\n");
                std::fs::write(p, b).unwrap();
            }
            false
        }))
    });
    let r = l.ph.move_decisions();
    clear();
    let Moved::CheckFailed(_, kept) = r else { panic!("{r:?}") };
    let kept = kept.file_name().unwrap().to_string_lossy().into_owned();
    let mut want = vec![kept, old[3].clone(), old[2].clone()];
    want.sort();
    let mut got: Vec<String> = named(&meta, &format!("{FILE}.check-failed-"));
    got.sort();
    assert_eq!(got, want, "the new text and the two newest older ones");
    assert!(meta.join("other.check-failed-20000101T000000000Z").is_file(), "another file is left alone");
}

/// T25: the pre-332 copy survives three nightly copies (rotation, and the settings-folder copy)
/// and `prune_broken`, byte for byte and still passing its check, and stays named.
#[tokio::test]
async fn decisions_s6a_t25_backup_survives_rotation_and_prune_broken() {
    let l = library("s6a-t25", true).await;
    let r = l.ph.move_decisions();
    assert!(matches!(&r, Moved::Done(rep) if rep.ok()), "{r:?}");
    let name = setting(&l.ph, "decisions_backup").unwrap();
    let path: PathBuf = l.ph.meta.join(&name);
    let bytes = std::fs::read(&path).unwrap();
    for _ in 0..3 {
        l.ph.copy_index().unwrap();
    }
    let index = l.ph.cache.join("index.sqlite");
    for t in [5, 40, 300, 2] {
        std::fs::write(l.ph.cache.join(format!("index.sqlite.broken-{t}")), b"x").unwrap();
    }
    super::index_copy::prune_broken(&index);
    assert_eq!(named(&l.ph.cache, "index.sqlite.broken-").len(), 2, "control: the prune ran");
    assert!(super::index_copy::local_copies(&index).iter().all(|p| p.is_file()), "control: the copies rotated");
    assert!(l.ph.meta.join(super::index_copy::META_COPY).is_file(), "control: the settings-folder copy was made");
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "the pre-332 copy is untouched");
    assert!(super::index_copy::check(&path));
    assert_eq!(setting(&l.ph, "decisions_backup"), Some(name));
}

fn hd(ph: &Ph) -> HashMap<String, Line> {
    let all: Vec<Line> = ph.with_db(|ix| {
        let mut st = ix.conn().prepare("SELECT line FROM decision_line").unwrap();
        st.query_map([], |r| r.get::<_, String>(0)).unwrap().map(|s| serde_json::from_str(&s.unwrap()).unwrap()).collect()
    });
    heads(&all)
}

fn value(h: &HashMap<String, Line>, k: &str) -> Value {
    h.get(k).map_or(Value::Null, |l| l.v.clone())
}

fn sid(ph: &Ph, key: &str) -> String {
    let p: i64 = key[1..].parse().unwrap();
    ph.with_db(|ix| ix.conn().query_row("SELECT sid FROM person_sid WHERE person = ?1", [p], |r| r.get::<_, String>(0))).unwrap()
}

/// `settle_all` as the move runs it; the number of lines it wrote.
fn settle(ph: &Ph) -> i64 {
    let n = lines(ph);
    ph.with_db(|ix| {
        let tx = ix.conn().unchecked_transaction().unwrap();
        settle_all(&tx).unwrap();
        tx.commit().unwrap();
    });
    lines(ph) - n
}

/// Must (c): a merge made before card 332 (no line, no `mid` in its record) whose lines the move
/// wrote from the merged result: its Undo writes the face and name lines of what it puts back, so
/// the lines agree with the tables after it (a further settle writes nothing).
#[tokio::test]
async fn decisions_s6a_undo_of_a_pre332_merge_writes_face_and_name_lines() {
    let (app, ph, ids) = setup("s6a-undo").await;
    let sam = name(&app, "ada", &format!("g{}", ids.y1), "Sam").await;
    name(&app, "bob", &sam, "Samuel").await;
    let xan = name(&app, "ada", &format!("g{}", ids.x1), "Xan").await;
    let r = post(&app, "/api/photos/people/merge", "ada", json!({"ids": [sam], "into": xan})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let m = r.json["merge"].as_i64().unwrap();
    ph.with_db(|ix| ix.conn().execute_batch("DELETE FROM decision_line; UPDATE merges SET kept = json_remove(kept, '$.mid');").unwrap());
    assert!(settle(&ph) > 0, "the move writes the merged result's lines");
    let (ss, sx) = (sid(&ph, &sam), sid(&ph, &xan));
    let h = hd(&ph);
    assert_eq!(value(&h, &format!("name:bob:{sx}")), json!("Samuel"), "control: the merged result is in the lines");
    assert_eq!(value(&h, &format!("name:ada:{ss}")), Value::Null);
    assert!(!h.keys().any(|k| k.starts_with("merge:")), "a pre-332 merge has no line");
    let u = post(&app, &format!("/api/photos/people/merges/{m}/undo"), "ada", json!({})).await;
    assert_eq!(u.status, 200, "{}", u.json);
    let h = hd(&ph);
    assert_eq!(value(&h, &format!("name:ada:{ss}")), json!("Sam"));
    assert_eq!(value(&h, &format!("name:bob:{ss}")), json!("Samuel"));
    assert_eq!(value(&h, &format!("name:bob:{sx}")), Value::Null);
    assert_eq!(settle(&ph), 0, "every face and name line agrees with the tables after the Undo");
}

/// Data review #1116: an empty or cut-short `photos-index-pre332-*.sqlite` in the settings folder
/// (also named in the setting) is not a backup: the move asks for twice the index there (refused
/// with less), then makes a fresh copy and names it. Control: the empty file passes
/// `index_copy::check`, so only the whole-index test keeps it out.
#[tokio::test]
async fn decisions_s6a_empty_or_cut_backup_makes_a_fresh_one() {
    for cut in [false, true] {
        let l = library(if cut { "s6a-stray-cut" } else { "s6a-stray-empty" }, true).await;
        let meta = l.ph.meta.clone();
        let stray = "photos-index-pre332-20000101T000000000Z.sqlite";
        let p = meta.join(stray);
        if cut {
            l.ph.with_db(|ix| ix.vacuum_into(&p)).unwrap();
            let len = std::fs::metadata(&p).unwrap().len();
            std::fs::OpenOptions::new().write(true).open(&p).unwrap().set_len(len / 2).unwrap();
        } else {
            std::fs::write(&p, b"").unwrap();
            assert!(super::index_copy::check(&p), "control: an empty file passes the old check");
        }
        l.ph.with_db(|ix| {
            ix.conn()
                .execute("INSERT INTO settings(k, v) VALUES('decisions_backup', ?1) ON CONFLICT(k) DO UPDATE SET v = excluded.v", [stray])
                .unwrap()
        });
        let index = std::fs::metadata(l.ph.cache.join("index.sqlite")).unwrap().len();
        free_in(&meta, Some(index));
        let r = l.ph.move_decisions();
        clear();
        assert!(matches!(&r, Moved::Refused(w) if w.contains("bytes free") && w.contains("twice the index")), "cut {cut}: the full 2x check: {r:?}");
        assert_eq!(setting(&l.ph, "decisions_moved"), None);
        free_in(&meta, Some(u64::MAX));
        let r = l.ph.move_decisions();
        clear();
        assert!(matches!(&r, Moved::Done(rep) if rep.ok()), "cut {cut}: {r:?}");
        let b = setting(&l.ph, "decisions_backup").expect("a copy is named");
        assert_ne!(b, stray, "cut {cut}: a fresh copy, not the stray file");
        assert!(super::index_copy::check(&meta.join(&b)));
        assert_eq!(named(&meta, "photos-index-pre332-").len(), 2, "cut {cut}: the stray file is left, a new copy added");
    }
}

/// Card 692: a new, empty data folder has nothing to move, and its log says nothing. Controls: with
/// a picture in the list, or when the folder can't be looked into, it is still said.
#[test]
fn a_new_data_folder_says_nothing_about_decisions() {
    use crate::photos::decisions_sync::{SyncState, Synced};
    use crate::photos::{Config, Photos, decode};
    let s = crate::store::Store { root: super::tmp("s6a-new"), keep: 3, spaces: true };
    let cfg =
        Config { workers: 1, child_memory: decode::CHILD_MEMORY, rescan: None, cache: Some(s.root.join("cache")), cache_cap: 1 << 30, watch: false };
    let ph = Photos::start(&s, cfg).unwrap();
    assert!(!ph.meta.join("index.json").exists(), "control: a new folder");
    let mut st = SyncState::default();
    for round in ["the first", "a minute later"] {
        let r = ph.decisions_sync(&mut st);
        let line = if let Synced::Moved(m) = &r { m.line() } else { None };
        assert_eq!((line, r.say()), (None, String::new()), "{round}");
    }
    assert_eq!(setting(&ph, "decisions_moved"), None, "the next start tries again");
    // The folder's place is taken by a file: that is a fault, also with an empty list.
    let _ = std::fs::remove_dir_all(&ph.meta);
    std::fs::write(&ph.meta, b"x").unwrap();
    let r = ph.move_decisions();
    assert!(r.line().is_some_and(|l| l.contains("isn't readable")), "{r:?}");
    // The folder is gone, and Photos knows pictures: the files are out of reach.
    std::fs::remove_file(&ph.meta).unwrap();
    ph.with_db(|ix| {
        ix.conn().execute("INSERT INTO photos(path, folder, name, size, mtime_ns, media) VALUES('a/b.jpg', 'a', 'b.jpg', 1, 1, 'image')", []).unwrap()
    });
    let r = ph.move_decisions();
    assert!(r.line().is_some_and(|l| l.contains("isn't readable")), "{r:?}");
}
