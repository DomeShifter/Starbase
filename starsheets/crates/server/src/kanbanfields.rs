//! Card 595, part 1A: a Kanban board's own fields and the dates of its cards, on every save.
//!
//! - A save without the header [`HEADER`] comes from a tab (or tool) from before fields: it can't
//!   know what it leaves out, so the stored `fields` and every card's `values` stay.
//! - `made` and `changed` on a card are the server's: its clock, the signed-in person. What a save
//!   says about them is never read. A card from before them has no `made`, and never gets one.
//! - What a public link gives away has neither ([`for_public`]): they name people.
use std::collections::HashMap;

use serde::de::{IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value, json};
use starsheets_sync::boardfields::{FIELDS, STAMPS, VALUES, is_empty, same_values};
use starsheets_sync::clash::{KANBAN_CARD_CHECKLIST, KANBAN_CARD_TEXT};

use crate::kanbanbin::{BIN_FIELDS, cards_mut, number, uid};

/// Who saves, when, and whether they know fields.
pub struct Saver<'a> {
    pub now: &'a str,
    pub who: &'a str,
    pub who_id: &'a str,
    pub knows_fields: bool,
}

impl Saver<'_> {
    pub fn stamp(&self) -> Value {
        json!({"at": self.now, "by": self.who, "by_id": self.who_id})
    }
}

/// Where a card is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    /// By the column's id (card 536): a card in a renamed or moved one stayed where it was.
    Column(u64),
    Archive,
    Bin,
}

fn text(card: &Value) -> [&Value; 5] {
    let [title, description, label, due] = KANBAN_CARD_TEXT;
    [title, description, label, due, KANBAN_CARD_CHECKLIST].map(|k| card.get(k).unwrap_or(&Value::Null))
}

/// All a person or a newer version put on a card, for "is this really the same?": without its id,
/// its number and what the server writes itself; an empty value is no value.
pub fn whole(card: &Value) -> Value {
    let Some(card) = card.as_object() else { return card.clone() };
    let mut out = card.clone();
    out.retain(|k, _| k != "uid" && k != "number" && !STAMPS.contains(&k.as_str()) && !BIN_FIELDS.contains(&k.as_str()));
    if let Some(values) = out.get_mut(VALUES).and_then(Value::as_object_mut) {
        values.retain(|_, v| !is_empty(v));
    }
    if out.get(VALUES).is_some_and(is_empty) {
        out.remove(VALUES);
    }
    Value::Object(out)
}

fn list<'a>(board: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    board.get(key).and_then(Value::as_array).into_iter().flatten()
}

/// Every card in the columns and the archive, in the order of [`cards_mut`].
fn live(board: &Value) -> Vec<(&Value, Place)> {
    let columns = list(board, "columns")
        .zip(starsheets_sync::boardcolumns::of_board(board))
        .flat_map(|(c, id)| list(c, "cards").map(move |card| (card, Place::Column(id))));
    columns.chain(list(board, "archive").map(|card| (card, Place::Archive))).collect()
}

fn text_key(card: &Value) -> (Option<u64>, String) {
    (number(card), json!(text(card)).to_string())
}

/// For each card sent, the stored card it is: by its id; without one on either side by number and
/// text (the shared same-card rule); a card from before ids whose text was edited in the save that
/// gives it an id by its number, when only one card on each side can be meant. Each stored card once.
fn matches(stored: &[(&Value, Place)], sent: &[(&Value, Place)]) -> Vec<Option<usize>> {
    let (mut by_uid, mut by_text) = (HashMap::<u64, Vec<usize>>::new(), HashMap::<_, Vec<usize>>::new());
    for (i, (card, _)) in stored.iter().enumerate() {
        if uid(card) != 0 {
            by_uid.entry(uid(card)).or_default().push(i);
        }
        by_text.entry(text_key(card)).or_default().push(i);
    }
    let mut used = vec![false; stored.len()];
    let mut out: Vec<Option<usize>> = Vec::with_capacity(sent.len());
    for (card, place) in sent {
        let id = uid(card);
        let none = Vec::new();
        let same_id = by_uid.get(&id).filter(|_| id != 0);
        let could_be = same_id.or_else(|| by_text.get(&text_key(card))).unwrap_or(&none);
        let allowed = |i: &&usize| !used[**i] && (same_id.is_some() || id == 0 || uid(stored[**i].0) == 0);
        // Two copies of one card: a Bin row that was already there is itself; anything else, also a
        // card on its way to the Bin, is the live one before an old copy in the Bin.
        let likeness = |i: &&usize| {
            let (other, there) = stored[**i];
            let same_delete = *place == Place::Bin && there == Place::Bin && card.get("binned") == other.get("binned");
            (same_delete, there != Place::Bin, same_values(card.get(VALUES), other.get(VALUES)) && text(card) == text(other))
        };
        // The first of equals: `max_by_key` alone takes the last.
        let hit = could_be.iter().filter(allowed).rev().max_by_key(likeness).copied();
        if let Some(i) = hit {
            used[i] = true;
        }
        out.push(hit);
    }
    let mut old: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, (card, _)) in stored.iter().enumerate() {
        if let Some(n) = number(card).filter(|_| !used[i] && uid(card) == 0) {
            old.entry(n).or_default().push(i);
        }
    }
    let mut new: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, (card, _)) in sent.iter().enumerate() {
        if let Some(n) = number(card).filter(|_| out[i].is_none()) {
            new.entry(n).or_default().push(i);
        }
    }
    for (n, sent_at) in new {
        if let ([i], Some([was])) = (sent_at.as_slice(), old.get(&n).map(Vec::as_slice)) {
            out[*i] = Some(*was);
        }
    }
    out
}

/// What the save has to be changed to for one card.
struct Patch {
    values: Option<Value>,
    made: Option<Value>,
    changed: Option<Value>,
}

fn put(card: &mut Map<String, Value>, key: &str, value: Option<Value>) -> bool {
    if card.get(key) == value.as_ref() {
        return false;
    }
    match value {
        Some(v) => card.insert(key.into(), v),
        None => card.remove(key),
    };
    true
}

/// Goes over a save before the Bin's rules do: `old` is the stored board, `sent` the one sent,
/// `sent_bin` its Bin (taken out of it). True if anything in them was changed. Without a stored board
/// (a file just made, uploaded or copied) the dates that came with it stand, as its texts do.
pub fn settle(old: &Value, sent: &mut Value, sent_bin: &mut [Value], by: &Saver) -> bool {
    if !old.is_object() {
        return false;
    }
    let mut touched = false;
    if !by.knows_fields
        && let Some(board) = sent.as_object_mut()
    {
        touched |= put(board, FIELDS, old.get(FIELDS).cloned());
    }
    let patches: Vec<Patch> = {
        let mut stored = live(old);
        stored.extend(list(old, "bin").map(|c| (c, Place::Bin)));
        let mut cards = live(sent);
        cards.extend(sent_bin.iter().map(|c| (c, Place::Bin)));
        let found = matches(&stored, &cards);
        // A card without an id on the stored board that nothing sent can be matched to: one of the "new" cards may
        // be it. Then none of them gets a date that could be wrong.
        let unsure = stored.iter().enumerate().any(|(i, (c, there))| uid(c) == 0 && *there != Place::Bin && !found.contains(&Some(i)));
        cards
            .iter()
            .zip(&found)
            .map(|((card, place), found)| {
                let sent_values = card.get(VALUES).cloned();
                let Some((was, there)) = found.map(|i| stored[i]) else {
                    return Patch { values: sent_values, made: (!unsure).then(|| by.stamp()), changed: Some(by.stamp()) };
                };
                let values = if by.knows_fields { sent_values } else { was.get(VALUES).cloned() };
                let same = text(card) == text(was) && same_values(values.as_ref(), was.get(VALUES)) && there == *place;
                let changed = if same { was.get("changed").cloned() } else { Some(by.stamp()) };
                Patch { values, made: was.get("made").cloned(), changed }
            })
            .collect()
    };
    for (card, patch) in cards_mut(sent).into_iter().chain(sent_bin.iter_mut()).zip(patches) {
        let Some(card) = card.as_object_mut() else { continue };
        touched |= put(card, VALUES, patch.values);
        touched |= put(card, "made", patch.made);
        touched |= put(card, "changed", patch.changed);
    }
    touched
}

/// The kinds of fields whose values name nobody. Any other kind (a person, or one from a newer
/// version) stays out of what a public link gives away.
const NAMES_NOBODY: [&str; 7] = ["select", "multi", "text", "number", "date", "link", "tick"];

/// Why a file isn't given out: the status and a plain reason.
type Refused = (u16, &'static str);
/// A board with something in it that can't be read can't be cleaned, so nobody knows what it would give away.
pub const DAMAGED: Refused = (422, "This board can't be downloaded: the file is damaged. Ask its owner.");
const UNREAD: Refused = (500, "Couldn't read the file.");

/// What a value is, seen while reading past it: nothing of it is kept.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Text,
    List,
    /// An object with all the app needs to open a card (four texts and a checklist), or with a title and the
    /// date the server writes on a card in the Bin.
    Card,
    Other,
}

impl<'de> Deserialize<'de> for Look {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct See;
        impl<'de> Visitor<'de> for See {
            type Value = Look;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("any value")
            }
            fn visit_bool<E>(self, _: bool) -> Result<Look, E> {
                Ok(Look::Other)
            }
            fn visit_i64<E>(self, _: i64) -> Result<Look, E> {
                Ok(Look::Other)
            }
            fn visit_u64<E>(self, _: u64) -> Result<Look, E> {
                Ok(Look::Other)
            }
            fn visit_f64<E>(self, _: f64) -> Result<Look, E> {
                Ok(Look::Other)
            }
            fn visit_unit<E>(self) -> Result<Look, E> {
                Ok(Look::Other)
            }
            fn visit_str<E>(self, _: &str) -> Result<Look, E> {
                Ok(Look::Text)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Look, A::Error> {
                while a.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Look::List)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Look, A::Error> {
                let (mut has, mut titled, mut binned) = (0, false, false);
                while let Some(key) = a.next_key::<String>()? {
                    let wanted = if key == KANBAN_CARD_CHECKLIST { Look::List } else { Look::Text };
                    if key == BIN_FIELDS[0] {
                        binned = a.next_value::<Look>()? == Look::Text;
                    } else if wanted == Look::List || KANBAN_CARD_TEXT.contains(&key.as_str()) {
                        let right = a.next_value::<Look>()? == wanted;
                        has += usize::from(right);
                        titled |= right && key == KANBAN_CARD_TEXT[0];
                    } else {
                        a.next_value::<IgnoredAny>()?;
                    }
                }
                Ok(if has > KANBAN_CARD_TEXT.len() || (binned && titled) { Look::Card } else { Look::Other })
            }
        }
        d.deserialize_any(See)
    }
}

/// A list of cards: whether one of them is ours, and whether there is anything else in it.
#[derive(Clone, Copy, Default)]
struct Cards {
    ours: bool,
    others: bool,
}

impl<'de> Deserialize<'de> for Cards {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct See;
        impl<'de> Visitor<'de> for See {
            type Value = Cards;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a list of cards")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Cards, A::Error> {
                let mut out = Cards::default();
                while let Some(look) = a.next_element::<Look>()? {
                    out.ours |= look == Look::Card;
                    out.others |= look != Look::Card;
                }
                Ok(out)
            }
        }
        d.deserialize_seq(See)
    }
}

/// A key that is there, whatever it holds.
#[derive(Default)]
struct There(bool);

impl<'de> Deserialize<'de> for There {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        IgnoredAny::deserialize(d).map(|_| There(true))
    }
}

#[derive(Deserialize)]
struct ColumnShape {
    name: Look,
    #[serde(default)]
    limit: There,
    cards: Cards,
}

/// What is looked at in a file to know a board; all else is read past.
#[derive(Deserialize)]
struct Shape {
    columns: Vec<ColumnShape>,
    #[serde(default)]
    archive: Cards,
    #[serde(default)]
    bin: Cards,
    #[serde(default)]
    numbering: There,
    #[serde(default)]
    last_number: There,
}

impl Shape {
    /// The mark of our boards: a card as only this app writes it (title, description, label, due and a
    /// checklist, without which it opens no card). Without one: how its cards are numbered, or, on a board
    /// without any card, a `limit` on every column; the app always writes these. Another program's file with
    /// columns, cards or a "from" has none of it, and keeps all it has.
    fn is_ours(&self) -> bool {
        let all = || self.columns.iter().map(|c| c.cards).chain([self.archive, self.bin]);
        let bare = || !self.columns.is_empty() && self.columns.iter().all(|c| c.limit.0) && !all().any(|c| c.others);
        let numbered = self.numbering.0 && self.last_number.0;
        self.columns.iter().all(|c| c.name == Look::Text) && (all().any(|c| c.ours) || numbered || bare())
    }
}

/// Some editors put a byte order mark before the text.
const ORDER_MARK: &[u8] = b"\xef\xbb\xbf";

fn after_mark(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(ORDER_MARK).unwrap_or(bytes)
}

/// The names in a board's file that tell it, when it can't be read whole. The first three hold cards.
const MARKS: [&str; 12] = [
    "columns",
    "archive",
    "bin",
    KANBAN_CARD_TEXT[0],
    KANBAN_CARD_TEXT[1],
    KANBAN_CARD_TEXT[2],
    KANBAN_CARD_TEXT[3],
    KANBAN_CARD_CHECKLIST,
    "numbering",
    "last_number",
    BIN_FIELDS[0],
    BIN_FIELDS[1],
];

/// Whether a text has the names of a board in it, each as `"name":`. It needs a place for cards, and with it a
/// whole card, the numbering or a card in the Bin: a file with only some of these can be anybody's. Reads to where
/// that is clear and keeps nothing. Zeros are passed over: a text saved with two bytes a letter is full of them.
fn has_marks(mut text: impl std::io::BufRead) -> std::io::Result<bool> {
    enum At {
        Outside,
        Name,
        /// After a name's closing quote.
        Named(usize),
    }
    let mut seen = [false; MARKS.len()];
    let (mut at, mut name) = (At::Outside, Vec::with_capacity(16));
    loop {
        let piece = text.fill_buf()?;
        if piece.is_empty() {
            return Ok(false);
        }
        for b in piece.iter().copied().filter(|b| *b != 0) {
            at = match (at, b) {
                (was, b'"') => {
                    let mark = MARKS.iter().position(|m| m.as_bytes() == name).filter(|_| matches!(was, At::Name));
                    // If it closes no name, this quote may as well open the next text.
                    name.clear();
                    mark.map_or(At::Name, At::Named)
                }
                (At::Name, b'a'..=b'z' | b'_') if name.len() < 16 => {
                    name.push(b);
                    At::Name
                }
                (At::Named(i), b' ' | b'\t' | b'\r' | b'\n') => At::Named(i),
                (At::Named(i), b':') => {
                    seen[i] = true;
                    let [columns, archive, bin, title, description, label, due, checklist, numbering, last, binned, by] = seen;
                    let card = title && description && label && due && checklist;
                    if (columns || archive || bin) && (card || (numbering && last) || (binned && (by || checklist))) {
                        return Ok(true);
                    }
                    At::Outside
                }
                _ => At::Outside,
            };
        }
        let n = piece.len();
        text.consume(n);
    }
}

/// Whether the file can be a board at all: no bigger than `most`, and an object (after a byte order mark, of any kind). Reads its first bytes
/// only, and leaves it at its start.
pub fn may_be_board(mut file: &std::fs::File, most: u64) -> std::io::Result<bool> {
    use std::io::{Read, Seek};
    if file.metadata()?.len() > most {
        return Ok(false);
    }
    let mut start = [0; 512];
    let n = file.read(&mut start)?;
    file.rewind()?;
    Ok(start[..n].iter().find(|b| !b.is_ascii_whitespace() && !b"\0\xef\xbb\xbf\xfe\xff".contains(b)).is_none_or(|b| *b == b'{'))
}

/// [`for_public`] for a file with another kind's name: `None` when it isn't a board, and then its bytes
/// go out as they are. A visitor needs no account, so a big file that is no board is only read through,
/// with nothing of it kept in memory. Leaves the file at its start.
pub fn board_inside(file: &std::fs::File, most: u64) -> Result<Option<Vec<u8>>, Refused> {
    let kind = kind_of(file, most).map_err(|_| UNREAD)?;
    if kind == Kind::Another {
        return Ok(None);
    }
    let _turn = one_at_a_time();
    let bytes = read_all(file, most).map_err(|_| UNREAD)?;
    // It has the names of a board, but not its shape. If it can be read, a card where a board has them tells.
    if kind == Kind::Doubtful && serde_json::from_slice(after_mark(&bytes)).is_ok_and(|v| !has_a_card(&v)) {
        return Ok(None);
    }
    clean(bytes).map(Some)
}

#[derive(PartialEq)]
enum Kind {
    Board,
    Doubtful,
    Another,
}

/// Reads the file through, keeping nothing, and leaves it at its start.
fn kind_of(mut file: &std::fs::File, most: u64) -> std::io::Result<Kind> {
    use std::io::{BufReader, Read, Seek};
    if !may_be_board(file, most)? {
        return Ok(Kind::Another);
    }
    let mut start = Vec::new();
    file.take(ORDER_MARK.len() as u64).read_to_end(&mut start)?;
    if start != ORDER_MARK {
        file.rewind()?;
    }
    let shape = serde_json::from_reader::<_, Shape>(BufReader::with_capacity(1 << 16, file.take(most)));
    file.rewind()?;
    Ok(match shape {
        // Not read to its end: nobody knows what is in it.
        Err(e) if e.is_io() => return Err(e.into()),
        Ok(shape) if shape.is_ours() => Kind::Board,
        Ok(_) => Kind::Another,
        Err(_) => {
            let marks = has_marks(BufReader::with_capacity(1 << 16, file.take(most)))?;
            file.rewind()?;
            if marks { Kind::Doubtful } else { Kind::Another }
        }
    })
}

fn read_all(mut file: &std::fs::File, most: u64) -> std::io::Result<Vec<u8>> {
    use std::io::{Read, Seek};
    let mut bytes = Vec::new();
    file.take(most).read_to_end(&mut bytes)?;
    file.rewind()?;
    Ok(bytes)
}

/// Whether there is a card of ours in a place where a board has them.
fn has_a_card(board: &Value) -> bool {
    let columns = list(board, "columns").flat_map(|c| list(c, "cards"));
    let mut cards = columns.chain(list(board, "archive")).chain(list(board, "bin"));
    board.get("columns").is_some_and(Value::is_array) && cards.any(|c| Look::deserialize(c).is_ok_and(|l| l == Look::Card))
}

/// Building a big board takes several times its size in memory: one at a time. Who waits here has a place
/// in the queue of public reads, so there are never many.
pub(crate) fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A board as a public link gives it away: what the board shows, and no name. Out go the stamps on its
/// cards, what a stay in the Bin left on them, the values of person fields, the Bin, the list of cards deleted for good, and deleted fields and
/// tags with what cards still have of them. The archive goes along. A file that can't be read is refused
/// ([`DAMAGED`]).
pub fn for_public(bytes: Vec<u8>) -> Result<Vec<u8>, Refused> {
    // Nothing in it, nothing to build. A HEAD comes this way too: it reads nothing, and has no place in the
    // queue, so it may not wait here.
    if bytes.is_empty() {
        return Ok(bytes);
    }
    let _turn = one_at_a_time();
    clean(bytes)
}

fn clean(bytes: Vec<u8>) -> Result<Vec<u8>, Refused> {
    let mut board: Value = serde_json::from_slice(after_mark(&bytes)).map_err(|_| DAMAGED)?;
    let mut touched = false;
    let deleted = |v: &Value| v.get("deleted").is_some_and(|d| !is_empty(d));
    let mut gone = Vec::new();
    if let Some(fields) = board.get_mut(FIELDS).and_then(Value::as_array_mut) {
        let before = fields.len();
        fields.retain(|f| !deleted(f));
        touched |= fields.len() != before;
        for field in fields {
            let id = field.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
            if let Some(options) = field.get_mut("options").and_then(Value::as_array_mut) {
                gone.extend(options.iter().filter(|o| deleted(o)).map(|o| (id.clone(), o.get("id").cloned().unwrap_or_default())));
                options.retain(|o| !deleted(o));
            }
        }
        touched |= !gone.is_empty();
    }
    let nameless = |f: &&Value| f.get("kind").and_then(Value::as_str).is_some_and(|k| NAMES_NOBODY.contains(&k));
    let open: Vec<String> = list(&board, FIELDS).filter(nameless).filter_map(|f| f.get("id")?.as_str().map(str::to_string)).collect();
    let mut clean_card = |card: &mut Value| {
        let Some(card) = card.as_object_mut() else { return };
        for key in STAMPS.iter().chain(&BIN_FIELDS) {
            touched |= card.remove(*key).is_some();
        }
        if let Some(values) = card.get_mut(VALUES).and_then(Value::as_object_mut) {
            let before = values.len();
            let is_gone = |id: &str, tag: &Value| gone.iter().any(|(field, t)| field == id && t == tag);
            values.retain(|id, value| {
                if let Some(tags) = value.as_array_mut() {
                    let had = tags.len();
                    tags.retain(|t| !is_gone(id, t));
                    touched |= tags.len() != had;
                    if tags.is_empty() && had > 0 {
                        return false;
                    }
                }
                open.contains(id) && !is_gone(id, value)
            });
            touched |= values.len() != before;
        }
    };
    cards_mut(&mut board).into_iter().for_each(&mut clean_card);
    if let Some(board) = board.as_object_mut() {
        for key in ["bin", "gone"] {
            touched |= board.remove(key).is_some();
        }
    }
    if touched { serde_json::to_vec(&board).map_err(|_| DAMAGED) } else { Ok(bytes) }
}
