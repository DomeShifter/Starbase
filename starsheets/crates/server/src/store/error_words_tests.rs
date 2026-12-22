//! Card 407 part 3: an error of the disk says what went wrong, never where: such words can reach
//! someone who may not know the folder. Where is in the server's log.

use super::tests::READ_DIR_FAILS;
use super::*;

fn store() -> Store {
    let root = crate::testapp::temp_folder("starsheets-error-words");
    fs::create_dir_all(root.join("ann/Secret plans")).unwrap();
    Store { root, keep: 2, spaces: true }
}

fn no_path(e: &io::Error, why: &str) {
    let said = e.to_string();
    assert!(said.contains(why) && said.contains("ids are kept as they are"), "it says what went wrong: {said}");
    for word in ["ann", "Secret", "plans", "gone.csv", "/"] {
        assert!(!said.contains(word), "{word:?} in: {said}");
    }
}

#[test]
fn a_disk_error_while_checking_ids_names_no_folder() {
    let s = store();
    no_path(&s.changed_after("ann/Secret plans/gone.csv", 0.0).unwrap_err(), "went away");
    // A name longer than any disk takes: an error that is not "not found".
    let long = format!("ann/Secret plans/{}", "x".repeat(300));
    no_path(&s.changed_after(&long, 0.0).unwrap_err(), "could not be checked");
    no_path(&s.under_empty_folder(&format!("{long}/gone.csv"), &mut BTreeMap::new()).unwrap_err(), "could not be checked");
    READ_DIR_FAILS.with(|f| f.borrow_mut().push("ann/Secret plans".into()));
    let r = s.under_empty_folder("ann/Secret plans/gone.csv", &mut BTreeMap::new());
    READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
    let e = r.unwrap_err();
    no_path_but_reason(&e);
}

/// The disk's own reason stays (here the injected one).
fn no_path_but_reason(e: &io::Error) {
    assert!(e.to_string().contains("NAS hiccup"), "{e}");
    assert!(!e.to_string().contains("Secret"), "{e}");
}
