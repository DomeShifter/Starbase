//! Card 392: Sheets' Smart Fill suggestions switch (File > Settings and Tools > Suggestion
//! controls) follows the account; the old browser key `starsheets.smartFillOff` is offered once.
use serde_json::json;
use serde_json::{Map, Value};
use starbase_design::scheme;
use starbase_design::settings_ask::{Step, asked_rows, asked_value, plan_rows};
use starbase_design::settings_sync::Local;
use starbase_design::settings_view::{SMART_OFF_KEY, clear_here, here_with, read_with, to_account, write_with};

const NAME: &str = "sheets.smart_suggestions_off";

fn read(owner: &str, settings: Value) -> Local {
    let mut l = Local::new(owner);
    l.fetched(&settings).unwrap();
    l
}

/// Ann has saved choices (not an empty account).
fn ann() -> Local {
    read("ann", json!({"drive.view": {"v": "list", "t": 5}}))
}

#[test]
fn s392_account_the_switch_round_trips_through_the_account_and_is_on_when_missing() {
    // Never chosen or reset: the account answers "nothing stored" = suggestions on.
    let mut l = ann();
    assert_eq!(read_with(&l, false, SMART_OFF_KEY, None), Some(None), "never chosen: on");
    assert_eq!(write_with(&mut l, false, SMART_OFF_KEY, "1", 10), Some(None), "off goes to the account");
    assert_eq!(read_with(&l, false, SMART_OFF_KEY, None), Some(Some("1".into())));
    assert_eq!(write_with(&mut l, false, SMART_OFF_KEY, "0", 20), Some(None));
    assert_eq!(read_with(&l, false, SMART_OFF_KEY, None), Some(Some("0".into())), "on again");
    // The server keeps a true/false only.
    assert_eq!(starbase_design::settings::check(NAME, &json!(true)), Ok(()));
    assert!(starbase_design::settings::check(NAME, &json!("1")).is_err());
    // Not answered yet, or the question waiting: read and kept in this browser as before.
    assert_eq!(read_with(&Local::new("ann"), false, SMART_OFF_KEY, None), None, "not read yet");
    assert_eq!(read_with(&ann(), true, SMART_OFF_KEY, None), None, "held while the question waits");
    assert_eq!(write_with(&mut Local::new("ann"), false, SMART_OFF_KEY, "1", 30), None);
    // Junk is never sent.
    for junk in ["", "yes", "off", "true"] {
        assert_eq!(to_account(SMART_OFF_KEY, junk), None, "{junk:?}");
    }
    assert_eq!(to_account(SMART_OFF_KEY, "1"), Some(json!(true)));
    assert_eq!(to_account(SMART_OFF_KEY, "0"), Some(json!(false)));
}

#[test]
fn s392_account_the_switch_follows_the_person_to_another_computer() {
    let mut a = ann();
    write_with(&mut a, false, SMART_OFF_KEY, "1", 10).unwrap();
    let changes = {
        let body = a.save_due(u64::MAX / 2, true).expect("sent");
        body["changes"].clone()
    };
    assert_eq!(changes[NAME]["v"], json!(true));
    let b = read("ann", changes);
    assert_eq!(read_with(&b, false, SMART_OFF_KEY, None), Some(Some("1".into())), "off on the other computer too");
    // Another person on the same account-less computer sees their own.
    let bob = read("bob", json!({"drive.view": {"v": "grid", "t": 5}}));
    assert_eq!(read_with(&bob, false, SMART_OFF_KEY, None), Some(None), "Bob: on");
}

#[test]
fn s392_account_the_old_browser_key_is_offered_once_and_then_cleared() {
    starbase_design::settings_view::smart_off_save(true);
    let here = here_with(scheme::stored);
    assert_eq!(here.get(NAME), Some(&json!(true)), "this browser's old off is offered to the question");
    // The question: the account has other choices and holds "on": it is asked about, once.
    let l = ann();
    let Step::Ask(d) = plan_rows(&l, &asked_rows(Some(&asked_value(&[]))).into_iter().filter(|n| n != NAME).collect::<Vec<_>>(), &here) else {
        panic!("asked")
    };
    assert_eq!(d.iter().map(|d| (d.name, d.here_words(), d.account_words())).collect::<Vec<_>>(), vec![(NAME, "Off".into(), "On".into())]);
    // Already asked: never again. Not asked yet: kept; asked: cleared.
    clear_here(&[]);
    assert_eq!(scheme::stored(SMART_OFF_KEY), Some("1".into()), "not asked about yet: kept");
    clear_here(&[NAME.to_string()]);
    assert_eq!(scheme::stored(SMART_OFF_KEY), None, "asked: cleared");
    // A brand-new account holds nothing: the defaults (James 11 Dec), never someone else's off.
    starbase_design::settings_view::smart_off_save(true);
    let here = here_with(scheme::stored);
    let bob = read("bob", json!({}));
    let Step::Defaults(d) = plan_rows(&bob, &[], &here) else { panic!("defaults") };
    assert_eq!(d.get(NAME), Some(&json!(false)));
    starbase_design::settings_view::smart_off_save(false);
}
