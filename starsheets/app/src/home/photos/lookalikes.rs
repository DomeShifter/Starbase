//! Photos > Duplicates > Look-alikes (card #199 PR-b): smaller, re-saved, turned and edited
//! copies of a picture, grouped around a best copy. Server: `GET /api/photos/lookalikes`
//! (crates/server/src/photos/lookalike_route.rs). Ticked copies go to the Drive's bin (Undo works).

use egui::{RichText, Ui};
use serde_json::{Value as Json, json};

use super::albums::post;
use super::dups::human;
use super::keepdetails::{self as kd, Preview};
use super::{PhotoMode, Pic};
use crate::house;
use crate::store::Backend;
use crate::theme;

/// The link on every non-best tile (the browser check reads it from the test state).
pub(in crate::home) const BEST_LINK: &str = "Make this the best copy";

/// One picture in a look-alike group.
#[derive(Clone, Debug, Default)]
pub(in crate::home) struct LPic {
    pub pic: Pic,
    pub best: bool,
    pub ticked: bool,
    pub can_bin: bool,
    pub why_not: Option<String>,
    pub reason: String,
    /// Exact copies of this picture (same content) inside the folder: they go with it.
    pub copies: Vec<String>,
    pub all_size: u64,
    /// The folder it is in, as the Drive shows it to me (card 218).
    pub folder: String,
    pub w: u64,
    pub h: u64,
    /// Card 319: what the server decided for this version (ticked, best) and its own words.
    pub server_ticked: bool,
    pub server_best: bool,
    /// `version.bucket` (keep | bin | stay), `version.why.key` and `version.stay` as sent.
    pub bucket: String,
    pub why: String,
    /// `version.why.checks` (the checks the best copy won) and `version.why.args` (e.g. both
    /// picture sizes) for the Why kept / Why binned sentences; `version.kind` and its `change`.
    pub why_checks: Vec<u64>,
    pub why_args: Json,
    pub kind: String,
    pub change: Option<String>,
    /// The checks this version lost at (`cells[].outcome == "lost"`): those facts show in amber.
    pub lost_checks: Vec<u64>,
    pub stay: Option<String>,
    /// Every file of this version the server counted (`version.files_total`) and the first 200.
    pub files_total: u64,
    pub files: Vec<LFile>,
    /// Card 319 v3 S6a: the server's v3 answer for this column (lookalike_v3.rs).
    pub v3: Option<super::lookalike_v3::V3>,
}

/// One file of a version (`version.files[]`): the stacks and the where-list read these (2b).
#[derive(Clone, Debug, Default)]
#[allow(dead_code)] // id, size and bucket: read by the where-list dialog (slice 2b-b2)
pub(in crate::home) struct LFile {
    pub id: String,
    pub name: String,
    pub folder: String,
    pub size: u64,
    pub bucket: String,
    /// `stay` (theirs | shared | ...) and `owner` of a file Keep leaves: "1 file is Ben's".
    pub stay: Option<String>,
    pub owner: Option<String>,
}

/// Card 319: the server's own tally for a group, `None` from a server that does not send it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::home) struct Counts {
    pub versions: u64,
    pub files: u64,
    pub keep: u64,
    pub bin: u64,
    pub stay: u64,
    pub folders: u64,
    /// `lost_counts`, the biggest first (same count: by key).
    pub lost: Vec<(String, u64)>,
    /// `kind_id`: moment | edited | copies.
    pub kind: String,
}

/// The losing side's reason words (design v2 B5), one phrase per server key.
pub(in crate::home) fn lost_words(key: &str) -> &'static str {
    match key {
        "lost.not_yours" => "Not yours",
        "lost.smaller_picture" => "Smaller picture",
        "lost.lower_quality" => "Lower-quality save",
        "lost.not_camera_original" => "Not the camera original",
        "lost.no_people_tags" => "No people tags",
        "lost.no_place" => "No place",
        "lost.no_camera_notes" => "No camera notes",
        "lost.unsorted_folder" => "In an unsorted folder",
        "lost.smaller_file" => "Smaller file",
        "lost.later_taken" => "Taken later",
        "lost.no_difference" => "No difference",
        "close_call" => "Close call",
        _ => "Other reason",
    }
}

/// "1 file" / "5 files".
pub(in crate::home) fn files_word(n: u64) -> String {
    format!("{} {}", starbase_design::ui::thousands(n), if n == 1 { "file" } else { "files" })
}

/// Card 319: may this version be binned by Keep? Mine to bin (`can_bin`), never the page's best,
/// and then the ONE rule the server's Keep check also uses (`starbase_design::lookalike_rule`,
/// data reviews 2b-a1/2b-a2): never a stay copy; a moment photo once ticked (named in `chosen`);
/// the server's best only after another copy was made the best. No bucket (an older server,
/// Exact copies): ownership only. The tick box, the verdict, `bin_ids()` and the header tally all
/// ask this.
pub(in crate::home) fn binnable(p: &LPic) -> bool {
    use starbase_design::lookalike_rule::{Copy, may_bin};
    if p.v3.is_some() {
        return !super::lookalike_v3::ids(p).is_empty(); // v3: every column of mine, the best too
    }
    if p.best || !p.can_bin {
        return false;
    }
    // Ticking a moment photo names it in `chosen`; the old best may go once it is not the best.
    may_bin(Copy { bucket: &p.bucket, moment: p.kind == "moment", chosen: true, new_best: p.server_best }).is_ok()
}

/// The files Keep sends for one ticked version: the picture and my own exact copies of it. The
/// one list `bin_ids()`, the tile's "Bin · N" and its tick count (data review r1 M1).
pub(in crate::home) fn version_bin_ids(p: &LPic) -> Vec<String> {
    if p.v3.is_some() {
        return super::lookalike_v3::ids(p);
    }
    std::iter::once(p.pic.id.clone()).chain(p.copies.iter().cloned()).collect()
}

/// How many files Keep bins for this version when it is ticked.
pub(in crate::home) fn bin_files(p: &LPic) -> u64 {
    version_bin_ids(p).len() as u64
}

/// Files of a binned version the server leaves (other people's or shared: lookalike_route.rs puts
/// them in bucket stay, "theirs" / "shared").
pub(in crate::home) fn stays_anyway(p: &LPic) -> u64 {
    p.files_total.saturating_sub(bin_files(p))
}

/// Card 319 (design v2 C/D): the tile's verdict, from what will happen to its files NOW (the
/// tick may differ from the server's). `None` when the server sent no bucket (an older server):
/// the tile then shows no verdict rather than a guess. "Bin" counts only what Keep sends.
pub(in crate::home) fn verdict(p: &LPic) -> Option<(&'static str, String)> {
    if p.v3.is_some() {
        return Some(super::lookalike_v3::verdict(p));
    }
    if p.bucket.is_empty() {
        return None;
    }
    let all = files_word(p.files_total.max(bin_files(p)));
    Some(if p.best {
        ("keep", format!("Keep · {all}"))
    } else if binnable(p) && p.ticked {
        ("bin", format!("Bin · {}", files_word(bin_files(p))))
    } else if p.stay.is_some() || !binnable(p) {
        ("stay", format!("Keep · {all}"))
    } else {
        ("keep", format!("Keep · {all}"))
    })
}

/// The line under a "Bin" verdict for the files the server keeps anyway: "1 file is Ben's, so it
/// is kept" (card 319 S7a, spec table B).
pub(in crate::home) fn stays_line(p: &LPic) -> Option<String> {
    if p.v3.is_some() {
        return super::lookalike_v3::partial_line(p);
    }
    let n = stays_anyway(p);
    (n > 0 && matches!(verdict(p), Some(("bin", _)))).then(|| super::lookalike_v3::kept_line(p, n))
}

fn won_words(check: u64) -> Option<&'static str> {
    Some(match check {
        1 => "it is your own copy",
        2 => "it is the biggest picture",
        3 => "it is the higher-quality save",
        4 => "it is the file straight from the camera",
        5 => "it has the people tags",
        6 => "it has the place",
        7 => "it keeps the camera notes",
        8 => "it is in a sorted folder",
        9 => "it is the bigger file",
        10 => "it is the oldest file",
        _ => return None,
    })
}

fn lost_detail(p: &LPic) -> Option<String> {
    let px = |v: &Json| Some(format!("{} × {}", v[0].as_u64()?, v[1].as_u64()?));
    Some(match p.why.as_str() {
        "lost.smaller_picture" => format!("It is {}; the best copy is {}.", px(&p.why_args["mine"])?, px(&p.why_args["best"])?),
        "lost.lower_quality" => "It was saved again at a lower quality, so some detail is lost.".into(),
        "lost.not_camera_original" => "Another program saved it again, so some quality may be lost.".into(),
        "lost.no_people_tags" => "The best copy has the people tags.".into(),
        "lost.no_place" => "The best copy has the place.".into(),
        "lost.no_camera_notes" => "The best copy keeps the camera notes.".into(),
        "lost.unsorted_folder" => "The best copy is in a sorted folder.".into(),
        "lost.smaller_file" => "The best copy's file is bigger by 2% or more.".into(),
        "lost.later_taken" => "The best copy was taken on an earlier day.".into(),
        "lost.not_yours" => "The best copy is your own.".into(),
        "lost.no_difference" => "No difference between these copies: Starbase kept one of them.".into(),
        _ => return None,
    })
}

/// The reason under a tile (spec table B), as (words, hover): "Biggest picture · people tags",
/// "Adds the date", "No people tags". The hover is the longer sentence. Only while the tile is as
/// the server decided it: after an untick it says "You chose Keep"; anything the server did not
/// explain (unknown key, missing sizes) shows the server's own reason line or nothing.
pub(in crate::home) fn reason_line(p: &LPic) -> Option<(String, String)> {
    let (bucket, _) = verdict(p)?;
    if super::lookalike_v3::overridden(p) {
        return None; // v3: "You chose Keep/Bin" takes the line (dupcard.rs)
    }
    if p.best != p.server_best {
        return None; // "Make this the best copy": its own words (lookalike_v3::moves_line)
    }
    if !p.best && p.ticked != p.server_ticked {
        return (!p.ticked).then(|| ("You chose Keep".to_string(), String::new()));
    }
    match bucket {
        "keep" => {
            if let Some(adds) = p.v3.as_ref().and_then(|v| adds_words(&v.reason)) {
                return Some((adds, "A copy that adds a date, place or camera is kept too.".into()));
            }
            let short: Vec<&str> = p.why_checks.iter().filter_map(|c| won_short(*c)).collect();
            let words = match short.as_slice() {
                // Card 368 S13b (owner, 20 Dec): nothing decided, so say so plainly.
                [] if p.why == "kept.no_difference" => super::compare_ui::NO_DIFFERENCE.to_string(),
                [] if p.best => "Biggest of this version".to_string(),
                [] => return None,
                [first, rest @ ..] => {
                    std::iter::once(first.to_string()).chain(rest.iter().map(|w| w.to_lowercase())).collect::<Vec<_>>().join(" \u{b7} ")
                }
            };
            let w: Vec<&str> = p.why_checks.iter().filter_map(|c| won_words(*c)).collect();
            let hover = match w.as_slice() {
                _ if p.why == "kept.no_difference" => "No difference between these copies: Starbase kept one of them.".to_string(),
                [] => String::new(),
                [one] => format!("{}.", cap_first(one)),
                [first @ .., last] => format!("{}, and {last}.", cap_first(&first.join(", "))),
            };
            Some((words, hover))
        }
        "bin" => {
            let (words, mut hover) = match lost_detail(p) {
                Some(d) if p.why.starts_with("lost.") => (lost_words(&p.why).to_string(), d),
                _ if !p.reason.is_empty() => (p.reason.clone(), String::new()),
                _ => return None,
            };
            if p.kind == "same_picture" {
                hover = format!("{hover} {SAME_PICTURE_HOVER}").trim().to_string();
            }
            Some((words, hover))
        }
        _ => None, // a copy the server keeps: its own note under the box (hard_note / why_not)
    }
}

fn cap_first(t: &str) -> String {
    let mut c = t.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Spec table B, "Same-picture hover".
pub(in crate::home) const SAME_PICTURE_HOVER: &str = "Only the details saved in the file differ. Nothing in the picture is lost.";

/// "Adds the date" / "Adds date and place" from a `moves:date+place` reason (a kept lesser copy).
fn adds_words(reason: &str) -> Option<String> {
    let f: Vec<&str> = reason.strip_prefix("moves:")?.split('+').filter(|f| !f.is_empty()).collect();
    Some(match f.as_slice() {
        [] => return None,
        [one] => format!("Adds the {one}"),
        [rest @ .., last] => format!("Adds {} and {last}", rest.join(", ")),
    })
}

fn won_short(check: u64) -> Option<&'static str> {
    Some(match check {
        1 => "Your own copy",
        2 => "Biggest picture",
        3 => "Higher-quality save",
        4 => "Camera original",
        5 => "People tags",
        6 => "Place",
        7 => "Camera notes",
        8 => "Sorted folder",
        9 => "Bigger file",
        10 => "Earliest date taken",
        _ => return None,
    })
}

/// "3 files in 3 folders", from the files the server listed; `None` for a single file, and the
/// folders are left out when the server listed fewer files than it counted.
pub(in crate::home) fn files_in_folders(p: &LPic) -> Option<String> {
    if p.files_total < 2 {
        return None;
    }
    let n = files_word(p.files_total);
    if p.files.len() as u64 != p.files_total {
        return Some(n);
    }
    let folders: std::collections::BTreeSet<&str> = p.files.iter().map(|f| f.folder.as_str()).collect();
    let k = folders.len();
    Some(format!("{n} in {k} {}", if k == 1 { "folder" } else { "folders" }))
}

#[derive(Clone, Debug, Default)]
pub(in crate::home) struct LGroup {
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // read by the wasm test hook
    pub key: String,
    pub kind: String,
    pub pics: Vec<LPic>,
    pub pairs: Json,
    /// What Keep will put in the kept copy (card 260), asked for `preview_for` (best, bins, choices).
    pub preview: Option<Preview>,
    pub preview_for: String,
    /// The preview for `preview_for` has not been asked for yet (keepui.rs asks for what is on screen).
    pub preview_due: bool,
    /// The person's own choices in Compare details: field -> the copy whose value goes in.
    pub choose: std::collections::BTreeMap<String, String>,
    /// Card 319: the server's tally and the stamp Keep must send back (`lookalike: {key, stamp}`).
    pub counts: Option<Counts>,
    pub stamp: String,
    /// Card 319 S10 (Exact copies only): the server's own group key and the list page
    /// (offset, hidden_offset) its stamp belongs to; `key` is the page's "x:<first id>".
    pub exact_key: String,
    pub page: (usize, usize),
}

impl LGroup {
    /// Nothing changed since the server's answer: its own tally still holds.
    pub fn as_sent(&self) -> bool {
        self.pics.iter().all(|p| p.ticked == p.server_ticked && p.best == p.server_best)
    }
    /// Keep + Bin + Stay (files): the server's numbers while nothing changed; after a tick or
    /// "Make this the best copy" the same buckets worked out here. `None` without server counts.
    pub fn tally(&self) -> Option<(u64, u64, u64)> {
        let c = self.counts.as_ref()?;
        // Bin is always what Keep will send (the ticked files), so the header, the Keep button and
        // the request can never disagree; only Stay may come from the server's answer.
        let bin = self.bin_ids().len() as u64;
        if self.is_v3() {
            return Some((self.v3_files().saturating_sub(bin), bin, 0)); // rule 16: from the ticks
        }
        if self.as_sent() {
            return Some((c.files.saturating_sub(bin + c.stay), bin, c.stay));
        }
        let stay: u64 = self
            .pics
            .iter()
            .filter(|p| !p.best)
            .map(|p| {
                if p.ticked && binnable(p) {
                    // A ticked version's files I may not bin stay (theirs or shared).
                    stays_anyway(p)
                } else if p.stay.is_some() || !binnable(p) {
                    p.files_total
                } else {
                    0
                }
            })
            .sum();
        Some((c.files.saturating_sub(bin + stay), bin, stay))
    }
    /// An Exact copies group in the same shape: the first copy is kept, every other copy I may
    /// bin is ticked (card 288: both tabs use the Keep details screens in keepui.rs).
    pub fn from_exact(g: &super::dups::Group) -> LGroup {
        let key = format!("x:{}", g.pics.first().map(|(p, _, _)| p.id.as_str()).unwrap_or(""));
        // Card 319 S10: every copy has the server's v3 part -> the v3 rules (ticks per column, Keep sends
        // `bin` + `chosen`); an older server (no v3) keeps the old Exact copies behaviour.
        let v3_of = |i: usize| {
            let id = g.pics.get(i).map_or("", |p| p.0.id.as_str());
            g.v3.get(i).and_then(|j| super::lookalike_v3::parse(j, id, i == 0))
        };
        let is_v3 = !g.pics.is_empty() && !g.stamp.is_empty() && (0..g.pics.len()).all(|i| v3_of(i).is_some());
        let pics: Vec<LPic> = g
            .pics
            .iter()
            .enumerate()
            .map(|(i, (p, folder, can_bin))| LPic {
                pic: p.clone(),
                best: i == 0,
                // The server's reason line and why a copy stays (starred, in an album, edited ...):
                // such a copy is not ticked, so Keep best and Clear many leave it (card 302 B2).
                reason: g.info.get(i).map(|x| x.0.clone()).unwrap_or_default(),
                why_not: g.info.get(i).and_then(|x| x.1.clone()),
                ticked: if is_v3 {
                    g.v3.get(i).is_some_and(|j| j["default"] == "bin")
                } else {
                    i > 0 && *can_bin && g.info.get(i).is_none_or(|x| x.1.is_none())
                },
                can_bin: *can_bin,
                folder: folder.clone(),
                all_size: p.size,
                w: g.px.get(i).map_or(0, |x| x.0),
                h: g.px.get(i).map_or(0, |x| x.1),
                files_total: u64::from(is_v3),
                v3: if is_v3 { v3_of(i) } else { None },
                ..LPic::default()
            })
            .collect();
        let n = pics.len() as u64;
        let bin = pics.iter().filter(|p| p.ticked).count() as u64;
        let folders = g.pics.iter().map(|(_, f, _)| f.as_str()).collect::<std::collections::BTreeSet<_>>().len() as u64;
        // The tally header (rule 16) needs the group's file count; each column is one file here.
        let counts = is_v3.then(|| Counts { versions: 1, files: n, keep: n - bin, bin, stay: 0, folders, lost: Vec::new(), kind: "copies".into() });
        let pics = pics
            .into_iter()
            .map(|mut p| {
                if let Some(v) = p.v3.as_ref() {
                    // One version: its best copy is the group's best (the badge, Keep's `best_id`).
                    p.best = v.best_now;
                    p.server_ticked = p.ticked;
                    p.server_best = p.best;
                }
                p
            })
            .collect();
        LGroup {
            key,
            kind: "exact".into(),
            pics,
            counts,
            stamp: if is_v3 { g.stamp.clone() } else { String::new() },
            exact_key: g.key.clone(),
            page: g.page,
            ..LGroup::default()
        }
    }
    pub fn best_id(&self) -> Option<String> {
        self.pics.iter().find(|p| p.best).map(|p| p.pic.id.clone())
    }
    /// The Keep (and preview) body for this group as it stands now, `etag` when known.
    pub fn keep_body(&self, etag: &str) -> Option<Json> {
        let keep = self.best_id()?;
        // v3: the best copy may be ticked; the (old-shape) preview never names it as a bin too.
        let bins: Vec<String> = self.bin_ids().into_iter().filter(|i| *i != keep).collect();
        // Card 319: a look-alike Keep always carries the page's stamp, so the server bins only what
        // this page showed (else 409, nothing binned); never a look-alike Keep without one.
        let look = self.kind != "exact";
        if look && self.stamp.is_empty() {
            return None;
        }
        let mut body = (!bins.is_empty()).then(|| kd::keep_body(&keep, &bins, etag, &self.choose))?;
        if look {
            body["lookalike"] = serde_json::json!({"key": self.key, "stamp": self.stamp});
        }
        // Ticked by the person although the server left it (e.g. taken a moment apart, card 320):
        // the server bins such a picture only when it is named here.
        let chosen: Vec<String> = self.pics.iter().filter(|p| p.ticked && binnable(p) && p.why_not.is_some()).flat_map(version_bin_ids).collect();
        if !chosen.is_empty() {
            body["chosen"] = serde_json::json!(chosen);
        }
        Some(body)
    }
    /// Files "Keep best, bin N" moves to the bin: ticked pictures and their exact copies.
    pub fn bin_ids(&self) -> Vec<String> {
        self.pics.iter().filter(|p| p.ticked && binnable(p)).flat_map(version_bin_ids).collect()
    }
    /// Which versions get a tile: the first `fit` (one row), always with the best copy; all of
    /// them when `all`. Indexes into `pics`, in order. Only the tiles change: Keep, the header
    /// and `tally` still read every version.
    pub fn shown(&self, fit: usize, all: bool) -> Vec<usize> {
        let n = self.pics.len();
        if all || n <= fit.max(1) {
            return (0..n).collect();
        }
        let mut v: Vec<usize> = (0..fit.max(1)).collect();
        if let Some(b) = self.pics.iter().position(|p| p.best).filter(|b| !v.contains(b)) {
            *v.last_mut().expect("fit >= 1") = b;
        }
        v
    }
    /// "Showing 3 of 30 versions · the other 27: Smaller picture · 23, ..." for the versions
    /// with no tile; the reasons are theirs (`why`), the biggest first. `None` when all show.
    pub fn others_line(&self, shown: &[usize]) -> Option<String> {
        let rest: Vec<&LPic> = self.pics.iter().enumerate().filter(|(i, _)| !shown.contains(i)).map(|(_, p)| p).collect();
        if rest.is_empty() {
            return None;
        }
        let mut by: std::collections::BTreeMap<&'static str, u64> = Default::default();
        for p in &rest {
            *by.entry(lost_words(&p.why)).or_default() += 1;
        }
        let mut by: Vec<(&str, u64)> = by.into_iter().collect();
        by.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let list: Vec<String> = by.iter().map(|(w, n)| format!("{w} · {n}")).collect();
        Some(format!("Showing {} of {} versions · the other {}: {}", shown.len(), self.pics.len(), rest.len(), list.join(", ")))
    }
    /// The group chip: "frees X", or why not when no copy may be binned (card 288).
    pub fn free_chip(&self) -> String {
        let any_bin = self.pics.iter().any(|p| !p.best && p.can_bin);
        if !any_bin && self.pics.iter().any(|p| !p.best) {
            "nothing to free: not yours to bin".into()
        } else {
            format!("frees {}", human(self.free()))
        }
    }
    pub fn free(&self) -> u64 {
        if self.is_v3() {
            return self.v3_free();
        }
        self.pics.iter().filter(|p| p.ticked && binnable(p)).map(|p| p.all_size).sum()
    }
    /// "Make best copy": the badge moves; the old best copy is ticked if it may be binned.
    pub fn make_best(&mut self, i: usize) {
        if i >= self.pics.len() {
            return;
        }
        // v3 (card 319 S6b, rule 12): inside the column's own version only.
        if self.is_v3() {
            return self.make_best_v3(i);
        }
        let mut old = None;
        for (k, p) in self.pics.iter_mut().enumerate() {
            if k == i {
                p.best = true;
                p.ticked = false;
            } else if p.best {
                p.best = false;
                p.ticked = binnable(p) && p.why_not.is_none();
                old = Some(k);
            }
        }
        // v3 rule 7 (PR #955 review L1): the old best is ticked only while a file of mine still
        // stays (the greyed box's guard), so Keep never sends a list the server refuses (409).
        if let Some(k) = old.filter(|&k| self.is_v3() && self.pics[k].ticked) {
            self.pics[k].ticked = false;
            self.pics[k].ticked = !self.last_kept(k);
        }
    }
}

#[derive(Default)]
pub(in crate::home) struct Looks {
    pub asked: Option<String>,
    pub loaded: bool,
    /// The first page could not be loaded (card 331 B11).
    pub failed: bool,
    pub enabled: bool,
    /// The server is still putting back choices from the decisions file (card 332 S6c).
    pub restoring: bool,
    pub ai_on: bool,
    /// Sketched pictures, all pictures, pairs waiting for the close check.
    pub checking: (i64, i64, i64),
    /// Held behind an Rc: drawing takes a cheap handle, not a copy of every group each frame.
    pub groups: std::rc::Rc<Vec<LGroup>>,
    pub page: super::dups::Paging,
    /// What binning the ticked copies of EVERY group frees (the server's total, card 302).
    pub free_all: u64,
    pub hidden: Vec<LGroup>,
    pub show_hidden: bool,
    /// The last "Not duplicates" (its pairs), for the Undo bar.
    pub undo: Option<(Json, f64)>,
    /// Compare details open: the group and the choices being made (Save keeps them).
    pub compare: Option<(usize, std::collections::BTreeMap<String, String>)>,
    /// The Keep toast: its words, the Undo body (None after Undo) and when it goes.
    pub kept: Option<(String, Option<Json>, f64)>,
    /// Compare details was opened from the Exact copies tab (its groups are `Dups::exact`).
    pub compare_exact: bool,
    /// The Look-alikes Compare details pop-up's own view state (card 319 S11b).
    pub compare_view: super::compare_ui::View,
    /// Groups (by key) whose "Show all N versions" was clicked (card 319 scene E).
    pub all_shown: std::collections::BTreeSet<String>,
    /// The words last painted per group (browser test state only): "show:G" button, "others:G" line, "shown:G" tile count.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub painted: std::collections::BTreeMap<String, String>,
    /// The last "Keep all N files" (card 319 S6b): the hidden group, where it was, the body sent
    /// and when the Undo bar goes.
    pub keep_all: Option<KeptAll>,
    /// A refused "Keep all" or Undo (PR #960 review M1/S1): the one-line message and when it goes.
    pub refused: Option<(String, f64)>,
}

/// A group hidden by "Keep all", for its Undo bar.
#[derive(Clone)]
pub(in crate::home) struct KeptAll {
    pub group: LGroup,
    pub at: usize,
    /// Read by the wasm test hook (the browser kit) only.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub sent: Json,
    pub until: f64,
}

fn parse(g: &Json) -> LGroup {
    let pics = PhotoMode::parse_pics(g);
    let raw = g["photos"].as_array().cloned().unwrap_or_default();
    LGroup {
        key: g["key"].as_str().unwrap_or("").into(),
        kind: g["kind"].as_str().unwrap_or("").into(),
        pairs: g["pairs"].clone(),
        preview: None,
        preview_for: String::new(),
        preview_due: false,
        choose: Default::default(),
        counts: parse_counts(g),
        stamp: g["stamp"].as_str().unwrap_or("").into(),
        exact_key: String::new(),
        page: (0, 0),
        pics: pics
            .into_iter()
            .zip(raw)
            .map(|(pic, j)| LPic {
                pic,
                best: j["best"].as_bool().unwrap_or(false),
                ticked: super::lookalike_v3::first_tick(&j),
                can_bin: j["can_bin"].as_bool().unwrap_or(false),
                why_not: j["why_not"].as_str().map(str::to_string),
                reason: j["reason"].as_str().unwrap_or("").into(),
                copies: j["copies"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(str::to_string)).collect(),
                all_size: j["size"].as_u64().unwrap_or(0) + j["copies_size"].as_u64().unwrap_or(0),
                folder: j["where"].as_str().unwrap_or("").into(),
                w: j["pixels"][0].as_u64().unwrap_or(0),
                h: j["pixels"][1].as_u64().unwrap_or(0),
                server_ticked: super::lookalike_v3::first_tick(&j),
                server_best: j["best"].as_bool().unwrap_or(false),
                bucket: j["version"]["bucket"].as_str().unwrap_or("").into(),
                why: j["version"]["why"]["key"].as_str().unwrap_or("").into(),
                why_checks: j["version"]["why"]["checks"].as_array().into_iter().flatten().filter_map(Json::as_u64).collect(),
                why_args: j["version"]["why"]["args"].clone(),
                kind: j["version"]["kind"].as_str().unwrap_or("").into(),
                change: j["version"]["change"].as_str().map(str::to_string),
                lost_checks: j["version"]["cells"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|c| c["outcome"] == "lost")
                    .filter_map(|c| c["check"].as_u64())
                    .collect(),
                stay: j["version"]["stay"].as_str().map(str::to_string),
                files_total: j["version"]["files_total"].as_u64().unwrap_or(1),
                files: j["version"]["files"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|f| LFile {
                        id: f["id"].as_str().unwrap_or("").into(),
                        name: f["name"].as_str().unwrap_or("").into(),
                        folder: f["folder"].as_str().unwrap_or("").into(),
                        size: f["size"].as_u64().unwrap_or(0),
                        bucket: f["bucket"].as_str().unwrap_or("").into(),
                        stay: f["stay"].as_str().map(str::to_string),
                        owner: f["owner"].as_str().map(str::to_string),
                    })
                    .collect(),
                v3: super::lookalike_v3::parse(&j["v3"], j["id"].as_str().unwrap_or(""), j["best"].as_bool().unwrap_or(false)),
            })
            .collect(),
    }
}

/// The group's tally, only when the server sent all of it and it adds up (else `None`: the
/// header then shows no tally rather than a guess).
fn parse_counts(g: &Json) -> Option<Counts> {
    let n = |k: &str| g[k].as_u64();
    let mut lost: Vec<(String, u64)> =
        g["lost_counts"].as_object()?.iter().filter_map(|(k, v)| Some((k.clone(), v.as_u64()?))).filter(|(_, v)| *v > 0).collect();
    lost.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let c = Counts {
        versions: n("versions_n")?,
        files: n("files_n")?,
        keep: n("keep_n")?,
        bin: n("bin_n")?,
        stay: n("stay_n")?,
        folders: n("folders_n").unwrap_or(0),
        lost,
        kind: g["kind_id"].as_str().unwrap_or("").into(),
    };
    (c.keep + c.bin + c.stay == c.files).then_some(c)
}

impl Looks {
    pub fn take(&mut self, folder: &str, v: &Json) {
        if self.asked.as_deref() != Some(folder) {
            return;
        }
        self.loaded = true;
        self.enabled = v["enabled"].as_bool().unwrap_or(false);
        self.restoring = v["restoring"].as_bool() == Some(true);
        self.ai_on = v["ai_tags"] == "on";
        self.free_all = v["free"].as_u64().unwrap_or(0);
        let c = &v["checking"];
        self.checking = (c["done"].as_i64().unwrap_or(0), c["total"].as_i64().unwrap_or(0), c["waiting"].as_i64().unwrap_or(0));
        let page: Vec<LGroup> = v["groups"].as_array().into_iter().flatten().map(parse).collect();
        let n = page.len();
        let groups = std::rc::Rc::make_mut(&mut self.groups);
        if v["offset"].as_u64().unwrap_or(0) == 0 {
            groups.clear();
        }
        groups.extend(page);
        self.page.take(v, n);
        self.hidden = v["hidden"].as_array().into_iter().flatten().map(parse).collect();
    }

    /// Space the loaded groups free (the page line uses the server's total; kept for the test hook).
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn free(&self) -> u64 {
        self.groups.iter().map(LGroup::free).sum()
    }

    /// The server's preview for a group, if it is still the one asked for.
    pub fn take_preview(&mut self, key: &str, sig: &str, v: &Json) {
        if let Some(g) = std::rc::Rc::make_mut(&mut self.groups).iter_mut().find(|g| g.key == key && g.preview_for == sig) {
            g.preview = Some(Preview::parse(v));
        }
    }

    /// "Keep best, bin N": the files to bin; the group goes (the screen now asks the server: keepui.rs).
    #[cfg(test)]
    pub fn keep_best(&mut self, g: usize) -> Option<Vec<String>> {
        let ids = self.groups.get(g)?.bin_ids();
        if ids.is_empty() {
            return None;
        }
        std::rc::Rc::make_mut(&mut self.groups).remove(g);
        self.page.total = self.page.total.saturating_sub(1);
        self.page.sent = self.page.sent.saturating_sub(1);
        Some(ids)
    }

    /// "Keep all N files" on group `g` (rule 10): the group hides; returns the body for the
    /// Keep-all route (group key + stamp, never file ids to bin).
    pub fn keep_all(&mut self, g: usize, now: f64) -> Option<Json> {
        let body = self.groups.get(g)?.keep_all_body()?;
        let group = std::rc::Rc::make_mut(&mut self.groups).remove(g);
        self.page.total = self.page.total.saturating_sub(1);
        self.page.sent = self.page.sent.saturating_sub(1);
        let until = starbase_design::ui::Message::new(now, "photos-look-keepall", "", Some("Undo")).until;
        self.keep_all = Some(KeptAll { group, at: g, sent: body.clone(), until });
        Some(body)
    }

    /// Undo of "Keep all": the group shows again where it was; returns the route's Undo body.
    pub fn unkeep_all(&mut self) -> Option<Json> {
        let k = self.keep_all.take()?;
        let body = json!({"key": k.group.key, "on": false});
        let groups = std::rc::Rc::make_mut(&mut self.groups);
        groups.insert(k.at.min(groups.len()), k.group);
        self.page.total += 1;
        self.page.sent += 1;
        Some(body)
    }

    /// The server's answer to "Keep all" (`on`) or its Undo. Refused (any non-200): a refused Keep
    /// all shows the group again at once (never left hidden); a refused Undo hides it again (the
    /// server still hides it). Either way a plain one-line message says so.
    pub fn keep_all_done(&mut self, key: &str, on: bool, status: u16, v: &Json, now: f64) {
        if status == 200 {
            return;
        }
        let text = if on {
            if self.keep_all.as_ref().is_some_and(|k| k.group.key == key) {
                let _ = self.unkeep_all(); // back on screen; nothing is sent (the server kept nothing)
            }
            if status == 409 && v["reload"] == true {
                "This group changed. Reload to see it again. Nothing was binned."
            } else {
                "Couldn't mark this group as reviewed. Nothing changed."
            }
        } else {
            if let Some(i) = self.groups.iter().position(|g| g.key == key) {
                std::rc::Rc::make_mut(&mut self.groups).remove(i);
                self.page.total = self.page.total.saturating_sub(1);
                self.page.sent = self.page.sent.saturating_sub(1);
            }
            "Couldn't show this group again. It stays hidden."
        };
        let until = starbase_design::ui::Message::new(now, "photos-look-refused", "", None).until;
        self.refused = Some((text.into(), until));
    }

    /// "Not duplicates": the group moves to the hidden list; returns its pairs.
    pub fn dismiss(&mut self, g: usize) -> Option<Json> {
        if g >= self.groups.len() {
            return None;
        }
        let grp = std::rc::Rc::make_mut(&mut self.groups).remove(g);
        self.page.total = self.page.total.saturating_sub(1);
        self.page.sent = self.page.sent.saturating_sub(1);
        let pairs = grp.pairs.clone();
        self.hidden.push(grp);
        Some(pairs)
    }

    /// "Show again" (or Undo): a hidden group comes back, found by its pairs.
    pub fn show_again(&mut self, pairs: &Json) -> bool {
        let Some(i) = self.hidden.iter().position(|h| &h.pairs == pairs) else { return false };
        let grp = self.hidden.remove(i);
        std::rc::Rc::make_mut(&mut self.groups).push(grp);
        self.page.total += 1;
        self.page.sent += 1;
        true
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn test_state(&self) -> Json {
        let g = |g: &LGroup| {
            // The tile's painted words (verdict line, stack pill), from the same calls dupcard draws them with.
            let rich = g.pics.iter().any(|p| verdict(p).is_some());
            json!({"key": g.key, "kind": g.kind, "bin_n": g.bin_ids().len(), "free": g.free(), "stamp": g.stamp,
                "tally": g.tally(), "button": g.is_v3().then(|| g.v3_button()), "keep_v3": g.is_v3().then(|| g.v3_keep_body()), "versions_n": g.counts.as_ref().map(|c| c.versions), "files_n": g.counts.as_ref().map(|c| c.files),
                "photos": g.pics.iter().map(|p| json!({"id": p.pic.id, "name": p.pic.name, "best": p.best, "ticked": p.ticked,
                    "can_bin": p.can_bin, "folder": p.folder, "why_not": p.why_not, "reason": p.reason, "copies": p.copies.len(),
                    "verdict": verdict(p).map(|v| v.1), "best_link": (!p.best).then_some(BEST_LINK), "stays": stays_line(p), "tickable": binnable(p),
                    "pill": starbase_design::ui::photo_stack::pill_text(if rich { p.files_total } else { 1 })})).collect::<Vec<_>>(),
                "summary": g.preview.as_ref().map(kd::summary), "choose": g.choose, "etag": g.preview.as_ref().map(|p| p.etag.clone())})
        };
        json!({"loaded": self.loaded, "all_shown": self.all_shown, "painted": self.painted, "enabled": self.enabled, "restoring": self.restoring, "ai_on": self.ai_on, "free": self.free(),
            "checking": [self.checking.0, self.checking.1, self.checking.2], "total": self.page.total, "sent": self.page.sent, "more": self.page.more(), "show_hidden": self.show_hidden, "undo": self.undo.is_some(),
            "compare": self.compare.as_ref().map(|c| json!({"group": c.0, "choose": c.1, "show_all": self.compare_view.show_all, "chip": self.compare_view.chip})), "kept": self.kept.as_ref().map(|k| json!({"text": k.0, "undo": k.1.is_some()})), "keep_all": self.keep_all.as_ref().map(|k| k.sent.clone()),
            "groups": self.groups.iter().map(g).collect::<Vec<_>>(), "hidden": self.hidden.iter().map(g).collect::<Vec<_>>()})
    }
}

/// "Keep all" / its Undo to the server; the answer (any status) comes back as `Got::LookKeepAll`.
fn post_keep_all(ctx: &egui::Context, store: &Backend, inbox: &super::albums::Inbox, body: Json) {
    let key = body["key"].as_str().unwrap_or("").to_string();
    let on = body["on"].as_bool().unwrap_or(true);
    let (inbox, ctx2) = (inbox.clone(), ctx.clone());
    store.call(
        ctx,
        crate::store::Method::Post,
        "api/photos/lookalikes/keepall",
        Some(body.to_string().into_bytes()),
        Box::new(move |a| {
            let (status, v) = match a {
                Ok((s, b)) => (s, serde_json::from_slice(&b).unwrap_or_default()),
                Err(e) => (0, json!({ "error": e })),
            };
            PhotoMode::push(&inbox, &ctx2, super::Got::LookKeepAll(key, on, status, v));
        }),
    );
}

impl PhotoMode {
    /// The Look-alikes tab body (under the Duplicates tabs): the shared group cards (dupcard.rs),
    /// then the groups marked not duplicates.
    pub(super) fn looks_ui(&mut self, ui: &mut Ui, store: &Backend) {
        let ctx = ui.ctx().clone();
        let dim = |t: &str| RichText::new(t.to_string()).size(house::BODY).color(theme::text_dim());
        let l = &self.dups.look;
        if !l.loaded {
            if l.failed {
                Self::load_failed(ui, &ctx, "look-alikes", 1, &mut self.dups);
            } else {
                ui.label(dim("Looking for look-alikes…"));
            }
            return;
        }
        if !l.enabled {
            ui.label(dim("Turn Photos on for a folder first (Photos tab)."));
            return;
        }
        self.mark_previews();
        let l = &self.dups.look;
        let n = l.page.total;
        // The server's total over every group (card 302: it was the sum of the loaded page only).
        let summary = if n == 0 { "No look-alikes found.".to_string() } else { super::dupcard::page_line(n, l.free_all) };
        ui.label(RichText::new(summary).size(house::BODY).color(theme::text()));
        let (done, total, waiting) = l.checking;
        if done < total || waiting > 0 {
            let t = |n: i64| starbase_design::ui::thousands(n.max(0) as u64);
            ui.label(dim(&format!("Still checking {} of {} pictures; more may appear.", t(done), t(total))));
        }
        if !l.ai_on {
            ui.label(dim("Turn on AI tags to also find cropped copies and strong colour changes (the owner can turn on AI tags)."));
        }
        ui.add_space(house::S);
        let groups = std::rc::Rc::clone(&self.dups.look.groups);
        let hidden = self.dups.look.hidden.clone();
        let show_hidden = self.dups.look.show_hidden;
        let (mut act, mut more, mut toggle_hidden, mut again, mut near) = (None, false, false, None, Vec::new());
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            (act, near) = self.dup_groups(ui, store, false, &groups);
            more = Self::more_button(ui, "look", self.dups.look.page);
            if !hidden.is_empty() {
                let r = ui.add(house::link(&if show_hidden {
                    "Hide groups marked not duplicates".to_string()
                } else {
                    format!("Show groups marked not duplicates ({})", hidden.len())
                }));
                house::target(&ctx, "look:hidden-link", r.rect);
                if r.clicked() {
                    toggle_hidden = true;
                }
                if show_hidden {
                    for (hi, g) in hidden.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let names: Vec<&str> = g.pics.iter().map(|p| p.pic.name.as_str()).collect();
                            ui.label(RichText::new(format!("{}: {}", g.kind, names.join(", "))).size(house::BODY).color(theme::text_dim()));
                            let r = ui.add(house::link("Show again"));
                            house::target(&ctx, &format!("look:show-again:{hi}"), r.rect);
                            if r.clicked() {
                                again = Some(hi);
                            }
                        });
                    }
                }
            }
        });
        drop(groups); // else the list would be copied to note what was asked
        self.send_previews(&ctx, store, false, &near);
        if toggle_hidden {
            self.dups.look.show_hidden = !show_hidden;
        }
        let now = ctx.input(|i| i.time);
        match act.and_then(|a| self.dup_act(&ctx, store, false, a)) {
            Some(super::dupcard::Act::Secondary(g)) => {
                if let Some(pairs) = self.dups.look.dismiss(g) {
                    // "Not duplicates": the group moves to the hidden list, with Undo.
                    post(&ctx, store, &self.library_inbox, "api/photos/lookalikes/dismiss", json!({ "pairs": pairs }));
                    let until = starbase_design::ui::Message::new(now, "photos-looks", "", Some("Undo")).until;
                    self.dups.look.undo = Some((pairs, until));
                }
            }
            Some(super::dupcard::Act::Keep(g)) => {
                // "Keep all N files" (card 319 S6b): marked reviewed on the server, nothing binned.
                if let Some(body) = self.dups.look.keep_all(g, now) {
                    post_keep_all(&ctx, store, &self.library_inbox, body);
                }
            }
            _ => {}
        }
        if let Some(pairs) = again.and_then(|h| hidden.get(h)).map(|g| g.pairs.clone())
            && self.dups.look.show_again(&pairs)
        {
            post(&ctx, store, &self.library_inbox, "api/photos/lookalikes/undismiss", json!({ "pairs": pairs }));
        }
        if more {
            self.ask_dups(&ctx, store, 1, self.dups.look.page.sent);
        }
        self.looks_note(&ctx, store);
        self.keep_all_look_note(&ctx, store);
        self.refused_note(&ctx);
        self.compare_ui(&ctx, store);
        self.kept_note(&ctx, store);
    }

    /// The one-line message after a refused "Keep all" or Undo (no action).
    fn refused_note(&mut self, ctx: &egui::Context) {
        let Some((text, until)) = self.dups.look.refused.clone() else { return };
        let mut msg = Some(starbase_design::ui::Message { second: None, text, action: None, owner: "photos-look-refused".into(), until });
        let out = starbase_design::ui::message_bar(ctx, theme::look(), &mut msg);
        house::name_message_targets(ctx, &out);
        if out.closed || msg.is_none() {
            self.dups.look.refused = None;
        } else if let (Some(r), Some(m)) = (self.dups.look.refused.as_mut(), msg) {
            r.1 = m.until;
        }
    }

    /// The bar after "Keep all N files": "Marked as reviewed. ... · Undo" (spec table B).
    fn keep_all_look_note(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some(until) = self.dups.look.keep_all.as_ref().map(|k| k.until) else { return };
        let mut msg = Some(starbase_design::ui::Message {
            second: None,
            text: "Marked as reviewed. It shows again if a new copy appears.".into(),
            action: Some("Undo".into()),
            owner: "photos-look-keepall".into(),
            until,
        });
        let out = starbase_design::ui::message_bar(ctx, theme::look(), &mut msg);
        house::name_message_targets(ctx, &out);
        if out.action_clicked {
            if let Some(body) = self.dups.look.unkeep_all() {
                post_keep_all(ctx, store, &self.library_inbox, body);
            }
        } else if out.closed || msg.is_none() {
            self.dups.look.keep_all = None;
        } else if let (Some(k), Some(m)) = (self.dups.look.keep_all.as_mut(), msg) {
            k.until = m.until;
        }
    }

    /// The shared message bar after "Not duplicates": "Marked as not duplicates · Undo".
    fn looks_note(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some((pairs, until)) = self.dups.look.undo.clone() else { return };
        let mut msg = Some(starbase_design::ui::Message {
            second: None,
            text: "Marked as not duplicates".into(),
            action: Some("Undo".into()),
            owner: "photos-looks".into(),
            until,
        });
        let out = starbase_design::ui::message_bar(ctx, theme::look(), &mut msg);
        house::name_message_targets(ctx, &out);
        if out.action_clicked {
            self.dups.look.undo = None;
            if self.dups.look.show_again(&pairs) {
                post(ctx, store, &self.library_inbox, "api/photos/lookalikes/undismiss", json!({ "pairs": pairs }));
            }
        } else if out.closed || msg.is_none() {
            self.dups.look.undo = None;
        } else if let (Some(u), Some(m)) = (self.dups.look.undo.as_mut(), msg) {
            u.1 = m.until;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pic(id: &str, best: bool, ticked: bool, can_bin: bool) -> LPic {
        LPic { pic: Pic { id: id.into(), size: 100, ..Pic::default() }, best, ticked, can_bin, all_size: 100, ..LPic::default() }
    }

    /// Card 319 (data review r2 S1): `binnable` against every (kind, bucket) the server can send,
    /// written from verify_keep's branches. Only "saved" pairs may be ticked (James, 10 Dec); a
    /// burst frame ("moment") has a tick but the server never ticks it for the person.
    #[test]
    fn binnable_matches_what_the_server_keeps_every_reason() {
        let mk = |kind: &str, bucket: &str, best: bool, server_best: bool, can_bin: bool| LPic {
            kind: kind.into(),
            bucket: bucket.into(),
            best,
            server_best,
            can_bin,
            ..LPic::default()
        };
        // (kind, bucket, best, server_best, can_bin, tickable)
        let table = [
            ("best", "keep", true, true, true, false),
            ("saved_again", "bin", false, false, true, true),
            ("same_picture", "bin", false, false, true, true),
            ("saved_again", "stay", false, false, true, false),
            ("same_picture", "stay", false, false, true, false),
            ("changed", "stay", false, false, true, false),
            ("changed", "bin", false, false, true, true), // never sent by the server; bucket decides
            ("moment", "keep", false, false, true, true),
            ("moment", "stay", false, false, true, false), // stay before the moment check, as verify_keep
            ("saved_again", "keep", false, true, true, true), // the old best after Make this the best copy
            ("saved_again", "keep", false, false, true, false),
            ("saved_again", "bin", false, false, false, false), // not mine to bin
            ("moment", "keep", false, false, false, false),
            ("", "", false, false, true, true), // older server / Exact copies: ownership only
            ("", "", false, false, false, false),
        ];
        for (kind, bucket, best, sb, can, want) in table {
            assert_eq!(
                binnable(&mk(kind, bucket, best, sb, can)),
                want,
                "kind {kind:?} bucket {bucket:?} best {best} server_best {sb} can_bin {can}"
            );
        }
    }

    #[test]
    fn untick_make_best_keep_and_undo() {
        let mut l = Looks::default();
        let mut c = pic("c", false, true, true);
        c.copies = vec!["c2".into()];
        c.all_size = 200;
        std::rc::Rc::make_mut(&mut l.groups).push(LGroup {
            key: "k".into(),
            pairs: json!([["x", "y"]]),
            pics: vec![pic("a", true, false, true), pic("b", false, true, true), c],
            ..LGroup::default()
        });
        assert_eq!(l.groups[0].bin_ids(), vec!["b", "c", "c2"], "exact copies go with their picture");
        assert_eq!(l.free(), 300);
        std::rc::Rc::make_mut(&mut l.groups)[0].pics[1].ticked = false;
        assert_eq!(l.groups[0].bin_ids().len(), 2, "unticking drops the count");
        std::rc::Rc::make_mut(&mut l.groups)[0].make_best(2);
        assert!(l.groups[0].pics[2].best && !l.groups[0].pics[0].best && l.groups[0].pics[0].ticked);
        let pairs = l.dismiss(0).unwrap();
        assert!(l.groups.is_empty() && l.hidden.len() == 1);
        assert!(l.show_again(&pairs));
        assert_eq!(l.groups.len(), 1);
        assert_eq!(l.keep_best(0).unwrap(), vec!["a"]);
        assert!(l.groups.is_empty());
    }

    #[test]
    fn the_free_chip_says_why_nothing_can_be_freed() {
        let mut g = LGroup { pics: vec![pic("a", true, false, true), pic("b", false, false, false)], ..LGroup::default() };
        assert_eq!(g.free_chip(), "nothing to free: not yours to bin");
        g.pics[1].can_bin = true;
        g.pics[1].ticked = true;
        assert!(g.free_chip().starts_with("frees "));
    }

    #[test]
    fn view_only_pictures_are_never_binned() {
        let g = LGroup { pics: vec![pic("a", true, false, true), pic("b", false, true, false)], ..LGroup::default() };
        assert!(g.bin_ids().is_empty());
    }
}
