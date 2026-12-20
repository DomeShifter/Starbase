//! Card 390 S3b: each picture's details file (sidecar) BYTES kept in the photos index, so a
//! Look-alikes build after the first (also right after a restart or a deploy) reads no details
//! file it read before (live: stage G0 4.4 s of a ~6 s build).
//!
//! Only the raw bytes are kept (at most [`MAX_STORED`]; a bigger one is read live every build),
//! with their SHA-256, never a judgement (review MUST 3a): what a build concludes from them
//! (typed date, Starbase edits, rating hold, Keep people, the Keep print) is worked out from the
//! bytes by today's code on every build, so a change to that code can never be served from an
//! old answer. "No details file" is kept too (no bytes), only when the photos row records none.
//!
//! The key is the details file's own size and modified time as the photos row records it
//! (`photos.side`, `Row.side`): kept only when the read's own stat equals the row's (review
//! SHOULD 1), used only when the row's is still the same (`IS`: a NULL "none" matches, SHOULD 2).
//!
//! Not a schema step (review MUST 1), as `date_facts`: the table and its triggers are made
//! `IF NOT EXISTS` on every open and the index version is not touched. The triggers forget a
//! picture's bytes the moment its row is deleted, added, moved or records another details file,
//! whoever writes it (MUST 6). `WITHOUT ROWID`: SQLite calls no update hook for it, so storing
//! never moves the Look-alikes counter. Keep never reads this table: it compares the details
//! files' bytes read fresh from the disk (`lookalike_keep::verify_v3`), and a refused Keep
//! forgets its group's rows (`keep_merge::checked_v3`, MUST 2).

use std::collections::HashMap;

use rusqlite::{OptionalExtension, params};
use sha2::{Digest, Sha256};

use super::index::Index;

/// The biggest details file kept (bytes). Bigger ones are read live on every build.
pub(super) const MAX_STORED: usize = 16 << 10;

/// One kept details file: the row's key it was read under, and its bytes (`None`: there is no
/// details file).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Kept {
    pub side: Option<String>,
    pub bytes: Option<Vec<u8>>,
}

/// The table and its triggers, on every open (no version change; idempotent). Rows without a
/// photos row (stored in a race with a delete) go too.
pub(super) fn create(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS side_facts(
            path TEXT PRIMARY KEY, side TEXT, bytes BLOB, sha TEXT) WITHOUT ROWID;
         CREATE TRIGGER IF NOT EXISTS side_facts_changed AFTER UPDATE OF path, side ON photos
            WHEN old.path IS NOT new.path OR old.side IS NOT new.side
            BEGIN DELETE FROM side_facts WHERE path IN (old.path, new.path); END;
         CREATE TRIGGER IF NOT EXISTS side_facts_deleted AFTER DELETE ON photos
            BEGIN DELETE FROM side_facts WHERE path = old.path; END;
         CREATE TRIGGER IF NOT EXISTS side_facts_added AFTER INSERT ON photos
            BEGIN DELETE FROM side_facts WHERE path = new.path; END;
         DELETE FROM side_facts WHERE path NOT IN (SELECT path FROM photos);",
    )
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// The kept details files of `paths` (one point lookup each, review SHOULD 3: no `IN` list), the
/// index held for these selects only. A row whose bytes do not give its SHA is left out (read
/// live). An error: none is known, so every one is read as before.
pub(super) fn load(ix: &Index, paths: &[&str]) -> rusqlite::Result<HashMap<String, Kept>> {
    let mut st = ix.conn().prepare_cached("SELECT side, bytes, sha FROM side_facts WHERE path = ?1")?;
    let mut out = HashMap::new();
    for p in paths {
        let got = st
            .query_row([p], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<Vec<u8>>>(1)?, r.get::<_, Option<String>>(2)?)))
            .optional()?;
        let Some((side, bytes, h)) = got else { continue };
        if bytes.as_deref().map(sha) != h {
            continue;
        }
        out.insert(p.to_string(), Kept { side, bytes });
    }
    Ok(out)
}

/// Stores `kept` (path, bytes) in one transaction; how many were written. Called after the
/// reads, never holding the index across a file read.
pub(super) fn store(ix: &Index, kept: &[(String, Kept)]) -> rusqlite::Result<usize> {
    let tx = ix.conn().unchecked_transaction()?;
    {
        let mut st = tx.prepare(
            "INSERT INTO side_facts(path, side, bytes, sha) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(path) DO UPDATE SET side = excluded.side, bytes = excluded.bytes, sha = excluded.sha",
        )?;
        for (p, k) in kept {
            st.execute(params![p, k.side, k.bytes, k.bytes.as_deref().map(sha)])?;
        }
    }
    tx.commit()?;
    Ok(kept.len())
}

/// Review MUST 2: a refused Keep forgets the kept details files of its group's pictures, so a
/// stale copy can never make a group fail for ever (the next build reads them live).
pub(super) fn forget(ix: &Index, paths: &[String]) -> rusqlite::Result<()> {
    let mut st = ix.conn().prepare("DELETE FROM side_facts WHERE path = ?1")?;
    for p in paths {
        st.execute([p])?;
    }
    Ok(())
}
