//! Card 647: a kept draft belongs to the person who typed it.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests")]
use std::cell::RefCell;
use std::collections::BTreeMap;

use serde_json::json;
use starbase_design::unsent::Store;

use super::*;

#[derive(Default)]
struct Tab(RefCell<BTreeMap<String, String>>);

impl Store for Tab {
    fn keys(&self) -> Vec<String> {
        self.0.borrow().keys().cloned().collect()
    }
    fn get(&self, key: &str) -> Option<String> {
        self.0.borrow().get(key).cloned()
    }
    fn set(&self, key: &str, text: &str) -> bool {
        self.0.borrow_mut().insert(key.into(), text.into());
        true
    }
    fn remove(&self, key: &str) {
        self.0.borrow_mut().remove(key);
    }
}

fn account(id: &str) -> Owner {
    owner(Some(id.into()), true, true).unwrap()
}

fn cell(text: &str) -> Json {
    json!({ "sheet": 0, "row": 1, "col": 2, "text": text, "lost": null })
}

#[test]
fn a_kept_draft_is_its_own_persons() {
    let (tab, ann, ben) = (Tab::default(), account("a1"), account("b2"));
    assert!(keep(&tab, &ann, "f1", &cell("ann's")));
    for other in [&ben, &Owner::NoAccounts] {
        assert_eq!(words(&tab, other, "f1"), None);
        assert_eq!(take(&tab, other, "f1"), None);
    }
    // Another person's own draft for the same file takes nothing away.
    assert!(keep(&tab, &ben, "f1", &cell("ben's")));
    assert_eq!(take(&tab, &ben, "f1").unwrap()["text"], "ben's");
    assert_eq!(words(&tab, &ann, "f1").as_deref(), Some("ann's"));
    assert_eq!(words(&tab, &ann, "f1").as_deref(), Some("ann's"), "looking leaves it there");
    assert_eq!(words(&tab, &ann, "f2"), None, "another file");
    assert_eq!(take(&tab, &ann, "f1").unwrap()["text"], "ann's");
    assert_eq!(take(&tab, &ann, "f1"), None, "given back once");
}

#[test]
fn a_draft_without_an_owner_is_left_alone_and_not_shown() {
    let tab = Tab::default();
    tab.set("starsheets_draft_f1", &cell("text").to_string());
    for who in [account("a1"), Owner::NoAccounts] {
        assert_eq!(words(&tab, &who, "f1"), None);
        assert_eq!(take(&tab, &who, "f1"), None);
    }
    assert_eq!(tab.keys(), ["starsheets_draft_f1"]);
}

#[test]
fn whose_page_it_is_must_be_known() {
    assert_eq!(owner(Some("a1".into()), true, false), Some(Owner::Account("a1".into())));
    assert_eq!(owner(None, true, true), None, "a name alone is not enough");
    assert_eq!(owner(None, false, false), None, "nothing heard yet, or signed out");
    assert_eq!(owner(None, false, true), Some(Owner::NoAccounts), "sign-in is off");
    let tab = Tab::default();
    assert!(keep(&tab, &Owner::NoAccounts, "f1", &cell("mine")));
    assert_eq!(words(&tab, &Owner::NoAccounts, "f1").as_deref(), Some("mine"));
}

#[test]
fn words_that_could_not_be_entered_are_shown_as_they_were_said() {
    let (tab, ann) = (Tab::default(), account("a1"));
    let mut lost = cell("=A1+");
    lost["lost"] = "This was not entered: =A1+".into();
    keep(&tab, &ann, "f1", &lost);
    assert_eq!(words(&tab, &ann, "f1").as_deref(), Some("This was not entered: =A1+"));
    keep(&tab, &ann, "f1", &cell(""));
    assert_eq!(words(&tab, &ann, "f1"), None, "nothing typed");
}
