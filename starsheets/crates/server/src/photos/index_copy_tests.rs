//! Tests for index_copy.rs (card 196): a damaged index is repaired from the newest good copy and
//! keeps what only the index knows (People's names, enabled folders, removed AI tags).

use super::*;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-index-copy-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn damage(p: &Path) {
    fs::write(p, b"this is not a database, just some bytes that are long enough to look like a header..........").unwrap();
}

/// An index with a named person, an enabled folder and a removed AI tag.
fn filled(index: &Path) -> Index {
    let ix = Index::open(index).unwrap();
    ix.enable("ann/Trip", "ann").unwrap();
    ix.conn().execute("INSERT INTO people(id, name, created) VALUES (7, 'Mae', 1)", []).unwrap();
    ix.conn().execute("INSERT INTO ai_tags_removed(thumb, word) VALUES ('h1', 'beach')", []).unwrap();
    ix
}

fn copy_now(ix: &Index, index: &Path, meta: Option<&Path>) -> u64 {
    let tmp = tmp_of(&local_copies(index)[0]);
    ix.vacuum_into(&tmp).unwrap();
    keep(&tmp, index, meta).unwrap().0
}

#[test]
fn a_damaged_index_is_repaired_from_the_newest_copy() {
    let d = dir("repair");
    let (index, meta) = (d.join("index.sqlite"), d.join("meta"));
    let ix = filled(&index);
    assert!(copy_now(&ix, &index, Some(&meta)) > 0);
    assert!(meta.join(META_COPY).is_file(), "a copy goes to the settings folder");
    assert!(!tmp_of(&local_copies(&index)[0]).exists(), "no temporary file left");
    // Changed after the copy: lost on repair (the copy is from before).
    ix.enable("ann/Later", "ann").unwrap();
    drop(ix);
    damage(&index);
    let (ix, opened) = Index::open_or_rebuild(&index, &copies(&index, Some(&meta))).unwrap();
    assert_eq!(opened.restored.map(|r| r.0), Some(local_copies(&index)[0].clone()));
    assert!(opened.aside.is_some_and(|a| a.is_file()));
    assert_eq!(ix.enabled().unwrap(), ["ann/Trip"], "enabled folders kept");
    let name: String = ix.conn().query_row("SELECT name FROM people WHERE id = 7", [], |r| r.get(0)).unwrap();
    assert_eq!(name, "Mae", "People's names kept");
    let removed: i64 = ix.conn().query_row("SELECT COUNT(*) FROM ai_tags_removed WHERE word = 'beach'", [], |r| r.get(0)).unwrap();
    assert_eq!(removed, 1, "removed AI tags stay removed");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn copies_rotate_and_a_bad_newest_falls_back_to_the_older() {
    let d = dir("rotate");
    let index = d.join("index.sqlite");
    let ix = filled(&index);
    copy_now(&ix, &index, None);
    ix.enable("ann/Second", "ann").unwrap();
    copy_now(&ix, &index, None);
    let [one, two] = local_copies(&index);
    assert!(one.is_file() && two.is_file(), "two nights kept");
    drop(ix);
    damage(&index);
    damage(&one);
    let (ix, opened) = Index::open_or_rebuild(&index, &copies(&index, None)).unwrap();
    assert_eq!(opened.restored.map(|r| r.0), Some(two), "the older copy is used");
    assert_eq!(ix.enabled().unwrap(), ["ann/Trip"]);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn with_no_good_copy_a_new_index_is_started() {
    let d = dir("none");
    let (index, meta) = (d.join("index.sqlite"), d.join("meta"));
    drop(filled(&index));
    for c in copies(&index, Some(&meta)) {
        fs::create_dir_all(c.parent().unwrap()).unwrap();
        damage(&c);
    }
    // A temporary copy left by a crash is never used, even when it is good.
    fs::copy(&index, tmp_of(&local_copies(&index)[0])).unwrap();
    damage(&index);
    let (ix, opened) = Index::open_or_rebuild(&index, &copies(&index, Some(&meta))).unwrap();
    assert!(opened.restored.is_none() && opened.aside.is_some());
    assert!(ix.enabled().unwrap().is_empty(), "today's behaviour: a new index");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_copy_that_fails_its_check_never_replaces_a_good_one() {
    let d = dir("check");
    let index = d.join("index.sqlite");
    let ix = filled(&index);
    copy_now(&ix, &index, None);
    let tmp = tmp_of(&local_copies(&index)[0]);
    damage(&tmp);
    assert!(keep(&tmp, &index, None).is_err());
    assert!(!tmp.exists() && check(&local_copies(&index)[0]) && !local_copies(&index)[1].exists());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn only_the_newest_two_broken_files_are_kept() {
    let d = dir("prune");
    let index = d.join("index.sqlite");
    for t in [5, 40, 300, 2] {
        fs::write(d.join(format!("index.sqlite.broken-{t}")), b"x").unwrap();
    }
    prune_broken(&index);
    let mut left: Vec<String> = fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    left.sort();
    assert_eq!(left, ["index.sqlite.broken-300", "index.sqlite.broken-40"]);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn the_note_says_how_old_the_copy_was() {
    let h = |n: u64| Duration::from_secs(n * 3600);
    assert_eq!(note(h(5), true), "Repaired from last night's copy, catching up on recent pictures");
    assert_eq!(note(h(5), false), "Repaired from last night's copy");
    assert_eq!(note(h(50), false), "Repaired from a copy from 2 days ago");
}

#[test]
fn a_copy_from_an_older_server_is_upgraded_on_repair() {
    let d = dir("older");
    let index = d.join("index.sqlite");
    let ix = filled(&index);
    copy_now(&ix, &index, None);
    drop(ix);
    // Make the kept copy look like one an older server (schema 11) wrote.
    let good = local_copies(&index)[0].clone();
    {
        let c = rusqlite::Connection::open(&good).unwrap();
        c.execute_batch("DROP TABLE lookalike_dismissed; PRAGMA user_version = 11;").unwrap();
    }
    damage(&index);
    let (ix, opened) = Index::open_or_rebuild(&index, &copies(&index, None)).unwrap();
    assert_eq!(opened.restored.map(|r| r.0), Some(good));
    let v: i32 = ix.conn().query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(v, super::super::index::SCHEMA, "the restored copy is stepped up to today's schema");
    let n: i64 = ix
        .conn()
        .query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'lookalike_dismissed'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 1, "the newer table is added");
    let name: String = ix.conn().query_row("SELECT name FROM people WHERE id = 7", [], |r| r.get(0)).unwrap();
    assert_eq!(name, "Mae", "People's names kept across the upgrade");
    let _ = fs::remove_dir_all(&d);
}
