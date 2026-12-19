//! Card 390 S3a: each picture's DATE fact kept in the photos index, so a Look-alikes build after
//! a restart or a deploy does not read a picture it read before (live: 3,208 reads, 49 s of a
//! 55 s build, every time the server started).
//!
//! A fact is what `real_taken` worked out from the PICTURE file's own bytes: its real taken
//! date and the date the index reader takes from it. Nothing of a details file (sidecar) is
//! kept here, and a read that failed is never kept ("not known" is asked again).
//!
//! Not a schema step (review MUST 1): the table and its triggers are made `IF NOT EXISTS` on
//! every open and the index version is not touched, so an older server opens the file as
//! before (it never names the table; its writes to `photos` still run the triggers).
//!
//! A fact is used only when the picture's size AND modified time in its `photos` row are the
//! ones it was read with, and its `reader` is today's [`READER`]. The triggers delete a fact
//! the moment its row is deleted, moved, or given another size or time, whoever writes it.
//! `WITHOUT ROWID`: SQLite calls no update hook for it, so writing facts never moves the
//! Look-alikes counter (`library.rs` hook), and the name is none the hook counts either.

use std::collections::HashMap;

use rusqlite::{Connection, params};

use super::index::Index;

/// The number of the code that works out a date from a picture's bytes (`real_taken`'s first
/// part rule and `decode::exif_meta*` with the EXIF crate). A fact stored under another number
/// is read again. `date_facts_tests::the_reader_number_moves_with_the_date_code` pins it to
/// that code and fails until it is raised.
pub(super) const READER: i64 = 1;

/// One stored fact: the size and time it was read with, its reader, and the two dates.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Fact {
    pub size: u64,
    pub mtime_ns: i64,
    pub reader: i64,
    pub real: Option<String>,
    pub any: Option<String>,
}

/// The table and its triggers, on every open (no version change; idempotent). A fact whose
/// photos row is gone (stored in a race with a delete) goes too.
pub(super) fn create(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS date_facts(
            path TEXT PRIMARY KEY, size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL,
            reader INTEGER NOT NULL, real TEXT, any TEXT) WITHOUT ROWID;
         CREATE TRIGGER IF NOT EXISTS date_facts_changed AFTER UPDATE OF path, size, mtime_ns ON photos
            WHEN old.path IS NOT new.path OR old.size IS NOT new.size OR old.mtime_ns IS NOT new.mtime_ns
            BEGIN DELETE FROM date_facts WHERE path IN (old.path, new.path); END;
         CREATE TRIGGER IF NOT EXISTS date_facts_deleted AFTER DELETE ON photos
            BEGIN DELETE FROM date_facts WHERE path = old.path; END;
         CREATE TRIGGER IF NOT EXISTS date_facts_added AFTER INSERT ON photos
            BEGIN DELETE FROM date_facts WHERE path = new.path; END;
         DELETE FROM date_facts WHERE path NOT IN (SELECT path FROM photos);",
    )
}

/// Every stored fact, with ONE select (review SHOULD 3: the table holds only pictures a page
/// asked about). An error: none is known, so every picture is read as before.
pub(super) fn load(ix: &Index) -> rusqlite::Result<HashMap<String, Fact>> {
    let mut st = ix.conn().prepare("SELECT path, size, mtime_ns, reader, real, any FROM date_facts")?;
    st.query_map([], |r| {
        let size: i64 = r.get(1)?;
        Ok((r.get(0)?, Fact { size: size as u64, mtime_ns: r.get(2)?, reader: r.get(3)?, real: r.get(4)?, any: r.get(5)? }))
    })?
    .collect()
}

/// Stores `facts` (path, fact) in one transaction; how many were written. Called after the
/// reads, never holding the index across a file read.
pub(super) fn store(ix: &Index, facts: &[(String, Fact)]) -> rusqlite::Result<usize> {
    let tx = ix.conn().unchecked_transaction()?;
    {
        let mut st = tx.prepare(
            "INSERT INTO date_facts(path, size, mtime_ns, reader, real, any) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(path) DO UPDATE SET size = excluded.size, mtime_ns = excluded.mtime_ns, reader = excluded.reader,
                real = excluded.real, any = excluded.any",
        )?;
        for (p, f) in facts {
            st.execute(params![p, f.size as i64, f.mtime_ns, f.reader, f.real, f.any])?;
        }
    }
    tx.commit()?;
    Ok(facts.len())
}

/// Review MUST 2: a refused Keep forgets the stored facts of its group's pictures, so a wrong
/// stored fact can never make a group fail for ever (the next build reads them again).
pub(super) fn forget(ix: &Index, paths: &[String]) -> rusqlite::Result<()> {
    let mut st = ix.conn().prepare("DELETE FROM date_facts WHERE path = ?1")?;
    for p in paths {
        st.execute([p])?;
    }
    Ok(())
}
