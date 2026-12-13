//! Card 341 (P2-4): the Exact copies list reads only what the page needs. The old route loaded
//! every index row (every column) on each page request; this reads four light columns of the
//! rows whose hash is shared, groups and orders them from those, and builds the full rows only
//! for the groups on the page. Nothing here writes: a stale keep-all mark is swept after a scan
//! ([`super::dups_keep::sweep_gone`]), not when someone looks.

use std::collections::{HashMap, HashSet};

use super::dups_keep::{is_hidden, rank_group};
use super::index::{Index, Row};
use super::routes::{PAGE, tag};

/// One group on a page: its content hash, what it wastes, and its copies best first with the
/// reason lines ([`rank_group`]).
pub(super) struct Group {
    pub wasted: u64,
    pub hash: String,
    pub rows: Vec<Row>,
    pub why: Vec<String>,
}

/// The answer for one page of each list.
pub(super) struct Listing {
    /// Space the groups not kept on purpose waste, and how many there are (the whole list, not the page).
    pub wasted: u64,
    pub total: usize,
    pub groups: Vec<Group>,
    pub hidden_total: usize,
    pub hidden: Vec<Group>,
}

struct Light<'a> {
    size: u64,
    id: &'a str,
    path: &'a str,
}

/// Exact groups for `me`. `visible(folder, path)` says whether a picture is on in Photos for the
/// caller (the old `library_rows` filter, asked once per folder); `ids` maps the paths the caller
/// may see to their file ids; `kept` is the person's keep-all marks.
pub(super) fn list(
    ix: &Index,
    mut visible: impl FnMut(&str, &str) -> bool,
    ids: &HashMap<String, String>,
    kept: &HashMap<String, HashSet<String>>,
    me: &str,
    (offset, h_off): (usize, usize),
) -> rusqlite::Result<Listing> {
    let cands = ix.dup_candidates()?;
    let mut on: HashMap<&str, bool> = HashMap::new();
    let mut by: HashMap<&str, Vec<Light>> = HashMap::new();
    for (path, folder, hash, size) in &cands {
        let seen = *on.entry(folder.as_str()).or_insert_with(|| visible(folder, path));
        if let (true, Some(id)) = (seen, ids.get(path)) {
            by.entry(hash.as_str()).or_default().push(Light { size: *size, id, path });
        }
    }
    // Waste = the best copy's size x the others; the copies of one content have one size, so the
    // light columns say it. A group whose sizes differ (a damaged index) is ranked for real.
    let mut groups: Vec<(u64, &str)> = Vec::new();
    let mut hidden: Vec<(u64, &str)> = Vec::new();
    for (h, v) in by.iter().filter(|(_, v)| v.len() > 1) {
        let w = if v.iter().all(|l| l.size == v[0].size) {
            v[0].size * (v.len() as u64 - 1)
        } else {
            let rows = ix.rows_of_hashes(&[h])?;
            let mut mine: Vec<&Row> = rows.iter().filter(|r| v.iter().any(|l| l.path == r.path)).collect();
            rank_group(&mut mine, me);
            mine[0].size * (mine.len() as u64 - 1)
        };
        let ids_of: Vec<&str> = v.iter().map(|l| l.id).collect();
        if is_hidden(kept, tag(h), &ids_of) { hidden.push((w, h)) } else { groups.push((w, h)) }
    }
    let order = |a: &(u64, &str), b: &(u64, &str)| b.0.cmp(&a.0).then(a.1.cmp(b.1));
    groups.sort_by(order);
    hidden.sort_by(order);
    let wasted = groups.iter().map(|g| g.0).sum();
    let build = |of: &[(u64, &str)], from: usize| -> rusqlite::Result<Vec<Group>> {
        let page: Vec<&(u64, &str)> = of.iter().skip(from).take(PAGE).collect();
        let hashes: Vec<&str> = page.iter().map(|g| g.1).collect();
        let mut rows: HashMap<String, Vec<Row>> = HashMap::new();
        for r in ix.rows_of_hashes(&hashes)? {
            if by.get(r.hash.as_deref().unwrap_or("")).is_some_and(|v| v.iter().any(|l| l.path == r.path)) {
                rows.entry(r.hash.clone().unwrap_or_default()).or_default().push(r);
            }
        }
        Ok(page
            .into_iter()
            .filter_map(|&(wasted, h)| {
                let mut owned = rows.remove(h)?;
                // rank_group sorts references; keep the rows in its order.
                let mut refs: Vec<&Row> = owned.iter().collect();
                let why = rank_group(&mut refs, me);
                let order: Vec<i64> = refs.iter().map(|r| r.id).collect();
                owned.sort_by_key(|r| order.iter().position(|i| *i == r.id));
                Some(Group { wasted, hash: h.to_string(), rows: owned, why })
            })
            .collect())
    };
    let (page, hpage) = (build(&groups, offset)?, build(&hidden, h_off)?);
    Ok(Listing { wasted, total: groups.len(), groups: page, hidden_total: hidden.len(), hidden: hpage })
}
