use super::*;
use std::os::unix::fs::symlink;
use std::path::Path;

struct Fixture {
    store: Store,
    ann: User,
    bob: User,
}

impl Fixture {
    fn new() -> Self {
        let root = crate::testapp::temp_folder("starbase-mounts");
        fs::create_dir_all(&root).unwrap();
        let store = Store { root, keep: 2, spaces: true };
        let ann = auth::add_hashed(&store, "ann", "Ann", String::new()).unwrap();
        let bob = auth::add_hashed(&store, "bob", "Bob", String::new()).unwrap();
        Self { store, ann, bob }
    }

    fn directory(&self, path: &str) {
        fs::create_dir_all(self.store.full(path)).unwrap();
    }

    fn provision(&self, grants: Value) {
        self.store.save_json(&self.store.meta().join("mounts.json"), &grants).unwrap();
    }

    fn table(&self, targets: &[(&str, &str)]) -> MountTable {
        let root = fs::canonicalize(&self.store.root).unwrap();
        targets
            .iter()
            .map(|(target, source)| {
                (root.join(target), Some(Mount { device: b"8:1".to_vec(), source: PathBuf::from(source), fstype: b"ext4".to_vec() }))
            })
            .collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.store.root);
    }
}

#[test]
fn private_paths_without_live_grants_stay_hidden_even_from_admin_and_public_links() {
    use crate::sharing::{Access, Role};

    let f = Fixture::new();
    let folder = "bob/starbase-mounts/Library";
    f.directory(folder);
    let path = store::join(folder, "Photo.png");
    fs::write(f.store.full(&path), b"fixture").unwrap();
    // `walk` never enters an extra folder; an id comes from a lazy listing.
    let id = f.store.give_id(&path);
    assert_eq!(f.store.synced_index().unwrap().get(&id), Some(&path), "a private id survives a sync");

    for (auth, user) in [(true, Some(&f.ann)), (true, Some(&f.bob)), (false, None)] {
        let access = Access::new(&f.store, auth, user);
        assert_eq!(access.file_role(&id), Role::None);
        assert_eq!(access.folder_role(folder), Role::None);
        assert!(!access.file_listed(&id));
        assert!(!access.folder_listed(folder));
        assert!(!access.folder_ids.contains_key(folder));
    }

    crate::publiclink::update(&f.store, &id, &json!({"public": {"on": true, "password": "test fixture"}})).unwrap();
    let link = crate::publiclink::describe(&f.store, &id);
    let token = link["token"].as_str().unwrap();
    assert_eq!(crate::publiclink::serve(&f.store, token, "download", "").code, 404);
    assert_eq!(crate::publiclink::unlock(&f.store, token, "test fixture").code, 404);

    let no_auth = Store { root: f.store.root.clone(), keep: 2, spaces: false };
    assert_eq!(no_auth.synced_index().unwrap().get(&id), Some(&path));
    assert!(no_auth.path_of(&id).unwrap().is_none());
    assert!(!no_auth.no_links(folder));
    assert_eq!(crate::publiclink::serve(&no_auth, token, "download", "").code, 404);
}

#[test]
fn explicit_photo_scope_does_not_restrict_drive_and_fails_closed_when_lost() {
    use crate::sharing::{Access, Role};

    let f = Fixture::new();
    f.directory("ann/Library");
    fs::write(f.store.full("ann/Outside.png"), b"fixture").unwrap();
    let id = f.store.synced_index().unwrap().into_iter().find(|(_, p)| p == "ann/Outside.png").unwrap().0;
    let default = Access::new(&f.store, true, Some(&f.ann));
    assert!(default.photo_allowed(&f.store, "ann/Outside.png"));
    assert!(!default.photo_allowed(&f.store, "ann/starbase-mounts/Old Library/Photo.png"));

    set_with(&f.store, &f.ann, None, Some(PhotosChoice::Folder("Library".into())), &MountTable::new()).unwrap();
    let scoped = Access::new(&f.store, true, Some(&f.ann));
    assert!(scoped.photo_allowed(&f.store, "ann/Library/Inside.png"));
    assert!(!scoped.photo_allowed(&f.store, "ann/Library Other/Outside.png"));
    assert!(!scoped.photo_allowed(&f.store, "ann/Outside.png"));
    assert_eq!(scoped.file_role(&id), Role::Owner);

    fs::remove_dir(f.store.full("ann/Library")).unwrap();
    let lost = Access::new(&f.store, true, Some(&f.ann));
    assert!(!lost.photo_allowed(&f.store, "ann/Outside.png"));
    assert_eq!(lost.file_role(&id), Role::Owner);
}

#[test]
fn no_settings_means_legacy_roots_without_provisioning() {
    let f = Fixture::new();
    assert_eq!(roots(&f.store, &f.ann), Roots { my_files: Root::Available("ann".into()), photos: Root::Available("ann".into()) });
    assert!(choices(&f.store, &f.ann).is_empty());
    assert!(spaces::prefs_for_display(&f.store, "ann").get(KEY).is_none());
}

#[test]
fn only_assigned_live_mounts_in_the_account_space_are_offered() {
    let f = Fixture::new();
    let ann = account_key(&f.store, &f.ann).unwrap();
    let bob = account_key(&f.store, &f.bob).unwrap();
    assert_ne!(ann, bob);
    f.provision(json!({
        (ann): {
            "valid": "ann/starbase-mounts/Media", "wrong-account": "bob/starbase-mounts/BobFiles", "missing": "ann/starbase-mounts/Unplugged",
            "traversal": "ann/../bob", "absolute": "/ann/starbase-mounts/Media", "symbolic": "ann/starbase-mounts/Alias",
            "duplicate": "ann/starbase-mounts/Overlap", "prefix": "ann-other/Files",
            "account-root": "ann", "ordinary": "ann/Ordinary", "nested": "ann/starbase-mounts/Nested"
        },
        (bob): {"files": "bob/starbase-mounts/BobFiles"}
    }));
    for path in [
        "ann/starbase-mounts/Media",
        "ann/starbase-mounts/Unplugged",
        "ann/starbase-mounts/Overlap",
        "bob/starbase-mounts/BobFiles",
        "ann-other/Files",
        "ann/starbase-mounts/Nested",
        "ann/Ordinary",
    ] {
        f.directory(path);
    }
    symlink(f.store.full("ann/starbase-mounts/Media"), f.store.full("ann/starbase-mounts/Alias")).unwrap();
    let table = f.table(&[
        ("ann/starbase-mounts/Media", "/sources/media"),
        ("ann/starbase-mounts/Alias", "/sources/alias"),
        ("ann/starbase-mounts/Overlap", "/sources/bob/sub"),
        ("bob/starbase-mounts/BobFiles", "/sources/bob"),
        ("ann-other/Files", "/sources/other"),
        ("ann", "/sources/account"),
        ("ann/Ordinary", "/sources/ordinary"),
        ("ann/starbase-mounts/Nested", "/sources/nested"),
        ("ann/starbase-mounts/Nested/Child", "/sources/bob"),
    ]);
    let prefs = spaces::prefs_for_display(&f.store, "ann");
    // Card 116 step 3: a folder in another account's space, or one also given to someone else,
    // is fine once it is given to this account (one folder can go to several accounts).
    assert_eq!(
        choices_with(&f.store, &f.ann, prefs.get(KEY), &table),
        BTreeMap::from([
            ("duplicate".into(), "ann/starbase-mounts/Overlap".into()),
            ("valid".into(), "ann/starbase-mounts/Media".into()),
            ("wrong-account".into(), "bob/starbase-mounts/BobFiles".into()),
        ])
    );
    assert!(spaces::prefs_for_display(&f.store, "ann").get(SELECTION).is_none());
}

#[test]
fn a_folder_inside_an_assigned_mount_is_usable_but_not_unassigned_or_other_accounts() {
    let f = Fixture::new();
    let key = account_key(&f.store, &f.ann).unwrap();
    f.provision(json!({(key.as_str()): {"media": "ann/starbase-mounts/Media"}}));
    for path in ["ann/starbase-mounts/Media/Images/Avatars", "ann/starbase-mounts/Loose/Pics", "bob/starbase-mounts/BobFiles/Pics"] {
        f.directory(path);
    }
    let table = f.table(&[("ann/starbase-mounts/Media", "/media"), ("bob/starbase-mounts/BobFiles", "/bob")]);
    // Inside an own mount: Available, for the single-folder form and the lists alike.
    let inside = Some(PhotosChoice::Folder("starbase-mounts/Media/Images/Avatars".into()));
    let roots = set_with(&f.store, &f.ann, None, inside, &table).unwrap();
    assert_eq!(roots.photos, Root::Available("ann/starbase-mounts/Media/Images/Avatars".into()));
    let choices = choices_with(&f.store, &f.ann, spaces::prefs_for_display(&f.store, "ann").get(KEY), &table);
    assert!(reachable(&f.store, &f.ann, "ann/starbase-mounts/Media/Images/Avatars", &choices));
    assert!(photo_allows(Some(std::slice::from_ref(&roots.photos)), "ann/starbase-mounts/Media/Images/Avatars/me.jpg"));
    // An unassigned folder under starbase-mounts, or another account's: refused.
    for folder in ["starbase-mounts/Loose/Pics", "starbase-mounts/Loose", "../bob/starbase-mounts/BobFiles/Pics"] {
        assert!(set_with(&f.store, &f.ann, None, Some(PhotosChoice::Folder(folder.into())), &table).is_err(), "{folder}");
    }
    assert!(!reachable(&f.store, &f.ann, "ann/starbase-mounts/Loose/Pics", &choices));
    assert!(!reachable(&f.store, &f.ann, "bob/starbase-mounts/BobFiles/Pics", &choices));
    // Browsing the own space walks into the assigned mount only.
    fake_mount(&f.store, "ann/starbase-mounts/Media");
    assert_eq!(browse(&f.store, &f.ann, None, "starbase-mounts/Media/Images").unwrap(), ["Avatars"]);
    assert!(browse(&f.store, &f.ann, None, "starbase-mounts/Loose").is_err());
    assert!(browse(&f.store, &f.ann, None, "../bob/starbase-mounts/BobFiles").is_err());
}

#[test]
fn roots_are_saved_together_and_a_revoked_choice_never_falls_back() {
    let f = Fixture::new();
    let key = account_key(&f.store, &f.ann).unwrap();
    f.provision(json!({(key.as_str()): {"files": "ann/starbase-mounts/Files", "photos": "ann/starbase-mounts/Separate Photos"}}));
    for path in ["ann/starbase-mounts/Files/Family", "ann/starbase-mounts/Separate Photos", "bob/Family", "ann/starbase-mounts/Different Files"] {
        f.directory(path);
    }
    symlink(f.store.full("bob/Family"), f.store.full("ann/starbase-mounts/Files/Link")).unwrap();
    let table = f.table(&[
        ("ann/starbase-mounts/Files", "/files"),
        ("ann/starbase-mounts/Separate Photos", "/photos"),
        ("ann/starbase-mounts/Different Files", "/different"),
    ]);
    let my_files = Root::Available("ann/starbase-mounts/Files".into());
    assert_eq!(
        set_with(&f.store, &f.ann, Some("files"), Some(PhotosChoice::Folder("Family".into())), &table).unwrap(),
        Roots { my_files: my_files.clone(), photos: Root::Available("ann/starbase-mounts/Files/Family".into()) }
    );
    let before = spaces::prefs_for_display(&f.store, "ann");
    for path in ["../Separate Photos", "/bob/Family", "Link", "Missing"] {
        assert!(set_with(&f.store, &f.ann, Some("files"), Some(PhotosChoice::Folder(path.into())), &table).is_err(), "{path}");
        assert_eq!(spaces::prefs_for_display(&f.store, "ann"), before);
    }
    let separate = Some(PhotosChoice::Mount("photos".into()));
    let expected = Roots { my_files, photos: Root::Available("ann/starbase-mounts/Separate Photos".into()) };
    assert_eq!(set_with(&f.store, &f.ann, Some("files"), separate, &table).unwrap(), expected);

    let prefs = spaces::prefs_for_display(&f.store, "ann");
    let selected = &prefs[SELECTION];
    let available = choices_with(&f.store, &f.ann, prefs.get(KEY), &table);
    assert_eq!(resolve_saved(&f.store, &f.ann, selected, &available), expected);
    // Directories alone are insufficient: the chosen mounts are not real mounts, so Photos
    // fails closed. My files is always the account's own space (the mount is an added folder).
    assert_eq!(
        roots(&f.store, &f.ann),
        Roots { my_files: Root::Available("ann".into()), photos: Root::Unavailable },
        "directories alone are insufficient"
    );
    f.provision(json!({(key): {"files": "ann/starbase-mounts/Different Files", "photos": "ann/starbase-mounts/Separate Photos"}}));
    let changed = choices_with(&f.store, &f.ann, prefs.get(KEY), &table);
    assert_eq!(
        resolve_saved(&f.store, &f.ann, selected, &changed),
        Roots { my_files: Root::Unavailable, photos: Root::Available("ann/starbase-mounts/Separate Photos".into()) }
    );
}

#[test]
fn a_recreated_account_cannot_inherit_an_old_mount_grant() {
    let f = Fixture::new();
    let key = account_key(&f.store, &f.bob).unwrap();
    f.provision(json!({(key): {"files": "bob/starbase-mounts/Files"}}));
    auth::remove(&f.store, "bob").unwrap();
    spaces::retire(&f.store, "bob").unwrap();
    let bob = auth::add_hashed(&f.store, "bob", "New Bob", String::new()).unwrap();
    let key = spaces::prefs_for_display(&f.store, "bob").remove(KEY);
    assert!(key.is_none());
    assert!(choices_with(&f.store, &bob, key.as_ref(), &f.table(&[("bob/starbase-mounts/Files", "/private")])).is_empty());
}

#[test]
fn mountinfo_decodes_names_and_rejects_ambiguous_mountpoints() {
    let table = parse_mount_table(
        b"42 1 8:1 /from\\040here /data/ann/My\\040Files rw - ext4 /dev/root rw\n\
          43 1 8:2 /one /data/bob/Mount rw - ext4 /dev/one rw\n\
          44 1 8:3 /two /data/bob/Mount rw - ext4 /dev/two rw\n",
    );
    assert_eq!(table[Path::new("/data/ann/My Files")].as_ref().unwrap().source, Path::new("/from here"));
    assert!(table[Path::new("/data/bob/Mount")].is_none());
    assert_eq!(table[Path::new("/data/ann/My Files")].as_ref().unwrap().fstype, b"ext4");
    let nas = parse_mount_table(b"45 1 0:60 / /data/ann/starbase-mounts/Docs rw shared:7 - cifs //nas/documents rw\n");
    assert_eq!(nas[Path::new("/data/ann/starbase-mounts/Docs")].as_ref().unwrap().fstype, b"cifs");
}

#[test]
fn extra_folders_on_network_shares_default_out_of_backups_and_the_owner_can_switch() {
    let f = Fixture::new();
    let ann = account_key(&f.store, &f.ann).unwrap();
    let bob = account_key(&f.store, &f.bob).unwrap();
    f.provision(json!({
        (ann.clone()): {"docs": "ann/starbase-mounts/Docs", "media": "ann/starbase-mounts/Media", "plain": "ann/Ordinary"},
        (bob): {"nfs": "bob/starbase-mounts/Archive"}
    }));
    let root = fs::canonicalize(&f.store.root).unwrap();
    let mut table = f.table(&[("ann/starbase-mounts/Docs", "/docs"), ("ann/starbase-mounts/Media", "/media"), ("bob/starbase-mounts/Archive", "/a")]);
    table.get_mut(&root.join("ann/starbase-mounts/Docs")).unwrap().as_mut().unwrap().fstype = b"cifs".to_vec();
    table.get_mut(&root.join("bob/starbase-mounts/Archive")).unwrap().as_mut().unwrap().fstype = b"nfs4".to_vec();
    let seen = |table: &MountTable| -> Vec<(String, bool, &'static str)> {
        extra_folders_with(&f.store, table).into_iter().map(|x| (x.path, x.included, x.why)).collect()
    };
    assert_eq!(
        seen(&table),
        vec![
            ("ann/starbase-mounts/Docs".into(), false, "network"),
            ("ann/starbase-mounts/Media".into(), true, "local"),
            ("bob/starbase-mounts/Archive".into(), false, "network"),
        ],
        "ordinary folders are not extra folders"
    );
    let docs = set_backup_with(&f.store, "ann/starbase-mounts/Docs", true, &table).unwrap();
    assert_eq!((docs.account.as_str(), docs.name.as_str(), docs.included, docs.why, docs.network), ("ann", "Docs", true, "owner", true));
    let media = set_backup_with(&f.store, "ann/starbase-mounts/Media", false, &table).unwrap();
    assert_eq!((media.included, media.why), (false, "owner"));
    assert_eq!(set_backup_with(&f.store, "ann/Ordinary", false, &table).unwrap_err().kind(), io::ErrorKind::NotFound);
    assert_eq!(
        seen(&table),
        vec![
            ("ann/starbase-mounts/Docs".into(), true, "owner"),
            ("ann/starbase-mounts/Media".into(), false, "owner"),
            ("bob/starbase-mounts/Archive".into(), false, "network"),
        ]
    );
    // mounts.json keeps its plain string entries.
    assert_eq!(f.store.load_json(&f.store.meta().join("mounts.json"))[&ann]["docs"], "ann/starbase-mounts/Docs");
    assert_eq!(
        backup_excludes(&extra_folders_with(&f.store, &table)),
        vec![
            "!**/ann/starbase-mounts/Docs/.starbase-bin".to_string(),
            "!**/ann/starbase-mounts/Media".to_string(),
            "!**/bob/starbase-mounts/Archive".to_string()
        ]
    );
    let odd = ExtraFolder {
        path: "ann/starbase-mounts/a*[b]".into(),
        account: "ann".into(),
        name: "a*[b]".into(),
        network: true,
        included: false,
        why: "network",
    };
    assert_eq!(backup_excludes(&[odd]), vec![r"!**/ann/starbase-mounts/a\*\[b\]".to_string()]);
}

/// Adds a folder. "Only these folders" (PhotosOnly) switches Photos to that mode first.
fn add(f: &Fixture, user: &User, kind: Kind, path: &str) -> io::Result<LibraryPath> {
    if kind == Kind::PhotosOnly {
        set_photos_mode(&f.store, user, PhotosMode::Only).unwrap();
    }
    add_path_with(&f.store, user, kind, path, "", &MountTable::new())
}

#[test]
fn existing_single_root_accounts_keep_working_and_migrate_on_first_change() {
    let f = Fixture::new();
    f.directory("ann/Library");
    f.directory("ann/Other");
    // Nothing saved: My files is implicit, nothing is added, Photos looks in all of it; reading writes nothing.
    assert!(library_paths(&f.store, &f.ann, Kind::Photos).unwrap().is_empty());
    assert!(library_paths(&f.store, &f.ann, Kind::Drive).unwrap().is_empty());
    assert_eq!(photos_mode(&f.store, &f.ann), PhotosMode::All);
    assert!(spaces::prefs_for_display(&f.store, "ann").get(PATHS).is_none());
    assert_eq!(photo_scope(&f.store, &f.ann), None);
    // A saved single Photos folder (old form) becomes "only these folders".
    set_with(&f.store, &f.ann, None, Some(PhotosChoice::Folder("Library".into())), &MountTable::new()).unwrap();
    let scope_before = face_model(&f.store, Some(&f.ann), "m");
    // The old PUT form no longer changes the face scope (it was the plain model before).
    assert_eq!(scope_before, "m");
    assert_eq!(photos_mode(&f.store, &f.ann), PhotosMode::Only);
    add(&f, &f.ann, Kind::PhotosOnly, "ann/Other").unwrap();
    let photos: Vec<_> = library_paths(&f.store, &f.ann, Kind::PhotosOnly).unwrap().into_iter().map(|(e, _)| e.path).collect();
    assert_eq!(photos, ["ann/Library", "ann/Other"]);
    assert!(library_paths(&f.store, &f.ann, Kind::Drive).unwrap().is_empty(), "My files is never a Drive entry");
    assert_eq!(spaces::prefs_for_display(&f.store, "ann")[PATHS]["version"], json!(2));
    // The face scope is the one used before the lists existed, and did not change.
    assert_eq!(face_model(&f.store, Some(&f.ann), "m"), scope_before);
    assert!(photo_allows(photo_scope(&f.store, &f.ann).as_deref(), "ann/Other/x.jpg"));
    assert!(!photo_allows(photo_scope(&f.store, &f.ann).as_deref(), "ann/Else/x.jpg"));
    // An account that never chose anything keeps the plain model, before and after adding.
    assert_eq!(face_model(&f.store, Some(&f.bob), "m"), "m");
    f.directory("bob/Pics");
    add(&f, &f.bob, Kind::PhotosOnly, "bob/Pics").unwrap();
    assert_eq!(face_model(&f.store, Some(&f.bob), "m"), "m");
}

fn entry(id: &str, path: &str, label: &str) -> Value {
    json!({"id": id, "path": path, "label": label})
}

fn paths(f: &Fixture, user: &User, kind: Kind, table: &MountTable) -> Vec<(String, String, bool)> {
    library_paths_with(&f.store, user, kind, table).into_iter().map(|(e, r)| (e.id, e.label, r != Root::Unavailable)).collect()
}

/// Card 170 prod bug: upgrading a version-1 Drive list drops the account's own space (My files
/// holds it); My files must stay the account's own space, never the first added folder.
#[test]
fn upgraded_lists_keep_my_files_as_the_own_space_and_keep_added_mounts() {
    let f = Fixture::new();
    let mount = "ann/starbase-mounts/Other Files";
    f.directory(mount);
    let key = account_key(&f.store, &f.ann).unwrap();
    f.provision(json!({ (key.as_str()): {"other": mount} }));
    let table = f.table(&[(mount, "/srv/other")]);
    let mut prefs = spaces::prefs_for_display(&f.store, "ann");
    prefs.insert(
        PATHS.into(),
        json!({"drive": [entry("main", "ann", ""), entry("d1", mount, "Other Files")], "photos": [entry("main", "ann", "")], "face_scope": "k"}),
    );
    spaces::replace_prefs(&f.store, "ann", &prefs).unwrap();
    let current = configured_roots(&f.store, &f.ann).unwrap();
    assert_eq!(current.my_files, Root::Available("ann".into()), "My files is the own space after the upgrade");
    assert_eq!(current.photos, Root::Available("ann".into()));
    assert_eq!(roots(&f.store, &f.ann).my_files, Root::Available("ann".into()));
    assert_eq!(paths(&f, &f.ann, Kind::Drive, &table), [("d1".into(), "Other Files".into(), true)], "the added mount stays");
    // Writing the upgrade (any change) keeps both.
    let _ = materialise(&f.store, &f.ann, &spaces::prefs_for_display(&f.store, "ann"));
    assert_eq!(configured_roots(&f.store, &f.ann).unwrap().my_files, Root::Available("ann".into()));

    // A legacy single-root account whose My files was a mount: the mount becomes an added
    // Drive folder (not lost) and My files is the own space.
    let mut prefs = spaces::prefs_for_display(&f.store, "bob");
    let bob_mount = "bob/starbase-mounts/Media";
    f.directory(bob_mount);
    let bob_key = account_key(&f.store, &f.bob).unwrap();
    f.provision(json!({ (key.as_str()): {"other": mount}, (bob_key.as_str()): {"media": bob_mount} }));
    prefs.insert(SELECTION.into(), json!({"my_files": {"id": "media", "path": bob_mount}}));
    spaces::replace_prefs(&f.store, "bob", &prefs).unwrap();
    let bob_table = f.table(&[(bob_mount, "/srv/media")]);
    assert_eq!(configured_roots(&f.store, &f.bob).unwrap().my_files, Root::Available("bob".into()));
    let drive: Vec<_> = library_paths_with(&f.store, &f.bob, Kind::Drive, &bob_table).into_iter().map(|(e, _)| e.path).collect();
    assert_eq!(drive, [bob_mount], "the old My files mount is kept as an added folder");
}

/// Card 170 "Migration": every row of the table, on lists saved before version 2.
#[test]
fn version_one_lists_migrate_row_by_row_and_other_accounts_are_untouched() {
    let f = Fixture::new();
    let mount = "ann/starbase-mounts/Media";
    for d in [mount, "ann/Docs", "ann/Pics", "ann/More", "bob/Pics"] {
        f.directory(d);
    }
    let key = account_key(&f.store, &f.ann).unwrap();
    f.provision(json!({ (key.as_str()): {"media": mount} }));
    let table = f.table(&[(mount, "/srv/media")]);
    let save = |user: &str, lists: Value| {
        let mut prefs = spaces::prefs_for_display(&f.store, user);
        prefs.insert(PATHS.into(), lists);
        spaces::replace_prefs(&f.store, user, &prefs).unwrap();
    };
    let bob_lists = json!({"drive": [entry("b1", "bob", "")], "photos": [entry("b2", "bob/Pics", "Mine")], "face_scope": "x"});
    save("bob", bob_lists.clone());
    // Drive [own space, mount, a folder inside My files]; Photos [own space, mount].
    save(
        "ann",
        json!({
            "drive": [entry("d0", "ann", ""), entry("d1", mount, "Media"), entry("d2", "ann/Docs", "")],
            "photos": [entry("p0", "ann", ""), entry("p1", mount, "")],
            "face_scope": "keep",
        }),
    );
    assert_eq!(paths(&f, &f.ann, Kind::Drive, &table), [("d1".into(), "Media".into(), true)], "own space and folders inside it dropped, mount kept");
    assert_eq!(paths(&f, &f.ann, Kind::Photos, &table), [("p1".into(), String::new(), true)]);
    assert_eq!(photos_mode(&f.store, &f.ann), PhotosMode::All);
    assert!(library_paths_with(&f.store, &f.ann, Kind::PhotosOnly, &table).is_empty());
    // Pictures-only (folders inside My files): "only", same folders and labels, a vanished one kept as unavailable.
    save(
        "ann",
        json!({
            "drive": [entry("d0", "ann", "")],
            "photos": [entry("p1", mount, ""), entry("p2", "ann/Pics", "Holiday"), entry("p3", "ann/Gone", ""), entry("p4", "ann/More", "")],
            "face_scope": "keep",
        }),
    );
    assert_eq!(photos_mode(&f.store, &f.ann), PhotosMode::Only);
    assert_eq!(
        paths(&f, &f.ann, Kind::PhotosOnly, &table),
        [("p2".into(), "Holiday".into(), true), ("p3".into(), String::new(), false), ("p4".into(), String::new(), true)]
    );
    assert_eq!(paths(&f, &f.ann, Kind::Photos, &table), [("p1".into(), String::new(), true)], "mount stays added, order kept");
    assert!(paths(&f, &f.ann, Kind::Drive, &table).is_empty());
    // Reading changed nothing; the first write stores version 2 and keeps the face scope.
    assert!(spaces::prefs_for_display(&f.store, "ann")[PATHS].get("version").is_none());
    set_photos_mode(&f.store, &f.ann, PhotosMode::Only).unwrap();
    let stored = spaces::prefs_for_display(&f.store, "ann")[PATHS].clone();
    assert_eq!((stored["version"].clone(), stored["face_scope"].clone()), (json!(2), json!("keep")));
    assert_eq!(stored["photos_only"].as_array().map(Vec::len), Some(3));
    assert_eq!(face_model(&f.store, Some(&f.ann), "m"), "m:keep");
    // Mount-only Photos (nothing inside My files) keeps covering only the mount.
    save("ann", json!({"drive": [], "photos": [entry("p1", mount, "")]}));
    assert_eq!(photos_mode(&f.store, &f.ann), PhotosMode::Only);
    assert!(!photo_allows(photo_scope(&f.store, &f.ann).as_deref(), "ann/Pics/a.jpg"));
    // Bob was never touched.
    assert_eq!(spaces::prefs_for_display(&f.store, "bob")[PATHS], bob_lists);
}

#[test]
fn nested_adds_are_refused_with_the_exact_sentence_and_containing_adds_need_confirming() {
    let f = Fixture::new();
    let mount = "ann/starbase-mounts/Media";
    for d in ["ann/starbase-mounts/Media/Tax/2026", "ann/starbase-mounts/Media/Old", "ann/Pics/Holiday", "bob/Secret"] {
        f.directory(d);
    }
    let key = account_key(&f.store, &f.ann).unwrap();
    f.provision(json!({ (key.as_str()): {"media": mount} }));
    let table = f.table(&[(mount, "/srv/media")]);
    let opts = |path, remove_inside| Add { path, label: "", remove_inside, ..Add::default() };
    let tax = add_path_with(&f.store, &f.ann, Kind::Drive, &format!("{mount}/Tax"), "Tax 2026", &table).unwrap();
    let old = add_path_with(&f.store, &f.ann, Kind::Drive, &format!("{mount}/Old"), "", &table).unwrap();
    // Inside a listed one: refused, naming it by label (or folder name), with its id.
    let e = add_path_with(&f.store, &f.ann, Kind::Drive, &format!("{mount}/Tax/2026"), "", &table).unwrap_err();
    assert_eq!((e.kind(), e.to_string()), (io::ErrorKind::InvalidInput, "This is already in Folders, inside Tax 2026.".to_string()));
    assert_eq!(refusal(&e).and_then(|r| r.inside.clone()), Some(tax.id.clone()));
    let e = add_path_with(&f.store, &f.ann, Kind::Drive, &format!("{mount}/Old"), "", &table).unwrap_err();
    assert_eq!(e.to_string(), "This folder is already in Folders.");
    // Containing two listed ones: 409 listing them, the list unchanged.
    let before = paths(&f, &f.ann, Kind::Drive, &table);
    let e = add_path_full(&f.store, &f.ann, Kind::Drive, opts(mount, false), &table).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(refusal(&e).map(|r| r.would_remove.clone()), Some(vec![tax.clone(), old.clone()]));
    assert_eq!(paths(&f, &f.ann, Kind::Drive, &table), before);
    // Confirmed: one write removes both and adds the new one; the reply lists them with their places.
    let done = add_path_full(&f.store, &f.ann, Kind::Drive, opts(mount, true), &table).unwrap();
    assert_eq!(done.removed, vec![(0, tax.clone()), (1, old.clone())]);
    assert_eq!(library_paths_with(&f.store, &f.ann, Kind::Drive, &table).len(), 1);
    // Undo: delete the new one, add each removed one back with its id and place.
    remove_path(&f.store, &f.ann, Kind::Drive, &done.entry.id).unwrap();
    for (at, e) in &done.removed {
        add_path_full(
            &f.store,
            &f.ann,
            Kind::Drive,
            Add { path: &e.path, label: &e.label, id: Some(&e.id), at: Some(*at), ..Add::default() },
            &table,
        )
        .unwrap();
    }
    assert_eq!(paths(&f, &f.ann, Kind::Drive, &table), before, "Undo restores ids, labels and order");
    // Photos "only these folders": the same rules inside My files.
    set_photos_mode(&f.store, &f.ann, PhotosMode::Only).unwrap();
    let holiday = add_path_with(&f.store, &f.ann, Kind::PhotosOnly, "ann/Pics/Holiday", "", &table).unwrap();
    let e = add_path_full(&f.store, &f.ann, Kind::PhotosOnly, opts("ann/Pics", false), &table).unwrap_err();
    assert_eq!(refusal(&e).map(|r| r.would_remove.clone()), Some(vec![holiday.clone()]));
    add_path_full(&f.store, &f.ann, Kind::PhotosOnly, opts("ann/Pics", true), &table).unwrap();
    let e = add_path_with(&f.store, &f.ann, Kind::PhotosOnly, "ann/Pics/Holiday", "", &table).unwrap_err();
    assert_eq!(e.to_string(), "This is already in Folders, inside Pics.");
    assert!(add_path_with(&f.store, &f.ann, Kind::PhotosOnly, "ann", "", &table).is_err(), "My files itself is the 'all' mode");
    assert!(add_path_with(&f.store, &f.ann, Kind::PhotosOnly, mount, "", &table).is_err(), "only folders inside My files");
    // The owner adding another account's folder: inside Everyone's files. Others: not theirs at all.
    let mut boss = f.ann.clone();
    boss.owner = true;
    let e = add_path_with(&f.store, &boss, Kind::Drive, "bob/Secret", "", &table).unwrap_err();
    assert_eq!(e.to_string(), "This is already in Folders, inside Everyone's files.");
    assert_eq!(refusal(&e).and_then(|r| r.inside.as_deref()), Some("everyone"));
    let mut plain = f.ann.clone();
    plain.owner = false;
    let e = add_path_with(&f.store, &plain, Kind::Drive, "bob/Secret", "", &table).unwrap_err();
    assert!(refusal(&e).is_none() && e.kind() == io::ErrorKind::InvalidInput, "{e}");
    assert!(add_path_with(&f.store, &boss, Kind::Drive, &format!("{mount}/../../../bob/Secret"), "", &table).is_err());
    // Bob's lists were never written.
    assert!(spaces::prefs_for_display(&f.store, "bob").get(PATHS).is_none());
}

#[test]
fn each_list_holds_at_most_max_paths() {
    let f = Fixture::new();
    set_photos_mode(&f.store, &f.ann, PhotosMode::Only).unwrap();
    for n in 0..=MAX_PATHS {
        f.directory(&format!("ann/F{n}"));
    }
    for n in 0..MAX_PATHS {
        add_path_with(&f.store, &f.ann, Kind::PhotosOnly, &format!("ann/F{n}"), "", &MountTable::new()).unwrap();
    }
    let e = add_path_with(&f.store, &f.ann, Kind::PhotosOnly, &format!("ann/F{MAX_PATHS}"), "", &MountTable::new()).unwrap_err();
    assert_eq!(e.to_string(), "That is too many folders.");
    assert_eq!(library_paths(&f.store, &f.ann, Kind::PhotosOnly).unwrap().len(), MAX_PATHS);
    // Switching back to all of My files keeps the list for later.
    set_photos_mode(&f.store, &f.ann, PhotosMode::All).unwrap();
    assert_eq!(photo_scope(&f.store, &f.ann), None);
    assert_eq!(library_paths(&f.store, &f.ann, Kind::PhotosOnly).unwrap().len(), MAX_PATHS);
}

/// Ann's lists (Photos picks A and B, "only these folders", a face scope from the old form),
/// and the path of her settings file.
fn lists_with_a_face_scope(f: &Fixture) -> std::path::PathBuf {
    for d in ["ann/A", "ann/B", "ann/C"] {
        f.directory(d);
    }
    set_with(&f.store, &f.ann, None, Some(PhotosChoice::Folder("A".into())), &MountTable::new()).unwrap();
    let mut prefs = spaces::prefs_for_display(&f.store, "ann");
    prefs.remove(PATHS);
    spaces::replace_prefs(&f.store, "ann", &prefs).unwrap();
    add(f, &f.ann, Kind::PhotosOnly, "ann/B").unwrap();
    let lists = &spaces::prefs_for_display(&f.store, "ann")[PATHS];
    assert!(lists["face_scope"].is_string(), "set-up: a face scope is saved");
    assert_eq!(lists["photos_only"].as_array().map(Vec::len), Some(2), "set-up: two Photos picks");
    f.store.meta().join("people").join("ann.json")
}

/// Review round 2 blocker: a read error while adding a Photos folder saves nothing. Before,
/// the lists came from a lossy read outside the lock, so the default lists replaced hers.
#[test]
fn a_read_error_while_adding_a_photos_folder_keeps_the_lists() {
    let f = Fixture::new();
    let file = lists_with_a_face_scope(&f);
    let was = fs::read(&file).unwrap();
    let lists = spaces::prefs_for_display(&f.store, "ann")[PATHS].clone();
    crate::store::fail_next_read(&file);
    let added = add_path_with(&f.store, &f.ann, Kind::PhotosOnly, "ann/C", "", &MountTable::new());
    crate::store::stop_failing_reads();
    assert_eq!(fs::read(&file).unwrap(), was, "a read error while adding a Photos folder leaves the file untouched");
    assert!(added.is_err(), "a read error while adding a Photos folder is an error");
    assert_eq!(spaces::prefs_for_display(&f.store, "ann")[PATHS], lists, "picks, mode and face scope are intact");
    add(&f, &f.ann, Kind::PhotosOnly, "ann/C").unwrap();
    let now = &spaces::prefs_for_display(&f.store, "ann")[PATHS];
    assert_eq!(now["photos_only"].as_array().map(Vec::len), Some(3), "the next add keeps both picks");
    assert_eq!(now["face_scope"], lists["face_scope"], "and the face scope");
}

/// The same for the single-root form (set_in): reads after the locked one fail, and the face
/// scope and the picks' names are still what the file held.
#[test]
fn a_read_error_while_setting_the_old_form_keeps_the_face_scope() {
    let f = Fixture::new();
    let file = lists_with_a_face_scope(&f);
    let scope = spaces::prefs_for_display(&f.store, "ann")[PATHS]["face_scope"].clone();
    crate::store::fail_reads_after(&file, 1);
    let set = set_with(&f.store, &f.ann, None, Some(PhotosChoice::Folder("C".into())), &MountTable::new());
    crate::store::stop_failing_reads();
    let lists = &spaces::prefs_for_display(&f.store, "ann")[PATHS];
    assert_eq!(lists["face_scope"], scope, "a read error while setting Photos keeps the face scope (named faces stay found)");
    if set.is_ok() {
        assert_eq!(lists["photos"][0]["path"], json!("ann/C"), "the setting saved is the one asked for");
    }
}

#[test]
fn face_scope_ignores_which_paths_are_listed() {
    let f = Fixture::new();
    f.directory("ann/A");
    f.directory("ann/B");
    set_with(&f.store, &f.ann, None, Some(PhotosChoice::Folder("A".into())), &MountTable::new()).unwrap();
    // An account saved before lists existed: a selection and no list.
    let mut prefs = spaces::prefs_for_display(&f.store, "ann");
    prefs.remove(PATHS);
    spaces::replace_prefs(&f.store, "ann", &prefs).unwrap();
    let first = face_model(&f.store, Some(&f.ann), "m");
    let b = add(&f, &f.ann, Kind::PhotosOnly, "ann/B").unwrap();
    assert_eq!(face_model(&f.store, Some(&f.ann), "m"), first);
    remove_path(&f.store, &f.ann, Kind::PhotosOnly, &b.id).unwrap();
    assert_eq!(face_model(&f.store, Some(&f.ann), "m"), first);
    add(&f, &f.ann, Kind::PhotosOnly, "ann/B").unwrap();
    assert_eq!(face_model(&f.store, Some(&f.ann), "m"), first);
    assert_ne!(face_model(&f.store, Some(&f.bob), "m"), first);
}

#[test]
fn overlapping_traversing_linked_and_foreign_paths_are_refused() {
    let f = Fixture::new();
    for d in ["ann/Pics/Holiday", "ann/Docs", "bob/Secret", "ann/starbase-mounts/Lib"] {
        f.directory(d);
    }
    symlink(f.store.full("bob/Secret"), f.store.full("ann/Link")).unwrap();
    fs::write(f.store.full("ann/file.txt"), b"x").unwrap();
    add(&f, &f.ann, Kind::PhotosOnly, "ann/Pics").unwrap();
    for bad in [
        "ann/Pics",
        "ann/Pics/Holiday",
        "ann",
        "ann/../bob/Secret",
        "../bob",
        "bob/Secret",
        "ann/Link",
        "ann/file.txt",
        "ann/Missing",
        "",
        "/",
        "ann/Docs\n",
        "ann/starbase-mounts",
        "ann/starbase-mounts/Lib",
    ] {
        assert!(add(&f, &f.ann, Kind::PhotosOnly, bad).is_err(), "{bad:?} should be refused");
    }
    // Drive and Photos' added list refuse anything inside My files, with the exact sentence.
    for kind in [Kind::Drive, Kind::Photos] {
        let e = add(&f, &f.ann, kind, "ann/Pics").unwrap_err();
        assert_eq!(e.to_string(), "This is already in Folders, inside My files.");
        assert_eq!(refusal(&e).and_then(|r| r.inside.as_deref()), Some("me"));
        for bad in ["ann", "ann/../bob/Secret", "../bob", "ann/Link", "ann/starbase-mounts/Lib"] {
            assert!(add(&f, &f.ann, kind, bad).is_err(), "{bad:?} should be refused");
        }
    }
    assert_eq!(library_paths(&f.store, &f.ann, Kind::PhotosOnly).unwrap().len(), 1);
}

#[test]
fn a_user_cannot_add_another_accounts_folder_or_mount() {
    let f = Fixture::new();
    let mount = "bob/starbase-mounts/Photos";
    f.directory(mount);
    f.directory("ann/starbase-mounts/Own");
    f.provision(json!({}));
    let (ann_key, bob_key) = (account_key(&f.store, &f.ann).unwrap(), account_key(&f.store, &f.bob).unwrap());
    f.provision(json!({ann_key: {"own": "ann/starbase-mounts/Own"}, bob_key: {"photos": mount}}));
    let table = f.table(&[("ann/starbase-mounts/Own", "/srv/a"), (mount, "/srv/b")]);
    let try_add = |user: &User, path: &str| add_path_with(&f.store, user, Kind::Photos, path, "", &table);
    assert!(try_add(&f.ann, mount).is_err(), "A must not add B's mount");
    assert!(try_add(&f.ann, "bob").is_err(), "A must not add B's space");
    assert!(try_add(&f.ann, &format!("{mount}/..")).is_err());
    // Her own assigned mount works; a private folder that is not assigned does not.
    f.directory("ann/starbase-mounts/Unassigned");
    assert!(try_add(&f.ann, "ann/starbase-mounts/Unassigned").is_err());
    let own = try_add(&f.ann, "ann/starbase-mounts/Own").unwrap();
    let bobs = try_add(&f.bob, mount).unwrap();
    assert_eq!(bobs.path, mount);
    // Ann cannot edit or remove Bob's entry: lists are per account, ids do not cross.
    assert!(remove_path(&f.store, &f.ann, Kind::Photos, &bobs.id).is_err());
    assert!(update_path(&f.store, &f.ann, Kind::Photos, &bobs.id, None, Some("mine")).is_err());
    assert_eq!(library_paths_with(&f.store, &f.bob, Kind::Photos, &table).len(), 1);
    // Private mount content is allowed only through the mount root, not through the space root
    // ("all of My files" + the added mount).
    assert_eq!(photos_mode(&f.store, &f.ann), PhotosMode::All);
    let mut scope = vec![Root::Available("ann".into())];
    scope.extend(paths_with(&f.store, &f.ann, Kind::Photos, &saved_paths(&f.store, &f.ann).unwrap(), &table).into_iter().map(|(_, root)| root));
    assert!(photo_allows(Some(&scope), "ann/Pics/x.jpg"));
    assert!(photo_allows(Some(&scope), "ann/starbase-mounts/Own/x.jpg"));
    assert!(!photo_allows(Some(&scope), "ann/starbase-mounts/Unassigned/x.jpg"));
    let _ = own;
}

#[test]
fn removing_a_path_only_edits_the_list() {
    let f = Fixture::new();
    f.directory("ann/Pics");
    let file = f.store.full("ann/Pics/a.jpg");
    fs::write(&file, b"x").unwrap();
    let entry = add(&f, &f.ann, Kind::PhotosOnly, "ann/Pics").unwrap();
    let scope = photo_scope(&f.store, &f.ann).unwrap_or_default();
    assert!(photo_allows(Some(&scope), "ann/Pics/a.jpg"));
    remove_path(&f.store, &f.ann, Kind::PhotosOnly, &entry.id).unwrap();
    assert!(file.exists());
    assert!(!photo_allows(photo_scope(&f.store, &f.ann).as_deref(), "ann/Pics/a.jpg"), "an empty list covers nothing");
    assert!(remove_path(&f.store, &f.ann, Kind::PhotosOnly, &entry.id).is_err());
    add(&f, &f.ann, Kind::PhotosOnly, "ann/Pics").unwrap();
    assert!(photo_allows(photo_scope(&f.store, &f.ann).as_deref(), "ann/Pics/a.jpg"));
    // A rename of a folder and a label edit.
    f.directory("ann/Pics2");
    let id = library_paths(&f.store, &f.ann, Kind::PhotosOnly).unwrap()[0].0.id.clone();
    let e = update_path(&f.store, &f.ann, Kind::PhotosOnly, &id, Some("ann/Pics2"), Some("  Holiday ")).unwrap();
    assert_eq!((e.path.as_str(), e.label.as_str()), ("ann/Pics2", "Holiday"));
    assert!(update_path(&f.store, &f.ann, Kind::PhotosOnly, &id, None, Some(&"x".repeat(81))).is_err());
}

#[test]
fn a_vanished_folder_is_listed_as_unavailable_and_covers_nothing() {
    let f = Fixture::new();
    f.directory("ann/Pics");
    add(&f, &f.ann, Kind::PhotosOnly, "ann/Pics").unwrap();
    fs::remove_dir(f.store.full("ann/Pics")).unwrap();
    assert_eq!(library_paths(&f.store, &f.ann, Kind::PhotosOnly).unwrap()[0].1, Root::Unavailable);
    assert!(!photo_allows(photo_scope(&f.store, &f.ann).as_deref(), "ann/Pics/a.jpg"));
}

#[test]
fn first_change_while_the_old_library_is_unavailable_keeps_its_faces() {
    let f = Fixture::new();
    f.directory("ann/Lib");
    f.directory("ann/Other");
    let ann_key = account_key(&f.store, &f.ann).unwrap();
    set_with(&f.store, &f.ann, None, Some(PhotosChoice::Folder("Lib".into())), &MountTable::new()).unwrap();
    // Undo the list the PUT wrote, to model an account saved before lists existed.
    let mut prefs = spaces::prefs_for_display(&f.store, "ann");
    prefs.remove(PATHS);
    spaces::replace_prefs(&f.store, "ann", &prefs).unwrap();
    let before = face_model(&f.store, Some(&f.ann), "m");
    assert!(before.starts_with("m:"), "{before} {ann_key}");
    fs::remove_dir(f.store.full("ann/Lib")).unwrap();
    set_photos_mode(&f.store, &f.ann, PhotosMode::Only).unwrap();
    assert_eq!(face_model(&f.store, Some(&f.ann), "m"), before);
    // Unavailable entries are kept (A11), and come back with their folder.
    let photos = library_paths(&f.store, &f.ann, Kind::PhotosOnly).unwrap();
    assert_eq!((photos[0].0.path.as_str(), &photos[0].1), ("ann/Lib", &Root::Unavailable));
    f.directory("ann/Lib");
    assert_eq!(library_paths(&f.store, &f.ann, Kind::PhotosOnly).unwrap()[0].1, Root::Available("ann/Lib".into()));
}

#[test]
fn the_old_put_form_keeps_the_face_scope_of_an_account_without_lists() {
    let f = Fixture::new();
    f.directory("ann/Lib");
    assert_eq!(face_model(&f.store, Some(&f.ann), "m"), "m");
    set_with(&f.store, &f.ann, None, Some(PhotosChoice::Folder("Lib".into())), &MountTable::new()).unwrap();
    assert_eq!(face_model(&f.store, Some(&f.ann), "m"), "m");
    set_with(&f.store, &f.ann, None, None, &MountTable::new()).unwrap();
    assert_eq!(face_model(&f.store, Some(&f.ann), "m"), "m");
}

#[test]
fn a_drive_only_change_leaves_photos_scope_unset() {
    let f = Fixture::new();
    f.directory("ann/Docs");
    assert_eq!(photo_scope(&f.store, &f.ann), None);
    // A first change (it writes the lists) that leaves Photos on all of My files.
    set_photos_mode(&f.store, &f.ann, PhotosMode::All).unwrap();
    assert!(spaces::prefs_for_display(&f.store, "ann").get(PATHS).is_some());
    // None: pictures other people shared with ann (outside ann/) are still covered.
    assert_eq!(photo_scope(&f.store, &f.ann), None);
    assert!(photo_allows(photo_scope(&f.store, &f.ann).as_deref(), "bob/Shared/x.jpg"));
}
/// #146 live bug check: on the server every extra folder AND the files folder itself are
/// bind mounts of one network share, so they all report the same device. A folder picked
/// inside one of them must still count as the account's own, and be listed and in scope.
#[test]
fn same_device_bind_mounts_still_count_as_the_accounts_folders() {
    let f = Fixture::new();
    let picked = "ann/starbase-mounts/Media/Images/Avatars & Profile Pics";
    f.directory("ann/Photos");
    f.directory(picked);
    f.directory("ann/starbase-mounts/Other Files");
    let key = account_key(&f.store, &f.ann).unwrap();
    f.provision(json!({ (key.as_str()): { "Media": "ann/starbase-mounts/Media", "Other-Files": "ann/starbase-mounts/Other Files" } }));
    let root = fs::canonicalize(&f.store.root).unwrap();
    let line = |id: u32, parent: u32, source: &str, target: &Path| {
        format!(
            "{id} {parent} 0:112 {} {} rw,relatime - cifs //nas/documents rw\n",
            source.replace(' ', "\\040"),
            target.display().to_string().replace(' ', "\\040")
        )
    };
    let info = [
        line(10, 1, "/James/Starbase", &root),
        line(11, 10, "/James/Media", &root.join("ann/starbase-mounts/Media")),
        line(12, 10, "/James/Other Files", &root.join("ann/starbase-mounts/Other Files")),
    ]
    .concat();
    let table = parse_mount_table(info.as_bytes());
    let mine = choices_with(&f.store, &f.ann, spaces::prefs_for_display(&f.store, "ann").get(KEY), &table);
    assert_eq!(mine.len(), 2, "both extra folders found: {mine:?}");
    set_photos_mode(&f.store, &f.ann, PhotosMode::Only).unwrap();
    add_path_with(&f.store, &f.ann, Kind::PhotosOnly, "ann/Photos", "", &table).unwrap();
    add_path_with(&f.store, &f.ann, Kind::Photos, picked, "", &table).unwrap();
    let listed = library_paths_with(&f.store, &f.ann, Kind::Photos, &table);
    assert!(listed.iter().any(|(p, r)| p.path == picked && *r == Root::Available(picked.to_string())), "picked folder listed: {listed:?}");
    let scope: Vec<Root> = listed.into_iter().map(|(_, r)| r).collect();
    assert!(photo_allows(Some(&scope), &format!("{picked}/me.jpg")), "library shows its pictures");
}

#[test]
fn a_server_folder_given_to_a_second_account_can_be_browsed_and_used_for_photos() {
    use crate::sharing::{Access, Role};

    let f = Fixture::new();
    let root = "ann/starbase-mounts/Shared";
    f.directory(&store::join(root, "Pics"));
    fake_mount(&f.store, root);
    let picture = store::join(root, "Pics/Photo.png");
    fs::write(f.store.full(&picture), b"fixture").unwrap();
    let id = f.store.give_id(&picture);
    give_folder(&f.store, root, "change", "owner", Some("ann")).unwrap();
    give_folder(&f.store, root, "change", "owner", Some("bob")).unwrap();

    // Drive: bob can open the folder, see inside it and the picture in it.
    let (mount, path) = choices(&f.store, &f.bob).into_iter().find(|(_, p)| p == root).expect("bob's choices list ann's folder");
    assert_eq!(path, root);
    assert_eq!(browse(&f.store, &f.bob, Some(&mount), "").unwrap(), vec!["Pics".to_string()]);
    let access = Access::new(&f.store, true, Some(&f.bob));
    assert_eq!(access.folder_role(root), Role::Owner);
    assert_eq!(access.file_role(&id), Role::Owner);
    assert!(access.file_listed(&id));

    // Settings > Photos: bob picks a folder from it and Photos covers its pictures.
    add_path(&f.store, &f.bob, Kind::Photos, &store::join(root, "Pics"), "").unwrap();
    assert!(photo_allows(photo_scope(&f.store, &f.bob).as_deref(), &picture));

    // Someone it was not given to still sees nothing.
    let carl = auth::add_hashed(&f.store, "carl", "Carl", String::new()).unwrap();
    let access = Access::new(&f.store, true, Some(&carl));
    assert_eq!(access.file_role(&id), Role::None);
    assert!(!access.file_listed(&id));
}

#[test]
fn linked_folder_items_can_be_shared_and_nothing_beside_them_shows() {
    use crate::sharing::{self, Access, Item, Role};

    // ann is the server's owner; bob's linked folder; carl gets the shares.
    let f = Fixture::new();
    let root = "bob/starbase-mounts/Linked";
    f.directory(&store::join(root, "Sub"));
    fake_mount(&f.store, root);
    give_folder(&f.store, root, "change", "owner", Some("bob")).unwrap();
    let carl = auth::add_hashed(&f.store, "carl", "Carl", String::new()).unwrap();
    let dave = auth::add_hashed(&f.store, "dave", "Dave", String::new()).unwrap();
    let file = |name: &str| {
        let path = store::join(root, name);
        // A board that can't be read isn't given out by a public link.
        fs::write(f.store.full(&path), b"{}").unwrap();
        (f.store.give_id(&path), path)
    };
    let (board, board_path) = file("Server Tasks.kanban");
    let (doc, _) = file("Sub/Notes.docx");
    let (secret, _) = file("Secret.txt");
    let sub = store::join(root, "Sub");
    let sub_id = f.store.give_folder_id(&sub);
    let root_id = f.store.give_folder_id(root);

    // Before anything is shared, only bob reaches it.
    assert_eq!(Access::new(&f.store, true, Some(&carl)).file_role(&board), Role::None);

    // bob shares the board (view) and the subfolder (edit) with carl, as from My files.
    let bob = Access::new(&f.store, true, Some(&f.bob));
    assert_eq!(bob.file_role(&board), Role::Owner);
    sharing::update(&f.store, Item::File(&board), &board_path, &json!({"people": {"carl": "view"}}), bob.file_role(&board)).unwrap();
    sharing::update(&f.store, Item::Folder(&sub_id), &sub, &json!({"people": {"carl": "edit"}}), bob.folder_role(&sub)).unwrap();
    let bob = Access::new(&f.store, true, Some(&f.bob));
    assert!(bob.my_file_share(&board, false).is_some(), "bob's Sharing view lists it");

    let check = |store: &Store| {
        let c = Access::new(store, true, Some(&carl));
        assert_eq!(c.file_role(&board), Role::View);
        assert!(c.file_listed(&board));
        assert_eq!(c.folder_role(&sub), Role::Edit);
        assert!(c.folder_listed(&sub));
        assert_eq!(c.file_role(&doc), Role::Edit);
        assert!(c.file_listed(&doc));
        // Nothing beside it: not the sibling, not the folder above, not its path.
        assert_eq!(c.file_role(&secret), Role::None);
        assert!(!c.file_listed(&secret));
        assert!(!c.file_paths.contains_key(&secret));
        assert_eq!(c.folder_role(root), Role::None);
        assert!(!c.folder_listed(root));
        assert!(!c.folder_ids.contains_key(root));
        assert_eq!(c.shown_folder(&sub), "Sub");
        assert!(!c.shown_folder(&sub).contains("starbase-mounts"));
        let (folders, files) = c.shared_roots();
        assert_eq!((folders, files), (vec![sub.clone()], vec![board.clone()]));
        // Not given to dave, and the server's owner gets nothing either.
        for other in [&dave, &f.ann] {
            let o = Access::new(store, true, Some(other));
            for id in [&board, &doc, &secret] {
                assert_eq!(o.file_role(id), Role::None, "{} {id}", other.username);
                assert!(!o.file_listed(id));
            }
            assert_eq!(o.folder_role(&sub), Role::None);
        }
    };
    check(&f.store);
    // A restart (a fresh store on the same folder) keeps the shares.
    check(&Store { root: f.store.root.clone(), keep: 2, spaces: true });

    // Public link: works while on, stops when turned off.
    crate::publiclink::update(&f.store, &board, &json!({"public": {"on": true}})).unwrap();
    let token = crate::publiclink::describe(&f.store, &board)["token"].as_str().unwrap().to_string();
    assert_eq!(crate::publiclink::serve(&f.store, &token, "download", "").code, 200);
    // The signed-out page names the file only, never the linked folder's path.
    let page = crate::publiclink::serve(&f.store, &token, "", "");
    let html = String::from_utf8_lossy(&page.body).to_string();
    assert_eq!(page.code, 200);
    let name = f.store.path_of(&board).unwrap().unwrap().rsplit('/').next().unwrap().to_string();
    assert!(html.contains(&name) && !html.contains("starbase-mounts"), "{html}");
    crate::publiclink::update(&f.store, &board, &json!({"public": {"on": false}})).unwrap();
    assert_eq!(crate::publiclink::serve(&f.store, &token, "download", "").code, 404);
    crate::publiclink::update(&f.store, &board, &json!({"public": {"on": true}})).unwrap();
    let token = crate::publiclink::describe(&f.store, &board)["token"].as_str().unwrap().to_string();

    // Taken from bob: every share of it stops (and stays stopped), the link too.
    take_folder(&f.store, root, Some("bob")).unwrap();
    let c = Access::new(&f.store, true, Some(&carl));
    for id in [&board, &doc, &secret] {
        assert_eq!(c.file_role(id), Role::None);
        assert!(!c.file_listed(id));
    }
    assert_eq!(c.folder_role(&sub), Role::None);
    assert!(!sharing::get(&f.store, Item::File(&board)).is_shared());
    assert!(!sharing::get(&f.store, Item::Folder(&sub_id)).is_shared());
    assert_eq!(crate::publiclink::serve(&f.store, &token, "download", "").code, 404);
    assert_eq!(crate::publiclink::describe(&f.store, &board)["on"], false, "the link is removed, not paused");

    // Given back (the same folder at the same place): nothing old comes back. No share, no
    // link, carl reaches nothing, and the old address stays dead.
    give_folder(&f.store, root, "change", "owner", Some("bob")).unwrap();
    assert!(live_for_owner(&f.store, &board_path));
    assert_eq!(crate::publiclink::serve(&f.store, &token, "download", "").code, 404);
    assert!(!crate::publiclink::live_files(&f.store).contains(&board));
    assert!(!sharing::get(&f.store, Item::File(&board)).is_shared());
    assert!(!sharing::get(&f.store, Item::Folder(&sub_id)).is_shared());
    let c = Access::new(&f.store, true, Some(&carl));
    for id in [&board, &doc, &secret] {
        assert_eq!(c.file_role(id), Role::None);
    }
    assert_eq!(c.shared_roots(), (vec![], vec![]));
    let bob = Access::new(&f.store, true, Some(&f.bob));
    assert!(bob.my_file_share(&board, crate::publiclink::live_files(&f.store).contains(&board)).is_none(), "bob's Sharing list is empty");
    let _ = root_id;

    // Card 514: the shares can't be ended just now: the link ends all the same, and it is said.
    sharing::update(&f.store, Item::File(&board), &board_path, &json!({"people": {"carl": "edit"}}), Role::Owner).unwrap();
    crate::publiclink::update(&f.store, &board, &json!({"public": {"on": true}})).unwrap();
    let block = f.store.meta().join("sharing.json.tmp/x");
    fs::create_dir_all(&block).unwrap();
    let said = take_folder(&f.store, root, Some("bob")).unwrap_err().to_string();
    fs::remove_dir_all(block.parent().unwrap()).unwrap();
    assert!(said.contains("The folder is taken back, but"), "{said}");
    assert_eq!(crate::publiclink::describe(&f.store, &board)["on"], false);
}

#[test]
fn server_folders_give_and_take() {
    let f = Fixture::new();
    f.directory("ann/starbase-mounts/Media");
    fake_mount(&f.store, "ann/starbase-mounts/Media");
    let list = server_folders(&f.store);
    let media = list.iter().find(|x| x.path == "ann/starbase-mounts/Media").unwrap();
    assert!(media.mounted && !media.given && media.access == "change" && media.account == "ann");
    assert_eq!(give_folder(&f.store, "ann/starbase-mounts/Media", "edit", "owner", None).unwrap_err().kind(), io::ErrorKind::InvalidInput);
    assert_eq!(give_folder(&f.store, "ann/starbase-mounts/Nope", "change", "owner", None).unwrap_err().kind(), io::ErrorKind::NotFound);
    let given = give_folder(&f.store, "ann/starbase-mounts/Media", "change", "owner", None).unwrap();
    assert!(given.given);
    assert_eq!(choices(&f.store, &f.ann).get("Media").map(String::as_str), Some("ann/starbase-mounts/Media"));
    assert!(choices(&f.store, &f.bob).is_empty());
    assert_eq!(notices(&f.store, "ann"), vec!["Media".to_string()]);
    // Giving again changes nothing and adds no second note.
    give_folder(&f.store, "ann/starbase-mounts/Media", "change", "owner", None).unwrap();
    assert_eq!(choices(&f.store, &f.ann).len(), 1);
    assert_eq!(notices(&f.store, "ann").len(), 1);
    clear_notices(&f.store, "ann").unwrap();
    assert!(notices(&f.store, "ann").is_empty());
    take_folder(&f.store, "ann/starbase-mounts/Media", None).unwrap();
    assert!(choices(&f.store, &f.ann).is_empty());
    assert_eq!(take_folder(&f.store, "ann/starbase-mounts/Media", None).unwrap_err().kind(), io::ErrorKind::NotFound);
    // Undo = give again, same name; the giver's own folder gets no note.
    give_folder(&f.store, "ann/starbase-mounts/Media", "change", "ann", None).unwrap();
    assert!(choices(&f.store, &f.ann).contains_key("Media"));
    assert!(notices(&f.store, "ann").is_empty());
}

#[test]
fn undo_of_remove_works_for_a_missing_folder() {
    let f = Fixture::new();
    f.directory("ann/starbase-mounts/Gone");
    // Not mounted (the share went away): a plain directory in the mount namespace is still given back by Undo.
    let back = give_folder(&f.store, "ann/starbase-mounts/Gone", "view", "owner", Some("bob")).unwrap();
    assert!(back.given && !back.mounted && back.accounts == vec!["bob".to_string()] && back.viewers == vec!["bob".to_string()]);
    // A directory outside the mount namespace is still refused.
    f.directory("ann/Plain");
    assert_eq!(give_folder(&f.store, "ann/Plain", "change", "owner", None).unwrap_err().kind(), io::ErrorKind::NotFound);
}

#[test]
fn one_server_folder_can_go_to_two_accounts() {
    let f = Fixture::new();
    f.directory("ann/starbase-mounts/Media");
    fake_mount(&f.store, "ann/starbase-mounts/Media");
    let path = "ann/starbase-mounts/Media";
    give_folder(&f.store, path, "change", "owner", None).unwrap();
    let both = give_folder(&f.store, path, "change", "owner", Some("bob")).unwrap();
    assert_eq!(both.accounts, ["ann", "bob"]);
    assert_eq!(both.access, "change");
    assert_eq!(notices(&f.store, "bob"), vec!["Media".to_string()]);
    // Each sees it and can use a folder inside it.
    for user in [&f.ann, &f.bob] {
        let mine = choices(&f.store, user);
        assert_eq!(mine.get("Media").map(String::as_str), Some(path), "{}", user.username);
        assert!(reachable(&f.store, user, path, &mine), "{}", user.username);
    }
    // Removing it from bob leaves ann unchanged.
    take_folder(&f.store, path, Some("bob")).unwrap();
    assert!(choices(&f.store, &f.bob).is_empty());
    assert_eq!(choices(&f.store, &f.ann).get("Media").map(String::as_str), Some(path));
    let left = server_folders(&f.store).into_iter().find(|x| x.path == path).unwrap();
    assert!(left.given && left.accounts == ["ann"]);
    // An unknown account is refused.
    assert_eq!(give_folder(&f.store, path, "change", "owner", Some("nobody")).unwrap_err().kind(), io::ErrorKind::NotFound);
}

/// Card 407: a backup folder is one of the files too when the same part of a disk is linked in
/// among them from elsewhere, though no path says so.
#[test]
fn a_folder_linked_in_among_the_files_is_among_them_under_its_other_name() {
    let t = crate::testapp::temp_folder("c407-mounts");
    let t = fs::canonicalize(&t).unwrap();
    for d in ["data/ann/starbase-mounts/Work", "backups", "work", "work-too", "other"] {
        fs::create_dir_all(t.join(d)).unwrap();
    }
    let at = |d: &str| t.join(d).display().to_string();
    let table = |lines: &[(&str, &str, String)]| {
        let text: String = lines.iter().map(|(disk, source, target)| format!("1 1 {disk} {source} {target} rw - ext4 /dev/x rw\n")).collect();
        parse_mount_table(text.as_bytes())
    };
    let mounts = table(&[
        ("0:1", "/", "/".into()),
        ("8:1", "/srv/data", at("data")),
        ("8:1", "/srv/backups", at("backups")),
        ("8:2", "/work", at("data/ann/starbase-mounts/Work")),
        ("8:2", "/work/backups", at("work")),
        ("8:2", "/work-too", at("work-too")),
        ("8:3", "/work", at("other")),
    ]);
    let data = t.join("data");
    let shown = |d: &str| shown_with(&t.join(d), &[&data], &mounts).unwrap();
    assert!(shown("work") && shown("work/New"), "part of the folder linked in for ann");
    assert!(shown("data") && shown("data/ann/starbase-mounts/Work/New"));
    for d in ["backups", "backups/New", "work-too", "other"] {
        assert!(!shown(d), "{d}");
    }
    assert!(shown_with(&t.join("backups"), &[&data], &HashMap::new()).is_err(), "no mounts to read: not known");
    assert!(shown_with(&t.join("none/New"), &[&data], &mounts).is_err(), "no such folder to make it in");
}

/// `shown_with` for folders of `t`, with these mounts (fstype, disk, folder of it, where).
fn shown_there(t: &std::path::Path, to: &str, lines: &[(&str, &str, &str, &str)]) -> io::Result<bool> {
    let text: String =
        lines.iter().map(|(fstype, disk, source, at)| format!("1 1 {disk} {source} {} rw - {fstype} nas:/x rw\n", t.join(at).display())).collect();
    shown_with(&t.join(to), &[&t.join("data")], &top_mounts(text.as_bytes()))
}

/// Card 407: for NFS the system always gives `/` as the mounted folder, so two folders of one NAS
/// look like one place. Only the paths and the folders themselves tell them apart.
#[test]
fn two_folders_of_one_nfs_server_are_not_one_place() {
    let t = fs::canonicalize(crate::testapp::temp_folder("c407-nfs")).unwrap();
    for d in ["data/ann/starbase-mounts", "backups", "share/Team", "beside"] {
        fs::create_dir_all(t.join(d)).unwrap();
    }
    for fstype in ["nfs", "nfs4"] {
        let mounts = [(fstype, "0:50", "/", "data"), (fstype, "0:50", "/", "backups")];
        for to in ["backups", "backups/New"] {
            assert!(!shown_there(&t, to, &mounts).unwrap(), "{fstype}: {to} is beside the files");
        }
        assert!(shown_there(&t, "data/ann/New", &mounts).unwrap(), "{fstype}: control: inside by its path");
    }
    // The files on a local disk, another folder of the NAS linked in for ann.
    let linked = [("ext4", "8:1", "/", "."), ("nfs4", "0:50", "/", "backups"), ("nfs4", "0:50", "/", "data/ann/starbase-mounts/Share")];
    std::os::unix::fs::symlink(t.join("beside"), t.join("data/ann/starbase-mounts/Share")).unwrap();
    assert!(!shown_there(&t, "backups", &linked).unwrap(), "another folder of the NAS is linked in");
    // The very folder linked in (the same folder under two names, as two mounts of it are).
    fs::remove_file(t.join("data/ann/starbase-mounts/Share")).unwrap();
    std::os::unix::fs::symlink(t.join("share"), t.join("data/ann/starbase-mounts/Share")).unwrap();
    let linked = [("ext4", "8:1", "/", "."), ("nfs4", "0:50", "/", "share"), ("nfs4", "0:50", "/", "data/ann/starbase-mounts/Share")];
    assert!(shown_there(&t, "share/Team", &linked).unwrap(), "that folder itself is linked in");
}

/// An automount and what it mounted are two mounts on one spot: the last one is what is there.
#[test]
fn of_two_mounts_on_one_spot_the_last_one_counts() {
    let t = fs::canonicalize(crate::testapp::temp_folder("c407-stacked")).unwrap();
    for d in ["data", "backups"] {
        fs::create_dir_all(t.join(d)).unwrap();
    }
    let auto = |at| ("autofs", "0:40", "/", at);
    let beside = [auto("data"), ("ext4", "8:1", "/srv/data", "data"), auto("backups"), ("ext4", "8:1", "/srv/backups", "backups")];
    assert!(!shown_there(&t, "backups/New", &beside).unwrap(), "beside the files");
    let inside = [auto("data"), ("ext4", "8:1", "/srv", "data"), auto("backups"), ("ext4", "8:1", "/srv/backups", "backups")];
    assert!(shown_there(&t, "backups/New", &inside).unwrap(), "a part of what is mounted as the files");
}

/// Card 692: the lines of /proc/self/mountinfo in a Docker container (`disk`: its own), and `more`.
fn in_docker(disk: &str, more: &[&str]) -> MountTable {
    let mut lines = vec![
        format!("700 600 {disk}"),
        "701 700 0:61 / /proc rw,nosuid - proc proc rw".to_string(),
        "702 700 8:1 /var/lib/docker/containers/ab12/resolv.conf /etc/resolv.conf rw,relatime - ext4 /dev/sda1 rw".to_string(),
        "703 700 8:1 /var/lib/docker/containers/ab12/hosts /etc/hosts rw,relatime - ext4 /dev/sda1 rw".to_string(),
    ];
    lines.extend(more.iter().map(|l| format!("710 700 {l}")));
    parse_mount_table(lines.join("\n").as_bytes())
}

const OVERLAY: &str = "0:60 / / rw,relatime master:300 - overlay overlay rw,lowerdir=/x";
/// Unraid's own way for years: the container's disk is a part of a btrfs image.
const BTRFS: &str = "0:44 /btrfs/subvolumes/0123abcd / rw,noatime master:9 - btrfs /dev/loop2 rw";

const ZFS: &str = "0:45 / / rw,relatime master:9 - zfs tank/docker/0123abcd rw,xattr,noacl";

#[test]
fn c692_a_folder_on_the_containers_own_disk_doesnt_last() {
    for disk in [OVERLAY, BTRFS, ZFS] {
        let table = in_docker(disk, &["8:1 /home/ann/data /data rw - ext4 /dev/sda1 rw"]);
        assert!(is_container(true, &table), "{disk}");
        for dir in ["/backups", "/backups/new", "/data2", "/"] {
            assert_eq!(fleeting_in(Path::new(dir), &table), Some(Fleeting::Container), "{disk}: {dir}");
        }
        assert_eq!(fleeting_in(Path::new("/data/ann"), &table), None, "{disk}: connected");
    }
}

#[test]
fn c692_a_connected_folder_a_named_volume_and_a_share_last() {
    for mount in [
        "8:1 /home/ann/starbase/backups /backups rw,relatime - ext4 /dev/sda1 rw",
        "8:1 /var/lib/docker/volumes/starbase/_data /backups rw,relatime - ext4 /dev/sda1 rw",
        "8:1 /var/lib/docker/volumes/0123456789ab/_data /backups rw,relatime - ext4 /dev/sda1 rw",
        "0:52 / /backups rw,relatime - cifs //nas/backups rw",
        "0:53 /backups /backups rw,relatime - fuse.shfs shfs rw",
        "0:54 / /backups rw,relatime - zfs tank/backups rw",
    ] {
        assert_eq!(fleeting_in(Path::new("/backups/one"), &in_docker(OVERLAY, &[mount])), None, "{mount}");
    }
}

#[test]
fn c692_a_volume_without_a_name_and_memory_dont_last() {
    let id = "0123456789abcdef".repeat(4);
    // The usual place, and Docker's volumes on a disk of their own.
    for source in [format!("/var/lib/docker/volumes/{id}/_data"), format!("/{id}/_data")] {
        let table = in_docker(OVERLAY, &[&format!("8:1 {source} /data rw,relatime - ext4 /dev/sda1 rw")]);
        assert_eq!(fleeting_in(Path::new("/data"), &table), Some(Fleeting::Unnamed), "{source}");
    }
    // On Unraid a mistyped /mnt/... is a folder in memory.
    for mount in ["0:70 / /data rw - tmpfs tmpfs rw", "0:2 /mnt/usr/data /data rw - rootfs rootfs rw"] {
        assert_eq!(fleeting_in(Path::new("/data"), &in_docker(OVERLAY, &[mount])), Some(Fleeting::Memory), "{mount}");
    }
}

/// When it can't be told, nothing is said or refused.
#[test]
fn c692_no_alarm_when_it_cant_be_told() {
    let twice = ["8:1 /a /backups rw - ext4 /dev/sda1 rw", "0:70 / /backups rw - tmpfs tmpfs rw"];
    assert_eq!(fleeting_in(Path::new("/backups"), &in_docker(OVERLAY, &twice)), None, "two on one place");
    assert_eq!(fleeting_in(Path::new("/backups"), &MountTable::new()), None, "the mounts can't be read");
    assert!(!is_container(true, &MountTable::new()));
}

#[test]
fn c692_a_machine_without_docker_is_no_container() {
    // Proxmox: its container's disk lasts, also when it was made from a Docker image (the marker file came along).
    let lxc = parse_mount_table(b"500 400 252:9 / / rw,relatime - ext4 /dev/mapper/pve-vm--110--disk--0 rw\n501 500 0:40 / /proc rw - proc proc rw");
    assert!(!is_container(false, &lxc) && !is_container(true, &lxc));
    // A system that runs on an overlay itself.
    let live = parse_mount_table(format!("20 1 {OVERLAY}").as_bytes());
    assert!(!is_container(false, &live));
    assert!(!is_container(false, &in_docker(OVERLAY, &[])), "without the marker it can't be told");
}
