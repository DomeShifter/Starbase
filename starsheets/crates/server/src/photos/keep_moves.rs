//! Card 319 v3 S5a + S5b: what a v3 Look-alikes Keep moves from each binned copy onto a kept
//! copy (spec rule 8), all or nothing (rule 9), and its Undo.
//!
//! Target (rule 8): the binned copy's version best when it is kept and mine, else the
//! highest-ranked kept copy of mine in that version, else the group's. Moved: the date, place and
//! camera the target has not recorded (from the highest-ranked binned copy that has them), people
//! names (into the Keep record in the target's sidecar, read back by the "No people tags" check),
//! a rating when the target has none (the highest), my stars and my albums. Never into the picture
//! file, never another person's copy or album. Order: the undo record (with each sidecar's bytes
//! before) is saved first; then every sidecar; then the stars and album rows. Any failure puts back
//! what was written and refuses (409), nothing binned. Undo takes out only this Keep's record and
//! the star and album rows it added that are still there.

use std::collections::HashSet;

use axum::{body::Body, http::Response};
use base64::Engine;
use serde_json::{Value, json};

use super::super::edits::{Look, look};
use super::super::lookalike_keep::GroupSnap;
use super::super::service;
use super::Details;
use super::sidecar::{MAX_LABEL, MAX_LABELS};
use super::{Added, Done, Dup, Field, Plan, TEXTS, copy_of, has, keep_bytes, take, text, unbin_one, undo_bytes, write};
use crate::{App, auth, send_json, sharing};
use starbase_design::lookalike_arrive as arrive;

pub const MOVE_FAIL: &str = "Couldn't add the details to the kept copy. Nothing was binned.";
const UNDO_LEFT: &str = "The copies are back. A kept copy changed since, so some details added to it were left.";
/// Review r887 L3: a copy that didn't come back keeps the details on the kept copy.
const UNDO_NOT_ALL: &str = "Some copies couldn't come back, so the details added to the kept copy were left.";

/// Review r887 M1: a binned copy's labels that can't reach the kept copy refuse the Keep.
fn clash(path: &str, why: &str) -> Response<Body> {
    let name = path.rsplit('/').next().unwrap_or(path);
    send_json(&json!({"error": format!("Nothing was binned: {name} {why}.")}), 409)
}
/// The most undo records kept per person (the oldest go first).
const MAX_RECORDS: usize = 50;

/// A sidecar this Keep wrote: (kept copy id, bytes before, bytes written).
type Written = (String, Option<Vec<u8>>, Option<Vec<u8>>);

/// One kept copy and the binned copies moving onto it (best-ranked first).
struct Target {
    id: String,
    from: Vec<String>,
}

/// Review r906: the group's columns as `lookalike_arrive` reads them, worked out again from the
/// disk now with the page's own definitions (receiver = first file that is mine AND I may edit;
/// `has` = that file's own details; `details` = what its binned files give). Err (409, nothing
/// binned) when a receiver or its folder's sharing is not what the page showed (L3).
struct Live {
    cols: Vec<arrive::Col>,
    bin: Vec<bool>,
    /// Each column's receiver: (file id, its look, its copy as read now).
    recv: Vec<Option<(String, Look, Dup)>>,
}

/// `what` changed since the page (said in the reply, for the log; the words stay the group's).
pub(super) fn changed(what: &str) -> Response<Body> {
    send_json(&json!({"error": super::super::lookalike_keep::CHANGED, "reload": true, "changed": what}), 409)
}

fn live(
    a: &App,
    me: Option<&auth::User>,
    g: &GroupSnap,
    going: &HashSet<&str>,
    dups: &[(String, Dup)],
    protect: &super::super::dups_keep::Protect,
) -> Result<Live, Response<Body>> {
    let det = |d: &Details| arrive_details(d);
    let mut out = Live { cols: Vec::new(), bin: Vec::new(), recv: Vec::new() };
    for (k, c) in g.v3.iter().enumerate() {
        // Each file as `lookalike_arrive::receiver` reads it: own space, may edit, and (M3) its
        // folder takes a write and its sidecar reads: what `mine_ok` needs to write it, and what
        // the page's `edits::receivable` reads. A file that is not mine or can't be read: no.
        let mut looks: Vec<Option<Look>> = Vec::with_capacity(c.files.len());
        let mut cans: Vec<arrive::Can> = Vec::with_capacity(c.files.len());
        for fid in &c.files {
            let mine = g.files.iter().find(|f| &f.id == fid).is_some_and(|f| protect.not_mine(&f.path).is_none());
            let l = if mine { look(a, me, fid).ok() } else { None };
            cans.push(l.as_ref().map_or_else(arrive::Can::default, |l| arrive::Can {
                own: true,
                may_edit: l.may_edit,
                writable: l.read_only.is_none() && l.disk.is_ok(),
            }));
            looks.push(l);
        }
        // Card 368 S8-2 (D5): the stack's one file when it can take details, as on the page
        // (`stack_keeper` over the page's files with what may be done to them now). An answer
        // with no plan (Exact copies: one file per column) takes its first file that can.
        let at = match g.fill.get(k).filter(|p| p.files.len() == c.files.len()) {
            Some(p) => {
                let files: Vec<arrive::File> = p.files.iter().zip(&cans).map(|(f, can)| arrive::File { can: *can, ..f.clone() }).collect();
                arrive::stack_keeper(&files).filter(|&i| arrive::receiver([files[i].can]) == Some(0))
            }
            None => arrive::receiver(cans.iter().copied()),
        };
        let recv = at.and_then(|i| {
            let l = looks[i].take()?;
            let d = copy_of(&l, &c.files[i]);
            Some((c.files[i].clone(), l, d))
        });
        if recv.as_ref().map(|r| &r.0) != c.receiver.as_ref() {
            return Err(changed(&format!("receiver of {}: {:?} now, {:?} on the page", c.id, recv.as_ref().map(|r| &r.0), c.receiver)));
        }
        let mut gives = starbase_design::lookalike_rule::Details::default();
        for (_, d) in dups.iter().filter(|(id, _)| c.files.contains(id)) {
            let x = det(&d.d);
            gives = starbase_design::lookalike_rule::Details {
                date: gives.date || x.date,
                place: gives.place || x.place,
                camera: gives.camera || x.camera,
            };
        }
        out.cols.push(arrive::Col {
            version: c.version,
            version_best: g.v3.iter().position(|x| x.id == c.version_best).unwrap_or(usize::MAX),
            mine: recv.is_some(),
            details: gives,
            has: recv.as_ref().map(|r| det(&r.2.d)).unwrap_or_default(),
            moment: c.moment,
        });
        out.bin.push(c.files.iter().any(|f| going.contains(f.as_str())));
        out.recv.push(recv);
    }
    Ok(out)
}

/// The date, place and camera a copy has recorded, as `lookalike_arrive` reads them.
fn arrive_details(d: &Details) -> starbase_design::lookalike_rule::Details {
    starbase_design::lookalike_rule::Details { date: has(Field::Date, d), place: has(Field::Place, d), camera: has(Field::Camera, d) }
}

/// A file's people names and rating as the marks reader stored them (None: unknown).
fn marks_of(a: &App, path: &str) -> Option<(Vec<String>, i32)> {
    let got = service(&a.store)?.with_db(|ix| {
        let thumb: String = ix.conn().query_row("SELECT COALESCE(thumb, hash) FROM photos WHERE path = ?1", [path], |r| r.get(0)).ok()?;
        // Tri-state (card 177): never read, or a DB error = unknown, never "no tags".
        let q = "SELECT people, rating, marks_version FROM lookalike_shot WHERE thumb = ?1";
        match ix.conn().query_row(q, [&thumb], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<i32>>(1)?, r.get::<_, Option<i64>>(2)?))) {
            Ok(row) => Some(Some(row)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Some(None),
            Err(_) => None,
        }
    })?;
    // Card 319 S9: the reader keeps marks only for pictures in a look-alike pair; an Exact copy
    // (one picture, no pair) has no row, so its marks are read from the file now, by the same reader.
    let Some((people, rating, version)) = got else { return marks_now(a, path) };
    version?;
    let names: Vec<String> = match people {
        Some(p) => serde_json::from_str(&p).ok()?,
        None => Vec::new(),
    };
    Some((names, rating.unwrap_or(0)))
}

/// [`marks_of`] read from the picture itself (the back-fill's own reading: the header, or the
/// whole file when the header was cut before its EXIF/XMP). None: it can't be read.
fn marks_now(a: &App, path: &str) -> Option<(Vec<String>, i32)> {
    use super::super::copy_marks as cm;
    let read = |cap: u64| -> Option<Vec<u8>> {
        let f = a.store.open_safe(path)?;
        let mut buf = Vec::new();
        std::io::Read::read_to_end(&mut std::io::Read::take(f, cap), &mut buf).ok()?;
        Some(buf)
    };
    let mut buf = read(cm::HEADER_CAP)?;
    if buf.len() as u64 >= cm::HEADER_CAP && !cm::header_complete(&buf) {
        buf = read(super::super::MAX_FILE)?;
    }
    if buf.is_empty() {
        return None;
    }
    let m = cm::copy_marks(&buf);
    Some((m.people.unwrap_or_default(), m.rating.unwrap_or(0)))
}

/// A copy's names (its file's and those Keep moved onto it) and its rating (sidecar first).
/// None (refuse) when anything can't be read: the sidecar or its folder, the picture, the marks,
/// or a sidecar that names a rating the reader can't parse (whatever edits it also holds).
fn own(a: &App, l: &Look) -> Option<(Vec<String>, i32)> {
    if l.disk.is_err() || l.file.is_none() {
        return None;
    }
    if let Some(b) = l.bytes() {
        let props = super::sidecar::simple_values(b).ok()?;
        let named = props.iter().any(|p| p.0 == super::XMP && p.1 == "Rating");
        if !named && String::from_utf8_lossy(b).contains("Rating") {
            return None;
        }
    }
    let (mut names, file_rating) = marks_of(a, &l.path)?;
    for n in super::keep_people(l.bytes()) {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    let side = match l.bytes().and_then(|b| super::sidecar::simple_value(b, super::XMP, "Rating")) {
        Some(v) => Some(v.trim().parse::<f32>().ok()?),
        None => None,
    };
    Some((names, side.map_or(file_rating, |r| r as i32)))
}

/// `who`'s albums; None when the file can't be read (never "no albums", card 177).
fn albums_of(a: &App, who: &str) -> Option<Vec<Value>> {
    super::super::albums::try_load_for(a, who).ok()
}

/// My starred items; None when my settings can't be read.
fn stars_of(a: &App, u: &auth::User) -> Option<Vec<String>> {
    let p = crate::spaces::try_prefs_strict(&a.store, &u.username).ok()?;
    match p.get("starred") {
        None => Some(Vec::new()),
        Some(Value::Array(v)) => v.iter().map(|x| x.as_str().map(str::to_string)).collect(),
        Some(_) => None,
    }
}

fn mine_ok(l: &Look, protect: &super::super::dups_keep::Protect) -> bool {
    l.may_edit && l.read_only.is_none() && l.disk.is_ok() && protect.not_mine(&l.path).is_none()
}

fn fail() -> Response<Body> {
    send_json(&json!({"error": MOVE_FAIL}), 409)
}

#[cfg(test)]
fn failing(path: &std::path::Path) -> bool {
    super::FAIL_WRITE.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|p| std::path::Path::new(p) == path)
}
#[cfg(not(test))]
fn failing(_: &std::path::Path) -> bool {
    false
}

/// Where `who`'s Undo of Keep is kept.
pub fn undo_file(store: &crate::store::Store, who: &str) -> std::path::PathBuf {
    let hex: String = who.bytes().map(|b| format!("{b:02x}")).collect();
    store.meta().join(format!("keep-undo-{hex}.json"))
}

fn undo_path(a: &App, who: &str) -> std::path::PathBuf {
    undo_file(&a.store, who)
}

fn records(a: &App, who: &str) -> Vec<Value> {
    a.store.load_json(&undo_path(a, who)).remove("records").and_then(|v| v.as_array().cloned()).unwrap_or_default()
}

fn save_records(a: &App, who: &str, mut list: Vec<Value>) -> bool {
    let over = list.len().saturating_sub(MAX_RECORDS);
    list.drain(..over);
    a.store.save_json(&undo_path(a, who), &json!({"records": list})).is_ok()
}

/// What `run` did: the Keep's id (None: nothing moved) and the toast's words.
pub struct Moved {
    pub keep_id: Option<String>,
    pub say: String,
    /// Card 368 S8-2: the identical files of kept stacks that go to the Bin too (checked, their
    /// marks moved); empty without `"one": 1`.
    pub stack: Vec<String>,
    /// Card 368 S10: what went to the Bin with the copies (`{"from", "field"}`, the list the page
    /// warned of); empty without `"fill"`.
    pub lost: Vec<Value>,
}

/// Rule 8 + rule 9 (iii)-(vi) for the files about to be binned (`ids`, `(file, rated)`). Err:
/// nothing binned.
///
/// Card 368 S4a-1: `fill` (`Some(the request's "shown" list)` for a Keep with `"fill": 2`)
/// takes the date, place and camera from the giver rule's plan instead (`keep_fill.rs`: every
/// kept copy's one file, from any copy, checked against the disk and the page); everything else
/// (the undo record first, all or nothing, text, labels, people, rating, stars, albums, Undo) is
/// this same code. `None`: today's Keep, unchanged.
pub fn run(
    a: &App,
    me: Option<&auth::User>,
    g: &GroupSnap,
    ids: &mut [(super::super::lookalike_keep::FileSnap, bool)],
    protect: &super::super::dups_keep::Protect,
    fill: Option<(&Value, bool, &Value)>,
    one: Option<&Value>,
) -> Result<Moved, Response<Body>> {
    let who = super::super::dups_keep::album_key(me).to_string();
    let rank = |id: &str| g.v3.iter().position(|c| c.files.iter().any(|x| x == id)).unwrap_or(usize::MAX);
    ids.sort_by_key(|(f, _)| rank(&f.id));
    let going: HashSet<&str> = ids.iter().map(|(f, _)| f.id.as_str()).collect();
    // Every binned copy as read now (its look and details), best-ranked first.
    let mut read: Vec<(String, Look, Dup)> = Vec::new();
    for (f, _) in ids.iter() {
        let o = look(a, me, &f.id).map_err(|_| fail())?;
        let d = copy_of(&o, &f.id);
        read.push((f.id.clone(), o, d));
    }
    let dups: Vec<(String, Dup)> = read.iter().map(|(id, _, d)| (id.clone(), d.clone())).collect();
    // Review r906: the page's own functions decide the target and what arrives (L1, L2), on the
    // columns as they are now; a moment photo moves nothing (M2). The place moves into a shared
    // folder too (James 2026-12-12: "Copy the location.").
    let (lv, gives, stack, lost) = match fill {
        Some(shown) => {
            let f = super::fill::live(a, me, g, &going, protect, shown, one)?;
            (Live { cols: f.cols, bin: f.bin, recv: f.recv }, Some(f.gives), f.stack, f.lost)
        }
        None => (live(a, me, g, &going, &dups, protect)?, None, Vec::new(), Vec::new()),
    };
    let col_of = |id: &str| g.v3.iter().position(|c| c.files.iter().any(|x| x == id));
    let arr = arrive::arriving(&lv.cols, &lv.bin);
    let mut targets: Vec<(usize, Target)> = Vec::new();
    for (id, _, _) in &read {
        let k = col_of(id).ok_or_else(fail)?;
        if lv.cols[k].moment {
            continue;
        }
        // No target: only moment photos of mine stay (rule 7 already refused "none of mine"); a
        // moment photo receives nothing, so this copy's details go to the Bin with it.
        let Some(t) = arrive::target(&lv.cols, k, &lv.bin) else { continue };
        let rid = lv.recv[t].as_ref().map(|r| r.0.clone()).ok_or_else(fail)?;
        match targets.iter_mut().find(|x| x.0 == t) {
            Some(x) => x.1.from.push(id.clone()),
            None => targets.push((t, Target { id: rid, from: vec![id.clone()] })),
        }
    }
    // Card 368 S4a-1: a kept copy that receives a detail is written too when no binned copy
    // moves onto it (a kept copy or someone else's gives).
    for (t, _) in gives.iter().flatten().enumerate().filter(|(_, list)| !list.is_empty()) {
        if !targets.iter().any(|x| x.0 == t) {
            let rid = lv.recv[t].as_ref().map(|r| r.0.clone()).ok_or_else(fail)?;
            targets.push((t, Target { id: rid, from: Vec::new() }));
        }
    }
    // Card 368 S8-2 (P13, D5; James Q1 "Only one and only 1 is kept."): each identical file of a
    // kept stack that goes is checked now, before anything is written: mine and I may bin it, its
    // details file reads, and it is proven the same bytes as the one file and not the one file
    // under a second name. Anything else refuses the whole Keep, nothing written or binned. Its
    // details came in the plan (`gives`); its text, labels, people, rating, star and albums move
    // onto the one file like a binned copy's, and it goes to the Bin after the writes.
    for (t, id) in &stack {
        let refuse = |why: &str| changed(&format!("identical file {id}: {why}"));
        let rid = lv.recv[*t].as_ref().map(|r| r.0.clone()).ok_or_else(|| refuse("its stack has no one file"))?;
        let o = look(a, me, id).map_err(|_| refuse("can't be read"))?;
        if !mine_ok(&o, protect) || super::super::dups_keep::keep_reason(&o).is_some_and(|w| w != super::super::dups_keep::RATED) {
            return Err(refuse("can't be binned, or its details file holds edits or can't be read"));
        }
        super::super::dups_keep::prove_identical(a, me, &rid, id).map_err(|w| refuse(&w))?;
        let d = copy_of(&o, id);
        read.push((id.clone(), o, d));
        match targets.iter_mut().find(|x| x.0 == *t) {
            Some(x) => x.1.from.push(id.clone()),
            None => targets.push((*t, Target { id: rid, from: vec![id.clone()] })),
        }
    }
    let keep_id = super::new_keep_id();
    let mut plans: Vec<(String, Look, Plan)> = Vec::new();
    for (tk, t) in &targets {
        let Some((_, l, kept)) = &lv.recv[*tk] else { return Err(fail()) };
        if !mine_ok(l, protect) {
            return Err(fail());
        }
        let (names, rating) = own(a, l).ok_or_else(fail)?;
        let mut p = Plan { new: kept.d.clone(), ..Plan::default() };
        let mut from: Vec<(Dup, Vec<String>, i32)> = Vec::new();
        let mut paths: Vec<String> = Vec::new();
        for id in &t.from {
            let Some((_, o, d)) = read.iter().find(|r| &r.0 == id) else { return Err(fail()) };
            let (n, r) = own(a, o).ok_or_else(fail)?;
            from.push((d.clone(), n, r));
            paths.push(o.path.clone());
        }
        // Card 368 S4a-1, a filling Keep: exactly the plan's arrivals for this column, each value
        // as `keep_fill::live` read it from its giver now. A junk date or half a place of the
        // kept copy's own is written over (the rule lists it as arriving); Undo puts it back.
        // Card 368 S9 (`"fill": 3`): a replaced date writes over the kept copy's own date, which
        // the record keeps for Info; Undo puts the details file back as it was.
        for x in gives.iter().flat_map(|gv| &gv[*tk]) {
            if x.replace {
                p.was_date.clone_from(&p.new.taken);
            }
            take(x.field, &mut p.new, &x.d);
            p.added.push(Added { field: x.field, from: x.from.clone(), replaced: x.replace, count: 1 });
        }
        // Date, place and camera: exactly what `arriving` lists for this column (the page's
        // list), each from the first binned file of the named column that has it.
        for x in arr[*tk].iter().filter(|_| gives.is_none()) {
            let field = match x.field {
                arrive::Field::Date => Field::Date,
                arrive::Field::Place => Field::Place,
                arrive::Field::Camera => Field::Camera,
            };
            if has(field, &kept.d) {
                continue;
            }
            let src =
                super::super::best_copy::mover(from.iter().filter(|(d, _, _)| col_of(&d.id) == Some(x.from)).map(|f| (f.0.id.as_str(), f)), |f| {
                    has(field, &f.0.d)
                })
                .ok_or_else(fail)?;
            take(field, &mut p.new, &src.0.d);
            p.added.push(Added { field, from: src.0.folder.clone(), replaced: false, count: 1 });
        }
        // Typed text (title, caption, subject, copyright, artist, licence) fills what the kept copy
        // lacks. James 2026-12-11: when both have different text, the kept copy's text wins and
        // the other text goes to the Bin with its copy (no refusal).
        for field in TEXTS {
            for (d, _, _) in &from {
                let empty = |v: Option<&str>| v.map(str::trim).is_none_or(str::is_empty);
                if !empty(text(field, &d.d)) && empty(text(field, &p.new)) {
                    take(field, &mut p.new, &d.d);
                    p.added.push(Added { field, from: d.folder.clone(), replaced: false, count: 1 });
                }
            }
        }
        // Labels: all of them (no repeats, any case); one that can't be added refuses the Keep.
        let mut n_labels = 0;
        let mut labels_from: Option<String> = None;
        for ((d, _, _), path) in from.iter().zip(&paths) {
            for l in d.d.labels.iter().map(|l| l.trim()).filter(|l| !l.is_empty()) {
                if p.new.labels.iter().any(|k| k.eq_ignore_ascii_case(l)) {
                    continue;
                }
                if l.chars().count() > MAX_LABEL || p.new.labels.len() >= MAX_LABELS {
                    return Err(clash(path, "has labels the kept copy has no room for"));
                }
                p.new.labels.push(l.to_string());
                labels_from.get_or_insert_with(|| d.folder.clone());
                n_labels += 1;
            }
        }
        if let Some(f) = labels_from {
            p.added.push(Added { field: Field::Labels, from: f, replaced: false, count: n_labels });
        }
        for (d, n, _) in &from {
            for x in n {
                if names.contains(x) || p.people.contains(x) {
                    continue;
                }
                p.people.push(x.clone());
                if !p.added.iter().any(|a| a.field == Field::People) {
                    p.added.push(Added { field: Field::People, from: d.folder.clone(), replaced: false, count: 0 });
                }
            }
        }
        let top = from.iter().map(|x| x.2).max().unwrap_or(0);
        if rating == 0 && top > 0 {
            p.rating = Some(top);
            let d = from.iter().find(|x| x.2 == top).map(|x| x.0.folder.clone()).unwrap_or_default();
            p.added.push(Added { field: Field::Rating, from: d, replaced: false, count: 1 });
        }
        plans.push((t.id.clone(), look(a, me, &t.id).map_err(|_| fail())?, p));
    }
    let binned: HashSet<String> = ids.iter().map(|(f, _)| f.id.clone()).chain(stack.iter().map(|(_, id)| id.clone())).collect();
    let stack: Vec<String> = stack.into_iter().map(|(_, id)| id).collect();
    let target_for = |id: &str| targets.iter().find(|t| t.1.from.iter().any(|x| x == id)).map(|t| t.1.id.clone());
    // Stars and albums: mine only (S5b).
    let starred: Vec<String> = match me {
        Some(u) => stars_of(a, u).ok_or_else(fail)?,
        None => Vec::new(),
    };
    let mut stars: Vec<String> = Vec::new();
    for id in binned.iter().filter(|id| starred.contains(&format!("f:{id}"))) {
        let Some(t) = target_for(id.as_str()) else { continue };
        let item = format!("f:{t}");
        if !starred.contains(&item) && !stars.contains(&item) {
            stars.push(item);
        }
    }
    let mut albums = albums_of(a, &who).ok_or_else(fail)?;
    let mut album_rows: Vec<(String, String)> = Vec::new();
    for al in albums.iter_mut() {
        let files = super::super::albums::files_of(al);
        let mut add: Vec<String> = files.iter().filter(|f| binned.contains(*f)).filter_map(|f| target_for(f.as_str())).collect();
        add.dedup();
        for t in add.into_iter().filter(|t| !files.contains(t)) {
            if album_rows.iter().any(|(x, y)| Some(x.as_str()) == al["id"].as_str() && *y == t) {
                continue;
            }
            album_rows.push((al["id"].as_str().unwrap_or_default().to_string(), t.clone()));
            if let Some(list) = al["files"].as_array_mut() {
                list.push(json!(t));
            }
        }
    }
    // Rule 9 (iv): the undo record first, with every sidecar as it is now.
    let b64 = base64::engine::general_purpose::STANDARD;
    let written_targets: Vec<Value> = plans
        .iter()
        .filter(|(_, _, p)| !p.added.is_empty())
        .map(|(id, l, _)| json!({"id": id, "before": l.bytes().map(|b| b64.encode(b))}))
        .collect();
    if written_targets.is_empty() && stars.is_empty() && album_rows.is_empty() {
        return Ok(Moved { keep_id: None, say: other_albums(a, &who, &binned), stack, lost });
    }
    let mut list = records(a, &who);
    list.push(json!({"keep_id": keep_id, "targets": written_targets, "stars": stars, "albums": album_rows}));
    if !save_records(a, &who, list) {
        return Err(fail());
    }
    // Rule 9 (v): every sidecar; a failure puts back the ones written.
    let mut done: Vec<Written> = Vec::new();
    let mut words: Vec<Added> = Vec::new();
    let back = |a: &App, done: &[Written]| {
        for (id, before, now) in done.iter().rev() {
            if let Ok(l) = look(a, me, id)
                && l.bytes().map(<[u8]>::to_vec) == *now
                && let Ok((_, side)) = write(&l, before.clone())
            {
                index(a, &l.path, &side);
            }
        }
        drop_record(a, &who, &keep_id);
    };
    for (id, l, p) in &plans {
        if p.added.is_empty() {
            continue;
        }
        let out = keep_bytes(l.bytes(), p, &keep_id);
        let ok = match out {
            Ok(Some(out)) if !failing(&a.store.full(&l.path)) => write(l, Some(out.clone())).ok().map(|(_, side)| (out, side)),
            _ => None,
        };
        let Some((out, side)) = ok else {
            back(a, &done);
            return Err(fail());
        };
        index(a, &l.path, &side);
        done.push((id.clone(), l.bytes().map(<[u8]>::to_vec), Some(out)));
        words.extend(p.added.iter().cloned());
    }
    // Rule 9 (vi): stars, then the album rows; a failure takes the stars out again.
    let set_stars = |on: bool| -> bool {
        let Some(u) = me else { return stars.is_empty() };
        crate::spaces::update_prefs(&a.store, &u.username, |p| {
            let mut list: Vec<String> =
                p.get("starred").and_then(Value::as_array).into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
            list.retain(|i| !stars.contains(i));
            if on {
                for (i, s) in stars.iter().enumerate() {
                    list.insert(i, s.clone());
                }
            }
            p.insert("starred".into(), json!(list));
        })
        .is_ok()
    };
    if !stars.is_empty() && !set_stars(true) {
        back(a, &done);
        return Err(fail());
    }
    if !album_rows.is_empty() {
        // Review r887 L4: the albums file read again just before the save, so a change made in
        // another tab since the plan isn't overwritten (the albums API itself has no lock).
        let path = super::super::albums::path_for(&a.store, &who);
        let fresh = albums_of(a, &who).map(|mut list| {
            for (aid, t) in &album_rows {
                if let Some(files) = list.iter_mut().find(|al| al["id"].as_str() == Some(aid.as_str())).and_then(|al| al["files"].as_array_mut())
                    && !files.iter().any(|f| f.as_str() == Some(t.as_str()))
                {
                    files.push(json!(t));
                }
            }
            list
        });
        let saved = fresh.is_some_and(|list| !failing(&path) && super::super::albums::save_for(a, &who, list).is_ok());
        if !saved {
            set_stars(false);
            back(a, &done);
            return Err(fail());
        }
    }
    let mut parts: Vec<String> = Vec::new();
    let order = [Field::Date, Field::Place, Field::Camera].into_iter().chain(TEXTS).chain([Field::Labels, Field::People, Field::Rating]);
    // Card 368 S9: a replaced date has its own sentence, never "moved".
    let changed_dates = words.iter().filter(|x| x.replaced && x.field == Field::Date).count();
    words.retain(|x| !(x.replaced && x.field == Field::Date));
    for w in order {
        let count: usize = words.iter().filter(|x| x.field == w).map(|x| x.count).sum();
        if words.iter().any(|x| x.field == w) {
            parts.push(super::say(&[Added { field: w, from: String::new(), replaced: false, count }]).trim_start_matches("Added ").to_string());
        }
    }
    let n = |k: usize, one: &str| if k == 1 { format!("1 {one}") } else { format!("{k} {one}s") };
    if !stars.is_empty() {
        parts.push(n(stars.len(), "star"));
    }
    if !album_rows.is_empty() {
        parts.push(n(album_rows.len(), "album"));
    }
    let mut say = if parts.is_empty() { String::new() } else { format!("Moved to the kept copy: {}.", parts.join(", ")) };
    if changed_dates > 0 {
        say = format!("{say} Date changed on {}.", n(changed_dates, "file")).trim().to_string();
    }
    let others = other_albums(a, &who, &binned);
    if !others.is_empty() {
        say = format!("{say} {others}").trim().to_string();
    }
    Ok(Moved { keep_id: Some(keep_id), say, stack, lost })
}

fn index(a: &App, path: &str, side: &super::super::index::Side) {
    let _ = service(&a.store).filter(|s| s.covers(path)).and_then(|s| s.edits_saved(path, side));
}

fn drop_record(a: &App, who: &str, keep_id: &str) -> Option<Value> {
    let mut list = records(a, who);
    let at = list.iter().position(|r| r["keep_id"] == keep_id)?;
    let rec = list.remove(at);
    save_records(a, who, list).then_some(rec)
}

/// "1 copy was in ben's album." Other people's albums are never written; only their owner is
/// named, never an album's name.
fn other_albums(a: &App, who: &str, binned: &HashSet<String>) -> String {
    let mut out = Vec::new();
    for u in auth::users(&a.store).into_iter().filter(|u| u.username != who) {
        let Some(theirs) = albums_of(a, &u.username) else {
            out.push(format!("{}'s albums couldn't be checked.", u.username));
            continue;
        };
        let ids: HashSet<String> = theirs.iter().flat_map(super::super::albums::files_of).collect();
        let k = binned.iter().filter(|b| ids.contains(*b)).count();
        if k == 1 {
            out.push(format!("1 copy was in {}'s album.", u.username));
        } else if k > 1 {
            out.push(format!("{k} copies were in {}'s albums.", u.username));
        }
    }
    out.join(" ")
}

/// Undo of a v3 Keep (`{keep_id, binned}`): the copies come back (as the old Undo), then each kept
/// copy's sidecar loses only this Keep's record and the fields still holding our values, then the
/// stars and album rows this Keep added come out. Only the person's own undo record is read.
pub fn undo(a: &App, me: Option<&auth::User>, v: &Value) -> Done {
    // Review r887 L1: under the person's Keep lock, like Keep, so the undo record's
    // read-modify-write can't race a Keep or a second Undo.
    let user = super::super::lookalike_keep::owner(&a.store.root, &me.map(|u| u.username.clone()).unwrap_or_default());
    let lock = super::super::lookalike_keep::keep_lock(&user);
    let _one = lock.lock().unwrap_or_else(|e| e.into_inner());
    let protect = super::super::dups_keep::Protect::load(a, me);
    let acc = sharing::Access::new(&a.store, a.auth, me);
    let (mut back, mut not_back) = (Vec::new(), Vec::new());
    for item in v["binned"].as_array().into_iter().flatten().take(super::MAX_COPIES) {
        match unbin_one(a, &acc, &protect, item, true).or_else(|e| unbin_one(a, &acc, &protect, item, false).map_err(|_| e)) {
            Ok(b) => back.push(b),
            Err(why) => not_back.push(json!({"bin": item["bin"], "error": why})),
        }
    }
    super::index_back(a, &back);
    let who = super::super::dups_keep::album_key(me).to_string();
    let keep_id = v["keep_id"].as_str().unwrap_or_default();
    let mut left = false;
    // Review r887 L3: a copy that didn't come back keeps what moved (its record stays).
    if !keep_id.is_empty() && !not_back.is_empty() {
        return Ok((json!({"unbinned": back, "not_unbinned": not_back, "say": UNDO_NOT_ALL}), None));
    }
    // Review r887 L2: a record that is gone (trimmed) or can't be dropped reverses nothing and says so.
    let rec = (!keep_id.is_empty()).then(|| drop_record(a, &who, keep_id));
    left |= matches!(rec, Some(None));
    if let Some(rec) = rec.flatten() {
        for t in rec["targets"].as_array().into_iter().flatten() {
            let Some(id) = t["id"].as_str() else { continue };
            let done = look(a, me, id).ok().filter(|l| mine_ok(l, &protect)).and_then(|l| {
                let (out, _, gone) = undo_bytes(l.bytes(), keep_id).ok()??;
                let (_, side) = write(&l, out).ok()?;
                index(a, &l.path, &side);
                Some(gone.is_empty())
            });
            left |= done != Some(true);
        }
        let stars: Vec<String> = rec["stars"].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_string)).collect();
        if let (Some(u), false) = (me, stars.is_empty()) {
            let _ = crate::spaces::update_prefs(&a.store, &u.username, |p| {
                let mut list: Vec<String> =
                    p.get("starred").and_then(Value::as_array).into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
                list.retain(|i| !stars.contains(i));
                p.insert("starred".into(), json!(list));
            });
        }
        let rows: Vec<(String, String)> = serde_json::from_value(rec["albums"].clone()).unwrap_or_default();
        if !rows.is_empty() {
            let Some(mut albums) = albums_of(a, &who) else {
                return Ok((json!({"unbinned": back, "not_unbinned": not_back, "say": UNDO_LEFT}), None));
            };
            let mut changed = false;
            for al in albums.iter_mut() {
                let aid = al["id"].as_str().unwrap_or_default().to_string();
                if let Some(list) = al["files"].as_array_mut() {
                    let n = list.len();
                    list.retain(|f| !rows.iter().any(|(x, y)| *x == aid && f.as_str() == Some(y.as_str())));
                    changed |= list.len() != n;
                }
            }
            if changed {
                left |= super::super::albums::save_for(a, &who, albums).is_err();
            }
        }
    }
    let say = if left { UNDO_LEFT } else { "" };
    Ok((json!({"unbinned": back, "not_unbinned": not_back, "say": say}), None))
}
