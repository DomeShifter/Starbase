//! Card 595: a Kanban board's own fields, as the web app and the server both read them.
//!
//! The board lists its fields in `fields`; a card holds what was filled in, by the field's id, in
//! `values`; the server alone writes a card's `made` and `changed` (time and person). All of it is
//! read as plain JSON, so what a newer version wrote is kept as it is.
//!
//! A field: `id`, `name`, `kind` ("text", "number", "select", "multi", "date", "person", "tick",
//! "link"), `front` (true = shown on the card), `deleted` (time; without it the field is back, with
//! what cards hold in it) and, for tags, `options`. A tag: `id`, `name`, `colour`, `stand_out`
//! (true or absent), `deleted`. `colour` is absent (automatic), "none" (no colour) or 0 to 11. The
//! order of fields and of tags is their place in the list. A card's value of a tags field is a list
//! of tag ids, also when only one can be chosen.
use serde_json::{Map, Value};

/// A save that carries this header (value `1`) comes from a page or tool that knows fields. Without
/// it the server keeps the stored ones: a tab from before fields can't know what it leaves out.
pub const HEADER: &str = "X-Kanban-Fields";
/// The board's list of fields.
pub const FIELDS: &str = "fields";
/// What was filled in on a card, by field id.
pub const VALUES: &str = "values";
/// When and by whom a card was made and last changed: only the server's word counts.
pub const STAMPS: [&str; 2] = ["made", "changed"];

/// Nothing filled in: the same as no value at all.
pub fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        Value::Bool(_) | Value::Number(_) => false,
    }
}

fn filled(values: Option<&Value>) -> Option<&Value> {
    values.filter(|v| !is_empty(v))
}

/// The same value, where empty and absent are one.
pub fn same_value(a: Option<&Value>, b: Option<&Value>) -> bool {
    filled(a) == filled(b)
}

/// The same `values` of two cards.
pub fn same_values(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (Some(Value::Object(a)), Some(Value::Object(b))) => a.keys().chain(b.keys()).all(|k| same_value(a.get(k), b.get(k))),
        (Some(Value::Object(o)), other) | (other, Some(Value::Object(o))) => other.is_none_or(is_empty) && o.values().all(is_empty),
        _ => same_value(a, b),
    }
}

/// Everything else a card holds is equal too: its values and what a newer version wrote. The
/// server's stamps don't count: a stamp is not somebody's change.
pub fn same_extra(a: &Map<String, Value>, b: &Map<String, Value>) -> bool {
    let counts = |k: &&String| !STAMPS.contains(&k.as_str());
    a.keys().chain(b.keys()).filter(counts).all(|k| if k == VALUES { same_values(a.get(k), b.get(k)) } else { a.get(k) == b.get(k) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn empty_and_absent_are_one_and_stamps_do_not_count() {
        let card = |v: Value| v.as_object().cloned().unwrap_or_default();
        let none = card(json!({}));
        for same in [json!({"values": {}}), json!({"values": {"f": [], "g": "", "h": null}}), json!({"made": {"by": "ada"}, "changed": 1})] {
            assert!(same_extra(&none, &card(same.clone())) && same_extra(&card(same.clone()), &none), "{same}");
        }
        for other in
            [json!({"values": {"f": ["o"]}}), json!({"values": {"f": false}}), json!({"values": {"f": 0}}), json!({"later": 1}), json!({"values": 3})]
        {
            assert!(!same_extra(&none, &card(other.clone())) && !same_extra(&card(other.clone()), &none), "{other}");
        }
        assert!(!same_values(Some(&json!({"f": ["a"]})), Some(&json!({"f": ["b"]}))));
    }
}
