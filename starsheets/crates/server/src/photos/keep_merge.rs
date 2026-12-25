//! Duplicates > Keep adds the best details to the kept copy (card 260, slice 2).
//!
//! `POST /api/photos/duplicates/keep` `{keep, others: [ids, best-ranked first], choose: {field:
//! id}, etag}` writes the kept copy's XMP sidecar (never the picture), etag-checked, and records
//! what it wrote in `starbase-keep:DetailsAdded`; the client bins the others with the existing
//! bin only after this succeeded (a failed write = nothing binned; a crash between = a written
//! sidecar and no binned copies: harmless). `POST /api/photos/duplicates/undo` `{keep, etag,
//! keep_id}` takes that Keep's details out again (only when its record, tagged with the server-made
//! `keep_id` Keep returned, is still the newest), each field only if it still holds our value.
//! `{.., exact: true}` on Keep = an Exact group: every copy is proven byte-identical first.
//!
//! Rules (spec-260 section 4 with James's 5 Dec note): a missing detail is always filled; when
//! copies differ, the oldest / most complete value is picked: the earliest real taken date
//! (never a saved date), the most precise place (has altitude, then most decimals; within 50 m
//! is the same place), make + model over make only, the longest title/caption; labels are
//! joined. Ties go to the best-ranked copy (the kept copy first, then `others` in order). A
//! per-field choice from the client wins. The place moves like any other detail, also into a
//! folder shared with other people (James 2026-12-12).

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};

use axum::{body::Body, http::Response};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::edits::{Look, look};
use super::index::Side;
use super::sidecar::{self, Info, MAX_LABEL, MAX_LABELS, Merged, SetProp, WriteError};
use super::{decode, service, sidecar_meta};
use crate::{App, Shared, auth, blocking, error, send_json, sharing, store};

const EXIF: &str = "http://ns.adobe.com/exif/1.0/";
const TIFF: &str = "http://ns.adobe.com/tiff/1.0/";
const XMP: &str = "http://ns.adobe.com/xap/1.0/";
/// Starbase's own Keep record.
pub const KEEP: &str = "https://github.com/DomeShifter/Starbase/ns/keep/1.0/";
const CLASH: &str = "The details were changed somewhere else since you opened them.";
const NOT_ADDED: &str = "Couldn't add the details to the kept copy. Nothing was binned.";
/// The most copies one Keep reads.
pub(super) const MAX_COPIES: usize = 50;
/// How much of each copy is read for its EXIF.
pub(super) const MAX_READ: u64 = 32 << 20;

/// The details that count for one copy (sidecar first, then the file).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    /// A real taken date only (`YYYY-MM-DDTHH:MM:SS[+HH:MM]`).
    pub taken: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub alt: Option<f64>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub title: String,
    pub caption: String,
    pub labels: Vec<String>,
    /// Card 319 v3 S5 (review r887): the Info panel's other typed text.
    pub subject: String,
    pub copyright: String,
    pub artist: String,
    pub licence: String,
}

/// One copy: its file id, folder and details.
#[derive(Clone, Debug, Default)]
pub struct Dup {
    pub id: String,
    pub folder: String,
    pub d: Details,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Field {
    Date,
    Place,
    Camera,
    Title,
    Caption,
    Labels,
    /// Card 319 v3 S5a: people names moved from a binned copy (kept in the Keep record only).
    People,
    /// Card 319 v3 S5a: a binned copy's rating, when the kept copy has none (`xmp:Rating`).
    Rating,
    /// Card 319 v3 S5 (review r887): the Info panel's other typed text, moved like a title.
    Subject,
    Copyright,
    Artist,
    Licence,
}

/// The typed text fields (Info panel), in the order Keep names them.
pub const TEXTS: [Field; 6] = [Field::Title, Field::Caption, Field::Subject, Field::Copyright, Field::Artist, Field::Licence];

/// A typed text field's value in `d` (None: not a text field).
pub fn text(field: Field, d: &Details) -> Option<&str> {
    Some(match field {
        Field::Title => &d.title,
        Field::Caption => &d.caption,
        Field::Subject => &d.subject,
        Field::Copyright => &d.copyright,
        Field::Artist => &d.artist,
        Field::Licence => &d.licence,
        _ => return None,
    })
}

/// The sidecar's slot for a typed text field (None: not a text field).
fn info_text(field: Field, i: &mut Info) -> Option<&mut String> {
    Some(match field {
        Field::Title => &mut i.title,
        Field::Caption => &mut i.caption,
        Field::Subject => &mut i.subject,
        Field::Copyright => &mut i.copyright,
        Field::Artist => &mut i.artist,
        Field::Licence => &mut i.licence,
        _ => return None,
    })
}

impl Field {
    fn parse(s: &str) -> Option<Field> {
        serde_json::from_value(json!(s)).ok()
    }
}

/// One detail Keep adds or replaces.
#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    pub field: Field,
    /// The folder of the copy it came from.
    pub from: String,
    /// It replaced a value the kept copy had (rather than filling a gap).
    pub replaced: bool,
    /// Labels: how many were added.
    pub count: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// The kept copy's details after Keep.
    pub new: Details,
    pub added: Vec<Added>,
    /// Card 319 v3 S5a: people names to add (Field::People) and the rating to set (Field::Rating).
    pub people: Vec<String>,
    pub rating: Option<i32>,
    /// Card 368 S9: the kept copy's own date that a replaced date writes over (Info's "was").
    pub was_date: Option<String>,
}

// ---------------------------------------------------------------- the rules

// Card 368 S3b: how dates and places compare lives in the shared crate now, so the giver rule
// (`lookalike_arrive::arriving_all`) and this merge rank a value with one code.
use starbase_design::taken::{decimals, earlier, moment};
pub use starbase_design::taken::{metres, same_moment};

fn has(field: Field, d: &Details) -> bool {
    match field {
        Field::Date => d.taken.is_some(),
        Field::Place => d.lat.is_some() && d.lon.is_some(),
        Field::Camera => d.make.is_some() || d.model.is_some(),
        Field::Title | Field::Caption | Field::Subject | Field::Copyright | Field::Artist | Field::Licence => {
            text(field, d).is_some_and(|t| !t.trim().is_empty())
        }
        Field::Labels => !d.labels.is_empty(),
        Field::People | Field::Rating => false,
    }
}

/// `a` is a better value than `b` for `field` (strictly: ties stay with the earlier copy).
fn better(field: Field, a: &Details, b: &Details) -> bool {
    match field {
        Field::Date => {
            let (x, y) = (a.taken.as_deref().unwrap_or(""), b.taken.as_deref().unwrap_or(""));
            let zone = |s: &str| moment(s).and_then(|m| m.1).is_some();
            earlier(x, y) || (same_moment(x, y) && zone(x) && !zone(y))
        }
        Field::Place => {
            let score = |d: &Details| (d.alt.is_some(), decimals(d.lat.unwrap_or(0.0)) + decimals(d.lon.unwrap_or(0.0)));
            score(a) > score(b)
        }
        Field::Camera => {
            let score = |d: &Details| d.make.is_some() as u8 + d.model.is_some() as u8;
            score(a) > score(b)
        }
        Field::Title | Field::Caption | Field::Subject | Field::Copyright | Field::Artist | Field::Licence => {
            let n = |d: &Details| text(field, d).map_or(0, |t| t.chars().count());
            n(a) > n(b)
        }
        Field::Labels | Field::People | Field::Rating => false,
    }
}

/// Whether the kept copy's value and `pick` count as the same.
fn same(field: Field, kept: &Details, pick: &Details) -> bool {
    let low = |v: &Option<String>| v.as_deref().map(|s| s.trim().to_lowercase());
    match field {
        Field::Date => same_moment(kept.taken.as_deref().unwrap_or(""), pick.taken.as_deref().unwrap_or("")),
        Field::Place => metres((kept.lat.unwrap_or(0.0), kept.lon.unwrap_or(0.0)), (pick.lat.unwrap_or(0.0), pick.lon.unwrap_or(0.0))) <= 50.0,
        Field::Camera => low(&kept.make) == low(&pick.make) && low(&kept.model) == low(&pick.model),
        Field::Title | Field::Caption | Field::Subject | Field::Copyright | Field::Artist | Field::Licence => {
            text(field, kept).map(str::trim) == text(field, pick).map(str::trim)
        }
        Field::Labels | Field::People | Field::Rating => true,
    }
}

fn take(field: Field, into: &mut Details, from: &Details) {
    match field {
        Field::Date => into.taken = from.taken.clone(),
        Field::Place => (into.lat, into.lon, into.alt) = (from.lat, from.lon, from.alt),
        Field::Camera => (into.make, into.model) = (from.make.clone(), from.model.clone()),
        Field::Title => into.title = from.title.clone(),
        Field::Caption => into.caption = from.caption.clone(),
        Field::Subject => into.subject = from.subject.clone(),
        Field::Copyright => into.copyright = from.copyright.clone(),
        Field::Artist => into.artist = from.artist.clone(),
        Field::Licence => into.licence = from.licence.clone(),
        Field::Labels | Field::People | Field::Rating => {}
    }
}

/// What Keep does to the kept copy. `others` best-ranked first; `choose`: field → the copy id
/// whose value the person picked.
pub fn plan(kept: &Dup, others: &[Dup], choose: &HashMap<Field, String>) -> Plan {
    let mut p = Plan { new: kept.d.clone(), ..Plan::default() };
    let all: Vec<&Dup> = std::iter::once(kept).chain(others.iter()).collect();
    for field in [Field::Date, Field::Place, Field::Camera, Field::Title, Field::Caption] {
        let chosen = choose.get(&field).and_then(|id| all.iter().find(|c| &c.id == id)).filter(|c| has(field, &c.d));
        let pick = chosen.copied().or_else(|| {
            all.iter().copied().filter(|c| has(field, &c.d)).fold(None::<&Dup>, |best, c| match best {
                Some(b) if !better(field, &c.d, &b.d) => Some(b),
                _ => Some(c),
            })
        });
        let Some(pick) = pick else { continue };
        if pick.id == kept.id {
            continue;
        }
        let had = has(field, &kept.d);
        if had && same(field, &kept.d, &pick.d) {
            // The same moment: only a zone the kept copy lacks is added.
            let zone = |d: &Details| d.taken.as_deref().and_then(moment).and_then(|m| m.1).is_some();
            if field == Field::Date && !zone(&kept.d) && zone(&pick.d) {
                take(field, &mut p.new, &pick.d);
                p.added.push(Added { field, from: pick.folder.clone(), replaced: true, count: 1 });
            }
            continue;
        }
        take(field, &mut p.new, &pick.d);
        p.added.push(Added { field, from: pick.folder.clone(), replaced: had, count: 1 });
    }
    // Labels: all of them, the kept copy's first.
    let mut from: Option<String> = None;
    let mut n = 0;
    for c in others {
        for l in &c.d.labels {
            let l = l.trim();
            if l.is_empty() || l.chars().count() > MAX_LABEL || p.new.labels.len() >= MAX_LABELS {
                continue;
            }
            if !p.new.labels.iter().any(|k| k.eq_ignore_ascii_case(l)) {
                p.new.labels.push(l.to_string());
                from.get_or_insert_with(|| c.folder.clone());
                n += 1;
            }
        }
    }
    if let Some(from) = from {
        p.added.push(Added { field: Field::Labels, from, replaced: false, count: n });
    }
    p
}

/// "Added place, caption and 2 labels".
pub fn say(added: &[Added]) -> String {
    let words: Vec<String> = added
        .iter()
        .map(|a| match a.field {
            Field::Date => "date taken".into(),
            Field::Place => "place".into(),
            Field::Camera => "camera".into(),
            Field::Title => "title".into(),
            Field::Caption => "caption".into(),
            Field::Subject => "subject".into(),
            Field::Copyright => "copyright".into(),
            Field::Artist => "artist".into(),
            Field::Licence => "licence".into(),
            Field::Labels if a.count == 1 => "1 label".into(),
            Field::Labels => format!("{} labels", a.count),
            Field::People => "people tags".into(),
            Field::Rating => "rating".into(),
        })
        .collect();
    match words.len() {
        0 => String::new(),
        1 => format!("Added {}", words[0]),
        n => format!("Added {} and {}", words[..n - 1].join(", "), words[n - 1]),
    }
}

// ---------------------------------------------------------------- the sidecar

/// The record of one Keep, kept in the sidecar (a list: the last Keep is undone first).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// The server-made id of the Keep that wrote this record (returned as `keep_id`): Undo takes a
    /// record out only when it is the newest one AND carries the id sent (card 302 data review 3).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub fields: Vec<RecField>,
}

/// A new Keep id: 128 random bits, hex.
pub fn new_keep_id() -> String {
    format!("{:032x}", rand::random::<u128>())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecField {
    pub field: Field,
    /// The folder the value came from.
    pub from: String,
    /// Date, place, camera: each property we set, what it held before and what we wrote.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<RecProp>,
    /// Title, caption: before and after.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<String>,
    /// Labels: the ones added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecProp {
    /// `exif:GPSLatitude`.
    pub name: String,
    pub was: Option<String>,
    pub now: Option<String>,
}

fn props_of(field: Field) -> &'static [(&'static str, &'static str, &'static str)] {
    match field {
        Field::Date => &[(EXIF, "exif", "DateTimeOriginal")],
        Field::Place => {
            &[(EXIF, "exif", "GPSLatitude"), (EXIF, "exif", "GPSLongitude"), (EXIF, "exif", "GPSAltitude"), (EXIF, "exif", "GPSAltitudeRef")]
        }
        Field::Camera => &[(TIFF, "tiff", "Make"), (TIFF, "tiff", "Model")],
        Field::Rating => &[(XMP, "xmp", "Rating")],
        _ => &[],
    }
}

fn find_prop(name: &str) -> Option<(&'static str, &'static str, &'static str)> {
    [Field::Date, Field::Place, Field::Camera, Field::Rating].into_iter().flat_map(props_of).find(|(_, p, n)| format!("{p}:{n}") == name).copied()
}

/// An XMP GPS coordinate: `51,30.12345678N`.
fn coord(v: f64, pos: char, neg: char) -> String {
    let a = v.abs();
    let deg = a.trunc();
    let min = (a - deg) * 60.0;
    format!("{},{:.8}{}", deg as i64, min, if v < 0.0 { neg } else { pos })
}

/// The values to write for `field` from `d`, in [`props_of`] order.
fn values(field: Field, d: &Details) -> Vec<Option<String>> {
    match field {
        Field::Date => vec![d.taken.clone()],
        Field::Place => {
            let alt = d.alt.map(|a| format!("{}/100", (a.abs() * 100.0).round() as i64));
            let r = d.alt.map(|a| if a < 0.0 { "1".to_string() } else { "0".to_string() });
            vec![d.lat.map(|v| coord(v, 'N', 'S')), d.lon.map(|v| coord(v, 'E', 'W')), alt, r]
        }
        Field::Camera => vec![d.make.clone(), d.model.clone()],
        _ => vec![],
    }
}

/// Every Keep record in a sidecar (oldest first).
pub fn records(bytes: Option<&[u8]>) -> Vec<Record> {
    bytes.and_then(|b| sidecar::simple_value(b, KEEP, "DetailsAdded")).and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()
}

/// Card 319 v3 S5a: the people names Keep moved onto this copy (every record's, in order).
pub fn keep_people(bytes: Option<&[u8]>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in records(bytes).into_iter().flat_map(|r| r.fields).filter(|f| f.field == Field::People) {
        for n in f.labels {
            if !out.contains(&n) {
                out.push(n);
            }
        }
    }
    out
}

/// Tests only: the next write to this full path (a sidecar's picture, an albums file) fails.
#[cfg(test)]
pub(super) fn fail_write(path: &str) {
    FAIL_WRITE.lock().unwrap_or_else(|e| e.into_inner()).push(path.to_string());
}

#[cfg(test)]
static FAIL_WRITE: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// What the Info panel shows: each detail added and where from (the last record wins). Card 368
/// S9: a date that replaced the picture's own date also says what it was.
pub fn added_for_info(bytes: Option<&[u8]>) -> Value {
    let mut out = serde_json::Map::new();
    for r in records(bytes) {
        for f in r.fields {
            let mut j = json!({ "from": f.from });
            if let (Field::Date, Some(w)) = (f.field, &f.was) {
                j["was"] = json!(w);
            }
            out.insert(json!(f.field).as_str().unwrap_or("").to_string(), j);
        }
    }
    Value::Object(out)
}

fn apply_simple(bytes: Option<Vec<u8>>, set: &[SetProp]) -> Result<Option<Vec<u8>>, String> {
    Ok(match sidecar::set_simple(bytes.as_deref(), set)? {
        Merged::Same => bytes,
        Merged::Write(b) => Some(b),
        Merged::Delete => None,
    })
}

fn apply_info(bytes: Option<Vec<u8>>, info: &Info) -> Result<Option<Vec<u8>>, String> {
    Ok(match sidecar::merge_info(bytes.as_deref(), info)? {
        Merged::Same => bytes,
        Merged::Write(b) => Some(b),
        Merged::Delete => None,
    })
}

fn record_prop(list: Vec<Record>) -> SetProp {
    let value = (!list.is_empty()).then(|| serde_json::to_string(&list).unwrap_or_default());
    SetProp { ns: KEEP, prefix: "starbasekeep", name: "DetailsAdded", value }
}

/// The kept copy's new sidecar for `plan` (None: no change), with its Keep record (id `id`) added.
pub fn keep_bytes(old: Option<&[u8]>, plan: &Plan, id: &str) -> Result<Option<Vec<u8>>, String> {
    if plan.added.is_empty() {
        return Ok(None);
    }
    let mut rec = Record { id: id.to_string(), ..Record::default() };
    let mut set = Vec::new();
    let mut info = old.map(sidecar::read_info).unwrap_or_default();
    let info_was = info.clone();
    for a in &plan.added {
        let mut f = RecField { field: a.field, from: a.from.clone(), props: vec![], was: None, now: None, labels: vec![] };
        // Card 368 S9: a replaced date keeps the date it replaced, for Info ("was 3 Jun 2019").
        if a.field == Field::Date && a.replaced {
            f.was.clone_from(&plan.was_date);
        }
        match a.field {
            Field::Date | Field::Place | Field::Camera | Field::Rating => {
                let vals = if a.field == Field::Rating { vec![plan.rating.map(|r| r.to_string())] } else { values(a.field, &plan.new) };
                for (&(ns, prefix, name), now) in props_of(a.field).iter().zip(vals) {
                    let was = old.and_then(|b| sidecar::simple_value(b, ns, name));
                    f.props.push(RecProp { name: format!("{prefix}:{name}"), was, now: now.clone() });
                    set.push(SetProp { ns, prefix, name, value: now });
                }
            }
            Field::Title | Field::Caption | Field::Subject | Field::Copyright | Field::Artist | Field::Licence => {
                let now = text(a.field, &plan.new).unwrap_or_default().to_string();
                if let Some(slot) = info_text(a.field, &mut info) {
                    (f.was, f.now) = (Some(slot.clone()), Some(now.clone()));
                    *slot = now;
                }
            }
            Field::Labels => {
                f.labels = plan.new.labels.iter().filter(|l| !info.labels.iter().any(|k| k.eq_ignore_ascii_case(l))).cloned().collect();
                info.labels.extend(f.labels.iter().cloned());
            }
            Field::People => f.labels = plan.people.clone(),
        }
        rec.fields.push(f);
    }
    let mut list = records(old);
    list.push(rec);
    set.push(record_prop(list));
    let mut out = apply_simple(old.map(<[u8]>::to_vec), &set)?;
    if info != info_was {
        out = apply_info(out, &info.cleaned()?)?;
    }
    Ok(out)
}

/// The sidecar with the last Keep taken out: (new bytes, fields put back, fields left because
/// they were changed since). None when there is nothing to undo: no record, or the newest record
/// is not the one Keep `id` wrote (an earlier Keep, or someone else's), so nothing is touched.
pub type UndoParts = (Option<Vec<u8>>, Vec<Field>, Vec<Field>);

pub fn undo_bytes(cur: Option<&[u8]>, id: &str) -> Result<Option<UndoParts>, String> {
    let mut list = records(cur);
    if id.is_empty() || list.last().is_none_or(|r| r.id != id) {
        return Ok(None);
    }
    let Some(rec) = list.pop() else { return Ok(None) };
    let (mut back, mut left) = (Vec::new(), Vec::new());
    let mut set = Vec::new();
    let mut info = cur.map(sidecar::read_info).unwrap_or_default();
    let info_was = info.clone();
    for f in &rec.fields {
        match f.field {
            Field::Date | Field::Place | Field::Camera | Field::Rating => {
                let ours = f
                    .props
                    .iter()
                    .all(|p| find_prop(&p.name).is_some_and(|(ns, _, name)| cur.and_then(|b| sidecar::simple_value(b, ns, name)) == p.now));
                if !ours {
                    left.push(f.field);
                    continue;
                }
                for p in &f.props {
                    if let Some((ns, prefix, name)) = find_prop(&p.name) {
                        set.push(SetProp { ns, prefix, name, value: p.was.clone() });
                    }
                }
                back.push(f.field);
            }
            Field::Title | Field::Caption | Field::Subject | Field::Copyright | Field::Artist | Field::Licence => {
                let Some(slot) = info_text(f.field, &mut info) else { continue };
                if Some(&*slot) != f.now.as_ref() {
                    left.push(f.field);
                    continue;
                }
                *slot = f.was.clone().unwrap_or_default();
                back.push(f.field);
            }
            Field::Labels => {
                info.labels.retain(|l| !f.labels.iter().any(|k| k.eq_ignore_ascii_case(l)));
                back.push(f.field);
            }
            // The names live in the record itself: taking it out takes them out.
            Field::People => back.push(f.field),
        }
    }
    set.push(record_prop(list));
    let mut out = apply_simple(cur.map(<[u8]>::to_vec), &set)?;
    if info != info_was {
        out = apply_info(out, &info.cleaned()?)?;
    }
    Ok(Some((out, back, left)))
}

// ---------------------------------------------------------------- the routes

pub(super) async fn route(app: &Shared, m: &str, what: &str, me: Option<auth::User>, body: &[u8]) -> Response<Body> {
    if m != "POST" {
        return error(405, "use POST");
    }
    if app.auth && me.is_none() {
        return error(401, "sign in first");
    }
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    // Card 319 v3 S4: the v3 Look-alikes body (`bin` + `chosen`, no `keep`); the old body below is unchanged.
    // Card 319 S9: the same body for an Exact copies group (`exact{key, stamp, offset,
    // hidden_offset}` instead of `lookalike`); every copy it bins also gets the byte proof.
    if what == "keep" && v["bin"].is_array() && (v["lookalike"].is_object() || v["exact"].is_object()) {
        if v["lookalike"].is_object() && v["exact"].is_object() {
            return error(400, "Say which group.");
        }
        let done = blocking(app, move |a| keep_v3(a, me.as_ref(), &v)).await.unwrap_or_else(|| Err(error(500, "server error")));
        return done.map_or_else(|r| r, |reply| send_json(&reply, 200));
    }
    let Some(keep) = v["keep"].as_str().map(str::to_string) else {
        // Card 319 v3 S5a: Undo of a v3 Keep (no `keep`; the server's own record by `keep_id`).
        // Decided from the one `keep` read above, so the body-id census stays honest
        // (`drives_sweep_tests::every_body_id_read_is_counted`); undo reads ids only from its record, via look().
        // Card 319 S9: also with no `keep_id` (a Keep that moved nothing): its `binned` come back.
        if what == "undo" && (v["keep_id"].is_string() || v["binned"].is_array()) {
            let done = blocking(app, move |a| moves::undo(a, me.as_ref(), &v)).await.unwrap_or_else(|| Err(error(500, "server error")));
            return done.map_or_else(|r| r, |(reply, _)| send_json(&reply, 200));
        }
        return error(400, "Say which copy to keep.");
    };
    let what = what.to_string();
    let done = blocking(app, move |a| {
        // Card 319 S8: the old Look-alikes Keep (a `keep` + `others` body, stamped or not) is gone: the
        // page sends the v3 body above. An Exact-copies group still gets the server's own byte proof
        // (a stale tab's `keep`); anything else bins nothing and says to reload.
        match what.as_str() {
            "undo" => undo_now(a, me.as_ref(), &keep, &v),
            "preview" => preview_now(a, me.as_ref(), &keep, &v).map(|r| (r, None)),
            // An Exact group gets the server's byte proof whether or not the client says `exact` (L1).
            _ if v["exact"] == true || super::dups_keep::exact_group(a, me.as_ref(), &keep, &v) => {
                super::dups_keep::keep_exact(a, me.as_ref(), &keep, &v)
            }
            _ => Err(send_json(&json!({"error": super::lookalike_keep::RELOAD, "reload": true}), 409)),
        }
    })
    .await
    .unwrap_or_else(|| Err(error(500, "server error")));
    let (reply, saved) = match done {
        Ok(d) => d,
        Err(r) => return r,
    };
    // The index keeps the sidecar's stat and its date, place and camera (card 260 slice 1).
    if let Some((path, side)) = saved {
        let app2 = app.clone();
        let _ =
            crate::lockstat::spawn_blocking(move || service(&app2.store).filter(|s| s.covers(&path)).and_then(|s| s.edits_saved(&path, &side))).await;
    }
    send_json(&reply, 200)
}

pub(super) type Done = Result<(Value, Option<(String, Side)>), Response<Body>>;

#[path = "keep_moves.rs"]
mod moves;
pub use moves::undo_file;

#[path = "keep_fill.rs"]
mod fill;

/// What the picture itself records (a real taken date only). None: the picture could not be
/// opened or read, which is "not known", never "it records nothing" (card 368 S4a-1).
fn exif_of(l: &Look) -> Option<decode::Meta> {
    let mut f = l.file.as_ref()?.try_clone().ok()?;
    f.seek(SeekFrom::Start(0)).ok()?;
    let mut buf = Vec::new();
    (&mut f).take(MAX_READ).read_to_end(&mut buf).ok()?;
    Some(decode::exif_meta_real(&buf))
}

/// A copy's details: its sidecar first, then the file's EXIF (a real taken date only). A
/// picture that can't be read counts as recording nothing here (today's Keep).
fn copy_of(l: &Look, id: &str) -> Dup {
    copy_with(l, id, &exif_of(l).unwrap_or_default())
}

/// [`copy_of`] with the picture's own details already read ([`exif_of`]).
fn copy_with(l: &Look, id: &str, meta: &decode::Meta) -> Dup {
    let side = l.bytes();
    let m = side.map(sidecar_meta::read).unwrap_or_default().apply(meta);
    let info = side.map(sidecar::read_info).unwrap_or_default();
    Dup {
        id: id.to_string(),
        folder: store::parent_of(&l.path),
        d: Details {
            taken: m.taken,
            lat: m.lat,
            lon: m.lon,
            alt: m.alt,
            make: m.make,
            model: m.model,
            title: info.title,
            caption: info.caption,
            labels: info.labels,
            subject: info.subject,
            copyright: info.copyright,
            artist: info.artist,
            licence: info.licence,
        },
    }
}

/// The kept copy, checked: editable, a readable sidecar, the etag the client read with.
fn kept_look(a: &App, me: Option<&auth::User>, keep: &str, v: &Value) -> Result<Look, Response<Body>> {
    let l = look(a, me, keep)?;
    if !l.may_edit || l.read_only.is_some() {
        return Err(error(403, "You can only view the copy to keep, so details can't be added to it."));
    }
    if l.disk.is_err() {
        return Err(error(409, &format!("Its sidecar ({}) can't be read, so nothing was changed.", l.side_name)));
    }
    if let Some(want) = v["etag"].as_str()
        && want != l.etag()
    {
        return Err(send_json(&json!({"error": CLASH, "etag": l.etag()}), 409));
    }
    Ok(l)
}

fn details_json(d: &Details) -> Value {
    let place = d.lat.zip(d.lon).map(|(lat, lon)| super::albums::place_name_cached(lat, lon));
    json!({"taken": d.taken, "lat": d.lat, "lon": d.lon, "alt": d.alt, "place": place, "make": d.make, "model": d.model,
        "title": d.title, "caption": d.caption, "labels": d.labels})
}

/// When the copy's file was last saved (`YYYY-MM-DDTHH:MM:SS`, UTC): Compare details names it
/// for a copy with no taken date ("Not offered: … that's when it was saved, not taken").
fn saved_of(l: &Look) -> Option<String> {
    let t = l.file.as_ref()?.metadata().ok()?.modified().ok()?;
    Some(chrono::DateTime::<chrono::Utc>::from(t).format("%Y-%m-%dT%H:%M:%S").to_string())
}

/// What Keep would do, written nowhere (card 260 slice 3: the summary line and Compare details).
/// Same body as Keep. Copies that can't be binned are left out, as Keep would refuse them.
fn preview_now(a: &App, me: Option<&auth::User>, keep: &str, v: &Value) -> Result<Value, Response<Body>> {
    let l = look(a, me, keep)?;
    let kept = copy_of(&l, keep);
    let why = if !l.may_edit || l.read_only.is_some() {
        Some("the best copy is in a view-only folder".to_string())
    } else if l.disk.is_err() {
        Some(format!("its sidecar ({}) can't be read", l.side_name))
    } else {
        None
    };
    let mut copies = vec![json!({"id": keep, "folder": kept.folder, "d": details_json(&kept.d), "saved": saved_of(&l)})];
    let mut others = Vec::new();
    for id in v["others"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|id| *id != keep).take(MAX_COPIES) {
        let Ok(o) = look(a, me, id) else { continue };
        if !o.may_edit || o.read_only.is_some() {
            continue;
        }
        let d = copy_of(&o, id);
        copies.push(json!({"id": id, "folder": d.folder, "d": details_json(&d.d), "saved": saved_of(&o)}));
        others.push(d);
    }
    // Card 319 S0: the details line must describe EVERY copy of the group, ticked or not, so the
    // page names the unticked ones in `also`. They only describe (`all`); the plan never reads them.
    let mut all = vec![json!({"id": keep, "folder": kept.folder, "d": details_json(&kept.d)})];
    let mut unread = 0usize;
    let named = v["others"].as_array().into_iter().flatten().chain(v["also"].as_array().into_iter().flatten());
    for id in named.filter_map(Value::as_str).filter(|id| *id != keep).take(MAX_COPIES) {
        match look(a, me, id) {
            Ok(o) => {
                let d = copy_of(&o, id);
                all.push(json!({"id": id, "folder": d.folder, "d": details_json(&d.d)}));
            }
            Err(_) => unread += 1,
        }
    }
    let choose: HashMap<Field, String> =
        v["choose"].as_object().into_iter().flatten().filter_map(|(k, id)| Some((Field::parse(k)?, id.as_str()?.to_string()))).collect();
    let p = if why.is_none() && !others.is_empty() { plan(&kept, &others, &choose) } else { Plan { new: kept.d.clone(), ..Plan::default() } };
    let added: Vec<Value> = p.added.iter().map(|x| json!({"field": x.field, "from": x.from, "replaced": x.replaced, "count": x.count})).collect();
    Ok(json!({"copies": copies, "all": all, "unread": unread, "new": details_json(&p.new), "added": added, "say": say(&p.added),
        "etag": l.etag(), "writable": why.is_none(), "reason": why}))
}

/// Writes `out` as the kept copy's sidecar (checked against the stat it was read with).
fn write(l: &Look, out: Option<Vec<u8>>) -> Result<(String, Side), Response<Body>> {
    let fail = |e: WriteError| match e {
        WriteError::Changed => send_json(&json!({"error": NOT_ADDED, "etag": l.etag()}), 409),
        WriteError::Io(e) => error(500, &format!("{NOT_ADDED} ({e})")),
    };
    let stat = match &out {
        Some(b) => Some(l.dir.write(&l.side_name, b, l.stat()).map_err(fail)?),
        None => {
            if let Some(s) = l.stat() {
                l.dir.remove(&l.side_name, s).map_err(fail)?;
            }
            None
        }
    };
    let b = out.as_deref();
    let edits = b.and_then(|b| sidecar::read(b).ok()).map(|p| p.edits).unwrap_or_default();
    let side = Side {
        edits: sidecar::edits_hash(&edits),
        stat,
        labels: b.and_then(sidecar::labels_of),
        over: b.map(sidecar_meta::read).unwrap_or_default(),
    };
    Ok((sidecar::etag(b), side))
}

/// Puts copy `id` in the bin through the store's own Bin (as the Files bin does).
fn bin_one(a: &App, id: &str) -> Result<Value, String> {
    let p = ["files".to_string(), id.to_string()];
    match a.store.route("DELETE", &p, &HashMap::new(), &store::Caller::default(), None, &[]) {
        Ok(store::Reply::Json(v, 200)) => Ok(json!({"id": id, "bin": v["bin"], "original": v["original"], "space": v["space"]})),
        Ok(store::Reply::Json(v, _)) => Err(v["error"].as_str().unwrap_or("It couldn't be binned.").to_string()),
        Ok(_) => Err("It couldn't be binned.".into()),
        Err(e) => Err(e.msg),
    }
}

/// Puts one copy this Keep binned back exactly where it was (an Undo). Only where the person may
/// still edit that folder; the bin entry must be the one binned from `original`. Never into another
/// person's space (data review 4, B1): `binned` comes from the client, so an item in someone else's
/// Bin (a Can-edit share, or any account for the server owner) is refused; Keep never bins those.
/// `exact` false (tried only after an exact put-back failed): a free name in the same folder when the
/// old name was taken since; never another folder (the folder must still be there).
fn unbin_one(a: &App, acc: &sharing::Access, protect: &super::dups_keep::Protect, item: &Value, exact: bool) -> Result<Value, String> {
    let (Some(name), Some(original)) = (item["bin"].as_str(), item["original"].as_str()) else { return Err("Not a binned copy.".into()) };
    let original = store::rel(Some(original)).map_err(|e| e.msg)?;
    if let Some(why) = protect.not_mine(&original) {
        return Err(format!("It wasn't put back: it {why}."));
    }
    if acc.folder_role(&store::parent_of(&original)) < sharing::Role::Edit {
        return Err("You can't put files back in that folder.".into());
    }
    let space = if a.store.spaces { store::space_of(&original).to_string() } else { String::new() };
    if !exact && !a.store.full(&store::parent_of(&original)).is_dir() {
        return Err("Its folder isn't there any more.".into());
    }
    let exact = if exact { "1" } else { "0" };
    let q: HashMap<String, String> =
        [("name", name.to_string()), ("expect", original.clone()), ("exact", exact.into())].into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    let by = store::Caller { space, ..Default::default() };
    match a.store.route("POST", &["bin".to_string(), "restore".to_string()], &q, &by, None, &[]) {
        Ok(store::Reply::Json(v, 200)) => Ok(json!({"bin": name, "original": original, "path": v["path"]})),
        Ok(store::Reply::Json(v, _)) => Err(v["error"].as_str().unwrap_or("It couldn't be put back.").to_string()),
        Ok(_) => Err("It couldn't be put back.".into()),
        Err(e) => Err(e.msg),
    }
}

/// Card 320 (James, 10 Dec): a separate photo "Taken a moment apart" from another picture of
/// this Keep is never binned as a copy unless the person ticked it themselves (listed in
/// `chosen`). The server decides from its own pairs; a failed check keeps the picture.
/// The moment guard's answer, or "keep them all" when it couldn't be asked (no photo service,
/// DB error): never bins on a missing check (card 320 review, LOW 2).
pub(super) fn fail_closed(r: Option<rusqlite::Result<Vec<bool>>>, n: usize) -> Vec<bool> {
    match r {
        Some(Ok(v)) if v.len() == n => v,
        _ => vec![true; n],
    }
}

/// For each path to bin: true when it has a moment pair (or a SAME pair not yet re-judged at the
/// current check version) with a picture that stays (one with a
/// path outside `paths`), repeated until stable, since a kept moment picture keeps its partners.
fn moment_kept(ix: &super::index::Index, paths: &[String]) -> rusqlite::Result<Vec<bool>> {
    use rusqlite::{OptionalExtension, params};
    let c = ix.conn();
    let mut thumb_of = c.prepare_cached("SELECT thumb FROM photos WHERE path = ?1")?;
    // A moment pair, or any SAME pair judged under an older check version (not final yet: it may
    // be a moment the new check would find, card 320 review 2). Fails closed: such a picture stays.
    let mut partners = c.prepare_cached(&format!(
        "SELECT CASE WHEN a = ?1 THEN b ELSE a END FROM lookalike_pair
         WHERE (a = ?1 OR b = ?1) AND verdict = ?2 AND (reason = 'moment' OR NOT {})",
        super::lookalike::final_sql(super::lookalike::SAME)
    ))?;
    let mut paths_of = c.prepare_cached("SELECT path FROM photos WHERE thumb = ?1")?;
    let mut stays = vec![false; paths.len()];
    let mut links: Vec<Vec<String>> = Vec::with_capacity(paths.len());
    for (i, p) in paths.iter().enumerate() {
        let t: Option<String> = thumb_of.query_row(params![p], |r| r.get(0)).optional()?.flatten();
        let mut l = Vec::new();
        if let Some(t) = t {
            for o in partners.query_map(params![t, super::lookalike::SAME], |r| r.get::<_, String>(0))? {
                let o = o?;
                for q in paths_of.query_map(params![o], |r| r.get::<_, String>(0))? {
                    l.push(q?);
                }
            }
        }
        stays[i] = l.iter().any(|q| !paths.contains(q));
        links.push(l);
    }
    loop {
        let kept: HashSet<&str> = paths.iter().zip(&stays).filter(|(_, s)| **s).map(|(p, _)| p.as_str()).collect();
        let mut changed = false;
        for i in 0..paths.len() {
            if !stays[i] && links[i].iter().any(|q| kept.contains(q.as_str())) {
                stays[i] = true;
                changed = true;
            }
        }
        if !changed {
            return Ok(stays);
        }
    }
}

fn moments_stay(a: &App, v: &Value, others: &mut Vec<Dup>, ids: &mut Vec<String>, paths: &mut Vec<String>, skipped: &mut Vec<Value>) {
    if ids.is_empty() {
        return;
    }
    let chosen: HashSet<&str> = v["chosen"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    // A picture with a moment pair to ANY picture that is not binned by this request (the kept
    // one, or anything else that stays) stays too. Pairs come from the DB, never the request;
    // a failed lookup or no photo service keeps the picture (fails closed, card 320 review).
    let r = service(&a.store).map(|svc| svc.with_db(|ix| moment_kept(ix, paths)));
    let failed = !matches!(&r, Some(Ok(v)) if v.len() == ids.len());
    let stays = fail_closed(r, ids.len());
    // Couldn't check: every picture stays, ticked or not, and the person is told so plainly.
    let why = if failed { super::lookalike_route::CHECK_FAILED } else { super::lookalike_route::MOMENT_STAYS };
    let mut i = 0;
    let mut k = 0;
    while i < ids.len() {
        if stays[k] && (failed || !chosen.contains(ids[i].as_str())) {
            skipped.push(json!({"id": ids[i], "why": why}));
            others.remove(i);
            ids.remove(i);
            paths.remove(i);
        } else {
            i += 1;
        }
        k += 1;
    }
}

/// For each path to bin: true (it stays) unless a FINAL pair at the current check version,
/// labelled "saved" again (`best_copy::tickable`), joins it DIRECTLY to the kept picture (James,
/// 10 Dec: only true re-saves may be binned). Fails closed: no pair, a pair still waiting or
/// judged under an older version, a missing thumbnail, any other label, or a link only through a
/// third copy all keep the copy (card 319 review round 2). The same content (same thumbnail key)
/// as the kept picture is an exact copy and may go. A direct, final, current-version "moment"
/// pair may go ONLY when the person chose that picture (`chosen[i]`, James's approved "Bin this
/// photo (N files)" in moment-apart groups); without it the moment copy stays. Pairs come from
/// the DB, never the request.
fn changed_kept(ix: &super::index::Index, kept: &str, paths: &[String], chosen: &[bool]) -> rusqlite::Result<Vec<Option<&'static str>>> {
    use super::lookalike::{CHECK_VERSION, SAME};
    use rusqlite::{OptionalExtension, params};
    let c = ix.conn();
    let mut thumb_of = c.prepare_cached("SELECT thumb FROM photos WHERE path = ?1")?;
    let mut thumb = |p: &str| -> rusqlite::Result<Option<String>> { Ok(thumb_of.query_row(params![p], |r| r.get(0)).optional()?.flatten()) };
    let mut pair = c.prepare_cached(
        "SELECT COALESCE(reason, ''), COALESCE(crop_pct, 0), COALESCE(verdict, 0), COALESCE(version, 0) FROM lookalike_pair
         WHERE (a = ?1 AND b = ?2) OR (a = ?2 AND b = ?1)",
    )?;
    let kept_t = thumb(kept)?;
    let mut out = Vec::with_capacity(paths.len());
    for (i, p) in paths.iter().enumerate() {
        let picked = chosen.get(i).copied().unwrap_or(false);
        let why = match (kept_t.as_deref(), thumb(p)?) {
            (Some(k), Some(t)) if k == t => None,
            (Some(k), Some(t)) => {
                let r: Option<(String, i64, i64, i64)> =
                    pair.query_row(params![t, k], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
                match r {
                    None => Some(NOT_COMPARED),
                    Some((_, _, verdict, version)) if verdict != SAME || version < CHECK_VERSION => Some(STILL_COMPARING),
                    Some((reason, crop, ..)) if super::best_copy::tickable(&reason, crop) => None,
                    Some((reason, ..)) if picked && reason == "moment" => None,
                    Some(_) => Some(super::lookalike_route::CHANGED_STAYS),
                }
            }
            _ => Some(NOT_READ),
        };
        out.push(why);
    }
    Ok(out)
}

/// Why a copy Keep would bin stays instead (James 10 Dec: only a proven re-save goes).
pub const NOT_COMPARED: &str = "Not compared yet";
pub const STILL_COMPARING: &str = "Not compared yet";
pub const NOT_READ: &str = "Still reading its details";

/// Keep's own re-check of James's 10 Dec answer, so a page drawn before it (or one that sends
/// such a file anyway) can't bin a changed copy. A failed check keeps every picture.
fn changed_stay(a: &App, kept: &str, v: &Value, others: &mut Vec<Dup>, ids: &mut Vec<String>, paths: &mut Vec<String>, skipped: &mut Vec<Value>) {
    if ids.is_empty() {
        return;
    }
    let picked: HashSet<&str> = v["chosen"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let chosen: Vec<bool> = ids.iter().map(|id| picked.contains(id.as_str())).collect();
    let r = service(&a.store).map(|svc| svc.with_db(|ix| changed_kept(ix, kept, paths, &chosen)));
    let stays: Vec<Option<&str>> = match r {
        Some(Ok(v)) if v.len() == ids.len() => v,
        _ => vec![Some(super::lookalike_route::CHECK_FAILED); ids.len()],
    };
    let mut i = 0;
    for s in stays {
        if let Some(why) = s {
            skipped.push(json!({"id": ids[i], "why": why}));
            others.remove(i);
            ids.remove(i);
            paths.remove(i);
        } else {
            i += 1;
        }
    }
}

/// Keep (spec 260 section 5), with the Exact path's byte proof already made (`dups_keep::keep_one`),
/// in this order. Every other copy is checked first (one the person can't bin = refused, nothing
/// written); then the kept copy's sidecar is written (etag-checked); then the other copies are
/// binned. A failed write bins nothing. Starred copies and copies in an album are left (reply
/// `skipped` + `left_say`).
pub(super) fn keep_with(a: &App, me: Option<&auth::User>, keep: &str, v: &Value, protect: &super::dups_keep::Protect) -> Done {
    let l = kept_look(a, me, keep, v)?;
    let kept = copy_of(&l, keep);
    let kept_file = file_id(l.file.as_ref());
    let mut others = Vec::new();
    let mut ids = Vec::new();
    let mut skipped = Vec::new();
    let mut paths: Vec<String> = Vec::new();
    for id in v["others"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|id| *id != keep).take(MAX_COPIES) {
        if let Some(why) = protect.why(id) {
            skipped.push(json!({"id": id, "why": why}));
            continue;
        }
        let o = look(a, me, id)?;
        if !o.may_edit || o.read_only.is_some() {
            let name = store::base_of(&o.path);
            return Err(error(
                403,
                &format!("You can only view {name} in {}, so it can't be binned. Nothing was changed.", store::parent_of(&o.path)),
            ));
        }
        if let Some(why) = protect.not_mine(&o.path) {
            skipped.push(json!({"id": id, "why": why}));
            continue;
        }
        // Like Look-alikes' ticks, decided by the server: a copy edited in Starbase or rated stays
        // (its sidecar would go to the Bin with it) (data review 5, a).
        if let Some(why) = super::dups_keep::keep_reason(&o) {
            skipped.push(json!({"id": id, "why": why}));
            continue;
        }
        // The kept file itself under a second name (hard link, bind mount): never binned (L1).
        if kept_file.is_some() && file_id(o.file.as_ref()) == kept_file {
            skipped.push(json!({"id": id, "why": super::dups_keep::SECOND_NAME}));
            continue;
        }
        others.push(copy_of(&o, id));
        ids.push(id.to_string());
        paths.push(o.path.clone());
    }
    moments_stay(a, v, &mut others, &mut ids, &mut paths, &mut skipped);
    changed_stay(a, &l.path, v, &mut others, &mut ids, &mut paths, &mut skipped);
    let left = super::dups_keep::left_say(&skipped);
    if ids.is_empty() && !skipped.is_empty() {
        return Err(send_json(&json!({"error": format!("Nothing was binned: {left}."), "skipped": skipped, "left_say": left}), 409));
    }
    // Never bin my copies in favour of a copy I don't own: it may be deleted or unshared later
    // (data review 5, blocker). Nothing is written or binned.
    let theirs = protect.not_mine(&l.path);
    if let (false, Some(t)) = (ids.is_empty(), theirs.as_deref()) {
        let error = format!("The copy to keep {t}, so nothing was binned. Keep one of your own copies.");
        return Err(send_json(&json!({"error": error, "skipped": skipped, "left_say": left}), 409));
    }
    // Without the kept file's dev+inode the second-name check can't be made: refuse (data review 5, c).
    if !ids.is_empty() && kept_file.is_none() {
        let error = "The copy to keep couldn't be opened, so nothing was binned.";
        return Err(send_json(&json!({"error": error, "skipped": skipped, "left_say": left}), 409));
    }
    let choose: HashMap<Field, String> =
        v["choose"].as_object().into_iter().flatten().filter_map(|(k, id)| Some((Field::parse(k)?, id.as_str()?.to_string()))).collect();
    let mut p = plan(&kept, &others, &choose);
    // Never write details into someone else's copy (data review 7 Dec); with copies to bin it was refused above.
    let keep_id = new_keep_id();
    if theirs.is_some() {
        p.added.clear();
    }
    let added: Vec<Value> = p.added.iter().map(|x| json!({"field": x.field, "from": x.from, "replaced": x.replaced, "count": x.count})).collect();
    let mut reply = json!({"added": added, "say": say(&p.added), "etag": l.etag()});
    let out = if theirs.is_some() {
        reply["say"] = json!(format!("No details were added to the kept copy: it {}.", theirs.as_deref().unwrap_or_default()));
        reply["details_skipped"] = json!(theirs);
        None
    } else {
        keep_bytes(l.bytes(), &p, &keep_id).map_err(|e| error(409, &format!("{NOT_ADDED} (its sidecar couldn't be merged: {e})")))?
    };
    let saved = match out {
        Some(out) => {
            let (etag, side) = write(&l, Some(out))?;
            reply["etag"] = json!(etag);
            // Only a Keep that wrote details gets an id; Undo needs it to take them out again.
            reply["keep_id"] = json!(keep_id);
            Some((l.path.clone(), side))
        }
        None => None,
    };
    let (mut binned, mut not_binned) = (Vec::new(), Vec::new());
    for id in &ids {
        match bin_one(a, id) {
            Ok(b) => binned.push(b),
            Err(why) => not_binned.push(json!({"id": id, "error": why})),
        }
    }
    reply["binned"] = json!(binned);
    reply["not_binned"] = json!(not_binned);
    reply["skipped"] = json!(skipped);
    reply["left_say"] = json!(left);
    Ok((reply, saved))
}

/// Review r885 M1: the person's stars or albums couldn't be read, so nothing is binned.
pub const MARKS_UNREAD: &str = "Couldn't check your stars and albums just now, so nothing was binned. Try again.";

fn thumb_at(ix: &super::index::Index, path: &str) -> Option<String> {
    ix.conn().query_row("SELECT COALESCE(thumb, hash) FROM photos WHERE path = ?1", [path], |r| r.get(0)).ok().flatten()
}

/// r887d M5: a Look-alikes Keep's "is this file still the one the page showed": the index's
/// size and mtime, but only while the file ON DISK still has them (stat now, under the Keep
/// lock). A picture another app rewrote since the index read it (the index hasn't caught up)
/// answers None, so the group refuses with "changed", and its path goes into `stale` for an
/// index refresh. Missing, not a plain file or a stat error: None too (tri-state, never "same").
/// Residual (known, recoverable): a same-size rewrite within one mtime tick passes; that copy goes
/// to the Bin, from where Undo restores it. Whole pictures are not hashed here (cost).
fn now_on_disk(a: &App, svc: Option<&super::Photos>, p: &str, stale: &std::cell::RefCell<Vec<String>>) -> Option<(u64, i64)> {
    let m = std::fs::symlink_metadata(a.store.full(p)).ok().filter(|m| m.is_file())?;
    let q = "SELECT size, mtime_ns FROM photos WHERE path = ?1";
    let row = svc?.with_db(|ix| ix.conn().query_row(q, [p], |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)?))).ok())?;
    if row != (m.len(), super::mtime_ns(&m)) {
        stale.borrow_mut().push(p.to_string());
        return None;
    }
    Some(row)
}

/// r887d M5: asks the index to read again each file `now_on_disk` found changed on disk.
fn refresh_stale(svc: Option<&super::Photos>, stale: &std::cell::RefCell<Vec<String>>) {
    let Some(s) = svc else { return };
    for p in stale.take() {
        s.hurry(&p);
    }
}

/// Card 319 v3 S4: Keep with the v3 body. Under the person's Keep lock: the check
/// (`lookalike_keep::verify_v3`: newest answer, ids, `may_bin_v3`, rule 7, every file, its
/// sidecar and every mark unchanged), then each file as the old Keep checks it (view-only 403,
/// sidecar unreadable, second name), then the moves onto the kept copies (`keep_moves.rs`, S5a +
/// S5b: all or nothing), then the bins. Stars, albums and ratings don't protect a copy here (spec
/// rule 4): they move. Edits don't move: a copy edited in Starbase is its own version (rule 2,
/// Keep by default), and one edited since the page loaded refuses the group (r887b M2), so edits
/// are binned only on a copy ticked with them showing; they go to the Bin in its sidecar and come
/// back on Undo. A bin that fails leaves that file (`not_binned`).
pub(super) fn keep_v3(a: &App, me: Option<&auth::User>, v: &Value) -> Result<Value, Response<Body>> {
    let exact = v["exact"].is_object();
    // Card 368 S4a-1: `"fill": 2` = also fill each kept copy's missing date, place and camera
    // from the plan the page showed (`keep_fill.rs`); `shown` is the app's list of what it
    // drew. Card 368 S9: `"fill": 3` = the same, and an earlier date on a copy this Keep bins
    // replaces a kept copy's later one (James Q4; the bool). No flag, 1 or true = today's Keep.
    // Anything else is refused whole: a page must never get less than it showed. Card 368 S10:
    // `lost` = what the page warned goes to the Bin with the ticked copies (`keep_fill.rs`).
    let fill = match &v["fill"] {
        Value::Null | Value::Bool(true) => None,
        Value::Number(n) if n.as_u64() == Some(1) => None,
        Value::Number(n) if n.as_u64() == Some(2) => Some((&v["shown"], false, &v["lost"])),
        Value::Number(n) if n.as_u64() == Some(3) => Some((&v["shown"], true, &v["lost"])),
        _ => return Err(super::lookalike_keep::changed()),
    };
    // Card 368 S8-2 (D5): `"one": 1` = each kept stack keeps its one file and its identical files
    // of mine that the page showed going (`goes`) go to the Bin too. Only with a filling Keep
    // (the plan that names them); anything else is refused whole.
    let one = match &v["one"] {
        Value::Null => None,
        Value::Number(n) if n.as_u64() == Some(1) && fill.is_some() && !exact => Some(&v["goes"]),
        _ => return Err(super::lookalike_keep::changed()),
    };
    checked_v3(a, me, v, |ok, protect| keep_checked(a, me, ok, protect, exact, fill, one))
}

/// Card 368 S6a (spec M10, D4): THE one locked check of a group, shared by Keep (`keep_v3`) and
/// Look-alikes "Keep all" (`keep_all_v3`). Takes the person's Keep lock, runs `verify_v3` on the
/// body (`bin` may be empty) against the disk and the records as they are now, and only when it
/// passes calls `then` with the checked group, STILL under the lock; the lock is let go when
/// `then` returns. Anything that can't be read (stars and albums, a file, its sidecar, the
/// marks) is an `Err` here and `then` never runs.
fn checked_v3<R>(
    a: &App,
    me: Option<&auth::User>,
    v: &Value,
    then: impl FnOnce(super::lookalike_keep::V3Ok, &super::dups_keep::Protect) -> Result<R, Response<Body>>,
) -> Result<R, Response<Body>> {
    use super::lookalike_keep as lk;
    let who = me.map(|u| u.username.clone()).unwrap_or_default();
    let user = lk::owner(&a.store.root, &who);
    // Card 319 S9: an Exact copies group, from that list page's own answers (same person).
    let ex = &v["exact"];
    let exact = ex.is_object();
    let page = |k: &str| ex[k].as_u64().and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
    let answers = if exact { super::dups_keep::exact_owner(&user, page("offset"), page("hidden_offset")) } else { user.clone() };
    let lock = lk::keep_lock(&user);
    let _one = lock.lock().unwrap_or_else(|e| e.into_inner());
    // Review r885 M1 (card 177 tri-state): stars and albums from the strict readers; a list that
    // can't be read refuses the whole Keep, never reads as "none" (which would bin a starred copy).
    let Ok(protect) = super::dups_keep::Protect::try_load(a, me) else {
        return Err(error(409, MARKS_UNREAD));
    };
    let svc = service(&a.store);
    let db = |f: &dyn Fn(&super::index::Index) -> Option<Value>| svc.as_ref().and_then(|s| s.with_db(|ix| f(ix)));
    let stale = std::cell::RefCell::new(Vec::new());
    let now = |p: &str| now_on_disk(a, svc.as_deref(), p, &stale);
    let mine = |p: &str| protect.not_mine(p).is_none();
    let moment_pair = |p: &str, others: &[&str]| -> bool {
        let sql = format!(
            "SELECT 1 FROM lookalike_pair WHERE ((a = ?1 AND b = ?2) OR (a = ?2 AND b = ?1)) AND reason = 'moment' AND {}",
            super::lookalike::final_sql(super::lookalike::SAME)
        );
        db(&|ix| {
            let t = thumb_at(ix, p)?;
            let hit = others.iter().filter_map(|o| thumb_at(ix, o)).any(|o| ix.conn().query_row(&sql, [&t, &o], |_| Ok(())).is_ok());
            Some(json!(hit))
        }) == Some(json!(true))
    };
    let marks = |paths: &[&str]| -> Option<Vec<(String, String)>> {
        // Exact copies take no "Not duplicates" marks (its snapshot holds none).
        if exact {
            return Some(Vec::new());
        }
        let r = db(&|ix| {
            let thumbs: HashSet<String> = paths.iter().filter_map(|p| thumb_at(ix, p)).collect();
            let mut m: Vec<(String, String)> =
                super::lookalike_route::dismissed(ix, &who).ok()?.into_iter().filter(|(x, y)| thumbs.contains(x) && thumbs.contains(y)).collect();
            m.sort();
            serde_json::to_value(m).ok()
        })?;
        serde_json::from_value(r).ok()
    };
    // r887c M3/M4: each of this group's sidecars read and hashed now, under the Keep lock.
    let side = |p: &str| -> Option<String> {
        let s = svc.as_ref()?;
        let d = lk::read_side(&a.store, p)?;
        let bytes = d.as_ref().map(|d| d.bytes.as_slice());
        Some(lk::side_print(bytes.is_some_and(|b| s.edited_in(p, b)), bytes))
    };
    let env = lk::V3Env { now: &now, side: &side, mine: &mine, moment_pair: &moment_pair, marks: &marks };
    let checked = lk::verify_v3(&answers, v, &env);
    refresh_stale(svc.as_deref(), &stale);
    // Card 390 S3a (review MUST 2): a refused Keep (409: `verify_v3`, or `then`'s live checks,
    // `keep_fill::live` among them) forgets the stored date facts of the group's pictures, so a
    // wrong stored fact can never make the group fail for ever: the next page reads them again.
    let paths = lk::paths_named(&answers, v);
    let out = checked.and_then(|ok| then(ok, &protect));
    if let Err(r) = &out
        && r.status() == 409
        && let Some(s) = &svc
        && let Err(e) = s.with_db(|ix| {
            // Card 390 S3b: and its kept details files (each forget tried, whatever the other did).
            let dates = super::date_facts::forget(ix, &paths);
            super::side_facts::forget(ix, &paths).and(dates)
        })
    {
        eprintln!("photos: a refused Keep's stored facts not all forgotten ({e})");
    }
    out
}

/// Card 368 S6a: Look-alikes "Keep all" (`on`) and its Undo, under the person's Keep lock.
/// Keep all goes through `checked_v3` with an empty `bin`: the stamp must be the newest answer's
/// for this group and every file, sidecar and "Not duplicates" mark as the page showed, else 409
/// "This group changed" and no mark. A group this person already marked reviewed (a second tab's
/// Keep all, run first) is refused the same way. Then the marks, as before: no file is written
/// or binned. Undo (`on` false, no stamp) only removes this person's marks of `key`, as before,
/// now inside the lock so it never lands in the middle of a Keep.
pub(super) fn keep_all_v3(a: &App, me: Option<&auth::User>, key: &str, stamp: Option<&str>, on: bool) -> Result<usize, Response<Body>> {
    use super::dups_keep::{KeptBy, TOO_MANY, kept_by, write_kept};
    use super::lookalike_keep as lk;
    let who = me.map(|u| u.username.clone()).unwrap_or_default();
    let Some(svc) = service(&a.store) else { return Err(error(503, super::not_set_up())) };
    let write = |ids: &[String]| -> Result<usize, Response<Body>> {
        svc.with_db(|ix| {
            if on {
                match kept_by(ix, &who, KeptBy::Lookalike) {
                    Ok(kept) if kept.get(key).is_some_and(|m| ids.iter().all(|id| m.contains(id))) => return Err(lk::changed()),
                    Ok(_) => {}
                    Err(_) => return Err(error(500, "server error")),
                }
            }
            match write_kept(ix, &who, KeptBy::Lookalike, key, ids, on) {
                Ok(n) => Ok(n),
                Err(rusqlite::Error::InvalidParameterName(m)) if m == TOO_MANY => Err(error(409, TOO_MANY)),
                Err(_) => Err(error(500, "server error")),
            }
        })
    };
    if !on {
        let lock = lk::keep_lock(&lk::owner(&a.store.root, &who));
        let _one = lock.lock().unwrap_or_else(|e| e.into_inner());
        return write(&[]);
    }
    let v = json!({"lookalike": {"key": key, "stamp": stamp}, "bin": []});
    checked_v3(a, me, &v, |ok, _| {
        #[cfg(test)]
        pause_here(&lk::owner(&a.store.root, &who));
        write(&ok.group.files.iter().map(|f| f.id.clone()).collect::<Vec<_>>())
    })
}

/// Test hook (card 368 S6a): stops ONE Keep all between its check and its write, so a test can
/// start a second request in that gap and see that it waits for the lock.
#[cfg(test)]
type PauseGate = (std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>);
#[cfg(test)]
static PAUSE_GATES: std::sync::Mutex<Vec<(String, PauseGate)>> = std::sync::Mutex::new(Vec::new());

/// Test hook: the next Keep all of `owner` (`lookalike_keep::owner`) that passes its check sends
/// on the first channel, then waits (at most 30 s) until the test sends on, or drops, the second.
#[cfg(test)]
pub(super) fn pause_arm(owner: &str) -> (std::sync::mpsc::Receiver<()>, std::sync::mpsc::Sender<()>) {
    let (arrived, is_here) = std::sync::mpsc::channel();
    let (go, wait) = std::sync::mpsc::channel();
    PAUSE_GATES.lock().unwrap_or_else(|e| e.into_inner()).push((owner.to_string(), (arrived, wait)));
    (is_here, go)
}

/// Test hook: where an armed Keep all waits (see `pause_arm`).
#[cfg(test)]
fn pause_here(owner: &str) {
    let gate = {
        let mut g = PAUSE_GATES.lock().unwrap_or_else(|e| e.into_inner());
        g.iter().position(|(o, _)| o == owner).map(|i| g.remove(i).1)
    };
    if let Some((arrived, wait)) = gate {
        let _ = arrived.send(());
        let _ = wait.recv_timeout(std::time::Duration::from_secs(30));
    }
}

/// The rest of a v3 Keep, after `checked_v3` passed and under its lock.
fn keep_checked(
    a: &App,
    me: Option<&auth::User>,
    ok: super::lookalike_keep::V3Ok,
    protect: &super::dups_keep::Protect,
    exact: bool,
    fill: Option<(&Value, bool, &Value)>,
    one: Option<&Value>,
) -> Result<Value, Response<Body>> {
    let super::lookalike_keep::V3Ok { group: g, mut bin, mut skipped } = ok;
    if exact {
        super::dups_keep::prove_exact(a, me, &g, &mut bin, &mut skipped)?;
    }
    let gone: HashSet<&str> = bin.iter().map(|f| f.id.as_str()).collect();
    let kept_files: HashSet<(u64, u64)> = {
        use std::os::unix::fs::MetadataExt;
        g.files
            .iter()
            .filter(|f| !gone.contains(f.id.as_str()))
            .filter_map(|f| std::fs::metadata(a.store.full(&f.path)).ok())
            .map(|m| (m.dev(), m.ino()))
            .collect()
    };
    let mut ids = Vec::new();
    for f in &bin {
        let o = look(a, me, &f.id)?;
        if !o.may_edit || o.read_only.is_some() {
            let name = store::base_of(&o.path);
            return Err(error(
                403,
                &format!("You can only view {name} in {}, so it can't be binned. Nothing was changed.", store::parent_of(&o.path)),
            ));
        }
        let held = match super::dups_keep::keep_reason(&o) {
            Some(super::dups_keep::UNCHECKED) => Some(super::dups_keep::UNCHECKED),
            _ => match file_id(o.file.as_ref()) {
                None => Some("couldn't be opened, so it's kept"),
                Some(fid) if kept_files.contains(&fid) => Some(super::dups_keep::SECOND_NAME),
                Some(_) => None,
            },
        };
        match held {
            Some(why) => skipped.push(json!({"id": f.id, "why": why})),
            None => ids.push((f.clone(), super::dups_keep::keep_reason(&o) == Some(super::dups_keep::RATED))),
        }
    }
    let left = super::dups_keep::left_say(&skipped);
    if ids.is_empty() {
        let error = if skipped.is_empty() { "Nothing was binned.".to_string() } else { format!("Nothing was binned: {left}.") };
        return Err(send_json(&json!({"error": error, "skipped": skipped, "left_say": left}), 409));
    }
    // Card 319 v3 S5a + S5b (rules 8 and 9): move what the binned copies have onto the kept
    // copies first, all or nothing; only then bin. A bin that fails later leaves its moves
    // (harmless duplicates on the kept copy).
    let moved = moves::run(a, me, &g, &mut ids, protect, fill, one)?;
    let left = super::dups_keep::left_say(&skipped);
    let (mut binned, mut not_binned) = (Vec::new(), Vec::new());
    // Card 368 S8-2: the identical files of kept stacks go with the ticked copies, after the
    // writes, in the same reply (one Undo brings them all back).
    for id in ids.iter().map(|(f, _)| &f.id).chain(&moved.stack) {
        match bin_one(a, id) {
            Ok(b) => binned.push(b),
            Err(why) => not_binned.push(json!({"id": id, "error": why})),
        }
    }
    let mut reply =
        json!({"binned": binned, "not_binned": not_binned, "skipped": skipped, "left_say": left, "keep_id": moved.keep_id, "say": moved.say});
    // Card 368 S10: a filling Keep names what went to the Bin with the copies (the list the
    // page warned of, checked against the disk).
    if fill.is_some() {
        reply["lost"] = json!(moved.lost);
    }
    Ok(reply)
}

/// Card 319 S9: Undo of one v3 Keep by its `keep_id` (Keep many's Undo, per group).
pub(super) fn undo_v3(a: &App, me: Option<&auth::User>, v: &Value) -> Result<Value, Response<Body>> {
    moves::undo(a, me, v).map(|(reply, _)| reply)
}

/// The file's dev+inode (None: it couldn't be opened).
fn file_id(f: Option<&std::fs::File>) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    f.and_then(|f| f.metadata().ok()).map(|m| (m.dev(), m.ino()))
}

/// The copies put back are read into the Photos index now, on this thread, before Undo replies,
/// so the Duplicates list asked straight after shows the group again. Not left to the readers:
/// on a busy server they can take longer than any wait (card 260: the group was missing after
/// Undo in Firefox). A copy read before is quick (its hash and thumbnails are known).
fn index_back(a: &App, back: &[Value]) {
    let Some(svc) = service(&a.store) else { return };
    let t = std::time::Instant::now();
    let n = back.iter().filter_map(|b| b["original"].as_str()).filter(|p| svc.read_now(p)).count();
    eprintln!("Photos: Undo read {n} copies back into the index in {} ms", t.elapsed().as_millis());
}

/// Undo: the copies this Keep binned (`binned`, from its reply) come back first, each where it was
/// (or under a free name next to it when that name was taken since), whatever happened to the kept
/// copy since. Then the details we added are taken out (only fields that still hold our value);
/// when the kept copy changed or moved since, its details are left and the reply says so: the
/// copies still come back (card 302 data review).
pub(super) fn undo_now(a: &App, me: Option<&auth::User>, keep: &str, v: &Value) -> Done {
    undo_with(a, me, keep, v, &super::dups_keep::Protect::load(a, me))
}

/// Details come out only when `keep_id` (from the Keep's reply) is the newest record on the kept
/// copy and the kept copy is mine (own space or a server folder given to me): a Keep that wrote
/// nothing sends no id, so its Undo brings the copies back and writes nothing (data review 3).
pub(super) fn undo_with(a: &App, me: Option<&auth::User>, keep: &str, v: &Value, protect: &super::dups_keep::Protect) -> Done {
    let acc = sharing::Access::new(&a.store, a.auth, me);
    let (mut back_copies, mut not_back) = (Vec::new(), Vec::new());
    for item in v["binned"].as_array().into_iter().flatten().take(MAX_COPIES) {
        match unbin_one(a, &acc, protect, item, true).or_else(|e| unbin_one(a, &acc, protect, item, false).map_err(|_| e)) {
            Ok(b) => back_copies.push(b),
            Err(why) => not_back.push(json!({"bin": item["bin"], "error": why})),
        }
    }
    index_back(a, &back_copies);
    let copies =
        |say: &str, etag: Value| json!({"restored": [], "left": [], "say": say, "etag": etag, "unbinned": back_copies, "not_unbinned": not_back});
    let id = v["keep_id"].as_str().unwrap_or_default();
    if id.is_empty() {
        let etag = look(a, me, keep).map_or(Value::Null, |l| json!(l.etag()));
        return Ok((copies("", etag), None));
    }
    let l = match kept_look(a, me, keep, v) {
        Ok(l) => l,
        Err(_) => return Ok((copies(DETAILS_LEFT, Value::Null), None)),
    };
    if protect.not_mine(&l.path).is_some() {
        return Ok((copies("", json!(l.etag())), None));
    }
    let Ok(parts) = undo_bytes(l.bytes(), id) else { return Ok((copies(DETAILS_LEFT, json!(l.etag())), None)) };
    let Some((out, back, left)) = parts else {
        return Ok((copies("", json!(l.etag())), None));
    };
    let say = if left.is_empty() { "" } else { "Some added details were changed since, so they were left." };
    let (etag, side) = match write(&l, out) {
        Ok(w) => w,
        Err(_) => return Ok((copies(DETAILS_LEFT, json!(l.etag())), None)),
    };
    Ok((
        json!({"restored": back, "left": left, "say": say, "etag": etag, "unbinned": back_copies, "not_unbinned": not_back}),
        Some((l.path.clone(), side)),
    ))
}

const DETAILS_LEFT: &str = "The copies are back. The kept copy changed or moved since, so the details added to it were left.";
