//! A fresh Backups tab state starts empty, off and unasked (card 348, A2a): every slot the
//! 18 old `Account::backup_*` fields had, with the value `#[derive(Default)]` gave them.

use super::Backups;

#[test]
fn a_new_backups_state_starts_empty_off_and_unasked() {
    let b = Backups::default();
    assert!(b.settings.is_none() && b.list.is_none() && b.key.is_none() && b.armed.is_none());
    assert!(b.delete_ask.is_none() && b.frees.is_none());
    assert!(b.to.is_empty() && b.old_key.is_empty() && b.people.is_empty());
    assert!(!b.on && !b.has_old && !b.folder_damaged && !b.fresh_ask && !b.mine);
    assert_eq!((b.hour, b.whose), (0, 0));
    assert_eq!(b.polled, 0.0);
}
