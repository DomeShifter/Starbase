//! Card 536: what an open action on the Kanban board is about. A rename, a drag or the column window
//! stays open for seconds, and a newer board can take the place of this one meanwhile (somebody else
//! saved first). Each keeps what it was opened on, is looked up again in the newer board, and lets go
//! in plain words when that can't be told. Never by place alone: another card may stand there now.
//!
//! Plain state and functions, so the ordinary tests reach them (`kanban.rs` is browser-only).
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::collections::HashMap;

use egui::{Id, Response, Ui, UiBuilder};

use starbase_design::ui::not_open::Why;

use super::kanban_model::{Board, Card, CardPosition, Column, new_uid};
use super::kanban_spell;

/// Card 647: an answer of the server came, and the board the address names is not among the files here.
/// None: the list is being read once more, that answer decides. `failed`: why it could not be read. Only
/// a list that was really read can say that the board isn't in it.
pub(super) fn not_listed(read_again: bool, failed: Option<&str>) -> Option<Why> {
    if read_again {
        return None;
    }
    Some(failed.map_or(Why::NotHere, |why| Why::Trouble(if why.is_empty() { "you're signed out" } else { why }.into())))
}

/// The title box of the card window. `at`: where the card stands in its column, None for a new one. Only a new
/// card opens with the cursor in it: in a card that was there, a letter typed by accident would change its title.
pub(super) fn card_title(ui: &mut Ui, title: &mut String, at: Option<usize>, first_frame: bool) -> Response {
    let starts = first_frame && at.is_none();
    if starts {
        kanban_spell::forget_undo(ui.ctx(), "title");
    }
    let field = kanban_spell::edit(ui, "title", title, kanban_spell::Kind::Title);
    if starts {
        field.request_focus();
    }
    field
}

fn card_at(board: &Board, (column, i): CardPosition) -> Option<&Card> {
    board.columns.get(column)?.cards.get(i)
}

/// Where the card with this id is, if exactly one card has it. 0 (cards from before ids) is no id.
fn only_place(board: &Board, uid: u64) -> Option<CardPosition> {
    if uid == 0 {
        return None;
    }
    let all = board.columns.iter().enumerate().flat_map(|(c, column)| column.cards.iter().enumerate().map(move |(i, card)| ((c, i), card)));
    let mut places = all.filter(|(_, card)| card.uid == uid).map(|(place, _)| place);
    places.next().filter(|_| places.next().is_none())
}

/// The card an open action is about: its id, and its place on the board now on screen.
pub(super) struct CardAt {
    at: CardPosition,
    uid: u64,
}

impl CardAt {
    pub(super) fn new(board: &Board, at: CardPosition) -> Self {
        Self { at, uid: card_at(board, at).map_or(0, |card| card.uid) }
    }

    pub(super) fn is_at(&self, at: CardPosition) -> bool {
        self.at == at
    }

    /// A save gives an id to cards from before ids. Same board, so the place still holds.
    pub(super) fn learn_id(&mut self, board: &Board) {
        if self.uid == 0 {
            *self = Self::new(board, self.at);
        }
    }

    /// Its place on this tab's own board.
    fn place(&self, board: &Board) -> Option<CardPosition> {
        let here = card_at(board, self.at).is_some_and(|card| self.uid == 0 || card.uid == self.uid);
        if here { Some(self.at) } else { only_place(board, self.uid) }
    }

    /// A newer board took this one's place: goes along with the card; false when it isn't there, or
    /// when that can't be told.
    fn follow(&mut self, newer: &Board) -> bool {
        let place = only_place(newer, self.uid);
        self.at = place.unwrap_or(self.at);
        place.is_some()
    }

    /// Why `follow` let go: `doing` is "renaming" or "dragging".
    fn why_gone(&self, newer: &Board, doing: &str) -> String {
        let has = |cards: &[Card]| self.uid != 0 && cards.iter().any(|card| card.uid == self.uid);
        let what = if has(&newer.archive) {
            "archived"
        } else if has(&newer.bin) {
            "deleted"
        } else if self.uid != 0 && !newer.columns.iter().any(|c| has(&c.cards)) {
            "removed"
        } else {
            return format!("Someone else changed the board while you were {doing} a card, so that was stopped.");
        };
        format!("Someone else {what} the card you were {doing}.")
    }
}

fn unused_name(name: &str) -> String {
    format!(" The name you typed was not used: \u{201c}{name}\u{201d}")
}

/// A card's title being typed on the board itself.
pub(super) struct Renaming {
    card: CardAt,
    was: String,
    pub(super) text: String,
    /// The text box keeps its cursor and focus when the card moves to another place.
    pub(super) id: Id,
}

impl Renaming {
    pub(super) fn new(board: &Board, at: CardPosition) -> Self {
        let title = card_at(board, at).map(|card| card.title.clone()).unwrap_or_default();
        let card = CardAt::new(board, at);
        Self { id: Id::unique(("kanban_rename", card.uid, at)), card, was: title.clone(), text: title }
    }

    pub(super) fn is_at(&self, at: CardPosition) -> bool {
        self.card.is_at(at)
    }

    pub(super) fn learn_id(&mut self, board: &Board) {
        self.card.learn_id(board);
    }

    fn typed(&self) -> Option<&str> {
        Some(self.text.trim()).filter(|text| !text.is_empty() && self.text != self.was)
    }

    /// A newer board took this one's place. `Err` = closed, with what to say.
    pub(super) fn follow(&mut self, newer: &Board) -> Result<(), String> {
        if self.card.follow(newer) {
            return Ok(());
        }
        Err(self.card.why_gone(newer, "renaming") + &self.typed().map(unused_name).unwrap_or_default())
    }

    /// Enter, or a click elsewhere. Returns whether the board changed, and what to say. A name nobody
    /// touched is not written: it could be older than the one somebody else just gave.
    pub(super) fn finish(self, board: &mut Board) -> (bool, Option<String>) {
        let Some(name) = self.typed().map(str::to_string) else { return (false, None) };
        let Some((column, i)) = self.card.place(board) else {
            return (false, Some(self.card.why_gone(board, "renaming") + &unused_name(&name)));
        };
        let card = &mut board.columns[column].cards[i];
        if card.title == name {
            return (false, None);
        }
        let theirs = std::mem::replace(&mut card.title, name);
        let both = (theirs != self.was).then(|| {
            format!(
                "Someone else renamed this card to \u{201c}{theirs}\u{201d} while you were typing. Your name \u{201c}{}\u{201d} is kept.",
                card.title
            )
        });
        (true, both)
    }
}

/// A newer board took this one's place while a card was held.
pub(super) fn follow_drag(card: &mut CardAt, newer: &Board) -> Result<(), String> {
    if card.follow(newer) { Ok(()) } else { Err(card.why_gone(newer, "dragging")) }
}

/// The held card is let go over `target`. `unseen` = the board changed in this very frame: the person
/// aimed at what was there before, so nothing moves.
pub(super) fn drop_card(card: &CardAt, board: &mut Board, target: CardPosition, unseen: bool) -> (bool, Option<String>) {
    match card.place(board) {
        Some(_) if unseen => (false, Some("Someone else changed the board just as you let go of the card, so it stayed where it was.".into())),
        Some(source) => {
            board.move_card(source, target);
            (true, None)
        }
        None => (false, Some(card.why_gone(board, "dragging"))),
    }
}

/// What the column window's buttons do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ColumnAct {
    Apply,
    MoveTo(usize),
    Remove,
}

/// The column window: the column it was opened on (`None` = a new one) and what was filled in.
#[derive(Default)]
pub(super) struct ColumnEditor {
    index: Option<usize>,
    uid: u64,
    /// The ids of the columns that were there with it.
    known: Vec<u64>,
    was: (String, usize, Option<[u8; 3]>),
    pub(super) name: String,
    pub(super) limit: usize,
    pub(super) colour: Option<[u8; 3]>,
}

/// Where the column at `at` of `old` is in a newer board: by its id (card 536). Or both people made one of
/// this name and the merge kept theirs: then it is the one of that name `old` didn't have.
pub(super) fn same_column(old: &Board, newer: &Board, at: usize) -> Option<usize> {
    let column = old.columns.get(at)?;
    column_in(newer, (column.uid, &column.name), |id| old.column(id).is_some())
}

fn column_in(newer: &Board, (uid, name): (u64, &str), known: impl Fn(u64) -> bool) -> Option<usize> {
    newer.column(uid).or_else(|| newer.columns.iter().position(|c| c.name == name && !known(c.uid)))
}

impl ColumnEditor {
    pub(super) fn open(board: &Board, index: usize) -> Self {
        let Some(column) = board.columns.get(index) else { return Self::default() };
        let was = (column.name.clone(), column.limit.unwrap_or_default(), column.colour);
        let known = board.columns.iter().map(|c| c.uid).collect();
        Self { index: Some(index), uid: column.uid, known, name: was.0.clone(), limit: was.1, colour: was.2, was }
    }

    pub(super) fn index(&self) -> Option<usize> {
        self.index
    }

    /// A newer board took this one's place. `Err` = closed, with what to say. Settings nobody touched
    /// here show what somebody else made of them; where both did, that is said.
    pub(super) fn follow(&mut self, newer: &Board) -> Result<Option<String>, String> {
        if self.index.is_none() {
            return Ok(None);
        }
        let typed = !self.name.trim().is_empty() && self.name != self.was.0;
        let Some((i, column)) =
            column_in(newer, (self.uid, &self.was.0), |id| self.known.contains(&id)).and_then(|i| Some((i, newer.columns.get(i)?)))
        else {
            return Err(format!(
                "Someone else removed the column \u{201c}{}\u{201d} while its settings were open, so they were closed.{}",
                self.was.0,
                if typed { unused_name(self.name.trim()) } else { String::new() }
            ));
        };
        let now = (column.name.clone(), column.limit.unwrap_or_default(), column.colour);
        let mut both = Vec::new();
        if self.name == self.was.0 {
            self.name.clone_from(&now.0);
        } else if now.0 != self.was.0 && now.0 != self.name {
            both.push(format!("name (now \u{201c}{}\u{201d})", now.0));
        }
        if self.limit == self.was.1 {
            self.limit = now.1;
        } else if now.1 != self.was.1 && now.1 != self.limit {
            both.push(format!("limit (now {})", now.1));
        }
        if self.colour == self.was.2 {
            self.colour = now.2;
        } else if now.2 != self.was.2 && now.2 != self.colour {
            both.push("colour".into());
        }
        let said = (!both.is_empty()).then(|| {
            format!(
                "Someone else changed the {} of the column \u{201c}{}\u{201d} while you had its settings open. Apply uses what you filled in.",
                both.join(" and "),
                self.was.0
            )
        });
        (self.index, self.uid) = (Some(i), column.uid);
        self.known = newer.columns.iter().map(|c| c.uid).collect();
        self.was = now;
        Ok(said)
    }

    /// An empty column may go, but never the last one.
    pub(super) fn may_remove(&self, board: &Board) -> bool {
        board.columns.len() > 1 && self.index.and_then(|i| board.columns.get(i)).is_some_and(|c| c.cards.is_empty())
    }

    /// True if the board changed.
    pub(super) fn act(&self, board: &mut Board, act: ColumnAct) -> bool {
        let limit = (self.limit != 0).then_some(self.limit);
        let Some(i) = self.index else {
            if act == ColumnAct::Apply {
                board.columns.push(Column { uid: new_uid(), name: self.name.trim().into(), limit, colour: self.colour, ..Column::default() });
            }
            return act == ColumnAct::Apply;
        };
        match act {
            ColumnAct::Apply => {
                let Some(column) = board.columns.get_mut(i) else { return false };
                column.name = self.name.trim().into();
                (column.limit, column.colour) = (limit, self.colour);
            }
            ColumnAct::MoveTo(to) if i.max(to) < board.columns.len() => board.columns.swap(i, to),
            ColumnAct::Remove if self.may_remove(board) => drop(board.columns.remove(i)),
            _ => return false,
        }
        true
    }
}

/// Ids for what can be clicked on the board. egui gives a click to the id the button went down on; an
/// id made from the place would hand it to whatever card or column stands there after a newer board
/// came in. So the id belongs to the card or column. Where that can't be told (no id, or one that two
/// have), it holds only until the next newer board (`swaps`), and the click goes nowhere.
pub(super) struct Ids {
    base: Id,
    swaps: u32,
    cards: HashMap<u64, u32>,
    columns: HashMap<u64, u32>,
}

impl Ids {
    pub(super) fn new(base: Id, board: &Board, swaps: u32) -> Self {
        let (mut cards, mut columns) = (HashMap::new(), HashMap::new());
        for column in &board.columns {
            *columns.entry(column.uid).or_default() += 1;
            for card in &column.cards {
                *cards.entry(card.uid).or_default() += 1;
            }
        }
        Self { base, swaps, cards, columns }
    }

    pub(super) fn card(&self, card: &Card, at: CardPosition) -> Id {
        if card.uid != 0 && self.cards.get(&card.uid) == Some(&1) {
            self.base.with(("kanban_card", card.uid))
        } else {
            self.base.with(("kanban_card_at", self.swaps, at))
        }
    }

    pub(super) fn column(&self, column: &Column, index: usize) -> Id {
        if column.uid != 0 && self.columns.get(&column.uid) == Some(&1) {
            self.base.with(("kanban_column", column.uid))
        } else {
            self.base.with(("kanban_column_at", self.swaps, index))
        }
    }
}

/// Draws with ids that hang on `id` alone. `push_id` is not enough: buttons also count the widgets
/// drawn before them.
pub(super) fn own_ids<R>(ui: &mut Ui, id: Id, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().scope_id(id), add).inner
}

/// One more line in the note at the top; a line that is still unread stays (it can hold typed text).
pub(super) fn say(notice: &mut Option<String>, line: String) {
    match notice {
        Some(said) if said.contains(&line) => {}
        Some(said) => {
            said.push('\n');
            said.push_str(&line);
        }
        None => *notice = Some(line),
    }
}
