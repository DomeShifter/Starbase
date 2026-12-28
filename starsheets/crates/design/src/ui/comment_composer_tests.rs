//! Card 113 slice 2: the shared comment box with the "@" list. The people are shaped as the
//! server's `api/files/<id>/sharing` reply gives them (`people[].username`, `people[].name`).
use super::comment_composer::*;
use crate::half_written::{Draft, half_written};
use crate::ui::Look;
use egui::{Id, Key, Modifiers, TextBuffer, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

fn person(username: &str, name: &str) -> Person {
    Person { username: username.into(), name: name.into() }
}

fn people() -> Vec<Person> {
    vec![person("ann", "Ann Lee"), person("vic", "Vic"), person("bob", "Bob Lee")]
}

#[test]
fn at_sign_opens_the_list_only_at_a_word_start() {
    assert_eq!(typing("hi @A"), Some((3, "A")));
    assert_eq!(typing("@"), Some((0, "")));
    assert_eq!(typing("mail me@x"), None);
    assert_eq!(typing("hi @Ann Lee ok"), Some((3, "Ann Lee ok")));
    assert_eq!(typing("no at sign"), None);
    assert_eq!(typing(&format!("@{}", "x".repeat(LONGEST + 1))), None, "too long to be a name");
    assert_eq!(typing("@Ann\nok"), None, "a new line ends the name");
}

#[test]
fn the_list_narrows_as_you_type() {
    let p = people();
    assert_eq!(matching(&p, "").len(), 3);
    assert_eq!(matching(&p, "l").iter().map(|x| x.username.as_str()).collect::<Vec<_>>(), ["ann", "bob"]);
    assert_eq!(matching(&p, "v")[0].username, "vic");
    assert!(matching(&p, "zz").is_empty());
    let many: Vec<Person> = (0..10).map(|i| person(&format!("u{i}"), &format!("Ula {i}"))).collect();
    assert_eq!(matching(&many, "u").len(), SHOWN);
}

#[test]
fn picking_writes_the_name_and_sending_names_the_people() {
    let t = insert("thanks @An", 7, "Ann Lee");
    assert_eq!(t, "thanks @Ann Lee ");
    assert_eq!(named(&t, &people()), ["ann"]);
    assert_eq!(named("@Vic, look", &people()), ["vic"]);
    assert!(named("@Vickers", &people()).is_empty());
    assert!(named("email@Vic", &people()).is_empty());
}

/// The box's text, what it sent, what the "@" list showed, whether the panel around it saw Escape.
struct State {
    text: Draft,
    open: bool,
    events: Vec<ComposerEvent>,
    list: Option<(String, Vec<String>)>,
    panel_escape: bool,
    frames: usize,
    /// The list's rows, from the box's test targets.
    rows: Vec<egui::Rect>,
}

fn harness(text: &str) -> Harness<'static, State> {
    harness_with(text, vec![person("priya", "Priya"), person("tom", "Tom"), person("sam", "Sam Ode")])
}

fn harness_with(text: &str, people: Vec<Person>) -> Harness<'static, State> {
    let mut h = Harness::builder().with_size(vec2(600.0, 500.0)).build_ui_state(
        move |ui, st: &mut State| {
            let view = ComposerView {
                hint: "Reply or add others with @",
                send: "Reply",
                open: st.open,
                focus: st.frames == 0,
                width: 300.0,
                people: &people,
            };
            let out = comment_composer(ui, &Look::LIGHT, Id::unique("box"), &mut st.text, &view);
            st.frames += 1;
            st.list = out.list;
            st.rows = out.targets.iter().filter(|t| t.0 == "comment:mention-row").map(|t| t.1).collect();
            if out.changed {
                st.open = true;
            }
            st.events.extend(out.event);
            // The card or panel around the box: Escape would close it.
            st.panel_escape |= ui.input(|i| i.key_pressed(Key::Escape));
        },
        State {
            text: Draft::from_saved("a comment", text),
            open: false,
            events: Vec::new(),
            list: None,
            panel_escape: false,
            frames: 0,
            rows: Vec::new(),
        },
    );
    h.run_steps(3);
    h
}

fn press(h: &mut Harness<'static, State>, key: Key, modifiers: Modifiers) {
    h.input_mut().events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
    h.input_mut().events.push(egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers });
    h.run_steps(2);
}

fn type_text(h: &mut Harness<'static, State>, s: &str) {
    h.input_mut().events.push(egui::Event::Text(s.to_string()));
    h.run_steps(2);
}

/// Done when: typing "@Pri" lists Priya; Enter picks her ("@Priya "); Ctrl+Enter sends the text
/// with her username, so the app records the mention.
#[test]
fn at_pri_lists_priya_enter_picks_ctrl_enter_sends() {
    let mut h = harness("");
    type_text(&mut h, "Thanks! Adding @Pri");
    assert_eq!(h.state().list, Some(("Pri".to_string(), vec!["Priya".to_string()])));
    assert_eq!(h.state().rows.len(), 1, "one row: Priya");
    press(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(h.state().text.text(), "Thanks! Adding @Priya ", "Enter picks, never adds a line");
    assert_eq!(half_written(), Some("a comment"), "on the tab's list");
    assert_eq!(h.state().list, None, "the list closes after the pick");
    assert!(h.state().events.is_empty(), "picking sends nothing");
    type_text(&mut h, "can you check?");
    press(&mut h, Key::Enter, Modifiers::COMMAND);
    assert_eq!(h.state().events, vec![ComposerEvent::Sent { text: "Thanks! Adding @Priya can you check?".into(), named: vec!["priya".into()] }]);
}

/// The Reply button sends too; an empty box cannot send (button off, Ctrl+Enter does nothing).
#[test]
fn reply_button_sends_and_empty_box_cannot() {
    let mut h = harness("");
    press(&mut h, Key::Enter, Modifiers::COMMAND);
    assert!(h.state().events.is_empty(), "nothing to send");
    type_text(&mut h, "  ");
    assert!(h.state().open, "typing opens the buttons");
    h.get_by_label("Reply").click();
    h.run_steps(2);
    assert!(h.state().events.is_empty(), "blank text is not sent");
    h.state_mut().text.replace_with("Looks fine");
    h.run_steps(2);
    h.get_by_label("Reply").click();
    h.run_steps(2);
    assert_eq!(h.state().events, vec![ComposerEvent::Sent { text: "Looks fine".into(), named: vec![] }]);
}

/// Done when: Escape drops the draft only: the box says Cancelled and the panel around it never
/// sees the key (#167). Cancel does the same.
#[test]
fn escape_cancels_the_draft_and_keeps_the_panel() {
    let mut h = harness("");
    type_text(&mut h, "half a thought");
    press(&mut h, Key::Escape, Modifiers::NONE);
    assert_eq!(h.state().events, vec![ComposerEvent::Cancelled]);
    assert!(!h.state().panel_escape, "the panel must not see Escape");
    // Positive control: with the box not focused, the same read sees Escape.
    h.state_mut().events.clear();
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    assert_eq!(h.state().events, vec![ComposerEvent::Cancelled]);
    press(&mut h, Key::Escape, Modifiers::NONE);
    assert!(h.state().panel_escape, "unfocused: Escape reaches the panel");
}

/// Arrow keys move the highlight and a click on a row picks it.
#[test]
fn arrows_and_click_pick_a_row() {
    let mut h = harness("");
    type_text(&mut h, "@");
    assert_eq!(h.state().list.as_ref().map(|l| l.1.len()), Some(3));
    press(&mut h, Key::ArrowDown, Modifiers::NONE);
    press(&mut h, Key::Tab, Modifiers::NONE);
    assert_eq!(h.state().text.text(), "@Tom ");
    type_text(&mut h, "and @Sa");
    assert_eq!(h.state().list.as_ref().map(|l| l.1.clone()), Some(vec!["Sam Ode".to_string()]));
    // Click the row: the press takes the focus off the box; the list must stay until it lands.
    let at = h.state().rows[0].center();
    let m = Modifiers::NONE;
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.run_steps(1);
    h.input_mut().events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: m });
    h.run_steps(1);
    h.input_mut().events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: m });
    h.run_steps(3);
    assert_eq!(h.state().text.text(), "@Tom and @Sam Ode ");
}

/// Card 575: the "@" list shows a name once; "(username)" only for two of one name or when the
/// username is what matched; resting on the row says "user: ...".
#[test]
fn at_list_shows_the_username_only_when_needed() {
    let people = vec![person("ann", "Ann"), person("bob", "Bob"), person("bob2", "Bob"), person("zed9", "Cat")];
    let mut h = harness_with("", people);
    type_text(&mut h, "@");
    for row in ["Ann", "Bob (bob)", "Bob (bob2)", "Cat"] {
        assert_eq!(h.query_all_by_label(row).count(), 1, "{row}");
    }
    let at = h.get_by_label("Ann").rect().center();
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(40);
    assert!(h.query_by_label("user: ann").is_some());
    type_text(&mut h, "zed");
    assert_eq!(h.query_all_by_label("Cat (zed9)").count(), 1, "found by username");
}
