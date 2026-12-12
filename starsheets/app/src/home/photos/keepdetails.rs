//! Duplicates > Keep: the details the kept copy gets (card 260 slice 3). The server decides
//! (`POST api/photos/duplicates/preview`, same body as `.../keep`); this file only turns its
//! reply into the summary line, the Compare details options, the choices sent back and the toast.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // wired into the Look-alikes screen next

use std::collections::BTreeMap;

use serde_json::{Value as Json, json};

/// The fields Compare details lists, in its order (server `Field` names).
pub const FIELDS: [&str; 5] = ["date", "place", "camera", "title", "caption"];

/// One copy's details as the server read them (sidecar first, then the file).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct D {
    pub taken: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub alt: Option<f64>,
    /// The place's name, from the server's place names (Photos' Info and Places use the same).
    pub place: Option<String>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub title: String,
    pub caption: String,
    pub labels: Vec<String>,
}

fn d_of(v: &Json) -> D {
    let s = |k: &str| v[k].as_str().filter(|s| !s.trim().is_empty()).map(str::to_string);
    D {
        taken: s("taken"),
        lat: v["lat"].as_f64(),
        lon: v["lon"].as_f64(),
        alt: v["alt"].as_f64(),
        place: s("place"),
        make: s("make"),
        model: s("model"),
        title: s("title").unwrap_or_default(),
        caption: s("caption").unwrap_or_default(),
        labels: v["labels"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(str::to_string)).collect(),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Copy {
    pub id: String,
    pub folder: String,
    pub d: D,
    /// When the file was last saved (UTC), for "Not offered" in Compare details.
    pub saved: Option<String>,
}

/// The server's preview: copies (the kept one first), the details after Keep, what is added.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preview {
    pub copies: Vec<Copy>,
    /// Every copy of the group, ticked or not (card 319 S0): only for the details line.
    pub all: Vec<Copy>,
    /// Copies the server could not read: the line then never says "every copy".
    pub unread: usize,
    pub new: D,
    /// (field, from folder, replaced, count)
    pub added: Vec<(String, String, bool, usize)>,
    pub say: String,
    pub etag: String,
    pub writable: bool,
    pub reason: Option<String>,
}

fn copies_of(v: &Json) -> Vec<Copy> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|c| Copy {
            id: c["id"].as_str().unwrap_or("").into(),
            folder: c["folder"].as_str().unwrap_or("").into(),
            d: d_of(&c["d"]),
            saved: c["saved"].as_str().map(str::to_string),
        })
        .collect()
}

impl Preview {
    /// The copy `id` as the answer read it, for its tile's date/place/camera lines: the kept and
    /// ticked copies are in `copies`, an unticked column (a stack that stays) only in `all`
    /// (card 319 live bug, 11 Dec: such a stack read "No date / No place / No camera").
    pub fn copy(&self, id: &str) -> Option<&Copy> {
        self.copies.iter().chain(&self.all).find(|c| c.id == id)
    }
    pub fn parse(v: &Json) -> Preview {
        Preview {
            copies: copies_of(&v["copies"]),
            all: copies_of(&v["all"]),
            unread: v["unread"].as_u64().unwrap_or(0) as usize,
            new: d_of(&v["new"]),
            added: v["added"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|a| {
                    (
                        a["field"].as_str().unwrap_or("").into(),
                        a["from"].as_str().unwrap_or("").into(),
                        a["replaced"].as_bool().unwrap_or(false),
                        a["count"].as_u64().unwrap_or(1) as usize,
                    )
                })
                .collect(),
            say: v["say"].as_str().unwrap_or("").into(),
            etag: v["etag"].as_str().unwrap_or("").into(),
            writable: v["writable"].as_bool().unwrap_or(false),
            reason: v["reason"].as_str().map(str::to_string),
        }
    }
}

/// "Sat 1 Jun 2019, 14:03" from `2019-06-01T14:03:00[+01:00]`.
pub fn when(t: &str) -> String {
    use starbase_design::days::{MONTHS, day, weekday};
    const WD: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let n = |a: usize, b: usize| t.get(a..b).and_then(|s| s.parse::<i64>().ok());
    match (n(0, 4), n(5, 7), n(8, 10)) {
        (Some(y), Some(m), Some(dd)) if (1..=12).contains(&m) => {
            let wd = WD[weekday(day(y, m, dd)).clamp(0, 6) as usize];
            let mon: String = MONTHS[m as usize - 1].chars().take(3).collect();
            let hm = t.get(11..16).map(|s| format!(", {s}")).unwrap_or_default();
            format!("{wd} {dd} {mon} {y}{hm}")
        }
        _ => t.to_string(),
    }
}

/// The value one field shows, or None when the copy has none.
pub fn value(field: &str, d: &D) -> Option<String> {
    match field {
        "date" => d.taken.as_deref().map(when),
        "place" => d.place.clone().or_else(|| coords(d)),
        "camera" => match (&d.make, &d.model) {
            (Some(m), Some(o)) if o.starts_with(m.as_str()) => Some(o.clone()),
            (Some(m), Some(o)) => Some(format!("{m} {o}")),
            (a, b) => a.clone().or(b.clone()),
        },
        "title" => Some(d.title.clone()).filter(|s| !s.is_empty()),
        "caption" => Some(d.caption.clone()).filter(|s| !s.is_empty()),
        _ => None,
    }
}

/// The detail rows a group's tiles show (date, place, camera): a row no copy has a value for, and
/// that Keep adds nothing to, is left out so the tiles have no empty gaps (card 288). A row empty
/// for only some copies stays, so rows line up across the tiles. No preview yet: no rows.
pub fn rows(p: Option<&Preview>) -> Vec<&'static str> {
    let Some(p) = p else { return Vec::new() };
    ["date", "place", "camera"]
        .into_iter()
        .filter(|f| p.copies.iter().any(|c| value(f, &c.d).is_some()) || p.added.iter().any(|a| a.0 == *f && !a.2))
        .collect()
}

/// "51.885, -1.758": the place as coordinates (Compare details shows them beside the name).
pub fn coords(d: &D) -> Option<String> {
    d.lat.zip(d.lon).map(|(a, b)| format!("{a:.3}, {b:.3}"))
}

/// The small note beside a taken date in Compare details: "no time zone", or "UTC+01:00".
pub fn zone_note(taken: &str) -> String {
    match taken.get(19..).filter(|z| !z.is_empty()) {
        Some("Z") => "UTC".into(),
        Some(z) => format!("UTC{z}"),
        None => "no time zone".into(),
    }
}

/// The copies with no taken date, by when they were saved: "Not offered: 3 Dec 2024 (Phone
/// backup): that's when it was saved, not taken." None when every copy has a taken date.
pub fn not_offered(p: &Preview) -> Option<String> {
    let parts: Vec<String> = p
        .copies
        .iter()
        .filter(|c| c.d.taken.is_none())
        .filter_map(|c| {
            let s = c.saved.as_deref()?;
            let day = when(s.get(..10)?);
            let day = day.split_once(' ').map_or(day.clone(), |(_, rest)| rest.to_string());
            Some(format!("{day} ({})", short(&c.folder)))
        })
        .collect();
    if parts.is_empty() {
        return None;
    }
    let it = if parts.len() == 1 { "that's when it was saved, not taken" } else { "that's when they were saved, not taken" };
    Some(format!("Not offered: {}: {it}.", parts.join(", ")))
}

/// One choice in Compare details: a distinct value and which copies have it.
#[derive(Clone, Debug, PartialEq)]
pub struct Opt {
    pub text: String,
    /// The first copy with this value: the id sent as the choice.
    pub id: String,
    pub folders: Vec<String>,
    /// The value Keep will use now (preselected or chosen).
    pub picked: bool,
}

/// The distinct values of `field` across the copies (the kept copy's first), the picked one marked.
pub fn options(p: &Preview, field: &str) -> Vec<Opt> {
    let now = value(field, &p.new);
    let mut out: Vec<Opt> = Vec::new();
    for c in &p.copies {
        let Some(t) = value(field, &c.d) else { continue };
        match out.iter_mut().find(|o| o.text == t) {
            Some(o) => o.folders.push(c.folder.clone()),
            None => out.push(Opt { picked: now.as_deref() == Some(t.as_str()), text: t, id: c.id.clone(), folders: vec![c.folder.clone()] }),
        }
    }
    out
}

/// The folder's last part ("Edits Small" from "james/Photos/Edits Small").
pub fn short(folder: &str) -> String {
    folder.rsplit('/').next().unwrap_or(folder).to_string()
}

/// The summary line under a group's title: what Keep adds, then each field that differs.
/// The one summary line when Keep adds nothing and the copies agree (card 302: shared words).
pub const SAME_TEXT: &str = "Same date, place and camera on every copy.";

pub fn summary(p: &Preview) -> Vec<String> {
    summary_v(p, &|_| None)
}

/// [`summary`] with the page's versions: `version` gives a copy's version number (0-based) when
/// the page has versions (card 319 S7a: "Date and camera: version 1 only.").
pub fn summary_v(p: &Preview, version: &dyn Fn(&str) -> Option<i64>) -> Vec<String> {
    if !p.writable {
        let why = p.reason.clone().unwrap_or_else(|| "the best copy is in a view-only folder".into());
        return vec![format!("Can't add details: {why}. Keeping still works.")];
    }
    let mut adds = Vec::new();
    for (field, _, replaced, count) in &p.added {
        if *replaced {
            continue;
        }
        let v = match field.as_str() {
            "labels" => {
                let had = p.copies.first().map(|c| c.d.labels.len()).unwrap_or(0);
                let new: Vec<&str> = p.new.labels.iter().skip(had).map(String::as_str).collect();
                Some(format!("labels {}", if new.is_empty() { count.to_string() } else { new.join(", ") }))
            }
            "caption" | "title" => value(field, &p.new).map(|v| format!("{field} \u{201c}{v}\u{201d}")),
            "date" => value(field, &p.new).map(|v| format!("date taken {v}")),
            f => value(f, &p.new).map(|v| format!("{f} {v}")),
        };
        adds.extend(v);
    }
    let mut lines = Vec::new();
    if adds.len() > 4 {
        let more = adds.len() - 4;
        adds.truncate(4);
        adds.push(format!("and {more} more"));
    }
    if !adds.is_empty() {
        lines.push(format!("Keeping adds: {} (from the other copies)", adds.join(" · ")));
    }
    for f in FIELDS {
        let o = options(p, f);
        if o.len() > 1
            && let Some(k) = o.iter().find(|o| o.picked)
        {
            let name = if f == "date" { "Date taken" } else { cap(f) };
            let from = if p.copies.first().is_some_and(|c| c.id == k.id) { "best copy".to_string() } else { short(&k.folders[0]) };
            lines.push(format!("\u{25cf} {name} differs: keeping {} ({from}).", k.text));
        }
    }
    if lines.is_empty() {
        lines.push(coverage_v(p, version).unwrap_or_else(|| SAME_TEXT.into()));
    }
    lines
}

/// Card 319 S0: what the whole group (every copy, ticked or not) records for date, place and
/// camera. None when every copy has all three and they agree (only then may the page say "Same ...
/// on every copy"); otherwise a short plain line: "Date and camera: on 1 of 4 copies only. Place:
/// not recorded in any file."
#[cfg(test)]
pub fn coverage(p: &Preview) -> Option<String> {
    coverage_v(p, &|_| None)
}

/// "version 1 only" / "versions 1 and 3 only": which versions hold a value, when the page has
/// versions and every holder is in one; else `None` (the count wording is used).
fn versions_only(holders: &[&Copy], all: &[Copy], version: &dyn Fn(&str) -> Option<i64>) -> Option<String> {
    let of = |c: &Copy| version(&c.id);
    let mut have: Vec<i64> = holders.iter().map(|c| of(c)).collect::<Option<_>>()?;
    let mut every: Vec<i64> = all.iter().map(of).collect::<Option<_>>()?;
    have.sort_unstable();
    have.dedup();
    every.sort_unstable();
    every.dedup();
    if have.len() >= every.len() {
        return None; // every version has it: only some copies lack it, say the counts
    }
    let n: Vec<String> = have.iter().map(|v| (v + 1).to_string()).collect();
    Some(match n.as_slice() {
        [one] => format!("version {one} only"),
        [rest @ .., last] => format!("versions {} and {last} only", rest.join(", ")),
        [] => return None,
    })
}

/// [`coverage`] worded in versions when `version` knows the copies' versions.
pub fn coverage_v(p: &Preview, version: &dyn Fn(&str) -> Option<i64>) -> Option<String> {
    let all = if p.all.is_empty() { &p.copies } else { &p.all };
    let n = all.len() + p.unread;
    let mut groups: Vec<(String, Vec<&str>)> = Vec::new();
    for (name, f) in [("Date", "date"), ("Place", "place"), ("Camera", "camera")] {
        let vals: Vec<String> = all.iter().filter_map(|c| value(f, &c.d)).collect();
        let text = if vals.is_empty() && p.unread == 0 {
            "not recorded in any file".to_string()
        } else if vals.len() < n {
            let k = vals.len();
            let holders: Vec<&Copy> = all.iter().filter(|c| value(f, &c.d).is_some()).collect();
            if p.unread == 0
                && let Some(v) = versions_only(&holders, all, version)
            {
                v
            } else if k == 1 {
                format!("on 1 of {n} copies only")
            } else {
                format!("on {k} of {n} copies only")
            }
        } else if vals.iter().any(|v| *v != vals[0]) {
            "differs between copies".to_string()
        } else {
            continue;
        };
        match groups.iter_mut().find(|(t, _)| *t == text) {
            Some((_, names)) => names.push(name),
            None => groups.push((text, vec![name])),
        }
    }
    if groups.is_empty() {
        return None;
    }
    let parts: Vec<String> = groups
        .iter()
        .map(|(text, names)| {
            let mut head = names.join(" and ").to_lowercase();
            if names.len() == 3 {
                head = "date, place and camera".into();
            }
            let mut c = head.chars();
            let head: String = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
            format!("{head}: {text}.")
        })
        .collect();
    Some(parts.join(" "))
}

fn cap(f: &str) -> &'static str {
    match f {
        "place" => "Place",
        "camera" => "Camera",
        "title" => "Title",
        _ => "Caption",
    }
}

/// The Keep body: the kept copy, the copies to bin, the etag read with, the person's choices.
pub fn keep_body(keep: &str, others: &[String], etag: &str, choose: &BTreeMap<String, String>) -> Json {
    let mut b = json!({ "keep": keep, "others": others, "choose": choose });
    if !etag.is_empty() {
        b["etag"] = json!(etag);
    }
    b
}

/// "Kept 1 copy, moved 2 to the bin. Added place, caption and 2 labels to the kept copy."
pub fn toast(reply: &Json) -> String {
    let n = reply["binned"].as_array().map(Vec::len).unwrap_or(0);
    let mut t = format!("Kept 1 copy, moved {n} to the bin.");
    if let Some(say) = reply["say"].as_str().filter(|s| !s.is_empty()) {
        // "Added place" gets "to the kept copy."; a whole sentence from the server is shown as sent.
        if say.ends_with('.') { t.push_str(&format!(" {say}")) } else { t.push_str(&format!(" {say} to the kept copy.")) }
    }
    let left = reply["not_binned"].as_array().map(Vec::len).unwrap_or(0);
    if left > 0 {
        t.push_str(&format!(" {left} couldn't be binned."));
    }
    // The copies Keep left on purpose: "Left 2: starred / edited / someone else's."
    let skipped = reply["skipped"].as_array().map(Vec::as_slice).unwrap_or_default();
    if !skipped.is_empty() {
        let mut whys: Vec<&str> = Vec::new();
        for w in skipped.iter().map(|s| left_why(s["why"].as_str().unwrap_or_default())) {
            if !whys.contains(&w) {
                whys.push(w);
            }
        }
        t.push_str(&format!(" Left {}: {}.", skipped.len(), whys.join(" / ")));
    }
    t
}

/// A short word for why Keep left a copy (the server's `skipped[].why`).
fn left_why(why: &str) -> &str {
    match why {
        "starred" => "starred",
        "in an album" => "in an album",
        "edited in Starbase" => "edited",
        "has a rating" => "rated",
        // Review 7, N1: a sidecar or folder that couldn't be read is never called "edited".
        "couldn't check its edits, so it's kept" => "couldn't check its edits, so it's kept",
        "the kept file under a second name" => "same file as the kept one",
        w if w.starts_with("belongs to") => "someone else's",
        _ => "can't be binned",
    }
}

/// After Undo: "Some added details were changed since, so they were left." when any were.
pub fn undo_toast(reply: &Json) -> String {
    let n = reply["unbinned"].as_array().map(Vec::len).unwrap_or(0);
    let mut t = format!("Put back {n} {} and took out the added details.", if n == 1 { "copy" } else { "copies" });
    if reply["left"].as_array().is_some_and(|l| !l.is_empty()) {
        t.push_str(" Some added details were changed since, so they were left.");
    }
    t
}

/// Info's note under a field Keep filled: "+ Added from Edits Small".
pub fn added_note(details_added: &Json, field: &str) -> Option<String> {
    details_added[field]["from"].as_str().map(|f| format!("+ Added from {}", short(f)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview() -> Preview {
        Preview::parse(&json!({
            "copies": [
                {"id": "k", "folder": "james/Summer 2019", "d": {"taken": "2019-06-01T14:03:00", "make": "Canon", "model": "Canon EOS 80D", "labels": ["Holiday"]}},
                {"id": "e", "folder": "james/Edits Small", "d": {"taken": "2019-06-01T15:03:00+01:00", "lat": 51.885, "lon": -1.758, "caption": "Bikes by the river", "labels": ["Bikes", "Family"]}},
                {"id": "p", "folder": "james/Phone backup", "d": {"lat": 51.885, "lon": -1.758}, "saved": "2024-12-03T10:00:00"}
            ],
            "new": {"taken": "2019-06-01T14:03:00", "lat": 51.885, "lon": -1.758, "make": "Canon", "model": "Canon EOS 80D",
                    "caption": "Bikes by the river", "labels": ["Holiday", "Bikes", "Family"]},
            "added": [{"field": "place", "from": "james/Edits Small", "replaced": false, "count": 1},
                      {"field": "caption", "from": "james/Edits Small", "replaced": false, "count": 1},
                      {"field": "labels", "from": "james/Edits Small", "replaced": false, "count": 2}],
            "say": "Added place, caption and 2 labels", "etag": "t1", "writable": true
        }))
    }

    /// Card 319 live bug (11 Dec): an unticked Look-alikes column (a stack that stays) read
    /// "No date / No place / No camera" because the tile looked only in `copies` (the kept copy
    /// and the ticked ones); the page names unticked columns in `also`, answered in `all`.
    #[test]
    fn a_tile_reads_its_details_from_all_when_it_is_not_ticked() {
        let pv = Preview::parse(&json!({
            "copies": [{"id": "k", "folder": "ada/A", "d": {}}, {"id": "t", "folder": "ada/B", "d": {"make": "Canon"}}],
            "all": [{"id": "k", "folder": "ada/A", "d": {}}, {"id": "t", "folder": "ada/B", "d": {"make": "Canon"}},
                    {"id": "s", "folder": "ada/C", "d": {"taken": "2024-07-14T10:22:00", "lat": 51.5, "lon": -0.1, "make": "Canon", "model": "EOS R6"}}]
        }));
        let s = pv.copy("s").map(|c| (c.d.taken.clone(), c.d.lat));
        assert_eq!(s, Some((Some("2024-07-14T10:22:00".to_string()), Some(51.5))), "the unticked stack's details");
        assert_eq!(pv.copy("t").map(|c| c.d.make.clone()), Some(Some("Canon".into())), "a ticked copy still reads from copies");
        assert!(pv.copy("x").is_none());
    }

    #[test]
    fn compare_notes_name_the_zone_and_the_dates_not_offered() {
        assert_eq!(zone_note("2019-06-01T14:03:00"), "no time zone");
        assert_eq!(zone_note("2019-06-01T15:03:00+01:00"), "UTC+01:00");
        let p = preview();
        assert_eq!(not_offered(&p).as_deref(), Some("Not offered: 3 Dec 2024 (Phone backup): that's when it was saved, not taken."));
        let named = Preview::parse(
            &json!({"copies": [{"id": "a", "folder": "x", "d": {"lat": 51.885, "lon": -1.758, "place": "Bourton-on-the-Water, UK"}}]}),
        );
        assert_eq!(value("place", &named.copies[0].d).as_deref(), Some("Bourton-on-the-Water, UK"));
        assert_eq!(coords(&named.copies[0].d).as_deref(), Some("51.885, -1.758"));
    }

    #[test]
    fn dates_read_as_the_mockup_shows() {
        assert_eq!(when("2019-06-01T14:03:00"), "Sat 1 Jun 2019, 14:03");
        assert_eq!(when("2019-07-14T09:12:00+01:00"), "Sun 14 Jul 2019, 09:12");
        assert_eq!(when("odd"), "odd");
    }

    #[test]
    fn the_summary_names_each_value_added_and_each_difference() {
        let l = summary(&preview());
        assert_eq!(
            l[0],
            "Keeping adds: place 51.885, -1.758 · caption \u{201c}Bikes by the river\u{201d} · labels Bikes, Family (from the other copies)"
        );
        assert_eq!(l[1], "\u{25cf} Date taken differs: keeping Sat 1 Jun 2019, 14:03 (best copy).");
        assert_eq!(l.len(), 2);
        let mut same = preview();
        same.added.clear();
        same.copies.truncate(1);
        (same.copies[0].d.lat, same.copies[0].d.lon) = (Some(51.885), Some(-1.758));
        assert_eq!(summary(&same), vec![SAME_TEXT.to_string()]);
        same.writable = false;
        assert!(summary(&same)[0].ends_with("Keeping still works."));
    }

    #[test]
    fn the_same_line_is_only_for_a_group_where_every_copy_records_all_three() {
        let full = json!({"taken": "2019-06-01T14:03:00", "lat": 51.885, "lon": -1.758, "make": "Canon", "model": "EOS"});
        let bare = json!({"lat": 51.885, "lon": -1.758});
        let mk = |all: Vec<&Json>| {
            let cs: Vec<Json> = all.iter().enumerate().map(|(i, d)| json!({"id": format!("c{i}"), "folder": "f", "d": d})).collect();
            Preview::parse(&json!({"copies": cs[..1], "all": cs, "writable": true}))
        };
        // Fail-first: the ticked copy alone looks the same; the unticked ones have no date or camera.
        let p = mk(vec![&full, &bare, &bare]);
        assert_eq!(summary(&p), vec!["Date and camera: on 1 of 3 copies only.".to_string()]);
        assert!(!summary(&p).contains(&SAME_TEXT.to_string()));
        // Positive control.
        assert_eq!(summary(&mk(vec![&full, &full, &full])), vec![SAME_TEXT.to_string()]);
        // A copy the server could not read: never "every copy".
        let mut u = mk(vec![&full, &full]);
        u.unread = 1;
        assert_ne!(summary(&u), vec![SAME_TEXT.to_string()]);
        // Nothing recorded anywhere.
        assert_eq!(summary(&mk(vec![&json!({}), &json!({})])), vec!["Date, place and camera: not recorded in any file.".to_string()]);
    }

    #[test]
    fn options_are_distinct_values_with_the_preselected_one_picked() {
        let p = preview();
        let o = options(&p, "date");
        assert_eq!(o.len(), 2);
        assert!(o[0].picked && !o[1].picked, "{o:?}");
        assert_eq!((o[1].id.as_str(), o[1].folders.clone()), ("e", vec!["james/Edits Small".to_string()]));
        let pl = options(&p, "place");
        assert_eq!((pl.len(), pl[0].folders.len(), pl[0].picked), (1, 2, true), "same place in two copies is one option");
        assert!(options(&p, "title").is_empty());
    }

    #[test]
    fn an_override_is_sent_as_the_chosen_copy_per_field() {
        let mut c = BTreeMap::new();
        c.insert("date".to_string(), "e".to_string());
        let b = keep_body("k", &["e".into(), "p".into()], "t1", &c);
        assert_eq!(b, json!({"keep": "k", "others": ["e", "p"], "etag": "t1", "choose": {"date": "e"}}));
        assert!(keep_body("k", &[], "", &BTreeMap::new()).get("etag").is_none());
    }

    #[test]
    fn the_toast_is_built_from_the_reply() {
        let r = json!({"binned": [{}, {}], "not_binned": [], "say": "Added place, caption and 2 labels"});
        assert_eq!(toast(&r), "Kept 1 copy, moved 2 to the bin. Added place, caption and 2 labels to the kept copy.");
        assert_eq!(toast(&json!({"binned": [{}], "say": ""})), "Kept 1 copy, moved 1 to the bin.");
        assert!(toast(&json!({"binned": [], "not_binned": [{}], "say": ""})).ends_with("1 couldn't be binned."));
        // Data review 5 (f): a whole sentence is not garbled, and the copies left are named.
        let r = json!({"binned": [], "say": "No details were added to the kept copy: it belongs to ann."});
        assert_eq!(toast(&r), "Kept 1 copy, moved 0 to the bin. No details were added to the kept copy: it belongs to ann.");
        let why = |w: &str| json!({"id": "x", "why": w});
        let r = json!({"binned": [{}], "say": "", "skipped": [why("starred"), why("edited in Starbase"), why("belongs to ann"), why("starred")]});
        assert_eq!(toast(&r), "Kept 1 copy, moved 1 to the bin. Left 4: starred / edited / someone else's.");
        assert!(undo_toast(&json!({"unbinned": [{}, {}], "left": [{"field": "place"}]})).contains("were left"));
        assert_eq!(added_note(&json!({"place": {"from": "james/Edits Small"}}), "place").as_deref(), Some("+ Added from Edits Small"));
        assert_eq!(added_note(&json!({}), "place"), None);
    }
}
