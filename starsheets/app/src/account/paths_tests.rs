//! A fresh folders state starts empty and unasked (card 348, A3): every slot the 18 old `Account`
//! fields had, with the value `#[derive(Default)]` gave them.

use super::Folders;

#[test]
fn a_new_folders_state_starts_empty_and_unasked() {
    let f = Folders::default();
    assert!(f.paths.is_none() && !f.paths_asked.get() && f.mounts.is_empty() && f.path_editor.is_none());
    assert!(f.remove_ask.is_none() && f.folders_jump.is_none() && !f.folders_reveal);
    assert_eq!((f.folder_tops, f.folders_offset, f.check_seq), ([0.0; 3], 0.0, 0));
    assert!(f.undo_next.is_none() && f.path_undo.is_none() && f.path_queue.is_empty());
    assert!(f.server_folders.is_none() && f.server_undo.is_none() && f.server_undo_next.is_none());
    assert!(f.server_queue.is_empty() && f.server_picker.is_none());
}
