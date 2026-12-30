//! Who asks, and what the gate found out about them (card 336 S6).
//!
//! `gate` (gate.rs) fills this in from the sign-in and its own checks, and [`Store::route`] reads
//! it from here only. The request's address settings (`q`) hold what the person sent, so a
//! `?who=` or `?refused=` in the address is just a setting nobody reads.
use std::collections::HashMap;

use serde_json::{Map, Value};

use super::{Bad, R};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Caller {
    /// The signed-in person's account name; "" with sign-in off (and for the server's own calls).
    pub who: String,
    /// Whose Bin or storage this is about; "" where the route has none (the store then refuses,
    /// unless it keeps no spaces).
    pub space: String,
    /// Many files as one job: the ids this person may not change, each with its reason. `None` =
    /// nobody checked, and the job does not start ([`Caller::checked`]).
    pub refused: Option<Map<String, Value>>,
    /// Whether they may put an earlier version back.
    pub can_restore: bool,
    /// Card 595: the save says its sender knows a board's own fields (a header, read in `main.rs`).
    /// It only decides whether what the save leaves out was left out on purpose.
    pub knows_fields: bool,
}

/// One request as [`Store::route`] got it, handed on whole: what was sent and who sent it.
#[derive(Clone, Copy)]
pub(super) struct Asked<'a> {
    pub method: &'a str,
    pub p: &'a [String],
    /// What the person sent in the address; never who they are (that is `by`).
    pub q: &'a HashMap<String, String>,
    pub by: &'a Caller,
    pub body: &'a [u8],
    /// The body as it was written before the store lock was taken (ahead.rs).
    pub ahead: Option<&'a super::ahead::Ahead>,
}

impl Caller {
    /// The refused ids of a job of many files; an error when no gate went over them.
    pub(super) fn checked(&self) -> R<&Map<String, Value>> {
        self.refused.as_ref().ok_or_else(|| Bad::new(500, "server error"))
    }
}

/// Store tests write the gate's words next to the person's own settings; they are read here only.
#[cfg(test)]
mod said {
    use std::collections::HashMap;

    use super::super::{BinListing, Index, Reply, Store};
    use super::{Caller, R};

    type Q = HashMap<String, String>;

    impl Caller {
        pub(crate) fn said(q: &Q) -> Caller {
            let word = |k: &str| q.get(k).cloned().unwrap_or_default();
            let refused = Some(serde_json::from_str(&word("refused")).unwrap_or_default());
            Caller {
                who: word("who"),
                space: word("space"),
                refused,
                can_restore: word("can_restore") == "1",
                knows_fields: word("knows_fields") == "1",
            }
        }
    }

    impl Store {
        pub(crate) fn route_said(&self, method: &str, p: &[String], q: &Q, if_match: Option<&str>, body: &[u8]) -> R<Reply> {
            self.route(method, p, q, &Caller::said(q), if_match, body)
        }

        pub(crate) fn route_bin_said(&self, method: &str, p: &[String], q: &Q, index: &mut Index, listed: Option<BinListing>) -> R<Reply> {
            self.route_bin(method, p, q, &Caller::said(q), index, listed)
        }
    }
}
