//! Card 595: a board's own fields (`fields`) and what cards hold in them (`values`) when two people
//! or our own tools change a board at once. Read as plain JSON: a kind this version doesn't know is
//! kept as it is.

use std::collections::HashMap;

use serde_json::{Map, Value, json};
use starsheets_sync::boardfields::{FIELDS, STAMPS, VALUES, is_empty, same_value};
use starsheets_sync::textmerge::{merge_lines, merge_seq};

use super::{Board, Card};

type Extra = Map<String, Value>;

/// The board's fields, deleted ones included.
pub(in crate::home) fn fields(board: &Board) -> &[Value] {
    list(board.extra.get(FIELDS))
}

pub(super) fn list(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

pub(super) fn text<'a>(item: &'a Value, key: &str) -> &'a str {
    item.get(key).and_then(Value::as_str).unwrap_or("")
}

fn by_id<'a>(items: &'a [Value], id: &str) -> Option<&'a Value> {
    items.iter().find(|item| !id.is_empty() && text(item, "id") == id)
}

pub(super) fn deleted(item: &Value) -> bool {
    item.get("deleted").is_some_and(|d| !is_empty(d))
}

/// The side that changed it; `None` when both did, differently.
fn changed_side<T: PartialEq>(base: T, mine: T, theirs: T) -> Option<T> {
    if mine == base || mine == theirs {
        Some(theirs)
    } else if theirs == base {
        Some(mine)
    } else {
        None
    }
}

/// Settings one by one. `clash` decides what both changed differently.
pub(super) fn merge_keys(base: &Extra, mine: &Extra, theirs: &Extra, mut clash: impl FnMut(&str, &Extra, &Extra, &Extra) -> Option<Value>) -> Extra {
    let mut out = theirs.clone();
    for key in theirs.keys().chain(mine.keys().filter(|k| !theirs.contains_key(*k))) {
        let value = match changed_side(base.get(key), mine.get(key), theirs.get(key)) {
            Some(value) => value.cloned(),
            None => clash(key, base, mine, theirs),
        };
        match value {
            Some(value) => out.insert(key.clone(), value),
            None => out.remove(key),
        };
    }
    out
}

/// What both changed and nobody can be asked about: the saved one stays.
pub(super) fn keep_theirs(key: &str, _: &Extra, _: &Extra, theirs: &Extra) -> Option<Value> {
    theirs.get(key).cloned()
}

/// Where the entries of the merged list `out` go: in my order when only I changed the order of the
/// ones all three have. Returns the indexes of `out` in their new order.
pub(super) fn merged_order<T: PartialEq>(base: &[T], mine: &[T], theirs: &[T], out: &[T]) -> Vec<usize> {
    let in_all = |x: &&T| base.contains(x) && mine.contains(x) && theirs.contains(x) && out.contains(x);
    let common = |items: &[T]| {
        let mut places: Vec<usize> = Vec::new();
        for place in items.iter().filter(in_all).filter_map(|x| out.iter().position(|o| o == x)) {
            if !places.contains(&place) {
                places.push(place);
            }
        }
        places
    };
    let (was, my, their) = (common(base), common(mine), common(theirs));
    let mut order: Vec<usize> = (0..out.len()).collect();
    if my != was && their == was {
        let mut next = my.iter();
        for slot in order.iter_mut().filter(|i| my.contains(i)) {
            *slot = next.next().copied().unwrap_or(*slot);
        }
    }
    order
}

/// Tags both people made under the same name: (field id, my tag's id) and the id of theirs that it
/// became. My cards, the open card and Undo go along.
#[derive(Default)]
pub(in crate::home) struct Folded(HashMap<(String, String), String>);

impl Folded {
    pub(in crate::home) fn apply(&self, card: &mut Card) {
        let Some(values) = card.extra.get_mut(VALUES).and_then(Value::as_object_mut).filter(|_| !self.0.is_empty()) else { return };
        for (field, value) in values.iter_mut() {
            let Some(tags) = value.as_array_mut() else { continue };
            let mut out: Vec<Value> = Vec::new();
            for tag in tags.drain(..) {
                let to = tag.as_str().and_then(|t| self.0.get(&(field.clone(), t.to_string())));
                let tag = to.map_or(tag, |t| json!(t));
                if !out.contains(&tag) {
                    out.push(tag);
                }
            }
            *tags = out;
        }
    }
}

/// Entries by their id: theirs, with my changes, and my new ones at the end. One that a side took
/// off the list for good is gone, unless the other side changed it meanwhile.
fn merge_items(base: &[Value], mine: &[Value], theirs: &[Value], one: &mut dyn FnMut(&Value, &Value, &Value) -> Value) -> Vec<Value> {
    let mut out = Vec::new();
    for item in theirs {
        let id = text(item, "id");
        match (by_id(base, id), by_id(mine, id)) {
            (was, Some(my)) => out.push(one(was.unwrap_or(&Value::Null), my, item)),
            (Some(was), None) if was == item => {}
            _ => out.push(item.clone()),
        }
    }
    let new = |item: &&Value| by_id(theirs, text(item, "id")).is_none() && !theirs.contains(item) && by_id(base, text(item, "id")) != Some(*item);
    out.extend(mine.iter().filter(new).cloned());
    let ids = |items: &[Value]| items.iter().map(|i| text(i, "id").to_string()).collect::<Vec<_>>();
    let order = merged_order(&ids(base), &ids(mine), &ids(theirs), &ids(&out));
    order.into_iter().filter_map(|i| out.get(i).cloned()).collect()
}

/// One field or tag: setting by setting. A name both gave: the saved one stays, mine is said.
fn merge_item(what: &str, base: &Value, mine: &Value, theirs: &Value, notes: &mut Vec<String>) -> Value {
    let none = Extra::new();
    let (Some(my), Some(their)) = (mine.as_object(), theirs.as_object()) else { return theirs.clone() };
    let was = base.as_object().unwrap_or(&none);
    Value::Object(merge_keys(was, my, their, |key, was, my, their| {
        if key == "name" {
            notes.push(format!(
                "Someone else renamed the {what} \u{201c}{}\u{201d} to \u{201c}{}\u{201d} at the same time as you. Your name \u{201c}{}\u{201d} was not used.",
                was.get(key).and_then(Value::as_str).unwrap_or(""),
                text(theirs, "name"),
                text(mine, "name")
            ));
        }
        keep_theirs(key, was, my, their)
    }))
}

/// Merges the two lists of fields, each with its tags.
pub(super) fn merge_fields(base: Option<&Value>, mine: Option<&Value>, theirs: Option<&Value>, notes: &mut Vec<String>) -> (Option<Value>, Folded) {
    let mut folded = Folded::default();
    let is_list = |v: Option<&Value>| v.is_none_or(Value::is_array);
    if let Some(side) = changed_side(base, mine, theirs) {
        return (side.cloned(), folded);
    }
    if !(is_list(base) && is_list(mine) && is_list(theirs)) {
        return (theirs.cloned(), folded);
    }
    let merged = merge_items(list(base), list(mine), list(theirs), &mut |was, my, their| {
        let mut field = merge_item("field", was, my, their, notes);
        let (was_tags, my_tags, their_tags) = (list(was.get("options")), list(my.get("options")), list(their.get("options")));
        // Both made a tag of the same name since the last common version: one tag.
        let name = |tag: &Value| text(tag, "name").trim().to_lowercase();
        let new = |tag: &&Value| by_id(was_tags, text(tag, "id")).is_none() && !deleted(tag);
        let mut kept: Vec<Value> = my_tags.to_vec();
        for tag in my_tags.iter().filter(new).filter(|t| by_id(their_tags, text(t, "id")).is_none()) {
            let twin = their_tags.iter().filter(new).find(|t| name(t) == name(tag) && by_id(my_tags, text(t, "id")).is_none());
            if let Some(twin) = twin {
                folded.0.insert((text(my, "id").into(), text(tag, "id").into()), text(twin, "id").into());
                kept.retain(|t| t != tag);
            }
        }
        let tags = merge_items(was_tags, &kept, their_tags, &mut |was, my, their| merge_item("tag", was, my, their, notes));
        if let Some(field) = field.as_object_mut()
            && (!tags.is_empty() || field.contains_key("options"))
        {
            field.insert("options".into(), Value::Array(tags));
        }
        field
    });
    (Some(Value::Array(merged)), folded)
}

/// I filled something in that somebody else deleted meanwhile: it stays with the card, unseen, and
/// that is said.
pub(super) fn say_deleted(old: &Card, card: &Card, before: &[Value], after: &[Value], notes: &mut Vec<String>) {
    let gone_since =
        |was: &[Value], now: &[Value], id: &str| by_id(now, id).filter(|i| deleted(i) && by_id(was, id).is_some_and(|w| !deleted(w))).cloned();
    let none = Extra::new();
    let values = |c: &Card| c.extra.get(VALUES).and_then(Value::as_object).unwrap_or(&none).clone();
    let was = values(old);
    for (id, value) in values(card).iter().filter(|(id, v)| !is_empty(v) && !same_value(was.get(*id), Some(v))) {
        let line = if let Some(field) = gone_since(before, after, id) {
            format!("Someone else deleted the field \u{201c}{}\u{201d}. Fields > Deleted brings it back.", text(&field, "name"))
        } else {
            let tags = |fields: &[Value]| by_id(fields, id).map(|f| list(f.get("options")).to_vec()).unwrap_or_default();
            let (then, now) = (tags(before), tags(after));
            let Some(tag) = list(Some(value)).iter().filter_map(Value::as_str).find_map(|t| gone_since(&then, &now, t)) else { continue };
            format!("Someone else deleted the tag \u{201c}{}\u{201d}. Fields > Deleted brings it back.", text(&tag, "name"))
        };
        if !notes.contains(&line) {
            notes.push(line);
        }
    }
}

/// A value as a person reads it: tags by name, never by id.
fn words(field: Option<&Value>, value: Option<&Value>) -> String {
    let options = list(field.and_then(|f| f.get("options")));
    let tag = |id: &Value| id.as_str().and_then(|id| by_id(options, id)).map_or("Unknown tag", |tag| text(tag, "name")).to_string();
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(tags)) => tags.iter().map(tag).collect::<Vec<_>>().join(", "),
        Some(v @ Value::Object(_)) if !text(v, "name").is_empty() => text(v, "name").to_string(),
        Some(other) => other.to_string(),
    }
}

/// Theirs, plus what I added, minus what I took off.
fn merge_tags(base: &[Value], mine: &[Value], theirs: &[Value]) -> Vec<Value> {
    let kept = theirs.iter().filter(|t| mine.contains(t) || !base.contains(t));
    let added = mine.iter().filter(|t| !base.contains(t) && !theirs.contains(t));
    kept.chain(added).cloned().collect()
}

/// What two people filled in on one card, field by field. A real clash keeps mine and writes theirs
/// into `notes` (the card's text), as for the label.
fn merge_values(base: Option<&Value>, mine: Option<&Value>, theirs: Option<&Value>, fields: &[Value], notes: &mut Vec<String>) -> Option<Value> {
    let none = Extra::new();
    let object = |v: Option<&Value>| match v {
        None | Some(Value::Null) => Some(none.clone()),
        Some(Value::Object(o)) => Some(o.clone()),
        Some(_) => None,
    };
    let (Some(was), Some(my), Some(their)) = (object(base), object(mine), object(theirs)) else {
        return changed_side(base, mine, theirs).unwrap_or(theirs).cloned();
    };
    let out = merge_keys(&was, &my, &their, |id, was, my, their| {
        let (w, m, t) = (was.get(id), my.get(id), their.get(id));
        if same_value(m, w) || same_value(m, t) {
            return t.cloned();
        }
        if same_value(t, w) {
            return m.cloned();
        }
        let field = by_id(fields, id);
        let is_tags = |v: Option<&Value>| v.is_none_or(|v| v.is_array() || v.is_null());
        match field.map_or("", |f| text(f, "kind")) {
            "multi" if is_tags(w) && is_tags(m) && is_tags(t) => Some(Value::Array(merge_tags(list(w), list(m), list(t)))),
            // Two states, no value being one of them: the side that changed it.
            "tick" => {
                let on = |v: Option<&Value>| v == Some(&Value::Bool(true));
                if on(m) == on(w) { t.cloned() } else { m.cloned() }
            }
            _ => {
                let name = field.map(|f| text(f, "name")).filter(|n| !n.is_empty()).unwrap_or("Field");
                notes.push(super::merge::clash_line(name, &words(field, m), &words(field, t)));
                m.cloned()
            }
        }
    });
    (!out.is_empty() || theirs.is_some()).then_some(Value::Object(out))
}

/// Everything on a card that has no box of its own in this version: values field by field, the rest
/// setting by setting. The server's stamps are always theirs.
pub(super) fn merge_extra(base: &Card, mine: &Card, theirs: &Card, fields: &[Value], notes: &mut Vec<String>) -> Extra {
    let plain = |card: &Card| {
        let mut extra = card.extra.clone();
        extra.retain(|k, _| k != VALUES && !STAMPS.contains(&k.as_str()));
        extra
    };
    let mut out = merge_keys(&plain(base), &plain(mine), &plain(theirs), keep_theirs);
    for key in STAMPS {
        if let Some(stamp) = theirs.extra.get(key) {
            out.insert(key.into(), stamp.clone());
        }
    }
    let of = |card: &Card| card.extra.get(VALUES).cloned();
    if let Some(values) = merge_values(of(base).as_ref(), of(mine).as_ref(), of(theirs).as_ref(), fields, notes) {
        out.insert(VALUES.into(), values);
    }
    out
}

/// Checklist items lined up by their text: a tick and a rename of another item both stay, and so do a tick and a move
/// of the same one. When both changed the same place: theirs, and any of mine they don't have. In the whole list, an item
/// that is there once and that one side took out or rewrote doesn't come back; of equal items none is taken out.
pub(in crate::home) fn merge_checklist(base: &[(bool, String)], mine: &[(bool, String)], theirs: &[(bool, String)]) -> (Vec<(bool, String)>, bool) {
    let only = |items: &[(bool, String)], text: &str| {
        let mut same = items.iter().filter(|x| x.1 == text);
        same.next().filter(|_| same.next().is_none()).map(|x| x.0)
    };
    // One item on all sides: its tick, as whoever changed it left it.
    let tick = |text: &str| match (only(base, text), only(mine, text), only(theirs, text)) {
        (Some(b), Some(m), Some(t)) => Some(if m == b { t } else { m }),
        _ => None,
    };
    let at = |items: &[(bool, String)], text: &str| items.iter().position(|x| x.1 == text);
    let count = |items: &[(bool, String)], item: &(bool, String)| items.iter().filter(|x| *x == item).count();
    let merged = merge_seq(
        base,
        mine,
        theirs,
        &|a, b| a.1 == b.1,
        &|a, b| a == b,
        &mut |b, m, t| (if m.0 == b.0 { t.0 } else { m.0 }, m.1.clone()),
        &mut |t, m, out| {
            out.extend_from_slice(t);
            out.extend(m.iter().enumerate().filter(|(i, item)| count(&m[..*i], item) >= count(t, item)).map(|(_, item)| item.clone()));
        },
    );
    let mut items: Vec<(bool, String)> = Vec::with_capacity(merged.items.len());
    for (on, text) in merged.items {
        let Some(ticked) = tick(&text) else {
            items.push((on, text));
            continue;
        };
        // One moved it while the other changed something there: it came out twice, and stays where it was moved to.
        if let Some(first) = at(&items, &text) {
            if at(mine, &text).max(at(theirs, &text)) <= at(base, &text) {
                continue;
            }
            items.remove(first);
        }
        items.push((ticked, text));
    }
    // One that a side took out or rewrote goes, if it is just as it was. Equal ones can't be told apart, so those all stay.
    let twice = |text: &str| [base, mine, theirs].iter().any(|side| side.iter().filter(|x| x.1 == text).count() > 1);
    let taken = |text: &str| at(mine, text).is_none() || at(theirs, text).is_none();
    items.retain(|item| !base.contains(item) || twice(&item.1) || !taken(&item.1));
    (items, merged.clashes > 0)
}

/// What an Undo leaves as it is because somebody else changed it too, by the names people see.
/// `out` is what [`take_back`] made of `now`.
pub(in crate::home) fn left_as_is(after: &Card, before: &Card, now: &Card, out: &Card, fields: &[Value]) -> Vec<String> {
    let mut left = Vec::new();
    let mut look = |name: &str, mine: bool, there: bool, back: bool| {
        if mine && there && !back {
            left.push(name.to_string());
        }
    };
    let texts = |c: &Card| [c.title.clone(), c.description.clone(), c.label.clone(), c.due.clone()];
    for (i, name) in ["Title", "Notes", "Label", "Due date"].into_iter().enumerate() {
        let (a, b, n, o) = (&texts(after)[i], &texts(before)[i], &texts(now)[i], &texts(out)[i]);
        look(name, a != b, n != b, o != n);
    }
    look("Checklist", after.checklist != before.checklist, now.checklist != before.checklist, out.checklist != now.checklist);
    let of = |card: &Card, id: &str| card.extra.get(VALUES).and_then(|v| v.get(id)).cloned();
    for field in fields.iter().filter(|f| text(f, "kind") != "multi" && !deleted(f)) {
        let id = text(field, "id");
        let (a, b, n, o) = (of(after, id), of(before, id), of(now, id), of(out, id));
        let differ = |x: &Option<Value>, y: &Option<Value>| !same_value(x.as_ref(), y.as_ref());
        look(text(field, "name"), differ(&a, &b), differ(&n, &b), differ(&o, &n));
    }
    left
}

/// Undo of what was done to a card: `after` is how I left it, `before` how I found it, `now` how it
/// is. Only what I changed and nobody has changed since goes back.
pub(in crate::home) fn take_back(after: &Card, before: &Card, now: &Card, fields: &[Value]) -> Card {
    let one = |a: &String, b: &String, n: &String| if n == a { b.clone() } else { n.clone() };
    let mut out = now.clone();
    out.title = one(&after.title, &before.title, &now.title);
    out.label = one(&after.label, &before.label, &now.label);
    out.due = one(&after.due, &before.due, &now.due);
    if let (description, 0) = merge_lines(&after.description, &before.description, &now.description) {
        out.description = description;
    }
    if now.checklist == after.checklist {
        out.checklist.clone_from(&before.checklist);
    } else if let (checklist, false) = merge_checklist(&after.checklist, &before.checklist, &now.checklist) {
        out.checklist = checklist;
    }
    let values = |card: &Card| card.extra.get(VALUES).and_then(Value::as_object).cloned().unwrap_or_default();
    let kept = merge_keys(&values(after), &values(before), &values(now), |id, after, before, now| {
        let (a, b, n) = (after.get(id), before.get(id), now.get(id));
        let multi = by_id(fields, id).is_some_and(|f| text(f, "kind") == "multi");
        if same_value(a, n) {
            b.cloned()
        } else if multi {
            Some(Value::Array(merge_tags(list(a), list(b), list(n))))
        } else {
            n.cloned()
        }
    });
    if kept.is_empty() {
        out.extra.remove(VALUES);
    } else {
        out.extra.insert(VALUES.into(), Value::Object(kept));
    }
    out
}

#[cfg(test)]
mod checklist_tests {
    use super::merge_checklist;

    /// An item that is there once and that one side took out or rewrote doesn't come back, whatever the other did beside it
    /// or with its place.
    #[test]
    fn checklist_an_item_taken_out_or_rewritten_does_not_come_back() {
        let shown = |items: Vec<(bool, String)>| items.iter().map(|i| format!("{}{}", if i.0 { "+" } else { "" }, i.1)).collect::<Vec<_>>().join(" ");
        let mut wrong = Vec::new();
        for (base, a, b, a_mine, b_mine) in [
            // Another one beside it.
            ("one mil", "one milk", "one mil bread", "one bread milk", "one milk bread"),
            ("one mil", "one", "one mil bread", "one bread", "one bread"),
            // Equal ones can't be told apart: none is taken out, so one may come back, but none is lost.
            // (The next row expected one milk. The test was wrong: equal ones are no longer cleared.)
            ("milk", "oat", "milk milk", "milk milk oat", "oat milk milk"),
            ("milk eggs +milk", "milk eggs", "milk eggs +milk bread", "milk eggs +milk bread", "milk eggs +milk bread"),
            ("+milk milk", "+milk", "+milk milk bread", "+milk milk bread", "+milk milk bread"),
            ("milk", "+milk milk", "", "+milk milk", "+milk milk"),
            ("a a b", "a b", "a b x", "a b x", "a b x"),
            // Ticking one is not taking it out.
            ("milk", "+milk milk", "+milk", "+milk milk", "+milk milk"),
            ("milk +milk", "+milk milk", "milk milk", "+milk milk", "+milk milk"),
            ("milk +milk", "+milk", "milk", "+milk", "+milk"),
            // Moved by the other.
            ("a b c", "x b c", "b c a", "x b c", "x b c"),
            ("a b c", "b c", "b c a", "b c", "b c"),
            // Rewritten by both, or ticked by one: both are kept.
            ("one mil", "one milk", "one mill", "one mill milk", "one milk mill"),
            ("one mil", "one milk", "one +mil", "one +mil milk", "one milk +mil"),
        ] {
            for (mine, theirs, want) in [(a, b, a_mine), (b, a, b_mine)] {
                let got = shown(merge_checklist(&rows(base), &rows(mine), &rows(theirs)).0);
                if got != want {
                    wrong.push(format!("{base} / {mine} / {theirs}: {got}, not {want}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    /// The same for any changes, also with equal items among them, ticked or not: of those none is lost.
    #[test]
    fn checklist_nothing_comes_back_and_nothing_new_is_lost() {
        let mut seed = 11u64;
        let mut die = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        for round in 0..40_000 {
            let base = rows(["a a b c d", "a +a b c d", "a b c d", "a +a b +b c"][round % 4]);
            // Every other four rounds nobody moves an item.
            let moves = round % 8 < 4;
            let mut taken = Vec::new();
            let (mut mine, mut theirs) = (base.clone(), base.clone());
            for (who, side) in [("m", &mut mine), ("t", &mut theirs)] {
                for step in 0..=die(3) {
                    let i = die(side.len());
                    match die(if moves { 6 } else { 5 }) {
                        0 => side[i].0 = !side[i].0,
                        1 => taken.push(std::mem::replace(&mut side[i].1, format!("{who}{step}"))),
                        2 => side.insert(i, (false, format!("{who}{step}"))),
                        3 => side.insert(i, (false, "a".into())),
                        4 if side.len() > 1 => taken.push(side.remove(i).1),
                        4 => {}
                        _ => {
                            let item = side.remove(i);
                            side.insert(die(side.len() + 1), item);
                        }
                    }
                }
            }
            let (got, _) = merge_checklist(&base, &mine, &theirs);
            let all = format!("round {round}: {base:?}: {mine:?} / {theirs:?} -> {got:?}");
            let named = |of: &[(bool, String)], text: &str| of.iter().filter(|i| i.1 == text).count();
            for x in base.iter().chain(&mine).chain(&theirs) {
                let (b, m, t, g) = (named(&base, &x.1), named(&mine, &x.1), named(&theirs, &x.1), named(&got, &x.1));
                if b.max(m).max(t) == 1 {
                    if b == 0 || m == t {
                        assert_eq!(g, m.max(t), "{x:?} is there as often as on both sides, {all}");
                    } else {
                        assert!(!base.contains(x) || !got.contains(x), "{x:?} came back, {all}");
                    }
                }
                let count = |of: &[(bool, String)]| of.iter().filter(|i| *i == x).count();
                assert!(base.contains(x) || count(&got) >= count(&mine).max(count(&theirs)), "{x:?} is new and lost, {all}");
                // One moved to where the other side added an equal one: the two are one (`merge_seq`).
                let least = if moves { m.min(t) } else { m.max(t) };
                assert!(taken.contains(&x.1) || g >= least, "{x:?} is lost, {all}");
            }
        }
    }

    fn rows(s: &str) -> Vec<(bool, String)> {
        s.split_whitespace().map(|w| (w.starts_with('+'), w.trim_start_matches('+').to_string())).collect()
    }

    #[test]
    fn kanban_a_checklist_item_dragged_by_one_and_ticked_by_the_other_is_there_once() {
        for (base, mine, theirs, want) in [
            ("a b c", "c a b", "a b +c", "+c a b"),
            ("a b c", "b c a", "+a b c", "b c +a"),
            ("a b c", "a +b c", "b a c", "+b a c"),
            ("a b c", "+a b c", "b c a", "b c +a"),
            ("a b c", "c x a b", "a b +c y", "+c x a b y"),
            // Moved by both.
            ("a b c d", "c a b d", "a b d c", "a b d c"),
            // Equal items are different items.
            ("a a b", "a a b", "a a +b", "a a +b"),
            ("a b", "+a b", "a +b", "+a +b"),
        ] {
            let (got, _) = merge_checklist(&rows(base), &rows(mine), &rows(theirs));
            assert_eq!(got, rows(want), "{base} / {mine} / {theirs}");
        }
    }

    #[test]
    fn kanban_no_checklist_item_is_lost_or_doubled_by_moves_and_ticks() {
        let mut seed = 7u64;
        let mut die = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        for round in 0..20_000 {
            let base = rows("a b c d e");
            let (mut mine, mut theirs) = (base.clone(), base.clone());
            for side in [&mut mine, &mut theirs] {
                for _ in 0..=die(3) {
                    let i = die(5);
                    if die(2) == 0 {
                        side[i].0 = true;
                    } else {
                        let item = side.remove(i);
                        side.insert(die(5), item);
                    }
                }
            }
            let (mut got, _) = merge_checklist(&base, &mine, &theirs);
            got.sort_by(|a, b| a.1.cmp(&b.1));
            let ticked = |t: &str| mine.iter().chain(&theirs).any(|x| x.0 && x.1 == t);
            let want: Vec<_> = base.iter().map(|x| (ticked(&x.1), x.1.clone())).collect();
            assert_eq!(got, want, "round {round}: {mine:?} / {theirs:?}");
        }
    }
}
