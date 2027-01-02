//! Card 142 slice 2: the settings copy as plain data. Answers are shaped exactly like the
//! server's (`{"settings": {name: {"v", "t"}}, "now": millis}`, spaces.rs / main.rs routes).
use super::*;

fn answer(settings: Value) -> Value {
    json!({ "settings": settings, "now": 5000 })
}

#[test]
fn a_choice_is_used_at_once_and_sent_once_after_the_pause() {
    let mut l = Local::new("ann");
    l.set("drive.view", json!("grid"), 1000).unwrap();
    l.set("compact", json!(true), 1100).unwrap();
    assert_eq!(l.get("drive.view"), Some(json!("grid")), "used before the server answers");
    assert_eq!(l.save_due(1500, false), None, "a run of changes waits for the pause");
    let body = l.save_due(1100 + DEBOUNCE_MS, false).expect("due after the pause");
    assert_eq!(body["changes"]["drive.view"], json!({"v": "grid", "t": 1000}));
    assert_eq!(body["changes"]["compact"], json!({"v": true, "t": 1100}));
    assert_eq!(l.save_due(9999, false), None, "one save on its way at a time");
    l.sent(200, Some(&answer(json!({"drive.view": {"v": "grid", "t": 1000}, "compact": {"v": true, "t": 1100}}))), 3000);
    assert!(l.pending().is_empty());
    assert_eq!(l.save_due(99_999, false), None, "nothing left to send");
    assert_eq!(l.get("compact"), Some(json!(true)));
}

#[test]
fn leaving_the_page_sends_at_once() {
    let mut l = Local::new("ann");
    l.set("compact", json!(true), 1000).unwrap();
    assert!(l.save_due(1001, true).is_some());
}

#[test]
fn a_refused_value_is_never_kept_or_sent() {
    let mut l = Local::new("ann");
    assert!(l.set("scheme", json!("purple"), 1).is_err());
    assert!(l.set("bank", json!("x"), 1).is_err());
    assert!(l.pending().is_empty());
    l.set("author_name", json!("A\u{202E}nn"), 1).unwrap();
    assert_eq!(l.get("author_name"), Some(json!("Ann")), "tidied the same way as the server");
}

#[test]
fn another_computers_choice_shows_after_focus_and_a_newer_one_here_is_kept() {
    let mut l = Local::new("ann");
    l.fetched(&json!({"scheme": {"v": "light", "t": 10}})).unwrap();
    assert!(!l.focus(true), "already focused");
    assert!(!l.focus(false));
    assert!(l.focus(true), "focus came back: ask the server again");
    // Computer B chose dark and grid meanwhile; here compact was chosen later, not yet sent.
    l.set("compact", json!(false), 50).unwrap();
    l.fetched(&json!({"scheme": {"v": "dark", "t": 40}, "drive.view": {"v": "grid", "t": 41}, "compact": {"v": true, "t": 30}})).unwrap();
    assert_eq!(l.get("scheme"), Some(json!("dark")));
    assert_eq!(l.get("drive.view"), Some(json!("grid")));
    assert_eq!(l.get("compact"), Some(json!(false)), "a newer choice here is not undone by an older one there");
    assert_eq!(l.pending(), vec!["compact"]);
    // And an older pending choice gives way to the newer one on the server.
    l.fetched(&json!({"compact": {"v": true, "t": 60}})).unwrap();
    assert_eq!(l.get("compact"), Some(json!(true)));
    assert!(l.pending().is_empty());
}

#[test]
fn a_reset_reads_as_the_default() {
    let mut l = Local::new("ann");
    l.fetched(&json!({"scheme": {"v": null, "t": 10}})).unwrap();
    assert_eq!(l.get("scheme"), None);
    l.set("scheme", Value::Null, 20).unwrap();
    assert_eq!(l.save_due(20 + DEBOUNCE_MS, false).unwrap()["changes"]["scheme"], json!({"v": null, "t": 20}));
}

#[test]
fn an_answer_that_does_not_read_cleanly_changes_nothing() {
    let mut l = Local::new("ann");
    l.fetched(&json!({"scheme": {"v": "dark", "t": 10}})).unwrap();
    for bad in [Value::Null, json!("junk"), json!({"scheme": {"v": "purple", "t": 11}}), json!({"scheme": {"v": "light"}})] {
        assert!(l.fetched(&bad).is_err(), "{bad}");
        assert_eq!(l.get("scheme"), Some(json!("dark")), "{bad}");
    }
}

#[test]
fn a_failed_save_stays_pending_and_is_tried_again_later_or_on_focus() {
    let mut l = Local::new("ann");
    l.set("compact", json!(true), 1000).unwrap();
    assert!(l.save_due(2000, false).is_some());
    l.sent(0, None, 2000); // offline
    assert_eq!(l.pending(), vec!["compact"]);
    assert_eq!(l.save_due(3000, false), None, "waits before trying again");
    assert!(l.save_due(2000 + RETRY_MS, false).is_some());
    l.sent(503, Some(&json!({"error": "Your saved settings are damaged; nothing changed."})), 40_000);
    assert_eq!(l.save_due(41_000, false), None);
    l.focus(false);
    l.focus(true);
    assert!(l.save_due(41_001, false).is_some(), "focus coming back tries again at once");
    // A 200 whose body is not the server's shape is not believed either.
    l.sent(200, Some(&json!({"settings": "junk"})), 42_000);
    assert_eq!(l.pending(), vec!["compact"]);
}

#[test]
fn a_change_made_while_a_save_is_on_its_way_is_not_lost() {
    let mut l = Local::new("ann");
    l.set("drive.view", json!("grid"), 1000).unwrap();
    assert!(l.save_due(2000, false).is_some());
    l.set("drive.view", json!("list"), 2100).unwrap();
    l.sent(200, Some(&answer(json!({"drive.view": {"v": "grid", "t": 1000}}))), 2200);
    assert_eq!(l.get("drive.view"), Some(json!("list")));
    assert_eq!(l.save_due(2100 + DEBOUNCE_MS, false).unwrap()["changes"]["drive.view"]["v"], "list");
}

#[test]
fn a_refused_save_is_dropped_not_sent_forever() {
    let mut l = Local::new("ann");
    l.set("compact", json!(true), 1000).unwrap();
    assert!(l.save_due(2000, false).is_some());
    l.sent(400, Some(&json!({"error": "That is not a value 'compact' can take."})), 2000);
    assert!(l.pending().is_empty());
}

#[test]
fn a_fast_browser_clock_clamped_by_the_server_is_not_pending_forever() {
    let mut l = Local::new("ann");
    l.set("compact", json!(true), 9_000_000).unwrap();
    assert!(l.save_due(9_000_000 + DEBOUNCE_MS, false).is_some());
    l.sent(200, Some(&answer(json!({"compact": {"v": true, "t": 5000}}))), 9_001_000);
    assert!(l.pending().is_empty(), "the server's answer settles it");
    assert_eq!(l.get("compact"), Some(json!(true)));
}

#[test]
fn the_copy_belongs_to_one_person_only() {
    let mut ann = Local::new("ann");
    ann.fetched(&json!({"scheme": {"v": "dark", "t": 10}})).unwrap();
    ann.set("compact", json!(true), 20).unwrap();
    let kept = ann.to_cache();
    let again = Local::from_cache(Some(&kept), "ann");
    assert_eq!((again.get("scheme"), again.get("compact"), again.pending()), (Some(json!("dark")), Some(json!(true)), vec!["compact"]));
    let bob = Local::from_cache(Some(&kept), "bob");
    assert_eq!((bob.get("scheme"), bob.get("compact")), (None, None), "Bob never sees Ann's copy");
    assert!(bob.pending().is_empty(), "and never sends Ann's choices as his");
    assert_eq!(Local::from_cache(Some(&kept), "").get("scheme"), None);
    // A damaged or tampered copy is not used.
    for bad in ["{not json", r#"{"owner":"ann","known":{"scheme":{"v":"purple","t":1}},"pending":{}}"#, r#"{"owner":"ann"}"#] {
        assert_eq!(Local::from_cache(Some(bad), "ann"), Local::new("ann"), "{bad}");
    }
}

#[test]
fn the_test_hook_only_answers_its_own_command_and_checks_its_input() {
    assert!(super::test_run("home:open", &json!({})).is_none());
    assert!(super::test_run("settings:set", &json!({"value": "dark"})).unwrap().is_err(), "needs a name");
    // Natively nobody is signed in, so a choice is refused rather than silently kept.
    assert!(super::test_run("settings:set", &json!({"name": "scheme", "value": "dark"})).unwrap().is_err());
    let mut snap = json!({"screen": "home"});
    super::test_state(&mut snap);
    assert_eq!(snap, json!({"screen": "home"}));
}

#[test]
fn another_person_signing_in_drops_the_copy_and_nothing_is_stored_under_the_first() {
    // Review M1: Ann's tab left open, Ann signs out, Bob signs in, the tab gets focus again.
    let mut l = Local::new("ada");
    l.set("compact", json!(true), 1000).unwrap();
    let body = l.save_due(2000, true).expect("due");
    assert_eq!(body["for"], "ada", "every save says whose choices it holds");
    // Before the send, the browser learns the owner is now bob: the copy goes, nothing is sent.
    let mut early = l.clone();
    early.sending = None;
    assert!(!early.owned_by("bob"));
    assert!(early.pending().is_empty() && early.save_due(9000, true).is_none());
    // Or the send went out and the server said 409 (written nothing): dropped, not kept for ada.
    l.sent(409, Some(&json!({"error": "signed in as someone else"})), 2100);
    assert!(l.dropped() && l.pending().is_empty());
    assert_eq!(l.get("compact"), None);
    assert_eq!(l.save_due(99_999, true), None, "nothing is sent again");
    let cache: Value = serde_json::from_str(&l.to_cache()).unwrap();
    assert_eq!(cache["owner"], "", "nothing stored under ada");
    assert_eq!(cache["pending"], json!({}));
    assert_eq!(cache["known"], json!({}));
    assert!(Local::from_cache(Some(&l.to_cache()), "ada").pending().is_empty());
}

/// `GET /api/info` exactly as main.rs answers it for a signed-in person (auth.rs `User::json`).
fn info(user: Option<&str>, settings: Value) -> Value {
    json!({
        "location": "", "auth": true, "signed_in": user.is_some(), "setup": false, "signup": false, "signup_code": false,
        "user": user.map(|u| json!({ "username": u, "name": u, "colour": "", "owner": false, "version": "v1" })),
        "two_step": false, "appearance": null, "settings": settings, "sso": null,
    })
}

#[test]
fn the_focus_catch_up_stores_nothing_from_another_person() {
    // Ann's tab; Bob signed in elsewhere in this browser. Bob's answer must not become Ann's copy.
    let mut l = Local::new("ann");
    l.fetched(&json!({"scheme": {"v": "light", "t": 10}})).unwrap();
    l.set("compact", json!(true), 1000).unwrap();
    assert!(l.caught_up(&info(Some("bob"), json!({"scheme": {"v": "dark", "t": 20}, "author_name": {"v": "Bob", "t": 20}}))).is_err());
    assert!(l.dropped(), "the copy is dropped, nothing kept for Ann or Bob");
    assert_eq!(l.get("scheme"), None, "Bob's scheme is not stored");
    assert_eq!(l.get("author_name"), None, "Bob's name is not stored");
    assert!(l.pending().is_empty());
    assert_eq!(Local::from_cache(Some(&l.to_cache()), "ann").get("author_name"), None, "nothing of Bob's reaches Ann later");
}

#[test]
fn the_focus_catch_up_with_nobody_or_no_settings_changes_nothing() {
    let mut l = Local::new("ann");
    l.fetched(&json!({"scheme": {"v": "light", "t": 10}})).unwrap();
    assert!(l.caught_up(&info(Some("ann"), Value::Null)).is_err(), "settings missing");
    assert_eq!((l.owner(), l.get("scheme")), ("ann", Some(json!("light"))), "kept as it was");
}

#[test]
fn the_focus_catch_up_takes_the_same_persons_newer_choice() {
    let mut l = Local::new("ann");
    l.fetched(&json!({"scheme": {"v": "light", "t": 10}})).unwrap();
    l.caught_up(&info(Some("ann"), json!({"scheme": {"v": "dark", "t": 20}}))).unwrap();
    assert_eq!(l.get("scheme"), Some(json!("dark")));
}

/// Card 142 slice 3b: Reset needs the server's answer first; a cached copy alone may miss
/// choices made elsewhere, which Undo could not put back.
#[test]
fn reset_is_refused_until_the_server_has_answered() {
    let cached = json!({"owner": "ann", "known": {"compact": {"v": true, "t": 10}}, "pending": {}}).to_string();
    let mut l = Local::from_cache(Some(&cached), "ann");
    assert!(l.reset(2000).is_err());
    assert_eq!(l.get("compact"), Some(json!(true)), "nothing changed");
    assert!(l.pending().is_empty());
}

/// Reset writes a dated empty value for every name in use (so other computers follow); Undo puts
/// back only what is still at the default, and only for the person whose reset it was.
#[test]
fn reset_saves_dated_empty_values_and_undo_puts_back_only_its_own() {
    let mut l = Local::new("ann");
    let server = json!({"scheme": {"v": "dark", "t": 100}, "compact": {"v": true, "t": 200}, "drive.view": {"v": "grid", "t": 300}});
    l.fetched(&server).unwrap();
    let before = l.reset(2000).unwrap();
    assert_eq!(before.len(), 3);
    for n in ["scheme", "compact", "drive.view"] {
        assert_eq!(l.get(n), None, "{n} is back at its default");
        assert_eq!(l.raw(n), Some(Value::Null), "{n} is saved as an empty value");
    }
    let body = l.save_due(2000 + DEBOUNCE_MS, false).unwrap();
    assert_eq!(body["changes"]["scheme"], json!({"v": null, "t": 2000}), "dated, so it wins on every computer");
    // Another computer chose a view again before Undo: that newer choice stays.
    l.sent(
        200,
        Some(&json!({"settings": {"scheme": {"v": null, "t": 2000}, "compact": {"v": null, "t": 2000}, "drive.view": {"v": "list", "t": 2500}}})),
        2600,
    );
    assert!(l.undo_reset("bob", &before, 3000).is_err(), "someone else's undo changes nothing");
    assert_eq!(l.get("scheme"), None);
    let mut back = l.undo_reset("ann", &before, 3000).unwrap();
    back.sort();
    assert_eq!(back, vec!["compact".to_string(), "scheme".to_string()]);
    assert_eq!(l.get("scheme"), Some(json!("dark")));
    assert_eq!(l.get("compact"), Some(json!(true)));
    assert_eq!(l.get("drive.view"), Some(json!("list")), "a newer choice is never overwritten by Undo");
}

#[test]
fn the_focus_catch_up_with_nobody_signed_in_drops_the_copy() {
    // Ann signed out in another tab: her copy must not be written back into the browser.
    let mut l = Local::new("ann");
    l.fetched(&json!({"scheme": {"v": "light", "t": 10}})).unwrap();
    l.set("compact", json!(true), 1000).unwrap();
    assert!(l.caught_up(&info(None, Value::Null)).is_err());
    assert!(l.dropped(), "nothing of Ann's is kept once nobody is signed in");
    let mut m = Local::new("ann");
    m.fetched(&json!({"scheme": {"v": "light", "t": 10}})).unwrap();
    assert!(m.caught_up(&json!({"signed_in": false, "user": {"username": ""}, "settings": {}})).is_err());
    assert!(m.dropped());
}

/// Card 349: a sign-in page or a gateway answers in place of Starbase. That says nothing about who is signed
/// in: a choice not sent yet stays, and is sent later.
#[test]
fn s349h_the_focus_catch_up_with_a_page_that_is_not_the_servers_keeps_the_copy() {
    for answer in [json!({}), json!({"ok": true}), json!({"user": null}), Value::Null, json!("hello"), json!([])] {
        let mut l = Local::new("ann");
        l.fetched(&json!({"scheme": {"v": "light", "t": 10}})).unwrap();
        l.set("compact", json!(true), 1000).unwrap();
        assert!(l.caught_up(&answer).is_err(), "{answer}");
        assert!(!l.dropped(), "{answer}");
        assert_eq!((l.get("scheme"), l.get("compact")), (Some(json!("light")), Some(json!(true))), "{answer}");
        assert!(!l.pending().is_empty(), "{answer}: still to be sent");
    }
}

/// Card 518: what counts as no answer. It is never "no settings": nothing is made up, stored or sent from it.
#[test]
fn s518_a_page_opened_at_a_busy_server_knows_nothing_until_the_server_itself_answers() {
    let kept = || Some(json!({"owner": "ann", "known": {"compact": {"v": true, "t": 10}}, "pending": {}}).to_string());
    let mut copy = None;
    for none in [None, Some(json!({"error": "starting"})), Some(json!("hello")), Some(Value::Null)] {
        assert!(!take_answer(&mut copy, none.as_ref(), kept), "{none:?}: ask again");
        assert_eq!(copy, None, "{none:?}");
    }
    assert!(take_answer(&mut copy, Some(&info(Some("ann"), json!({"scheme": {"v": "dark", "t": 20}}))), kept));
    let l = copy.as_ref().unwrap();
    assert!(l.is_fresh() && l.owner() == "ann" && l.pending().is_empty());
    assert_eq!((l.get("scheme"), l.get("compact")), (Some(json!("dark")), None), "the server's answer, whole");

    let mut nobody = None;
    assert!(take_answer(&mut nobody, Some(&info(None, Value::Null)), kept), "nobody signed in is an answer");
    assert_eq!(nobody, None);
}

/// The answer names the person but holds no readable settings: the browser's copy is used, the question is asked
/// again, and nothing is sent.
#[test]
fn s518_an_answer_without_readable_settings_is_asked_again_and_not_taken_for_none() {
    let kept = || Some(json!({"owner": "ann", "known": {"compact": {"v": true, "t": 10}}, "pending": {}}).to_string());
    let mut copy = None;
    assert!(!take_answer(&mut copy, Some(&info(Some("ann"), Value::Null)), kept), "ask again");
    let l = copy.as_mut().unwrap();
    assert!(!l.is_fresh(), "what waits for the server's answer still waits");
    assert_eq!(l.get("compact"), Some(json!(true)));
    assert_eq!(l.save_due(99_999, true), None, "nothing is written back");
    // Chosen before the next try: the times decide.
    l.set("scheme", json!("light"), 500).unwrap();
    l.asking();
    assert!(take_answer(&mut copy, Some(&info(Some("ann"), json!({"scheme": {"v": "dark", "t": 9000}}))), || None));
    let l = copy.unwrap();
    assert!(l.is_fresh());
    assert_eq!((l.get("scheme"), l.get("compact")), (Some(json!("dark")), None));
}

#[test]
fn s518_a_late_answer_never_undoes_what_was_chosen_since_the_question() {
    let mut l = Local::new("ann");
    l.fetched(&json!({"compact": {"v": true, "t": 10}})).unwrap();
    l.set("drive.view", json!("grid"), 100).unwrap();
    l.asking();
    let mut copy = Some(l);
    assert!(!take_answer(&mut copy, None, || None));
    // Every try is a new question: only what is chosen after the last one is newer than its answer.
    let l = copy.as_mut().unwrap();
    l.set("scheme", json!("light"), 200).unwrap();
    l.asking();
    l.set("compact", json!(false), 300).unwrap();
    let server = json!({"scheme": {"v": "dark", "t": 5000}, "compact": {"v": true, "t": 5001}, "drive.view": {"v": "list", "t": 5002}});
    assert!(take_answer(&mut copy, Some(&info(Some("ann"), server)), || None));
    let l = copy.as_mut().unwrap();
    assert_eq!(l.get("compact"), Some(json!(false)), "chosen while the question was out");
    assert_eq!((l.get("scheme"), l.get("drive.view")), (Some(json!("dark")), Some(json!("list"))), "chosen before it: the newer one wins");
    let changes = &l.save_due(9000, false).expect("saved now")["changes"];
    assert_eq!(*changes, json!({"compact": {"v": false, "t": 5002}}), "newer than the server's, so it takes it");
    // The question is closed: the next answer goes by the times again.
    l.sent(0, None, 9000);
    l.fetched(&json!({"compact": {"v": true, "t": 6000}})).unwrap();
    assert_eq!(l.get("compact"), Some(json!(true)));
}

/// This computer is offline while something is chosen on it, and another one chooses too: the later choice wins, whichever
/// it is, however often this page asked in between.
#[test]
fn s518_the_later_choice_wins_when_a_computer_comes_back() {
    for (here, there, wins) in [(1_000, 5_000, "dark"), (5_000, 1_000, "light")] {
        let mut l = Local::new("ann");
        l.fetched(&json!({"scheme": {"v": "system", "t": 10}})).unwrap();
        l.asking();
        let mut copy = Some(l);
        assert!(!take_answer(&mut copy, None, || None));
        copy.as_mut().unwrap().set("scheme", json!("light"), here).unwrap();
        copy.as_mut().unwrap().asking();
        assert!(!take_answer(&mut copy, None, || None));
        copy.as_mut().unwrap().asking();
        assert!(take_answer(&mut copy, Some(&info(Some("ann"), json!({"scheme": {"v": "dark", "t": there}}))), || None));
        let mut l = copy.unwrap();
        assert_eq!(l.get("scheme"), Some(json!(wins)), "here {here}, there {there}");
        assert_eq!(l.save_due(9_000, false).is_some(), wins == "light", "only the later one is sent");
    }
}

#[test]
fn s518_a_failed_question_leaves_an_open_page_as_it_is_and_another_persons_answer_ends_it() {
    let mut l = Local::new("ann");
    l.fetched(&json!({"scheme": {"v": "dark", "t": 10}})).unwrap();
    l.set("compact", json!(true), 100).unwrap();
    l.asking();
    let before = l.clone();
    let mut copy = Some(l);
    for none in [None, Some(json!({"error": "busy"})), Some(info(Some("ann"), Value::Null))] {
        assert!(!take_answer(&mut copy, none.as_ref(), || None), "{none:?}");
        assert_eq!(copy.as_ref(), Some(&before), "{none:?}");
    }
    assert!(take_answer(&mut copy, Some(&info(Some("bob"), json!({}))), || None));
    assert!(copy.unwrap().dropped());
}

#[test]
fn s518_the_question_is_asked_again_ever_slower_until_it_is_answered() {
    let mut q = Question::OPENED;
    let mut now = 1_000_000;
    for wait in [1.0, 2.0, 4.0, 8.0, 15.0, 15.0] {
        assert!(q.due(now));
        assert_eq!(q.heard(false, now), Some(wait));
        let next = now + (wait * 1000.0) as u64;
        assert!(!q.due(next - 1), "{wait}");
        now = next;
    }
    assert!(q.due(now));
    assert_eq!(q.heard(true, now), None);
    assert!(!q.due(now + 3_600_000), "answered: not asked again by itself");
    q.ask();
    assert!(q.due(now), "focus came back");
    let now = 9_000_000;
    assert_eq!(q.heard(false, now), Some(1.0), "and the waits start again from 1 s");
    assert!(!q.due(now) && q.due(now - 3_600_000), "a clock set back an hour is not an hour's wait");
    q.ask();
    assert!(q.due(now), "focus doesn't wait for the next try");
}

/// A page nobody touches draws no frames by itself: it is told when the save is due, also the next try of one that failed.
#[test]
fn s518_what_waits_says_when_it_can_be_saved() {
    let mut l = Local::new("ada");
    assert_eq!(l.save_at(), None, "nothing waits");
    l.set("compact", json!(true), 5_000).unwrap();
    let at = l.save_at().unwrap();
    assert!(l.clone().save_due(at - 1, false).is_none() && l.save_due(at, false).is_some());
    assert_eq!(l.save_at(), None, "on its way");
    l.sent(503, None, 7_000);
    let at = l.save_at().unwrap();
    assert!(l.clone().save_due(at - 1, false).is_none() && l.save_due(at, false).is_some(), "tried again");
}

/// Card 691: a new choice of region that the server can't take yet waits, and the person is told why, once.
#[test]
fn a_region_the_server_cant_take_yet_is_told_once_and_stays_chosen() {
    let mut l = Local::new("ann");
    let why = json!({"error": "The dates in your files can't be noted."});
    l.set("sheets.formats", json!({"locale": 1}), 1000).unwrap();
    for (at, told) in [(2000, true), (40_000, false)] {
        assert!(l.save_due(at, false).is_some());
        l.sent(503, Some(&why), at);
        assert_eq!(l.take_refusal().as_deref(), told.then_some("The dates in your files can't be noted."), "{at}");
        assert_eq!((l.take_refusal(), l.pending()), (None, vec!["sheets.formats"]));
    }
    // Taken now; a later refusal is news again.
    assert!(l.save_due(80_000, false).is_some());
    l.sent(200, Some(&answer(json!({"sheets.formats": {"v": {"locale": 1}, "t": 1000}}))), 80_000);
    assert_eq!((l.take_refusal(), l.pending().len()), (None, 0));
    l.set("sheets.formats", json!({"locale": 11}), 90_000).unwrap();
    assert!(l.save_due(95_000, false).is_some());
    l.sent(503, Some(&why), 95_000);
    assert!(l.take_refusal().is_some());
    // Other settings wait without a word, as before.
    let mut other = Local::new("ann");
    other.set("compact", json!(true), 1000).unwrap();
    assert!(other.save_due(2000, false).is_some());
    other.sent(503, Some(&why), 2000);
    assert_eq!(other.take_refusal(), None);
}
