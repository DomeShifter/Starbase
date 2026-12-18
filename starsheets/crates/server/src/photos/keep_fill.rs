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
//! what the page showed (M9); the plan worked out from the disk under this Keep's ticks is not
//! the plan the page's own values give; a value that would be written is not the value the
//! page showed; or the arrivals the app says it drew (`shown`) are not exactly the server's.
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
}

/// The group as read from the disk now: its columns as rule 8 reads them (`arrive::Col`, for
/// the labels, stars and albums that move today), this Keep's ticks, each column's one file
/// that can take details, and what arrives on each column.
pub(super) struct Fill {
    pub cols: Vec<arrive::Col>,
    pub bin: Vec<bool>,
    pub recv: Vec<Option<(String, Look, Dup)>>,
    pub gives: Vec<Vec<Give>>,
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
/// = the files this Keep bins; `shown` = the request's list of the arrivals the app drew.
pub(super) fn live(
    a: &App,
    me: Option<&auth::User>,
    g: &GroupSnap,
    going: &HashSet<&str>,
    protect: &super::super::dups_keep::Protect,
    shown: &Value,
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
            let f = arrive::File {
                path: l.path.clone(),
                can,
                may_bin: l.may_edit,
                marked: protect.why(fid).is_some(),
                vals: vals_of(&d.d),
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
        // A date in the kept file's details file counts as typed (`lookalike_route::typed_date`).
        let side_date = |k: usize| looks[k].as_ref().and_then(|x| x.1.bytes()).is_some_and(|b| super::super::sidecar_meta::read(b).taken.is_some());
        let typed = arrive::stack_keeper(&files).is_some_and(side_date);
        // Its version, moment and "still being read" are the page's own.
        cols.push(arrive::ColAll { files, typed, ..page.clone() });
        read.push(looks);
    }
    let bin: Vec<bool> = g.v3.iter().map(|c| c.files.iter().any(|f| going.contains(f.as_str()))).collect();
    let now = super::super::lookalike_route::now_utc();
    let plan = arrive::arriving_all(&cols, &bin, &now);
    let page = arrive::arriving_all(&g.fill, &bin, &now);
    if (&plan.keeper, &plan.added) != (&page.keeper, &page.added) {
        return Err(changed("what Keep would fill"));
    }
    let mut mine: Vec<(String, String, String)> = Vec::new();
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
            mine.push((g.v3[t].files[k].clone(), x.field.id().to_string(), g.v3[x.from].id.clone()));
            out.push(Give { field, from, d: d.d.clone() });
        }
        gives.push(out);
    }
    // D2: what the app drew is exactly this. Compared only; nothing of it is written.
    let mut theirs: Vec<(String, String, String)> = Vec::new();
    for s in shown.as_array().ok_or_else(|| changed("no list of what the page showed"))? {
        let part = |k: &str| s[k].as_str().map(str::to_string);
        let (Some(to), Some(field), Some(from)) = (part("to"), part("field"), part("from")) else {
            return Err(changed("the list of what the page showed"));
        };
        theirs.push((to, field, from));
    }
    mine.sort();
    theirs.sort();
    if mine != theirs {
        return Err(changed("what the page showed arriving"));
    }
    // Each column's one file, when it can take details (`ColAll::as_col`'s receiver).
    let mut recv = Vec::with_capacity(cols.len());
    for (col, looks) in cols.iter().zip(&mut read) {
        let k = arrive::stack_keeper(&col.files).filter(|&k| arrive::receiver([col.files[k].can]) == Some(0));
        recv.push(k.and_then(|k| looks[k].take()));
    }
    Ok(Fill { cols: cols.iter().map(arrive::ColAll::as_col).collect(), bin, recv, gives })
}
