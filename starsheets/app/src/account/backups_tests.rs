//! A fresh Backups tab state starts empty, off and unasked (card 348, A2a): every slot the
//! 17 old `Account::backup_*` fields had, with the value `#[derive(Default)]` gave them.

use serde_json::json;

use super::{Backups, Reply, Took, run_unanswered, saved_words};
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
        Reply::Settings(0, json!({})),
        Reply::Enabled(true),
        Reply::List(Vec::new()),
        Reply::ListFailed(s()),
        Reply::PeopleFailed(s()),
        Reply::People(Vec::new()),
        Reply::Key(s()),
        Reply::Frees(s(), s()),
        Reply::Done(s()),
        Reply::SettingsFailed(s()),
        Reply::Saved(None),
        Reply::SaveFailed(s()),
        Reply::Restoring(1, json!({})),
        Reply::Restored(s()),
        Reply::RestoreFailed(s()),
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
            Answer::Backup,
            Answer::BackupDone,
            Answer::Error,
            Answer::Backup,
            Answer::BackupDone,
            Answer::Error,
        ]
    );
}

/// Card 704: a restore is asked about every two seconds, and an answer that comes after its end
/// (or for the one before) is not shown over the result.
#[test]
fn how_far_a_restore_is_is_shown_only_while_it_runs() {
    let mut b = Backups::default();
    let far = json!({ "files": 1, "all_files": 3, "size": "1 KB", "all_size": "3 KB" });
    assert_eq!(b.restore_to_ask(100.0), None);
    let first = b.restore_starts(100.0);
    assert_eq!((b.restore_to_ask(101.0), b.restore_to_ask(102.5), b.restore_to_ask(103.0)), (None, Some(first), None));
    assert!(b.restore_said(first, &far).is_some_and(|s| s.contains("1 of 3 files")));
    assert_eq!(b.restore_said(first, &serde_json::Value::Null), None);
    b.restoring = None;
    assert_eq!((b.restore_to_ask(200.0), b.restore_said(first, &far)), (None, None));
    let second = b.restore_starts(200.0);
    assert!(b.restore_said(first, &far).is_none() && b.restore_said(second, &far).is_some());
}

/// Card 704: a proxy gives up after ten minutes, say, and the restore goes on: the page goes on too.
#[test]
fn a_cut_connection_is_not_the_end_of_a_restore() {
    let far = json!({ "files": 1, "all_files": 3, "size": "1 KB", "all_size": "3 KB" });
    let (none, unheard) = (serde_json::Value::Null, json!({}));
    let mut b = Backups::default();
    let first = b.restore_starts(100.0);
    assert_eq!(b.restore_over(first, &none), None, "its request still waits: that has the last word");
    b.restore_failed("cut".into());
    let n = b.restore_to_ask(100.1).expect("asked at once");
    assert_eq!(b.restore_over(first, &none), None, "the answer to an earlier question");
    assert_eq!((b.restore_over(n, &unheard), b.restore_over(n, &far)), (None, None));
    assert!(b.restore_said(n, &far).is_some_and(|s| s.contains("1 of 3 files")), "it goes on, and says so");
    assert_eq!(b.restore_over(n, &unheard), None, "no answer isn't the end");
    assert_eq!((b.restore_over(n, &none), b.restoring), (Some(Ok(())), None));
    // The server's own no: there is no restore.
    b.restore_starts(200.0);
    b.restore_failed("no room".into());
    let n = b.restore_to_ask(200.1).unwrap();
    assert_eq!((b.restore_over(n, &unheard), b.restore_over(n, &none), b.restoring), (None, Some(Err("no room".into())), None));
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

/// Card 510: the tab as it is after the server's settings arrived.
fn read(to: &str, on: bool, version: &str) -> serde_json::Value {
    json!({ "to": to, "suggest": "", "on": on, "enabled": true, "set_up": !to.is_empty(), "hour": 3, "version": version, "running": false })
}

fn opened() -> Backups {
    let mut b = Backups::default();
    assert_eq!(b.take_settings(read("/one", true, "v1")), Took { ask_list: true, ..Took::default() });
    b
}

/// Save sends a changed choice from any tab, and nothing when nothing was changed.
#[test]
fn s510_save_sends_only_what_was_changed() {
    let mut b = opened();
    assert!(!b.waiting() && b.window_save().is_none());
    b.to = " /one/ ".into();
    assert!(!b.waiting(), "the same folder, written otherwise");
    b.hour = 5;
    assert!(b.waiting());
    assert_eq!(b.window_save(), Some(json!({ "to": "/one", "on": true, "hour": 5 })));
    let mut b = opened();
    b.on = false;
    assert_eq!(b.window_save(), Some(json!({ "to": "/one", "on": false, "hour": 3 })));
    // The recovery key of a folder used before: only with its switch on, and it alone is a change too.
    let mut b = opened();
    b.old_key = " abcd-ef ".into();
    assert!(!b.waiting());
    b.has_old = true;
    assert_eq!(b.window_save(), Some(json!({ "to": "/one", "on": true, "hour": 3, "key": "abcd-ef" })));
}

/// The tab of backups that were never set up, as the server suggests it.
fn never_set_up(enabled: bool) -> Backups {
    let mut b = Backups::default();
    b.take_settings(json!({ "to": "", "suggest": "/backups", "on": false, "enabled": enabled, "set_up": false, "hour": 3, "version": "v0" }));
    b
}

/// Save never sets backups up, whatever was typed: only their own button does.
#[test]
fn s510_save_never_sets_backups_up() {
    let mut b = never_set_up(true);
    assert_eq!(b.window_save(), None, "a colour was changed, Save pressed while looking at Backups");
    assert!(!b.not_kept(), "nothing was chosen: nothing to say");
    let mut b = never_set_up(false);
    b.hour = 5;
    assert_eq!(b.window_save(), None, "switched off, never set up, another hour");
    let mut b = never_set_up(true);
    b.to = "/two".into();
    assert_eq!(b.window_save(), None, "a typed folder");
    assert!(b.not_kept() && b.can_save(), "the window closes with a word about it");
    assert_eq!(b.first_set_up(), Some(json!({ "to": "/two", "on": true, "hour": 3 })), "positive control: the button does");
    assert_eq!(b.first_set_up(), None, "once");
    assert!(!b.can_save());
    // Set up already: the button's request never goes, and Save has nothing to excuse.
    let mut b = opened();
    b.hour = 5;
    assert!(b.first_set_up().is_none() && !b.not_kept());
    // Not read yet: neither goes.
    b.settings = None;
    assert!(b.first_set_up().is_none() && b.window_save().is_none() && !b.not_kept());
}

/// After a save the window closes only when nothing else in it waits: Sheets' own choices neither.
#[test]
fn s510_a_choice_in_sheets_survives_a_save_on_backups() {
    let mut b = opened();
    b.hour = 5;
    assert!(b.window_save().is_some());
    b.saved();
    assert!(b.closes(false, 0), "positive control: nothing waits");
    assert!(!b.closes(false, 1), "one choice waits in Sheets");
    assert!(!b.closes(true, 0), "there is something to look at");
    b.hour = 6;
    assert!(!b.closes(false, 0), "typed since");
}

/// An answer to a question asked before the save says nothing: not "Changed on another device", and
/// what was typed since stays.
#[test]
fn s510_an_answer_older_than_the_save_is_not_looked_at() {
    let mut b = opened();
    let before = b.changes;
    b.to = "/two".into();
    assert!(b.window_save().is_some());
    b.saved();
    let after = b.changes;
    b.hour = 7;
    assert_eq!(b.take_answer(before, read("/one", true, "v1")), None, "asked before the save");
    assert_eq!((b.to.as_str(), b.hour), ("/two", 7));
    assert_eq!(b.take_answer(after, read("/two", true, "v2")), Some(Took::default()), "ours, not another device's");
    assert_eq!((b.to.as_str(), b.hour, b.waiting()), ("/two", 7, true));
    assert!(b.take_answer(after, read("/three", true, "v3")).expect("not old").elsewhere, "positive control: another device's is said");
}

/// No answer to "Back up now" is not a failure: the server may be at it. A refusal is one.
#[test]
fn s510_a_backup_without_an_answer_may_still_be_running() {
    let (words, wrong) = run_unanswered(true, "the file server did not answer in time".into());
    assert!(!wrong && words.contains("may still be running"), "{words}");
    assert_eq!(run_unanswered(false, "no room".into()), ("no room".to_string(), true));
}

/// One save at a time; a save that failed leaves the choice waiting, and the
/// next Save sends it again.
#[test]
fn s510_a_save_that_failed_can_be_sent_again() {
    let mut b = opened();
    b.to = "/two".into();
    let sent = b.window_save();
    assert!(sent.is_some() && !b.can_save() && b.window_save().is_none(), "one at a time");
    b.hour = 9;
    assert!(b.window_save().is_none(), "also when something was changed since");
    b.hour = 3;
    b.sent = None; // what Reply::SaveFailed does
    b.take_settings(read("/one", true, "v1"));
    assert_eq!(b.to, "/two", "still what was typed");
    assert!(b.can_save());
    assert_eq!(b.window_save(), sent);
    // It was kept after all (only the answer got lost): nothing waits, and nobody else is blamed.
    b.sent = None;
    assert_eq!(b.take_settings(read("/two", true, "v2")), Took::default());
    assert!(!b.waiting());
}

/// Saved: the form is what the server holds; what was typed after Save was pressed still waits.
#[test]
fn s510_saved_choices_no_longer_wait() {
    let mut b = opened();
    (b.to, b.has_old, b.old_key) = ("/two".into(), true, "abcd".into());
    b.window_save();
    b.saved();
    assert!(!b.waiting() && b.can_save() && b.old_key.is_empty() && !b.has_old);
    assert_eq!(b.take_settings(read("/two", true, "v2")), Took::default(), "our own save is not another device's");
    let mut b = opened();
    b.to = "/two".into();
    b.window_save();
    b.hour = 7;
    b.saved();
    assert!(b.waiting());
    b.take_settings(read("/two", true, "v2"));
    assert_eq!((b.to.as_str(), b.hour, b.waiting()), ("/two", 7, true));
    // Cancel pressed while the save was on its way: the form shows what was saved.
    let mut b = opened();
    b.to = "/two".into();
    b.window_save();
    b.put_away();
    b.saved();
    assert_eq!((b.to.as_str(), b.waiting()), ("/two", false));
}

/// Typed and not saved: kept while the tab is read again, replaced (with a word) only when another
/// device changed the same settings.
#[test]
fn s510_what_was_typed_stays_until_save_or_cancel() {
    let mut b = opened();
    b.to = "/two".into();
    b.take_settings(read("/one", true, "v1"));
    assert_eq!(b.to, "/two", "read again");
    // Back from Sheets' own tab: everything is asked for again.
    b.settings = None;
    assert!(!b.can_save(), "not before the settings are read again");
    assert!(!b.take_settings(read("/one", true, "v1")).elsewhere);
    assert_eq!((b.to.as_str(), b.can_save()), ("/two", true));
    // Our own switch at the top is another version, not another device.
    b.mine = true;
    assert!(!b.take_settings(read("/one", true, "v2")).elsewhere);
    assert_eq!(b.to, "/two");
    // Another device chose another folder.
    assert!(b.take_settings(read("/three", true, "v3")).elsewhere);
    assert_eq!((b.to.as_str(), b.waiting()), ("/three", false));
    // Nothing typed: another device's change shows, with a word.
    assert!(b.take_settings(read("/four", true, "v4")).elsewhere);
    assert_eq!(b.to, "/four");
    // Cancel.
    (b.to, b.on, b.hour, b.has_old, b.old_key) = ("/five".into(), false, 9, true, "abcd".into());
    (b.delete_ask, b.fresh_ask) = (Some("x".into()), true);
    b.put_away();
    assert_eq!((b.to.as_str(), b.on, b.hour, b.waiting()), ("/four", true, 3, false));
    assert!(b.old_key.is_empty() && b.delete_ask.is_none() && !b.fresh_ask);
}

/// The window stays open after a save only when there is something to look at.
#[test]
fn s510_the_words_after_a_save() {
    assert!(saved_words(Some("made")).1 && saved_words(Some("found")).1);
    assert!(!saved_words(Some("made")).0.contains("below"), "said in a message too, where nothing is below");
    assert_eq!(saved_words(Some("saved")), ("Saved.", false));
    assert_eq!(saved_words(None), ("Saved.", false));
}

/// While backups are off a list or people that can't be read are no error at all (card 211).
#[test]
fn s510_nothing_failed_while_backups_are_off() {
    let mut b = Backups::default();
    let mut v = read("/one", true, "v1");
    v["enabled"] = json!(false);
    b.take_settings(v);
    b.list_failed("no".into());
    b.people_failed("no".into());
    assert_eq!((b.list_error.clone(), b.list_shown(false)), (None, "off"));
}
