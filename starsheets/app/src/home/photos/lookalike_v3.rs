//! Card 319 v3 S6a: Look-alikes ticks from the server's v3 answer (`photos[].v3`, S3-S5b). A tick
//! box on every column (ticked = Bin all of its files I may bin), `chosen` = the files of every
//! column whose tick differs from the server's default, the last kept box greyed (the shared
//! `lookalike_rule::keeps_one`), and the header tally, chips, frees and Keep button worked out
//! from the current ticks (rule 16). Keep sends `{lookalike{key, stamp}, bin, chosen}`.

use serde_json::{Value as Json, json};
use starbase_design::lookalike_rule::{self as rule, Bucket};

use super::lookalikes::{LGroup, LPic, files_word, lost_words};

/// The hover on the last kept column's greyed box (spec table B).
pub(in crate::home) const LAST_HOVER: &str = "A group always keeps at least one copy. To bin this one, untick another copy first.";

/// The rule in one line, under the tally (spec table B "Rule line").
pub(in crate::home) const RULE_LINE: &str = "Each version keeps its best copy. A copy that adds a date, place or camera is kept too.";

/// The hover on "Make this the best copy" (spec table B).
pub(in crate::home) const BEST_HOVER: &str = "Keep this copy as its version's best. To keep both, untick \"Bin this copy\" instead.";

/// One column's v3 answer.
#[derive(Clone, Debug, Default)]
pub(in crate::home) struct V3 {
    /// keep | bin | moment | hard (any other word: never binned).
    pub default: String,
    pub hard: Option<String>,
    pub mine: bool,
    /// S6b (rule 12): its version, whether it is that version's best NOW (the badge, no "Make
    /// this the best copy") and whether the server's answer made it the best.
    pub version: i64,
    pub best_now: bool,
    pub server_best: bool,
    /// The rule-4 reason (`default_reason`: best | lesser | moves:date+place | ...), worked out
    /// again after "Make this the best copy"; `moves_to` = the new best's name then.
    pub reason: String,
    pub moves_to: Option<String>,
    /// What this copy's receiver file has recorded (`has`: what it lacks when kept), what any of
    /// its files has recorded (`gives`: what moves when it is binned; card 368 SH), and a moment
    /// photo (never moves details).
    pub has: rule::Details,
    pub gives: rule::Details,
    pub moment: bool,
    /// The person chose another best copy in this column's version (its reasons were reworked).
    pub reworked: bool,
    /// Card 319 S11a: the Compare details data (cells, deciding check, folders, details, arrivals).
    pub compare: super::compare_model::ColData,
}

/// `v3` is the column's `v3` part; `id` its picture and `best` the old group-wide best flag (the
/// version's best when the server named none).
pub(in crate::home) fn parse(j: &Json, id: &str, best: bool) -> Option<V3> {
    let d = j["default"].as_str()?;
    let vb = j["version_best"].as_str().filter(|s| !s.is_empty());
    let best_now = vb.map_or(best, |b| b == id);
    let has = |k: &str| j["has"][k].as_bool().unwrap_or(false);
    // An answer without `gives` (before card 368 SH `has` was the whole stack's) gives its `has`.
    let gives = |k: &str| j["gives"][k].as_bool().unwrap_or_else(|| has(k));
    Some(V3 {
        default: d.into(),
        hard: j["hard"].as_str().map(str::to_string),
        mine: j["mine"].as_bool().unwrap_or(false),
        version: j["version"].as_i64().unwrap_or(0),
        best_now,
        server_best: best_now,
        reason: j["default_reason"].as_str().unwrap_or("").into(),
        moves_to: None,
        has: rule::Details { date: has("date"), place: has("place"), camera: has("camera") },
        gives: rule::Details { date: gives("date"), place: gives("place"), camera: gives("camera") },
        moment: j["moment"].as_bool().unwrap_or(false),
        reworked: false,
        compare: super::compare_model::parse(j),
    })
}

/// The badge and the missing "Make this the best copy": v3 = its version's best now.
pub(in crate::home) fn shows_best(p: &LPic) -> bool {
    p.v3.as_ref().map_or(p.best, |v| v.best_now)
}

/// The rule-4 reason word the server sends (`best_copy::why_id`).
fn why_id(w: rule::Why) -> String {
    match w {
        rule::Why::Hard(_) => "hard".into(),
        rule::Why::Moment => "moment".into(),
        rule::Why::Best => "best".into(),
        rule::Why::Lesser => "lesser".into(),
        rule::Why::Moves(d) => {
            let f: Vec<&str> = [(d.date, "date"), (d.place, "place"), (d.camera, "camera")].iter().filter(|x| x.0).map(|x| x.1).collect();
            format!("moves:{}", f.join("+"))
        }
    }
}

/// Card 368 S5a: the longest line a tile shows, in letters (a tile cut James's line at 32).
pub(in crate::home) const TILE_LETTERS: usize = 30;

/// A tile line of TILE_LETTERS or fewer: a longer one ends with "…" (the tile's hover has it all).
pub(in crate::home) fn cut(text: &str) -> String {
    if text.chars().count() <= TILE_LETTERS {
        return text.to_string();
    }
    let head: String = text.chars().take(TILE_LETTERS - 1).collect();
    format!("{}…", head.trim_end())
}

/// After "Make this the best copy" in its version: ("Its place moves to", "c.jpg"), ("Its
/// details move to", "c.jpg") for all three (the binned tile's words of James's 11 Dec rule 4; card
/// 368 S5a: the file it moves to is a line of its own).
pub(in crate::home) fn moves_line(p: &LPic) -> Option<(String, String)> {
    let v = p.v3.as_ref().filter(|v| v.reworked)?;
    let to = v.moves_to.as_ref()?;
    let f: Vec<&str> = v.reason.strip_prefix("moves:")?.split('+').filter(|f| !f.is_empty()).collect();
    let list = match f.as_slice() {
        [] => return None,
        [one] => one.to_string(),
        // Date, place and camera are all the details there are (lead, 17 Dec): 34 letters otherwise.
        [_, _, _] => "details".to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    Some((format!("Its {list} {} to", if f.len() == 1 { "moves" } else { "move" }), to.clone()))
}

/// The old "Why kept / Why binned" sentence no longer holds for a column whose best changed.
pub(in crate::home) fn stale_why(p: &LPic) -> bool {
    p.v3.as_ref().is_some_and(|v| v.reworked && v.best_now != v.server_best)
}

/// The first tick: the server's v3 default when it sent one, else its old `ticked`.
pub(in crate::home) fn first_tick(j: &Json) -> bool {
    match j["v3"]["default"].as_str() {
        Some(d) => d == "bin",
        None => j["ticked"].as_bool().unwrap_or(false),
    }
}

/// The files a tick on this column bins: the picture if I may bin it and my own exact copies
/// (`copies` holds only those). None for a Hard column or a default this build does not know.
pub(in crate::home) fn ids(p: &LPic) -> Vec<String> {
    let Some(v) = &p.v3 else { return Vec::new() };
    if v.hard.is_some() || Bucket::parse(&v.default).is_none_or(|b| b == Bucket::Hard) {
        return Vec::new();
    }
    p.can_bin.then(|| p.pic.id.clone()).into_iter().chain(p.copies.iter().cloned()).collect()
}

/// The person changed this column away from the server's default ("You chose Keep/Bin").
pub(in crate::home) fn overridden(p: &LPic) -> bool {
    p.v3.as_ref().is_some_and(|v| p.ticked != (v.default == "bin")) && !ids(p).is_empty()
}

/// "You chose Bin" / "You chose Keep" for an overridden column; "You chose another copy" on a
/// version's old best binned by "Make this the best copy" (rule 12).
pub(in crate::home) fn chose_line(p: &LPic) -> Option<&'static str> {
    let moved = p.v3.as_ref().is_some_and(|v| v.server_best && !v.best_now);
    overridden(p).then_some(match (p.ticked, moved) {
        (true, true) => "You chose another copy",
        (true, false) => "You chose Bin",
        _ => "You chose Keep",
    })
}

/// The tick's words: "Bin this copy (2 files)", "(2 of 3 files)" when some files are not mine.
pub(in crate::home) fn tick_label(p: &LPic, moment: bool) -> String {
    let n = ids(p).len() as u64;
    let word = if moment { "photo" } else { "copy" };
    if n < p.files_total { format!("Bin this {word} ({n} of {})", files_word(p.files_total)) } else { format!("Bin this {word} ({})", files_word(n)) }
}

/// The verdict: "Bin · 2 files", "Bin · 2 of 3 files", "Keep · 3 files".
pub(in crate::home) fn verdict(p: &LPic) -> (&'static str, String) {
    let n = ids(p).len() as u64;
    let all = p.files_total.max(n);
    match (p.ticked && n > 0, n < all) {
        (true, true) => ("bin", format!("Bin · {n} of {}", files_word(all))),
        (true, false) => ("bin", format!("Bin · {}", files_word(n))),
        _ => ("keep", format!("Keep · {}", files_word(all))),
    }
}

/// Under a partly binned column: the files Keep leaves ("1 file is Ben's, so it is kept", "1 file
/// is shared with you, so it is kept"; "not yours" when the page was not told whose).
pub(in crate::home) fn partial_line(p: &LPic) -> Option<String> {
    let n = p.files_total.saturating_sub(ids(p).len() as u64);
    (p.ticked && n > 0 && !ids(p).is_empty()).then(|| kept_line(p, n))
}

/// The words for `n` files Keep leaves in a binned column, by whose they are.
pub(in crate::home) fn kept_line(p: &LPic, n: u64) -> String {
    let left: Vec<&super::lookalikes::LFile> = p.files.iter().filter(|f| f.stay.is_some()).collect();
    let all = left.len() as u64 == n;
    let owner = left.first().and_then(|f| f.owner.as_deref()).filter(|o| left.iter().all(|f| f.owner.as_deref() == Some(*o)));
    let whose = match (all, owner) {
        (true, Some(o)) => format!("{o}'s"),
        (true, None) if left.iter().all(|f| f.stay.as_deref() == Some("shared")) => "shared with you".into(),
        _ => "not yours".into(),
    };
    if n == 1 { format!("1 file is {whose}, so it is kept") } else { format!("{n} files are {whose}, so they are kept") }
}

/// A Hard column's one line (spec table B "Hard keeps"), from the server's hard id.
pub(in crate::home) fn hard_note(p: &LPic) -> Option<String> {
    let v = p.v3.as_ref()?;
    Some(match v.hard.as_deref()? {
        "reading" => "Still reading its details".into(),
        "not_compared" => "Not compared yet".into(),
        "shared" => "Shared with you, so it is kept".into(),
        "unchecked" => "Couldn't check its edits, so it's kept".into(),
        "second_name" => "The kept file under a second name, so it is kept".into(),
        _ => p.why_not.clone().unwrap_or_else(|| "Not yours, so it is kept".into()),
    })
}

/// What a version's best copy looks like next to the group's best: "Original colours", "Colours
/// changed", "Cropped", "Turned", "Your edit" (from the server's `change` / `stay`, never from
/// its sentences).
fn version_kind(rep: &LPic, is_first: bool) -> &'static str {
    if is_first {
        return "Original colours";
    }
    if rep.stay.as_deref() == Some("stay.edit") {
        return "Your edit";
    }
    match rep.change.as_deref() {
        Some(c) if c.starts_with("cropped") => "Cropped",
        Some("turned") => "Turned",
        Some(c) if c.starts_with("colours") => "Colours changed",
        _ if rep.kind == "saved_again" || rep.kind == "same_picture" => "Original colours",
        _ => "Changed copy",
    }
}

/// One stretch of neighbouring columns of one version, in the order shown (card 368 S12).
#[derive(Clone, Debug, PartialEq)]
pub struct VersionRun {
    /// "Version 2 · Colours changed" (never with "(continued)").
    pub label: String,
    /// The version, 0-based.
    pub version: i64,
    /// First and last position in the order shown.
    pub first: usize,
    pub last: usize,
    /// A run of this version came before this one (the version is split by another).
    pub continued: bool,
}

impl LGroup {
    /// "Version 1 · Original colours" over the first column of each version in the order shown
    /// (`order` = indexes into `pics`); a version split by another repeats its label with
    /// "(continued)". Indexed like `pics`; empty for a page without versions.
    pub fn version_labels(&self, order: &[usize]) -> Vec<Option<String>> {
        let mut out = vec![None; self.pics.len()];
        if !self.is_v3() {
            return out;
        }
        let ver = |i: usize| self.pics[i].v3.as_ref().map_or(0, |v| v.version);
        let top = self.pics.iter().filter_map(|p| p.v3.as_ref()).map(|v| v.version).min().unwrap_or(0);
        let mut seen: Vec<i64> = Vec::new();
        let mut prev: Option<i64> = None;
        for &i in order {
            let v = ver(i);
            if prev != Some(v) {
                let rep = self.pics.iter().find(|p| p.v3.as_ref().is_some_and(|w| w.version == v && w.best_now)).unwrap_or(&self.pics[i]);
                let more = if seen.contains(&v) { " (continued)" } else { "" };
                out[i] = Some(format!("Version {} \u{b7} {}{more}", v + 1, version_kind(rep, v == top)));
                seen.push(v);
            }
            prev = Some(v);
        }
        out
    }
    /// The runs of the order shown, one per stretch of neighbouring columns of one version
    /// (card 368 S12): the version's label without "(continued)", its number, the first and last
    /// position in `order`, and whether an earlier run already showed that version. Empty for a
    /// page without versions.
    pub fn version_runs(&self, order: &[usize]) -> Vec<VersionRun> {
        if !self.is_v3() {
            return Vec::new();
        }
        let labels = self.version_labels(order);
        let ver = |i: usize| self.pics[i].v3.as_ref().map_or(0, |v| v.version);
        let mut runs: Vec<VersionRun> = Vec::new();
        for (k, &i) in order.iter().enumerate() {
            match runs.last_mut() {
                Some(r) if r.version == ver(i) => r.last = k,
                _ => {
                    let full = labels[i].clone().unwrap_or_default();
                    let continued = full.ends_with(" (continued)");
                    let label = full.trim_end_matches(" (continued)").to_string();
                    runs.push(VersionRun { label, version: ver(i), first: k, last: k, continued });
                }
            }
        }
        runs
    }
    /// [`Self::version_labels`] for columns wrapped `per_row` to a row: the first column of a row
    /// whose version is the one the row above ended with has no label of its own, so it gets that
    /// version's label with "(continued)".
    pub fn version_labels_wrapped(&self, order: &[usize], per_row: usize) -> Vec<Option<String>> {
        let mut out = self.version_labels(order);
        let ver = |i: usize| self.pics[i].v3.as_ref().map(|v| v.version);
        let mut label_of: std::collections::HashMap<Option<i64>, String> = Default::default();
        for &i in order {
            if let Some(l) = &out[i] {
                label_of.insert(ver(i), l.trim_end_matches(" (continued)").to_string());
            }
        }
        if self.is_v3() {
            for (k, &i) in order.iter().enumerate() {
                if per_row > 0 && k > 0 && k % per_row == 0 && out[i].is_none() && ver(order[k - 1]) == ver(i) {
                    out[i] = label_of.get(&ver(i)).map(|l| format!("{l} (continued)"));
                }
            }
        }
        out
    }
    /// Every file id (a column's picture and its exact copies) -> its version (0-based). Empty
    /// unless the page has versions.
    pub fn version_of_ids(&self) -> std::collections::HashMap<String, i64> {
        let mut m = std::collections::HashMap::new();
        if self.is_v3() {
            for p in &self.pics {
                let v = p.v3.as_ref().map_or(0, |v| v.version);
                m.extend(std::iter::once(p.pic.id.clone()).chain(p.copies.iter().cloned()).map(|id| (id, v)));
            }
        }
        m
    }
    /// Every column has a v3 answer: the page follows the v3 rules.
    pub fn is_v3(&self) -> bool {
        !self.pics.is_empty() && self.pics.iter().all(|p| p.v3.is_some())
    }
    /// The files Keep sends: the ticked columns' files minus Hard and other people's files.
    pub fn v3_bin(&self) -> Vec<String> {
        self.pics.iter().filter(|p| p.ticked).flat_map(ids).collect()
    }
    /// The files of every column whose tick differs from the server's default.
    pub fn v3_chosen(&self) -> Vec<String> {
        self.pics.iter().filter(|p| overridden(p)).flat_map(ids).collect()
    }
    /// The Keep body (v3). `None` without a stamp.
    pub fn v3_keep_body(&self) -> Option<Json> {
        if self.stamp.is_empty() {
            return None;
        }
        // Card 319 S10: an Exact copies group names its group by the server's key and the list page
        // (offset, hidden_offset) its stamp was made for; the bin list is the ticked columns' files.
        let group = if self.kind == "exact" {
            json!({"exact": {"key": self.exact_key, "stamp": self.stamp, "offset": self.page.0, "hidden_offset": self.page.1}})
        } else {
            json!({"lookalike": {"key": self.key, "stamp": self.stamp}})
        };
        let mut body = group;
        body["bin"] = json!(self.v3_bin());
        body["chosen"] = json!(self.v3_chosen());
        Some(body)
    }
    /// Every file of the group (the server's count when sent).
    pub fn v3_files(&self) -> u64 {
        self.counts.as_ref().map_or_else(|| self.pics.iter().map(|p| p.files_total).sum(), |c| c.files)
    }
    /// Ticking column `i` would bin the last of my files (rule 7): its box is greyed.
    pub fn last_kept(&self, i: usize) -> bool {
        let Some(p) = self.pics.get(i).filter(|p| !p.ticked) else { return false };
        let all: Vec<(String, bool)> = self
            .pics
            .iter()
            .flat_map(|q| {
                let own = ids(q);
                // A column of mine that can't be binned (still reading, ...) still keeps a file.
                let held = (own.is_empty() && q.v3.as_ref().is_some_and(|v| v.mine)).then(|| (q.pic.id.clone(), true));
                own.into_iter().map(|id| (id, true)).chain(held)
            })
            .collect();
        let held: Vec<rule::Held> = all.iter().map(|(id, mine)| rule::Held { id, mine: *mine }).collect();
        let going: Vec<String> = self.v3_bin().into_iter().chain(ids(p)).collect();
        let bin: std::collections::HashSet<&str> = going.iter().map(String::as_str).collect();
        !rule::keeps_one(&held, &bin)
    }
    /// "Why binned:" chips: (words, files), one per reason in column order.
    pub fn v3_chips(&self) -> Vec<(String, u64)> {
        let mut out: Vec<(String, u64)> = Vec::new();
        for p in self.pics.iter().filter(|p| p.ticked) {
            let n = ids(p).len() as u64;
            if n == 0 {
                continue;
            }
            // Exact copies have no version `why`: the server's own words ("Same file") stand.
            let w = chose_line(p)
                .map(str::to_string)
                .unwrap_or_else(|| if p.why.is_empty() && !p.reason.is_empty() { p.reason.clone() } else { lost_words(&p.why).to_string() });
            match out.iter_mut().find(|(k, _)| *k == w) {
                Some(e) => e.1 += n,
                None => out.push((w, n)),
            }
        }
        out
    }
    /// What the ticked columns free: their sizes, without the picture when it is not mine.
    pub fn v3_free(&self) -> u64 {
        let pics = self.pics.iter().filter(|p| p.ticked && !ids(p).is_empty());
        pics.map(|p| if p.can_bin { p.all_size } else { p.all_size.saturating_sub(p.pic.size) }).sum()
    }
    /// Rule 12: column `i` becomes its version's best. Inside that version only: the badge moves,
    /// `i` is kept, the old best is binned (unless it is my last kept copy, rule 7) and every
    /// column's rule-4 reason is worked out again against the new best. Other versions: untouched.
    pub fn make_best_v3(&mut self, i: usize) {
        let Some(v) = self.pics.get(i).and_then(|p| p.v3.clone()) else { return };
        if v.best_now {
            return;
        }
        let same = |p: &LPic| p.v3.as_ref().is_some_and(|w| w.version == v.version);
        let old = self.pics.iter().position(|p| same(p) && p.v3.as_ref().is_some_and(|w| w.best_now));
        let (name, best_has) = (self.pics[i].pic.name.clone(), v.has);
        for (k, p) in self.pics.iter_mut().enumerate().filter(|(_, p)| same(p)) {
            let w = p.v3.as_mut().expect("same version");
            w.best_now = k == i;
            w.reworked = true;
            if w.hard.is_some() || w.moment {
                continue;
            }
            let f = rule::Facts { hard: None, moment: false, version_best: k == i, own: w.gives, best: best_has };
            let why = rule::default_bucket(f).1;
            w.reason = why_id(why);
            w.moves_to = matches!(why, rule::Why::Moves(_)).then(|| name.clone());
        }
        self.pics[i].ticked = false;
        if let Some(o) = old {
            // The group-wide flag (best_id: Keep's fallback Undo) follows when the old best held it.
            if self.pics[o].best {
                self.pics[o].best = false;
                self.pics[i].best = true;
            }
            self.pics[o].ticked = false;
            self.pics[o].ticked = !ids(&self.pics[o]).is_empty() && !self.last_kept(o);
        }
    }
    /// Card 368 S5a (spec 3a, E5): he made a smaller copy his version's best and the bigger one
    /// goes to the Bin: ("Smaller: 900 × 675,", "binned copy 1000 × 750"), amber on the kept
    /// tile. None unless both sizes are known and the bigger copy is ticked now.
    pub fn smaller_lines(&self, i: usize) -> Option<(String, String)> {
        let p = self.pics.get(i)?;
        let v = p.v3.as_ref().filter(|v| v.best_now && !v.server_best && !p.ticked)?;
        let old = self.pics.iter().find(|o| o.ticked && o.v3.as_ref().is_some_and(|w| w.version == v.version && w.server_best))?;
        let known = p.w > 0 && p.h > 0 && old.w > 0 && old.h > 0;
        (known && p.w * p.h < old.w * old.h).then(|| (format!("Smaller: {} × {},", p.w, p.h), format!("binned copy {} × {}", old.w, old.h)))
    }
    /// Rule 10: "Keep all N files" (nothing ticked) asks the Keep-all route with the group and the
    /// page's stamp only: never a bin list. `None` when something is ticked or without a stamp.
    pub fn keep_all_body(&self) -> Option<Json> {
        (self.is_v3() && self.kind != "exact" && self.v3_bin().is_empty() && !self.stamp.is_empty())
            .then(|| json!({"key": self.key, "stamp": self.stamp, "on": true}))
    }
    /// The Keep button: "Keep 2 files, bin 5", or "Keep all 7 files" when nothing is ticked.
    pub fn v3_button(&self) -> String {
        let (all, bin) = (self.v3_files(), self.v3_bin().len() as u64);
        if bin == 0 { format!("Keep all {}", files_word(all)) } else { format!("Keep {}, bin {bin}", files_word(all.saturating_sub(bin))) }
    }
}

/// After a v3 Keep: the toast ("Kept 2 files. Moved 5 files to the Bin. Moved to the kept copy:
/// people tags, 1 star.") and the Undo body (`keep_id` from this Keep's reply; a Keep that moved
/// nothing has none, so its Undo only brings the files back through the old path).
pub(in crate::home) fn kept(reply: &Json, files: u64, keep: &str) -> (String, Json) {
    let n = reply["binned"].as_array().map_or(0, Vec::len) as u64;
    let mut t = format!("Kept {}. Moved {} to the Bin.", files_word(files.saturating_sub(n)), files_word(n));
    if let Some(say) = reply["say"].as_str().filter(|s| !s.is_empty()) {
        t.push_str(&format!(" {say}"));
    }
    let left = reply["not_binned"].as_array().map_or(0, Vec::len);
    if left > 0 {
        t.push_str(&format!(" {left} couldn't be binned."));
    }
    let undo = match reply["keep_id"].as_str() {
        Some(id) => json!({"keep_id": id, "binned": reply["binned"]}),
        None => json!({"keep": keep, "binned": reply["binned"]}),
    };
    (t, undo)
}
