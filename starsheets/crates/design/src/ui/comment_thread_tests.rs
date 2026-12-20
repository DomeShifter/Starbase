//! Card 113 slice 1: the shared thread card. Which buttons it shows comes from
//! `comment_rule::TABLE` (read here, never copied); the threads are shaped as Sheets hands them in.
use super::comment_thread::*;
use crate::Role;
use crate::comment_rule::{Act, TABLE};
use crate::ui::Look;
use egui::{Id, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

fn entry(author: &str, text: &str, whose: crate::comment_rule::Whose) -> Entry {
    Entry { author: author.into(), when: None, text: text.into(), whose }
}

/// Maya's thread on B7 with Sam's reply, as the signed-in `me` sees it.
fn thread(me: &str, resolved: bool) -> ThreadView {
    let first = "Maya Lee (maya)";
    let reply = "Sam Ode (sam)";
    ThreadView {
        anchor: Anchor::Cell,
        anchor_label: "Cell B7 on Sheet1".into(),
        entries: vec![
            entry(first, "@Sam the energy bill went up in January. Is 148 right?", crate::comment_rule::whose(first, me)),
            entry(reply, "Yes, the new tariff started on 1 January.", crate::comment_rule::whose(reply, me)),
        ],
        resolved,
        resolved_by: None,
        selected: true,
        editing: None,
        others_replied: crate::comment_rule::others_replied([reply], me),
    }
}

type State = (ThreadView, Role, Vec<ThreadAction>, Vec<&'static str>);

fn harness(view: ThreadView, role: Role) -> Harness<'static, State> {
    let mut h = Harness::builder().with_size(vec2(500.0, 500.0)).build_ui_state(
        |ui, st: &mut State| {
            // In a row, as a panel of cards may hold it: the card still stacks top to bottom.
            ui.horizontal_top(|ui| {
                let out = thread_card(ui, &Look::DARK, Id::unique("t"), &st.0, st.1, 300.0, |ui| {
                    ui.label("reply slot");
                });
                st.2.extend(out.action);
                st.3 = out.targets.iter().map(|t| t.0).collect();
            });
        },
        (view, role, Vec::new(), Vec::new()),
    );
    h.run_steps(3);
    h
}

fn allowed(act: Act, role: Role) -> bool {
    let col = [Role::Viewer, Role::Commenter, Role::Editor, Role::Owner].iter().position(|r| *r == role).unwrap();
    TABLE.iter().find(|(a, _)| *a == act).unwrap().1[col]
}

/// Done when: the card shows the anchor line, names, texts, the tick and ⋮; clicking the tick
/// asks to Resolve.
#[test]
fn card_shows_names_tick_and_menu() {
    let mut h = harness(thread("maya", false), Role::Owner);
    for label in ["Cell B7 on Sheet1", "Maya Lee", "Sam Ode", "reply slot"] {
        h.get_by_label(label);
    }
    h.get_by_label_contains("the energy bill went up");
    let (maya, sam) = (h.get_by_label("Maya Lee").rect(), h.get_by_label("Sam Ode").rect());
    assert!(sam.top() > maya.bottom() + 20.0, "the reply sits under the first comment: {maya:?} {sam:?}");
    assert!(h.get_by_label("reply slot").rect().top() > sam.bottom(), "the slot is last");
    h.get_by_label("More options");
    h.get_by_label("Resolve").click();
    h.run_steps(2);
    assert_eq!(h.state().2, vec![ThreadAction::Resolve]);
    assert!(h.state().3.contains(&"comment:resolve") && h.state().3.contains(&"comment:card"));
}

/// Done when: Edit is hidden on another person's thread for every role, Delete follows the
/// table (Can change and Owner: yes; Can comment: no), and a viewer gets no tick, no ⋮.
#[test]
fn menu_rows_follow_the_rule_for_each_role() {
    for role in [Role::Viewer, Role::Commenter, Role::Editor, Role::Owner] {
        // Sam looks at Maya's thread: someone else's.
        let mut h = harness(thread("sam", false), role);
        let rows: Vec<_> = menu_rows(&h.state().0, role).into_iter().map(|r| r.0).collect();
        let mut want = Vec::new();
        if allowed(Act::DeleteOther, role) {
            want.push("Delete");
        }
        assert_eq!(rows, want, "{role:?} on someone else's thread");
        assert_eq!(h.query_by_label("Resolve").is_some(), allowed(Act::Resolve, role), "{role:?} tick");
        let more = h.query_by_label("More options").is_some();
        assert_eq!(more, !want.is_empty(), "{role:?} ⋮");
        if more {
            h.get_by_label("More options").click();
            h.run_steps(3);
            assert!(h.query_by_label("Edit").is_none(), "{role:?}: Edit on another person's words");
            h.get_by_label("Delete").click();
            h.run_steps(2);
            assert_eq!(h.state().2, vec![ThreadAction::Delete(0)]);
        }
    }
    // Maya's own thread with Sam's reply: she edits as a commenter but may not delete it any more.
    let rows = |role| menu_rows(&thread("maya", false), role).into_iter().map(|r| r.0).collect::<Vec<_>>();
    assert_eq!(rows(Role::Commenter), ["Edit"]);
    assert_eq!(rows(Role::Editor), ["Edit", "Delete"]);
    let mut alone = thread("maya", false);
    alone.entries.truncate(1);
    alone.others_replied = false;
    assert_eq!(menu_rows(&alone, Role::Commenter).into_iter().map(|r| r.0).collect::<Vec<_>>(), ["Edit", "Delete"]);
    let mut h = harness(thread("maya", false), Role::Commenter);
    h.get_by_label("More options").click();
    h.run_steps(3);
    h.get_by_label("Edit").click();
    h.run_steps(2);
    assert_eq!(h.state().2, vec![ThreadAction::Edit(0)]);
}

/// Done when: a resolved thread folds to one line with Re-open (no tick, no reply slot); a
/// viewer sees it folded without Re-open.
#[test]
fn resolved_card_folds_with_reopen() {
    let mut h = harness(thread("sam", true), Role::Commenter);
    h.get_by_label("Resolved");
    h.get_by_label("1 reply");
    assert!(h.query_by_label("Resolve").is_none() && h.query_by_label("reply slot").is_none());
    assert!(h.query_by_label("Sam Ode").is_none(), "folded: only the first comment");
    h.get_by_label("Re-open").click();
    h.run_steps(2);
    assert_eq!(h.state().2, vec![ThreadAction::Reopen]);
    let h = harness(thread("sam", true), Role::Viewer);
    h.get_by_label("Resolved");
    assert!(h.query_by_label("Re-open").is_none());
}

/// Done when (card 113 slice 2b): a resolved thread keeps its ⋮ with Delete for whoever the table
/// lets delete it, so it can go without being re-opened first; a folded card never offers Edit.
#[test]
fn resolved_card_keeps_delete_for_who_may_delete() {
    for role in [Role::Viewer, Role::Commenter, Role::Editor, Role::Owner] {
        // Sam looks at Maya's resolved thread.
        let mut h = harness(thread("sam", true), role);
        let may = allowed(Act::DeleteOther, role);
        assert_eq!(h.query_by_label("More options").is_some(), may, "{role:?} ⋮ on a resolved thread");
        if may {
            assert!(h.state().3.contains(&"comment:more"), "{role:?}: the ⋮ has its target name");
            h.get_by_label("More options").click();
            h.run_steps(3);
            assert!(h.query_by_label("Edit").is_none(), "{role:?}: no Edit on a folded card");
            h.get_by_label("Delete").click();
            h.run_steps(2);
            assert_eq!(h.state().2, vec![ThreadAction::Delete(0)], "{role:?}");
        }
    }
    // Maya's own resolved thread, nobody else replied: a commenter may delete it, still no Edit.
    let mut alone = thread("maya", true);
    alone.entries.truncate(1);
    alone.others_replied = false;
    let mut h = harness(alone, Role::Commenter);
    h.get_by_label("More options").click();
    h.run_steps(3);
    assert!(h.query_by_label("Edit").is_none());
    h.get_by_label("Delete");
}

/// Replies past the first three wait behind "N more replies"; the entry being edited has no text.
#[test]
fn long_threads_fold_and_editing_hides_the_text() {
    let mut v = thread("maya", false);
    for i in 0..4 {
        v.entries.push(entry("Sam Ode (sam)", &format!("reply {i}"), crate::comment_rule::Whose::Other));
    }
    v.editing = Some(0);
    let mut h = harness(v, Role::Editor);
    assert!(h.query_by_label_contains("the energy bill").is_none());
    h.get_by_label("reply 1");
    assert!(h.query_by_label("reply 2").is_none());
    h.get_by_label("2 more replies").click();
    h.run_steps(3);
    h.get_by_label("reply 3");
}

#[test]
fn at_names_become_chips() {
    assert_eq!(chips("@Sam the bill"), [("@Sam", true), (" the bill", false)]);
    assert_eq!(chips("ask @Priya, @tom"), [("ask ", false), ("@Priya", true), (", ", false), ("@tom", true)]);
    assert_eq!(chips("mail me@home.com or @"), [("mail me@home.com or @", false)]);
    assert_eq!(chips(""), Vec::<(&str, bool)>::new());
}

/// The card light and dark, for the lead to compare with the mockup (written under
/// `~/.cache/starbase-shots/s113a/` when HOME is set).
#[test]
fn card_pictures_light_and_dark() {
    for (name, look, dark) in [("dark", Look::DARK, true), ("light", Look::LIGHT, false)] {
        let ctx = egui::Context::default();
        ctx.set_visuals(if dark { egui::Visuals::dark() } else { egui::Visuals::light() });
        let open = thread("maya", false);
        let mut done = thread("maya", true);
        done.resolved_by = Some("Priya · 14 Dec".into());
        done.selected = false;
        let shot = crate::shot::render(&ctx, vec2(720.0, 420.0), 3, |ui| {
            ui.horizontal_top(|ui| {
                thread_card(ui, &look, Id::unique("a"), &open, Role::Owner, 300.0, |ui| {
                    ui.label("Reply or add others with @");
                });
                thread_card(ui, &look, Id::unique("b"), &done, Role::Owner, 300.0, |_| {});
            });
        });
        let first = &shot.rgba[..4];
        assert!(shot.rgba.chunks(4).filter(|p| *p != first).count() > 2000, "{name} is blank");
        let Some(home) = std::env::var_os("HOME") else { continue };
        let dir = std::path::Path::new(&home).join(".cache/starbase-shots/s113a");
        if std::fs::create_dir_all(&dir).is_err() {
            continue;
        }
        let file = std::fs::File::create(dir.join(format!("thread-card-{name}.png"))).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), shot.width, shot.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&shot.rgba).unwrap();
    }
}
