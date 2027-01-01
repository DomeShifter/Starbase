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
    let from = opened.restored.unwrap().0;
    assert!(from == local_copies(&index)[0] || from == meta.join(META_COPY), "the same copy, twice: {}", from.display());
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
    let lost = "Some choices made in Photos after that may be lost";
    let says = |age, when: &str| assert_eq!(note(age, false), format!("Repaired from the copy made {when}. {lost}"));
    assert_eq!(note(h(5), true), format!("Repaired from the copy made 5 hours ago, catching up on recent pictures. {lost}"));
    says(Duration::from_secs(20), "1 minute ago");
    says(Duration::from_secs(25 * 60), "25 minutes ago");
    says(h(1), "60 minutes ago");
    says(h(5), "5 hours ago");
    says(h(50), "2 days ago");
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
    let n: i64 = ix.conn().query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'lookalike_dismissed'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1, "the newer table is added");
    let name: String = ix.conn().query_row("SELECT name FROM people WHERE id = 7", [], |r| r.get(0)).unwrap();
    assert_eq!(name, "Mae", "People's names kept across the upgrade");
    let _ = fs::remove_dir_all(&d);
}

/// Card 196 bench (not run in CI): copy and repair times for an index the size of an 18,413-picture
/// library with faces, AI tags and fingerprints done. Run with
/// `cargo test -p <server> --release index_copy_bench -- --ignored --nocapture`.
#[test]
#[ignore]
fn index_copy_bench_18k() {
    use std::time::Instant;
    let n: i64 = std::env::var("SB_BENCH_N").ok().and_then(|s| s.parse().ok()).unwrap_or(18_413);
    let d = dir("bench");
    let (index, meta) = (d.join("index.sqlite"), d.join("meta"));
    let ix = filled(&index);
    let emb = vec![7u8; 512 * 4];
    {
        let c = ix.conn();
        c.execute_batch("BEGIN").unwrap();
        for i in 0..n {
            let h = format!("{i:064x}");
            c.execute(
                "INSERT INTO photos(path, folder, name, size, mtime_ns, media, hash, state, width, height, taken, make, model, lat, lon, indexed_at)
                 VALUES (?1, 'ann/Trip/2020/05', ?2, 5000, 1, 'image', ?3, 2, 4000, 3000, '2020-05-01T10:00:00', 'Make', 'Model', 51.5, -0.1, 1)",
                rusqlite::params![format!("ann/Trip/2020/05/p{i}.jpg"), format!("p{i}.jpg"), h],
            )
            .unwrap();
            c.execute(
                "INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb, person) VALUES (?1, 'm', 0, 0, 1, 1, 0.9, 80, ?2, 7)",
                rusqlite::params![h, emb],
            )
            .unwrap();
            c.execute("INSERT INTO faces_done(thumb, model) VALUES (?1, 'm')", [&h]).unwrap();
            c.execute("INSERT INTO ai_fingerprints(thumb, model, emb) VALUES (?1, 'm', ?2)", rusqlite::params![h, emb]).unwrap();
            for w in ["beach", "sky", "tree", "dog", "car"] {
                c.execute("INSERT INTO ai_tags(thumb, word, score, model) VALUES (?1, ?2, 0.5, 'm')", rusqlite::params![h, w]).unwrap();
            }
        }
        c.execute_batch("COMMIT").unwrap();
    }
    let size = fs::metadata(&index).unwrap().len() + fs::metadata(index.with_extension("sqlite-wal")).map(|m| m.len()).unwrap_or(0);
    let tmp = tmp_of(&local_copies(&index)[0]);
    let t = Instant::now();
    ix.vacuum_into(&tmp).unwrap();
    let lock_ms = t.elapsed().as_millis();
    let (copy_bytes, _) = keep(&tmp, &index, Some(&meta)).unwrap();
    let copy_ms = t.elapsed().as_millis();
    copy_now(&ix, &index, Some(&meta)); // a second night, so both local copies exist
    drop(ix);
    let disk: u64 = copies(&index, Some(&meta)).iter().filter_map(|p| fs::metadata(p).ok()).map(|m| m.len()).sum();
    damage(&index);
    let t = Instant::now();
    let (ix, opened) = Index::open_or_rebuild(&index, &copies(&index, Some(&meta))).unwrap();
    let repair_ms = t.elapsed().as_millis();
    assert!(opened.restored.is_some());
    let got: i64 = ix.conn().query_row("SELECT COUNT(*) FROM photos", [], |r| r.get(0)).unwrap();
    assert_eq!(got, n);
    println!(
        "BENCH196 pictures={n} index_mb={:.1} copy_mb={:.1} lock_ms={lock_ms} copy_total_ms={copy_ms} copies_disk_mb={:.1} repair_ms={repair_ms}",
        size as f64 / 1e6,
        copy_bytes as f64 / 1e6,
        disk as f64 / 1e6
    );
    let _ = fs::remove_dir_all(&d);
}
