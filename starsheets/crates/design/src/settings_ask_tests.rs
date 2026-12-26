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
fn nothing_is_asked_when_equal_and_an_empty_account_starts_from_the_defaults() {
    let l = read("ann", json!({"scheme": {"v": "dark", "t": 5}}));
    assert_eq!(plan(&l, false, &here("dark")), Step::Settled, "the same choice: nothing to ask");
    assert_eq!(plan(&l, false, &Map::new()), Step::Settled, "nothing kept here: nothing to ask");
    let l = read("ann", json!({}));
    // James (11 Dec): no saved choices on the account: nothing copied, nothing asked, defaults.
    assert_eq!(plan(&l, false, &here("dark")), Step::Defaults(here("system")), "no saved choices on the account");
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
    // An old (untagged) choice: it still counts as this computer's (positive control), but an
    // empty account starts from the defaults rather than copying it (James, 11 Dec).
    crate::scheme::save(crate::scheme::Scheme::Dark);
    assert_eq!(super::here(), here("dark"));
    let empty = read("bob", json!({}));
    assert_eq!(plan(&empty, false, &super::here()), Step::Defaults(here("system")));
    let ann = read("ann", json!({"scheme": {"v": "light", "t": 5}}));
    assert!(matches!(plan(&ann, false, &super::here()), Step::Ask(_)), "with saved choices it is still asked about");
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

/// James (11 Dec): person A used this computer and signed out; person B, whose account has no
/// saved choices, signs in. B gets the defaults, never A's choices, whether A's choice was left
/// marked (slice 4 and later) or unmarked (slices 3a/3b, review r2 M1a).
#[test]
fn person_a_used_it_signed_out_person_b_signs_in_gets_the_defaults() {
    use crate::scheme::{FROM_KEY, Scheme, follow_with, load, stored};
    // Marked: Ada's account dark is taken here, she signs out.
    assert_eq!(follow_with(Some(&json!("dark")), "ada"), Some(Scheme::Dark));
    assert_eq!(load(), Scheme::Dark, "positive control: Ada's choice is in this browser");
    let bob = read("bob", json!({}));
    assert_eq!(plan(&bob, false, &super::here()), Step::Settled, "nothing to copy or ask");
    assert_eq!(follow_with(bob.raw("scheme").as_ref(), "bob"), Some(Scheme::System), "Bob starts from the default");
    assert_eq!(load(), Scheme::System, "Ada's dark is gone for Bob");
    assert_eq!(stored(FROM_KEY).as_deref(), Some("bob"));
    assert_eq!(bob.raw("scheme"), None, "nothing copied into Bob's account");
    // Ada comes back with her saved dark: she gets hers again.
    assert_eq!(follow_with(Some(&json!("dark")), "ada"), Some(Scheme::Dark));
    // Unmarked (written by live 3a/3b before the mark existed): Bob's plan writes the defaults.
    crate::scheme::save(Scheme::Dark);
    crate::scheme::forget(FROM_KEY);
    assert_eq!(super::here(), here("dark"), "positive control: an unmarked dark counts as this computer's");
    assert_eq!(plan(&bob, false, &super::here()), Step::Defaults(here("system")), "Bob: defaults, not Ada's dark");
}

/// B with saved account choices gets B's own, whatever A left here.
#[test]
fn person_b_with_saved_choices_gets_their_own() {
    use crate::scheme::{Scheme, follow_with, load};
    assert_eq!(follow_with(Some(&json!("dark")), "ada"), Some(Scheme::Dark));
    let bob = read("bob", json!({"scheme": {"v": "light", "t": 5}}));
    assert_eq!(plan(&bob, false, &super::here()), Step::Settled, "Ada's choice is not this computer's: no question");
    assert_eq!(follow_with(bob.raw("scheme").as_ref(), "bob"), Some(Scheme::Light));
    assert_eq!(load(), Scheme::Light, "Bob gets his account's light");
    assert_eq!(bob.raw("scheme"), Some(json!("light")), "Bob's account unchanged");
}

/// Review r2 M1b: turning "Only on this computer" off keeps the account's scheme here MARKED, so
/// after a sign-out it is never the next person's (neither imported nor shown to them).
#[test]
fn switching_only_here_off_marks_the_accounts_scheme() {
    use crate::scheme::{FROM_KEY, Scheme, SchemeDraft, follow_with, load, stored};
    let mut d = SchemeDraft::default();
    assert_eq!(d.switched_for(false, Some(&json!("dark")), "ada"), Some(Scheme::Dark));
    assert_eq!(load(), Scheme::Dark, "positive control: the account's dark is kept here");
    assert_eq!(stored(FROM_KEY).as_deref(), Some("ada"), "marked as Ada's account's");
    assert!(super::here().is_empty(), "not this computer's own choice");
    assert_eq!(follow_with(None, "bob"), Some(Scheme::System), "Bob with an empty account: the default");
    assert_eq!(load(), Scheme::System);
}

/// Review r3 M1: Ada leaves "Only on this computer" on with her local dark and signs out. Bob
/// never gets her switch or her dark: his defaults with an empty account, his own with saved ones.
#[test]
fn a_switch_left_on_by_one_person_is_not_the_next_persons() {
    use crate::scheme::{Scheme, follow_with, load, new_page, only_here, save, set_only_here, sign_in};
    sign_in(Some("ada"));
    assert_eq!(follow_with(Some(&json!("light")), "ada"), Some(Scheme::Light));
    set_only_here(true);
    save(Scheme::Dark);
    assert!(only_here(), "positive control: Ada's switch is on");
    assert_eq!(load(), Scheme::Dark, "positive control: Ada's local dark shows");
    sign_in(None);
    // Bob, empty account, on a new page.
    let _ = new_page();
    sign_in(Some("bob"));
    assert!(!only_here(), "Ada's switch is not Bob's");
    let bob = read("bob", json!({}));
    assert_eq!(plan(&bob, false, &super::here()), Step::Settled, "Ada's dark is not this computer's: no question");
    assert_eq!(follow_with(bob.raw("scheme").as_ref(), "bob"), Some(Scheme::System), "Bob gets the defaults");
    assert_eq!(load(), Scheme::System);
    assert_eq!(bob.raw("scheme"), None, "nothing copied into Bob's account");
    // Carol, saved light, after Ada again left dark with her switch on.
    sign_in(Some("ada"));
    let _ = new_page();
    assert_eq!(follow_with(Some(&json!("light")), "ada"), Some(Scheme::Dark), "Ada's own local dark");
    let _ = new_page();
    sign_in(Some("carol"));
    assert!(!only_here());
    assert_eq!(follow_with(Some(&json!("light")), "carol"), Some(Scheme::Light), "Carol gets her saved light");
    assert_eq!(load(), Scheme::Light);
}

/// Review r3 M1 (lead decision): Ada signs in again after Bob and gets her switch and her local
/// choice back.
#[test]
fn the_person_coming_back_gets_their_local_choice() {
    use crate::scheme::{Scheme, follow_with, load, new_page, only_here, save, set_only_here, sign_in};
    sign_in(Some("ada"));
    set_only_here(true);
    save(Scheme::Dark);
    let _ = new_page();
    sign_in(Some("bob"));
    assert_eq!(follow_with(Some(&json!("light")), "bob"), Some(Scheme::Light));
    assert_eq!(load(), Scheme::Light, "positive control: Bob's light shows");
    let _ = new_page();
    sign_in(Some("ada"));
    assert!(only_here(), "Ada's switch is on again");
    assert_eq!(follow_with(Some(&json!("light")), "ada"), Some(Scheme::Dark), "Ada's local dark, not her account's light");
    assert_eq!(load(), Scheme::Dark);
    assert!(super::here().is_empty(), "her local choice is never offered for upload");
}

/// Review r3 M1: a value kept under the old browser-wide switch (slice 3b, no owner) is ignored
/// for anyone and never uploaded; it stays stored.
#[test]
fn an_old_unowned_local_value_is_ignored() {
    use crate::scheme::{FROM_KEY, HERE_KEY, KEY, Scheme, follow_with, forget, load, new_page, only_here, save, sign_in, store, stored};
    save(Scheme::Dark);
    forget(FROM_KEY);
    assert_eq!(super::here(), here("dark"), "positive control: without the old switch an unmarked dark is this computer's");
    store(HERE_KEY, "1");
    sign_in(Some("bob"));
    assert!(!only_here(), "the old switch is nobody's");
    assert!(super::here().is_empty(), "never offered, so never uploaded");
    let bob = read("bob", json!({}));
    assert_eq!(plan(&bob, false, &super::here()), Step::Settled);
    assert_eq!(follow_with(bob.raw("scheme").as_ref(), "bob"), Some(Scheme::System), "Bob: the defaults");
    assert_eq!(stored(HERE_KEY).as_deref(), Some("1"), "browser data kept in place");
    // Same for someone with saved choices.
    store(KEY, "dark");
    forget(FROM_KEY);
    let _ = new_page();
    sign_in(Some("carol"));
    assert_eq!(follow_with(Some(&json!("light")), "carol"), Some(Scheme::Light));
    assert_eq!(load(), Scheme::Light);
}

/// Review r3 M1 / L1: two tabs share this browser's keys. Ada's second tab shows her local
/// choice; after Bob signs in, Ada's stale tab never writes her choice over Bob's.
#[test]
fn two_tabs_keep_to_their_own_person() {
    use crate::scheme::{Scheme, back_to_page, follow_with, load, new_page, save, set_only_here, sign_in};
    sign_in(Some("ada"));
    set_only_here(true);
    save(Scheme::Dark);
    assert_eq!(follow_with(Some(&json!("light")), "ada"), Some(Scheme::Dark), "tab 1 shows Ada's local dark");
    // Tab 2 (Ada).
    let tab1 = new_page();
    assert_eq!(follow_with(Some(&json!("light")), "ada"), Some(Scheme::Dark), "tab 2 shows Ada's local dark");
    assert_eq!(follow_with(Some(&json!("light")), "ada"), None, "once per page");
    // Bob signs in on tab 2.
    sign_in(Some("bob"));
    assert_eq!(follow_with(None, "bob"), Some(Scheme::System));
    // Ada's tab 1 is stale and still thinks Ada is signed in.
    let _tab2 = new_page();
    back_to_page(tab1);
    let _ = follow_with(Some(&json!("light")), "ada");
    assert_eq!(load(), Scheme::System, "a stale tab leaves Bob's look alone");
}

/// Prod check of card 325 (11 Dec): the question never stacks above another dialog or covers its
/// buttons. With another dialog open it waits (not drawn, so the other dialog's button takes a real
/// click); with a file open (`free` false) it waits; with neither it shows.
#[cfg(feature = "egui")]
#[test]
fn the_question_waits_while_another_dialog_is_open_or_a_file_is_open() {
    use egui_kittest::kittest::Queryable;
    use std::cell::Cell;
    use std::rc::Rc;
    const TITLE: &str = "Which settings do you want to use?";
    let d = vec![Diff { name: "scheme", label: "Colour scheme", here: json!("dark"), account: json!("light") }];
    let (other, free, ok) = (Rc::new(Cell::new(true)), Rc::new(Cell::new(true)), Rc::new(Cell::new(false)));
    let (o, f, k) = (other.clone(), free.clone(), ok.clone());
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(900.0, 600.0)).with_accessibility_check(false).build_ui(move |ui| {
        let ctx = ui.ctx().clone();
        // Drawn first, as the Drive shell does, then the page and any other dialog.
        let _ = show(&ctx, &crate::ui::Look::LIGHT, &d, f.get());
        ui.label("Drive");
        if o.get() {
            egui::Modal::new(egui::Id::unique("another dialog")).show(&ctx, |ui| {
                ui.label("Another dialog");
                if ui.button("OK").clicked() {
                    k.set(true);
                }
            });
        }
    });
    h.run_steps(4);
    assert!(h.query_by_label(TITLE).is_none(), "another dialog is open: the question waits");
    let at = h.get_by_label("OK").rect().center();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        h.run_steps(1);
    }
    h.run_steps(2);
    assert!(ok.get(), "a real click on the other dialog's button reaches it");
    other.set(false);
    free.set(false);
    h.run_steps(4);
    assert!(h.query_by_label(TITLE).is_none(), "a file is open: the question waits");
    free.set(true);
    h.run_steps(4);
    h.get_by_label(TITLE);
}
