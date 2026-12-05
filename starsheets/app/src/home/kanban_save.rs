//! Card 94: the rules of the Kanban card window's autosave, as plain state and functions, so
//! they compile and are tested natively (the Kanban page itself is browser-only, card 165).
//! `kanban.rs` keeps the screen and the requests and calls these.
// Only the browser build has the Kanban page that calls these; the desktop build tests them.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use starbase_design::ui::SaveNote;

use super::kanban_model::{self, Board, Card, same_card};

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
            if *from == *to && same_card(current, card) {
                return Commit::Unchanged;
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
            if card.title.trim().is_empty()
                && card.description.trim().is_empty()
                && card.label.is_empty()
                && card.due.is_empty()
                && card.checklist.is_empty()
            {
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

/// Undo on "Changes saved": the card goes back to how it was when its window opened (a card that
/// was new is taken off again). Other cards are not touched. True if the board changed.
pub(super) fn undo_card(board: &mut Board, uid: u64, before: Option<Card>) -> bool {
    for column in &mut board.columns {
        if let Some(i) = column.cards.iter().position(|c| c.uid == uid) {
            match before {
                Some(card) => column.cards[i] = card,
                None => drop(column.cards.remove(i)),
            }
            return true;
        }
    }
    false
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
}

/// An open card follows its card into the newer board, merged field by field with the other
/// person's version (card 172); if that card is gone, nothing is saved until the user chooses
/// (card 94).
pub(super) fn place_open_card(old: Option<&Board>, board: &Board, editor: Editor, base: Option<&Card>) -> Placed {
    let (from, index, to, mut card) = editor;
    let place = old.and_then(|old| kanban_model::merge::relocate(old, board, (from, index, to)));
    let mut placed = Placed { editor: None, base: None, gone: None, clash: None };
    match place {
        Some((column, Some(i), _)) => {
            if let (Some(base), Some(theirs)) = (base, board.columns.get(column).and_then(|c| c.cards.get(i))) {
                let (merged, clash) = kanban_model::merge::merge_card(base, &card, theirs);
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
        assert!(undo_card(&mut b, 1, Some(before)));
        assert_eq!(b.columns[0].cards[0].title, "Shared");
        let mut new = (0, None, 0, Card { title: "New".into(), ..Card::default() });
        commit_card(&mut b, &mut new);
        assert!(undo_card(&mut b, new.3.uid, None));
        assert_eq!(b.columns[0].cards.len(), 1);
        assert!(!undo_card(&mut b, 999, None), "unknown card: nothing changes");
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
}
