//! Notes (card 148 L6): one rule for a notebook file whose notes share an id (or have none).
//!
//! The app (when it reads a notebook) and the server (before a save or a Bin op) both repair the ids
//! with this same rule, so they agree on which note is which: the first note keeps its id, every later
//! one with the same id (and every note without one) gets the next free `fixed-N`. No note is dropped.

/// For each note's id in file order, the new id it must take (`None` = keep its id).
pub fn repair(ids: &[&str]) -> Vec<Option<String>> {
    let taken: std::collections::HashSet<&str> = ids.iter().copied().collect();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut spare = 0usize;
    ids.iter()
        .map(|id| {
            if !id.is_empty() && seen.insert((*id).to_string()) {
                return None;
            }
            let new = loop {
                spare += 1;
                let id = format!("fixed-{spare}");
                if !taken.contains(id.as_str()) && !seen.contains(&id) {
                    break id;
                }
            };
            seen.insert(new.clone());
            Some(new)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_duplicates_and_missing_ids_get_free_fixed_ids() {
        assert_eq!(repair(&["a", "b"]), vec![None, None]);
        assert_eq!(repair(&["a", "a", "", "fixed-1", "a"]), vec![None, Some("fixed-2".into()), Some("fixed-3".into()), None, Some("fixed-4".into())]);
    }
}
