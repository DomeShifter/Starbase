//! Card 424: signing in again never starts a page that holds picture edits or files not sent yet.

use super::{Home, photo_edit::Editor};

#[test]
fn signin_again_picture_edits_and_files_hold_the_page() {
    let mut h = Home::default();
    assert!(!h.holds_work(), "nothing open");
    h.photos.editor = Some(Editor::empty("p1", "a.jpg"));
    assert!(!h.holds_work(), "a picture only opened");
    h.photos.editor.as_mut().unwrap().edits.vibrance = 15;
    assert!(h.holds_work(), "edits not saved");
    h.photos.editor = None;
    h.uploads.add("ada", "a.txt".into(), vec![1], 0, false);
    assert!(h.holds_work(), "a file for Drive");
    h.uploads.cancel();
    assert!(!h.holds_work(), "cancelled");
    h.photos.up.batch.add("ada", "a.jpg".into(), vec![1], 0, false);
    assert!(h.holds_work(), "a picture for Photos");
}
