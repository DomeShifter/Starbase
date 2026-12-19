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
