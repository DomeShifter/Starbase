//! The title bar's save line for a live file (card 303 8c): which words and which state the tab
//! shows. Apart from `live.rs` (browser only) so the tests can run it.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::sync::Arc;

use gridcraft_engine::model::Workbook;
use starbase_design::saved::Facts;
use starbase_design::to_bin::Saves;

use crate::shell::SaveState;

/// Whether the open file is a text file with more in it than a sheet can hold (card 668). Only its first part is here,
/// so it is there to read only, with live editing or without. `name` is the file's on the server: a text file dropped
/// into an empty tab has none yet and gets one as an .xlsx, which holds all that is shown.
pub(crate) fn cut_on_opening(session: &gridcraft_engine::Session, name: Option<&str>) -> bool {
    name.is_some_and(starbase_templates::kinds::holds_one_sheet) && session.active().is_some_and(|d| d.wb.csv_cut)
}

/// The file came back from the Bin. Who may only view, or has it open while the one on the server can't be opened (card
/// 682), changes nothing here, so nothing of theirs is saved again.
pub(crate) fn back_again(can_edit: bool) -> &'static str {
    if can_edit { "This spreadsheet is back, so your changes are being saved again." } else { "This spreadsheet is back." }
}

/// Whether the server has live editing at all, while this tab has never got in. A refused connection doesn't say why, so
/// after each one the server is asked something every Starbase answers. Only one that answers and still lets nobody in,
/// [`JOINS`] times in a row, has none; one that is starting or busy is tried again (card 518).
#[derive(Default)]
pub(crate) struct FirstJoin {
    /// A connection failed and the server has not been asked since; and: asked, no answer yet.
    due: bool,
    asking: bool,
    answered: u32,
}

const JOINS: u32 = 3;

impl FirstJoin {
    pub(crate) fn failed(&mut self) {
        self.due = true;
    }

    /// Whether to ask the server now (once for each failure, one question at a time).
    pub(crate) fn ask(&mut self) -> bool {
        let now = self.due && !self.asking;
        if now {
            (self.due, self.asking) = (false, true);
        }
        now
    }

    /// A question is out: no new connection before its answer, which may be the one that says there is no live editing.
    pub(crate) fn asking(&self) -> bool {
        self.asking
    }

    /// `answered`: the server itself did, not a proxy before it.
    pub(crate) fn heard(&mut self, answered: bool) {
        self.asking = false;
        self.answered = if answered { self.answered + 1 } else { 0 };
    }

    pub(crate) fn none_here(&self) -> bool {
        self.answered >= JOINS
    }
}

/// The workbook this tab last sent as the whole of an open file, and what the answer to that very request was. A tab that
/// has not joined live editing yet must know which version has what in it (card 518).
#[derive(Default)]
pub(crate) struct WholeSave {
    /// With its document.
    sent: Option<(u64, Arc<Workbook>)>,
    out: bool,
    version: Option<String>,
}

impl WholeSave {
    pub(crate) fn send(&mut self, doc: u64, sent: Arc<Workbook>) {
        *self = WholeSave { sent: Some((doc, sent)), out: true, version: None };
    }

    /// The answer to the save of `sent`: the version it made, or none (it failed, or the answer was lost: the file may have
    /// it or not, and only the file itself can tell).
    pub(crate) fn heard(&mut self, sent: &Arc<Workbook>, version: Option<String>) {
        if self.sent.as_ref().is_some_and(|(_, wb)| Arc::ptr_eq(wb, sent)) {
            (self.out, self.version) = (false, version);
        }
    }

    /// Its answer is still to come.
    pub(crate) fn out(&self) -> bool {
        self.out
    }

    /// What was sent for `doc`, whatever came of it.
    pub(crate) fn sent(&self, doc: u64) -> Option<&Arc<Workbook>> {
        self.sent.as_ref().filter(|(d, _)| *d == doc).map(|(_, wb)| wb)
    }

    /// What is in `version` of the file of `doc`, when that save made it.
    pub(crate) fn made(&self, doc: u64, version: &str) -> Option<&Arc<Workbook>> {
        self.sent(doc).filter(|_| self.version.as_deref() == Some(version))
    }
}

/// What the title row says of a file this tab saves by itself: one that was `cut` on opening is never saved, so it is to
/// view only, not "Saved". An error, or a file still being opened, is said as it is.
pub(crate) fn own_line(cut: bool, status: Option<crate::shell::SaveStatus>) -> Option<crate::shell::SaveStatus> {
    match &status {
        Some(s) if !matches!(s.state, SaveState::Saved | SaveState::Saving) => status,
        _ if cut => Some(crate::shell::SaveStatus::new(SaveState::ViewOnly, "View only")),
        _ => status,
    }
}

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

/// How far what was typed is, for Move to bin (card 679). Saved means that the server wrote it in the file: a file in
/// the bin isn't written any more. `waiting`: edits not handed to live editing yet, or a rename on its way.
pub(crate) fn saves(state: Option<SaveState>, waiting: bool) -> Saves {
    match state {
        Some(SaveState::SignedOut) => Saves::SignedOut,
        Some(SaveState::Offline | SaveState::Connecting) => Saves::Offline,
        Some(SaveState::Problem | SaveState::Gone) => Saves::Failed,
        Some(SaveState::Saving | SaveState::Opening) => Saves::Coming,
        _ if waiting => Saves::Coming,
        Some(SaveState::Saved | SaveState::ViewOnly) | None => Saves::Done,
    }
}

/// Where the server last said the file is: beside what is saved, it decides what the title row says.
#[derive(Default)]
pub(crate) struct Place {
    facts: Facts,
    /// The server said this person may not open the file (any more): the page stopped connecting.
    refused: bool,
}

impl Place {
    /// The server says whether the file is in the Bin (`Moved`). Whether it just came back.
    pub fn told(&mut self, binned: bool) -> bool {
        let was = self.facts.gone;
        self.facts.asked(!binned, false);
        was && !binned
    }

    /// The server let the page in again (`Welcome`).
    pub fn joined(&mut self, binned: bool) {
        self.told(binned);
    }

    /// No access (any more); `could_change`: this page could change the file until now.
    pub fn refuse(&mut self, could_change: bool) {
        self.refused = true;
        self.facts.asked(false, could_change);
    }

    pub fn refused(&self) -> bool {
        self.refused
    }

    /// A refused page asked after its file.
    pub fn asked(&mut self, there: bool) {
        self.facts.asked(there, false);
    }

    /// The state and words for the title row; `line`: what [`save_line`] says of the saving.
    pub fn line(&self, line: (SaveState, String)) -> (SaveState, String) {
        match line.0 {
            _ if self.refused && self.facts.gone => (SaveState::Gone, "No access".into()),
            // Back, or shared again: this page stays closed until it is loaded again.
            _ if self.refused => (SaveState::ViewOnly, self.facts.back().map_or("View only".into(), |why| format!("View only: {why}"))),
            SaveState::Saving | SaveState::Saved | SaveState::Problem if self.facts.gone => (SaveState::Gone, line.1),
            _ => line,
        }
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
    fn move_to_bin_waits_until_the_file_has_it() {
        let of = |dirty, unsaved, open, problem| saves(Some(save_line(true, true, open, dirty, unsaved, None, problem).0), false);
        assert_eq!(of(false, false, true, None), Saves::Done);
        assert_eq!(of(true, true, true, None), Saves::Coming, "still in this tab");
        assert_eq!(of(true, false, true, None), Saves::Coming, "the server has it, the file not yet");
        assert_eq!(of(true, true, false, None), Saves::Offline);
        assert_eq!(of(false, false, false, None), Saves::Offline, "nothing typed, but the bin can't be reached either");
        assert_eq!(of(true, false, true, Some("the disk is full")), Saves::Failed);
        assert_eq!(saves(Some(SaveState::Saved), true), Saves::Coming, "typed a moment ago");
        assert_eq!(saves(None, true), Saves::Coming);
        assert_eq!(saves(Some(SaveState::SignedOut), true), Saves::SignedOut);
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

    /// Card 668: without live editing a cut file said "Saved just now", though nothing is ever sent.
    #[test]
    fn a_cut_file_is_view_only_also_without_live_editing() {
        let line = |cut, error, unsaved| own_line(cut, crate::shell::file_status(false, error, unsaved, true)).map(|s| s.state);
        assert_eq!((line(true, None, false), line(true, None, true)), (Some(SaveState::ViewOnly), Some(SaveState::ViewOnly)));
        assert_eq!(line(true, Some("File not found"), false), Some(SaveState::Problem));
        assert_eq!((line(false, None, false), line(false, None, true)), (Some(SaveState::Saved), Some(SaveState::Saving)));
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

    fn saved() -> (SaveState, String) {
        save_line(true, true, true, false, false, None, None)
    }

    /// Card 640: the line dropped while the file was in the Bin, and it was restored meanwhile: no `Moved`
    /// comes, only the next Welcome. The page went on saying "Can't save".
    #[test]
    fn joining_again_settles_whether_the_file_is_in_the_bin() {
        let mut p = Place::default();
        assert_eq!(p.line(saved()).0, SaveState::Saved);
        assert!(!p.told(true));
        assert_eq!(p.line(saved()).0, SaveState::Gone);
        p.joined(false);
        assert_eq!(p.line(saved()), saved(), "restored while the line was down");
        p.joined(true);
        assert_eq!(p.line(saved()).0, SaveState::Gone, "binned while the line was down");
        assert!(p.told(false), "back, and said once");
        assert!(!p.told(false));
        assert_eq!(p.line(saved()).0, SaveState::Saved);
    }

    /// Card 640: a page whose access went (its file was binned) still said that it was gone after that.
    #[test]
    fn a_refused_page_says_when_its_file_is_back() {
        let hover = |p: &Place| {
            let ctx = egui::Context::default();
            let (state, text) = p.line(saved());
            ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::shell::SAVE_STATUS), crate::shell::SaveStatus::new(state, text)));
            starbase_design::saved::hover(&crate::shell::save_info(&ctx, false), 0, 0).join(" ")
        };
        let mut p = Place::default();
        p.told(true);
        p.refuse(true);
        assert!(p.refused() && hover(&p).contains("can't be found where it was"), "{}", hover(&p));
        p.asked(false);
        assert_eq!(p.line(saved()).0, SaveState::Gone, "still gone");
        p.asked(true);
        assert_eq!(p.line(saved()).0, SaveState::ViewOnly);
        assert!(hover(&p).starts_with("This file is back. Load this page again"), "{}", hover(&p));
        assert!(p.refused(), "it still sends nothing");
        // Somebody who could only read it is not told to load it to change it.
        let mut p = Place::default();
        p.refuse(false);
        p.asked(true);
        assert!(hover(&p).starts_with("You can read this file but not change it"), "{}", hover(&p));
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
    fn a_file_that_is_back_speaks_of_saving_only_to_who_can_change_it() {
        assert_eq!(super::back_again(true), "This spreadsheet is back, so your changes are being saved again.");
        assert_eq!(super::back_again(false), "This spreadsheet is back.");
    }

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

    /// Plays failed first connections: after each one `answered` is what `api/info` gave.
    fn gives_up(answered: &[bool]) -> bool {
        let mut first = FirstJoin::default();
        for a in answered {
            assert!(!first.ask(), "nothing to ask before a connection failed");
            first.failed();
            assert!(first.ask() && !first.ask(), "asked once for each failure");
            first.heard(*a);
        }
        first.none_here()
    }

    #[test]
    fn live_stays_wanted_while_the_server_is_busy() {
        assert!(!gives_up(&[false; 50]), "however long it takes");
        assert!(!gives_up(&[false, false, false, true]), "it is back: the next connection may get in");
        assert!(!gives_up(&[true, true, false, true, true]), "a restart in between");
        assert!(!gives_up(&[true, true]));
    }

    #[test]
    fn a_server_without_live_editing_is_found_out_after_three_tries() {
        assert!(gives_up(&[true; 3]));
        assert!(gives_up(&[false, false, true, true, true]));
    }

    /// Card 518: a later version, or one that another request brought, is not what this save made.
    #[test]
    fn a_whole_save_counts_only_with_its_own_answer() {
        let (one, two) = (Arc::new(Workbook::new()), Arc::new(Workbook::new()));
        let mut whole = WholeSave::default();
        whole.send(7, one.clone());
        assert!(whole.out() && whole.made(7, "v1").is_none(), "no answer yet");
        whole.heard(&two, Some("v1".into()));
        assert!(whole.out() && whole.made(7, "v1").is_none(), "the answer of another save");
        whole.heard(&one, Some("v2".into()));
        assert!(!whole.out() && whole.made(7, "v2").is_some_and(|wb| Arc::ptr_eq(wb, &one)));
        assert!(whole.made(7, "v3").is_none() && whole.made(8, "v2").is_none());
        // The next one fails: neither its own version nor the one before counts, but what was sent is still known.
        whole.send(7, two.clone());
        whole.heard(&two, None);
        assert!(!whole.out() && whole.made(7, "v2").is_none());
        assert!(whole.sent(7).is_some_and(|wb| Arc::ptr_eq(wb, &two)) && whole.sent(8).is_none());
    }

    #[test]
    fn a_connection_that_fails_during_the_question_is_asked_about_afterwards() {
        let mut first = FirstJoin::default();
        first.failed();
        assert!(first.ask());
        first.failed();
        assert!(!first.ask() && first.asking(), "one question at a time");
        first.heard(true);
        assert!(!first.asking());
        assert!(first.ask());
    }
}
