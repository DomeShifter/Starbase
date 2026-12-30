//! Who gets files that are put back under a person's name. Whatever puts files from an earlier time
//! into somebody's folder asks here, and tells whoever asked for it to whom they went.

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::store::Store;
use crate::{auth, drives};

/// Who gets the files somebody had at an earlier time, when somebody else puts them back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Gets {
    /// The person whose name they are under.
    Them,
    /// Whoever puts them back.
    Asker,
    /// Whoever puts them back says which of the two; when they don't, they get them.
    AskerChooses,
}

/// The accounts there are, and the names that were removed: `None` when that can't be read.
pub(crate) struct Names {
    users: Option<Vec<Map<String, Value>>>,
    removed: Option<HashMap<String, i64>>,
}

impl Names {
    pub(crate) fn read(store: &Store) -> Names {
        Names { users: auth::records(store).ok().map(|all| auth::accounts(&all)), removed: drives::retired(store) }
    }

    /// Who gets the files `whose` had at `then`, when `asker` puts them back. `whose` is a username,
    /// exactly; a shared drive goes by who is in it, not by this.
    pub(crate) fn who_gets(&self, whose: &str, then: Option<jiff::Timestamp>, asker: &str) -> Gets {
        if whose == asker {
            return Gets::Them;
        }
        let account = self.users.as_deref().and_then(|users| auth::entry(users, whose));
        let (Some(account), Some(then)) = (account, then) else { return Gets::Asker };
        // Its own date first (in seconds; one made in the same second may be from just after). It
        // was there then, and a name never changes hands: also when its removal didn't finish.
        let made = account.get("created").and_then(Value::as_i64).filter(|at| *at > 0);
        if made.is_some_and(|at| at < then.as_second()) {
            return Gets::Them;
        }
        // Then the list of removed names (in milliseconds).
        let Some(removed) = &self.removed else { return Gets::Asker };
        match (made, removed.get(whose)) {
            (Some(_), None) => Gets::AskerChooses,
            (Some(_), Some(_)) => Gets::Asker,
            (None, at) if at.is_none_or(|at| *at < then.as_millisecond()) => Gets::Them,
            (None, _) => Gets::Asker,
        }
    }

    /// The accounts whose files from `then` go to whom `asker` chooses.
    pub(crate) fn to_choose(&self, then: Option<jiff::Timestamp>, asker: &str) -> Vec<&str> {
        let names = self.users.iter().flatten().filter_map(|u| u.get("username").and_then(Value::as_str));
        names.filter(|name| self.who_gets(name, then, asker) == Gets::AskerChooses).collect()
    }
}
