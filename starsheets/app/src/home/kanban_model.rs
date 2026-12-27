//! The Kanban board model (board, columns, cards, search, numbering, moving) and the small pure
//! pieces that need no browser, compiled on every target so their tests run in the normal checks
//! (card 165). `kanban.rs` (the page itself) stays web-only.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use egui::Ui;
use serde::{Deserialize, Serialize};
use starbase_design::ui as blocks;

use crate::{house, theme};

pub(in crate::home) mod fields;
pub(in crate::home) mod merge;
pub(in crate::home) mod tags;

#[cfg(target_arch = "wasm32")]
pub(in crate::home) fn random_52_bits() -> u64 {
    (js_sys::Math::random() * 2f64.powi(52)) as u64
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::home) fn random_52_bits() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish() >> 12
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Board {
    pub(super) columns: Vec<Column>,
    #[serde(default)]
    pub(super) numbering: bool,
    #[serde(default)]
    pub(super) last_number: u64,
    #[serde(default)]
    pub(super) archive: Vec<Card>,
    /// Card 148 step 2e: cards in the Bin (30 days, then gone). The server keeps this list on every
    /// save, so a tab from before it (which drops the list) can't lose it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) bin: Vec<Card>,
    /// Fields a newer version wrote that this one doesn't know: kept on save (card 148 step 2e).
    #[serde(flatten)]
    pub(super) extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Column {
    /// How the column is known, whatever its name and place (card 536); 0 on boards saved before it,
    /// until [`Board::from_file`] works it out.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub(super) uid: u64,
    pub(super) name: String,
    pub(super) limit: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) colour: Option<[u8; 3]>,
    pub(super) cards: Vec<Card>,
    /// Fields a newer version wrote that this one doesn't know: kept on save (card 595).
    #[serde(flatten)]
    pub(super) extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Card {
    /// Stable id, so a merge can tell cards apart (card #112); 0 on boards saved before it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub(super) uid: u64,
    pub(super) title: String,
    #[serde(default)]
    pub(super) number: Option<u64>,
    pub(super) description: String,
    pub(super) label: String,
    pub(super) due: String,
    pub(super) checklist: Vec<(bool, String)>,
    /// Card 148 step 2e: when the card went to the Bin (server time, ISO), who put it there (username
    /// and account id, as Drive's Bin) and where it came from (a column name, or "archive"). Set by
    /// the server only; absent on cards that aren't in the Bin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) binned: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) deleted_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) deleted_by_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) from: Option<String>,
    /// The id of that column (card 536): its name may be another by now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) from_column: Option<u64>,
    /// Fields a newer version wrote that this one doesn't know: kept on save (card 148 step 2e).
    #[serde(flatten)]
    pub(super) extra: serde_json::Map<String, serde_json::Value>,
}

/// The note after a same-card clash: wraps to the window width, Dismiss on its own line so it is
/// always reachable (400-640 px windows). Returns true when Dismiss was clicked.
pub(super) fn merge_notice(ui: &mut Ui, notice: &str) -> bool {
    let mut dismiss = false;
    ui.vertical(|ui| {
        let label = ui.add(egui::Label::new(notice).wrap());
        house::target(ui.ctx(), "kanban:merge-notice", label.rect);
        let ok = ui.add(blocks::secondary_button(theme::look(), "Dismiss note"));
        dismiss = target(ui, "kanban:merge-notice-ok", ok);
    });
    dismiss
}

/// The "changed by someone else" note inside the card panel; true when Reload was clicked.
/// Drawn after the footer so it adds space below the buttons instead of pushing them down.
pub(super) fn remote_note(ui: &mut Ui, has_remote: bool) -> bool {
    if !has_remote {
        return false;
    }
    ui.separator();
    ui.label("Board changed by someone else. Your edits are kept until you reload.");
    let button = ui.add(blocks::secondary_button(theme::look(), "Reload"));
    target(ui, "kanban:reload-dialog", button)
}

pub(super) fn is_zero(n: &u64) -> bool {
    *n == 0
}

pub(super) fn new_uid() -> u64 {
    random_52_bits().max(1)
}

impl Default for Board {
    fn default() -> Self {
        Self {
            numbering: false,
            last_number: 0,
            archive: Vec::new(),
            bin: Vec::new(),
            extra: serde_json::Map::new(),
            columns: ["To do", "In progress", "Done"].into_iter().map(|name| Column { name: name.into(), ..Column::default() }).collect(),
        }
    }
}

pub(super) fn target(ui: &Ui, label: &str, response: egui::Response) -> bool {
    house::target(ui.ctx(), label, response.rect);
    response.clicked()
}

pub(super) type CardPosition = (usize, usize);

impl Board {
    /// A board as the page uses it: every card numbered, every column with its id.
    pub(super) fn from_file(bytes: &[u8]) -> Result<Self, String> {
        let mut board: Self = serde_json::from_slice(bytes).map_err(|_| "This file is not a valid Kanban board.")?;
        board.normalize_numbering();
        board.give_column_ids();
        Ok(board)
    }

    pub(super) fn give_column_ids(&mut self) {
        let known: Vec<(u64, &str)> = self.columns.iter().map(|c| (c.uid, c.name.as_str())).collect();
        let ids = starsheets_sync::boardcolumns::ids(&known, &[]);
        for (column, id) in self.columns.iter_mut().zip(ids) {
            column.uid = id;
        }
    }

    /// Where the column with this id is.
    pub(super) fn column(&self, uid: u64) -> Option<usize> {
        self.columns.iter().position(|c| uid != 0 && c.uid == uid)
    }

    pub(super) fn number_cards(&mut self) {
        let cards = self.columns.iter_mut().flat_map(|column| &mut column.cards).chain(&mut self.archive);
        for card in cards {
            if card.number.is_none()
                && let Some(number) = self.last_number.checked_add(1)
            {
                self.last_number = number;
                card.number = Some(number);
            }
        }
    }

    pub(super) fn normalize_numbering(&mut self) {
        let cards = self.columns.iter().flat_map(|column| &column.cards).chain(&self.archive).chain(&self.bin);
        self.last_number = self.last_number.max(cards.filter_map(|card| card.number).max().unwrap_or_default());
        if self.numbering {
            self.number_cards();
        }
    }

    pub(super) fn move_card(&mut self, (from, index): CardPosition, (to, target): CardPosition) {
        if from == to && (index == target || index + 1 == target) {
            return;
        }
        let card = self.columns[from].cards.remove(index);
        let target = if from == to && index < target { target - 1 } else { target };
        self.columns[to].cards.insert(target, card);
    }
}

/// The same words on both cards: how a card from before ids is recognised (shared with the server).
/// Values don't belong here: a tag would make it another card, and it would double (card 595).
pub(super) fn same_text(a: &Card, b: &Card) -> bool {
    a.title == b.title && a.description == b.description && a.label == b.label && a.due == b.due && a.checklist == b.checklist
}

/// Nothing on the card was changed: its text, what is filled in and what a newer version wrote.
pub(super) fn unchanged(a: &Card, b: &Card) -> bool {
    same_text(a, b) && starsheets_sync::boardfields::same_extra(&a.extra, &b.extra)
}

/// A new card nobody has put anything on: closing it saves nothing.
pub(super) fn is_blank(card: &Card) -> bool {
    card.title.trim().is_empty()
        && card.description.trim().is_empty()
        && card.label.is_empty()
        && card.due.is_empty()
        && card.checklist.is_empty()
        && starsheets_sync::boardfields::same_values(card.extra.get(starsheets_sync::boardfields::VALUES), None)
}

impl Card {
    /// Search filter (lower-cased query): text in the title, description or label, or the card's
    /// number typed as `120` or `#120` (card #120).
    pub(super) fn matches(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        let number = query.strip_prefix('#').unwrap_or(query).trim();
        if !number.is_empty() && self.number.is_some_and(|n| number.parse::<u64>() == Ok(n)) {
            return true;
        }
        [&self.title, &self.description, &self.label].iter().any(|text| text.to_lowercase().contains(query))
    }
}

/// Card 268: the checklist's Remove and Add buttons are shown only to someone who can save the board.
/// Here, not in the browser-only card window, so a native test covers it.
pub fn offers_checklist_changes(writable: bool) -> bool {
    writable
}

#[cfg(test)]
mod viewer_tests {
    use super::*;

    #[test]
    fn viewer_card_offers_no_checklist_editing() {
        assert!(offers_checklist_changes(true));
        assert!(!offers_checklist_changes(false));
    }
}

#[cfg(test)]
mod search_tests {
    use super::*;

    /// Card #120: a card is found by its number, with or without '#', and by text as before.
    #[test]
    fn search_finds_card_by_number() {
        let card = Card { title: "Kanban search".into(), number: Some(120), description: "Find it".into(), ..Default::default() };
        for (query, found) in [
            ("120", true),
            ("#120", true),
            ("# 120", true),
            ("12", false),
            ("121", false),
            ("#", false),
            ("kanban", true),
            ("find", true),
            ("", true),
            ("zzz", false),
        ] {
            assert_eq!(card.matches(query), found, "query {query:?}");
        }
        let unnumbered = Card { title: "Old".into(), ..Default::default() };
        assert!(!unnumbered.matches("120"));
    }
}

#[cfg(test)]
mod notice_tests {
    use super::*;
    use egui::vec2;

    /// Card #112: at 640 and 400 px the merge note wraps and Dismiss stays inside the window.
    #[test]
    fn merge_notice_wraps_and_dismiss_reachable() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let text = "Someone else changed the card \"A fairly long card title here\" at the same time as you. Both versions are kept: yours is the card marked \"(your copy)\".";
        for width in [640.0, 400.0] {
            let mut h = Harness::builder().with_size(vec2(width, 300.0)).build_ui(|ui| {
                merge_notice(ui, text);
            });
            h.run();
            let r = h.get_by_label("Dismiss note").rect();
            assert!(r.right() <= width && r.left() >= 0.0, "Dismiss off screen at {width}: {r:?}");
        }
    }
}

#[cfg(test)]
mod bin_model_tests {
    use super::*;

    /// Card 148 step 2e: fields this version doesn't know (on the board and on a card) and the Bin
    /// list come back unchanged after a read and save; a board with no Bin saves without one.
    #[test]
    fn a_save_keeps_the_bin_and_fields_it_does_not_know() {
        let text = r#"{"columns":[{"name":"To do","limit":null,"cards":[{"uid":5,"title":"a","number":3,"description":"","label":"","due":"","checklist":[],"later":{"x":1}}]}],"numbering":true,"last_number":3,"archive":[],"bin":[{"uid":9,"title":"gone","number":7,"description":"","label":"","due":"","checklist":[],"binned":"2026-12-09T10:00:00Z","deleted_by":"ben","deleted_by_id":"u2","from":"To do"}],"future":[1,2]}"#;
        let board: Board = serde_json::from_str(text).unwrap();
        assert_eq!(board.bin.len(), 1);
        assert_eq!(board.bin[0].deleted_by.as_deref(), Some("ben"));
        let back: serde_json::Value = serde_json::to_value(&board).unwrap();
        assert_eq!(back, serde_json::from_str::<serde_json::Value>(text).unwrap());
        let mut fresh = board.clone();
        fresh.normalize_numbering();
        assert_eq!(fresh.last_number, 7, "a binned card's number is never given again");
        let plain = serde_json::to_value(Board::default()).unwrap();
        assert!(plain.get("bin").is_none());
    }

    /// Card 148 step 2f (review N4): the server's Bin keeps a card only if it has the shared list of
    /// required fields; the app's `Card` must need exactly those, or a format change would drop
    /// binned cards (or keep ones the app can't open).
    #[test]
    fn the_servers_card_fields_match_the_apps_card() {
        use starsheets_sync::clash::{KANBAN_CARD_CHECKLIST, KANBAN_CARD_TEXT};
        let mut minimal = serde_json::Map::new();
        for k in KANBAN_CARD_TEXT {
            minimal.insert(k.into(), serde_json::json!(""));
        }
        minimal.insert(KANBAN_CARD_CHECKLIST.into(), serde_json::json!([[true, "x"]]));
        assert!(serde_json::from_value::<Card>(serde_json::Value::Object(minimal.clone())).is_ok(), "the shared fields are enough to open a card");
        for k in KANBAN_CARD_TEXT.into_iter().chain([KANBAN_CARD_CHECKLIST]) {
            let mut less = minimal.clone();
            less.remove(k);
            assert!(serde_json::from_value::<Card>(serde_json::Value::Object(less)).is_err(), "{k} is required by the app");
        }
        // Every field the app writes for a card is either in the shared list or optional.
        let full = serde_json::to_value(Card {
            uid: 1,
            number: Some(1),
            binned: Some("t".into()),
            deleted_by: Some("a".into()),
            deleted_by_id: Some("b".into()),
            from: Some("c".into()),
            ..Default::default()
        })
        .unwrap();
        for k in full.as_object().unwrap().keys() {
            let mut less = full.as_object().unwrap().clone();
            less.remove(k);
            let required = KANBAN_CARD_TEXT.contains(&k.as_str()) || k == KANBAN_CARD_CHECKLIST;
            assert_eq!(serde_json::from_value::<Card>(serde_json::Value::Object(less)).is_err(), required, "{k}");
        }
    }

    /// Card 148 step 2f (review L5): an old card (no id) and the same card after a tab gave it an
    /// id are the same card when number and content match; a different number is another card.
    #[test]
    fn the_uid_0_rule_is_the_shared_one() {
        let a = Card { title: "a".into(), number: Some(3), ..Default::default() };
        let b = Card { uid: 77, ..a.clone() };
        let c = Card { number: Some(4), ..b.clone() };
        let same = |x: &Card, y: &Card| starsheets_sync::clash::same_card(x.uid, y.uid, x.number, y.number, || same_text(x, y));
        assert!(same(&a, &b));
        assert!(!same(&a, &c));
    }
}

#[cfg(test)]
mod blank_board_tests {
    use super::*;

    /// Card 293 test 28: the board the server makes (`api/new?kind=board`) is today's new board.
    #[test]
    fn the_servers_blank_board_is_the_default_board() {
        let made: serde_json::Value = serde_json::from_str(starbase_templates::BLANK_BOARD).unwrap();
        assert_eq!(made, serde_json::to_value(Board::default()).unwrap());
        let read: Board = serde_json::from_str(starbase_templates::BLANK_BOARD).unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), starbase_templates::BLANK_BOARD);
    }
}
