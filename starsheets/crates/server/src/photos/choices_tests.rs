//! Card 702, part 5: what was deleted or switched after a copy of the list was made. The copy comes
//! back (a restore, another cache folder, a stop half-way), what was taken away does not.

use super::decisions_move_tests::{Lib, sql};
use super::http::{get, send};
use super::index_start_tests::{Ph, as_restored, config, copy_tree, enabled, first_minute, in_use, start_at, store};
use super::people_merge_tests::post;
use super::*;
use crate::Shared;
use crate::photos::index_copy::{META_COPY, local_copies};

/// The file with what was deleted and how the switches stand.
const FILE: &str = "photos-choices.json";

fn rows(ph: &Ph, q: &str) -> String {
    ph.with_db(|ix| {
        let mut st = ix.conn().prepare(q).unwrap();
        let rows: Vec<String> = st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        rows.join(", ")
    })
}

/// Every face, name and switch in the list.
fn state(ph: &Ph) -> [String; 3] {
    [
        rows(ph, "SELECT thumb || ':' || COUNT(*) FROM faces GROUP BY thumb ORDER BY 1"),
        rows(ph, "SELECT user || ':' || name FROM person_names ORDER BY 1"),
        rows(ph, "SELECT k || ':' || v FROM settings WHERE k IN ('faces', 'ai_tags', 'ai_describe', 'ai_tags_model') ORDER BY 1"),
    ]
}

/// One picture only Ada has, so her own deletion takes its faces and leaves the others'.
async fn two_people(what: &str) -> Lib {
    let l = in_use(what).await;
    std::fs::remove_file(l.app.store.root.join("bob/Mine/0.jpg")).unwrap();
    sql(&l.ph, "DELETE FROM photos WHERE path = 'bob/Mine/0.jpg';");
    l.ph.copy_index().unwrap();
    l
}

async fn delete(l: &Lib, who: &str, everyone: bool) {
    let r = post(&l.app, "/api/photos/faces/delete", who, json!({"everyone": everyone})).await;
    assert_eq!(r.status, 200, "{}", r.json);
}

fn meta(root: &Path) -> PathBuf {
    root.join(".starsheets")
}

/// The files of the settings folder that hold a list, with their bytes.
fn lists(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = std::fs::read_dir(meta(root))
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.file_name().to_string_lossy().contains("index-copy"))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap()))
        .collect();
    v.sort();
    v
}

/// Own deletion, a deletion for everyone (with names, and where nobody ever gave one) and each
/// switch: with the copy from before it, the list is as it was after it.
#[tokio::test]
async fn what_was_deleted_or_switched_since_the_copy_stays_so() {
    for case in ["own", "everyone", "everyone, no names", "People off", "AI tags off", "AI tags deleted", "other model", "describe on"] {
        let l = two_people("pch-since").await;
        if case == "everyone, no names" {
            sql(&l.ph, "DELETE FROM decision_line; DELETE FROM person_names; DELETE FROM merges; DELETE FROM settings WHERE k LIKE 'cover:%';");
            std::fs::remove_file(meta(&l.app.store.root).join("photos-decisions.jsonl")).unwrap();
            l.ph.copy_index().unwrap();
        }
        let before = state(&l.ph);
        let r = match case {
            "own" => post(&l.app, "/api/photos/faces/delete", "ada", json!({})).await,
            "People off" => post(&l.app, "/api/photos/faces", "boss", json!({"on": false})).await,
            "AI tags off" => post(&l.app, "/api/photos/tags", "boss", json!({"on": false})).await,
            "AI tags deleted" => post(&l.app, "/api/photos/tags/delete", "boss", json!({"everyone": true})).await,
            "other model" => post(&l.app, "/api/photos/tags", "boss", json!({"model": "light"})).await,
            "describe on" => post(&l.app, "/api/photos/tags", "boss", json!({"describe": true})).await,
            _ => post(&l.app, "/api/photos/faces/delete", "boss", json!({"everyone": true})).await,
        };
        assert_eq!(r.status, 200, "{case}: {}", r.json);
        let after = state(&l.ph);
        assert_ne!(before, after, "{case}: control, it did something");
        if case == "own" {
            assert!(!after[0].is_empty() && after[1].contains("bob:"), "control, Bob's are still there: {after:?}");
        }
        let data = as_restored(&l.app.store.root, "pch-since-data");
        let ph = start_at(&data, None);
        assert!(!enabled(&ph).is_empty(), "{case}: control, the copy was taken");
        assert_eq!(state(&ph), after, "{case}: from the first moment");
        first_minute(&ph);
        assert_eq!(state(&ph)[0], after[0], "{case}: and after the first minute");
        assert_eq!(state(&ph)[2], after[2], "{case}: and after the first minute");
        ph.stop();
    }
}

/// The server stopped after the copy was put in place and before anything was done to it.
#[tokio::test]
async fn a_stop_right_after_the_copy_is_in_place_brings_nothing_back() {
    let l = two_people("pch-stop").await;
    delete(&l, "boss", true).await;
    let after = state(&l.ph);
    let data = as_restored(&l.app.store.root, "pch-stop-data");
    let index = meta(&data).join("photos-cache/index.sqlite");
    std::fs::create_dir_all(index.parent().unwrap()).unwrap();
    index_start::ready(&index, &meta(&data)).unwrap().expect("control: taken");
    let ph = start_at(&data, None);
    assert_eq!(state(&ph), after);
    ph.stop();
}

/// Stopped after the file was written and before the list had it: the next start does it.
#[tokio::test]
async fn a_stop_between_the_file_and_the_list_is_caught_up() {
    let l = two_people("pch-between").await;
    let data = tmp("pch-between-data");
    copy_tree(&l.app.store.root, &data);
    delete(&l, "ada", false).await;
    let after = state(&l.ph);
    std::fs::copy(meta(&l.app.store.root).join(FILE), meta(&data).join(FILE)).unwrap();
    let ph = start_at(&data, None);
    assert_eq!(state(&ph), after);
    assert!(ph.repair_note().is_none(), "control: its own list, no copy");
    ph.stop();
}

/// People was switched on again after a deletion and faces were found and named again, by the same
/// people or by a new account with the old name. An older deletion never takes those.
#[tokio::test]
async fn faces_found_again_after_a_deletion_are_never_taken_by_it() {
    for (who, everyone) in [("boss", true), ("ada", false)] {
        let l = two_people("pch-again").await;
        let again = "CREATE TEMP TABLE f AS SELECT * FROM faces; CREATE TEMP TABLE n AS SELECT * FROM person_names; CREATE TEMP TABLE p AS SELECT * FROM people;";
        sql(&l.ph, again);
        delete(&l, who, everyone).await;
        let file = meta(&l.app.store.root).join(FILE);
        let old = std::fs::read(&file).expect("the deletion is in the file");
        assert_eq!(post(&l.app, "/api/photos/faces", "boss", json!({"on": true})).await.status, 200);
        sql(
            &l.ph,
            "INSERT OR REPLACE INTO people SELECT * FROM p; INSERT OR REPLACE INTO faces SELECT * FROM f; INSERT OR REPLACE INTO person_names SELECT * FROM n;",
        );
        l.ph.copy_index().unwrap();
        let now = state(&l.ph);
        assert!(now[1].contains("ada:"), "control: {now:?}");
        // With the file as it is now, and with an older one somebody put back by hand.
        for older in [false, true] {
            let mut data = as_restored(&l.app.store.root, "pch-again-data");
            if older {
                std::fs::write(meta(&data).join(FILE), &old).unwrap();
            }
            for _ in 0..2 {
                let ph = start_at(&data, None);
                assert_eq!(state(&ph)[..2], now[..2], "{who}, older file {older}");
                ph.stop();
                // The process ended: its list is let go.
                let next = tmp("pch-again-next");
                copy_tree(&data, &next);
                data = next;
            }
        }
    }
}

/// Doing a deletion again to a copy adds no line to the choices' own file: such a line would be
/// newer than the names given since, and take them.
#[tokio::test]
async fn doing_it_again_says_nothing_new_in_the_decisions() {
    for (who, everyone) in [("boss", true), ("ada", false)] {
        let l = two_people("pch-lines").await;
        delete(&l, who, everyone).await;
        first_minute(&l.ph);
        let data = as_restored(&l.app.store.root, "pch-lines-data");
        let lines = || std::fs::read_to_string(meta(&data).join("photos-decisions.jsonl")).unwrap();
        let before = lines();
        let ph = start_at(&data, None);
        first_minute(&ph);
        assert_eq!(lines(), before, "{who}");
        ph.stop();
    }
}

/// The file can't be written: refused in plain words, and nothing is half done.
#[tokio::test]
async fn a_deletion_or_switch_that_cannot_be_kept_is_refused() {
    // Something in the way of the file itself, and only of writing it (it reads as before).
    for unreadable in [true, false] {
        refused(unreadable).await;
    }
}

async fn refused(unreadable: bool) {
    let l = two_people("pch-full").await;
    let file = meta(&l.app.store.root).join(FILE);
    let blocked = if unreadable {
        let _ = std::fs::remove_file(&file);
        file.clone()
    } else {
        let r = post(&l.app, "/api/photos/faces", "boss", json!({"on": true})).await;
        assert_eq!(r.status, 200, "{}", r.json);
        meta(&l.app.store.root).join(format!("{FILE}.tmp"))
    };
    std::fs::create_dir_all(blocked.join("in the way")).unwrap();
    let text = std::fs::read(&file).ok();
    assert_eq!(text.is_none(), unreadable);
    let before = state(&l.ph);
    for (uri, body) in [
        ("/api/photos/faces/delete", json!({"everyone": true})),
        ("/api/photos/faces/delete", json!({})),
        ("/api/photos/faces", json!({"on": false})),
        ("/api/photos/tags/delete", json!({"everyone": true})),
        ("/api/photos/tags", json!({"on": false})),
        ("/api/photos/tags", json!({"model": "light"})),
        ("/api/photos/tags", json!({"describe": true})),
    ] {
        let r = post(&l.app, uri, "boss", body).await;
        assert_eq!(r.status, 500, "{uri}: {}", r.json);
        let said = r.json["error"].as_str().unwrap_or_default();
        assert!(said.contains("Nothing was changed"), "{uri}: {said}");
        assert!(!said.contains(FILE), "no path for the browser: {said}");
        assert_eq!(state(&l.ph), before, "{uri}");
        assert_eq!(std::fs::read(&file).ok(), text, "{uri}: the file is as it was");
    }
    // Out of the way again: the same request is done.
    std::fs::remove_dir_all(&blocked).unwrap();
    let r = post(&l.app, "/api/photos/faces/delete", "boss", json!({"everyone": true})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_ne!(state(&l.ph), before);
}

/// The file can't be read, is from a newer version or is gone, and a copy is needed: nothing is
/// changed, Photos doesn't start and the owner reads why. A healthy list in place just goes on.
#[tokio::test]
async fn without_a_readable_file_no_copy_is_taken() {
    let l = two_people("pch-unread").await;
    delete(&l, "ada", false).await;
    l.ph.copy_index().unwrap();
    for bad in [Some("{\"version\": 1, \"dele"), Some("{\"version\": 99, \"rev\": \"x\"}"), None] {
        let spoil = |root: &Path| {
            let f = meta(root).join(FILE);
            match bad {
                Some(text) => std::fs::write(f, text).unwrap(),
                None => std::fs::remove_file(f).unwrap(),
            }
        };
        // No list, one that stayed behind, and a damaged one: each needs the copy.
        for live in ["none", "behind", "damaged"] {
            let data = as_restored(&l.app.store.root, "pch-unread-data");
            let cache = tmp("pch-unread-cache");
            let index = cache.join("index.sqlite");
            match live {
                "none" => {}
                "behind" => {
                    let ix = Index::open(&index).unwrap();
                    ix.enable("ada/Old", "ada").unwrap();
                    ix.conn().execute("INSERT OR REPLACE INTO settings(k, v) VALUES('list_used', '5')", []).unwrap();
                }
                _ => std::fs::write(&index, [5u8; 3000]).unwrap(),
            }
            spoil(&data);
            let (was, was_live) = (lists(&data), std::fs::read(&index).ok());
            let app: Shared = Arc::new(crate::App::for_test(Store { root: data.clone(), keep: 3, spaces: true }).build());
            let e = super::Photos::start(&store(&data), config(Some(cache.clone()))).err().unwrap_or_else(|| panic!("{bad:?}, {live}: started"));
            assert!(e.contains(FILE) && e.contains("Nothing was changed"), "{bad:?}, {live}: {e}");
            assert!(lists(&data) == was, "{bad:?}, {live}: the copies are as they were");
            assert!(std::fs::read(&index).ok() == was_live, "{bad:?}, {live}: the list is as it was");
            let said = get(&app, "/api/photos/status", Some("boss"), &[]).await;
            assert!(said.json.to_string().contains(FILE), "{bad:?}, {live}: the owner is told: {}", said.json);
        }
        let data = tmp("pch-unread-healthy");
        copy_tree(&l.app.store.root, &data);
        spoil(&data);
        let ph = start_at(&data, None);
        assert_eq!(state(&ph), state(&l.ph), "{bad:?}: a healthy list goes on");
        let now = std::fs::read_to_string(meta(&data).join(FILE)).unwrap_or_default();
        // The whole text: the ids in the file are random and may hold any two digits.
        match bad {
            Some(newer) if newer.contains("99") => assert_eq!(now, newer, "a newer version's file is never written over"),
            _ => assert!(
                serde_json::from_str::<serde_json::Value>(&now).is_ok_and(|v| v["version"] == 1),
                "{bad:?}: written again from the list: {now}"
            ),
        }
        ph.stop();
    }
}

/// What the message says happens after the files it names are moved away is what happens, at once.
#[tokio::test]
async fn moving_every_file_the_message_names_starts_with_an_empty_list() {
    let l = two_people("pch-named").await;
    delete(&l, "ada", false).await;
    l.ph.copy_index().unwrap();
    l.ph.copy_index().unwrap();
    for (file, behind) in [(true, false), (false, false), (true, true)] {
        // The old cache folder, with its list and two copies, is still in the settings folder.
        let (data, cache) = (tmp("pch-named-data"), tmp("pch-named-cache"));
        copy_tree(&l.app.store.root, &data);
        let (index, inside) = (cache.join("index.sqlite"), meta(&data).join("photos-cache/index.sqlite"));
        if behind {
            let ix = Index::open(&index).unwrap();
            ix.enable("ada/Old", "ada").unwrap();
            ix.conn().execute("INSERT OR REPLACE INTO settings(k, v) VALUES('list_used', '5')", []).unwrap();
        }
        if file {
            std::fs::write(meta(&data).join(FILE), "{\"version\": 1, \"dele").unwrap();
        } else {
            std::fs::remove_file(meta(&data).join(FILE)).unwrap();
        }
        let e = super::Photos::start(&store(&data), config(Some(cache.clone()))).err().expect("no copy is taken");
        let [one, two] = local_copies(&inside);
        let mut there = vec![inside, one, two, meta(&data).join(META_COPY)];
        there.extend(file.then(|| meta(&data).join(FILE)));
        there.extend(behind.then_some(index));
        let (_, named) = e.split_once("move all of these files").expect("it says what to do");
        let away = tmp("pch-named-away");
        for (n, p) in there.iter().enumerate() {
            assert!(p.is_file(), "control: {}", p.display());
            assert!(named.contains(&p.display().to_string()), "file {file}, behind {behind}: {} isn't named: {e}", p.display());
            std::fs::rename(p, away.join(n.to_string())).unwrap();
        }
        assert_eq!(named.contains(FILE), file, "only what is there: {named}");
        assert!(named.contains("also the list itself, or Photos may not start with an empty list"), "{named}");
        let ph = start_at(&data, Some(&cache));
        assert!(enabled(&ph).is_empty(), "file {file}, behind {behind}: empty");
        ph.stop();
    }
}

/// The file is gone and the copy to take is from before it, but another list has had it (or is from a
/// newer version, so that can't be told): the file is asked for.
#[tokio::test]
async fn a_copy_from_before_the_file_is_not_taken_when_another_list_has_had_it() {
    let l = two_people("pch-gone").await;
    for newer in [false, true] {
        let (data, cache) = (as_restored(&l.app.store.root, "pch-gone-data"), tmp("pch-gone-cache"));
        let inside = meta(&data).join("photos-cache/index.sqlite");
        older(&data, &meta(&data).join(META_COPY));
        std::fs::create_dir_all(inside.parent().unwrap()).unwrap();
        // The list in place stayed behind and never had the file.
        for (at, used) in [(&cache.join("index.sqlite"), "5"), (&inside, "1")] {
            let ix = Index::open(at).unwrap();
            ix.conn().execute("INSERT OR REPLACE INTO settings(k, v) VALUES('list_used', ?1)", [used]).unwrap();
        }
        let c = rusqlite::Connection::open(&inside).unwrap();
        if newer {
            c.pragma_update(None, "user_version", index::SCHEMA + 1).unwrap();
        } else {
            c.execute("INSERT INTO settings(k, v) VALUES('choices', '{\"rev\": \"x\", \"applied\": []}')", []).unwrap();
        }
        drop(c);
        let was = lists(&data);
        let e = super::Photos::start(&store(&data), config(Some(cache))).err().unwrap_or_else(|| panic!("newer {newer}: the copy was taken"));
        assert!(e.contains(FILE) && e.contains("Nothing was changed") && e.contains(META_COPY), "newer {newer}: {e}");
        assert!(lists(&data) == was, "newer {newer}: the copy is as it was");
    }
}

/// Makes `list` one from before the file.
fn older(root: &Path, list: &Path) {
    let _ = std::fs::remove_file(meta(root).join(FILE));
    let c = rusqlite::Connection::open(list).unwrap();
    c.execute("DELETE FROM settings WHERE k = 'choices'", []).unwrap();
    assert!(c.query_row("PRAGMA journal_mode = DELETE", [], |r| r.get::<_, String>(0)).is_ok());
}

/// From before the file too: a deletion for everyone that the list in place doesn't know (its line
/// couldn't be read once). Only a copy is brought up to date with it, also when the server stopped
/// right after the copy was put in place, or was a repair; a healthy list keeps its faces.
#[tokio::test]
async fn an_unknown_deletion_empties_a_copy_and_never_a_healthy_list() {
    let l = two_people("pch-known").await;
    first_minute(&l.ph);
    let before = state(&l.ph);
    let (healthy, damaged) = (tmp("pch-known-live"), tmp("pch-known-damaged"));
    copy_tree(&l.app.store.root, &healthy);
    copy_tree(&l.app.store.root, &damaged);
    delete(&l, "boss", true).await;
    first_minute(&l.ph);
    let said = "photos-decisions.jsonl";
    for data in [&healthy, &damaged] {
        std::fs::copy(meta(&l.app.store.root).join(said), meta(data).join(said)).unwrap();
    }
    let list = |root: &Path| meta(root).join("photos-cache/index.sqlite");

    // A copy, and a stop before anything was done to it.
    let data = as_restored(&l.app.store.root, "pch-known-copy");
    older(&data, &meta(&data).join(META_COPY));
    std::fs::create_dir_all(list(&data).parent().unwrap()).unwrap();
    index_start::ready(&list(&data), &meta(&data)).unwrap().expect("control: taken");
    let ph = start_at(&data, None);
    assert_eq!(state(&ph)[..2], ["", ""], "the copy, after a stop");
    assert_eq!(rows(&ph, "SELECT k FROM settings WHERE k = 'list_copied'"), "", "in use now: no longer a copy");
    ph.stop();

    // A damaged list repaired from a copy, and the same stop.
    let copies = index_copy::copies(&list(&damaged), Some(&meta(&damaged)));
    for c in copies.iter().filter(|c| c.is_file()) {
        older(&damaged, c);
    }
    // Its journal goes too: it would heal the file.
    let _ = std::fs::remove_file(list(&damaged).with_extension("sqlite-wal"));
    std::fs::write(list(&damaged), [5u8; 3000]).unwrap();
    let (ix, opened) = Index::open_or_rebuild(&list(&damaged), &copies).unwrap();
    assert!(opened.restored.is_some(), "control: repaired");
    drop(ix);
    let ph = start_at(&damaged, None);
    assert_eq!(state(&ph)[..2], ["", ""], "the repaired list, after a stop");
    ph.stop();

    // Its own healthy list.
    older(&healthy, &list(&healthy));
    let ph = start_at(&healthy, None);
    assert_eq!(state(&ph), before, "a healthy list keeps everything");
    ph.stop();
}

/// A server from before the file: its first start writes the file from the list. A copy from before
/// it is taken without one, and a deletion for everyone still shows in the decisions.
#[tokio::test]
async fn a_server_from_before_the_file_gets_it_at_its_first_start() {
    let l = two_people("pch-first").await;
    first_minute(&l.ph);
    // Its own healthy list.
    let data = tmp("pch-first-live");
    copy_tree(&l.app.store.root, &data);
    older(&data, &meta(&data).join("photos-cache/index.sqlite"));
    let ph = start_at(&data, None);
    let said: Value = serde_json::from_slice(&std::fs::read(meta(&data).join(FILE)).expect("written")).unwrap();
    assert_eq!((&said["switches"]["faces"], &said["deleted"]), (&json!("on"), &json!([])), "{said}");
    ph.stop();
    // A copy only; then a deletion for everyone that only the decisions know.
    let data = as_restored(&l.app.store.root, "pch-first-copy");
    older(&data, &meta(&data).join(META_COPY));
    let ph = start_at(&data, None);
    assert_eq!(state(&ph), state(&l.ph));
    assert!(meta(&data).join(FILE).is_file());
    ph.stop();
    delete(&l, "boss", true).await;
    first_minute(&l.ph);
    let data = as_restored(&l.app.store.root, "pch-first-reset");
    older(&data, &meta(&data).join(META_COPY));
    let ph = start_at(&data, None);
    assert_eq!(state(&ph)[..2], ["", ""]);
    ph.stop();
}

/// "Delete all face data…" also takes the lists that were kept aside: they hold the same faces.
#[tokio::test]
async fn a_deletion_takes_the_lists_kept_aside() {
    let l = two_people("pch-aside").await;
    let index = l.ph.cache_dir().join("index.sqlite");
    let named = |p: &Path, ext: &str| PathBuf::from(format!("{}{ext}", p.display()));
    let aside = [
        named(&index, ".moved"),
        named(&local_copies(&index)[0], ".unread"),
        named(&local_copies(&index)[1], ".unread"),
        named(&l.app.store.meta().join(META_COPY), ".unread"),
    ];
    for (who, everyone) in [("ada", false), ("boss", true)] {
        for p in &aside {
            std::fs::write(p, b"faces").unwrap();
        }
        delete(&l, who, everyone).await;
        for p in &aside {
            assert!(!p.exists(), "{who}: {}", p.display());
        }
    }
}

/// The thread that gets a large list ready breaks: the people read that, not "getting ready" for ever.
#[tokio::test]
async fn a_large_list_whose_start_breaks_is_said_so() {
    let l = in_use("pch-broke").await;
    let s = store(&as_restored(&l.app.store.root, "pch-broke-data"));
    index_start::tests::BREAKS.lock().unwrap().insert(s.meta());
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    assert!(service(&app.store).is_none());
    let t = Instant::now();
    loop {
        let r = send(&app, "GET", "/api/photos/status", Some("boss"), &[], "").await;
        assert_eq!(r.status, 503, "{}", r.json);
        let said = r.json["error"].as_str().unwrap_or_default().to_string();
        if said.contains("start Starbase again") {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(20), "still says: {said}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
