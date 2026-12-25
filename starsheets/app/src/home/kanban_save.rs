//! Card 94: the rules of the Kanban card window's autosave, as plain state and functions, so
//! they compile and are tested natively (the Kanban page itself is browser-only, card 165).
//! `kanban.rs` keeps the screen and the requests and calls these.
// Only the browser build has the Kanban page that calls these; the desktop build tests them.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::hash::{DefaultHasher, Hash, Hasher};
use std::{cell::RefCell, collections::VecDeque, rc::Rc};

use starbase_design::ui::SaveNote;
use starsheets_sync::boardfields::STAMPS;

use super::kanban_model::{self, Board, Card, is_blank, unchanged};

/// Card 331 B12: where finished requests leave their answers for the screen. A queue, so a
/// later answer never overwrites one nobody has read yet (a save's answer was lost that way).
pub(super) struct Inbox<T>(Rc<RefCell<VecDeque<T>>>);

impl<T> Clone for Inbox<T> {
    fn clone(&self) -> Self {
        Inbox(self.0.clone())
    }
}

impl<T> Default for Inbox<T> {
    fn default() -> Self {
        Inbox(Rc::default())
    }
}

impl<T> Inbox<T> {
    pub(super) fn push(&self, answer: T) {
        self.0.borrow_mut().push_back(answer);
    }

    /// Every answer waiting, oldest first.
    pub(super) fn take_all(&self) -> Vec<T> {
        self.0.borrow_mut().drain(..).collect()
    }
}

/// Why a request did not go through, so the screen can say the right thing. Built on the shared
/// `starbase_design::save::classify` (the same answers as Docs, Slides and Notes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    /// No answer at all (offline, timed out, or a proxy's 502-504 while the server restarts):
    /// the change is kept and sent again by itself.
    Offline,
    /// The sign-in has ended (401).
    SignedOut,
    /// Not allowed (403): trying again can't help.
    NotAllowed,
    /// Somebody else signed in on this browser (card 424): kept, and sent only by Retry.
    OtherPerson,
    /// The server answered with an error (500, 413...).
    Server,
}

impl Failure {
    /// Sorts an HTTP status (`Ok`) or a network error (`Err`) with the shared rules. `reason` is
    /// the server's own short words (already made plain), empty when it sent none. A 409 is the
    /// caller's own case (merge), so it never gets here.
    pub(super) fn of(answer: Result<u16, String>, reason: &str) -> (Failure, String) {
        use starbase_design::save::{Reply, classify};
        let status = answer.as_ref().ok().copied();
        if status == Some(starbase_design::page_person::STATUS) && !reason.is_empty() {
            return (Failure::OtherPerson, reason.to_string());
        }
        match classify(answer, reason) {
            Reply::Offline(_) => (Failure::Offline, Failure::Offline.words(None, None)),
            Reply::SignedOut => (Failure::SignedOut, Failure::SignedOut.words(None, None)),
            Reply::NotAllowed(r) => (Failure::NotAllowed, Failure::NotAllowed.words((!r.is_empty()).then_some(r.as_str()), status)),
            Reply::Failed(r) => (Failure::Server, Failure::Server.words((!r.is_empty()).then_some(r.as_str()), status)),
            // Saved / Changed are not failures; say the generic thing if ever asked.
            Reply::Saved | Reply::Changed => (Failure::Server, Failure::Server.words(None, status)),
        }
    }

    /// Plain words for the screen; `said` is the server's own message when it sent one.
    pub(super) fn words(&self, said: Option<&str>, status: Option<u16>) -> String {
        match (self, said, status) {
            (Failure::Offline, ..) => "You're offline. Your changes are only in this tab. Keep it open until they're sent.".into(),
            (Failure::SignedOut, ..) => "You've been signed out. Sign in again; your changes are kept here.".into(),
            (Failure::NotAllowed, Some(said), _) => said.into(),
            (Failure::NotAllowed, None, _) => "You're not allowed to change this board.".into(),
            (Failure::Server | Failure::OtherPerson, Some(said), _) => said.into(),
            (Failure::OtherPerson, None, _) => "Somebody else is signed in now. Your changes are kept here.".into(),
            (Failure::Server, None, Some(code)) => {
                format!("The server had a problem (error {code}). Your changes are kept; click the save icon to try again.")
            }
            (Failure::Server, None, None) => "The server had a problem. Your changes are kept; click the save icon to try again.".into(),
        }
    }

    /// Sent again by itself once the page's own person is signed in again (card 424).
    pub(super) fn waits_for_sign_in(&self) -> bool {
        matches!(self, Failure::SignedOut | Failure::OtherPerson)
    }

    /// Goes away by itself once the server answers fine again.
    pub(super) fn recovers(&self) -> bool {
        matches!(self, Failure::SignedOut | Failure::Server)
    }
}

/// Counts requests in a row that got no answer. Any answer from the server (even an error one)
/// proves the connection is back, so "Offline" ends; only silence adds to it.
pub(super) fn heard(retries: &mut u32, answered: bool) {
    if answered {
        *retries = 0;
    } else {
        *retries += 1;
    }
}

/// The saves of this tab that nobody has answered yet, each as a fingerprint of its board. One of them may
/// have arrived all the same.
#[derive(Default)]
pub(super) struct Unanswered(Vec<u64>);

impl Unanswered {
    pub(super) fn sent(&mut self, board: &Board) {
        let print = fingerprint(board);
        if !self.0.contains(&print) {
            self.0.push(print);
        }
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    /// What to merge from: the server's board itself if it is a save of mine whose answer was lost. What I
    /// did after it is then a change of my own, and nobody else's work is in it.
    pub(super) fn base(&self, base: Board, theirs: &Board) -> Board {
        if self.0.contains(&fingerprint(theirs)) { theirs.clone() } else { base }
    }
}

/// A board without what the server itself writes on it.
fn fingerprint(board: &Board) -> u64 {
    let mut board = board.clone();
    board.normalize_numbering();
    board.extra.remove("gone");
    for card in board.columns.iter_mut().flat_map(|c| &mut c.cards).chain(&mut board.archive).chain(&mut board.bin) {
        card.extra.retain(|key, _| !STAMPS.contains(&key.as_str()));
        (card.binned, card.deleted_by, card.deleted_by_id, card.from, card.from_column) = Default::default();
    }
    let mut hash = DefaultHasher::new();
    serde_json::to_value(&board).unwrap_or_default().hash(&mut hash);
    hash.finish()
}

/// An open card window: (column it came from, its index there or `None` for a new card,
/// column it goes to, the working copy).
pub(super) type Editor = (usize, Option<usize>, usize, Card);

/// What the card window's save state is made of.
#[derive(Clone, Copy, Default)]
pub(super) struct SaveState {
    pub(super) writable: bool,
    /// Someone else archived or removed the open card ("archived" / "removed").
    pub(super) gone: bool,
    /// Done was pressed while saves fail: "Keep trying / Copy my text".
    pub(super) ask_unsaved: bool,
    /// The last save failed with an error.
    pub(super) error: bool,
    /// Timed-out requests in a row (offline).
    pub(super) retries: u32,
    /// Typing waiting for its pause, a board change not sent yet, or a save on its way.
    pub(super) busy: bool,
}

impl SaveState {
    /// What the bottom row of the card window says; `None` for viewers.
    pub(super) fn note(&self) -> Option<SaveNote> {
        Some(if !self.writable {
            return None;
        } else if self.gone {
            SaveNote::ChooseAbove
        } else if self.ask_unsaved {
            SaveNote::NotSavedYet
        } else if self.error {
            SaveNote::Problem
        } else if self.retries > 0 {
            SaveNote::Offline
        } else if self.busy {
            SaveNote::Saving
        } else {
            SaveNote::Saved
        })
    }

    /// Leaving the page now would lose something (the browser's "Leave page?" guard).
    pub(super) fn unsaved_work(&self) -> bool {
        self.busy || self.error || self.gone
    }

    /// Done cannot close the card while saves fail: it stays open and asks instead.
    pub(super) fn done_keeps_open(&self) -> bool {
        self.error || self.retries > 0
    }
}

/// When the working copy is copied into the board: after a pause in typing (at most every 10 s),
/// when the tab is hidden, when a field is left with typing waiting, or at once after a one-click
/// change made with no text box focused.
pub(super) fn autosave_due(timer: &starbase_savestate::SaveTimer, now: f64, hidden: bool, left_field: bool, changed: bool, focused: bool) -> bool {
    timer.due(now) || hidden || (timer.waiting() && left_field) || (changed && !focused)
}

/// What [`commit_card`] did.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Commit {
    /// The card in the board already matches the working copy.
    Unchanged,
    /// Nothing to save (an empty new card, or the card's place no longer exists).
    Nothing,
    /// The working copy is in the board now; the editor points at its new place.
    Saved,
}

/// Copies the open card's working copy into the board, so the normal board save sends it.
pub(super) fn commit_card(board: &mut Board, editor: &mut Editor) -> Commit {
    let (from, index, to, card) = editor;
    let at = match *index {
        Some(i) => {
            let Some(current) = board.columns.get(*from).and_then(|c| c.cards.get(i)) else { return Commit::Nothing };
            if *from == *to && unchanged(current, card) {
                return Commit::Unchanged;
            }
            // A save gave this card its id while the window was open (card 536): it keeps that one.
            if card.uid == 0 {
                card.uid = current.uid;
            }
            if *from == *to {
                board.columns[*from].cards[i] = card.clone();
                (*from, i)
            } else {
                board.columns[*from].cards.remove(i);
                board.columns[*to].cards.push(card.clone());
                (*to, board.columns[*to].cards.len() - 1)
            }
        }
        None => {
            if is_blank(card) {
                return Commit::Nothing;
            }
            if card.uid == 0 {
                card.uid = kanban_model::new_uid();
            }
            board.columns[*to].cards.push(card.clone());
            (*to, board.columns[*to].cards.len() - 1)
        }
    };
    if board.numbering {
        board.number_cards();
        card.number = board.columns[at.0].cards[at.1].number;
    }
    (*from, *index) = (at.0, Some(at.1));
    Commit::Saved
}

/// What Undo on "Changes saved" takes back: the card as its window opened (`None`: it was new) and
/// as it was left.
pub(super) struct CardUndo {
    pub(super) uid: u64,
    pub(super) before: Option<Card>,
    pub(super) after: Card,
}

/// Undo on "Changes saved": what was changed in the window goes back, except where somebody else
/// has changed it again since (card 595); a card that was new is taken off again, unless somebody has
/// worked on it since (card 536). Other cards are not touched. True if the board changed.
pub(super) fn undo_card(board: &mut Board, undo: CardUndo) -> bool {
    let CardUndo { uid, before, after } = undo;
    let fields = kanban_model::fields::fields(board).to_vec();
    for column in &mut board.columns {
        if let Some(i) = column.cards.iter().position(|c| c.uid == uid) {
            match before {
                Some(before) => column.cards[i] = kanban_model::fields::take_back(&after, &before, &column.cards[i], &fields),
                None if !unchanged(&column.cards[i], &after) => return false,
                None => drop(column.cards.remove(i)),
            }
            return true;
        }
    }
    false
}

/// What to say when [`undo_card`] can't take everything back, because somebody else changed the same
/// thing meanwhile (card 595). Ask before the undo.
pub(super) fn undo_leaves(board: &Board, undo: &CardUndo) -> Option<String> {
    let before = undo.before.as_ref()?;
    let now = board.columns.iter().flat_map(|c| &c.cards).find(|c| c.uid == undo.uid)?;
    let fields = kanban_model::fields::fields(board);
    let out = kanban_model::fields::take_back(&undo.after, before, now, fields);
    let left = kanban_model::fields::left_as_is(&undo.after, before, now, &out, fields);
    (!left.is_empty()).then(|| format!("Not undone, because somebody else changed it too: {}.", left.join(", ")))
}

/// Where an open card window goes when a newer board arrives.
pub(super) struct Placed {
    pub(super) editor: Option<Editor>,
    /// `Some(new base)` when the base changes (`Some(None)`: no base any more).
    pub(super) base: Option<Option<Card>>,
    /// The card was archived or removed by someone else ("archived" / "removed").
    pub(super) gone: Option<&'static str>,
    /// The same lines were changed on both sides: the merged card's title, for the notice.
    pub(super) clash: Option<String>,
    /// Card 536: the column this card was going to has gone, or can't be told: its old name.
    pub(super) lost_column: Option<String>,
}

/// An open card follows its card into the newer board, merged field by field with the other
/// person's version (card 172); if that card is gone, nothing is saved until the user chooses
/// (card 94).
pub(super) fn place_open_card(old: Option<&Board>, board: &Board, editor: Editor, base: Option<&Card>) -> Placed {
    let (from, index, to, mut card) = editor;
    let place = old.and_then(|old| kanban_model::merge::relocate(old, board, (from, index, to)));
    let mut placed = Placed { editor: None, base: None, gone: None, clash: None, lost_column: None };
    match place {
        Some((column, Some(i), _)) => {
            if let (Some(base), Some(theirs)) = (base, board.columns.get(column).and_then(|c| c.cards.get(i))) {
                let (merged, clash) = kanban_model::merge::merge_card(base, &card, theirs, kanban_model::fields::fields(board));
                if clash {
                    placed.clash = Some(merged.title.clone());
                }
                card = merged;
                placed.base = Some(Some(theirs.clone()));
            }
        }
        Some((_, None, _)) if index.is_some() => {
            let archived = card.uid != 0 && board.archive.iter().any(|c| c.uid == card.uid);
            placed.gone = Some(if archived { "archived" } else { "removed" });
            placed.base = Some(None);
        }
        _ => {}
    }
    let stays = to == from && matches!(place, Some((_, Some(_), _)));
    if let Some(old) = old.filter(|old| !stays && super::kanban_open::same_column(old, board, to).is_none()) {
        placed.lost_column = old.columns.get(to).map(|c| c.name.clone());
    }
    placed.editor = place.map(|(from, index, to)| (from, index, to, card));
    placed
}

/// Before merging this tab's board with theirs: if someone else archived or removed the open
/// card, put its old text back in `mine`, so the merge cannot bring the card back. The text stays
/// in the card window until the user chooses.
pub(super) fn keep_gone_card_out(mine: &mut Board, base: &Board, theirs: &Board, editor: Option<&Editor>) {
    let Some((_, Some(_), _, open)) = editor else { return };
    if open.uid == 0 || theirs.columns.iter().any(|c| c.cards.iter().any(|k| k.uid == open.uid)) {
        return;
    }
    let Some(old) = base.columns.iter().flat_map(|c| c.cards.iter()).find(|k| k.uid == open.uid) else { return };
    for column in &mut mine.columns {
        for card in column.cards.iter_mut().filter(|k| k.uid == open.uid) {
            *card = old.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Board {
        let mut board = Board::default();
        board.columns[0].cards.push(Card { uid: 1, title: "Shared".into(), description: "line\n".into(), ..Card::default() });
        board
    }

    fn open(board: &Board) -> Editor {
        (0, Some(0), 0, board.columns[0].cards[0].clone())
    }

    fn idle() -> SaveState {
        SaveState { writable: true, ..SaveState::default() }
    }

    /// Every way of closing commits the working copy: the typing lands in the board.
    #[test]
    fn every_close_keeps_the_typing() {
        let mut b = board();
        let mut editor = open(&b);
        editor.3.title = "Changed".into();
        assert_eq!(commit_card(&mut b, &mut editor), Commit::Saved);
        assert_eq!(b.columns[0].cards[0].title, "Changed");
        // Moved to another column: it goes there, and the editor follows it.
        let mut editor = (0, Some(0), 1, b.columns[0].cards[0].clone());
        assert_eq!(commit_card(&mut b, &mut editor), Commit::Saved);
        assert!(b.columns[0].cards.is_empty());
        assert_eq!(b.columns[1].cards[0].title, "Changed");
        assert_eq!((editor.0, editor.1), (1, Some(0)));
    }

    /// An unchanged card or an empty new card saves nothing; an idle window says Saved.
    #[test]
    fn closing_unchanged_sends_nothing() {
        let mut b = board();
        let before = serde_json::to_string(&b).unwrap();
        let mut editor = open(&b);
        assert_eq!(commit_card(&mut b, &mut editor), Commit::Unchanged);
        let mut new = (0, None, 0, Card::default());
        assert_eq!(commit_card(&mut b, &mut new), Commit::Nothing);
        assert_eq!(serde_json::to_string(&b).unwrap(), before, "board untouched");
        assert_eq!(idle().note(), Some(SaveNote::Saved));
        assert_eq!(SaveState::default().note(), None, "viewers see no save note");
        // A new card with text gets a uid and a place.
        let mut new = (0, None, 0, Card { title: "New".into(), ..Card::default() });
        assert_eq!(commit_card(&mut b, &mut new), Commit::Saved);
        assert!(new.3.uid != 0 && new.1 == Some(1));
    }

    /// Typing is saved after a pause, not before; leaving a field or hiding the tab saves at once.
    #[test]
    fn typing_saves_after_a_pause() {
        let mut timer = starbase_savestate::SaveTimer::default();
        timer.touch(0.0);
        for t in [0.0, 0.5, 2.5] {
            assert_eq!(autosave_due(&timer, t, false, false, false, true), t >= 2.0, "saved at {t}");
        }
        assert!(autosave_due(&timer, 0.1, true, false, false, true), "tab hidden");
        assert!(autosave_due(&timer, 0.1, false, true, false, true), "field left with typing waiting");
        assert!(autosave_due(&timer, 0.1, false, false, true, false), "one-click change");
        timer.clear();
        assert!(!autosave_due(&timer, 0.1, false, true, false, true), "field left with nothing waiting");
    }

    /// Done while saves time out keeps the card open and asks; the note says offline, then not saved yet.
    #[test]
    fn done_while_offline_keeps_the_card_open() {
        let mut s = SaveState { retries: 2, busy: true, ..idle() };
        assert_eq!(s.note(), Some(SaveNote::Offline));
        assert!(s.done_keeps_open());
        s.ask_unsaved = true;
        assert_eq!(s.note(), Some(SaveNote::NotSavedYet));
        assert!(!idle().done_keeps_open(), "Done closes when saves work");
    }

    /// A failed save shows the problem (Retry), and Done does not close over it.
    #[test]
    fn error_shows_retry() {
        let s = SaveState { error: true, retries: 1, ..idle() };
        assert_eq!(s.note(), Some(SaveNote::Problem), "an error beats offline");
        assert!(s.done_keeps_open() && s.unsaved_work());
    }

    /// Undo puts the card back as it was when the window opened; a new card is taken off again.
    #[test]
    fn undo_puts_the_card_back() {
        let mut b = board();
        let before = b.columns[0].cards[0].clone();
        let mut editor = open(&b);
        editor.3.title = "Wrong card".into();
        commit_card(&mut b, &mut editor);
        let after = editor.3.clone();
        assert!(undo_card(&mut b, CardUndo { uid: 1, before: Some(before), after: after.clone() }));
        assert_eq!(b.columns[0].cards[0].title, "Shared");
        let mut new = (0, None, 0, Card { title: "New".into(), ..Card::default() });
        commit_card(&mut b, &mut new);
        assert!(undo_card(&mut b, CardUndo { uid: new.3.uid, before: None, after: new.3 }));
        assert_eq!(b.columns[0].cards.len(), 1);
        assert!(!undo_card(&mut b, CardUndo { uid: 999, before: None, after }), "unknown card: nothing changes");
    }

    /// Someone else archived (or removed) the open card: the window says so and keeps the text.
    #[test]
    fn gone_card_asks_before_saving() {
        for archive in [true, false] {
            let b = board();
            let mut theirs = b.clone();
            let card = theirs.columns[0].cards.remove(0);
            if archive {
                theirs.archive.push(card);
            }
            let mut editor = open(&b);
            editor.3.title = "Mine".into();
            let placed = place_open_card(Some(&b), &theirs, editor, Some(&b.columns[0].cards[0]));
            assert_eq!(placed.gone, Some(if archive { "archived" } else { "removed" }));
            assert!(matches!(placed.base, Some(None)), "base dropped");
            assert_eq!(placed.editor.unwrap().3.title, "Mine", "text kept in the window");
            assert!(SaveState { gone: true, ..idle() }.note() == Some(SaveNote::ChooseAbove));
        }
        // Still there and changed elsewhere: merged, base moves to theirs.
        let b = board();
        let mut theirs = b.clone();
        theirs.columns[0].cards[0].label = "Urgent".into();
        let mut editor = open(&b);
        editor.3.title = "Mine".into();
        let placed = place_open_card(Some(&b), &theirs, editor, Some(&b.columns[0].cards[0]));
        let (_, _, _, card) = placed.editor.unwrap();
        assert_eq!((card.title.as_str(), card.label.as_str()), ("Mine", "Urgent"));
        assert!(placed.gone.is_none() && placed.clash.is_none());
        assert_eq!(placed.base.unwrap().unwrap().label, "Urgent");
    }

    /// The leave-page guard is on while typing waits, a save is out, it failed, or a question is open.
    #[test]
    fn leave_guard_follows_unsaved_work() {
        assert!(!idle().unsaved_work());
        assert!(SaveState { busy: true, ..idle() }.unsaved_work());
        assert!(SaveState { error: true, ..idle() }.unsaved_work());
        assert!(SaveState { gone: true, ..idle() }.unsaved_work());
    }

    /// A card archived elsewhere is not brought back by this tab's committed text in the merge.
    #[test]
    fn merge_does_not_bring_an_archived_card_back() {
        let base = board();
        let mut mine = base.clone();
        mine.columns[0].cards[0].title = "Mine".into();
        let mut theirs = base.clone();
        let card = theirs.columns[0].cards.remove(0);
        theirs.archive.push(card);
        let editor = open(&mine);
        keep_gone_card_out(&mut mine, &base, &theirs, Some(&editor));
        assert_eq!(mine.columns[0].cards[0].title, "Shared", "old text back for the merge");
        let merged = kanban_model::merge::merge(&base, &mine, &theirs);
        assert!(merged.board.columns[0].cards.is_empty(), "stays archived");
        // Card still on their board: mine is left alone.
        let mut mine = base.clone();
        mine.columns[0].cards[0].title = "Mine".into();
        keep_gone_card_out(&mut mine, &base, &base.clone(), Some(&editor));
        assert_eq!(mine.columns[0].cards[0].title, "Mine");
    }

    /// Card 331 B12: two answers that arrive before the next frame are both handled, in order
    /// (a save's answer used to be overwritten by the one after it).
    #[test]
    fn two_replies_before_a_frame_are_both_handled() {
        let inbox: Inbox<&str> = Inbox::default();
        let writer = inbox.clone();
        writer.push("saved v2");
        writer.push("theirs v3");
        assert_eq!(inbox.take_all(), ["saved v2", "theirs v3"]);
        assert!(inbox.take_all().is_empty(), "taken once");
    }

    /// An error followed by a success clears "Offline"; only silence adds to it.
    #[test]
    fn an_error_then_a_success_clears_offline() {
        let mut retries = 0;
        heard(&mut retries, false);
        heard(&mut retries, false);
        let offline = SaveState { retries, writable: true, busy: true, ..SaveState::default() };
        assert_eq!(offline.note(), Some(SaveNote::Offline));
        heard(&mut retries, true);
        let back = SaveState { retries, writable: true, ..SaveState::default() };
        assert_eq!(back.note(), Some(SaveNote::Saved), "any answer ends Offline");
        assert!(!back.done_keeps_open());
    }

    /// Each kind of failure says its own plain thing, from the shared rules: 502-504 (a proxy
    /// while the server restarts) are offline, 403 can't be retried, 401 is signed out.
    #[test]
    fn failures_have_their_own_kinds_and_words() {
        let kind = |status: u16, reason: &str| Failure::of(Ok(status), reason);
        assert_eq!(Failure::of(Err("network".into()), "").0, Failure::Offline);
        assert_eq!(kind(401, "").0, Failure::SignedOut);
        assert!(kind(401, "").1.contains("signed out"));
        let (k, words) = kind(403, "");
        assert_eq!(k, Failure::NotAllowed);
        assert!(words.contains("not allowed") && !words.contains("try again"), "{words}");
        assert_eq!(kind(403, "Only the owner can do that").1, "Only the owner can do that");
        for status in [502, 503, 504] {
            let (k, words) = kind(status, "");
            assert_eq!(k, Failure::Offline, "{status}");
            assert!(words.contains("offline") && words.contains("only in this tab"), "{status}: {words}");
        }
        let (k, words) = kind(500, "");
        assert_eq!(k, Failure::Server);
        assert!(words.contains("error 500"), "{words}");
        assert_eq!(kind(413, "Too big").1, "Too big");
        assert!(Failure::SignedOut.recovers() && Failure::Server.recovers());
        assert!(!Failure::Offline.recovers() && !Failure::NotAllowed.recovers());
    }

    /// Two real answers (a save's, then the newer board) both reach the screen in order.
    #[test]
    fn queued_answers_keep_their_order_and_none_is_lost() {
        let inbox: Inbox<(u32, &str)> = Inbox::default();
        inbox.push((1, "saved"));
        inbox.push((2, "failed 403"));
        inbox.push((3, "theirs"));
        let all = inbox.take_all();
        assert_eq!(all.iter().map(|a| a.0).collect::<Vec<_>>(), [1, 2, 3]);
    }
}
