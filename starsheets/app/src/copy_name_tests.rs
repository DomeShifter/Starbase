//! Card 349 slice 2: what a conflicted copy is called in Sheets' three places, each with its own way
//! of splitting a name: a file on this computer, a file of the connected server, and the web app.

use crate::localstore::{OnDisk, Saved};

/// The file a save makes when someone else changed `name` on this computer meanwhile.
fn on_disk(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("s349d-copy-name-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, b"opened").unwrap();
    let mut file = OnDisk::open(path.clone());
    std::fs::write(&path, b"someone else's, longer").unwrap();
    let Saved::Copy(copy) = file.save(b"mine").unwrap() else { panic!("{name}: no copy was made") };
    assert_eq!(std::fs::read(&path).unwrap(), b"someone else's, longer", "{name}: theirs is untouched");
    assert_eq!(std::fs::read(&copy).unwrap(), b"mine", "{name}: ours is in the copy");
    let _ = std::fs::remove_dir_all(&dir);
    copy.file_name().unwrap().to_string_lossy().into_owned()
}

/// The web app's copy (files.rs): the name it asks for; the server adds the ending.
fn web(name: &str) -> String {
    starbase_design::save_rules::conflicted_copy(&crate::filename::stem(name), "")
}

#[test]
fn copy_name_is_the_same_as_ever_in_all_three_places() {
    for (name, disk, server, asked) in [
        ("Plan.xlsx", "Plan (conflicted copy).xlsx", "Plan (conflicted copy).xlsx", "Plan (conflicted copy)"),
        ("Plan", "Plan (conflicted copy).xlsx", "Plan (conflicted copy)", "Plan (conflicted copy)"),
        (".hidden", ".hidden (conflicted copy).xlsx", " (conflicted copy).hidden", ".hidden (conflicted copy)"),
        ("Plan.old.xlsx", "Plan.old (conflicted copy).xlsx", "Plan.old (conflicted copy).xlsx", "Plan.old (conflicted copy)"),
        ("Plan v1.2 final", "Plan v1.2 final (conflicted copy).xlsx", "Plan v1 (conflicted copy).2 final", "Plan v1.2 final (conflicted copy)"),
        (
            "Plan.verylongending",
            "Plan.verylongending (conflicted copy).xlsx",
            "Plan (conflicted copy).verylongending",
            "Plan.verylongending (conflicted copy)",
        ),
        ("Plan.a b", "Plan.a b (conflicted copy).xlsx", "Plan (conflicted copy).a b", "Plan.a b (conflicted copy)"),
        (
            "Plan (conflicted copy).xlsx",
            "Plan (conflicted copy) (conflicted copy).xlsx",
            "Plan (conflicted copy) (conflicted copy).xlsx",
            "Plan (conflicted copy) (conflicted copy)",
        ),
    ] {
        assert_eq!(on_disk(name), disk, "on this computer: {name}");
        assert_eq!(crate::remote::conflict_name(name), server, "the connected server: {name}");
        assert_eq!(web(name), asked, "the web app: {name}");
    }
}
