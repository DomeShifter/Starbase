//! Card 595, part 1B: a board's own fields and their tags as people set them up, and the tags on a
//! card. Everything is found by its id, never by its place: somebody else can change the board while
//! a window is open. What this version doesn't know is left as it is.

use std::collections::HashMap;

use serde_json::{Map, Value, json};
use starbase_design::ui::{LABEL_COLOURS, Tag, TagColour};
use starsheets_sync::boardfields::{FIELDS, VALUES, is_empty};

use super::fields::{deleted, fields, list, text};
use super::{Board, Card, new_uid};

/// What can be put in a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::home) enum Kind {
    /// One tag per card.
    Select,
    /// As many tags as you like.
    Multi,
    /// Made by a newer version: shown, not changed.
    Newer,
}

impl Kind {
    pub(in crate::home) fn words(self) -> &'static str {
        match self {
            Kind::Select => "Select",
            Kind::Multi => "Multi-select",
            Kind::Newer => "Needs a newer Starbase",
        }
    }
}

/// One tag of a field, deleted ones included.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::home) struct TagView {
    pub(in crate::home) id: String,
    pub(in crate::home) look: Tag,
    pub(in crate::home) deleted: bool,
}

/// One field that isn't deleted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::home) struct FieldView {
    pub(in crate::home) id: String,
    pub(in crate::home) name: String,
    pub(in crate::home) kind: Kind,
    /// Its tags show on the card's front.
    pub(in crate::home) front: bool,
    all: Vec<TagView>,
}

impl FieldView {
    /// The tags one can choose.
    pub(in crate::home) fn tags(&self) -> impl Iterator<Item = &TagView> {
        self.all.iter().filter(|t| !t.deleted)
    }

    /// The tags on this card, in the order they were put on it; without deleted ones.
    pub(in crate::home) fn on(&self, card: &Card) -> Vec<TagView> {
        if self.kind == Kind::Newer {
            return Vec::new();
        }
        let known = |id: &str| self.all.iter().find(|t| t.id == id).cloned();
        let unknown = |id: &str| TagView { id: id.into(), look: Tag { name: "Unknown tag".into(), ..Tag::default() }, deleted: false };
        held(card, &self.id).iter().filter_map(Value::as_str).map(|id| known(id).unwrap_or_else(|| unknown(id))).filter(|t| !t.deleted).collect()
    }
}

/// A field, or one of its tags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::home) struct At {
    pub(in crate::home) field: String,
    pub(in crate::home) tag: Option<String>,
}

impl At {
    pub(in crate::home) fn field(id: &str) -> Self {
        Self { field: id.into(), tag: None }
    }

    pub(in crate::home) fn tag(field: &str, tag: &str) -> Self {
        Self { field: field.into(), tag: Some(tag.into()) }
    }

    fn what(&self) -> &'static str {
        if self.tag.is_some() { "tag" } else { "field" }
    }
}

/// Something in "Deleted" that can come back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::home) struct Gone {
    pub(in crate::home) at: At,
    pub(in crate::home) name: String,
    /// The field a deleted tag belongs to.
    pub(in crate::home) of: Option<String>,
}

fn held<'a>(card: &'a Card, field: &str) -> &'a [Value] {
    list(card.extra.get(VALUES).and_then(|v| v.get(field)))
}

fn on(item: &Value, key: &str) -> bool {
    item.get(key) == Some(&Value::Bool(true))
}

fn tag_view(tag: &Value) -> TagView {
    let colour = match tag.get("colour") {
        None | Some(Value::Null) => TagColour::Automatic,
        Some(c) => c.as_u64().and_then(|i| usize::try_from(i).ok()).filter(|i| *i < LABEL_COLOURS.len()).map_or(TagColour::Plain, TagColour::Chosen),
    };
    TagView {
        id: text(tag, "id").into(),
        look: Tag { name: text(tag, "name").into(), colour, stand_out: on(tag, "stand_out") },
        deleted: deleted(tag),
    }
}

/// The board's fields in their order, without the deleted ones.
pub(in crate::home) fn live(board: &Board) -> Vec<FieldView> {
    let shown = fields(board).iter().filter(|f| !deleted(f) && !text(f, "id").is_empty());
    let view = |f: &Value| FieldView {
        id: text(f, "id").into(),
        name: text(f, "name").into(),
        kind: match text(f, "kind") {
            "select" => Kind::Select,
            "multi" => Kind::Multi,
            _ => Kind::Newer,
        },
        front: on(f, "front"),
        all: list(f.get("options")).iter().filter(|t| !text(t, "id").is_empty()).map(tag_view).collect(),
    };
    shown.map(view).collect()
}

/// Deleted fields, and deleted tags of fields that are there.
pub(in crate::home) fn gone(board: &Board) -> Vec<Gone> {
    let mut out = Vec::new();
    for field in fields(board).iter().filter(|f| !text(f, "id").is_empty()) {
        let (id, name) = (text(field, "id"), text(field, "name"));
        if deleted(field) {
            out.push(Gone { at: At::field(id), name: name.into(), of: None });
            continue;
        }
        for tag in list(field.get("options")).iter().filter(|t| deleted(t) && !text(t, "id").is_empty()) {
            out.push(Gone { at: At::tag(id, text(tag, "id")), name: text(tag, "name").into(), of: Some(name.into()) });
        }
    }
    out
}

/// On how many cards each tag of a field is (columns and archive).
pub(in crate::home) fn counts(board: &Board, field: &str) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    for card in cards(board) {
        for tag in held(card, field).iter().filter_map(Value::as_str) {
            *out.entry(tag.to_string()).or_default() += 1;
        }
    }
    out
}

/// How many cards have this tag, or have something in this field.
pub(in crate::home) fn cards_with(board: &Board, at: &At) -> usize {
    match &at.tag {
        Some(tag) => counts(board, &at.field).get(tag).copied().unwrap_or(0),
        None => cards(board).filter(|c| c.extra.get(VALUES).and_then(|v| v.get(&at.field)).is_some_and(|v| !is_empty(v))).count(),
    }
}

fn cards(board: &Board) -> impl Iterator<Item = &Card> {
    board.columns.iter().flat_map(|c| &c.cards).chain(&board.archive)
}

/// "9 cards"; empty for none.
pub(in crate::home) fn cards_words(n: usize) -> String {
    match n {
        0 => String::new(),
        1 => "1 card".into(),
        n => format!("{n} cards"),
    }
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The list this entry stands in.
fn siblings<'a>(board: &'a mut Board, at: &At) -> Option<&'a mut Vec<Value>> {
    let all = board.extra.get_mut(FIELDS)?.as_array_mut()?;
    if at.tag.is_none() {
        return Some(all);
    }
    let field = all.iter_mut().find(|f| text(f, "id") == at.field)?;
    field.get_mut("options")?.as_array_mut()
}

fn place(items: &[Value], at: &At) -> Option<usize> {
    let id = at.tag.as_deref().unwrap_or(&at.field);
    items.iter().position(|i| !id.is_empty() && text(i, "id") == id)
}

fn entry<'a>(board: &'a mut Board, at: &At) -> Option<&'a mut Map<String, Value>> {
    let items = siblings(board, at)?;
    let i = place(items, at)?;
    items[i].as_object_mut()
}

/// The name without the space around it, if it can be used next to `items`.
fn usable(items: &[Value], what: &str, name: &str, own: Option<usize>) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(format!("Give the {what} a name first."));
    }
    let taken = items.iter().enumerate().any(|(i, item)| Some(i) != own && !deleted(item) && same_name(text(item, "name"), name));
    if taken { Err(format!("There is already a {what} \u{201c}{name}\u{201d}.")) } else { Ok(name.to_string()) }
}

const NOT_NOW: &str = "This needs a newer Starbase. Nothing has been changed.";
const GONE: &str = "Somebody else took this away. Nothing has been changed.";

/// Makes a field; its id.
pub(in crate::home) fn add_field(board: &mut Board, name: &str, kind: Kind) -> Result<String, String> {
    let name = usable(fields(board), "field", name, None)?;
    let kind = match kind {
        Kind::Select => "select",
        Kind::Multi => "multi",
        Kind::Newer => return Err(NOT_NOW.into()),
    };
    let all = board.extra.entry(FIELDS).or_insert_with(|| json!([])).as_array_mut().ok_or(NOT_NOW)?;
    let id = new_uid().to_string();
    all.push(json!({"id": id, "name": name, "kind": kind, "front": true, "options": []}));
    Ok(id)
}

/// Makes a tag at the end of its field, without a colour; its id.
pub(in crate::home) fn add_tag(board: &mut Board, field: &str, name: &str) -> Result<String, String> {
    let known = live(board).into_iter().find(|f| f.id == field).ok_or(GONE)?;
    if known.kind == Kind::Newer {
        return Err(NOT_NOW.into());
    }
    let field = entry(board, &At::field(field)).ok_or(GONE)?;
    let tags = field.entry("options").or_insert_with(|| json!([])).as_array_mut().ok_or(NOT_NOW)?;
    let name = usable(tags, "tag", name, None)?;
    let id = new_uid().to_string();
    tags.push(json!({"id": id, "name": name, "colour": "none"}));
    Ok(id)
}

/// Gives a field or tag another name; whether that changed anything.
pub(in crate::home) fn rename(board: &mut Board, at: &At, name: &str) -> Result<bool, String> {
    let items = siblings(board, at).ok_or(GONE)?;
    let i = place(items, at).ok_or(GONE)?;
    let name = usable(items, at.what(), name, Some(i))?;
    if text(&items[i], "name") == name {
        return Ok(false);
    }
    let item = items[i].as_object_mut().ok_or(NOT_NOW)?;
    item.insert("name".into(), json!(name));
    Ok(true)
}

/// Shows a field's tags on the card's front, or not.
pub(in crate::home) fn set_front(board: &mut Board, field: &str, front: bool) -> bool {
    let Some(item) = entry(board, &At::field(field)) else { return false };
    set_flag(item, "front", front)
}

fn set_flag(item: &mut Map<String, Value>, key: &str, value: bool) -> bool {
    let was = item.get(key) == Some(&Value::Bool(true));
    if value {
        item.insert(key.into(), json!(true));
    } else {
        item.remove(key);
    }
    was != value
}

/// Colour and "Stand out" of a tag; its name stays.
pub(in crate::home) fn set_look(board: &mut Board, field: &str, tag: &str, look: &Tag) -> bool {
    let Some(item) = entry(board, &At::tag(field, tag)) else { return false };
    let was = tag_view(&Value::Object(item.clone())).look;
    if was.colour != look.colour {
        match look.colour {
            TagColour::Automatic => item.remove("colour"),
            TagColour::Plain => item.insert("colour".into(), json!("none")),
            TagColour::Chosen(i) => item.insert("colour".into(), json!(i)),
        };
    }
    set_flag(item, "stand_out", look.stand_out) || was.colour != look.colour
}

/// Moves a field or tag to before the `to`th one that is shown (as many as there are: to the end).
/// Deleted ones between them keep their place.
pub(in crate::home) fn move_to(board: &mut Board, at: &At, to: usize) -> bool {
    let Some(items) = siblings(board, at) else { return false };
    let Some(from) = place(items, at) else { return false };
    let shown: Vec<usize> = (0..items.len()).filter(|i| !deleted(&items[*i])).collect();
    let Some(own) = shown.iter().position(|i| *i == from) else { return false };
    if to == own || to == own + 1 || to > shown.len() {
        return false;
    }
    let before = if to < shown.len() { shown[to] } else { shown[shown.len() - 1] + 1 };
    let item = items.remove(from);
    items.insert(before - usize::from(before > from), item);
    true
}

/// Deletes a field or tag: it goes from every card's sight and waits under "Deleted".
pub(in crate::home) fn delete(board: &mut Board, at: &At, now: &str) -> bool {
    let Some(item) = entry(board, at) else { return false };
    item.insert("deleted".into(), json!(now));
    true
}

/// Brings a deleted field or tag back; not next to one of the same name.
pub(in crate::home) fn restore(board: &mut Board, at: &At) -> Result<(), String> {
    let items = siblings(board, at).ok_or(GONE)?;
    let i = place(items, at).ok_or(GONE)?;
    let name = text(&items[i], "name").to_string();
    if !name.trim().is_empty() {
        usable(items, at.what(), &name, Some(i)).map_err(|why| format!("{why} Rename that one first."))?;
    }
    items[i].as_object_mut().ok_or(NOT_NOW)?.remove("deleted");
    Ok(())
}

/// Ticks a tag on a card, or off again. A select holds one; a multi-select keeps the others, those
/// that don't show too.
pub(in crate::home) fn toggle(card: &mut Card, field: &FieldView, tag: &str) {
    if held(card, &field.id).iter().any(|t| t == tag) {
        take_off(card, &field.id, tag);
        return;
    }
    let mut tags = if field.kind == Kind::Multi { held(card, &field.id).to_vec() } else { Vec::new() };
    tags.push(json!(tag));
    put(card, &field.id, tags);
}

/// Takes one tag off a card.
pub(in crate::home) fn take_off(card: &mut Card, field: &str, tag: &str) {
    let tags = held(card, field).iter().filter(|t| *t != tag).cloned().collect();
    put(card, field, tags);
}

/// A card without values looks as one from before fields: no empty lists in the file.
fn put(card: &mut Card, field: &str, tags: Vec<Value>) {
    let values = card.extra.entry(VALUES).or_insert_with(|| json!({}));
    if !values.is_object() {
        *values = json!({});
    }
    let Some(values) = values.as_object_mut() else { return };
    if tags.is_empty() {
        values.remove(field);
    } else {
        values.insert(field.into(), Value::Array(tags));
    }
    if values.is_empty() {
        card.extra.remove(VALUES);
    }
}
