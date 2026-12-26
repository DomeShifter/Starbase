//! The title bar's save line for a live file (card 303 8c): which words and which state the tab
//! shows. Apart from `live.rs` (browser only) so the tests can run it.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use crate::shell::SaveState;

/// A viewer's tab says "View only" (inside a shared drive, with why); only a tab that has joined
/// AND may edit says "Saving…" or "Saved". `dirty`: something is not in the file on the server yet;
/// `unsaved`: this tab holds changes the server has not confirmed. `problem`: why the server
/// couldn't save the file (until it could): said also while the connection is gone.
pub(crate) fn save_line(
    joined: bool,
    can_edit: bool,
    open: bool,
    dirty: bool,
    unsaved: bool,
    reason: Option<String>,
    problem: Option<&str>,
) -> (SaveState, String) {
    if joined && !can_edit {
        (SaveState::ViewOnly, reason.unwrap_or_else(|| "View only".to_string()))
    } else if let Some(why) = problem.filter(|_| joined && dirty && (open || !unsaved)) {
        (SaveState::Problem, format!("Not saved: {why}"))
    } else if unsaved && (!open || !joined) {
        (SaveState::Offline, "Offline: changes will sync".into())
    } else if (!open || !joined) && !dirty {
        (SaveState::Connecting, "Connecting…".into())
    } else if dirty {
        // Also without a connection: the server had not said that the change is in the file.
        (SaveState::Saving, "Saving…".into())
    } else {
        (SaveState::Saved, "Saved".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moving::Watch;
    use serde_json::Value;

    // Real replies from a test server (GET api/files/<id>/sharing for a sheet in the drive "Team b303s8c",
    // and GET api/drives as the Viewer), copied as they came.
    const VIEWER: &str = r##"{"folder":false,"keep_location":false,"link":"none","link_since":null,"people":[{"colour":"#5F6368","name":"+8fc88d35","role":"owner","username":"+8fc88d35"}],"public":{"on":false},"you":"view"}"##;
    const EDITOR: &str = r##"{"folder":false,"keep_location":false,"link":"none","link_since":null,"people":[{"colour":"#5F6368","name":"+8fc88d35","role":"owner","username":"+8fc88d35"}],"public":{"on":false},"you":"edit"}"##;
    const MANAGER: &str = r##"{"folder":false,"keep_location":false,"link":"none","link_since":null,"people":[{"colour":"#5F6368","name":"+8fc88d35","role":"owner","username":"+8fc88d35"}],"public":{"on":false},"you":"owner"}"##;
    const DRIVES: &str = r##"{"drives":[{"changed":1796954622,"id":"8fc88d35","members":2,"name":"Team b303s8c","role":"viewer"}],"notices":[{"at":1796954622401,"by":"ada","drive":"8fc88d35","kind":"added","name":"Team b303s8c"}]}"##;
    const OWN_FILE: &str = r##"{"folder":false,"keep_location":false,"link":"none","link_since":null,"people":[{"colour":"#5F6368","name":"Ada","role":"owner","username":"ada"}],"public":{"on":false},"you":"owner"}"##;

    fn j(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    /// What the title bar says after the server's Welcome said `can_edit`, for a file whose
    /// sharing reply is `sharing` (the drives list is read after the first reply).
    fn line(sharing: &str, can_edit: bool) -> (SaveState, String) {
        let mut w = Watch::default();
        w.learn(&j(sharing), Some(&j(DRIVES)));
        save_line(true, can_edit, true, false, false, w.reason(), None)
    }

    #[test]
    fn a_drive_viewer_sees_view_only_with_the_reason() {
        assert_eq!(line(VIEWER, false), (SaveState::ViewOnly, "View only: you are a Viewer in Team b303s8c".to_string()));
    }

    /// Card 303: the first read is as an Editor (no reason); after a demotion the next read, wanted
    /// by `access`, names the drive; after a promotion the reason is gone again.
    #[test]
    fn a_demoted_editor_gets_the_reason_and_a_promoted_viewer_loses_it() {
        let mut w = Watch::default();
        w.learn(&j(EDITOR), Some(&j(DRIVES)));
        assert!(!w.access(true), "an Editor needs no re-read");
        assert_eq!(save_line(true, true, true, false, false, w.reason(), None).0, SaveState::Saved);
        assert!(w.access(false), "a demotion asks for a fresh read");
        w.learn(&j(VIEWER), Some(&j(DRIVES)));
        assert_eq!(
            save_line(true, false, true, false, false, w.reason(), None),
            (SaveState::ViewOnly, "View only: you are a Viewer in Team b303s8c".to_string())
        );
        assert!(!w.access(true), "a promotion needs no re-read");
        assert_eq!(w.reason(), None, "and clears the reason");
    }

    #[test]
    fn a_drive_editor_and_manager_edit() {
        assert_eq!(line(EDITOR, true), (SaveState::Saved, "Saved".to_string()));
        assert_eq!(line(MANAGER, true), (SaveState::Saved, "Saved".to_string()));
    }

    #[test]
    fn demoted_mid_session_goes_view_only_and_unsent_edits_say_so() {
        // Editor joined, then a Welcome with can_edit=false (the manager made them a Viewer): the
        // title bar switches, and changes still waiting are not shown as "Saving…".
        assert_eq!(save_line(true, true, true, true, true, None, None), (SaveState::Saving, "Saving…".to_string()));
        assert_eq!(save_line(true, false, true, true, true, None, None), (SaveState::ViewOnly, "View only".to_string()));
    }

    #[test]
    fn not_yet_joined_never_claims_edit_or_saved() {
        assert_eq!(save_line(false, false, true, false, false, None, None).0, SaveState::Connecting);
        assert_eq!(save_line(false, true, false, false, true, None, None).0, SaveState::Offline);
    }

    /// Card 640: the server has the change but has not written the file yet, and the network goes.
    /// It said "Saved" with the time of the save before it.
    #[test]
    fn a_change_not_yet_in_the_file_is_not_called_saved_when_the_network_goes() {
        assert_eq!(save_line(true, true, true, true, false, None, None).0, SaveState::Saving, "online");
        assert_eq!(save_line(true, true, false, true, false, None, None).0, SaveState::Saving, "offline");
        assert_eq!(save_line(true, true, false, true, true, None, None).0, SaveState::Offline, "not sent either");
        assert_eq!(save_line(true, true, false, false, false, None, None).0, SaveState::Connecting, "all in the file");
    }

    #[test]
    fn the_hover_second_line_gives_the_reason() {
        let ctx = egui::Context::default();
        let (state, text) = line(VIEWER, false);
        ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::shell::SAVE_STATUS), crate::shell::SaveStatus::new(state, text)));
        let info = crate::shell::save_info(&ctx, false);
        assert_eq!((info.kind, info.why.as_str()), (starbase_design::saved::Kind::ViewOnly, "You are a Viewer in Team b303s8c"));
    }

    /// Board card: after "Couldn't save", opening or reloading the sheet said "Saved".
    #[test]
    fn a_file_the_server_could_not_save_says_so_until_it_is_saved() {
        let not = (SaveState::Problem, "Not saved: disk full".to_string());
        let line = |open, dirty, unsaved| save_line(true, true, open, dirty, unsaved, None, Some("disk full"));
        assert_eq!(line(true, true, false), not);
        assert_eq!(line(true, true, true), not, "typing on changes nothing about it");
        assert_eq!(line(false, true, false), not, "reconnecting: not shown as Saved");
        assert_eq!(line(false, true, true).0, SaveState::Offline);
        assert_eq!(line(true, false, false).0, SaveState::Saved);
        assert_eq!(save_line(true, false, true, true, false, None, Some("disk full")).0, SaveState::ViewOnly);
    }
}
