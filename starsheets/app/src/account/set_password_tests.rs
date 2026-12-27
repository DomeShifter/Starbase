//! Card 689, with real keys and clicks: a page with the rows' "⋮" and the window. `asked` is what
//! the page would send to the server.
use egui::{Event, Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use starbase_design::ui::Confirm;

use super::*;

const SET: &str = "Set a new password…";
const REMOVE: &str = "Remove…";

struct Page {
    /// (username, name, owner); "ada" is the signed-in owner.
    people: Vec<(&'static str, &'static str, bool)>,
    sso_only: bool,
    picked: Vec<(Pick, String)>,
    window: NewPassword,
    asked: Vec<Request>,
}
type H = Harness<'static, Page>;

fn page(sso_only: bool) -> H {
    let people = vec![("ada", "Ada", true), ("olga", "Olga", true), ("ben", "Ben", false)];
    let page = Page { people, sso_only, picked: Vec::new(), window: NewPassword::default(), asked: Vec::new() };
    let mut h = Harness::builder().with_size(vec2(1200.0, 800.0)).with_accessibility_check(false).allow_missing_glyphs().build_ui_state(
        |ui, p: &mut Page| {
            for (username, name, owner) in p.people.clone() {
                let (set, remove) = (may_set(p.sso_only, "ada", username, owner), !owner && username != "ada");
                if let Some(pick) = more(ui, username, name, set, remove) {
                    p.picked.push((pick, username.to_string()));
                }
            }
            let ctx = ui.ctx().clone();
            p.asked.extend(p.window.ui(&ctx));
        },
        page,
    );
    h.run_steps(3);
    h
}

fn ben() -> Who {
    Who { username: "ben".into(), name: "Ben".into(), ..Who::default() }
}

fn open(h: &mut H, who: Who) -> u64 {
    let ctx = h.ctx.clone();
    let opening = h.state_mut().window.open(&ctx, who);
    h.run_steps(4);
    opening
}

fn write(h: &mut H, text: &str) {
    h.event(Event::Text(text.into()));
    h.run_steps(2);
}

fn press(h: &mut H, key: Key) {
    h.key_press(key);
    h.run_steps(3);
}

fn typed(h: &H) -> Option<&str> {
    h.state().window.window.as_ref().map(|w| w.typed.as_str())
}

fn answer(h: &mut H, opening: u64, answer: Result<(), String>) -> Option<Result<String, String>> {
    let ctx = h.ctx.clone();
    let asked = Asked { opening, name: "Ben".into(), linked: false };
    let said = h.state_mut().window.answered(&ctx, &asked, answer);
    h.run_steps(4);
    said
}

/// What the "⋮" of `username` offers; None: there is no "⋮".
fn offered(h: &mut H, name: &str) -> Option<Vec<&'static str>> {
    let button = format!("More options for {name}");
    h.query_by_label(&button)?.click();
    h.run_steps(4);
    let rows = [SET, REMOVE].into_iter().filter(|l| h.query_by_label(l).is_some()).collect();
    press(h, Key::Escape);
    assert!(h.query_by_label(SET).is_none() && h.query_by_label(REMOVE).is_none(), "the menu is closed again");
    Some(rows)
}

#[test]
fn it_is_offered_where_the_server_allows_it_and_never_for_yourself() {
    let mut h = page(false);
    assert_eq!(offered(&mut h, "Ada"), None, "your own row");
    assert_eq!(offered(&mut h, "Olga"), Some(vec![SET]), "another owner");
    assert_eq!(offered(&mut h, "Ben"), Some(vec![SET, REMOVE]));
    let mut h = page(true);
    assert_eq!(offered(&mut h, "Ada"), None);
    assert_eq!(offered(&mut h, "Olga"), Some(vec![SET]), "owners sign in with a password there too");
    assert_eq!(offered(&mut h, "Ben"), Some(vec![REMOVE]), "a password would be no use to him there");
}

#[test]
fn a_pick_says_which_and_whose() {
    let mut h = page(false);
    for (row, pick) in [(SET, Pick::NewPassword), (REMOVE, Pick::Remove)] {
        h.get_by_label("More options for Ben").click();
        h.run_steps(4);
        h.get_by_label(row).click();
        h.run_steps(4);
        assert_eq!(std::mem::take(&mut h.state_mut().picked), [(pick, "ben".to_string())]);
        assert!(h.query_by_label(row).is_none(), "the menu closes");
    }
}

#[test]
fn one_right_request_and_no_second_while_it_is_on_its_way() {
    let mut h = page(false);
    let opening = open(&mut h, ben());
    write(&mut h, "horse battery");
    press(&mut h, Key::Enter);
    press(&mut h, Key::Enter);
    h.get_by_label("Set password").click();
    h.run_steps(3);
    let asked = std::mem::take(&mut h.state_mut().asked);
    assert_eq!(asked.len(), 1, "sent once");
    assert_eq!(asked[0].body, json!({ "username": "ben", "password": "horse battery" }));
    assert_eq!(asked[0].asked, Asked { opening, name: "Ben".into(), linked: false });
    assert_eq!(URL, "api/users/password", "nothing of it in the address");
    let said = answer(&mut h, opening, Ok(())).expect("People says it").expect("it went well");
    assert!(said.starts_with("Ben has a new password.") && !said.contains("horse"), "{said}");
    assert_eq!(typed(&h), None, "the window is closed and the password gone");
}

#[test]
fn nothing_is_sent_for_an_empty_box_or_a_closed_window() {
    let mut h = page(false);
    open(&mut h, ben());
    press(&mut h, Key::Enter);
    h.get_by_label("Set password").click();
    h.run_steps(3);
    assert_eq!(typed(&h), Some(""), "still open, nothing sent");
    write(&mut h, "horse battery");
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert_eq!(typed(&h), None);
    // Escape leaves the box first, then closes the window.
    open(&mut h, ben());
    write(&mut h, "horse battery");
    press(&mut h, Key::Escape);
    assert_eq!(typed(&h), Some("horse battery"));
    press(&mut h, Key::Escape);
    assert_eq!(typed(&h), None);
    assert!(h.state().asked.is_empty());
}

#[test]
fn the_next_window_is_empty_and_undo_brings_nothing_back() {
    let mut h = page(false);
    open(&mut h, ben());
    // Shown, the box keeps an undo history: the password would stay in memory with it.
    h.get_by_label("Show password").click();
    h.run_steps(3);
    let id = h.state().window.window.as_ref().and_then(|w| w.field).expect("the box");
    h.ctx.memory_mut(|m| m.request_focus(id));
    h.run_steps(2);
    for part in ["horse", " battery"] {
        write(&mut h, part);
        // The box makes an undo step when the text rests for a second.
        h.run_steps(90);
    }
    let kept = |h: &H| egui::text_edit::TextEditState::load(&h.ctx, id).is_some();
    assert!(typed(&h) == Some("horse battery") && kept(&h), "there is something to forget");
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert!(!kept(&h), "closed: the box's history is gone too");
    open(&mut h, Who { username: "olga".into(), ..Who::default() });
    assert_eq!(typed(&h), Some(""));
    for _ in 0..3 {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(2);
    }
    assert_eq!(typed(&h), Some(""));
}

#[test]
fn a_refusal_is_shown_and_what_was_typed_stays() {
    let mut h = page(false);
    let opening = open(&mut h, ben());
    write(&mut h, "short");
    press(&mut h, Key::Enter);
    let why = "Use at least 8 characters for the password.";
    assert_eq!(answer(&mut h, opening, Err(why.into())), None, "the window says it, not People");
    assert!(h.query_by_label(why).is_some(), "the server's words");
    assert_eq!(typed(&h), Some("short"));
    // The keys are in the box again: type on and send.
    write(&mut h, "er is fine");
    press(&mut h, Key::Enter);
    let asked = &h.state().asked;
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[1].body["password"], "shorter is fine");
    assert!(h.query_by_label(why).is_none(), "the old refusal is gone");
}

#[test]
fn the_window_stays_while_a_password_is_on_its_way() {
    let mut h = page(false);
    let opening = open(&mut h, ben());
    write(&mut h, "horse battery");
    press(&mut h, Key::Enter);
    assert!(h.query_by_label(SETTING).is_some(), "it says why it stays");
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    for _ in 0..3 {
        press(&mut h, Key::Escape);
    }
    assert_eq!(typed(&h), Some("horse battery"), "no second window, and no second password, before the answer");
    // Refused: it can be closed again.
    assert_eq!(answer(&mut h, opening, Err("No such person.".into())), None);
    assert!(h.query_by_label(SETTING).is_none());
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert_eq!((typed(&h), h.state().asked.len()), (None, 1));
}

#[test]
fn a_late_answer_never_touches_another_window() {
    let mut h = page(false);
    let first = open(&mut h, ben());
    write(&mut h, "horse battery");
    press(&mut h, Key::Enter);
    let second = open(&mut h, Who { username: "olga".into(), name: "Olga".into(), ..Who::default() });
    write(&mut h, "for olga");
    h.state_mut().window.apps(first, Some(0));
    assert_eq!(h.state().window.window.as_ref().and_then(|w| w.apps), None);
    assert_eq!(answer(&mut h, first, Err("No such person.".into())), Some(Err("New password for Ben: No such person.".into())));
    assert!(answer(&mut h, first, Ok(())).is_some_and(|s| s.is_ok()));
    assert_eq!(typed(&h), Some("for olga"));
    assert!(h.query_by_label("No such person.").is_none());
    h.state_mut().window.apps(second, Some(0));
    assert_eq!(h.state().window.window.as_ref().and_then(|w| w.apps), Some(0));
}

#[test]
fn the_password_is_hidden_until_asked_for() {
    let mut h = page(false);
    open(&mut h, ben());
    write(&mut h, "horse battery");
    assert!(h.state().window.window.as_ref().is_some_and(|w| !w.show));
    h.get_by_label("Show password").click();
    h.run_steps(3);
    assert!(h.state().window.window.as_ref().is_some_and(|w| w.show && w.typed == "horse battery"));
}

#[test]
fn the_window_says_only_what_is_so_for_this_person() {
    let says = |two_step: &str| {
        format!(
            "Ben is signed out on every device. Until they choose a password of their own, you can{two_step} sign in as them and see everything \
             in their account, also Locked pictures. Tell them the password yourself, and ask them to change it after signing in."
        )
    };
    let first = says("");
    assert_eq!(what_it_does(&ben(), Some(0)), first);
    assert_eq!(what_it_does(&ben(), Some(2)), format!("{first} Their desktop apps have to be connected again."));
    assert_eq!(what_it_does(&ben(), None), format!("{first} Any desktop apps they use have to be connected again."));
    // With two-step sign-in the password alone doesn't let the owner in either.
    let first = says(", after turning off two-step sign-in,");
    let code = " They still need a code from their phone, or a backup code. If they lost both, use Turn off next to two-step sign-in in People.";
    assert_eq!(what_it_does(&Who { two_step: true, ..ben() }, Some(0)), format!("{first}{code}"));
    let linked = " They sign in with the new password first, then link ben@example.com at Keycloak again in their profile. Using that sign-in before then can open a new, empty account.";
    let all = Who { link: Some("ben@example.com at Keycloak".into()), two_step: true, ..ben() };
    assert_eq!(what_it_does(&all, Some(0)), format!("{first}{linked}{code}"));
    let unnamed = Who { username: "ben".into(), name: " ".into(), ..Who::default() };
    assert!(what_it_does(&unnamed, Some(0)).starts_with("ben is signed out"));
}

#[test]
fn a_change_in_the_list_reaches_the_open_window() {
    let mut h = page(false);
    open(&mut h, Who { two_step: true, ..ben() });
    write(&mut h, "horse battery");
    h.state_mut().window.people([Who { username: "olga".into(), two_step: true, ..Who::default() }, ben()].into_iter());
    let w = h.state().window.window.as_ref().expect("open");
    assert_eq!((&w.who, w.typed.as_str()), (&ben(), "horse battery"));
}

#[test]
fn removing_asks_first_and_escape_keeps_the_person() {
    let mut h = Harness::builder().with_size(vec2(1200.0, 800.0)).with_accessibility_check(false).allow_missing_glyphs().build_ui_state(
        |ui, said: &mut Vec<Confirm>| {
            let ctx = ui.ctx().clone();
            said.push(ask_remove(&ctx, "ben", "Ben", "you"));
        },
        Vec::new(),
    );
    h.run_steps(3);
    assert!(h.query_by_label("Remove Ben?").is_some());
    assert!(h.state().iter().all(|c| *c == Confirm::Open));
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(h.state().contains(&Confirm::Cancel) && !h.state().contains(&Confirm::Yes));
    h.get_by_label("Remove").click();
    h.run_steps(2);
    assert!(h.state().contains(&Confirm::Yes));
}

#[test]
fn the_question_names_who_gets_the_files_and_what_is_lost() {
    let (ada, olga, ben) = (("ada", "Ada", true), ("olga", " ", true), ("ben", "Ben", false));
    assert_eq!(heir("ada", [ben, ada, olga].into_iter()), "you");
    assert_eq!(heir("olga", [ben, ada, olga].into_iter()), "Ada", "the first owner, whoever asks");
    assert_eq!(heir("ada", [olga, ada].into_iter()), "olga", "no name: the username");
    assert_eq!(heir("ada", [ben].into_iter()), "the owner of this server", "not read yet");
    let line = what_remove_does("ben", "Ada");
    assert!(
        line.ends_with("Pictures in their Locked folder stay hidden from everybody, you too: ask them to take out first what should be kept."),
        "{line}"
    );
    for part in ["files go to Ada", "\u{201c}Removed – ben\u{201d}", "notebooks go to Ada", "albums", "names they gave in Photos", "settings", "bin"]
    {
        assert!(line.contains(part), "{part}: {line}");
    }
}

#[test]
fn an_answer_that_never_came_says_it_may_have_been_saved() {
    assert_eq!(outcome(Some((200, String::new())), false), Ok(()));
    assert_eq!(outcome(Some((400, "No such person.".into())), false), Err("No such person.".into()), "the server's words");
    assert_eq!(outcome(Some((401, "please sign in".into())), false), Err("please sign in".into()));
    // Renewed without asking, but only once no window is open: the words say how to get there.
    let renews = outcome(Some((401, "please sign in".into())), true).expect_err("nothing was set");
    assert!(renews.contains("Close this window and People"), "{renews}");
    for lost in [None, Some((502, "Bad gateway".into())), Some((500, "server error".into()))] {
        assert!(outcome(lost, false).is_err_and(|why| why.contains("may have been saved")));
    }
}

#[test]
fn a_linked_person_is_told_to_use_the_password_first() {
    let mut h = page(false);
    let who = Who { link: Some("ben@example.com at Keycloak".into()), ..ben() };
    open(&mut h, who);
    write(&mut h, "horse battery");
    press(&mut h, Key::Enter);
    let asked = h.state().asked[0].asked.clone();
    // The list was read again meanwhile and the link is gone: it is still said.
    h.state_mut().window.people([ben()].into_iter());
    let ctx = h.ctx.clone();
    let said = h.state_mut().window.answered(&ctx, &asked, Ok(())).expect("People says it").expect("it went well");
    assert!(said.ends_with("before they use single sign-on again."), "{said}");
}
