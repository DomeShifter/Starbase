//! Shared merge rules for two people saving the same file (card 174, step M1).
//!
//! Kanban and Notes both save the whole file with a version check; when someone else saved first the
//! tab merges three versions: `base` (what it last read or saved), `mine` (what it has now) and
//! `theirs` (what is on disk now). The rules here are the ones both apps follow, so a clash looks and
//! reads the same everywhere (spec card174-spec, "Phase 1 design"):
//! - nothing typed is lost: a same-line clash keeps both versions in a plain-text block naming the
//!   two people (`[Clash] Ben's version:` .. `[Clash] Ada's version:` .. `[Clash end]`);
//! - a single value both changed (title, label, due date, colour, column name): the saved value stays,
//!   mine goes into a `[Clash] Ada's title: ...` line at the end of the text;
//! - a tab never clashes with itself: a disk value equal to one this tab sent since its base
//!   ([`Sent`]) is "mine", so a retried or late save is a no-op;
//! - items are matched by their random id ([`same_item`]), so a re-sent add never doubles;
//! - an added card whose number is already used on disk is renumbered ([`renumber`]);
//! - ticked wins when two people disagree about a checklist row ([`merge_tick`]);
//! - a merge never rewrites the field being typed in ([`may_replace`]).
//!
//! The names are saver-neutral: the server returns who saved a version; when it cannot,
//! [`SOMEONE`] stands in.

use crate::textmerge::merge_lines_headed;
use std::collections::BTreeMap;

/// The name used when the server cannot say who saved a version.
pub const SOMEONE: &str = "Someone";
/// Seconds after the last key press before a merge may replace a field's text (focus rule).
pub const TYPING_PAUSE: f64 = 1.5;
/// Values remembered per field by [`Sent`]: older ones cannot still be in flight (one save in
/// flight per file per tab), so this only bounds memory.
const SENT_PER_FIELD: usize = 16;

/// Who saved the two versions being merged: this tab's person and the one whose save is on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Savers {
    pub mine: String,
    pub theirs: String,
}

impl Savers {
    /// Blank names become [`SOMEONE`].
    pub fn new(mine: &str, theirs: &str) -> Self {
        let name = |n: &str| if n.trim().is_empty() { SOMEONE.to_string() } else { n.trim().to_string() };
        Savers { mine: name(mine), theirs: name(theirs) }
    }
}

/// Heading line of one person's version inside a clash block.
pub fn version_head(name: &str) -> String {
    format!("[Clash] {name}'s version:")
}

/// The bar shown after a merge that wrote a clash block (same words in every app).
pub fn clash_bar(other: &str) -> String {
    format!("You and {other} changed the same line at the same time \u{00B7} both versions are in the note")
}

/// The bar part shown when an added card was renumbered.
pub fn renumber_bar(old: u64, new: u64) -> String {
    format!("card {old} is now {new}")
}

/// The own-write rule: every value this tab sent for each field since its base. A disk value found
/// here is this tab's own (a late or repeated landing), never someone else's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sent {
    fields: BTreeMap<String, Vec<String>>,
}

impl Sent {
    /// Remembers a value sent for `field` (key such as "card:42:title").
    pub fn record(&mut self, field: &str, value: &str) {
        let values = self.fields.entry(field.to_string()).or_default();
        if !values.iter().any(|v| v == value) {
            if values.len() == SENT_PER_FIELD {
                values.remove(0);
            }
            values.push(value.to_string());
        }
    }

    /// Whether `disk` is a value this tab itself sent for `field`.
    pub fn is_mine(&self, field: &str, disk: &str) -> bool {
        self.fields.get(field).is_some_and(|values| values.iter().any(|v| v == disk))
    }

    /// A save landed and its reply became the new base: nothing older can clash any more.
    pub fn rebase(&mut self) {
        self.fields.clear();
    }
}

/// Line-by-line merge of a free text (description, note body). A same-line clash keeps both
/// versions in a block naming the two people; returns the text and how many blocks were written.
pub fn merge_text(field: &str, base: &str, mine: &str, theirs: &str, sent: &Sent, savers: &Savers) -> (String, usize) {
    if theirs != base && sent.is_mine(field, theirs) {
        // Disk holds an earlier save of this tab: the newest typing (mine) wins, no clash.
        return (mine.to_string(), 0);
    }
    merge_lines_headed(base, mine, theirs, &version_head(&savers.theirs), &version_head(&savers.mine))
}

/// One value both may have changed. Returns the value to keep and, on a real clash, the line that
/// keeps mine: `[Clash] Ada's title: ...` (`label` is the field's plain name, e.g. "title").
pub fn merge_value(label: &str, field: &str, base: &str, mine: &str, theirs: &str, sent: &Sent, savers: &Savers) -> (String, Option<String>) {
    if mine == base || mine == theirs {
        (theirs.to_string(), None)
    } else if theirs == base || sent.is_mine(field, theirs) {
        (mine.to_string(), None)
    } else {
        (theirs.to_string(), Some(format!("[Clash] {}'s {label}: {mine}", savers.mine)))
    }
}

/// Adds clash lines at the end of a text, after a blank line.
pub fn append_notes(text: &mut String, notes: &[String]) {
    if notes.is_empty() {
        return;
    }
    if !text.is_empty() {
        text.push_str("\n\n");
    }
    text.push_str(&notes.join("\n"));
}

/// A checklist tick. With a base, the side that changed wins; a row with no base (both added it)
/// where the two disagree is ticked, so nobody loses work done.
pub fn merge_tick(base: Option<bool>, mine: bool, theirs: bool) -> bool {
    match base {
        Some(b) if mine == b => theirs,
        Some(b) if theirs == b => mine,
        _ => mine || theirs,
    }
}

/// The same item in two versions: by its random id when both have one, else (older files) by
/// `fallback` (position, number or text).
pub fn same_item(a_uid: u64, b_uid: u64, fallback: impl FnOnce() -> bool) -> bool {
    if a_uid != 0 && b_uid != 0 { a_uid == b_uid } else { fallback() }
}

/// Card 148 step 2f (review L5): the ONE "same Kanban card" rule, used by the app's merge and by
/// the server's Bin. Both ids set: the ids decide. Otherwise (a board from before ids, or a tab that
/// has just given an old card its id): the same number and the same content (`same_content`).
pub fn same_card(a_uid: u64, b_uid: u64, a_number: Option<u64>, b_number: Option<u64>, same_content: impl FnOnce() -> bool) -> bool {
    same_item(a_uid, b_uid, || a_number == b_number && same_content())
}

/// Card 148 step 2f (review N4): the fields every Kanban card must have, as the app's `Card`
/// requires them (a card without one can't be opened). The server's Bin check reads this list;
/// the app has a test that its `Card` needs exactly these, so the two stay in step.
pub const KANBAN_CARD_TEXT: [&str; 4] = ["title", "description", "label", "due"];
/// The checklist field (a list of `[done, text]` pairs), also required.
pub const KANBAN_CARD_CHECKLIST: &str = "checklist";

/// Card numbers: when the merged-in item's number is already used on disk by a different item, it
/// gets the highest number on disk + 1. `disk` lists (uid, number) of every item on disk. Returns the
/// new number, or `None` when it can keep its own.
pub fn renumber(uid: u64, number: u64, disk: &[(u64, u64)]) -> Option<u64> {
    let taken = disk.iter().any(|&(other, n)| n == number && !same_item(other, uid, || false));
    taken.then(|| disk.iter().map(|&(_, n)| n).max().unwrap_or(0) + 1)
}

/// The focus rule: a merge may replace a field's text only when the field has no focus and nobody
/// typed in it for [`TYPING_PAUSE`] seconds. `last_typed` and `now` are in seconds.
pub fn may_replace(focused: bool, last_typed: Option<f64>, now: f64) -> bool {
    !focused && last_typed.is_none_or(|t| now - t >= TYPING_PAUSE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::textmerge::CLASH_END;

    fn ada_ben() -> Savers {
        Savers::new("Ada", "Ben")
    }

    #[test]
    fn different_lines_combine_untold() {
        let (text, clashes) = merge_text("d", "one\ntwo", "ONE\ntwo", "one\nTWO", &Sent::default(), &ada_ben());
        assert_eq!((text.as_str(), clashes), ("ONE\nTWO", 0));
    }

    #[test]
    fn same_line_keeps_both_with_names() {
        let (text, clashes) = merge_text("d", "a\nb\nc", "a\nada\nc", "a\nben\nc", &Sent::default(), &ada_ben());
        assert_eq!(clashes, 1);
        assert_eq!(text, format!("a\n[Clash] Ben's version:\nben\n[Clash] Ada's version:\nada\n{CLASH_END}\nc"));
        assert_eq!(clash_bar("Ben"), "You and Ben changed the same line at the same time \u{00B7} both versions are in the note");
    }

    #[test]
    fn blank_names_become_someone() {
        let s = Savers::new(" ", "");
        assert_eq!((s.mine.as_str(), s.theirs.as_str()), (SOMEONE, SOMEONE));
    }

    #[test]
    fn own_late_save_is_not_a_clash() {
        // The tab sent "a\nfirst" which landed late; it has typed on to "a\nsecond".
        let mut sent = Sent::default();
        sent.record("d", "a\nfirst");
        let (text, clashes) = merge_text("d", "a\nb", "a\nsecond", "a\nfirst", &sent, &ada_ben());
        assert_eq!((text.as_str(), clashes), ("a\nsecond", 0));
        let (value, note) = merge_value(
            "title",
            "t",
            "Plan",
            "Plan B",
            "Plan A",
            &{
                let mut s = Sent::default();
                s.record("t", "Plan A");
                s
            },
            &ada_ben(),
        );
        assert_eq!((value.as_str(), note), ("Plan B", None));
    }

    #[test]
    fn repeated_landing_is_a_no_op() {
        let mut sent = Sent::default();
        sent.record("d", "x");
        sent.record("d", "x");
        assert_eq!(merge_text("d", "", "x", "x", &sent, &ada_ben()), ("x".to_string(), 0));
        sent.rebase();
        assert!(!sent.is_mine("d", "x"));
    }

    #[test]
    fn sent_is_bounded() {
        let mut sent = Sent::default();
        for i in 0..100 {
            sent.record("d", &i.to_string());
        }
        assert!(sent.is_mine("d", "99") && !sent.is_mine("d", "0"));
    }

    #[test]
    fn single_value_saved_one_stays_mine_in_a_note() {
        let (value, note) = merge_value("title", "t", "Plan", "Ada plan", "Ben plan", &Sent::default(), &ada_ben());
        assert_eq!(value, "Ben plan");
        assert_eq!(note.as_deref(), Some("[Clash] Ada's title: Ada plan"));
        let mut text = "notes".to_string();
        append_notes(&mut text, &[note.unwrap()]);
        assert_eq!(text, "notes\n\n[Clash] Ada's title: Ada plan");
        // Only one changed: that change, no note.
        assert_eq!(merge_value("title", "t", "Plan", "Plan", "Ben plan", &Sent::default(), &ada_ben()), ("Ben plan".into(), None));
        assert_eq!(merge_value("title", "t", "Plan", "Ada plan", "Plan", &Sent::default(), &ada_ben()), ("Ada plan".into(), None));
    }

    #[test]
    fn ticks() {
        // One side changed: that side wins (an untick by one person stays unticked).
        assert!(!merge_tick(Some(true), false, true));
        assert!(merge_tick(Some(false), false, true));
        // Both agree.
        assert!(merge_tick(Some(false), true, true));
        // No base, they disagree: ticked.
        assert!(merge_tick(None, true, false) && merge_tick(None, false, true));
        assert!(!merge_tick(None, false, false));
    }

    #[test]
    fn items_match_by_uid_else_fallback() {
        assert!(same_item(7, 7, || false));
        assert!(!same_item(7, 8, || true));
        assert!(same_item(0, 8, || true));
    }

    #[test]
    fn renumbers_only_a_taken_number() {
        let disk = [(1, 10), (2, 12)];
        assert_eq!(renumber(3, 12, &disk), Some(13));
        // Its own number on disk (a re-sent add): kept.
        assert_eq!(renumber(2, 12, &disk), None);
        assert_eq!(renumber(3, 14, &disk), None);
        assert_eq!(renumber_bar(12, 13), "card 12 is now 13");
    }

    #[test]
    fn focus_rule() {
        assert!(!may_replace(true, None, 10.0));
        assert!(!may_replace(false, Some(9.0), 10.0));
        assert!(may_replace(false, Some(8.5), 10.0));
        assert!(may_replace(false, None, 10.0));
    }
}
