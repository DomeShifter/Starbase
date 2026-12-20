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

fn me(user: &'static str) -> impl Fn(&str) -> bool {
    move |a: &str| starbase_design::comment_rule::is_own(a, user)
}

#[test]
fn view_reads_the_engine_thread() {
    let c = maya_and_sam(false);
    let v = view_of(Some(&c), CellRef::new(6, 1), "Sheet1", false, true, &me("maya"));
    assert_eq!(v.anchor_label, "Cell B7 on Sheet1");
    assert_eq!(v.entries.iter().map(|e| (e.author.as_str(), e.own)).collect::<Vec<_>>(), [("Maya Lee (maya)", true), ("Sam Ode (sam)", false)]);
    assert!(v.others_replied && !v.resolved && v.selected && v.editing.is_none());
    let v = view_of(Some(&c), CellRef::new(6, 1), "Sheet1", true, false, &me("sam"));
    assert_eq!(v.entries.iter().map(|e| e.own).collect::<Vec<_>>(), [false, true]);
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
        let (cmd, p) = command(a, b7).unwrap();
        s.execute(cmd, p).unwrap();
        assert_eq!(get(&s).unwrap().resolved, resolved, "{a:?}");
    }
    assert!(command(ThreadAction::Edit(0), b7).is_none(), "Edit opens the box, it runs nothing");
    let (cmd, p) = command(ThreadAction::Delete(0), b7).unwrap();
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
