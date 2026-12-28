//! Card 113 slice 1: the Sheets hover card on the shared thread card. Threads are made with the
//! real GridCraft commands the card runs, in the order a person makes them.
use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

/// Maya comments on B7, Sam replies; returns the thread as the engine keeps it.
fn maya_and_sam(resolved: bool) -> Comment {
    let mut s = gridcraft_engine::Session::new();
    s.execute("file.new", json!({})).unwrap();
    s.execute("review.newComment", json!({ "cell": "B7", "text": "@Sam is 148 right?", "author": "Maya Lee (maya)" })).unwrap();
    s.execute("review.replyComment", json!({ "cell": "B7", "text": "Yes", "author": "Sam Ode (sam)" })).unwrap();
    if resolved {
        s.execute("review.resolveComment", json!({ "cell": "B7", "resolved": true })).unwrap();
    }
    s.active().unwrap().wb.active().unwrap().comments.get(&CellRef::new(6, 1)).cloned().unwrap()
}

fn me(user: &'static str) -> impl Fn(&str) -> Whose {
    move |a: &str| whose(a, user)
}

#[test]
fn view_reads_the_engine_thread() {
    let c = maya_and_sam(false);
    let v = view_of(Some(&c), CellRef::new(6, 1), "Sheet1", false, true, &me("maya"));
    assert_eq!(v.anchor_label, "Cell B7 on Sheet1");
    assert_eq!(
        v.entries.iter().map(|e| (e.author.as_str(), e.whose)).collect::<Vec<_>>(),
        [("Maya Lee (maya)", Whose::Own), ("Sam Ode (sam)", Whose::Other)]
    );
    assert!(v.others_replied && !v.resolved && v.selected && v.editing.is_none());
    let v = view_of(Some(&c), CellRef::new(6, 1), "Sheet1", true, false, &me("sam"));
    assert_eq!(v.entries.iter().map(|e| e.whose).collect::<Vec<_>>(), [Whose::Other, Whose::Own]);
    assert!(!v.others_replied, "Sam's own reply is not someone else's");
    assert_eq!(v.editing, Some(0));
    assert!(view_of(Some(&maya_and_sam(true)), CellRef::new(6, 1), "Sheet1", false, false, &me("sam")).resolved);
    let new = view_of(None, CellRef::new(0, 0), "Q1", false, false, &me("sam"));
    assert!(new.entries.is_empty() && new.anchor_label == "Cell A1 on Q1");
}

/// Each card click runs the matching GridCraft command, and that command does what the card says.
#[test]
fn card_clicks_run_the_right_commands() {
    let b7 = CellRef::new(6, 1);
    let mut s = gridcraft_engine::Session::new();
    s.execute("file.new", json!({})).unwrap();
    s.execute("review.newComment", json!({ "cell": "B7", "text": "Hi", "author": "Maya Lee (maya)" })).unwrap();
    let get = |s: &gridcraft_engine::Session| s.active().unwrap().wb.active().unwrap().comments.get(&b7).cloned();
    for (a, resolved) in [(ThreadAction::Resolve, true), (ThreadAction::Reopen, false)] {
        let (cmd, p) = command(a, b7, &get(&s).unwrap(), None).unwrap();
        s.execute(cmd, p).unwrap();
        assert_eq!(get(&s).unwrap().resolved, resolved, "{a:?}");
    }
    assert!(command(ThreadAction::Edit(0), b7, &get(&s).unwrap(), None).is_none(), "Edit opens the box, it runs nothing");
    let (cmd, p) = command(ThreadAction::Delete(0), b7, &get(&s).unwrap(), None).unwrap();
    s.execute(cmd, p).unwrap();
    assert!(get(&s).is_none());
}

/// A read-only session is a viewer: Insert › Comment opens no box; otherwise it does. The box
/// follows `comment_rule::TABLE` for every role.
#[test]
fn read_only_opens_no_box() {
    for read_only in [true, false] {
        let mut app = SheetApp::new(gridcraft_engine::Session::new(), gridcraft_ui_egui::Services::default());
        app.session.execute("file.new", json!({})).unwrap();
        app.session.read_only = read_only;
        assert_eq!(role(&app), if read_only { Role::Viewer } else { Role::Editor });
        let mut c = Comments::default();
        c.start(&app);
        assert_eq!(c.writing(), !read_only, "read_only={read_only}");
    }
    use starbase_design::comment_rule::TABLE;
    for (i, role) in [Role::Viewer, Role::Commenter, Role::Editor, Role::Owner].into_iter().enumerate() {
        let row = |a: Act| TABLE.iter().find(|r| r.0 == a).unwrap().1[i];
        assert_eq!(may_write(role, Writing::New), row(Act::Add), "{role:?}");
        assert_eq!(may_write(role, Writing::Reply), row(Act::Reply), "{role:?}");
        assert_eq!(may_write(role, Writing::Edit), row(Act::EditOwn), "{role:?}");
    }
}

type State = (ThreadView, Role);

fn card(v: ThreadView, role: Role) -> Harness<'static, State> {
    let mut h = Harness::builder().with_size(egui::vec2(500.0, 500.0)).build_ui_state(
        |ui, st: &mut State| {
            thread_card(ui, theme::look(), egui::Id::unique("c"), &st.0, st.1, WIDTH, |_| {});
        },
        (v, role),
    );
    h.run_steps(3);
    h
}

/// Sam (can change the sheet) on Maya's thread: tick and Delete, never Edit; a read-only
/// session (role from `read_only`) gets neither; Maya gets Edit on her own.
#[test]
fn sheets_card_follows_the_rule() {
    let c = maya_and_sam(false);
    let mut h = card(view_of(Some(&c), CellRef::new(6, 1), "Sheet1", false, true, &me("sam")), Role::Editor);
    h.get_by_label("Cell B7 on Sheet1");
    h.get_by_label("Resolve");
    h.get_by_label("More options").click();
    h.run_steps(3);
    h.get_by_label("Delete");
    assert!(h.query_by_label("Edit").is_none());
    let h = card(view_of(Some(&c), CellRef::new(6, 1), "Sheet1", false, true, &me("sam")), Role::Viewer);
    assert!(h.query_by_label("Resolve").is_none() && h.query_by_label("More options").is_none());
    let mut h = card(view_of(Some(&c), CellRef::new(6, 1), "Sheet1", false, true, &me("maya")), Role::Editor);
    h.get_by_label("More options").click();
    h.run_steps(3);
    h.get_by_label("Edit");
    let h = card(view_of(Some(&maya_and_sam(true)), CellRef::new(6, 1), "Sheet1", false, false, &me("sam")), Role::Editor);
    h.get_by_label("Re-open");
    assert!(h.query_by_label("Resolve").is_none());
}

/// One comment on B7 by `author` with `text`, made with the real GridCraft command.
fn one_comment(author: &str, text: &str) -> Comment {
    let mut s = gridcraft_engine::Session::new();
    s.execute("file.new", json!({})).unwrap();
    s.execute("review.newComment", json!({ "cell": "B7", "text": text, "author": author })).unwrap();
    s.active().unwrap().wb.active().unwrap().comments.get(&CellRef::new(6, 1)).cloned().unwrap()
}

/// LEGACY: a comment with no Starbase author (an Excel name) may be edited by someone who can
/// change the sheet, as before card 113; a viewer gets no menu at all.
#[test]
fn excel_comment_is_editable_by_can_change() {
    let c = one_comment("Excel Person", "From the old workbook");
    let v = view_of(Some(&c), CellRef::new(6, 1), "Sheet1", false, true, &me("sam"));
    assert_eq!(v.entries[0].whose, Whose::Legacy);
    let mut h = card(v.clone(), Role::Editor);
    h.get_by_label("More options").click();
    h.run_steps(3);
    h.get_by_label("Edit");
    h.get_by_label("Delete");
    // "Can comment": neither Edit nor Delete, so the card shows no ⋮ at all (menu_rows is empty).
    let h = card(v.clone(), Role::Commenter);
    assert!(h.query_by_label("More options").is_none());
    assert!(starbase_design::ui::comment_thread::menu_rows(&v, Role::Commenter).is_empty());
    let h = card(v, Role::Viewer);
    assert!(h.query_by_label("More options").is_none());
    // Her own bare-username signature (empty display name) is hers to edit as a commenter.
    let v = view_of(Some(&one_comment("maya", "Mine")), CellRef::new(6, 1), "Sheet1", false, true, &me("maya"));
    assert_eq!(v.entries[0].whose, Whose::Own);
    let mut h = card(v, Role::Commenter);
    h.get_by_label("More options").click();
    h.run_steps(3);
    h.get_by_label("Edit");
}

/// ⋮ › Edit opens the box with the comment's FULL stored text: long, with line breaks and an @mention.
#[test]
fn edit_box_starts_from_the_full_text() {
    let long = format!("@Sam Ode please check these:\n{}\nline three\n\nthe end", "the energy bill went up in January. ".repeat(20));
    let c = one_comment("Maya Lee (maya)", &long);
    assert_eq!(c.text, long, "the engine keeps the text as written");
    let (w, draft) = edit_start(&c);
    assert_eq!(w, Writing::Edit);
    assert_eq!(draft, long);
    assert!(draft.starts_with("@Sam Ode") && draft.lines().count() == 5 && draft.len() > 700);
}

/// The sharing reply for a file Maya shares with Priya and Tom, as `GET api/files/<id>/sharing`
/// answers it (`sharing.rs`): Maya is signed in, so the "@" list offers Priya and Tom.
fn sharing_reply() -> serde_json::Value {
    json!({
        "people": [
            {"username": "maya", "name": "Maya", "colour": "#336699", "role": "owner"},
            {"username": "priya", "name": "Priya", "colour": "#5F6368", "role": "comment", "since": 1760000000.0},
            {"username": "tom", "name": "Tom", "colour": "", "role": "edit", "since": 1760000000.0}
        ],
        "link": "none", "link_since": null, "you": "owner", "folder": false, "public": {"on": false}
    })
}

type BoxState = (Draft, Vec<starbase_design::ui::comment_composer::ComposerEvent>, Option<(String, Vec<String>)>);

/// Done when (slice 2): Sheets' reply box is the shared box: "@Pri" lists Priya from the sharing
/// reply, Enter picks her, Ctrl+Enter replies on the cell and records the mention for her only.
#[test]
fn sheets_reply_box_mentions_priya() {
    let people = super::super::mentions::people_of(&sharing_reply(), "maya");
    assert_eq!(people.iter().map(|p| p.username.as_str()).collect::<Vec<_>>(), ["priya", "tom"], "never the signed-in person");
    super::super::mentions::set_for_test(Some("f42"), people.clone());
    let mut h = Harness::builder().with_size(egui::vec2(600.0, 500.0)).build_ui_state(
        move |ui, st: &mut BoxState| {
            let view = composer_view(Writing::Reply, true, true, &people);
            let out = comment_composer(ui, theme::look(), egui::Id::unique("b"), &mut st.0, &view);
            st.1.extend(out.event);
            st.2 = out.list;
        },
        (Draft::empty("a reply"), Vec::new(), None),
    );
    h.run_steps(3);
    let words = |w| {
        let v = composer_view(w, true, false, &[]);
        (v.hint, v.send)
    };
    assert_eq!(words(Writing::Reply), ("Reply or add others with @", "Reply"), "the mockup's words");
    assert_eq!(words(Writing::New), ("Comment or add others with @", "Comment"));
    assert_eq!(words(Writing::Edit), ("Edit comment", "Save"));
    h.input_mut().events.push(egui::Event::Text("Thanks! Adding @Pri".into()));
    h.run_steps(2);
    assert_eq!(h.state().2, Some(("Pri".to_string(), vec!["Priya".to_string()])));
    for (key, m) in [(egui::Key::Enter, egui::Modifiers::NONE), (egui::Key::Enter, egui::Modifiers::COMMAND)] {
        h.input_mut().events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m });
        h.input_mut().events.push(egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: m });
        h.run_steps(2);
    }
    let Some(starbase_design::ui::comment_composer::ComposerEvent::Sent { text, named }) = h.state().1.first().cloned() else {
        panic!("Ctrl+Enter sends: {:?}", h.state().1)
    };
    let (cmd, p) = sent(Writing::Reply, CellRef::new(6, 1), &text, "", None);
    let recorded = super::super::mentions::record(named);
    assert_eq!((cmd, p["cell"].as_str(), p["text"].as_str()), ("review.replyComment", Some("B7"), Some("Thanks! Adding @Priya")));
    assert_eq!(recorded, Some(("f42".to_string(), json!({ "users": ["priya"] }))));
    // Nobody named: no mentions request.
    assert_eq!(super::super::mentions::record(Vec::new()), None);
    super::super::mentions::set_for_test(None, Vec::new());
}
