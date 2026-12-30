//! Card 586: the copy job from the inside: stopped dead at each moment, records an older or newer
//! version reads, and what others do between its steps. What bob sees is in photocopy_tests.rs.

use super::*;
use crate::sharing::{self, Item, Role, Share};
use crate::store::tests::{STAT_FAILS, next_meanwhile};

/// ann shares ann/Trip (`n` pictures) with bob, who has bob/Copies.
fn world(n: usize) -> (Store, Vec<String>) {
    let store = Store { root: crate::testapp::temp_folder("starsheets-copy"), keep: 3, spaces: true };
    for u in ["ann", "bob"] {
        crate::auth::add(&store, u, u, &format!("{u}password1")).unwrap();
    }
    for d in ["ann/Trip", "ann/Private", "bob/Copies"] {
        fs::create_dir_all(store.full(d)).unwrap();
    }
    for k in 0..n {
        fs::write(store.full(&format!("ann/Trip/p{k:03}.jpg")), format!("shared {k:03}")).unwrap();
    }
    fs::write(store.full("ann/Private/secret.jpg"), b"private").unwrap();
    share(&store, &[("bob", Role::View)]);
    let ids = (0..n).map(|k| id_of(&store, &format!("ann/Trip/p{k:03}.jpg"))).collect();
    (store, ids)
}

fn share(store: &Store, people: &[(&str, Role)]) {
    let trip = folder_id(store, "ann/Trip");
    let people = people.iter().map(|(u, r)| (u.to_string(), *r)).collect();
    sharing::set(store, Item::Folder(&trip), &Share { people, ..Default::default() }).unwrap();
}

fn id_of(store: &Store, path: &str) -> String {
    store.synced_index().unwrap().into_iter().find(|(_, p)| p == path).unwrap_or_else(|| panic!("no {path}")).0
}

fn folder_id(store: &Store, path: &str) -> String {
    store.synced_folders().unwrap().into_iter().find(|(_, p)| p == path).unwrap_or_else(|| panic!("no {path}")).0
}

/// A copy job of bob's on record, its thread not started.
pub(crate) fn planted(store: &Store, ids: &[String]) -> String {
    let extra = json!({
        "state": COPYING, "account": crate::auth::account_id(store, "bob"), "folder": "bob/Copies",
        "folder_id": folder_id(store, "bob/Copies"), "again": false, "turn": 1, "there": {}, "locked": {}, "in_photos": false,
    });
    store.new_batch("bob", "copy", ids, &Map::new(), extra).unwrap()
}

fn rec(store: &Store, id: &str) -> Value {
    store.load_batches()[id].clone()
}

/// Runs the job here to its end.
fn run(store: &Store, id: &str) -> Value {
    let mut round = Round::default();
    for _ in 0..1000 {
        if !store.copy_step(id, &mut round).unwrap() {
            return rec(store, id);
        }
    }
    panic!("never ended: {}", rec(store, id));
}

/// As at a start: under the store lock (Photos looks at the disk in the background).
fn recover(store: &Store) {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    store.recover_batches();
}

fn wait_closed(store: &Store, id: &str) -> Value {
    let t = std::time::Instant::now();
    loop {
        let r = {
            let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
            rec(store, id)
        };
        if !open(&r) {
            return r;
        }
        assert!(t.elapsed().as_secs() < 60, "still open: {r}");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn names(store: &Store, folder: &str) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(store.full(folder)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    v.sort();
    v
}

fn no_stage(store: &Store) {
    assert!(!names(store, "bob").iter().any(|n| n.starts_with(".starbase-moving")), "{:?}", names(store, "bob"));
}

/// Each picture once in bob/Copies, whole, with one id.
fn each_once(store: &Store, n: usize) {
    let expect: Vec<String> = (0..n).map(|k| format!("p{k:03}.jpg")).collect();
    assert_eq!(names(store, "bob/Copies"), expect);
    let index = {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store.load_index()
    };
    for (k, name) in expect.iter().enumerate() {
        assert_eq!(fs::read_to_string(store.full(&format!("bob/Copies/{name}"))).unwrap(), format!("shared {k:03}"));
        assert_eq!(index.values().filter(|p| **p == format!("bob/Copies/{name}")).count(), 1, "{name}");
        assert!(store.full(&format!("ann/Trip/{name}")).is_file(), "{name}: the original");
    }
    no_stage(store);
}

/// The rules of the version before this one, word for word where it matters: which records it keeps,
/// which it goes on with at a start, and that whatever isn't a move or a restore goes to the Bin.
/// What it would put in the Bin.
fn version_before_would_bin(all: &Map<String, Value>) -> Vec<String> {
    let now = now() as i64;
    let mut all = all.clone();
    all.retain(|_, r| s(r, "state") == "running" || r["ended"].as_i64().unwrap_or(0) > now - KEEP_CLOSED);
    let mut bins = Vec::new();
    for rec in all.values() {
        if s(rec, "state") != "running" {
            continue;
        }
        let next = rec["next"].as_u64().unwrap_or(0) as usize;
        if s(rec, "op") != "move" && s(rec, "op") != "restore" {
            bins.extend(ids_of(rec, "ids").into_iter().skip(next));
        }
    }
    bins
}

/// The version before this one must not take a copy that isn't over for a job for the Bin. (Real data:
/// it reads the same file after going back.)
#[test]
fn an_older_version_puts_nothing_in_the_bin_for_a_copy() {
    let (store, ids) = world(3);
    let id = planted(&store, &ids);
    assert_eq!(version_before_would_bin(&store.load_batches()), Vec::<String>::new());
    // Also in the middle of a chunk, with names already given.
    let seen = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (root, out) = (store.root.clone(), seen.clone());
    next_meanwhile(move || {
        let s = Store { root, keep: 3, spaces: true };
        *out.borrow_mut() = Some(version_before_would_bin(&s.load_batches()));
    });
    run(&store, &id);
    assert_eq!(*seen.borrow(), Some(Vec::new()));
    // The rule itself bites: the same record as "running" would lose them.
    let mut all = store.load_batches();
    all[&id]["state"] = json!("running");
    all[&id]["next"] = json!(0);
    assert_eq!(version_before_would_bin(&all), ids);
}

/// A "running" job of a kind this version doesn't know, a copy too, touches nothing.
#[test]
fn a_job_this_version_doesnt_know_does_nothing() {
    let (store, ids) = world(2);
    for op in ["copy", "frame"] {
        let id = store.new_batch("ann", op, &ids, &Map::new(), json!({"chunk": true})).unwrap();
        recover(&store);
        let r = wait_closed(&store, &id);
        assert_eq!(s(&r, "state"), "failed", "{op}: {r}");
        let index = {
            let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
            store.load_index()
        };
        assert!(ids.iter().all(|i| index.contains_key(i)));
        assert_eq!(names(&store, "ann/Trip").len(), 2, "{op}");
    }
}

/// Stopped dead while bytes go, with the names reserved, and with the copies in place but not yet in the
/// records: after a start each picture is there once.
#[test]
fn stopped_dead_at_each_moment_each_picture_is_there_once() {
    for moment in 0..3 {
        let (store, ids) = world(4);
        fs::write(store.full("ann/Trip/p001.jpg.xmp"), b"edits").unwrap();
        let id = planted(&store, &ids);
        match moment {
            0 => {
                let k = transfer::tests::Knobs { kill_at_file: Some(2), ..Default::default() };
                transfer::tests::next_job(&store, k);
                store.copy_step(&id, &mut Round::default()).unwrap();
            }
            1 => {
                next_meanwhile(|| panic!("stopped dead (test)"));
                let dead = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| store.copy_step(&id, &mut Round::default())));
                assert!(dead.is_err());
            }
            _ => {
                CRASH_AFTER_RECORD.with(|c| c.set(true));
                store.copy_step(&id, &mut Round::default()).unwrap();
                CRASH_AFTER_RECORD.with(|c| c.set(false));
            }
        }
        assert!(rec(&store, &id)["pending"].is_object(), "moment {moment}: control: {}", rec(&store, &id));
        recover(&store);
        let r = wait_closed(&store, &id);
        assert_eq!((s(&r, "state"), count(&r, "results"), count(&r, "there")), ("done", 4, 0), "moment {moment}: {r}");
        assert_eq!(fs::read(store.full("bob/Copies/p001.jpg.xmp")).unwrap(), b"edits");
        fs::remove_file(store.full("bob/Copies/p001.jpg.xmp")).unwrap();
        each_once(&store, 4);
    }
}

/// The folder is gone after the first part: the person reads how many copies were in it.
#[test]
fn a_folder_gone_halfway_says_how_many_were_in_it() {
    let (store, ids) = world(BIN_CHUNK + 3);
    let id = planted(&store, &ids);
    let mut round = Round::default();
    assert!(store.copy_step(&id, &mut round).unwrap());
    fs::remove_dir_all(store.full("bob/Copies")).unwrap();
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store.synced_index().unwrap();
    }
    let e = store.copy_step(&id, &mut round).unwrap_err();
    let said = words(&e, &mut rec(&store, &id));
    assert_eq!(said, format!("The folder for the copies is gone. {BIN_CHUNK} copies were already in it."));
    assert!(!store.full("bob/Copies").exists(), "made again");
    no_stage(&store);
}

/// What can't be read, or has too long a name, fails alone and with its reason.
#[test]
fn one_that_fails_leaves_the_others() {
    let (store, mut ids) = world(2);
    let long = format!("{}.jpg", "n".repeat(NAME_MAX - 4));
    fs::write(store.full(&format!("ann/Trip/{long}")), b"long").unwrap();
    fs::write(store.full(&format!("bob/Copies/{long}")), b"in the way").unwrap();
    fs::write(store.full("ann/Trip/p000.jpg.xmp"), b"edits").unwrap();
    ids.push(id_of(&store, &format!("ann/Trip/{long}")));
    let id = planted(&store, &ids);
    STAT_FAILS.with(|f| f.borrow_mut().push("ann/Trip/p000.jpg.xmp".into()));
    let r = run(&store, &id);
    STAT_FAILS.with(|f| f.borrow_mut().clear());
    assert_eq!((r["failed"][&ids[0]].as_str(), r["failed"][&ids[2]].as_str()), (Some(EDITS_UNREADABLE), Some(LONG_NAME)), "{r}");
    assert_eq!(names(&store, "bob/Copies"), [long.clone(), "p001.jpg".into()]);
    assert_eq!(fs::read(store.full(&format!("bob/Copies/{long}"))).unwrap(), b"in the way");
    no_stage(&store);
}

/// Card 364: into a folder bob put in on the disk just now, which has no id yet. The job is told one,
/// nobody's save waits while the tree is read, and the pictures arrive.
#[test]
fn a_copy_into_a_folder_put_in_by_hand_reads_no_tree_under_the_lock() {
    let (store, ids) = world(2);
    fs::create_dir(store.full("bob/ByHand")).unwrap();
    let by = Caller { who: "bob".into(), refused: Some(Default::default()), ..Default::default() };
    let (reply, walks) = {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let before = crate::store::tests::walks_under_lock(&store.root);
        let reply = store.start_copy(&by, &json!({"op": "copy", "folder": "bob/ByHand", "ids": ids}));
        (reply, crate::store::tests::walks_under_lock(&store.root) - before)
    };
    let Ok(Reply::Json(v, 202)) = reply else { panic!("not started") };
    let r = wait_closed(&store, v["job"].as_str().unwrap());
    assert_eq!(names(&store, "bob/ByHand"), ["p000.jpg", "p001.jpg"], "{r}");
    let id = r["folder_id"].as_str().unwrap_or("");
    assert_eq!(folder_id(&store, "bob/ByHand"), id, "the id the list gives: {r}");
    assert_eq!(walks, 0);
}

/// Card 364: into a folder whose id is held (its storage was away). Back, it is that folder; another
/// one put in its place on the disk is not, and the job is told that one's own id.
#[test]
fn a_copy_into_a_folder_whose_id_is_held() {
    for back in [true, false] {
        let (store, ids) = world(2);
        fs::create_dir_all(store.full("bob/Nas/In")).unwrap();
        let held = folder_id(&store, "bob/Nas/In");
        let away = store.root.with_extension("away");
        fs::rename(store.full("bob/Nas"), &away).unwrap();
        fs::create_dir(store.full("bob/Nas")).unwrap();
        store.synced_folders().unwrap();
        assert!(store.held('d', &held), "control");
        // Clearly later than when it was seen missing.
        std::thread::sleep(std::time::Duration::from_millis(60));
        if back {
            fs::remove_dir(store.full("bob/Nas")).unwrap();
            fs::rename(&away, store.full("bob/Nas")).unwrap();
        } else {
            fs::create_dir(store.full("bob/Nas/In")).unwrap();
        }
        let by = Caller { who: "bob".into(), refused: Some(Default::default()), ..Default::default() };
        let reply = {
            let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
            store.start_copy(&by, &json!({"op": "copy", "folder": "bob/Nas/In", "ids": ids}))
        };
        let Ok(Reply::Json(v, 202)) = reply else { panic!("not started") };
        let r = wait_closed(&store, v["job"].as_str().unwrap());
        assert_eq!(names(&store, "bob/Nas/In"), ["p000.jpg", "p001.jpg"], "back {back}: {r}");
        let id = r["folder_id"].as_str().unwrap_or("");
        assert_eq!(id == held, back, "{r}");
        assert_eq!(folder_id(&store, "bob/Nas/In"), id, "back {back}: the id the list gives");
        let _ = fs::remove_dir_all(&away);
    }
}

/// Without accounts nothing is shared.
#[test]
fn without_accounts_there_is_nothing_to_copy() {
    let (store, ids) = world(1);
    let e = store
        .start_copy(&Caller { refused: Some(Default::default()), ..Default::default() }, &json!({"op": "copy", "folder": "bob/Copies", "ids": ids}))
        .err()
        .unwrap();
    assert_eq!(e.code, 400);
}

/// Anything may happen between the steps of a job: whatever does, bob only gets pictures he may have at
/// the end of the step, whole, none twice, and ann's are untouched.
#[test]
fn whatever_happens_in_between_bob_gets_only_what_he_may() {
    for seed in 0..60u64 {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut dice = move |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x % n
        };
        let (store, ids) = world(5);
        let id = planted(&store, &ids);
        let mut round = Round::default();
        for turn in 0..12 {
            let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let plan = match store.copy_plan(&id) {
                Ok(Plan::Copy(c, p)) => Some((c, p)),
                Ok(Plan::Later) => None,
                Ok(Plan::Over) => break,
                Err(e) => panic!("seed {seed}: {e}"),
            };
            let Some((chunk, mut place)) = plan else { continue };
            let early = dice(2) == 0;
            let mut happen = || match dice(6) {
                0 => share(&store, &[]),
                1 => share(&store, &[("bob", Role::View)]),
                2 => {
                    // Shared picture k gets another name, a private one its old name.
                    let old = format!("ann/Trip/p{:03}.jpg", dice(5));
                    let new = old.replace(".jpg", &format!("-{turn}.jpg"));
                    let mut index = store.load_index();
                    let fid = index.iter().find(|(_, p)| **p == old).map(|(i, _)| i.clone());
                    if let Some(fid) = fid {
                        fs::rename(store.full(&old), store.full(&new)).unwrap();
                        index.insert(fid, new);
                        store.save_index(&index).unwrap();
                        fs::write(store.full(&old), b"private").unwrap();
                    }
                }
                3 => {
                    let mut r = rec(&store, &id);
                    r["cancel"] = json!(true);
                    store.save_batch(&id, &r).unwrap();
                }
                _ => {}
            };
            if early {
                happen();
            }
            let got = store.copy_out(&chunk, &mut place, &mut round).unwrap();
            drop(place);
            if !early {
                happen();
            }
            let shared = !sharing::get(&store, Item::Folder(&folder_id(&store, "ann/Trip"))).people.is_empty();
            let had = names(&store, "bob/Copies");
            store.copy_land(&id, &chunk, got, &mut round).unwrap();
            chunk.items.iter().for_each(|i| store.drop_stage(&i.stage));
            assert!(shared || names(&store, "bob/Copies") == had, "seed {seed}: copied after the share ended");
        }
        let texts: Vec<String> =
            names(&store, "bob/Copies").iter().map(|n| fs::read_to_string(store.full(&format!("bob/Copies/{n}"))).unwrap()).collect();
        let once: BTreeSet<&String> = texts.iter().collect();
        assert_eq!(once.len(), texts.len(), "seed {seed}: one twice: {texts:?}");
        assert!(texts.iter().all(|t| t.starts_with("shared ")), "seed {seed}: {texts:?}");
        let r = rec(&store, &id);
        assert!(!open(&r), "seed {seed}: {r}");
        if s(&r, "state") == "done" {
            let all: usize = ["results", "failed", "there", "locked"].iter().map(|k| count(&r, k)).sum();
            assert_eq!(all, 5, "seed {seed}: one is not accounted for: {r}");
        }
        for (k, fid) in ids.iter().enumerate() {
            let at = &store.load_index()[fid];
            assert_eq!(fs::read_to_string(store.full(at)).unwrap(), format!("shared {k:03}"), "seed {seed}: the original");
        }
        no_stage(&store);
    }
}

/// The space check counts only the files that will be copied, and with their edits.
#[test]
fn the_space_check_counts_only_what_will_be_copied() {
    let (store, mut ids) = world(BIN_CHUNK + 1);
    fs::write(store.full("bob/film.mp4"), vec![0u8; 8 << 20]).unwrap();
    fs::write(store.full("ann/Private/film.mp4"), vec![1u8; 9 << 20]).unwrap();
    ids.push(id_of(&store, "bob/film.mp4"));
    ids.push(id_of(&store, "ann/Private/film.mp4"));
    let free = Some((1 << 30) + (4 << 20));
    transfer::tests::next_job(&store, transfer::tests::Knobs { free, ..Default::default() });
    let id = planted(&store, &ids);
    let mut round = Round::default();
    assert!(store.copy_step(&id, &mut round).expect("there is room for what will be copied"));
    let r = run(&store, &id);
    assert_eq!((count(&r, "results"), count(&r, "failed")), (BIN_CHUNK + 1, 2), "{}", r["failed"]);
    let (store, ids) = world(1);
    fs::write(store.full("ann/Trip/p000.jpg.xmp"), vec![b' '; 8 << 20]).unwrap();
    transfer::tests::next_job(&store, transfer::tests::Knobs { free, ..Default::default() });
    let e = store.copy_step(&planted(&store, &ids), &mut Round::default()).expect_err("no room for the edits");
    assert!(told_of(&e).is_some_and(|t| t.space.is_some_and(|(needed, _)| needed > 8 << 20)), "{e}");
}

/// A folder in one's own files may be a mount of its own, also of the same disk: the hidden files go there too,
/// as high as a rename from there works, or no copy could get its name (which really fails here).
#[test]
fn hidden_files_lie_on_the_mount_of_the_folder() {
    for (mount, at) in [(None, "bob"), (Some("bob/Disk"), "bob/Disk"), (Some("bob/Disk/Copies"), "bob/Disk/Copies")] {
        let (store, ids) = world(2);
        fs::create_dir_all(store.full("bob/Disk/Copies")).unwrap();
        let id = planted(&store, &ids);
        let mut r = rec(&store, &id);
        r["folder"] = json!("bob/Disk/Copies");
        r["folder_id"] = json!(folder_id(&store, "bob/Disk/Copies"));
        store.save_batch(&id, &r).unwrap();
        OWN_MOUNT.with(|m| *m.borrow_mut() = mount.map(|m| store.full(m)));
        let Plan::Copy(chunk, place) = store.copy_plan(&id).unwrap() else { panic!("nothing to copy") };
        drop(place);
        for i in &chunk.items {
            assert_eq!(i.stage.rsplit_once('/').unwrap().0, at, "{mount:?}");
        }
        assert_eq!(count(&run(&store, &id), "results"), 2, "{mount:?}");
        OWN_MOUNT.with(|m| *m.borrow_mut() = None);
        assert_eq!(names(&store, "bob/Disk/Copies"), ["p000.jpg", "p001.jpg"]);
        for d in ["bob", "bob/Disk"] {
            assert!(names(&store, d).iter().all(|n| !n.starts_with(".starbase-")), "{mount:?}: {:?}", names(&store, d));
        }
    }
}

/// Cancel ends the comparing of two big files, not only the copying.
#[test]
fn cancel_ends_the_comparing_of_two_files() {
    let dir = crate::testapp::temp_folder("starsheets-same-bytes");
    fs::write(dir.join("a"), vec![7u8; 1 << 20]).unwrap();
    let open = || fs::File::open(dir.join("a")).unwrap();
    let asked = std::cell::Cell::new(0);
    let stop_at = |n: usize| {
        let asked = &asked;
        move || {
            asked.set(asked.get() + 1);
            asked.get() >= n
        }
    };
    assert!(same_bytes(&mut open(), &mut open(), &stop_at(usize::MAX)).unwrap(), "control: the same");
    assert!(asked.replace(0) >= 16, "asked all the way");
    assert!(!same_bytes(&mut open(), &mut open(), &stop_at(3)).unwrap());
    assert_eq!(asked.get(), 3, "and stopped at once");
}

/// What a page is told while a copy begins and ends beside it: never that it stopped.
#[test]
fn a_copy_is_only_called_stopped_when_it_is() {
    let (store, ids) = world(1);
    let id = planted(&store, &ids);
    let read = rec(&store, &id);
    let state = |r: &Value| store.batch_status(&id, r)["state"].clone();
    assert_eq!(state(&read), "failed", "control: no thread");
    {
        let _starting = Alive::new(&store, STARTING);
        assert_eq!(state(&read), "running", "recorded, its thread not there yet");
    }
    assert_eq!(state(&read), "failed");
    // It ended between the reading of the record and the look for its thread.
    run(&store, &id);
    assert_eq!(state(&read), "done");
}
