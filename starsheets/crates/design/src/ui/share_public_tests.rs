//! #1099 follow-up: `public_change` is the owner's alone (the server refuses anyone else).
use super::*;
use crate::role::Role;
use crate::ui::share_dialog::{Kind, ShareDialog};

fn dialog(you: Role) -> ShareDialog {
    let mut d = ShareDialog::new(Kind::Doc, "Plan");
    d.load(Vec::new(), Vec::new(), None, you);
    d.load_extras(Some(PublicLink { on: false, url: "x".into(), ..PublicLink::default() }));
    // The switch is turned on in the draft (what a click does).
    d.public.as_mut().unwrap().now.on = true;
    d
}

#[test]
fn only_the_owner_sends_a_public_change() {
    assert_eq!(dialog(Role::Owner).public_change().map(|c| c.on), Some(true), "positive control: the owner's change is sent");
    for you in [Role::Editor, Role::Commenter, Role::Viewer] {
        let d = dialog(you);
        assert!(d.public_change().is_none(), "{you:?} sends no public change");
        assert!(d.extras_undo().is_none(), "{you:?} has nothing to undo");
        assert!(!d.extras_changed());
    }
}
