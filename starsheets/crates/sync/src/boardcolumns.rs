//! Card 536: how a Kanban board's column is known, by the web app and the server alike: by `uid`, a
//! number like a card's, whatever its name and place. A new column gets a random one. A column from
//! before ids has the one worked out from its name here: every page and the server come to the same
//! number, so two of them giving it at once is no matter. The way it is worked out may never change.

/// The column's id in the file.
pub const ID: &str = "uid";

/// The id each column has itself; 0 = none, also for the second of two with one id.
pub fn own_ids(columns: &[(u64, &str)]) -> Vec<u64> {
    let first = |i: usize| !columns[..i].iter().any(|c| c.0 == columns[i].0);
    columns.iter().enumerate().map(|(i, c)| if first(i) { c.0 } else { 0 }).collect()
}

/// An id for every column, given as (id or 0, name). None of `taken` is handed out.
pub fn ids(columns: &[(u64, &str)], taken: &[u64]) -> Vec<u64> {
    let mut out = own_ids(columns);
    for (i, (_, name)) in columns.iter().enumerate() {
        if out[i] == 0 {
            let free = (0..).map(|n| from_name(name, n)).find(|id| !out.contains(id) && !taken.contains(id));
            out[i] = free.unwrap_or_default();
        }
    }
    out
}

/// 52 bits, as a card's id; `n` tells columns of one name apart.
fn from_name(name: &str, n: u64) -> u64 {
    let bytes = name.bytes().chain([0xff]).chain(n.to_le_bytes());
    let hash = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    (hash >> 12).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// These numbers stand in people's boards: another one would make another column of it.
    #[test]
    fn an_old_column_always_gets_the_same_id() {
        assert_eq!(ids(&[(0, "A"), (0, "To do"), (0, "A")], &[]), [2345519043552588, 2295039806177586, 1800520164898391]);
    }

    #[test]
    fn no_two_columns_get_one_id() {
        let a = ids(&[(0, "A")], &[])[0];
        assert_eq!(own_ids(&[(7, "A"), (0, "B"), (7, "C"), (0, "D")]), [7, 0, 0, 0]);
        // Renamed since, and now there is another "A"; or that id is known to be somebody else's.
        for (columns, taken) in [(vec![(0, "A"), (a, "Renamed")], vec![]), (vec![(0, "A"), (7, "B")], vec![a])] {
            let got = ids(&columns, &taken);
            assert!(got[0] != 0 && got[0] != a && got[1] == columns[1].0, "{got:?}");
        }
    }
}
