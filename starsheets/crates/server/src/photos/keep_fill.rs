//! Card 368 S4a-1: what a filling Keep (`"fill": 2`) writes besides today's moves: each kept
//! copy's missing date, place and camera, from the plan of the shared giver rule
//! (`lookalike_arrive::arriving_all`, the plan the page previews as `v3.plan`), into the ONE
//! file of each kept copy. Nothing here writes: `keep_moves::run` does, with its undo record,
//! all or nothing.
//!
//! The page drew its plan from the index; Keep writes from the disk. So, under the person's
//! Keep lock and after `verify_v3` passed, every file of the group is read again from the disk
//! and the Keep is refused whole ("This group changed", nothing written, nothing binned) when:
//! a file, its picture or its details file can't be read (never "it records nothing"; spec D2);
//! a file's rights, star or album, or what it records (a date, a whole place, a camera) are not
//! what the page showed (M9); a value that would be written is not the value the page showed;
//! or the arrivals the app says it drew (`shown`) are not exactly the plan worked out from the
//! disk under this Keep's ticks.
//! No value of the request is ever written. A giver that is not mine is named by its owner
//! only, never by its folder (M3).

use std::collections::HashSet;

use axum::{body::Body, http::Response};
use serde_json::Value;

use super::super::edits::{Look, look};
use super::super::lookalike_keep::GroupSnap;
use super::moves::changed;
use super::{Details, Dup, Field, copy_with, exif_of, same};
use crate::{App, auth};
use starbase_design::lookalike_arrive as arrive;

/// One detail on its way to a kept copy: which, the words stored as where it came from, and
/// the giver's details as read from the disk now (the only source of the value written).
pub(super) struct Give {
    pub field: Field,
    pub from: String,
    pub d: Details,
    /// Card 368 S9: a date that replaces the kept copy's own (`"fill": 3`), not a gap filled.
    pub replace: bool,
}

/// The group as read from the disk now: its columns as rule 8 reads them (`arrive::Col`, for
/// the labels, stars and albums that move today), this Keep's ticks, each column's one file
/// that can take details, and what arrives on each column.
pub(super) struct Fill {
    pub cols: Vec<arrive::Col>,
    pub bin: Vec<bool>,
    pub recv: Vec<Option<(String, Look, Dup)>>,
    pub gives: Vec<Vec<Give>>,
    /// Card 368 S8-2 (`"one": 1`): each identical file of a kept stack that goes, with its
    /// column. Empty without the flag.
    pub stack: Vec<(usize, String)>,
    /// Card 368 S10: what goes to the Bin with the ticked copies and reaches no kept copy of
    /// mine (`{"from": copy id, "field"}`), exactly the list the page warned of.
    pub lost: Vec<Value>,
}

fn field_of(f: arrive::Field) -> Field {
    match f {
        arrive::Field::Date => Field::Date,
        arrive::Field::Place => Field::Place,
        arrive::Field::Camera => Field::Camera,
    }
}

fn vals_of(d: &Details) -> arrive::Vals {
    arrive::Vals { taken: d.taken.clone(), lat: d.lat, lon: d.lon, alt: d.alt, make: d.make.clone(), model: d.model.clone() }
}

/// The value the page showed for `field` is the value on the disk: a date by its text, a place
/// and a camera as the merge compares them (`same`).
fn as_shown(field: Field, page: &arrive::Vals, disk: &Details) -> bool {
    let v = page.clone();
    let page = Details { taken: v.taken, lat: v.lat, lon: v.lon, alt: v.alt, make: v.make, model: v.model, ..Details::default() };
    if field == Field::Date { page.taken == disk.taken } else { same(field, &page, disk) }
}

/// Reads the group from the disk and checks it against the page (see the module text). `going`
/// = the files this Keep bins; `shown` = the request's list of the arrivals the app drew, and
/// whether this Keep replaces later dates (`"fill": 3`, card 368 S9), and `warned` = the
/// request's list of what the page warned goes to the Bin with the ticked copies (card 368 S10).
pub(super) fn live(
    a: &App,
    me: Option<&auth::User>,
    g: &GroupSnap,
    going: &HashSet<&str>,
    protect: &super::super::dups_keep::Protect,
    (shown, replace, warned): (&Value, bool, &Value),
    one: Option<&Value>,
) -> Result<Fill, Response<Body>> {
    if g.fill.is_empty() || g.fill.len() != g.v3.len() {
        return Err(changed("this answer has no plan to fill from"));
    }
    let mut cols: Vec<arrive::ColAll> = Vec::with_capacity(g.v3.len());
    let mut read: Vec<Vec<Option<(String, Look, Dup)>>> = Vec::with_capacity(g.v3.len());
    for (c, page) in g.v3.iter().zip(&g.fill) {
        if c.files.len() != page.files.len() {
            return Err(changed(&format!("the files of {}", c.id)));
        }
        let many = c.files.len() > 1;
        let (mut files, mut looks) = (Vec::new(), Vec::new());
        for (fid, pf) in c.files.iter().zip(&page.files) {
            // D2: a file that can't be read refuses the whole Keep; it is never skipped.
            let l = look(a, me, fid).map_err(|_| changed(&format!("{fid} can't be read")))?;
            let meta =
                exif_of(&l).filter(|_| l.disk.is_ok() && l.path == pf.path).ok_or_else(|| changed(&format!("{fid} or its details can't be read")))?;
            let d = copy_with(&l, fid, &meta);
            let own = protect.not_mine(&l.path).is_none();
            let can = arrive::Can { own, may_edit: l.may_edit, writable: own && l.may_edit && l.read_only.is_none() };
            // Its path and its time are the page's (the path was compared above, the time by
            // `verify_v3`), so `sorted` and `time` are too.
            // Card 368 S8-2 (P13): of a stack, the disk entry of each file that can take details
            // is read NOW, as the page reads it (`lookalike_route::disk_entry`: any error = not
            // known, and a file whose entry is not known never goes), so which identical files go
            // and the plan they change (a date or camera of a file that goes) are the disk's.
            // A file whose details file holds Starbase edits never goes (as on the page).
            let edited = super::super::dups_keep::keep_reason(&l) == Some(super::super::dups_keep::EDITED);
            let entry = if many && arrive::receiver([can]) == Some(0) && !edited {
                super::super::lookalike_route::disk_entry(&a.store, &l.path)
            } else {
                None
            };
            let f = arrive::File {
                path: l.path.clone(),
                can,
                may_bin: l.may_edit,
                marked: protect.why(fid).is_some(),
                vals: vals_of(&d.d),
                entry,
                ..pf.clone()
            };
            if (f.can, f.may_bin, f.marked) != (pf.can, pf.may_bin, pf.marked) {
                return Err(changed(&format!("who may change {fid}, or its star or album")));
            }
            // M9: what it records on the disk is what the index told the page.
            if f.vals.holds() != pf.vals.holds() {
                return Err(changed(&format!("the details of {fid}: {:?} on the disk, {:?} on the page", f.vals.holds(), pf.vals.holds())));
            }
            files.push(f);
            looks.push(Some((fid.clone(), l, d)));
        }
        // Its version, moment and "still being read" are the page's own, and so is "its date
        // was typed" (a date in the kept file's details file: `verify_v3` has just proved every
        // details file of the group is byte for byte the one the page read).
        cols.push(arrive::ColAll { files, ..page.clone() });
        read.push(looks);
    }
    // The plan for THIS Keep's ticks, from the disk. Further down it must be exactly what the
    // app drew, or nothing is written.
    let bin: Vec<bool> = g.v3.iter().map(|c| c.files.iter().any(|f| going.contains(f.as_str()))).collect();
    let now = super::super::lookalike_route::now_utc();
    let plan = arrive::arriving_all(&cols, &bin, &now);
    // Card 368 S10 (P12, E14, M13; James Q5 "Keep that copy"): what these ticks take to the Bin
    // and no kept copy of mine has or receives (a date whose kept copy is read-only, too), by
    // the page's own rule, from the disk. The page must have warned of exactly this (amber
    // "Its date goes to the Bin too"), or nothing is written or binned: a detail never goes to
    // the Bin unwarned. No list = the page warned of nothing.
    let lost = lost_list(g, &arrive::lost_for_ticks(&cols, &bin, &now));
    let mut theirs_lost: Vec<(String, String)> = Vec::new();
    for w in warned.as_array().map_or(&[][..], Vec::as_slice) {
        let (Some(from), Some(field)) = (w["from"].as_str(), w["field"].as_str()) else {
            return Err(changed("the list of what the page warned goes to the Bin"));
        };
        theirs_lost.push((from.to_string(), field.to_string()));
    }
    if !(warned.is_null() || warned.is_array()) {
        return Err(changed("the list of what the page warned goes to the Bin"));
    }
    let mut mine_lost: Vec<(String, String)> =
        lost.iter().map(|l| (l["from"].as_str().unwrap_or_default().to_string(), l["field"].as_str().unwrap_or_default().to_string())).collect();
    mine_lost.sort();
    theirs_lost.sort();
    if mine_lost != theirs_lost {
        return Err(changed(&format!("what goes to the Bin with the copies: {mine_lost:?} now, {theirs_lost:?} on the page")));
    }
    // (receiver file, field, giver copy, a replace, the kept copy's date it replaces)
    let mut mine: Vec<(String, String, String, bool, Option<String>)> = Vec::new();
    let mut gives: Vec<Vec<Give>> = Vec::with_capacity(cols.len());
    for (t, list) in plan.added.iter().enumerate() {
        let mut out = Vec::with_capacity(list.len());
        for x in list {
            let (Some(k), Some((_, l, d))) = (plan.keeper[t], &read[x.from][x.file]) else { return Err(changed("a giver")) };
            let field = field_of(x.field);
            if !as_shown(field, &g.fill[x.from].files[x.file].vals, &d.d) {
                return Err(changed(&format!("the {} that {} gives", x.field.id(), d.id)));
            }
            // M3: my own giver by its folder (as today); someone else's by the owner's name only.
            let from = if cols[x.from].files[x.file].can.own { d.folder.clone() } else { crate::store::space_of(&l.path).to_string() };
            mine.push((g.v3[t].files[k].clone(), x.field.id().to_string(), g.v3[x.from].id.clone(), false, None));
            out.push(Give { field, from, d: d.d.clone(), replace: false });
        }
        gives.push(out);
    }
    // Card 368 S9 (James Q4: "the earliest date is the most likely to be the correct date and
    // keep that"; spec P14, D6): with `"fill": 3` the plan's earlier date of a copy that goes
    // replaces the kept copy's later one. Refused whole unless: the giver really goes in THIS
    // Keep (a ticked file, or with `"one": 1` an identical file that goes; the rule also counts
    // a stack's identical files without the flag, which stay) or is a kept copy of another
    // version (card 368 S12-B); the giver's date and the kept
    // copy's own date, read from the disk now, are the ones the page showed. Without the flag
    // nothing is replaced, and a page that showed a replace is refused below (D2).
    for (t, r) in plan.replaced.iter().enumerate().filter(|_| replace) {
        let Some(x) = r else { continue };
        let (Some(k), true) = (plan.keeper[t], x.field == arrive::Field::Date) else { return Err(changed("a date to replace")) };
        let (Some((gid, l, d)), Some((_, _, kept))) = (&read[x.from][x.file], &read[t][k]) else { return Err(changed("a giver")) };
        let leaves = going.contains(gid.as_str()) || (one.is_some() && plan.stack_bin[x.from].contains(&x.file));
        // Card 368 S12-B (James 19 Dec, "Date taken only"): or it is a kept copy of ANOTHER
        // version (none of its files goes, read from the disk above like every other copy), so
        // every version's kept copy ends on the group's earliest date taken. Nothing else that
        // stays gives: the shared rule's own test (`kept_giver`: my own kept file of another
        // version, no "Not duplicates" mark between them) is asked again here as a guard, on
        // the columns read from the disk now (the shared rule never plans anything else).
        let other_kept = arrive::kept_giver(&cols, &plan.keeper, &bin, t, (x.from, x.file));
        if !leaves && !other_kept {
            return Err(changed(&format!("the date of {gid} would replace one, but {gid} stays")));
        }
        // Unreachable by construction (`verify_v3` has proved both files and their details files
        // unchanged since the page read them, and the page reads a date from the file itself):
        // a guard, kept on purpose. The "was" the app sends is compared with the disk below.
        if !as_shown(Field::Date, &g.fill[x.from].files[x.file].vals, &d.d) || !as_shown(Field::Date, &g.fill[t].files[k].vals, &kept.d) {
            return Err(changed(&format!("the date {gid} gives, or the date it replaces")));
        }
        let from = if cols[x.from].files[x.file].can.own { d.folder.clone() } else { crate::store::space_of(&l.path).to_string() };
        mine.push((g.v3[t].files[k].clone(), x.field.id().to_string(), g.v3[x.from].id.clone(), true, kept.d.taken.clone()));
        gives[t].push(Give { field: Field::Date, from, d: d.d.clone(), replace: true });
    }
    // D2: what the app drew is exactly this. Compared only; nothing of it is written.
    let mut theirs: Vec<(String, String, String, bool, Option<String>)> = Vec::new();
    for s in shown.as_array().ok_or_else(|| changed("no list of what the page showed"))? {
        let part = |k: &str| s[k].as_str().map(str::to_string);
        let (Some(to), Some(field), Some(from)) = (part("to"), part("field"), part("from")) else {
            return Err(changed("the list of what the page showed"));
        };
        let swap = match &s["replace"] {
            Value::Null | Value::Bool(false) => false,
            Value::Bool(true) => true,
            _ => return Err(changed("the list of what the page showed")),
        };
        theirs.push((to, field, from, swap, part("was")));
    }
    mine.sort();
    theirs.sort();
    if mine != theirs {
        return Err(changed("what the page showed arriving"));
    }
    // Card 368 S8-2 (D5): the identical files of a kept stack that go (`"one": 1`): exactly the
    // list the app showed as going, or nothing is written. Compared only.
    let mut stack: Vec<(usize, String)> = Vec::new();
    if let Some(app_goes) = one {
        let mut theirs: Vec<&str> = Vec::new();
        for x in app_goes.as_array().ok_or_else(|| changed("no list of the identical files that go"))? {
            theirs.push(x.as_str().ok_or_else(|| changed("the list of the identical files that go"))?);
        }
        stack = plan.stack_bin.iter().enumerate().flat_map(|(t, list)| list.iter().map(move |&i| (t, g.v3[t].files[i].clone()))).collect();
        let mut mine: Vec<&str> = stack.iter().map(|(_, id)| id.as_str()).collect();
        mine.sort_unstable();
        theirs.sort_unstable();
        if mine != theirs {
            return Err(changed(&format!("the identical files that go: {mine:?} now, {theirs:?} on the page")));
        }
    }
    // Each column's one file, when it can take details (`ColAll::as_col`'s receiver). D5: it is
    // the receiver the page showed.
    let mut recv = Vec::with_capacity(cols.len());
    for ((col, looks), c) in cols.iter().zip(&mut read).zip(&g.v3) {
        let k = arrive::stack_keeper(&col.files).filter(|&k| arrive::receiver([col.files[k].can]) == Some(0));
        // Unreachable by construction (the checks above refuse first): a guard, kept on purpose.
        if k.map(|k| &c.files[k]) != c.receiver.as_ref() {
            return Err(changed(&format!("the one file of {}", c.id)));
        }
        recv.push(k.and_then(|k| looks[k].take()));
    }
    Ok(Fill { cols: cols.iter().map(arrive::ColAll::as_col).collect(), bin, recv, gives, stack, lost })
}

/// Card 368 S10: the per-column details `lost` as the reply names them: each column's id and
/// the field, in column then field order.
fn lost_list(g: &GroupSnap, lost: &[starbase_design::lookalike_rule::Details]) -> Vec<Value> {
    let mut out = Vec::new();
    for (c, d) in g.v3.iter().zip(lost) {
        for (on, field) in [(d.date, "date"), (d.place, "place"), (d.camera, "camera")] {
            if on {
                out.push(serde_json::json!({"from": c.id, "field": field}));
            }
        }
    }
    out
}
