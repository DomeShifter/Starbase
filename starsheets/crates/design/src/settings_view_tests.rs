//! Card 142 slice 5: Drive's view choices follow the account. The account's side is shaped
//! exactly like the server's answer (`{name: {"v", "t"}}`, spaces.rs settings area); a save is
//! what `Local::save_due` sends (`{"for", "changes"}`), whose `changes` the server merges in.
use super::*;
use crate::settings_ask::{Step, plan};
use serde_json::json;

/// `owner`'s copy after the server answered a read with `settings`.
fn read(owner: &str, settings: Value) -> Local {
    let mut l = Local::new(owner);
    l.fetched(&settings).unwrap();
    l
}

/// What computer A sends, as the account holds it afterwards.
fn sent(l: &mut Local) -> Value {
    let body = l.save_due(u64::MAX / 2, true).expect("the choice is sent");
    assert_eq!(body["for"], json!(l.owner()), "sent only for its owner");
    body["changes"].clone()
}

#[test]
fn a_view_choice_made_on_computer_a_shows_on_computer_b() {
    let mut a = read("ann", json!({}));
    // On A: List view, sort by the second key descending, Owner hidden (Modified dragged wider:
    // that width is A's screen's), small grid cards with no dates, "all" in the tree.
    for (key, word) in [
        ("starsheets_home_list", "1"),
        ("starsheets_home_sort", "110"),
        ("starsheets_home_cols", "-owner,modified=240"),
        ("starsheets_home_grid", "100"),
        ("tree_scope_drive", "all"),
    ] {
        let kept = write_with(&mut a, false, key, word, 10);
        assert!(kept.is_some(), "{key}: the choice goes to the account");
    }
    assert_eq!(
        write_with(&mut a, false, "starsheets_home_cols", "-owner,modified=240", 11),
        Some(Some("modified=240".into())),
        "A keeps its own width"
    );
    let account = sent(&mut a);
    // B: the same person on another computer, whose browser holds nothing (or other widths).
    let b = read("ann", account);
    assert_eq!(read_with(&b, false, "starsheets_home_list", None), Some(Some("1".into())), "List view on B");
    assert_eq!(read_with(&b, false, "starsheets_home_sort", None), Some(Some("110".into())));
    assert_eq!(read_with(&b, false, "starsheets_home_grid", None), Some(Some("100".into())));
    assert_eq!(read_with(&b, false, "tree_scope_drive", None), Some(Some("all".into())));
    assert_eq!(
        read_with(&b, false, "starsheets_home_cols", Some("type=90")),
        Some(Some("-owner,type=90".into())),
        "Owner hidden on B, B's own widths"
    );
    // Grid chosen on B later shows on A after its next read.
    let mut b = b;
    write_with(&mut b, false, "starsheets_home_list", "0", 20).unwrap();
    let a = read("ann", sent(&mut b));
    assert_eq!(read_with(&a, false, "starsheets_home_list", None), Some(Some("0".into())), "Grid view back on A");
}

#[test]
fn an_empty_account_gets_the_defaults_and_nothing_is_copied_or_asked() {
    // This browser holds someone's old choices (person A, before slice 5).
    let old = |k: &str| match k {
        "starsheets_home_list" => Some("1".to_string()),
        "starsheets_home_cols" => Some("-size,owner=200".to_string()),
        "tree_scope_drive" => Some("all".to_string()),
        _ => None,
    };
    let here = here_with(old);
    assert_eq!(here.get("drive.view"), Some(&json!("list")), "the old choices are read for the question");
    assert_eq!(here.get("drive.hidden_columns"), Some(&json!(["size"])));
    let b = read("bob", json!({}));
    for key in ["starsheets_home_list", "starsheets_home_sort", "starsheets_home_grid", "tree_scope_drive"] {
        assert_eq!(read_with(&b, false, key, old(key).as_deref()), Some(None), "{key}: Bob gets the default, not the browser's");
    }
    assert_eq!(
        read_with(&b, false, "starsheets_home_cols", Some("-size,owner=200")),
        Some(Some("owner=200".into())),
        "no hidden column; this screen's width stays"
    );
    // James (11 Dec): nothing asked, nothing copied into Bob's account.
    let mut b = b;
    assert!(matches!(plan(&b, false, &here), Step::Defaults(_)), "an empty account is never asked");
    assert!(b.save_due(u64::MAX / 2, true).is_none(), "nothing sent for Bob");
}

#[test]
fn only_on_this_computer_keeps_this_computers_scheme_while_the_views_follow() {
    use crate::scheme::{self, Scheme};
    scheme::sign_in(Some("ann"));
    // Ann turned "Only on this computer" on with Dark; her account says Light and List view.
    scheme::store(&scheme::here_key("ann"), "dark");
    let mut l = read("ann", json!({"scheme": {"v": "light", "t": 5}, "drive.view": {"v": "list", "t": 5}}));
    write_with(&mut l, false, "starsheets_home_sort", "201", 10).unwrap();
    assert_eq!(scheme::follow_with(l.raw("scheme").as_ref(), "ann"), Some(Scheme::Dark), "the switch keeps this computer's");
    assert!(scheme::only_here_for("ann"), "a view choice never turns the switch off");
    assert_eq!(read_with(&l, false, "starsheets_home_list", None), Some(Some("1".into())), "the view still follows");
    // Old view choices are offered by the question; the scheme kept here is not.
    scheme::store("starsheets_home_grid", "001");
    let here = crate::settings_ask::here();
    assert!(!here.contains_key("scheme"), "a scheme kept on purpose is never offered");
    assert_eq!(here.get("drive.grid"), Some(&json!("001")));
    scheme::sign_in(None);
}

#[test]
fn reset_resets_the_views_too_and_drive_reads_again() {
    let mut l = read("ann", json!({"drive.view": {"v": "list", "t": 5}, "drive.hidden_columns": {"v": ["owner"], "t": 5}}));
    let before = stamp_with(Some(&l), false);
    let undo = l.reset(10).unwrap();
    assert_ne!(stamp_with(Some(&l), false), before, "Drive sees the change and reads again");
    assert_eq!(read_with(&l, false, "starsheets_home_list", Some("1")), Some(None), "back to the default view");
    assert_eq!(read_with(&l, false, "starsheets_home_cols", Some("-owner,size=80")), Some(Some("size=80".into())), "every column shows again");
    l.undo_reset("ann", &undo, 11).unwrap();
    assert_eq!(read_with(&l, false, "starsheets_home_list", None), Some(Some("1".into())), "Undo puts it back");
}

#[test]
fn not_signed_in_or_the_question_waiting_reads_this_browser_as_before() {
    let mut l = Local::new("ann");
    assert_eq!(read_with(&l, false, "starsheets_home_list", Some("1")), None, "the account not read yet");
    assert_eq!(write_with(&mut l, false, "starsheets_home_list", "1", 1), None);
    let mut l = read("ann", json!({"drive.view": {"v": "grid", "t": 5}}));
    assert_eq!(read_with(&l, true, "starsheets_home_list", Some("1")), None, "held while the question waits");
    assert_eq!(write_with(&mut l, true, "starsheets_home_list", "1", 1), None);
    assert_ne!(stamp_with(Some(&l), true), stamp_with(Some(&l), false), "answering the question reads again");
    assert_eq!(read_with(&l, false, "starsheets_home_photos", Some("1")), None, "a key that stays in the browser");
    // Junk never reaches the account.
    assert_eq!(write_with(&mut l, false, "starsheets_home_sort", "x1", 2), None);
    assert!(l.pending().is_empty());
}

#[test]
fn old_choices_are_offered_once_in_the_question_and_then_cleared_keeping_widths() {
    use crate::scheme;
    let l = read("ann", json!({"drive.view": {"v": "grid", "t": 5}}));
    let mut here = Map::new();
    here.insert("drive.view".into(), json!("list"));
    here.insert("drive.tree_scope".into(), json!("all"));
    let Step::Ask(d) = plan(&l, false, &here) else { panic!("a different choice is asked about") };
    let rows: Vec<(&str, String, String)> = d.iter().map(|d| (d.name, d.here_words(), d.account_words())).collect();
    assert!(rows.contains(&("drive.view", "List".into(), "Grid".into())), "{rows:?}");
    assert!(rows.contains(&("drive.tree_scope", "Include subfolders".into(), "This folder".into())), "{rows:?}");
    scheme::store("starsheets_home_list", "1");
    scheme::store("starsheets_home_cols", "-owner,size=80");
    clear_here();
    assert_eq!(scheme::stored("starsheets_home_list"), None, "never offered again, to anyone");
    assert_eq!(scheme::stored("starsheets_home_cols").as_deref(), Some("size=80"), "widths stay on this computer");
}
