//! Card 347 slice 2: the notebook Share window reads a role word it does not know as a viewer
//! (it used to read it as owner). Replies are the server's real sharing shape.

use serde_json::json;
use starbase_design::Role;
use starbase_design::ui::share_dialog::{Kind, ShareDialog};

use super::state::ShareUi;

fn load(you: serde_json::Value, bob: serde_json::Value) -> ShareUi {
    let mut ui = ShareUi {
        id: "n1".into(),
        dialog: ShareDialog::new(Kind::File, "Notes"),
        share: Some(json!({"people": [{"username": "ann", "role": "owner"}, {"username": "bob", "role": bob}], "link": "none", "you": you})),
        users: Some(json!([{"username": "ann", "name": "Ann"}, {"username": "bob", "name": "Bob"}])),
    };
    ui.load("bob");
    ui
}

fn bobs_access(ui: &ShareUi) -> Option<Role> {
    ui.dialog.people.iter().find(|p| p.username == "bob").and_then(|p| p.role)
}

#[test]
fn an_unknown_role_word_in_the_notebook_share_reply_is_a_viewer() {
    // Positive control: the real words are read.
    let ok = load(json!("edit"), json!("edit"));
    assert_eq!((ok.dialog.you, bobs_access(&ok)), (Role::Editor, Some(Role::Editor)));
    for odd in [json!("superuser"), json!(9), json!("")] {
        let ui = load(odd.clone(), odd.clone());
        assert_eq!(ui.dialog.you, Role::Viewer, "you = {odd}");
        assert_eq!(bobs_access(&ui), Some(Role::Viewer), "person = {odd}");
    }
}

/// Card 349: what a sign-in page of a network answers, as the browser side hands it on.
fn a_page(what: &'static str) -> super::state::Response {
    let page = starbase_design::browser_file::changed(Ok((200, (), b"<html>Sign in</html>".to_vec())));
    super::state::answered(what, page.map(|(status, (), body)| (status, body)))
}

#[test]
fn s349j_a_share_of_a_notebook_a_page_answered_is_not_called_saved() {
    use super::unsaved_tests::{answer, page};
    let (mut n, _) = page();
    let mut ui = load(json!("owner"), json!("edit"));
    ui.dialog.set("bob", None);
    n.share = Some(ui);
    answer(&mut n, a_page("shared"));
    let ui = n.share.as_ref().expect("the window stays");
    assert!(ui.dialog.error.as_deref().is_some_and(|e| e.contains("something other than Starbase answered")), "{:?}", ui.dialog.error);
    assert!(!ui.dialog.ticked("bob"), "what was picked is still picked");
    assert!(n.said.is_none() && n.waiting.is_none());
    answer(&mut n, super::state::answered("shared", Ok((200, b"{}".to_vec()))));
    assert!(n.share.is_none() && n.said.is_some(), "control: the server's own yes");
}

#[test]
fn s349j_a_notebook_a_page_deleted_forever_is_asked_for_again() {
    use super::{
        state::Todo,
        unsaved_tests::{answer, page},
    };
    for what in ["forever", "delete", "rename", "restore"] {
        let (mut n, _) = page();
        answer(&mut n, a_page(what));
        let said = n.said.clone().unwrap_or_default();
        assert!(said.contains("something other than Starbase answered"), "{what}: {said:?}");
        assert!(n.book.is_some() && n.book_undo.is_none(), "{what}: the notebook is still open");
        assert!(what != "forever" || n.todo.contains(&Todo::BinList), "the Bin is asked for again");
    }
    // A note's own change isn't lost: it is sent again by itself.
    assert!(matches!(a_page("item"), super::state::Response::Reply("item", 0, _)));
}
