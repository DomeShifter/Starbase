//! A fresh Backups tab state starts empty, off and unasked (card 348, A2a): every slot the
//! 17 old `Account::backup_*` fields had, with the value `#[derive(Default)]` gave them.

use serde_json::json;

use super::{Backups, Reply};
use crate::busyrule::Answer;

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

/// Card 348 A2b: each answer keeps the busy class it had as a loose `Account` reply.
#[test]
fn each_backups_answer_keeps_its_own_busy_class() {
    let s = String::new;
    let got: Vec<Answer> = [
        Reply::Settings(json!({})),
        Reply::Enabled(true),
        Reply::List(Vec::new()),
        Reply::ListFailed(s()),
        Reply::PeopleFailed(s()),
        Reply::People(Vec::new()),
        Reply::Key(s()),
        Reply::Frees(s(), s()),
        Reply::Done(s()),
    ]
    .iter()
    .map(Reply::answer)
    .collect();
    assert_eq!(
        got,
        [
            Answer::Backup,
            Answer::BackupEnabled,
            Answer::BackupList,
            Answer::BackupListFailed,
            Answer::BackupPeopleFailed,
            Answer::BackupPeople,
            Answer::BackupKey,
            Answer::BackupFrees,
            Answer::BackupDone,
        ]
    );
}

/// Card 348 A2b: what `GET api/backup` says fills the form: before a set-up the suggested folder and
/// "every day" on; after it the saved folder, switch and hour; an hour that can't be is 23.
#[test]
fn the_form_is_filled_from_the_servers_answer() {
    let mut b = Backups::default();
    b.fill_backup_form(&json!({ "to": "", "suggest": "/backups", "on": false, "set_up": false }));
    assert_eq!((b.to.as_str(), b.on, b.hour), ("/backups", true, 3));
    b.fill_backup_form(&json!({ "to": "/disk", "suggest": "/backups", "on": false, "set_up": true, "hour": 5 }));
    assert_eq!((b.to.as_str(), b.on, b.hour), ("/disk", false, 5));
    b.fill_backup_form(&json!({ "to": "/disk", "on": true, "set_up": true, "hour": 40 }));
    assert_eq!((b.on, b.hour), (true, 23));
}
