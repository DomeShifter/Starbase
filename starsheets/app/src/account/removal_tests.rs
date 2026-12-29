//! Card 694, with real keys and clicks, and against what the server really answered:
//! `removal_answers.json` is made and checked by the server's `removal_answers_tests.rs`.
use egui::{Key, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::*;

struct Page {
    removal: Removal,
    asked: Vec<Request>,
}
type H = Harness<'static, Page>;

fn ann() -> Somebody {
    Somebody { username: "ann".into(), name: "Ann".into(), id: "a1".into() }
}

fn everyone() -> Vec<Somebody> {
    vec![Somebody { username: "ada".into(), name: "Ada".into(), id: "o1".into() }, ann()]
}

fn page(height: f32) -> H {
    let mut removal = Removal::default();
    removal.people("ada", everyone());
    let mut h = Harness::builder().with_size(vec2(1200.0, height)).with_accessibility_check(false).allow_missing_glyphs().build_ui_state(
        |ui, p: &mut Page| {
            let ctx = ui.ctx().clone();
            let asked = p.removal.ui(&ctx);
            p.asked.extend(asked);
        },
        Page { removal, asked: Vec::new() },
    );
    h.run_steps(2);
    h
}

fn preview() -> Json {
    json!({"username": "ann", "name": "Ann", "id": "a1", "notebooks": 1, "albums": 1, "album_pictures_left": 0, "albums_damaged": false,
        "links": 4, "links_in_bin": 0, "drives": 0, "drives_unread": [], "drives_left": {"names": [], "to": "ada", "to_name": "Ada"}})
}

fn open(h: &mut H, preview: Json) {
    let r = h.state_mut().removal.open(ann());
    h.run_steps(3);
    h.state_mut().removal.answered(r.number, Some((200, preview)));
    h.run_steps(3);
}

fn click(h: &mut H, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}

fn removes(h: &H) -> Vec<bool> {
    h.state().asked.iter().filter_map(|r| if let Ask::Remove { end, .. } = r.ask { Some(end) } else { None }).collect()
}

/// What is lost for good stands there from the first moment, and nothing can be removed until the
/// counts are there too.
#[test]
fn the_locked_pictures_are_said_before_anything_can_be_done() {
    let mut h = page(900.0);
    h.state_mut().removal.open(ann());
    h.run_steps(3);
    let words = "If Ann has pictures in Locked, nobody can open them in Starbase any more, you neither. Only Ann can take them out, before you \
                 remove Ann's account.";
    assert!(h.query_by_label(words).is_some() && h.query_by_label("Looking up what Ann has…").is_some());
    h.get_by_label("Remove").click();
    h.run_steps(3);
    assert!(h.state().asked.is_empty(), "too early");
    let n = h.state().removal.number;
    h.state_mut().removal.answered(n, Some((200, preview())));
    h.run_steps(3);
    assert!(h.query_by_label(words).is_some());
    click(&mut h, "Remove");
    assert_eq!(removes(&h), [false]);
}

/// Links stop only when that is chosen for this question; a choice from an earlier one is gone.
#[test]
fn links_stay_unless_the_switch_is_on() {
    for end in [false, true] {
        let mut h = page(900.0);
        open(&mut h, preview());
        click(&mut h, "Stop 4 public links switch");
        h.key_press(Key::Escape);
        h.run_steps(3);
        assert!(h.query_by_label("Remove Ann?").is_none() && h.state().asked.is_empty(), "Escape does nothing to anybody");
        open(&mut h, preview());
        if end {
            click(&mut h, "Stop 4 public links switch");
        }
        click(&mut h, "Remove");
        assert_eq!(removes(&h), [end]);
    }
}

#[test]
fn enter_never_removes() {
    let mut h = page(900.0);
    open(&mut h, preview());
    for _ in 0..3 {
        h.key_press(Key::Enter);
        h.run_steps(2);
    }
    assert!(h.state().asked.is_empty() && h.query_by_label("Remove Ann?").is_some());
}

/// Two clicks in one frame, or one more while it runs, remove once; Escape doesn't hide that it runs.
#[test]
fn it_is_asked_once() {
    let mut h = page(900.0);
    open(&mut h, preview());
    h.get_by_label("Remove").click();
    h.get_by_label("Remove").click();
    h.run_steps(3);
    assert_eq!(removes(&h).len(), 1);
    assert!(h.query_by_label("Removing Ann…").is_some() && h.query_by_label("Remove").is_none());
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(h.query_by_label("Removing Ann…").is_some());
}

/// A long list folds, and the buttons are in view on a low screen, also with the list open.
#[test]
fn the_buttons_stay_in_view() {
    let mut p = preview();
    p["drives_left"]["names"] = (1..=30).map(|n| json!(format!("Drive {n}"))).collect();
    let mut h = page(620.0);
    open(&mut h, p);
    assert!(h.query_by_label("Drive 3").is_some() && h.query_by_label("Drive 4").is_none());
    h.get_by_label("Show all 30").scroll_to_me();
    h.run_steps(3);
    click(&mut h, "Show all 30");
    assert!(h.query_by_label("Drive 30").is_some());
    let r = h.get_by_label("Remove").rect();
    assert!(r.bottom() < 620.0 && r.top() > 0.0, "{r:?}");
    click(&mut h, "Remove");
    assert_eq!(removes(&h).len(), 1);
}

#[test]
fn a_name_without_an_account_can_be_put_away() {
    let mut h = page(900.0);
    h.state_mut().removal.open_put_away("ann");
    h.run_steps(3);
    assert!(h.query_by_label("Put away “ann”?").is_some());
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert!(h.state().asked.is_empty());
    click(&mut h, "Put away");
    assert_eq!(h.state().asked.last().map(|r| r.ask.clone()), Some(Ask::PutAway("ann".into())));
    let n = h.state().removal.number;
    h.state_mut().removal.answered(n, Some((200, json!({"ok": true, "folder": "ada/Removed – ann", "bin_to": ["ada"], "stayed": []}))));
    h.run_steps(3);
    assert!(h.query_by_label("“ann” is put away").is_some());
    click(&mut h, "Open folder");
    assert_eq!(h.state().asked.last().map(|r| r.ask.clone()), Some(Ask::Open("ada/Removed – ann".into())));
}

#[test]
fn the_names_that_wait_are_listed_and_unreadable_is_no_empty_list() {
    let draw = |waiting: Waiting| {
        let mut h = Harness::builder().with_size(vec2(600.0, 500.0)).with_accessibility_check(false).allow_missing_glyphs().build_ui_state(
            move |ui, s: &mut (Option<String>, bool)| {
                if let Some(name) = waiting_ui(ui, &waiting, &mut s.1) {
                    s.0 = Some(name);
                }
            },
            (None, false),
        );
        h.run_steps(3);
        h
    };
    let h = draw(Ok(Vec::new()));
    assert!(h.query_by_label("Without an account").is_none());
    assert!(draw(Err(())).query_by_label_contains("can't be read just now").is_some());
    let mut h = draw(Ok(["a", "b", "c", "d"].map(String::from).to_vec()));
    assert!(h.query_by_label("d").is_none());
    let (name, button) = (h.get_by_label("a").rect(), h.get_all_by_label("Put away").next().unwrap().rect());
    assert!((name.center().y - button.center().y).abs() < 2.0, "the name is level with its button: {name:?} {button:?}");
    h.get_by_label("Show all 4").click();
    h.run_steps(3);
    assert!(h.query_by_label("d").is_some());
    h.get_all_by_label("Put away").last().unwrap().click();
    h.run_steps(2);
    assert_eq!(h.state().0.as_deref(), Some("d"));
}

/// One thing the server really did: its answers, and what was true afterwards.
struct Case(Json);

impl Case {
    fn answer(&self, key: &str) -> Answer {
        let v = &self.0[key];
        v[0].as_u64().map(|status| (u16::try_from(status).unwrap(), v[1].clone()))
    }
    fn truth(&self, key: &str) -> bool {
        self.0["truth"][key].as_bool().unwrap_or_else(|| panic!("{key} of {}", self.0["name"]))
    }
}

fn cases() -> Vec<Case> {
    let all: Vec<Json> = serde_json::from_str(include_str!("removal_answers.json")).unwrap();
    all.into_iter().map(Case).collect()
}

fn said(r: &Removal) -> (String, String, Then) {
    match &r.window.as_ref().expect("a window").step {
        Step::End(e) => (e.said.0.clone(), format!("{:?}", e.said.1), e.then.clone()),
        step => panic!("it still waits: {step:?}"),
    }
}

/// Asks what `case` was asked and answers from it, `lose` says which answers never come (None) or
/// come from a gateway. Returns the last window.
fn play(case: &Case, end: bool, lose: &mut dyn FnMut(&Ask, Answer) -> Answer) -> Option<(String, String, Then)> {
    let mut r = Removal::default();
    r.people("boss", Vec::new());
    let first = r.open(Somebody { username: "ann".into(), name: "Ann".into(), id: "ann-id".into() });
    r.answered(first.number, case.answer("preview"));
    let w = r.window.as_mut().expect("open");
    let Step::Asking(p, _) = &w.step else { return None };
    let links = p.any_link().then_some(end);
    w.step = Step::Removing(links);
    let mut asked = vec![r.ask(Ask::Remove { username: "ann".into(), id: "ann-id".into(), end })];
    let mut rounds = 0;
    while let Some(q) = asked.pop() {
        rounds += 1;
        assert!(rounds < 12, "it never ends");
        let answer = match &q.ask {
            Ask::Remove { .. } => case.answer("answer"),
            Ask::People => case.answer("people"),
            Ask::Look(_) => case.answer("again"),
            Ask::Waiting => case.answer("waiting"),
            Ask::Refresh => continue,
            ask => panic!("nobody asked for {ask:?}"),
        };
        let answer = lose(&q.ask, answer);
        let next = r.answered(q.number, answer);
        assert!(!next.iter().any(|q| matches!(q.ask, Ask::Remove { .. } | Ask::PutAway(_))), "an answer never changes anything by itself");
        // The same answer once more, late: it changes nothing.
        let before = r.window.as_ref().map(|w| w.step.clone());
        r.answered(q.number, Some((200, json!({"ok": true}))));
        assert_eq!(r.window.as_ref().map(|w| w.step.clone()), before);
        asked.extend(next);
    }
    Some(said(&r))
}

/// The sentences against what the server really did, for every step it can fail or stop at.
fn check(case: &Case, end: bool, (title, body, then): &(String, String, Then), sure: bool) {
    let at = format!("{}, end {end}: {title} / {body}", case.0["name"]);
    let (account, waits) = (case.truth("account"), case.truth("waits"));
    match title.as_str() {
        "Ann is removed" => {
            assert!(!account && !waits, "{at}");
            assert_eq!(body.contains("have stopped."), !case.truth("opens"), "{at}");
            assert_eq!(body.contains("were not stopped."), case.truth("opens"), "{at}");
            assert_eq!(body.contains("Files: in “Removed – ann”"), case.truth("folder"), "{at}");
        }
        "Ann still has an account" => assert!(account, "{at}"),
        "Not everything is put away yet" => {
            assert!(body.contains("Ann is removed."), "{at}");
            assert!(!account && waits && *then == Then::PutAway, "{at}");
            // Whether the links were stopped, only when the server said it.
            let stopped = body.contains("Public links to Ann's files have stopped.");
            assert!(!stopped || !case.truth("opens"), "{at}");
            assert!(!sure || stopped || case.truth("opens"), "{at}");
        }
        "Ann has no account any more" => assert!(!account && !waits, "{at}"),
        // These say that it isn't known.
        "No answer from the server" => assert!(account && !sure, "{at}"),
        "Ann may be removed already" => assert!(!sure, "{at}"),
        _ => panic!("{at}"),
    }
    if body.contains("Ann can still sign in") {
        assert!(account && *then == Then::LookAgain, "{at}");
    }
}

#[test]
fn every_answer_of_the_server_is_told_as_it_is() {
    let mut titles = std::collections::BTreeSet::new();
    for case in cases() {
        let end = case.0["end"].as_bool().unwrap();
        let Some(end_of) = play(&case, end, &mut |_, a| a) else { panic!("no question for {}", case.0["name"]) };
        // No answer to the removal itself: a stop. The rest was read.
        let sure = case.answer("answer").is_some();
        check(&case, end, &end_of, sure);
        titles.insert(end_of.0);
    }
    assert!(titles.len() >= 4, "not much happened: {titles:?}");
}

/// Answers are lost at random, or a gateway answers instead: what is said is still true.
#[test]
fn lost_answers_never_make_a_sentence_untrue() {
    let all = cases();
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    for _ in 0..4000 {
        let case = &all[usize::try_from(next(all.len() as u64)).unwrap()];
        let end = case.0["end"].as_bool().unwrap();
        let mut lost = case.answer("answer").is_none();
        let end_of = play(case, end, &mut |ask, answer| match next(5) {
            0 => {
                lost = true;
                None
            }
            1 => {
                lost = true;
                Some((502, Json::Null))
            }
            // The server gives an empty list when it can't read the accounts.
            2 if *ask == Ask::People => {
                lost = true;
                Some((200, json!([])))
            }
            _ => answer,
        });
        check(case, end, &end_of.expect("a question"), !lost);
    }
}

/// "Put away", with each answer the server really gave, and with it lost.
#[test]
fn what_putting_away_did_is_told_as_it_is() {
    let (mut seen, mut others) = (0, 0);
    for case in cases().iter().filter(|c| c.truth("waits")) {
        assert!(words::put_away_does("ann").contains("Putting it away doesn't change public links."));
        assert_eq!(case.truth("opens"), case.truth("opens_after"), "{}", case.0["name"]);
        let another = case.0["put_by"] != "boss";
        for lost in [false, true] {
            let mut r = Removal::default();
            r.people(case.0["put_by"].as_str().unwrap(), Vec::new());
            r.open_put_away("ann");
            r.window.as_mut().unwrap().step = Step::Putting;
            let q = r.ask(Ask::PutAway("ann".into()));
            let answer = if lost { None } else { case.answer("put") };
            for q in r.answered(q.number, answer) {
                if q.ask == Ask::Waiting {
                    r.answered(q.number, case.answer("waiting_after"));
                }
            }
            let (title, body, then) = said(&r);
            let at = format!("{}, lost {lost}: {title} / {body}", case.0["name"]);
            match title.as_str() {
                "“ann” is put away" => {
                    assert!(!lost && !case.truth("waits_after"), "{at}");
                    assert_eq!(body.contains("stay deleted"), case.truth("stayed"), "{at}");
                    // boss has the folder, whoever asked.
                    assert!(case.truth("folder_after"), "{at}");
                    assert_eq!(body.contains("in “Removed – ann” in your Drive"), !another, "{at}");
                    assert_eq!(body.contains("Files: in Boss's Drive") && body.contains("1 album: with Boss's"), another, "{at}");
                    assert_eq!(then == Then::Nothing, another, "{at}");
                    others += usize::from(another);
                }
                "“ann” is put away already" => assert!(lost && !case.truth("waits_after"), "{at}"),
                "Not everything is put away yet" => assert!(case.truth("waits_after") && then == Then::PutAgain, "{at}"),
                "No answer from the server" => assert!(lost && case.truth("waits_after"), "{at}"),
                _ => panic!("{at}"),
            }
            seen += 1;
        }
    }
    assert!(seen > 0 && others == 1, "{seen} {others}");
}

/// Somebody else has the username by now: that person is not "still there", and not removed.
#[test]
fn another_account_under_the_name_is_not_the_one_that_was_shown() {
    let mut r = Removal::default();
    r.people("ada", everyone());
    let q = r.open(ann());
    let mut other = preview();
    other["id"] = json!("a2");
    r.answered(q.number, Some((200, other)));
    assert_eq!(said(&r).0, "Ann has no account any more");

    // The same after a removal without an answer: the username is there again, the account isn't.
    let q = r.open(ann());
    let mut same = preview();
    same["id"] = json!("a1");
    r.answered(q.number, Some((200, same)));
    r.window.as_mut().unwrap().step = Step::Removing(None);
    let q = r.ask(Ask::Remove { username: "ann".into(), id: "a1".into(), end: false });
    let people = r.answered(q.number, None).remove(0);
    assert_eq!(people.ask, Ask::People);
    let list = json!([{"username": "ada", "id": "o1"}, {"username": "ann", "id": "a2"}]);
    let waiting = r.answered(people.number, Some((200, list))).remove(0);
    assert_eq!(waiting.ask, Ask::Waiting);
    r.answered(waiting.number, Some((200, json!({"folders": []}))));
    assert_eq!(said(&r).0, "Ann has no account any more");
}
