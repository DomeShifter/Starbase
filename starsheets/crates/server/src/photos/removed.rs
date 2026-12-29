//! What Photos keeps by a person's username, when their account is removed (card 512,
//! `kept_by_name.rs`): the names they gave people, the pictures they chose for them, their "not
//! alike" and "Keep all" answers, their merges, and who owns what in Locked.

use std::io;
use std::sync::Arc;

use rusqlite::params;

use super::{Index, Photos, decisions_ix, faces};
use crate::store::Store;

/// Who a removed person's records belong to: no username has a ':', so nobody ever matches it.
pub(super) fn nobody(user: &str) -> String {
    format!("removed:{user}")
}

/// The index of `store`, None when there is none and nothing to make one from. One that can't be opened is an error.
fn index_of(store: &Store) -> io::Result<Option<Arc<Photos>>> {
    if let Some(p) = super::running(store) {
        return Ok(Some(p));
    }
    // Without an index the decision lines can still be there: a new index is made from them.
    // So can a copy it would start with (card 702).
    let index = super::cache_root(store).join("index.sqlite");
    let mut files = super::index_start::places(&index, &store.meta());
    files.extend([index, store.meta().join(super::decisions_move::FILE)]);
    if files.iter().all(|f| matches!(f.symlink_metadata(), Err(e) if e.kind() == io::ErrorKind::NotFound)) {
        return Ok(None);
    }
    super::service(store).map(Some).ok_or_else(|| io::Error::other("Photos' index can't be opened"))
}

/// What `user` said in Photos, if any of it is still there.
pub fn names_left(store: &Store, user: &str) -> io::Result<Option<String>> {
    let left = index_of(store).and_then(|p| p.map_or(Ok(false), |p| p.with_db(|ix| any(ix, user)).map_err(io::Error::other)));
    // Photos doesn't work: only a name that an account had before can have left something in it.
    let had_account = || crate::drives::retired(store).is_none_or(|names| names.contains_key(user));
    Ok(left.unwrap_or_else(|_| had_account()).then(|| format!("the names {user} gave people in Photos")))
}

fn any(ix: &Index, user: &str) -> rusqlite::Result<bool> {
    let c = ix.conn();
    for sql in [
        "SELECT EXISTS(SELECT 1 FROM person_names WHERE user = ?1)",
        "SELECT EXISTS(SELECT 1 FROM settings WHERE substr(k, 1, 6) = 'cover:' AND substr(k, -length(?1) - 1) = ':' || ?1)",
        "SELECT EXISTS(SELECT 1 FROM lookalike_dismissed WHERE user = ?1)",
        "SELECT EXISTS(SELECT 1 FROM merges WHERE user = ?1)",
        "SELECT EXISTS(SELECT 1 FROM merges, json_each(merges.kept, '$.names') j WHERE json_valid(merges.kept) AND json_extract(j.value, '$[1]') = ?1)",
        "SELECT EXISTS(SELECT 1 FROM merges, json_each(merges.kept, '$.took') j WHERE json_valid(merges.kept) AND j.value = ?1)",
        "SELECT EXISTS(SELECT 1 FROM merges, json_each(merges.kept, '$.others') j WHERE json_valid(merges.kept) AND json_extract(j.value, '$[1]') = ?1)",
    ] {
        if c.query_row(sql, [user], |r| r.get(0))? {
            return Ok(true);
        }
    }
    decisions_ix::says(c, user)
}

/// Takes all of it away, or nothing.
pub fn forget_names(store: &Store, user: &str) -> io::Result<()> {
    let Some(p) = index_of(store)? else { return Ok(()) };
    p.with_db(|ix| faces::atomic(ix, "removed", || forget(ix, user))).map_err(io::Error::other)
}

fn forget(ix: &Index, user: &str) -> rusqlite::Result<()> {
    let c = ix.conn();
    decisions_ix::note_gone(c, user)?;
    c.execute("DELETE FROM person_names WHERE user = ?1", [user])?;
    c.execute("DELETE FROM settings WHERE substr(k, 1, 6) = 'cover:' AND substr(k, -length(?1) - 1) = ':' || ?1", [user])?;
    c.execute("DELETE FROM lookalike_dismissed WHERE user = ?1", [user])?;
    // Merge records are never deleted (faces.rs). Undoing one of somebody else's must not bring
    // back a name this person gave.
    c.execute("UPDATE merges SET user = ?2 WHERE user = ?1", params![user, nobody(user)])?;
    let all: Vec<(i64, String)> =
        c.prepare("SELECT id, kept FROM merges")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    for (id, kept) in all {
        let Ok(mut k) = serde_json::from_str::<faces::Kept>(&kept) else { continue };
        let before = k.clone();
        for (_, u, name) in k.names.iter_mut().filter(|(_, u, _)| u == user) {
            (*u, *name) = (nobody(user), String::new());
        }
        k.took.iter_mut().filter(|u| *u == user).for_each(|u| *u = nobody(user));
        k.others.iter_mut().for_each(|o| o.retain(|(_, u)| u != user));
        if k != before {
            let kept = serde_json::to_string(&k).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
            c.execute("UPDATE merges SET kept = ?2 WHERE id = ?1", params![id, kept])?;
        }
    }
    Ok(())
}

#[cfg(test)]
impl Photos {
    /// `user` says one thing of each kind (kept_by_name_tests.rs).
    pub(crate) fn say_for_test(&self, user: &str) {
        self.with_db(|ix| -> rusqlite::Result<()> {
            let c = ix.conn();
            c.execute("INSERT OR IGNORE INTO people(id, name, created) VALUES(1, '', 0)", [])?;
            c.execute("INSERT INTO person_names(person, user, name) VALUES(1, ?1, 'Mum')", [user])?;
            c.execute("INSERT INTO lookalike_dismissed(user, a, b) VALUES(?1, 'a', 'b')", [user])?;
            faces::set_setting(ix, &format!("cover:1:{user}"), "7")?;
            decisions_ix::note(c, &format!("apart:{user}:a:b"), true.into(), user)?;
            c.execute("INSERT INTO merges(at, user, person, kept) VALUES(1, ?1, 1, '{}')", [user])?;
            Ok(())
        })
        .unwrap();
    }
}
