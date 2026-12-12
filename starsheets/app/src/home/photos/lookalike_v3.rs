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

/// One column's v3 answer.
#[derive(Clone, Debug, Default)]
pub(in crate::home) struct V3 {
    /// keep | bin | moment | hard (any other word: never binned). `version` and `default_reason`
    /// are read by S6b/S7 (version labels, reason words).
    pub default: String,
    pub hard: Option<String>,
    pub mine: bool,
}

pub(in crate::home) fn parse(j: &Json) -> Option<V3> {
    let d = j["default"].as_str()?;
    Some(V3 { default: d.into(), hard: j["hard"].as_str().map(str::to_string), mine: j["mine"].as_bool().unwrap_or(false) })
}

/// The first tick: the server's v3 default when it sent one, else its old `ticked`.
pub(in crate::home) fn first_tick(j: &Json) -> bool {
    match parse(&j["v3"]) {
        Some(v) => v.default == "bin",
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

/// "You chose Bin" / "You chose Keep" for an overridden column.
pub(in crate::home) fn chose_line(p: &LPic) -> Option<&'static str> {
    overridden(p).then_some(if p.ticked { "You chose Bin" } else { "You chose Keep" })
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

/// Under a partly binned column: the files Keep leaves ("1 file is not yours, so it is kept").
pub(in crate::home) fn partial_line(p: &LPic) -> Option<String> {
    let n = p.files_total.saturating_sub(ids(p).len() as u64);
    (p.ticked && n > 0 && !ids(p).is_empty())
        .then(|| if n == 1 { "1 file is not yours, so it is kept".into() } else { format!("{n} files are not yours, so they are kept") })
}

impl LGroup {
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
        (!self.stamp.is_empty())
            .then(|| json!({"lookalike": {"key": self.key, "stamp": self.stamp}, "bin": self.v3_bin(), "chosen": self.v3_chosen()}))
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
            let w = chose_line(p).unwrap_or_else(|| lost_words(&p.why)).to_string();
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
