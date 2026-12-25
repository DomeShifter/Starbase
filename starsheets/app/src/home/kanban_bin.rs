//! Card 148 step 2g: the pure decisions behind the Kanban Bin (which copy goes where, what a card
//! from before ids may do, the plain-words line, days left). No browser code, so the tests run in
//! the normal native checks (card 165); `kanban.rs` calls these.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use super::kanban_model::{Board, Card, new_uid, unchanged};

/// Review L4 (2f): the words shown when "Delete forever" can't be sent for a card from before ids.
pub(super) const LEGACY_FORGET: &str = "This card was made before cards had their own id, so it can't be deleted forever by hand. It is still in the Bin and goes by itself after 30 days.";

/// Review M2 (2g): what a Bin op the server refused with 409 shows (the card was binned again,
/// restored or deleted since this tab saw it); the Bin is then read again.
pub(super) const BIN_CHANGED: &str = "That card was deleted again since. Nothing has been changed.";

/// Puts a card in the board's Bin (from: its column, or "archive"). The server stamps its own
/// time and the caller when the board is saved.
pub(super) fn to_bin(board: &mut Board, mut card: Card, from: &str) {
    card.binned = None;
    card.deleted_by = None;
    card.deleted_by_id = None;
    card.from = Some(from.to_string());
    board.bin.push(card);
}

/// Archive's Delete: the card goes to the Bin (30 days), never away for good.
pub(super) fn archive_delete(board: &mut Board, index: usize) {
    if index < board.archive.len() {
        let card = board.archive.remove(index);
        to_bin(board, card, "archive");
    }
}

/// A card from before cards had ids can't be named to the server, so it is never sent for
/// "Delete forever": it stays in the Bin and the reason is shown.
pub(super) fn forget_blocked(card: &Card) -> bool {
    card.uid == 0
}

/// Review M2b (2g): a Bin row this tab binned itself has no server time until the board is read
/// again. "Delete forever" must name the exact copy, so such a row is not sent: the board is read
/// first (it brings the server's times), then the user sees the copy that would go.
pub(super) const BIN_READING: &str = "The Bin was just read again so the right copy is deleted. Check the card and choose Delete forever again.";

/// Review M2b (2g): whether "Delete forever" must read the board first (no server time yet).
#[cfg(test)]
pub(super) fn forget_needs_stamp(card: &Card) -> bool {
    card.binned.is_none()
}

/// Review M2b (2g): whether a board has Bin rows still waiting for the server's time.
#[cfg(test)]
pub(super) fn has_unstamped(board: &Board) -> bool {
    board.bin.iter().any(forget_needs_stamp)
}

/// Card 148 step 2h: what "Empty bin" sends, worked out from the Bin as this tab shows it NOW.
#[derive(Debug, PartialEq)]
pub(super) struct EmptyPlan {
    /// One Delete forever per card: its id and the server time of the copy that was shown. Only
    /// these are sent, so a card binned (or binned again) after this tab last read goes untouched:
    /// the server refuses a stale time with a 409.
    pub send: Vec<(u64, String)>,
    /// Cards from before ids: never sent, they stay and go by themselves after 30 days.
    pub legacy: usize,
    /// A row binned in this tab has no server time yet: nothing is sent, the board is read first.
    pub needs_read: bool,
}

pub(super) fn empty_plan(board: &Board) -> EmptyPlan {
    plan_of(board.bin.iter())
}

/// Review H1 (2h): what "Delete forever" on one Bin row sends, worked out when it is CLICKED (the
/// card's id and the time shown), never by row position at Yes: a poll can reorder the Bin while
/// the dialog is open.
pub(super) fn forget_plan(board: &Board, index: usize) -> Option<EmptyPlan> {
    board.bin.get(index).map(|card| plan_of(std::iter::once(card)))
}

fn plan_of<'a>(cards: impl Iterator<Item = &'a Card>) -> EmptyPlan {
    let mut plan = EmptyPlan { send: Vec::new(), legacy: 0, needs_read: false };
    for card in cards {
        match (forget_blocked(card), &card.binned) {
            (true, _) => plan.legacy += 1,
            (false, Some(at)) => plan.send.push((card.uid, at.clone())),
            (false, None) => plan.needs_read = true,
        }
    }
    if plan.needs_read {
        plan.send.clear();
    }
    plan
}

/// Review M1/M2 (2h): why a run of Delete forever stopped before its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum BinStop {
    /// The server answered 409: the Bin changed since this tab read it.
    Changed,
    /// No answer in time.
    NoAnswer,
    /// Any other error.
    Failed,
}

/// Review H1/M1/M2 (2h): one confirmed Delete forever or Empty bin, sent one card at a time. Built
/// from the plan fixed when the dialog OPENED; a new run replaces the old one, so leftovers of a
/// stopped Empty bin are never sent by a later single Delete forever.
#[derive(Debug, Default, PartialEq)]
pub(super) struct BinRun {
    /// Cards still to send: id and the server time shown when the dialog opened.
    pub queue: Vec<(u64, String)>,
    /// Cards the server deleted for good (200) in this run.
    pub done: usize,
    /// Cards the user confirmed.
    pub total: usize,
}

impl BinRun {
    /// Starts a run at Yes: only the confirmed cards still in the Bin with the same time are
    /// queued (a card restored or binned again since is skipped). Returns the first to send.
    pub(super) fn start(board: &Board, plan: &EmptyPlan) -> (Self, Option<(u64, String)>) {
        let shown = |(uid, at): &&(u64, String)| board.bin.iter().any(|c| c.uid == *uid && c.binned.as_deref() == Some(at.as_str()));
        let mut run = BinRun { queue: plan.send.iter().filter(shown).cloned().collect(), done: 0, total: plan.send.len() };
        let first = run.take_next();
        (run, first)
    }

    fn take_next(&mut self) -> Option<(u64, String)> {
        if self.queue.is_empty() { None } else { Some(self.queue.remove(0)) }
    }

    /// Whether a run is going (something was sent and not every answer is in).
    pub(super) fn active(&self) -> bool {
        self.total > 0
    }

    /// The server deleted one card (200): returns the next to send, or None when the run is over.
    pub(super) fn deleted(&mut self) -> Option<(u64, String)> {
        self.done += 1;
        let next = self.take_next();
        if next.is_none() {
            *self = BinRun::default();
        }
        next
    }

    /// The run stopped early: nothing more is sent. Returns the plain words to show (None when no
    /// run was going).
    pub(super) fn stop(&mut self, why: BinStop) -> Option<String> {
        let run = std::mem::take(self);
        run.active().then(|| stopped_words(run.done, run.total, why))
    }
}

/// Review M1/M2 (2h): what a stopped run says. Never "nothing has been changed" once something was
/// deleted.
pub(super) fn stopped_words(done: usize, total: usize, why: BinStop) -> String {
    match why {
        BinStop::Changed if done == 0 => "The bin changed since it was shown, so nothing was deleted. Check it and try again.".into(),
        BinStop::Changed => format!("Deleted {done} of {total}. The bin changed, so the rest were left: check them and try again."),
        BinStop::NoAnswer => {
            format!("The server stopped answering after {done} of {total} were deleted, so the rest were left: check the bin and try again.")
        }
        BinStop::Failed => format!("Something went wrong after {done} of {total} were deleted, so the rest were left: check the bin and try again."),
    }
}

/// Review round 3 (2g): ids the server deleted for good (its `gone` list, `u<id>` entries).
pub(super) fn gone_ids(gone: &serde_json::Value) -> Vec<u64> {
    gone.as_array().into_iter().flatten().filter_map(|g| g.as_str()?.strip_prefix('u')?.parse().ok()).collect()
}

/// Review round 3 (2g): takes the server's stamps from a save's answer (`stamps`: the stored Bin
/// rows' id, time and who, plus `gone`), so no read back is needed. Each row without a time gets
/// the stamp of the stored copy it matches (id, or number + title for a card from before ids)
/// that no other row here holds yet; a row the server deleted for good leaves the Bin. Applied to
/// the saved board and to the board on screen; rows binned after the save was sent keep no time
/// until the next save.
pub(super) fn apply_stamps(board: &mut Board, stamps: &serde_json::Value) {
    let gone = gone_ids(&stamps["gone"]);
    board.bin.retain(|c| c.uid == 0 || c.binned.is_some() || !gone.contains(&c.uid));
    let rows: Vec<&serde_json::Value> = stamps["bin"].as_array().into_iter().flatten().collect();
    for i in 0..board.bin.len() {
        if board.bin[i].binned.is_some() {
            continue;
        }
        let card = &board.bin[i];
        let held = |t: &str| board.bin.iter().any(|b| b.uid == card.uid && b.binned.as_deref() == Some(t));
        let hit = rows.iter().find(|r| {
            let same = r["uid"].as_u64() == Some(card.uid)
                && (card.uid != 0 || (r["number"].as_u64() == card.number && r["title"].as_str() == Some(card.title.as_str())));
            same && r["binned"].as_str().is_some_and(|t| !held(t))
        });
        if let Some(r) = hit {
            let (t, who) = (r["binned"].as_str().map(str::to_string), r["deleted_by"].as_str().map(str::to_string));
            board.bin[i].binned = t;
            board.bin[i].deleted_by = who.or(board.bin[i].deleted_by.take());
        }
    }
}

/// Review round 3 (2g): what a save's answer does to the boards. `saved` is what was sent, `shown`
/// the board on screen. Returns whether anything is left to save: true only if the board changed
/// while the save was out (compared before the stamps go on, which are the server's, not edits).
pub(super) fn after_save(saved: &mut Board, shown: Option<&mut Board>, stamps: &serde_json::Value) -> bool {
    let same = serde_json::to_vec(&*saved).ok() == shown.as_deref().and_then(|b| serde_json::to_vec(b).ok());
    apply_stamps(saved, stamps);
    if let Some(board) = shown {
        apply_stamps(board, stamps);
    }
    !same
}

/// Review M1 (2g): whether a live card (in a column or the archive) already has this Bin card's id
/// (an edit a merge kept while the Bin kept the older copy).
pub(super) fn live_twin(board: &Board, index: usize) -> bool {
    board.bin.get(index).is_some_and(|b| b.uid != 0 && board.columns.iter().flat_map(|c| &c.cards).chain(&board.archive).any(|c| c.uid == b.uid))
}

/// Takes a card out of the Bin and puts it back where it came from: its column (by its id, else by name), the
/// archive, or the first column when that column is gone.
/// Review M1 (2g), as the server's `restore_card`: when a live card already has this id, the same
/// card is just dropped from the Bin (the live one stays); a different one comes back as its own
/// card with a new id (and a new number), never two live cards with one id.
pub(super) fn restore_from_bin(board: &mut Board, index: usize) {
    if index >= board.bin.len() {
        return;
    }
    let twin = live_twin(board, index);
    let mut card = board.bin.remove(index);
    if twin {
        let live = board.columns.iter().flat_map(|c| &c.cards).chain(&board.archive).find(|c| c.uid == card.uid);
        if live.is_some_and(|l| unchanged(l, &card)) {
            return;
        }
        card.uid = new_uid();
        if card.number.is_some() {
            board.last_number = board.last_number.saturating_add(1);
            card.number = Some(board.last_number);
        }
    }
    let from = card.from.take().unwrap_or_default();
    let column = card.from_column.take().and_then(|id| board.column(id)).or_else(|| board.columns.iter().position(|c| c.name == from));
    card.binned = None;
    card.deleted_by = None;
    card.deleted_by_id = None;
    if from == "archive" {
        board.archive.push(card);
    } else if let Some(column) = column.and_then(|i| board.columns.get_mut(i)) {
        column.cards.push(card);
    } else if let Some(first) = board.columns.first_mut() {
        first.cards.push(card);
    } else {
        board.archive.push(card);
    }
}

/// Days a Bin card has left of its 30 (a card binned in this tab and not yet stamped: 30).
pub(super) fn bin_days_left(card: &Card, today: i64) -> i64 {
    starbase_design::days::bin_days_left(card.binned.as_deref(), today)
}

/// The plain-words line under a Bin card: who deleted it and the days left.
pub(super) fn bin_info(card: &Card, days: i64) -> String {
    let left = starbase_design::days::days_left_words(days);
    let by = card.deleted_by.as_deref().map(|w| format!("Deleted by {w} \u{b7} ")).unwrap_or_default();
    format!("{by}{left}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(uid: u64, title: &str) -> Card {
        Card { uid, title: title.into(), ..Card::default() }
    }

    /// Done when: Archive's "Delete" puts the card in the Bin (from "archive"), not away for good.
    #[test]
    fn archive_delete_sends_the_card_to_the_bin() {
        let mut board = Board::default();
        board.archive.push(card(7, "Old idea"));
        archive_delete(&mut board, 0);
        assert!(board.archive.is_empty());
        assert_eq!(board.bin.iter().map(|c| (c.title.as_str(), c.from.as_deref())).collect::<Vec<_>>(), [("Old idea", Some("archive"))]);
    }

    /// Done when (2h): Empty bin names each card's own server time; a stale row is never sent.
    #[test]
    fn empty_bin_sends_each_card_with_the_time_it_was_shown() {
        let mut b = Board::default();
        let mut one = card(5, "One");
        one.binned = Some("2026-12-01T10:00:00Z".into());
        let mut two = card(6, "Two");
        two.binned = Some("2026-12-02T10:00:00Z".into());
        b.bin = vec![one, two, card(0, "Legacy")];
        let plan = empty_plan(&b);
        assert_eq!(plan.send, vec![(5, "2026-12-01T10:00:00Z".to_string()), (6, "2026-12-02T10:00:00Z".to_string())]);
        assert_eq!((plan.legacy, plan.needs_read), (1, false));
        b.bin.push(card(7, "Binned here, no server time yet"));
        let plan = empty_plan(&b);
        assert!(plan.needs_read && plan.send.is_empty(), "a row with no server time sends nothing at all");
    }

    fn stamped(uid: u64, title: &str, at: &str) -> Card {
        Card { binned: Some(at.into()), ..card(uid, title) }
    }

    /// Review H1 (2h): Bin [A,B,C], Delete forever clicked on B, a poll loads [B,C] (someone restored
    /// A) before Yes: exactly B is sent, never the card now at B's old row.
    #[test]
    fn h1_delete_forever_sends_the_clicked_card_after_a_poll_moves_the_rows() {
        let (a, b, c) = (stamped(1, "A", "2026-12-01T10:00:00Z"), stamped(2, "B", "2026-12-02T10:00:00Z"), stamped(3, "C", "2026-12-03T10:00:00Z"));
        let mut board = Board::default();
        board.bin = vec![a, b.clone(), c.clone()];
        let plan = forget_plan(&board, 1).expect("row 1 is in the Bin");
        board.bin = vec![b, c];
        let (run, first) = BinRun::start(&board, &plan);
        assert_eq!(first, Some((2, "2026-12-02T10:00:00Z".to_string())), "H1: the card clicked (B) must be the one sent");
        assert!(run.queue.is_empty());
    }

    /// Review H1 (2h): a clicked card restored (or binned again) before Yes is skipped, not swapped.
    #[test]
    fn delete_forever_of_a_card_gone_from_the_bin_sends_nothing() {
        let mut board = Board::default();
        board.bin = vec![stamped(2, "B", "2026-12-02T10:00:00Z")];
        let plan = forget_plan(&board, 0).unwrap();
        board.bin = vec![stamped(2, "B", "2026-12-09T10:00:00Z")];
        let (mut run, first) = BinRun::start(&board, &plan);
        assert_eq!(first, None);
        assert_eq!(
            run.stop(BinStop::Changed).as_deref(),
            Some("The bin changed since it was shown, so nothing was deleted. Check it and try again.")
        );
    }

    /// Review low (2h): Empty bin's list is fixed when the dialog OPENS: a card a poll merged in
    /// while it was open is never sent.
    #[test]
    fn empty_bin_list_is_fixed_when_the_dialog_opens() {
        let mut board = Board::default();
        board.bin = vec![stamped(1, "A", "2026-12-01T10:00:00Z"), stamped(2, "B", "2026-12-02T10:00:00Z")];
        let plan = empty_plan(&board);
        board.bin.push(stamped(9, "Binned while the dialog was open", "2026-12-09T10:00:00Z"));
        let (mut run, first) = BinRun::start(&board, &plan);
        let mut sent = vec![first.unwrap()];
        while let Some(next) = run.deleted() {
            sent.push(next);
        }
        assert_eq!(sent.iter().map(|s| s.0).collect::<Vec<_>>(), [1, 2], "only the cards shown when Empty bin opened");
        assert_eq!(run, BinRun::default(), "the run ends after the last card");
    }

    /// Review M1 (2h): a 409 after some cards were deleted says what really happened.
    #[test]
    fn a_409_part_way_through_says_how_many_were_deleted() {
        let mut board = Board::default();
        board.bin = (1..=5).map(|i| stamped(i, "x", "2026-12-01T10:00:00Z")).collect();
        let (mut run, _first) = BinRun::start(&board, &empty_plan(&board));
        for _ in 0..3 {
            run.deleted();
        }
        let note = run.stop(BinStop::Changed).unwrap();
        assert_eq!(note, "Deleted 3 of 5. The bin changed, so the rest were left: check them and try again.");
        assert!(!note.contains("Nothing has been changed"));
        assert!(run.queue.is_empty());
    }

    /// Review M2 (2h): a timeout mid-Empty clears the queue and says so; a later single Delete
    /// forever sends only its own card.
    #[test]
    fn a_timeout_mid_empty_clears_the_queue() {
        let mut board = Board::default();
        board.bin = (1..=4).map(|i| stamped(i, "x", "2026-12-01T10:00:00Z")).collect();
        let (mut run, _first) = BinRun::start(&board, &empty_plan(&board));
        run.deleted();
        let note = run.stop(BinStop::NoAnswer).expect("a stopped run says what happened");
        assert!(note.contains("1 of 4"), "{note}");
        assert!(run.queue.is_empty() && !run.active(), "nothing is left to send");
        assert_eq!(run.stop(BinStop::NoAnswer), None, "no run, no note");
        let (mut single, first) = BinRun::start(&board, &forget_plan(&board, 3).unwrap());
        assert_eq!(first.map(|f| f.0), Some(4));
        assert_eq!(single.deleted(), None, "a later Delete forever never sends leftovers");
    }

    /// Done when (2h): the shared days-left words say the same in every app.
    #[test]
    fn days_left_wording_is_shared() {
        assert_eq!(starbase_design::days::days_left_words(1), "1 day left");
        assert_eq!(starbase_design::days::days_left_words(12), "12 days left");
        assert_eq!(starbase_design::days::bin_days_left(None, 1000), 30);
    }

    /// Done when (review L4): Delete forever on a card from before ids is never sent; it has a
    /// plain-words reason.
    #[test]
    fn a_card_without_an_id_is_never_sent_for_delete_forever() {
        assert!(forget_blocked(&card(0, "Legacy")));
        assert!(!forget_blocked(&card(5, "Normal")));
        assert!(LEGACY_FORGET.contains("30 days"));
    }

    /// Done when (review M2b): a Bin row this tab binned (no server time yet) is never sent for
    /// Delete forever; once the board brings the server's time it is.
    #[test]
    fn delete_forever_without_a_server_time_reads_the_board_first() {
        let mut b = Board::default();
        to_bin(&mut b, card(5, "X"), "To do");
        assert!(forget_needs_stamp(&b.bin[0]), "a row binned here has no server time yet");
        assert!(has_unstamped(&b));
        b.bin[0].binned = Some("2026-12-10T05:00:00Z".into());
        assert!(!forget_needs_stamp(&b.bin[0]) && !has_unstamped(&b));
    }

    /// Done when (review round 3, sequence b): a Bin row without a time takes the server's stamp
    /// from the save's answer (no read back); a twin copy of the same id gets the other stamp.
    #[test]
    fn a_save_answer_stamps_the_bin_rows_without_a_read_back() {
        let mut b = Board::default();
        b.bin.push(Card { binned: Some("2026-12-01T00:00:00Z".into()), ..card(5, "e") });
        to_bin(&mut b, card(5, "e v2"), "To do");
        to_bin(&mut b, Card { number: Some(3), ..card(0, "legacy") }, "To do");
        let stamps = serde_json::json!({"bin": [
            {"uid": 5, "binned": "2026-12-01T00:00:00Z", "deleted_by": "ann"},
            {"uid": 5, "binned": "2026-12-10T06:00:00Z", "deleted_by": "ben"},
            {"uid": 0, "binned": "2026-12-10T06:00:00Z", "number": 3, "title": "legacy"}], "gone": []});
        apply_stamps(&mut b, &stamps);
        let got: Vec<_> = b.bin.iter().map(|c| c.binned.as_deref()).collect();
        assert_eq!(
            got,
            [Some("2026-12-01T00:00:00Z"), Some("2026-12-10T06:00:00Z"), Some("2026-12-10T06:00:00Z")],
            "every sent Bin row takes its stored stamp from the save answer"
        );
        assert!(!has_unstamped(&b));
    }

    /// Done when (review round 3, sequence a): a row the server deleted for good leaves the Bin.
    /// Review round 3 (2g), sequence (a): stale tab A still shows X live; the owner deleted X
    /// forever elsewhere. A deletes X, its save gets a 409, it merges the newer board (X in
    /// `gone`) and saves once. That save's answer ends it: nothing left to save, X not in A's Bin.
    #[test]
    fn a_stale_delete_of_a_card_deleted_forever_ends_after_one_save() {
        use super::super::kanban_model::Column;
        let col = |cards| Column { name: "To do".into(), cards, ..Column::default() };
        let mut stale = Board::default();
        stale.columns = vec![col(vec![card(1, "a"), card(9, "X")])];
        let mut mine = stale.clone();
        let x = mine.columns[0].cards.remove(1);
        to_bin(&mut mine, x, "To do");
        let mut theirs = stale.clone();
        theirs.columns[0].cards.truncate(1);
        theirs.extra.insert("gone".into(), serde_json::json!(["u9"]));
        let merged = crate::home::kanban_model::merge::merge(&stale, &mine, &theirs).board;
        assert!(merged.bin.iter().all(|c| c.uid != 9), "the merge must not put X back in A's Bin");
        // The one save: what was sent, and the server's answer.
        let mut saved = merged.clone();
        let mut shown = merged;
        let left = after_save(&mut saved, Some(&mut shown), &serde_json::json!({"bin": [], "gone": ["u9"]}));
        assert!(!left, "nothing is left to save after the answer: one save only");
        assert!(shown.bin.iter().all(|c| c.uid != 9) && saved.bin.iter().all(|c| c.uid != 9), "X is not in A's Bin");
    }

    #[test]
    fn a_save_answer_drops_a_row_deleted_for_good() {
        let mut b = Board::default();
        to_bin(&mut b, card(9, "X"), "To do");
        apply_stamps(&mut b, &serde_json::json!({"bin": [], "gone": ["u9", "c00ff"]}));
        assert!(b.bin.is_empty(), "a card deleted forever elsewhere must leave this tab's Bin");
    }

    /// A card whose column is gone comes back in the first column; one from the archive goes back
    /// there; an unstamped card shows 30 days.
    #[test]
    fn restore_falls_back_to_the_first_column() {
        let mut board = Board::default();
        to_bin(&mut board, card(1, "a"), "Gone column");
        to_bin(&mut board, card(2, "b"), "archive");
        assert_eq!(bin_days_left(&board.bin[0], 1000), 30);
        restore_from_bin(&mut board, 1);
        restore_from_bin(&mut board, 0);
        assert_eq!(board.columns[0].cards[0].title, "a");
        assert_eq!(board.archive[0].title, "b");
        assert!(board.bin.is_empty());
    }

    /// Review M1 (2g), the reviewer's sequence: tab A deletes X; stale tab B edits it, gets a 409
    /// and merges (X "e v2" live, the Bin still has X "e"); Restore. One live X, holding the edit.
    #[test]
    fn restoring_next_to_a_live_edit_never_makes_two_live_cards_with_one_id() {
        let mut board = Board { numbering: true, last_number: 5, ..Board::default() };
        board.columns[0].cards.push(Card { number: Some(5), ..card(9, "e v2") });
        board.bin.push(Card { number: Some(5), binned: Some("2026-12-09T12:00:00Z".into()), from: Some("To do".into()), ..card(9, "e") });
        assert!(live_twin(&board, 0));
        restore_from_bin(&mut board, 0);
        let live: Vec<&Card> = board.columns.iter().flat_map(|c| &c.cards).chain(&board.archive).collect();
        let x: Vec<&str> = live.iter().filter(|c| c.uid == 9).map(|c| c.title.as_str()).collect();
        assert_eq!(x, ["e v2"], "one live X holding the newest edit");
        let mut ids: Vec<u64> = live.iter().map(|c| c.uid).collect();
        ids.dedup();
        assert_eq!(ids.len(), live.len(), "no two live cards share an id");
        assert!(live.iter().any(|c| c.title == "e" && c.number == Some(6)), "the older text comes back as its own card");
        assert!(board.bin.is_empty());
        // The same card as the live one: only the Bin copy goes.
        board.bin.push(card(9, "e v2"));
        board.columns[0].cards[0].number = None;
        restore_from_bin(&mut board, 0);
        assert_eq!(board.columns.iter().flat_map(|c| &c.cards).filter(|c| c.uid == 9).count(), 1);
    }

    #[test]
    fn the_info_line_says_who_and_how_many_days() {
        let c = Card { deleted_by: Some("ben".into()), ..card(3, "x") };
        assert_eq!(bin_info(&c, 12), "Deleted by ben \u{b7} 12 days left");
        assert_eq!(bin_info(&card(4, "y"), 1), "1 day left");
    }
}
