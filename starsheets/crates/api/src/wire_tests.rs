//! Card 347 slice 1b: what the server writes for a file row and a folder's facts is the shape the
//! app reads, in the bytes the old `json!` rows gave (sorted keys, unset marks left out).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use serde_json::json;

use super::{FileRow, FolderInfo, Role, bin_mark, role_name};

fn row() -> FileRow {
    FileRow {
        changed_by: Some("ann".into()),
        folder: "ann".into(),
        id: "f1".into(),
        mentioned_by: None,
        modified: 1796921000,
        name: "Sums.txt".into(),
        notes: Some(3),
        opened: Some(1796922000),
        owner: Some("ann".into()),
        role: Some(Role::Editor),
        shared: Some(true),
        sharing: Some(json!({"people": {"bob": "view"}})),
        size: 1,
        starred: Some(false),
        version: "1a-1".into(),
    }
}

#[test]
fn a_file_row_is_written_with_sorted_keys_and_the_files_role_words() {
    let text = serde_json::to_string(&row()).unwrap();
    assert_eq!(
        text,
        r#"{"changed_by":"ann","folder":"ann","id":"f1","modified":1796921000,"name":"Sums.txt","notes":3,"opened":1796922000,"owner":"ann","role":"edit","shared":true,"sharing":{"people":{"bob":"view"}},"size":1,"starred":false,"version":"1a-1"}"#
    );
    // The same as a Value map writes it (what the old rows were).
    assert_eq!(text, serde_json::to_string(&serde_json::to_value(row()).unwrap()).unwrap());
}

#[test]
fn every_role_word_reads_back_as_the_role_it_was_written_from() {
    for r in [Role::Owner, Role::Editor, Role::Commenter, Role::Viewer] {
        let mut f = row();
        f.role = Some(r);
        let back: FileRow = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
        assert_eq!(back.role, Some(r), "{}", role_name(r));
        assert_eq!(back, f);
    }
}

#[test]
fn a_folders_facts_are_written_in_sorted_order() {
    let info = FolderInfo {
        colour: Some("blue".into()),
        id: Some("62d0".into()),
        modified: Some(1798131487),
        owner: Some("bob".into()),
        role: Some(Role::Owner),
        shared: Some(false),
        sharing: None,
        starred: Some(true),
    };
    assert_eq!(
        serde_json::to_string(&info).unwrap(),
        r#"{"colour":"blue","id":"62d0","modified":1798131487,"owner":"bob","role":"owner","shared":false,"sharing":null,"starred":true}"#
    );
    // An unknown date is left out, and a date of the wrong kind drops only itself.
    let unknown = FolderInfo { modified: None, ..info };
    assert!(!serde_json::to_string(&unknown).unwrap().contains("modified"));
    let odd: FolderInfo = serde_json::from_value(json!({"id": "62d0", "modified": "yesterday"})).expect("reads");
    assert_eq!((odd.id.as_deref(), odd.modified), (Some("62d0"), None));
}

/// Card 347 slice 2: what each kind of role in a reply is read as (lenient per field: a role of
/// the wrong kind is a viewer, never a refused list, never more).
fn read_role(role: serde_json::Value) -> Option<Role> {
    let mut v = serde_json::to_value(row()).unwrap();
    v["role"] = role;
    serde_json::from_value::<FileRow>(v).expect("a role of any kind still reads the row").role
}

#[test]
fn an_unknown_or_malformed_role_reads_as_viewer_and_a_missing_one_as_none() {
    // Positive control: the words the server writes.
    assert_eq!(read_role(json!("owner")), Some(Role::Owner));
    assert_eq!(read_role(json!("edit")), Some(Role::Editor));
    assert_eq!(read_role(json!("view")), Some(Role::Viewer));
    // Unknown words and values of the wrong kind: viewer.
    for odd in [json!("superuser"), json!("EDIT"), json!(" owner"), json!("none"), json!(7), json!(true), json!(["owner"]), json!({"role": "owner"})]
    {
        assert_eq!(read_role(odd.clone()), Some(Role::Viewer), "{odd}");
    }
    // Missing or null: no word (the caller's own item; the app decides what that means).
    assert_eq!(read_role(serde_json::Value::Null), None);
    let mut v = serde_json::to_value(row()).unwrap();
    v.as_object_mut().unwrap().remove("role");
    assert_eq!(serde_json::from_value::<FileRow>(v).unwrap().role, None);
}

#[test]
fn a_folders_unknown_or_malformed_role_reads_as_viewer() {
    for (odd, want) in [(json!("owner"), Some(Role::Owner)), (json!("boss"), Some(Role::Viewer)), (json!(3), Some(Role::Viewer)), (json!(null), None)]
    {
        let info: FolderInfo = serde_json::from_value(json!({"role": odd, "colour": 5})).expect("reads");
        assert_eq!(info.role, want, "{odd}");
        assert_eq!(info.colour, None, "the wrong-kind colour drops only itself");
    }
}

#[test]
fn card446_the_bins_mark_tells_its_rows_apart_but_not_their_order() {
    let (a, b) = (("Budget.xlsx", "ada/Budget.xlsx", 5), ("Diary.txt", "ada/Diary.txt", 4));
    let mark = bin_mark([a, b]);
    assert_eq!(mark, bin_mark([b, a]));
    for other in [vec![a], vec![], vec![a, b, b], vec![a, ("Diary.txt", "ada/Old/Diary.txt", 4)], vec![a, ("Diary.txt", "ada/Diary.txt", 3)]] {
        assert_ne!(mark, bin_mark(other));
    }
    assert!(mark.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'), "goes into an address as it is: {mark}");
}
