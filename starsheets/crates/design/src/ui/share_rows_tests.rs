//! Card 575: a person's name stands once in every list, everything in a row on one centre line,
//! and a menu's choice and its explanation are one row.
use super::share_dialog::*;
use super::*;
use crate::Role;
use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

type H = Harness<'static, (ShareDialog, ShareOut)>;

fn person(username: &str, name: &str, role: Option<Role>) -> SharePerson {
    SharePerson { username: username.into(), name: name.into(), colour: String::new(), role, you: username == "james" }
}

fn window(with: Vec<SharePerson>, others: Vec<SharePerson>, search: &str, width: f32, look: &'static Look) -> H {
    let mut d = ShareDialog::new(Kind::Doc, "Budget");
    let all = with.iter().map(|p| SharePerson { role: None, ..p.clone() }).chain(others).collect();
    d.load(with, all, None, Role::Owner);
    d.search = search.into();
    let mut h = Harness::builder().with_size(vec2(width, 900.0)).build_ui_state(
        move |ui, st: &mut (ShareDialog, ShareOut)| {
            let ctx = ui.ctx().clone();
            st.1 = st.0.show(&ctx, look, "rows");
        },
        (d, ShareOut::default()),
    );
    h.run_steps(12);
    h
}

fn james() -> SharePerson {
    person("james", "James", Some(Role::Owner))
}

fn point(h: &mut H, at: Pos2) {
    h.event(Event::PointerMoved(at));
    h.run_steps(40);
}

fn click(h: &mut H, at: Pos2) {
    h.event(Event::PointerMoved(at));
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::default() });
    }
    h.run_steps(12);
}

fn press(h: &mut H, key: Key) {
    for pressed in [true, false] {
        h.event(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
    }
    h.run_steps(4);
}

fn flat(shape: &egui::Shape, f: &mut dyn FnMut(&egui::Shape)) {
    match shape {
        egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, f)),
        s => f(s),
    }
}

/// Where the painted words `t` stand (the last ones drawn: a menu is over the window).
fn painted(h: &H, t: &str) -> Rect {
    let mut at = None;
    for c in &h.output().shapes {
        flat(&c.shape, &mut |s| {
            if let egui::Shape::Text(x) = s
                && x.galley.text() == t
            {
                at = Some(x.galley.rect.translate(x.pos.to_vec2()));
            }
        });
    }
    at.unwrap_or_else(|| panic!("{t:?} is not painted"))
}

/// The rectangles filled with `c`.
fn filled(h: &H, c: Color32) -> Vec<Rect> {
    let mut out = Vec::new();
    for s in &h.output().shapes {
        flat(&s.shape, &mut |s| {
            if let egui::Shape::Rect(r) = s
                && r.fill == c
            {
                out.push(r.rect);
            }
        });
    }
    out
}

/// Every painted rectangle one can see on the dark menu, no bigger than a row.
fn seen(h: &H) -> Vec<Rect> {
    let mut out = Vec::new();
    for s in &h.output().shapes {
        flat(&s.shape, &mut |s| {
            if let egui::Shape::Rect(r) = s
                && r.fill != Color32::TRANSPARENT
                && r.fill != Look::DARK.hover
                && r.rect.height() < 60.0
            {
                out.push(r.rect);
            }
        });
    }
    out
}

fn same_line(what: &str, a: Rect, b: Rect) {
    assert!((a.center().y - b.center().y).abs() <= 1.0, "{what}: centre {} vs {}", a.center().y, b.center().y);
}

#[test]
fn a_match_stands_on_one_centre_line_with_even_room() {
    for (w, look) in [(1280.0, &Look::LIGHT), (1920.0, &Look::DARK), (360.0, &Look::LIGHT)] {
        let h = window(vec![james()], vec![person("claude", "Claude", None)], "cla", w, look);
        let avatar = h.get_by_label("Avatar Claude").rect();
        let add = h.get_by_label("Add").rect();
        for (what, r) in [("name", painted(&h, "Claude")), ("No access", h.get_by_label("No access").rect()), ("Add", add)] {
            same_line(&format!("{what} at {w}"), avatar, r);
        }
        assert_eq!(h.query_all_by_label("claude").count(), 0, "the name stands once");
        let band = filled(&h, look.selected.gamma_multiply(0.5)).into_iter().find(|r| r.contains_rect(add)).expect("the first match is lit");
        let (above, below) = (add.top() - band.top(), band.bottom() - add.bottom());
        assert!((above - below).abs() <= 1.0 && above >= 6.5, "room above {above} and below {below}");
        let note = painted(&h, "Click or Enter adds the first as Can view");
        assert!(band.top() - note.bottom() >= 8.0, "clear space under the help line: {}", band.top() - note.bottom());
    }
}

#[test]
fn rows_with_access_stand_on_one_centre_line_too() {
    let with = vec![james(), person("claude", "Claude", Some(Role::Editor)), person("sam", "Sam", Some(Role::Viewer))];
    let mut h = window(with, vec![], "", 1280.0, &Look::LIGHT);
    h.state_mut().0.set("sam", None);
    h.run_steps(4);
    let menu = h.state().1.rows.iter().find(|r| r.0 == "claude").unwrap().2;
    same_line("name and picture", h.get_by_label("Avatar Claude").rect(), painted(&h, "Claude"));
    same_line("role menu", h.get_by_label("Avatar Claude").rect(), menu);
    let avatar = h.get_by_label("Avatar Sam").rect();
    for (what, r) in [("name", painted(&h, "Sam")), ("mark", h.get_by_label("Will be removed").rect()), ("Keep", h.get_by_label("Keep").rect())] {
        same_line(what, avatar, r);
    }
    same_line("Owner", h.get_by_label("Avatar James").rect(), painted(&h, "Owner"));
}

#[test]
fn the_username_shows_only_for_two_of_one_name_or_a_username_search() {
    let others = || vec![person("sam", "Sam", None), person("sam2", "sam", None), person("claude", "Claude", None), person("zed9", "Ann", None)];
    let h = window(vec![james()], others(), "sam", 1280.0, &Look::LIGHT);
    for t in ["(sam)", "(sam2)"] {
        same_line(t, h.get_by_label("Avatar Sam").rect(), painted(&h, "Sam"));
        assert_eq!(h.query_all_by_label(t).count(), 1, "{t} tells the two apart");
    }
    let h = window(vec![james()], others(), "claude", 1280.0, &Look::LIGHT);
    assert_eq!(h.query_all_by_label_contains("(claude)").count(), 0, "one Claude: no username");
    let h = window(vec![james()], others(), "zed", 1280.0, &Look::LIGHT);
    assert!(h.query_by_label("Ann").is_some() && h.query_by_label("(zed9)").is_some(), "found by username: it is shown");
    let h = window(vec![james()], vec![person("noname", "", None)], "non", 1280.0, &Look::LIGHT);
    assert_eq!(h.query_all_by_label_contains("noname").filter(|n| !n.accesskit_node().label().unwrap_or_default().starts_with("Avatar")).count(), 1);
}

#[test]
fn resting_on_a_name_says_the_username() {
    let with = vec![james(), person("claude", "Claude", Some(Role::Viewer))];
    let mut h = window(with, vec![], "", 1280.0, &Look::LIGHT);
    let at = painted(&h, "Claude").center();
    point(&mut h, at);
    assert!(h.query_by_label("user: claude").is_some(), "with access");
    let mut h = window(vec![james()], vec![person("claude", "Claude", None)], "cla", 1280.0, &Look::LIGHT);
    let at = painted(&h, "Claude").center();
    point(&mut h, at);
    assert!(h.query_by_label("user: claude").is_some(), "a match, under the row's own click");
    click(&mut h, at);
    assert!(h.state().0.summary().contains("Adding 1"), "a click on the name still adds");
}

#[test]
fn a_very_long_name_stays_inside_its_row() {
    let long = "Maximiliana Alexandra Konstantinopolous-Featherstonehaugh of Lower Slaughter";
    for w in [360.0, 1280.0] {
        let h = window(vec![james()], vec![person("max", long, None), person("max2", long, None)], "max", w, &Look::LIGHT);
        let chip = h.get_all_by_label("No access").next().unwrap().rect();
        for n in h.get_all_by_label(long).chain(h.get_all_by_label("(max)")) {
            assert!(n.rect().right() <= chip.left(), "{:?} runs under No access {chip:?} at {w}", n.rect());
        }
        let mut h = window(vec![james(), person("max", long, Some(Role::Viewer))], vec![], "", w, &Look::LIGHT);
        h.state_mut().0.set("max", Some(Role::Editor));
        h.run_steps(4);
        let menu = h.state().1.rows[1].2;
        for r in [h.get_by_label(long).rect(), h.get_by_label("Was Can view").rect()] {
            assert!(r.right() <= menu.left(), "{r:?} runs under the menu {menu:?} at {w}");
        }
    }
}

// The role menu (James's second picture).
const CHOICES: [(&str, &str); 3] = [("Can view", "Open and read"), ("Can comment", "Read and add comments"), ("Can change", "Edit, delete, share")];

/// Claude (Can comment) with the role menu open.
fn menu(look: &'static Look) -> H {
    let mut h = window(vec![james(), person("claude", "Claude", Some(Role::Commenter))], vec![], "", 1280.0, look);
    let at = h.state().1.rows[1].2.center();
    click(&mut h, at);
    assert_eq!(h.state().1.options.len(), 4, "the menu is open");
    h
}

fn role(h: &H) -> Option<Role> {
    h.state().0.shown_role("claude")
}

#[test]
fn a_choice_and_its_explanation_are_one_row_on_one_left_edge() {
    for look in [&Look::LIGHT, &Look::DARK] {
        let h = menu(look);
        let left = painted(&h, "Open and read").left();
        let rows: Vec<Rect> = h.state().1.options.iter().map(|o| o.2).collect();
        let mut last: Option<Rect> = None;
        for (i, (name, note)) in CHOICES.iter().enumerate() {
            let (a, b) = (painted(&h, name), painted(&h, note));
            assert!((a.left() - left).abs() <= 1.0 && (b.left() - left).abs() <= 1.0, "{name}: {} and {} vs {left}", a.left(), b.left());
            assert!(rows[i].contains_rect(a) && rows[i].contains_rect(b), "{name}: one row {:?} round {a:?} and {b:?}", rows[i]);
            if let Some(l) = last {
                assert!(a.top() - l.bottom() >= 3.0 * (b.top() - a.bottom()).max(2.0), "{name} is closer to its own line than to the row above");
            }
            last = Some(b);
        }
        let gone = painted(&h, "Remove access");
        assert!((gone.left() - left).abs() <= 1.0);
        assert!(rows[3].top() - rows[2].bottom() >= 12.0, "Remove access stands apart: {}", rows[3].top() - rows[2].bottom());
        assert!(rows.iter().all(|r| (r.width() - rows[0].width()).abs() < 0.5), "rows of one width: {rows:?}");
    }
}

#[test]
fn the_chosen_row_is_lit_round_both_lines_at_rest_and_under_the_pointer() {
    let mut h = menu(&Look::DARK);
    let lit = |h: &H| filled(h, Look::DARK.selected);
    let both = |h: &H, r: &Rect| r.contains_rect(painted(h, "Can comment")) && r.contains_rect(painted(h, "Read and add comments"));
    point(&mut h, egui::pos2(5.0, 5.0));
    assert!(lit(&h).iter().any(|r| both(&h, r)), "at rest: {:?}", lit(&h));
    let at = painted(&h, "Read and add comments").center();
    point(&mut h, at);
    assert!(lit(&h).iter().any(|r| both(&h, r)), "under the pointer: {:?}", lit(&h));
    let at = painted(&h, "Open and read").center();
    point(&mut h, at);
    let hover = seen(&h);
    assert!(hover.iter().any(|r| r.contains_rect(painted(&h, "Can view")) && r.contains_rect(painted(&h, "Open and read"))), "hover round both");
    assert!(lit(&h).iter().any(|r| both(&h, r)), "and the chosen one stays lit");
}

#[test]
fn a_click_on_the_explanation_chooses_and_closes() {
    let mut h = menu(&Look::LIGHT);
    let at = painted(&h, "Edit, delete, share").center();
    click(&mut h, at);
    assert_eq!(role(&h), Some(Role::Editor));
    assert!(h.state().1.options.is_empty(), "the menu closed");
}

#[test]
fn arrow_keys_and_enter_choose_in_the_role_menu() {
    for (keys, want) in
        [(vec![Key::ArrowDown], Role::Editor), (vec![Key::ArrowUp], Role::Viewer), (vec![Key::ArrowDown, Key::ArrowUp, Key::ArrowUp], Role::Viewer)]
    {
        let mut h = menu(&Look::LIGHT);
        for k in &keys {
            press(&mut h, *k);
        }
        press(&mut h, Key::Enter);
        assert_eq!(role(&h), Some(want), "{keys:?} from Can comment, then Enter");
        assert!(h.state().1.options.is_empty(), "the menu closed");
    }
}

#[test]
fn the_people_picker_follows_the_same_name_rule() {
    use super::people_picker::*;
    let who = |u: &str, n: &str| PickPerson { username: u.into(), name: n.into(), colour: String::new(), you: false, owner: u == "ann" };
    let pick = PeoplePicker::new("Share", "line", vec![who("ann", "Ann"), who("bob", "Bob"), who("bob2", "Bob")], Default::default());
    let mut h = Harness::builder().with_size(vec2(1280.0, 720.0)).build_ui_state(
        |ui, p: &mut PeoplePicker| {
            let ctx = ui.ctx().clone();
            p.show(&ctx, &Look::LIGHT, "t");
        },
        pick,
    );
    h.run_steps(6);
    assert_eq!(h.query_all_by_label_contains("ann").count(), 0, "one Ann: no username");
    assert!(h.query_by_label("(bob)").is_some() && h.query_by_label("(bob2)").is_some());
    let line = h.get_by_label("Avatar Ann").rect();
    for l in ["Ann", "Owner", "Give Ann", "Access for Ann"] {
        same_line(l, line, h.get_by_label(l).rect());
    }
}

#[test]
fn a_plain_list_line_is_centred_and_cuts_a_long_name() {
    for name in ["Ada", "Maximiliana Alexandra Konstantinopolous-Featherstonehaugh of Lower Slaughter"] {
        let mut h = Harness::builder().with_size(vec2(420.0, 200.0)).build_ui(move |ui| {
            let who = PersonName { name, username: "ada", ..Default::default() };
            let picture = |ui: &mut Ui| {
                avatar(ui, name, "", 28.0);
            };
            person_line(ui, &Look::LIGHT, who, picture, |ui| {
                ui.label("Remove");
                ui.label("Devices");
            });
        });
        h.run();
        let (n, d) = (h.get_by_label(name).rect(), h.get_by_label("Devices").rect());
        same_line("name", h.get_by_label(&format!("Avatar {name}")).rect(), n);
        same_line("buttons", n, d);
        assert!(n.right() <= d.left(), "{n:?} runs under {d:?}");
    }
}

#[test]
fn a_name_that_is_cut_short_shows_its_username_too() {
    let long = "Maximiliana Alexandra Konstantinopolous-Featherstonehaugh of Lower";
    for w in [360.0, 1280.0] {
        let others = vec![person("max", &format!("{long} One"), None), person("max2", &format!("{long} Two"), None)];
        let h = window(vec![james()], others, "max", w, &Look::LIGHT);
        assert!(h.query_by_label("(max)").is_some() && h.query_by_label("(max2)").is_some(), "at {w}: a cut name needs its username");
    }
    let others = vec![person("max", "Max One", None), person("max2", "Max Two", None)];
    let h = window(vec![james()], others, "max", 1280.0, &Look::LIGHT);
    assert_eq!(h.query_all_by_label_contains("(max").count(), 0, "whole names that differ need none");
}

#[test]
fn a_name_equal_to_anothers_username_shows_the_username() {
    let h = window(vec![james()], vec![person("eve", "ann", None), person("ann", "Ann Lee", None)], "ann", 1280.0, &Look::LIGHT);
    assert!(h.query_by_label("(eve)").is_some(), "'ann' is somebody else's username");
    assert_eq!(h.query_all_by_label_contains("(ann)").count(), 0, "the real Ann is not confused");
}

#[test]
fn two_names_that_differ_only_by_unseen_marks_show_their_usernames() {
    let others = vec![person("jz", "James\u{200B}", None), person("an1", "Ann  Lee", None), person("an2", "Ann\u{00A0}Lee", None)];
    let h = window(vec![james()], others, "e", 1280.0, &Look::LIGHT);
    for u in ["(james)", "(jz)", "(an1)", "(an2)"] {
        assert!(h.query_by_label(u).is_some(), "{u} is shown");
    }
}

#[test]
fn remove_access_in_the_open_menu_marks_the_row_and_keep_takes_it_back() {
    let mut h = menu(&Look::LIGHT);
    let at = painted(&h, "Remove access").center();
    click(&mut h, at);
    assert!(h.state().1.options.is_empty(), "the menu closed");
    assert_eq!(role(&h), None, "marked for removal");
    assert!(h.query_by_label("Will be removed").is_some(), "the row says so");
    let keep = h.get_by_label("Keep").rect().center();
    click(&mut h, keep);
    assert_eq!(role(&h), Some(Role::Commenter), "Keep: as before");
    assert!(h.query_by_label("Will be removed").is_none() && h.query_by_label("Keep").is_none());
}

#[test]
fn the_share_window_keeps_a_unique_names_username_out() {
    let h = window(vec![james()], vec![person("clara", "Clara", None)], "cla", 1280.0, &Look::LIGHT);
    assert!(h.query_by_label("Clara").is_some());
    assert_eq!(h.query_all_by_label_contains("(clara)").count(), 0, "only Settings > People always shows it");
}

#[test]
fn settings_people_always_shows_the_username_behind_a_unique_name() {
    let mut h = Harness::builder().with_size(vec2(600.0, 100.0)).build_ui(|ui| {
        person_name(ui, &Look::LIGHT, PersonName::listed("Clara", "clara"), 400.0);
    });
    h.run();
    assert!(h.query_by_label("Clara").is_some() && h.query_by_label("(clara)").is_some(), "one Clara, and the username is still there");
}

/// Card 578: a person's name and the username behind it can be copied wherever people are listed.
#[test]
fn s578_a_name_and_its_username_can_be_copied() {
    use super::pointer_check::over;
    let mut h =
        window(vec![james(), person("ann1", "Ann", Some(Role::Viewer)), person("ann2", "Ann", Some(Role::Viewer))], vec![], "", 1200.0, &Look::LIGHT);
    // As in the apps: without the rule every word shows a text cursor, and this test would see nothing.
    arrow_over_words(&h.ctx);
    h.run_steps(2);
    assert_eq!(over(&mut h, "Owner"), egui::CursorIcon::Default);
    for words in ["James (you)", "Ann", "(ann1)", "(ann2)"] {
        assert_eq!(over(&mut h, words), egui::CursorIcon::Text, "{words}");
    }
}

/// Clicking a match adds the person, on the name too; dragging over the name marks it and adds nobody.
#[test]
fn s578_a_click_on_a_matchs_name_adds_and_a_drag_marks_it() {
    let role = |h: &H| h.state().0.shown_role("zed");
    let mut h = window(vec![james()], vec![person("zed", "Zoe Drayton", None)], "zoe", 1200.0, &Look::LIGHT);
    let name = painted(&h, "Zoe Drayton");
    h.event(Event::PointerMoved(name.left_center() + vec2(1.0, 0.0)));
    h.event(Event::PointerButton {
        pos: name.left_center() + vec2(1.0, 0.0),
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(2);
    h.event(Event::PointerMoved(name.right_center()));
    h.run_steps(2);
    h.event(Event::PointerButton { pos: name.right_center(), button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(2);
    assert!(words_selected(&h.ctx), "the name is marked");
    assert_eq!(role(&h), None, "a drag adds nobody");
    click(&mut h, name.center());
    assert!(role(&h).is_some(), "a click on the name adds");
}
