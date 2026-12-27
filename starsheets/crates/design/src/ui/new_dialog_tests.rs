//! Card 293 S3: the shared New popup, one test per "Done when" line 1-13 of the spec (light AND dark
//! where it draws), driven like a host: Change… opens the picker, its asks are answered at once.

use super::folder_browse::{Ask, Folder, Place};
use super::new_dialog::*;
use super::*;
use egui::{Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

fn no_icon(_: &str, _: Color32) -> Option<egui::Image<'static>> {
    None
}

struct T {
    s: NewState,
    look: &'static Look,
    choices: Vec<Choice>,
    taken: Vec<String>,
    view_only: Option<&'static str>,
    new_tab: bool,
    place: &'static str,
    events: Vec<NewEvent>,
    name_id: Option<egui::Id>,
    change_id: Option<egui::Id>,
    card_ids: Vec<egui::Id>,
    targets: Vec<(String, egui::Rect)>,
}

impl T {
    fn creates(&self) -> Vec<&NewAsk> {
        self.events.iter().filter_map(|e| if let NewEvent::Create(a) = e { Some(a) } else { None }).collect()
    }
    fn cancels(&self) -> usize {
        self.events.iter().filter(|e| **e == NewEvent::Cancel).count()
    }
    fn target(&self, name: &str) -> egui::Rect {
        self.targets.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no target {name}")).1
    }
}

fn templates(kind: NewKind) -> Vec<Choice> {
    use starbase_templates::Kind;
    let k = match kind {
        NewKind::Document => Kind::Document,
        NewKind::Spreadsheet => Kind::Spreadsheet,
        NewKind::Presentation => Kind::Presentation,
        _ => return Vec::new(),
    };
    starbase_templates::of(k).map(|t| Choice::new(t.key, t.name, t.blurb).with_preview(starbase_templates::preview(t.key))).collect()
}

fn frame(ctx: &egui::Context, t: &mut T) {
    let view = NewView {
        place_words: t.place,
        place_name: "Home projects",
        taken: &t.taken,
        view_only: t.view_only,
        fell_back_from: None,
        choices: &t.choices,
        new_tab: t.new_tab,
    };
    let out = new_dialog(ctx, t.look, &mut t.s, &view, &no_icon);
    (t.name_id, t.change_id, t.card_ids, t.targets) = (out.name_id, out.change_id, out.card_ids, out.targets);
    for e in &out.events {
        match e {
            NewEvent::Change => {
                let ask = t.s.open_picker(vec![Place { id: String::new(), label: "My files".into() }]);
                if let (Ask::Browse { place, at }, Some(b)) = (ask, t.s.picker.as_mut()) {
                    b.set_folders(&place, &at, vec![Folder::named("Home projects"), Folder::named("Letters")]);
                }
            }
            NewEvent::Browse(Ask::Browse { place, at }) => {
                if let Some(b) = t.s.picker.as_mut() {
                    b.set_folders(place, at, Vec::new());
                }
            }
            _ => {}
        }
    }
    t.events.extend(out.events);
}

fn harness(kind: NewKind, look: &'static Look, size: egui::Vec2) -> Harness<'static, T> {
    let t = T {
        s: NewState::new(kind, "", "Home projects", "0123456789abcdef"),
        look,
        choices: templates(kind),
        taken: Vec::new(),
        view_only: None,
        new_tab: false,
        place: "My files › Home projects",
        events: Vec::new(),
        name_id: None,
        change_id: None,
        card_ids: Vec::new(),
        targets: Vec::new(),
    };
    let mut h = Harness::builder().with_size(size).build_ui_state(|ui, t: &mut T| frame(&ui.ctx().clone(), t), t);
    h.run_steps(3);
    h
}

fn wide(kind: NewKind, look: &'static Look) -> Harness<'static, T> {
    harness(kind, look, vec2(1280.0, 800.0))
}

const LOOKS: [&Look; 2] = [&Look::LIGHT, &Look::DARK];

fn type_text(h: &mut Harness<'_, T>, s: &str) {
    h.input_mut().events.push(egui::Event::Text(s.into()));
    h.run_steps(2);
}

fn key(h: &mut Harness<'_, T>, k: egui::Key) {
    h.key_press(k);
    h.run_steps(2);
}

fn click_at(h: &mut Harness<'_, T>, pos: Pos2) {
    let m = egui::Modifiers::NONE;
    h.input_mut().events.push(egui::Event::PointerMoved(pos));
    h.input_mut().events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: m });
    h.run();
    h.input_mut().events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: m });
    h.run_steps(2);
}

/// Clicks Create and says whether that made a request (a greyed Create makes none).
fn create_works(h: &mut Harness<'_, T>) -> bool {
    let before = h.state().creates().len();
    h.get_by_label("Create").click();
    h.run_steps(2);
    h.state().creates().len() > before
}

// 1
#[test]
fn opens_with_focus_in_name_and_the_whole_name_selected() {
    for look in LOOKS {
        let mut h = wide(NewKind::Document, look);
        let id = h.state().name_id.expect("name drawn");
        assert_eq!(h.ctx.memory(|m| m.focused()), Some(id), "focus in Name");
        let range = egui::TextEdit::load_state(&h.ctx, id).and_then(|s| s.cursor.char_range()).expect("a selection");
        let (a, b) = (range.primary.index.min(range.secondary.index), range.primary.index.max(range.secondary.index));
        let whole = (egui::text::CCursor::new(0).index, egui::text::CCursor::new("Untitled document".chars().count()).index);
        assert_eq!((a, b), whole, "whole name selected");
        type_text(&mut h, "Garden");
        assert_eq!(h.state().s.name, "Garden");
        assert!(h.state().s.name_touched);
    }
}

// 2
#[test]
fn enter_creates_exactly_once() {
    let mut h = wide(NewKind::Spreadsheet, &Look::LIGHT);
    key(&mut h, egui::Key::Enter);
    key(&mut h, egui::Key::Enter);
    let t = h.state();
    assert_eq!(t.creates().len(), 1, "{:?}", t.events);
    let a = t.creates()[0];
    assert_eq!(
        (a.kind, a.name.as_str(), a.folder.as_str(), a.template.as_str()),
        (NewKind::Spreadsheet, "Untitled spreadsheet", "Home projects", "")
    );
    assert_eq!(a.query(), "api/new?kind=sheet&name=Untitled%20spreadsheet&folder=Home%20projects&token=0123456789abcdef");
    assert!(t.s.creating());
}

// 3
#[test]
fn esc_close_and_cancel_make_nothing_and_do_nothing_while_creating() {
    let mut h = wide(NewKind::Board, &Look::DARK);
    type_text(&mut h, "Garden jobs");
    key(&mut h, egui::Key::Escape);
    assert_eq!(h.state().cancels(), 1, "Esc with a typed name cancels");
    for label in ["Close", "Cancel"] {
        let mut h = wide(NewKind::Board, &Look::DARK);
        h.get_by_label(label).click();
        h.run_steps(2);
        assert_eq!(h.state().cancels(), 1, "{label} cancels");
        assert!(h.state().creates().is_empty());
    }
    let mut h = wide(NewKind::Board, &Look::DARK);
    key(&mut h, egui::Key::Enter);
    key(&mut h, egui::Key::Escape);
    h.get_by_label("Close").click();
    h.run_steps(2);
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    assert!(!create_works(&mut h), "no second request while creating");
    assert_eq!(h.state().cancels(), 0, "nothing closes while creating: {:?}", h.state().events);
}

// 4
#[test]
fn outside_click_closes_only_while_the_name_is_untouched() {
    let mut h = wide(NewKind::Notebook, &Look::LIGHT);
    click_at(&mut h, Pos2::new(10.0, 10.0));
    assert_eq!(h.state().cancels(), 1);
    let mut h = wide(NewKind::Notebook, &Look::LIGHT);
    type_text(&mut h, "Shopping");
    click_at(&mut h, Pos2::new(10.0, 10.0));
    assert_eq!(h.state().cancels(), 0, "a typed name is kept");
}

// 5
#[test]
fn kanban_and_notes_have_no_start_from_and_no_tick() {
    for kind in [NewKind::Board, NewKind::Notebook] {
        for look in LOOKS {
            let h = wide(kind, look);
            assert!(h.query_by_label("Start from").is_none(), "{kind:?}");
            assert!(h.query_by_label("Number cards").is_none(), "{kind:?}");
            assert!(h.query_by_label("Blank").is_none(), "{kind:?}");
            h.get_by_label(kind.title());
        }
    }
}

// 6
#[test]
fn each_editor_lists_its_templates_with_blank_picked_first() {
    for (kind, names) in [
        (NewKind::Document, &["Blank", "CV", "Letter", "Meeting notes", "Report"][..]),
        (NewKind::Spreadsheet, &["Blank", "Monthly budget", "To-do tracker"][..]),
        (NewKind::Presentation, &["Blank", "Plain deck"][..]),
    ] {
        let h = wide(kind, &Look::LIGHT);
        h.get_by_label("Start from");
        let shown: Vec<String> = h.state().targets.iter().filter_map(|(n, _)| n.strip_prefix("new:card:").map(str::to_string)).collect();
        assert_eq!(shown, names, "{kind:?}");
        for n in names {
            h.get_by_label(n);
        }
        assert_eq!(h.state().s.picked, 0);
    }
}

// 7
#[test]
fn picking_a_template_names_an_untouched_file_only() {
    let mut h = wide(NewKind::Document, &Look::DARK);
    h.get_by_label("CV").click();
    h.run_steps(2);
    assert_eq!(h.state().s.name, "CV");
    h.get_by_label("Blank").click();
    h.run_steps(2);
    assert_eq!(h.state().s.name, "Untitled document");
    h.state_mut().s.name_touched = true;
    h.state_mut().s.name = "Letter to the council".into();
    h.get_by_label("Letter").click();
    h.run_steps(2);
    assert_eq!(h.state().s.name, "Letter to the council");
    key(&mut h, egui::Key::Enter);
    assert_eq!(h.state().creates()[0].template, "letter");
}

// 8
#[test]
fn keys_on_a_card_pick_it_and_arrows_move_between_cards() {
    let mut h = wide(NewKind::Document, &Look::LIGHT);
    let cards = h.state().card_ids.clone();
    h.ctx.memory_mut(|m| m.request_focus(cards[0]));
    h.run_steps(2);
    key(&mut h, egui::Key::ArrowRight);
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(cards[1]), "arrow moves to CV");
    key(&mut h, egui::Key::Enter);
    assert_eq!(h.state().s.picked, 1);
    key(&mut h, egui::Key::ArrowRight);
    key(&mut h, egui::Key::Space);
    assert_eq!(h.state().s.picked, 2);
    key(&mut h, egui::Key::ArrowLeft);
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(cards[1]));
    assert!(h.state().creates().is_empty(), "keys on cards never create: {:?}", h.state().events);
}

// 9
#[test]
fn bad_names_clash_and_view_only_show_the_right_line() {
    for look in LOOKS {
        let long = "x".repeat(201);
        let max = starbase_templates::names::MAX_NAME;
        let cases = [
            ("", "Type a name".to_string()),
            ("a/b", "A name can't contain / or \\".to_string()),
            (long.as_str(), format!("That name is too long ({max} characters at most)")),
        ];
        for (name, words) in cases {
            let mut h = wide(NewKind::Document, look);
            h.state_mut().s.name = name.into();
            h.state_mut().s.name_touched = true;
            h.run_steps(2);
            h.get_by_label(&words);
            key(&mut h, egui::Key::Enter);
            assert!(!create_works(&mut h), "{words}: Create greyed");
            assert!(h.state().creates().is_empty(), "{words}: Enter makes nothing");
        }
        assert!(name_problem(NewKind::Document, &"x".repeat(max)).is_none());
        let mut h = wide(NewKind::Document, look);
        h.state_mut().taken = vec!["garden jobs.docx".into(), "Garden jobs (2).docx".into()];
        h.state_mut().s.name = "Garden jobs".into();
        h.run_steps(2);
        h.get_by_label("“Garden jobs” is already in Home projects. Create makes a second one called “Garden jobs (3)”.");
        assert!(create_works(&mut h), "a clash still creates");
        assert_eq!(h.state().creates()[0].name, "Garden jobs", "the server numbers it");
        let mut h = wide(NewKind::Document, look);
        h.state_mut().view_only = Some("Sam Reyes");
        h.run_steps(2);
        h.get_by_label("You can only view “Home projects”. Ask Sam Reyes for edit access, or choose another place with Change…");
        key(&mut h, egui::Key::Enter);
        assert!(!create_works(&mut h), "view-only: Create greyed");
    }
}

// 10
#[test]
fn narrow_fills_the_window_wide_is_540_centred() {
    for look in LOOKS {
        let h = harness(NewKind::Document, look, vec2(390.0, 780.0));
        let t = h.state();
        let d = t.target("new:dialog");
        assert!((d.left() - 16.0).abs() < 1.5 && (d.right() - 374.0).abs() < 1.5, "16 px gutters: {d:?}");
        for b in ["new:create", "new:cancel"] {
            let r = t.target(b);
            assert!(r.top() >= 780.0 - 72.0 && r.bottom() <= 780.0, "{b} pinned at the bottom: {r:?}");
        }
        let (blank, cv, letter) = (t.target("new:card:Blank"), t.target("new:card:CV"), t.target("new:card:Letter"));
        assert!((blank.top() - cv.top()).abs() < 0.5 && letter.top() > cv.bottom(), "2 per row");
        let h = wide(NewKind::Document, look);
        let d = h.state().target("new:dialog");
        assert!((d.width() + 48.0 - NEW_DIALOG_WIDTH).abs() < 1.5, "540 wide: {d:?}");
        assert!((d.center().x - 640.0).abs() < 1.5, "centred: {d:?}");
    }
}

fn walk(s: &egui::Shape, texts: &mut Vec<(String, f32)>, fills: &mut Vec<(egui::Rect, Color32)>) {
    match s {
        egui::Shape::Text(t) => {
            for sec in &t.galley.job.sections {
                texts.push((t.galley.job.text.clone(), sec.format.font_id.size));
            }
        }
        egui::Shape::Rect(r) => fills.push((r.rect, r.fill)),
        egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, texts, fills)),
        _ => {}
    }
}

// 11
#[test]
fn text_is_12px_or_more_every_control_is_labelled_and_the_fill_is_the_token() {
    for (look, dark) in [(&Look::LIGHT, false), (&Look::DARK, true)] {
        let mut h = wide(NewKind::Document, look);
        h.state_mut().view_only = Some("");
        h.state_mut().taken = vec!["Untitled document.docx".into()];
        h.state_mut().new_tab = true;
        h.run_steps(2);
        let (mut texts, mut fills) = (Vec::new(), Vec::new());
        h.output().shapes.iter().for_each(|c| walk(&c.shape, &mut texts, &mut fills));
        assert!(texts.len() > 10, "walked the texts: {}", texts.len());
        for (s, size) in &texts {
            assert!(*size >= 12.0, "{s:?} is {size} px");
        }
        for l in ["Name", "Change…", "Cancel", "Create", "Close", "Blank", "CV", "Letter", "Meeting notes", "Report", "Opens in a new tab"] {
            // "Name" is both the heading and the field's label, so ask for at least one.
            assert!(h.query_all_by_label(l).next().is_some(), "no control labelled {l:?}");
        }
        let want = crate::ui::rgb(crate::deep_space::dialog_bg(dark));
        assert!(fills.iter().any(|(r, c)| *c == want && r.width() >= 500.0), "dialog filled with the token (dark={dark})");
    }
}

// 12
#[test]
fn slow_says_still_trying_and_failure_keeps_everything() {
    for look in LOOKS {
        let mut h = wide(NewKind::Presentation, look);
        type_text(&mut h, "Quiz night");
        key(&mut h, egui::Key::Enter);
        assert!(h.query_by_label(SLOW).is_none(), "not slow yet");
        h.state_mut().s.phase = Phase::Creating { since: -100.0 };
        h.run_steps(2);
        h.get_by_label(SLOW);
        h.state_mut().s.failed(OFFLINE);
        h.run_steps(2);
        h.get_by_label(OFFLINE);
        assert_eq!(h.state().s.name, "Quiz night");
        h.get_by_label("Create").click();
        h.run_steps(2);
        let asks = h.state().creates();
        assert_eq!(asks.len(), 2);
        assert_eq!(asks[0], asks[1], "the retry is the same request, same token");
    }
}

// 13
#[test]
fn change_opens_save_in_picker_and_esc_closes_only_the_picker() {
    for look in LOOKS {
        let mut h = wide(NewKind::Board, look);
        h.get_by_label("Change…").click();
        h.run_steps(3);
        assert!(h.state().s.picker.is_some());
        assert!(h.query_all_by_label("Save in").count() >= 2, "picker titled Save in");
        h.get_by_label("Save here");
        key(&mut h, egui::Key::Escape);
        h.run_steps(2);
        assert!(h.state().s.picker.is_none(), "picker closed");
        assert_eq!(h.state().cancels(), 0, "the popup stays");
        h.get_by_label("New Kanban board");
        assert_eq!(h.ctx.memory(|m| m.focused()), h.state().change_id, "focus back on Change…");
        // Save here moves the popup's place.
        h.get_by_label("Change…").click();
        h.run_steps(3);
        h.get_by_label("Save here").click();
        h.run_steps(2);
        assert!(h.state().events.contains(&NewEvent::Chosen { place: String::new(), folder: "Home projects".into() }));
        assert!(h.state().s.picker.is_none());
    }
}

// Card 293 S7: every template card draws its preview picture (decoded once, kept in the context).
#[test]
fn template_cards_show_their_preview_pictures() {
    for look in LOOKS {
        for kind in [NewKind::Document, NewKind::Spreadsheet, NewKind::Presentation] {
            let h = wide(kind, look);
            assert!(!h.state().choices.is_empty());
            for c in &h.state().choices {
                assert!(c.preview.is_some(), "{} has a picture", c.key);
                let id = egui::Id::unique(("new_dialog_preview", c.key.as_str()));
                let tex = h.ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id));
                assert!(matches!(tex, Some(Some(_))), "{}: its picture was decoded and drawn", c.key);
                h.get_by_label(&c.name);
            }
        }
    }
    for t in starbase_templates::ALL {
        let png = starbase_templates::preview(t.key).expect("a picture");
        assert!(decode_png(png).is_some_and(|i| i.size == [240, 144]), "{}", t.key);
    }
    // Blank is drawn in code (no picture), and so are Kanban/Notes (no cards at all).
    assert!(Choice::blank().preview.is_none());
}

// Review fix 4: the clash hint compares the name the server will store.
#[test]
fn clash_hint_uses_the_cleaned_name() {
    let taken = vec!["a-b.docx".to_string(), "Untitled document.docx".to_string()];
    assert_eq!(clash_name(NewKind::Document, ".docx", "a:b", &taken).as_deref(), Some("a-b (2)"));
    assert_eq!(clash_name(NewKind::Document, ".docx", "  A?B ", &["a-b.docx".to_string()]).as_deref(), Some("A-B (2)"));
    assert_eq!(clash_name(NewKind::Document, ".docx", "..", &taken).as_deref(), Some("Untitled document (2)"), "dots mean the default name");
    assert_eq!(clash_name(NewKind::Document, ".docx", "fresh", &taken), None);
}

// Review fix 1 (popup side): "." and ".." are not an error, the file gets the default name.
#[test]
fn a_name_of_dots_is_sent_and_cleaned_to_the_default() {
    assert_eq!(clean_stem(NewKind::Presentation, "."), "Untitled presentation");
    assert_eq!(clean_stem(NewKind::Board, " .. "), "Untitled board");
    assert_eq!(clean_stem(NewKind::Document, ".hidden"), "hidden");
    assert!(name_problem(NewKind::Document, "..").is_none());
}

// Review fix 2: a retry keeps its token; a changed name, folder or template gets a fresh one.
#[test]
fn token_stays_for_a_plain_retry_and_changes_with_the_ask() {
    let mut h = wide(NewKind::Document, &Look::LIGHT);
    assert!(create_works(&mut h));
    h.state_mut().s.failed(OFFLINE);
    h.run_steps(2);
    assert!(create_works(&mut h), "plain retry");
    h.state_mut().s.failed(OFFLINE);
    h.state_mut().s.name = "Other".into();
    h.run_steps(2);
    assert_eq!(h.state().s.name, "Other", "the name really changed");
    assert!(create_works(&mut h), "after editing the name");
    h.state_mut().s.failed(OFFLINE);
    h.state_mut().s.folder = "Letters".into();
    h.run_steps(2);
    assert!(create_works(&mut h), "after changing the folder");
    h.state_mut().s.failed(OFFLINE);
    h.get_by_label("CV").click();
    h.run_steps(2);
    assert!(create_works(&mut h), "after picking a template");
    let t: Vec<String> = h.state().creates().iter().map(|a| a.token.clone()).collect();
    assert_eq!(t.len(), 5);
    assert_eq!(t[0], t[1], "plain retry keeps the token");
    assert_ne!(t[1], t[2], "name changed");
    assert_ne!(t[2], t[3], "folder changed");
    assert_ne!(t[3], t[4], "template changed");
    assert!(t.iter().all(|x| x.len() <= 64 && x.starts_with("0123456789abcdef")));
    assert_eq!(t.iter().collect::<std::collections::HashSet<_>>().len(), 4, "{t:?}");
}

// Card 293 S7, finding 2: the Kanban popup is titled "New Kanban board".
#[test]
fn kanban_popup_is_titled_new_kanban_board() {
    for look in LOOKS {
        let h = wide(NewKind::Board, look);
        h.get_by_label("New Kanban board");
        assert!(h.query_by_label("New board").is_none());
    }
}

// Finding 3: "Save in" shows the folder path; a narrow window shortens the middle, never the last folder.
#[test]
fn save_in_shows_the_path_and_shortens_it_in_a_narrow_window() {
    let h = wide(NewKind::Board, &Look::LIGHT);
    h.get_by_label("My files › Home projects");
    let long = "My files › Work › Clients › 2026 › Garden jobs";
    let w = |t: &str| t.chars().count() as f32 * 7.0;
    assert_eq!(fit_place(long, 400.0, &w), long, "fits: unchanged");
    assert_eq!(fit_place(long, 250.0, &w), "My files › … › Garden jobs");
    assert_eq!(fit_place(long, 100.0, &w), "… › Garden jobs");
    assert_eq!(fit_place("My files", 10.0, &w), "My files", "a lone place is left to the label");
    let mut h = harness(NewKind::Board, &Look::LIGHT, vec2(400.0, 700.0));
    h.state_mut().place = "My files › Work › Clients › 2026 › A very long folder name for gardens";
    h.run_steps(3);
    let r = h.state().target("new:place");
    let full = h.state().target("new:change");
    assert!(r.right() <= full.left(), "the path stays left of Change…: {r:?} {full:?}");
}

// Finding 4: template descriptions are whole or wrap to two lines; never clipped by the card.
#[test]
fn template_descriptions_are_not_clipped_at_1280_960_and_640() {
    for (w, whole) in [(1280.0, false), (960.0, false), (640.0, true)] {
        for look in LOOKS {
            let h = harness(NewKind::Document, look, vec2(w, 800.0));
            let mut seen = 0;
            for t in starbase_templates::of(starbase_templates::Kind::Document) {
                let card = h.state().target(&format!("new:card:{}", t.name));
                let mut found = false;
                for c in &h.output().shapes {
                    check_blurb(&c.shape, t.blurb, card, whole, &mut found);
                }
                assert!(found, "{} blurb drawn at {w}", t.name);
                seen += 1;
            }
            assert_eq!(seen, 4);
        }
    }
}

fn check_blurb(s: &egui::Shape, blurb: &str, card: egui::Rect, whole: bool, found: &mut bool) {
    match s {
        egui::Shape::Text(t) if t.galley.job.text == blurb => {
            *found = true;
            let rows = &t.galley.rows;
            assert!(rows.len() <= 2, "{blurb:?} wraps to at most two lines, got {}", rows.len());
            let shown: String = rows.iter().flat_map(|r| r.glyphs.iter().map(|g| g.chr)).collect();
            let cut = shown.contains('\u{2026}');
            if whole || rows.len() < 2 {
                assert!(!cut, "{blurb:?} shown in full: {shown:?}");
            }
            let bottom = t.pos.y + t.galley.rect.max.y;
            assert!(bottom <= card.bottom() - 2.0, "{blurb:?} inside its card: {bottom} vs {}", card.bottom());
        }
        egui::Shape::Vec(v) => v.iter().for_each(|s| check_blurb(s, blurb, card, whole, found)),
        _ => {}
    }
}

/// Card 340 slice 1: the popup refuses exactly what the server refuses, in the server's words
/// (it used to cut at 145 and word it differently).
#[test]
fn the_popup_uses_the_shared_naming_rules() {
    use starbase_templates::names;
    for kind in NewKind::ALL {
        assert!(name_problem(kind, &"x".repeat(names::MAX_NAME)).is_none(), "{kind:?}: 200 characters fit, as on the server");
        let long = "x".repeat(names::MAX_NAME + 1);
        assert_eq!(name_problem(kind, &long).as_deref(), names::problem(&long), "{kind:?}");
        assert_eq!(name_problem(kind, "a\nb").as_deref(), names::problem("a\nb"), "{kind:?}: control characters too");
        assert_eq!(kind.ending(), names::ending(kind.api()).unwrap(), "{kind:?}: one ending");
        assert_eq!(kind.default_name(), names::default_stem(kind.api()), "{kind:?}: one default name");
    }
}

// Card 629: the same popup for a template of somebody's own.

fn as_purpose(purpose: Purpose, name: &str, look: &'static Look) -> Harness<'static, T> {
    let mut h = wide(NewKind::Document, look);
    h.state_mut().s = NewState::new(NewKind::Document, "", "Home projects", "0123456789abcdef").with_purpose(purpose, name);
    h.run_steps(3);
    h
}

#[test]
fn save_as_template_has_its_own_words_and_no_cards() {
    for look in LOOKS {
        let mut h = as_purpose(Purpose::SaveTemplate { key: "file:a b".into() }, "Club letter", look);
        h.get_by_label("Save as template");
        h.get_by_label(TEMPLATE_LINE);
        assert!(h.query_by_label("Start from").is_none());
        assert!(h.query_by_label("Create").is_none());
        assert!(h.state().card_ids.is_empty());
        h.state_mut().taken = vec!["Club letter.docx".into()];
        h.run_steps(2);
        assert!(h.query_by_label_contains("a second one").is_none(), "a document of that name is no clash");
        h.state_mut().taken = vec!["club letter.dotx".into()];
        h.run_steps(2);
        h.get_by_label_contains("Save makes a second one called “Club letter (2)”.");
        h.get_by_label("Save").click();
        h.run_steps(2);
        let asks = h.state().creates();
        assert_eq!(asks.len(), 1);
        assert_eq!(
            asks[0].query(),
            "api/new?kind=doc&name=Club%20letter&folder=Home%20projects&template=file%3Aa%20b&as=template&token=0123456789abcdef"
        );
    }
}

#[test]
fn a_file_from_a_template_shows_that_one_card() {
    for look in LOOKS {
        let mut h = as_purpose(Purpose::From(Choice::new("file:t1", "Club letter", "2 days ago")), "Club letter", look);
        h.get_by_label("New document");
        h.get_by_label("Template");
        assert_eq!(h.state().card_ids.len(), 1, "no Blank and none of ours");
        type_text(&mut h, "Invitation");
        h.get_by_label("Create").click();
        h.run_steps(2);
        let asks = h.state().creates();
        assert_eq!(asks.len(), 1);
        assert_eq!(
            (asks[0].name.as_str(), asks[0].template.as_str(), asks[0].as_template),
            ("Invitation", "file:t1", false),
            "the name was selected: typing replaced it"
        );
    }
}

#[test]
fn a_very_long_template_name_stays_on_its_card() {
    let long = "Committee and allotment ".repeat(12);
    let mut h = as_purpose(Purpose::From(Choice::new("file:t1", &long, "2 days ago")), &long, &Look::LIGHT);
    let card = h.state().target(&format!("new:card:{long}"));
    let blank = wide(NewKind::Document, &Look::LIGHT).state().target("new:card:Blank");
    assert_eq!(card.size(), blank.size(), "as large as every card");
    let dialog = h.state().target("new:dialog");
    assert!(dialog.contains_rect(card), "{card:?} in {dialog:?}");
    h.run_steps(1);
}
