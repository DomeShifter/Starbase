//! Card 142 slice 4: the one-time question as plain data. The account's side is shaped exactly
//! like the server's answer (`{name: {"v", "t"}}`, spaces.rs settings area).
use super::*;
use serde_json::json;
use std::collections::HashSet;

/// Ann's copy after the server answered a read with `settings`.
fn read(owner: &str, settings: Value) -> Local {
    let mut l = Local::new(owner);
    l.fetched(&settings).unwrap();
    l
}

fn here(scheme: &str) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("scheme".into(), json!(scheme));
    m
}

#[test]
fn nothing_is_decided_before_the_server_has_answered() {
    let l = Local::new("ann");
    assert_eq!(plan(&l, false, &here("dark")), Step::Wait, "a cached copy alone may miss the account's choices");
    let l = read("", json!({}));
    assert_eq!(plan(&l, false, &here("dark")), Step::Wait, "nobody known to be signed in");
}

#[test]
fn nothing_is_asked_when_equal_and_an_empty_account_takes_this_computers_quietly() {
    let l = read("ann", json!({"scheme": {"v": "dark", "t": 5}}));
    assert_eq!(plan(&l, false, &here("dark")), Step::Settled, "the same choice: nothing to ask");
    assert_eq!(plan(&l, false, &Map::new()), Step::Settled, "nothing kept here: nothing to ask");
    let l = read("ann", json!({}));
    assert_eq!(plan(&l, false, &here("dark")), Step::Import(here("dark")), "no saved choices on the account");
    // A value that is not a setting is never imported or asked about.
    assert_eq!(plan(&l, false, &here("purple")), Step::Settled);
}

#[test]
fn a_reset_on_the_account_is_a_choice_so_it_asks() {
    let l = read("ann", json!({"scheme": {"v": null, "t": 9}}));
    let Step::Ask(d) = plan(&l, false, &here("dark")) else { panic!("a dated reset must not be imported over") };
    assert_eq!((d[0].here_words(), d[0].account_words()), ("Dark".to_string(), "Match system".to_string()));
}

#[test]
fn a_different_choice_is_asked_once() {
    let l = read("ann", json!({"scheme": {"v": "light", "t": 5}}));
    let Step::Ask(d) = plan(&l, false, &here("dark")) else { panic!("differs: asks") };
    assert_eq!(d, vec![Diff { name: "scheme", label: "Colour scheme", here: json!("dark"), account: json!("light") }]);
    assert_eq!(plan(&l, true, &here("dark")), Step::Settled, "asked before on this computer: never again");
}

#[test]
fn keep_the_ones_here_makes_this_computers_choices_the_accounts() {
    let mut l = read("ann", json!({"scheme": {"v": "light", "t": 5}}));
    let Step::Ask(d) = plan(&l, false, &here("dark")) else { panic!("asks") };
    let to_here = apply(&mut l, "ann", Answer::KeepHere, &d, 10_000).unwrap();
    assert!(to_here.is_empty(), "this computer keeps what it has");
    assert_eq!(l.get("scheme"), Some(json!("dark")), "the account's value is now this computer's");
    let body = l.save_due(10_000, true).expect("sent to the account");
    assert_eq!((body["for"].clone(), body["changes"]["scheme"]["v"].clone()), (json!("ann"), json!("dark")));
}

#[test]
fn use_my_accounts_replaces_this_computers_and_sends_nothing() {
    let mut l = read("ann", json!({"scheme": {"v": "light", "t": 5}}));
    let Step::Ask(d) = plan(&l, false, &here("dark")) else { panic!("asks") };
    let to_here = apply(&mut l, "ann", Answer::UseAccount, &d, 10_000).unwrap();
    assert_eq!(to_here, here("light"), "this computer takes the account's");
    assert!(l.pending().is_empty(), "nothing of this computer's goes to the account");
}

#[test]
fn another_person_on_the_same_computer_is_asked_separately() {
    // Asked answers kept in this browser, keyed by person.
    let mut store: HashSet<String> = HashSet::new();
    let ann = read("ann", json!({"scheme": {"v": "light", "t": 5}}));
    assert!(matches!(plan(&ann, store.contains(&asked_key("ann")), &here("dark")), Step::Ask(_)));
    store.insert(asked_key("ann"));
    assert_eq!(plan(&ann, store.contains(&asked_key("ann")), &here("dark")), Step::Settled);
    let mut bob = read("bob", json!({"scheme": {"v": "light", "t": 7}}));
    let Step::Ask(d) = plan(&bob, store.contains(&asked_key("bob")), &here("dark")) else { panic!("Ann's answer is not Bob's") };
    // Ann's question answered on Bob's copy changes nothing.
    assert!(apply(&mut bob, "ann", Answer::KeepHere, &d, 10_000).is_err());
    assert!(bob.pending().is_empty(), "nothing of Ann's question reaches Bob's account");
}

/// Mockup v1 screen 4: title, the table of what differs, then "Use my account's" left of the
/// blue "Keep the ones here"; a click outside answers nothing.
#[cfg(feature = "egui")]
#[test]
fn the_question_shows_what_differs_and_each_button_answers() {
    use egui_kittest::kittest::Queryable;
    use std::cell::RefCell;
    use std::rc::Rc;
    let d = vec![Diff { name: "scheme", label: "Colour scheme", here: json!("dark"), account: json!("light") }];
    let got = Rc::new(RefCell::new(Vec::<Option<Answer>>::new()));
    let g = got.clone();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(900.0, 600.0)).build_ui(move |ui| {
        let ctx = ui.ctx().clone();
        ui.label("Drive");
        let (a, rects) = dialog(&ctx, &crate::ui::Look::LIGHT, &d);
        assert_eq!(rects.len(), 2);
        assert!(rects[0].center().x < rects[1].center().x, "Use my account's sits left of Keep the ones here");
        g.borrow_mut().push(a);
    });
    h.run();
    for w in
        ["Which settings do you want to use?", "This computer", "Your account", "Colour scheme", "Dark", "Light", "You are only asked this once."]
    {
        h.get_by_label(w);
    }
    assert!(got.borrow().iter().all(Option::is_none), "nothing answered by just showing");
    h.get_by_label("Keep the ones here").click();
    h.run();
    assert!(got.borrow().contains(&Some(Answer::KeepHere)));
    h.get_by_label("Use my account's").click();
    h.run();
    assert!(got.borrow().contains(&Some(Answer::UseAccount)));
}

#[test]
fn an_account_choice_left_here_is_not_the_next_persons_to_import_or_be_asked_about() {
    // Ada signs in: her account's dark is taken into this browser (card 142 slice 3a).
    assert_eq!(crate::scheme::follow_with(Some(&json!("dark")), "ada"), Some(crate::scheme::Scheme::Dark));
    assert_eq!(crate::scheme::load(), crate::scheme::Scheme::Dark);
    // She signs out (the engine copy is forgotten; this browser's colour scheme stays). Bob signs
    // in with an empty account: nothing here is his computer's own choice.
    let bob = read("bob", json!({}));
    let here = super::here();
    assert!(here.is_empty(), "ada's account choice is not this computer's: {here:?}");
    assert_eq!(plan(&bob, false, &here), Step::Settled, "nothing imported into bob's account, and he is not asked");
    assert_eq!(bob.raw("scheme"), None, "bob's account stays empty of a scheme");
}

#[test]
fn an_old_choice_made_on_this_computer_still_counts_and_junk_is_ignored() {
    // An old (untagged) choice from before the settings engine: imported into an empty account.
    crate::scheme::save(crate::scheme::Scheme::Dark);
    let empty = read("bob", json!({}));
    assert_eq!(plan(&empty, false, &super::here()), Step::Import(here("dark")));
    // Junk under the new key, and an old Dark switch left off, are not choices: nothing happens.
    crate::scheme::store(crate::scheme::KEY, "purple");
    assert_eq!(super::here(), Map::new(), "junk is ignored, not turned into Match system");
    assert_eq!(plan(&empty, false, &super::here()), Step::Settled, "no import, no question");
    assert_eq!(scheme_here(Some("purple"), None, None, false), None);
    assert_eq!(scheme_here(Some("purple"), Some("1"), None, false), None);
    assert_eq!(scheme_here(None, Some("0"), None, false), None);
    assert_eq!(scheme_here(None, Some("1"), None, false), Some(crate::scheme::Scheme::Dark));
    assert_eq!(scheme_here(Some("dark"), None, None, true), None, "Only on this computer: kept here on purpose");
}
