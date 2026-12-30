use super::turn_on::move_in;
use super::*;
use crate::auth;

fn store() -> Store {
    let dir = crate::testapp::temp_folder("starsheets-spaces");
    fs::create_dir_all(&dir).unwrap();
    Store { root: dir, keep: 2, spaces: true }
}

#[test]
fn a_server_from_before_moves_into_peoples_folders() {
    let s = store();
    let r = &s.root;
    // The old server had its accounts already (a new one gets no name with a folder in the way).
    auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    fs::create_dir_all(r.join("Work/Deep")).unwrap();
    fs::create_dir_all(r.join("ann")).unwrap(); // a folder that happens to share a name
    fs::write(r.join("Budget.xlsx"), "b").unwrap();
    fs::write(r.join("Anns.xlsx"), "a").unwrap();
    fs::write(r.join("Work/Deep/Plan.xlsx"), "p").unwrap();
    fs::write(r.join("ann/Thing.xlsx"), "t").unwrap();
    fs::create_dir_all(r.join(".bin")).unwrap();
    fs::write(r.join(".bin/Old.xlsx"), "o").unwrap();
    s.save_json(&s.meta().join("bin.json"), &json!({"Old.xlsx": {"original": "Old.xlsx", "deleted": now() as i64}})).unwrap();
    let index = s.synced_index().unwrap();
    let id = |p: &str| index.iter().find(|(_, v)| *v == p).unwrap().0.clone();
    let (budget, anns, plan) = (id("Budget.xlsx"), id("Anns.xlsx"), id("Work/Deep/Plan.xlsx"));
    // Before: per-file owners (Ann made two of them).
    s.save_json(
        &s.meta().join("sharing.json"),
        &json!({"files": {
            anns.clone(): {"owner": "ann", "people": [], "link": "none"},
            plan.clone(): {"owner": "ann", "people": [], "link": "none"},
        }}),
    )
    .unwrap();
    assert_eq!(move_in(&s).unwrap(), 4, "Budget, Anns, Work, ann");
    assert_eq!(migrate(&s).unwrap(), 0, "only once");
    let index = s.synced_index().unwrap();
    assert_eq!(index[&budget], "boss/Budget.xlsx");
    assert_eq!(index[&anns], "ann/Anns.xlsx", "a top file goes home to whoever made it");
    assert_eq!(index[&plan], "boss/Work/Deep/Plan.xlsx");
    assert!(r.join("boss/ann/Thing.xlsx").is_file(), "a folder named like a person isn't mistaken for theirs");
    assert!(r.join("boss/.bin/Old.xlsx").is_file());
    assert!(s.load_json(&s.meta().join("bin.json")).contains_key("boss/Old.xlsx"));
    // Ann still edits the file she made inside Boss's folder.
    let ann = auth::users(&s).into_iter().find(|u| u.username == "ann").unwrap();
    assert_eq!(sharing::file_role(&s, true, Some(&ann), &plan), Role::Edit);
    assert_eq!(sharing::file_role(&s, true, Some(&ann), &anns), Role::Owner);
    assert_eq!(sharing::file_role(&s, true, Some(&ann), &budget), Role::None);
    let _ = fs::remove_dir_all(&s.root);
}

/// The Drive's "Sharing" view: each person gets only their own active shares, with who has
/// them; the server's owner (who sees every file) gets no one else's.
#[test]
fn my_shares_are_only_mine_and_only_while_shared() {
    let s = store();
    let boss = auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    let ann = auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let bob = auth::add(&s, "bob", "Bob", "bobpassword").unwrap();
    move_in(&s).unwrap();
    fs::create_dir_all(s.root.join("ann/Team")).unwrap();
    for f in ["ann/Team/Plan.xlsx", "ann/Linked.xlsx", "ann/Public.xlsx", "ann/Private.xlsx", "boss/Q1.xlsx"] {
        fs::write(s.root.join(f), "x").unwrap();
    }
    let index = s.synced_index().unwrap();
    let id = |p: &str| index.iter().find(|(_, v)| *v == p).unwrap().0.clone();
    let (plan, linked, public, private, q1) =
        (id("ann/Team/Plan.xlsx"), id("ann/Linked.xlsx"), id("ann/Public.xlsx"), id("ann/Private.xlsx"), id("boss/Q1.xlsx"));
    let team = s.synced_folders().unwrap().iter().find(|(_, p)| *p == "ann/Team").unwrap().0.clone();
    sharing::update(&s, Item::File(&plan), "ann/Team/Plan.xlsx", &json!({"people": {"bob": "edit", "boss": "view"}}), sharing::Role::Owner).unwrap();
    sharing::update(&s, Item::File(&linked), "ann/Linked.xlsx", &json!({"link": "comment"}), sharing::Role::Owner).unwrap();
    sharing::update(&s, Item::File(&public), "ann/Public.xlsx", &json!({"public": {"on": true}}), sharing::Role::Owner).unwrap();
    sharing::update(&s, Item::Folder(&team), "ann/Team", &json!({"people": {"bob": "view"}}), sharing::Role::Owner).unwrap();
    sharing::update(&s, Item::File(&q1), "boss/Q1.xlsx", &json!({"people": {"ann": "edit"}}), sharing::Role::Owner).unwrap();
    let live = crate::publiclink::live_files(&s);
    assert_eq!(live.len(), 1, "one public link");
    let of = |u: &auth::User, f: &str| sharing::Access::new(&s, true, Some(u)).my_file_share(f, live.contains(f));

    // Every kind of share, as its owner sees it (new shares carry the day they were made, card 237).
    let d = "T"; // every recorded moment is checked to be recent, then shown as "T"
    let stamped = |v: Option<serde_json::Value>| {
        fn walk(v: &mut serde_json::Value) {
            match v {
                serde_json::Value::Object(m) => {
                    for (k, x) in m.iter_mut() {
                        if k == "since" || k == "link_since" {
                            assert!((crate::store::now() - x.as_f64().expect("seconds")).abs() < 60.0, "{x}");
                            *x = json!("T");
                        } else {
                            walk(x);
                        }
                    }
                }
                serde_json::Value::Array(a) => a.iter_mut().for_each(walk),
                _ => {}
            }
        }
        v.map(|mut v| {
            walk(&mut v);
            v
        })
    };
    assert_eq!(
        stamped(of(&ann, &plan)),
        Some(
            json!({"people": [{"username": "bob", "role": "edit", "since": d}, {"username": "boss", "role": "view", "since": d}], "link": "none", "public": false})
        )
    );
    assert_eq!(stamped(of(&ann, &linked)), Some(json!({"people": [], "link": "comment", "public": false, "link_since": d})));
    assert_eq!(of(&ann, &public), Some(json!({"people": [], "link": "none", "public": true})));
    assert_eq!(of(&ann, &private), None, "not shared");
    assert_eq!(of(&ann, &q1), None, "shared WITH me is not my share");
    let folder = |u: &auth::User, p: &str| sharing::Access::new(&s, true, Some(u)).my_folder_share(p);
    assert_eq!(
        stamped(folder(&ann, "ann/Team")),
        Some(json!({"people": [{"username": "bob", "role": "view", "since": d}], "link": "none", "public": false}))
    );
    assert_eq!(folder(&ann, "ann"), None);

    // Nobody else gets them: not the person it's shared with, not the server's owner.
    for other in [&bob, &boss] {
        for f in [&plan, &linked, &public, &private] {
            assert_eq!(of(other, f), None, "{} must not see ann's share", other.username);
        }
        assert_eq!(folder(other, "ann/Team"), None);
    }
    assert!(of(&boss, &q1).is_some(), "the owner's own share shows for them");

    // A link that has run out isn't an active share.
    sharing::update(&s, Item::File(&public), "ann/Public.xlsx", &json!({"public": {"on": true, "expires": "2001-01-31"}}), sharing::Role::Owner)
        .unwrap();
    assert!(crate::publiclink::live_files(&s).is_empty());

    // Stop sharing (what the view's "Stop sharing" sends): everything off, the file stays.
    let stop = json!({"people": {"bob": "remove", "boss": "remove"}, "link": "none", "public": {"on": false}});
    sharing::update(&s, Item::File(&plan), "ann/Team/Plan.xlsx", &stop, sharing::Role::Owner).unwrap();
    assert_eq!(of(&ann, &plan), None);
    assert!(s.root.join("ann/Team/Plan.xlsx").is_file());
    assert_eq!(sharing::file_role(&s, true, Some(&bob), &plan), Role::View, "the folder's own share still applies");
    let _ = fs::remove_dir_all(&s.root);
}

#[test]
fn a_removed_account_leaves_nothing_to_a_new_one_of_the_same_name() {
    let s = store();
    auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let bob = auth::add(&s, "bob", "Bob", "bobpassword").unwrap();
    move_in(&s).unwrap();
    fs::create_dir_all(s.root.join("ann/Team")).unwrap();
    fs::write(s.root.join("ann/Team/Plan.xlsx"), "p").unwrap();
    fs::create_dir_all(s.root.join("boss/Shared")).unwrap();
    fs::write(s.root.join("boss/Shared/Q1.xlsx"), "q").unwrap();
    fs::create_dir_all(s.root.join("boss/Removed – bob")).unwrap(); // the name is taken
    let index = s.synced_index().unwrap();
    let id = |p: &str| index.iter().find(|(_, v)| *v == p).unwrap().0.clone();
    let (plan, q1) = (id("ann/Team/Plan.xlsx"), id("boss/Shared/Q1.xlsx"));
    let folders = s.synced_folders().unwrap();
    let shared = folders.iter().find(|(_, p)| *p == "boss/Shared").unwrap().0.clone();
    sharing::update(&s, Item::File(&q1), "boss/Shared/Q1.xlsx", &json!({"people": {"bob": "edit", "ann": "view"}}), sharing::Role::Owner).unwrap();
    sharing::update(&s, Item::Folder(&shared), "boss/Shared", &json!({"people": {"bob": "view"}}), sharing::Role::Owner).unwrap();
    set_star(&s, &bob, "f:x", true).unwrap();

    auth::remove(&s, "bob").unwrap();
    assert_eq!(retire(&s, "bob").unwrap().as_deref(), Some("boss/Removed – bob (2)"), "a free name");
    assert!(sharing::get(&s, Item::File(&q1)).people == vec![("ann".to_string(), Role::View)], "taken off shares, others kept");
    assert!(sharing::get(&s, Item::Folder(&shared)).people.is_empty());
    let bob2 = auth::add(&s, "bob", "New Bob", "bobpassword2").unwrap();
    assert_eq!(sharing::file_role(&s, true, Some(&bob2), &q1), Role::None, "a new bob gets nothing of the old one's");
    assert!(starred(&s, &bob2).is_empty());

    auth::remove(&s, "ann").unwrap();
    assert_eq!(retire(&s, "ann").unwrap().as_deref(), Some("boss/Removed – ann"));
    assert!(!s.root.join("ann").exists() && s.root.join("boss/Removed – ann/Team/Plan.xlsx").is_file());
    assert_eq!(s.synced_index().unwrap()[&plan], "boss/Removed – ann/Team/Plan.xlsx", "the id goes with it");
    let ann2 = auth::add(&s, "ann", "New Ann", "annpassword2").unwrap();
    ensure_space(&s, "ann").unwrap();
    assert_eq!(sharing::file_role(&s, true, Some(&ann2), &plan), Role::None);
    // A second removal of the same name gets its own folder.
    fs::write(s.root.join("ann/New.xlsx"), "n").unwrap();
    auth::remove(&s, "ann").unwrap();
    assert_eq!(retire(&s, "ann").unwrap().as_deref(), Some("boss/Removed – ann (2)"));
    let _ = fs::remove_dir_all(&s.root);
}

#[test]
fn folder_sharing_covers_whats_inside() {
    let s = store();
    let boss = auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    let ann = auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let bob = auth::add(&s, "bob", "Bob", "bobpassword").unwrap();
    move_in(&s).unwrap();
    fs::create_dir_all(s.root.join("ann/Team/Sub")).unwrap();
    fs::write(s.root.join("ann/Team/Sub/Q1.xlsx"), "q").unwrap();
    fs::write(s.root.join("ann/Private.xlsx"), "p").unwrap();
    let index = s.synced_index().unwrap();
    let id = |p: &str| index.iter().find(|(_, v)| *v == p).unwrap().0.clone();
    let (q1, private) = (id("ann/Team/Sub/Q1.xlsx"), id("ann/Private.xlsx"));
    let team = s.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ann/Team").unwrap().0;
    assert_eq!(sharing::file_role(&s, true, Some(&bob), &q1), Role::None);
    sharing::update(&s, Item::Folder(&team), "ann/Team", &json!({"people": {"bob": "edit"}}), sharing::Role::Owner).unwrap();
    let a = sharing::Access::new(&s, true, Some(&bob));
    assert_eq!(a.file_role(&q1), Role::Edit, "inside a shared folder");
    assert_eq!(a.folder_role("ann/Team/Sub"), Role::Edit);
    assert_eq!(a.file_role(&private), Role::None);
    assert!(a.file_listed(&q1) && !a.file_listed(&private) && !a.folder_listed("ann"));
    assert_eq!(a.shared_roots(), (vec!["ann/Team".to_string()], vec![]));
    assert_eq!(sharing::Access::new(&s, true, Some(&boss)).file_role(&private), Role::Owner, "the server's owner");
    assert_eq!(sharing::Access::new(&s, true, Some(&ann)).folder_role("ann"), Role::Owner);
    // Starred and recent are per person.
    set_star(&s, &bob, "d:x", true).unwrap();
    note_opened(&s, &bob, &q1).unwrap();
    assert_eq!(starred(&s, &bob), vec!["d:x".to_string()]);
    assert!(starred(&s, &ann).is_empty() && opened(&s, &bob).contains_key(&q1));
    let _ = fs::remove_dir_all(&s.root);
}

#[test]
fn external_content_is_own_files_only_until_allowed() {
    let s = store();
    let ann = User { username: "ann".into(), name: "Ann".into(), colour: String::new(), owner: false, id: String::new() };
    assert!(external_allowed(&s, &ann, "f1", true), "own file: as before");
    assert!(!external_allowed(&s, &ann, "f2", false), "someone else's: blocked");
    set_external(&s, &ann, "f2", true).unwrap();
    assert!(external_allowed(&s, &ann, "f2", false), "remembered once allowed");
    set_external(&s, &ann, "f1", false).unwrap();
    assert!(!external_allowed(&s, &ann, "f1", true), "an upload marked blocked stays blocked");
}

// ------------------------------------------------ card 142 slice 0: one writer per person's file

fn person(name: &str) -> User {
    User { username: name.into(), name: name.into(), colour: String::new(), owner: false, id: String::new() }
}

#[test]
fn a_star_and_a_colour_saved_at_once_both_survive() {
    let s = store();
    let ann = person("ann");
    for i in 0..50 {
        let gate = std::sync::Barrier::new(3);
        std::thread::scope(|t| {
            t.spawn(|| {
                gate.wait();
                set_star(&s, &ann, &format!("f:star{i}"), true).unwrap();
            });
            t.spawn(|| {
                gate.wait();
                set_colour(&s, &ann, &format!("dir{i}"), "#aa0000").unwrap();
            });
            t.spawn(|| {
                gate.wait();
                note_opened(&s, &ann, &format!("open{i}")).unwrap();
            });
        });
        let p = prefs_for_display(&s, "ann");
        assert!(strings(&p, "starred").contains(&format!("f:star{i}")), "round {i}: lost update, the star vanished: {p:?}");
        assert_eq!(object(&p, "colours").get(&format!("dir{i}")), Some(&json!("#AA0000")), "round {i}: lost update, the colour vanished: {p:?}");
        assert!(object(&p, "opened").contains_key(&format!("open{i}")), "round {i}: lost update, the recent entry vanished: {p:?}");
    }
    let p = prefs_for_display(&s, "ann");
    assert_eq!((strings(&p, "starred").len(), object(&p, "colours").len()), (50, 50), "every star and colour kept");
    let _ = fs::remove_dir_all(&s.root);
}

#[test]
fn a_crash_mid_write_never_leaves_the_settings_file_damaged_or_empty() {
    let s = store();
    let ann = person("ann");
    set_star(&s, &ann, "f:a", true).unwrap();
    set_colour(&s, &ann, "d1", "#00ff00").unwrap();
    let path = prefs_path(&s, "ann");
    let tmp = std::path::PathBuf::from(format!("{}.tmp", path.display()));
    // A crash halfway through writing the temp file: the real file was never touched.
    fs::write(&tmp, b"{\"starred\": [\"f:a\", \"f:").unwrap();
    assert_eq!(starred(&s, &ann), vec!["f:a".to_string()], "the half-written temp file is never read");
    set_star(&s, &ann, "f:b", true).unwrap();
    let after: Value = serde_json::from_slice(&fs::read(&path).unwrap()).expect("the file still parses");
    assert_eq!(after["starred"], json!(["f:b", "f:a"]));
    assert_eq!(after["colours"], json!({"d1": "#00FF00"}), "the colour survives the crash and the next save");
    assert!(!tmp.exists(), "the next save replaces the leftover temp file");
    // A file damaged some other way (by hand, a disk fault) is kept aside, never silently lost.
    fs::write(&path, b"{\"starred\": [\"f:a\"").unwrap();
    set_star(&s, &ann, "f:c", true).unwrap();
    assert_eq!(starred(&s, &ann), vec!["f:c".to_string()], "saving works again after the damage");
    // Damaged again: the second copy gets its own name; the first is never overwritten.
    fs::write(&path, b"{\"starred\": [\"f:z\"").unwrap();
    set_star(&s, &ann, "f:d", true).unwrap();
    let mut bads: Vec<Vec<u8>> = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("ann.json.bad"))
        .map(|e| fs::read(e.path()).unwrap())
        .collect();
    bads.sort();
    assert_eq!(bads, vec![b"{\"starred\": [\"f:a\"".to_vec(), b"{\"starred\": [\"f:z\"".to_vec()], "both damaged copies are kept");
    let _ = fs::remove_dir_all(&s.root);
}

/// Review blocker 1: a read that fails (not "missing") saves nothing and says so; before, the
/// change went onto an empty map and was saved over the stars and colours.
#[test]
fn a_read_error_saves_nothing_and_returns_an_error() {
    let s = store();
    let ann = person("ann");
    set_star(&s, &ann, "f:a", true).unwrap();
    set_colour(&s, &ann, "d1", "#00ff00").unwrap();
    let path = prefs_path(&s, "ann");
    let was = fs::read(&path).unwrap();
    crate::store::fail_next_read(&path);
    assert!(set_star(&s, &ann, "f:b", true).is_err(), "a failed read is an error, not an empty file");
    assert_eq!(fs::read(&path).unwrap(), was, "the file is untouched after a failed read");
    // A read that fails outright (here: a folder where the file should be) stops it too.
    let aside = s.root.join("ann.json.aside");
    fs::rename(&path, &aside).unwrap();
    fs::create_dir_all(&path).unwrap();
    assert!(set_star(&s, &ann, "f:b", true).is_err(), "an unreadable file is an error");
    assert!(path.is_dir(), "nothing was written over it");
    fs::remove_dir(&path).unwrap();
    fs::rename(&aside, &path).unwrap();
    assert_eq!(starred(&s, &ann), vec!["f:a".to_string()]);
    let _ = fs::remove_dir_all(&s.root);
}

/// Review round 3 blocker: a read that comes back short or empty WITHOUT an error (a share
/// hiccup) during a star or a folder colour change. Before, the check looked at one read and
/// the change edited the map of another, which the store turned into an empty map and saved
/// over every star and colour.
#[test]
fn a_short_or_empty_read_during_a_star_or_colour_change_never_loses_them() {
    let s = store();
    let ann = person("ann");
    set_star(&s, &ann, "f:a", true).unwrap();
    set_colour(&s, &ann, "d1", "#00ff00").unwrap();
    let path = prefs_path(&s, "ann");
    let was = fs::read(&path).unwrap();
    // Empty twice: nothing is changed, an error comes back, no .bad copy is made.
    crate::store::short_reads(&path, 2, 0);
    assert!(set_star(&s, &ann, "f:b", true).is_err(), "an empty read of an existing file is an error");
    assert_eq!(fs::read(&path).unwrap(), was, "the file is untouched after empty reads (star)");
    crate::store::short_reads(&path, 2, 0);
    assert!(set_colour(&s, &ann, "d2", "#ff0000").is_err(), "an empty read during a colour change is an error");
    assert_eq!(fs::read(&path).unwrap(), was, "the file is untouched after empty reads (colour)");
    // Short (cut off) once: the re-read is whole, the change lands on the real map.
    crate::store::short_reads(&path, 1, was.len() / 2);
    set_star(&s, &ann, "f:b", true).unwrap();
    crate::store::short_reads(&path, 1, 0);
    set_colour(&s, &ann, "d2", "#ff0000").unwrap();
    let after: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(after["starred"], json!(["f:b", "f:a"]), "the stars survive a short read");
    assert_eq!(after["colours"], json!({"d1": "#00FF00", "d2": "#FF0000"}), "the colours survive a short read");
    let bads =
        fs::read_dir(path.parent().unwrap()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("ann.json.bad")).count();
    assert_eq!(bads, 0, "a read hiccup is never taken for damage");
    let _ = fs::remove_dir_all(&s.root);
}

/// Opening a file (every open writes "opened") during a read error keeps stars and colours.
#[test]
fn a_file_opened_during_a_read_error_keeps_stars_and_colours() {
    let s = store();
    let ann = person("ann");
    set_star(&s, &ann, "f:a", true).unwrap();
    set_colour(&s, &ann, "d1", "#00ff00").unwrap();
    note_opened(&s, &ann, "f:a").unwrap();
    crate::store::fail_next_read(&prefs_path(&s, "ann"));
    assert!(note_opened(&s, &ann, "f:b").is_err(), "the open is not recorded over a failed read");
    let after: Value = serde_json::from_slice(&fs::read(prefs_path(&s, "ann")).unwrap()).unwrap();
    assert_eq!(after["starred"], json!(["f:a"]), "the stars survive a read error during an open");
    assert_eq!(after["colours"], json!({"d1": "#00FF00"}), "the colours survive a read error during an open");
    note_opened(&s, &ann, "f:b").unwrap();
    assert_eq!(starred(&s, &ann), vec!["f:a".to_string()], "the next open works and keeps them");
    let _ = fs::remove_dir_all(&s.root);
}

/// Review low 4: a late save for a removed account brings nothing back; a new account with
/// the same name saves normally.
#[test]
fn a_late_save_after_the_account_is_removed_writes_nothing() {
    let s = store();
    auth::add_hashed(&s, "boss", "Boss", String::new()).unwrap();
    let ann = auth::add_hashed(&s, "ann", "Ann", String::new()).unwrap();
    set_star(&s, &ann, "f:a", true).unwrap();
    auth::remove(&s, "ann").unwrap();
    retire(&s, "ann").unwrap();
    assert!(note_opened(&s, &ann, "f:a").is_err(), "a late open for a removed account is refused");
    assert!(!prefs_path(&s, "ann").exists(), "no file comes back for a removed account");
    let ann = auth::add_hashed(&s, "ann", "New Ann", String::new()).unwrap();
    assert!(starred(&s, &ann).is_empty(), "the new account starts empty");
    set_star(&s, &ann, "f:n", true).unwrap();
    assert_eq!(starred(&s, &ann), vec!["f:n".to_string()], "the new account saves normally");
    let _ = fs::remove_dir_all(&s.root);
}

/// Allow-list: only [`update_prefs`] writes a person's file. A new writer that reads, changes
/// and saves the file itself (and so can lose another save's change) fails here.
#[test]
fn only_update_prefs_writes_the_persons_file() {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    assert!(files.len() > 20, "the source walk found the server's files");
    // Built from pieces so this test's own text doesn't match.
    let path_fn = ["prefs", "_path("].concat();
    let old_save = ["save", "_prefs"].concat();
    // The settings file's own name (avatars and word lists sit beside it in `people/`).
    let people = ["{username}", ".json\"))"].concat();
    let mut found = Vec::new();
    for f in &files {
        let text = fs::read_to_string(f).unwrap();
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        if name == "spaces_tests.rs" {
            continue; // this file is spaces.rs's own test code, which the old cut-off skipped
        }
        let code = if name == "spaces.rs" { text.split("\n#[cfg(test)]").next().unwrap_or("") } else { &text };
        for (n, line) in code.lines().enumerate() {
            if line.contains(&path_fn) || line.contains(&old_save) || line.contains(&people) {
                found.push(format!("{name}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    // The path itself, the two readers (display + strict), update_prefs, and the account removal (under the lock).
    let allowed = [
        "fn prefs_path(store: &Store, username: &str) -> std::path::PathBuf {",
        "store.meta().join(\"people\").join(format!(\"{username}.json\"))",
        "store.load_json(&prefs_path(store, username))",
        // The strict reader (round 2): a read error is an Err, never an empty map.
        "store.try_load_json(&prefs_path(store, username))",
        // The strict reader for settings (card 142 slice 1): reads only, through the store.
        "let read_only = prefs_path(store, username);",
        "let path = prefs_path(store, username);",
        "fs::create_dir_all(store.meta().join(\"people\"))?;",
    ];
    let stray: Vec<_> = found.iter().filter(|l| !l.starts_with("spaces.rs:") || !allowed.iter().any(|a| l.ends_with(a))).collect();
    assert!(stray.is_empty(), "the person's file is touched outside update_prefs: {stray:#?}");
    assert_eq!(
        found.iter().filter(|l| l.ends_with("let path = prefs_path(store, username);")).count(),
        2,
        "update_prefs and account removal only: {found:#?}"
    );
}

/// Through the real routes: a file star and a folder colour posted at the same moment, 50 times.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn star_and_colour_routes_at_once_keep_both() {
    use crate::tests::{owned, post, send};
    let (app, ip, boss) = owned().await;
    for i in 0..50 {
        let r = send(&app, &ip, "POST", &format!("/api/folders?path=boss&name=F{i}"), &boss, &[], vec![]).await;
        assert!(r.status < 300, "folder: {}", r.json);
        let r = send(&app, &ip, "POST", &format!("/api/files?name=S{i}.csv&as_is=1&folder=boss"), &boss, &[], b"a\n".to_vec()).await;
        let file = r.json["id"].as_str().unwrap_or_else(|| panic!("upload: {}", r.json)).to_string();
        let (a, b) = (app.clone(), app.clone());
        let (ia, ib, ca, cb) = (ip.clone(), ip.clone(), boss.clone(), boss.clone());
        let star = tokio::spawn(async move { post(&a, &ia, &format!("/api/files/{file}/star"), &ca, json!({"on": true})).await.status });
        let colour =
            tokio::spawn(
                async move { post(&b, &ib, &format!("/api/folders/colour?path=boss/F{i}"), &cb, json!({"colour": "#0000ff"})).await.status },
            );
        assert_eq!((star.await.unwrap(), colour.await.unwrap()), (200, 200), "round {i}");
        let me = person("boss");
        assert_eq!(starred(&app.store, &me).len(), i + 1, "round {i}: a star vanished");
        assert_eq!(colours(&app.store, &me).len(), i + 1, "round {i}: a colour vanished");
    }
}

// ------------------------------------------------ settings that follow you (card 142 slice 1)

fn set(s: &Store, who: &User, changes: Value, now: u64) -> Result<Map<String, Value>, SettingsError> {
    change_settings(s, who, &changes, now)
}

fn v(m: &Map<String, Value>, name: &str) -> Value {
    m.get(name).map(|e| e["v"].clone()).unwrap_or(Value::Null)
}

#[test]
fn settings_merge_per_name_later_wins_and_a_reset_is_kept() {
    let s = store();
    let ann = person("ann");
    // Computer A and computer B change different settings: both survive.
    set(&s, &ann, json!({"drive.view": {"v": "grid", "t": 100}}), 1000).unwrap();
    let all = set(&s, &ann, json!({"compact": {"v": true, "t": 110}}), 1000).unwrap();
    assert_eq!((v(&all, "drive.view"), v(&all, "compact")), (json!("grid"), json!(true)), "{all:?}");
    // The same setting: the later choice wins, an older one (B offline) loses.
    set(&s, &ann, json!({"drive.view": {"v": "list", "t": 200}}), 1000).unwrap();
    let all = set(&s, &ann, json!({"drive.view": {"v": "grid", "t": 150}}), 1000).unwrap();
    assert_eq!(v(&all, "drive.view"), json!("list"), "an older change must not undo a newer one");
    // A tie keeps what is stored.
    let all = set(&s, &ann, json!({"drive.view": {"v": "grid", "t": 200}}), 1000).unwrap();
    assert_eq!(v(&all, "drive.view"), json!("list"), "a tie keeps the stored value");
    // A reset is a dated null: an older value from another computer cannot bring it back.
    set(&s, &ann, json!({"drive.view": {"v": null, "t": 300}}), 1000).unwrap();
    let all = set(&s, &ann, json!({"drive.view": {"v": "grid", "t": 250}}), 1000).unwrap();
    assert_eq!(all.get("drive.view"), Some(&json!({"v": null, "t": 300})), "the reset must stay");
    // A browser clock running fast is believed only up to the server's time.
    let all = set(&s, &ann, json!({"compact": {"v": false, "t": 9_999_999}}), 1000).unwrap();
    assert_eq!(all["compact"]["t"], json!(1000), "a future time is clamped to the server's now");
    assert_eq!(settings(&s, &ann).unwrap(), all, "what is read back is what the save answered");
}

#[test]
fn a_stored_value_todays_rule_refuses_counts_as_unset_for_that_setting_only() {
    // Slice 1 review L1: a later build tightens a rule, so an old stored value fails it.
    let s = store();
    let ann = person("ann");
    let area = json!({"scheme": {"v": "purple", "t": 500}, "compact": {"v": true, "t": 400}});
    replace_prefs(&s, "ann", &json!({"starred": ["f:1"], "settings": area}).as_object().unwrap().clone()).unwrap();
    let all = settings(&s, &ann).expect("one old value must not make every read fail");
    assert_eq!((all.get("scheme"), v(&all, "compact")), (None, json!(true)), "only that setting is unset: {all:?}");
    // Saving another setting works, and saving that one replaces it even with an older time.
    let all = set(&s, &ann, json!({"drive.view": {"v": "grid"}}), 1000).expect("other saves still work");
    assert_eq!(v(&all, "drive.view"), json!("grid"));
    let all = set(&s, &ann, json!({"scheme": {"v": "dark", "t": 100}}), 1000).expect("the refused value can be replaced");
    assert_eq!(v(&all, "scheme"), json!("dark"));
    assert_eq!(strings(&prefs_for_display(&s, "ann"), "starred"), vec!["f:1"], "stars kept");
}

#[test]
fn invisible_direction_characters_are_taken_out_of_the_author_name() {
    // Slice 1 review L2.
    let s = store();
    let ann = person("ann");
    let all = set(&s, &ann, json!({"author_name": {"v": "An\u{202E}n\u{200B} B\u{2066}ee\u{FEFF}"}}), 10).unwrap();
    assert_eq!(v(&all, "author_name"), json!("Ann Bee"), "{all:?}");
    // One already stored with them (an older build) counts as unset, never shown as is.
    replace_prefs(&s, "ann", &json!({"settings": {"author_name": {"v": "x\u{202E}y", "t": 5}}}).as_object().unwrap().clone()).unwrap();
    assert_eq!(settings(&s, &ann).unwrap().get("author_name"), None);
}

#[test]
fn the_zero_width_joiner_of_emoji_stays_in_the_author_name() {
    // Slice 2 review L-b: a joiner builds one emoji from several; direction marks still go.
    let s = store();
    let ann = person("ann");
    let all =
        set(&s, &ann, json!({"author_name": {"v": "Ann \u{1F469}\u{200D}\u{1F4BB}\u{200E}\u{200F}\u{202A}\u{202E}\u{2066}\u{2069}"}}), 10).unwrap();
    assert_eq!(v(&all, "author_name"), json!("Ann \u{1F469}\u{200D}\u{1F4BB}"), "{all:?}");
}

#[test]
fn a_save_without_a_time_in_the_same_millisecond_wins() {
    // Slice 1 review L5: two saves without t, same server millisecond: the second is newer.
    let s = store();
    let ann = person("ann");
    set(&s, &ann, json!({"drive.view": {"v": "grid"}}), 1000).unwrap();
    let all = set(&s, &ann, json!({"drive.view": {"v": "list"}}), 1000).unwrap();
    assert_eq!(v(&all, "drive.view"), json!("list"), "the later save must not be dropped");
    // A sent time that ties still keeps what is stored.
    let all = set(&s, &ann, json!({"drive.view": {"v": "grid", "t": 1000}}), 1000).unwrap();
    assert_eq!(v(&all, "drive.view"), json!("list"));
}

#[test]
fn unknown_or_bad_settings_are_refused_whole_and_nothing_is_saved() {
    let s = store();
    let ann = person("ann");
    set(&s, &ann, json!({"scheme": {"v": "dark", "t": 5}}), 1000).unwrap();
    let before = fs::read(prefs_path(&s, "ann")).unwrap();
    let bad = [
        json!({"Scheme": {"v": "dark"}}),
        json!({"../x": {"v": "dark"}}),
        json!({"secret": {"v": "x"}}),
        json!({("a".repeat(60)): {"v": true}}),
        json!({"scheme": {"v": "purple"}}),
        json!({"scheme": {"v": 1}}),
        json!({"scheme": "dark"}),
        json!({"scheme": {"t": 5}}),
        json!({"scheme": {"v": "dark", "extra": 1}}),
        json!({"scheme": {"v": "dark", "t": -1}}),
        json!({"scheme": {"v": "dark", "t": 1.5}}),
        json!({"drive.sort": {"v": "12a"}}),
        json!({"drive.grid": {"v": "113"}}),
        json!({"drive.hidden_columns": {"v": ["owner", "owner"]}}),
        json!({"drive.hidden_columns": {"v": ["password"]}}),
        json!({"spell": {"v": {"on": true, "lang": "fr"}}}),
        json!({"spell": {"v": {"on": true, "stash": "x"}}}),
        json!({"author_name": {"v": "x".repeat(101)}}),
        json!({"author_name": {"v": "a\u{0}b"}}),
        json!({"sheets.custom_colours": {"v": vec!["#123456"; 33]}}),
        // One good change with one bad one: the good one is not saved either.
        json!({"compact": {"v": true}, "nope": {"v": true}}),
        json!(["scheme"]),
    ];
    for b in bad {
        assert!(matches!(set(&s, &ann, b.clone(), 2000), Err(SettingsError::Refused(_))), "must be refused: {b}");
        assert_eq!(fs::read(prefs_path(&s, "ann")).unwrap(), before, "a refused save changed the file: {b}");
    }
    // The good shapes are taken.
    let ok = json!({"spell": {"v": {"on": true, "lang": "en-GB", "grammar": false}}, "drive.sort": {"v": "102"},
        "drive.grid": {"v": "012"}, "drive.hidden_columns": {"v": ["size", "owner"]}, "author_name": {"v": "Ann B"},
        "sheets.custom_colours": {"v": ["#A1B2C3"]}, "photos.order": {"v": "old"}});
    assert_eq!(set(&s, &ann, ok, 2000).unwrap().len(), 8);
}

#[test]
fn a_settings_area_over_the_limit_is_refused() {
    let s = store();
    let ann = person("ann");
    // Filled past the cap by hand (a name from a later build, kept but never sent).
    replace_prefs(
        &s,
        "ann",
        &json!({"starred": ["f:1"], "settings": {"later.thing": {"v": "x".repeat(17_000), "t": 1}}}).as_object().unwrap().clone(),
    )
    .unwrap();
    let before = fs::read(prefs_path(&s, "ann")).unwrap();
    assert!(matches!(set(&s, &ann, json!({"compact": {"v": true}}), 10), Err(SettingsError::Refused(_))));
    assert_eq!(fs::read(prefs_path(&s, "ann")).unwrap(), before, "nothing saved over the limit");
    assert!(!settings(&s, &ann).unwrap().contains_key("later.thing"), "unknown names are kept but not sent");
}

#[test]
fn damaged_or_unreadable_settings_are_never_read_as_empty_or_written_over() {
    let s = store();
    let ann = person("ann");
    // A damaged entry, and a settings area that is not an object: an error, file untouched.
    // (A well-formed entry whose value today's rule refuses is "unset" instead: see
    // `a_stored_value_todays_rule_refuses_counts_as_unset_for_that_setting_only`.)
    for area in [json!({"scheme": {"v": "dark"}}), json!({"scheme": {"v": "dark", "t": "1"}}), json!("junk")] {
        replace_prefs(&s, "ann", &json!({"starred": ["f:1"], "settings": area}).as_object().unwrap().clone()).unwrap();
        let before = fs::read(prefs_path(&s, "ann")).unwrap();
        assert!(matches!(settings(&s, &ann), Err(SettingsError::Unreadable(_))), "damaged must not read as empty: {area}");
        assert!(matches!(set(&s, &ann, json!({"compact": {"v": true}}), 10), Err(SettingsError::Unreadable(_))), "{area}");
        assert_eq!(fs::read(prefs_path(&s, "ann")).unwrap(), before, "a damaged area was written over: {area}");
    }
    // A whole file that is not JSON: reading is an error (not "nothing chosen").
    fs::write(prefs_path(&s, "ann"), b"{not json").unwrap();
    assert!(matches!(settings(&s, &ann), Err(SettingsError::Unreadable(_))), "a damaged file must not read as empty");
    // A read error while saving: nothing written, stars kept.
    replace_prefs(&s, "ann", &json!({"starred": ["f:1"]}).as_object().unwrap().clone()).unwrap();
    crate::store::fail_reads_after(&prefs_path(&s, "ann"), 0);
    let r = set(&s, &ann, json!({"compact": {"v": true}}), 10);
    crate::store::stop_failing_reads();
    assert!(matches!(r, Err(SettingsError::Unreadable(_))), "{r:?}");
    assert_eq!(strings(&prefs_for_display(&s, "ann"), "starred"), vec!["f:1"]);
    assert!(prefs_for_display(&s, "ann").get("settings").is_none(), "nothing saved after a read error");
    // A read error on GET: an error, never an empty answer.
    crate::store::fail_reads_after(&prefs_path(&s, "ann"), 0);
    let r = settings(&s, &ann);
    crate::store::stop_failing_reads();
    assert!(matches!(r, Err(SettingsError::Unreadable(_))), "{r:?}");
}

#[test]
fn the_older_colour_scheme_is_read_as_the_oldest_choice() {
    let s = store();
    let ann = person("ann");
    replace_prefs(&s, "ann", &json!({"appearance": "dark"}).as_object().unwrap().clone()).unwrap();
    assert_eq!(settings(&s, &ann).unwrap().get("scheme"), Some(&json!({"v": "dark", "t": 0})));
    assert_eq!(appearance(&s, &ann).as_deref(), Some("dark"));
    // Any later choice wins over it, a reset too; the old key is never written back.
    set(&s, &ann, json!({"scheme": {"v": null, "t": 1}}), 10).unwrap();
    assert_eq!(appearance(&s, &ann), None, "a reset beats the older choice");
    set_appearance(&s, &ann, "light").unwrap();
    assert_eq!(appearance(&s, &ann).as_deref(), Some("light"));
    assert_eq!(prefs_for_display(&s, "ann")["appearance"], json!("dark"), "the old key is left alone");
}

#[test]
fn settings_saved_at_once_with_stars_and_colours_all_survive() {
    let s = store();
    let ann = person("ann");
    for i in 0..30u64 {
        std::thread::scope(|t| {
            t.spawn(|| set_star(&s, &ann, &format!("f:{i}"), true).unwrap());
            t.spawn(|| set_colour(&s, &ann, &format!("d{i}"), "#00aa00").unwrap());
            t.spawn(|| set(&s, &ann, json!({"compact": {"v": i % 2 == 0, "t": i + 1}}), 1000).unwrap());
            t.spawn(|| set(&s, &ann, json!({"drive.sort": {"v": format!("{:03}", i), "t": i + 1}}), 1000).unwrap());
        });
        let all = settings(&s, &ann).unwrap();
        assert_eq!(v(&all, "drive.sort"), json!(format!("{:03}", i)), "round {i}: a setting was lost");
        assert_eq!(v(&all, "compact"), json!(i % 2 == 0), "round {i}");
        assert_eq!(strings(&prefs_for_display(&s, "ann"), "starred").len() as u64, i + 1, "round {i}: a star was lost");
    }
}
