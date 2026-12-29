//! The photo index: one SQLite file beside the server's own state (never in people's folders).
//!
//! It is derived, but not disposable on its own: people's People and Keep choices (names, faces
//! put right, "not this person", covers, Not duplicates, Keep all) are kept as lines in the
//! decisions file in the store's settings folder (card 332, `decisions*.rs`); the index holds a
//! copy. Deleting the index means every picture is read again and those choices come back from
//! the file as their faces are found (a choice whose face isn't found yet waits). The schema
//! has a version (`PRAGMA user_version`) and steps from one version to the next in [`migrate`];
//! each row has a stable integer `id` (kept when a file is renamed or moved), which the later
//! tables for faces, places, tags and albums (Part 2) will point at.

use std::collections::HashSet;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use super::decode::Meta;

/// The schema version this server writes.
pub const SCHEMA: i32 = 18;

/// The expression index on a picture's thumbnail key (card 341); see [`migrate`].
pub const KEY_INDEX: &str = "photos_thumb_key";
/// The error a picture gets when its file couldn't be read (tried again at the next start).
pub const UNREADABLE: &str = "couldn't read the file";

/// Where a picture is in the work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Found, not read yet (or changed since).
    Pending = 0,
    /// Read: thumbnails and EXIF are there.
    Ready = 1,
    /// Couldn't be read (the row's `error` says why); tried again when the file changes.
    Failed = 2,
    /// A kind of picture this server can't read yet (HEIC, RAW, AVIF…): listed, no thumbnails.
    Unsupported = 3,
}

impl State {
    fn from(n: i64) -> State {
        match n {
            1 => State::Ready,
            2 => State::Failed,
            3 => State::Unsupported,
            _ => State::Pending,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            State::Pending => "pending",
            State::Ready => "ready",
            State::Failed => "failed",
            State::Unsupported => "unsupported",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Row {
    pub id: i64,
    pub path: String,
    pub folder: String,
    pub name: String,
    pub size: u64,
    pub mtime_ns: i64,
    pub media: String,
    pub hash: Option<String>,
    pub state: State,
    pub error: Option<String>,
    pub meta: Meta,
    /// A hash of the picture's edits (its XMP sidecar), None when it has none.
    pub edits: Option<String>,
    /// The sidecar's size and modified time when it was read (None: there was none).
    pub side: Option<String>,
    /// The thumbnails' key: the content hash, or a hash of it and the edits.
    pub thumb: Option<String>,
    /// The labels people typed (the sidecar's Info fields), one per line: what search finds.
    pub labels: Option<String>,
    /// A video's length and shoot date, once read from its header (None: not read yet, or not a
    /// video). Kept here so a restart doesn't read every video on the NAS again.
    pub video: Option<VideoInfo>,
    /// Card 312 P3.2: the ThumbHash of its thumbnail (about 25 bytes, `thumbhash` crate), drawn
    /// as a blurred colour tile until the preview arrives. Kept for the current thumbnail key
    /// only; None until its thumbnail is next made (an index from before has none).
    pub th: Option<Vec<u8>>,
}

/// What a video's header said: its length in seconds and shoot date (`YYYY-MM-DDTHH:MM:SS`),
/// either missing when the header has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoInfo {
    pub duration: Option<f64>,
    pub created: Option<String>,
}

impl Row {
    /// The key its thumbnails are kept under (and its `v`): with the edits, else the content.
    pub fn thumb_key(&self) -> Option<&str> {
        self.thumb.as_deref().or(self.hash.as_deref())
    }
}

/// What [`Index::open_or_rebuild`] had to do.
#[derive(Debug, Default)]
pub struct Opened {
    /// Where a damaged index was moved to.
    pub aside: Option<std::path::PathBuf>,
    /// The copy it was repaired from, and how old that copy was.
    pub restored: Option<(std::path::PathBuf, std::time::Duration)>,
}

/// Who a folder was switched on by when only a share asked for it (card 292): the people it is
/// shared with have Photos on. Its pictures are read for them, but the owner never turned Photos
/// on there, so the owner's library leaves them out, and the switch goes with the share. Not an
/// account name (names never hold a NUL).
pub const SHARE_ON: &str = "\u{0}share";

/// SQL: the picture `p` lies in a shared drive (its path starts with `+`, as
/// [`crate::drives::is_drive_space`] says; `,` is the next character after `+`). True only on a
/// server with spaces: ask that first.
pub(super) const IN_A_DRIVE: &str = "(p.path >= '+' AND p.path < ',')";

pub struct Index {
    conn: Connection,
    /// What changed, for the library list's "only the changes" replies (library.rs, card 188).
    journal: std::sync::Arc<super::library::Journal>,
}

pub(super) const COLUMNS: &str = "id, path, folder, name, size, mtime_ns, media, hash, state, error, width, height, orientation, taken, make, model, lat, lon, alt, edits, side, thumb, labels, duration, created, video_read, th";

/// The lookups by content or by thumbnail key that also ask for read pictures only
/// (state = 1). The plus sign keeps SQLite off the `photos_state` index, which it otherwise takes
/// here, reading every finished picture for each lookup (`content_lookup_tests.rs` reads the query plan of each).
pub(super) const THUMBHASH_MISSING: &str = "SELECT EXISTS(SELECT 1 FROM photos WHERE thumb = ?1 AND +state = 1 AND th IS NULL)";
pub(super) const PUT_THUMBHASH: &str = "UPDATE photos SET th = ?2 WHERE thumb = ?1 AND +state = 1 AND th IS NOT ?2";
pub(super) fn by_hash_sql() -> String {
    format!("SELECT {COLUMNS} FROM photos WHERE hash = ?1 AND +state = 1")
}
pub(super) fn meta_of_hash_sql() -> String {
    format!("SELECT {COLUMNS}, own FROM photos WHERE hash = ?1 AND +state = 1 LIMIT 1")
}

pub(super) fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok(Row {
        id: r.get(0)?,
        path: r.get(1)?,
        folder: r.get(2)?,
        name: r.get(3)?,
        size: r.get::<_, i64>(4)? as u64,
        mtime_ns: r.get(5)?,
        media: r.get(6)?,
        hash: r.get(7)?,
        state: State::from(r.get(8)?),
        error: r.get(9)?,
        meta: Meta {
            width: r.get::<_, Option<u32>>(10)?.unwrap_or(0),
            height: r.get::<_, Option<u32>>(11)?.unwrap_or(0),
            orientation: r.get::<_, Option<u16>>(12)?.unwrap_or(1),
            taken: r.get(13)?,
            make: r.get(14)?,
            model: r.get(15)?,
            lat: r.get(16)?,
            lon: r.get(17)?,
            alt: r.get(18)?,
        },
        edits: r.get(19)?,
        side: r.get(20)?,
        thumb: r.get(21)?,
        labels: r.get(22)?,
        video: if r.get::<_, i64>(25)? != 0 { Some(VideoInfo { duration: r.get(23)?, created: r.get(24)? }) } else { None },
        th: r.get(26)?,
    })
}

/// A picture's sidecar as read: a hash of its edits (None: no change) and its stat (None: no
/// sidecar).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    pub edits: Option<String>,
    pub stat: Option<String>,
    /// The sidecar's labels, one per line (None: none).
    pub labels: Option<String>,
    /// The sidecar's date taken, place and camera: they win over the file's (card 260).
    pub over: super::sidecar_meta::Over,
}

/// The folder part and the name part of a path inside the store.
pub fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

/// What Photos tells people when the index was made by a newer Starbase (after a rollback).
pub const NEWER_INDEX: &str = "This Photos index was made by a newer Starbase; update Starbase to use it.";

/// The error for an index made by a newer Starbase. The file is never changed: it holds People's
/// names, merges, "not duplicates" marks and Keep marks that no older build can rebuild.
#[derive(Debug)]
pub struct NewerIndex;

impl std::fmt::Display for NewerIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(NEWER_INDEX)
    }
}

impl std::error::Error for NewerIndex {}

fn newer_error() -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(NewerIndex))
}

/// Whether `e` is [`NewerIndex`].
pub fn is_newer(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::ToSqlConversionFailure(b) if b.downcast_ref::<NewerIndex>().is_some())
}

/// Whether `e` is about the disk or the rights there, not about what the file holds: such a file
/// may be good, so it is never moved aside or replaced.
fn is_place(e: &rusqlite::Error) -> bool {
    use rusqlite::ErrorCode::*;
    matches!(e.sqlite_error_code(), Some(SystemIoFailure | DiskFull | CannotOpen | PermissionDenied | ReadOnly | DatabaseBusy | DatabaseLocked))
}

/// The schema version stored in the file's header (bytes 60..64), read without opening it as a
/// database, so that looking never writes. When a write-ahead log sits beside it, the newest
/// page-1 frame of that log (made with the log's own salt) says what the version really is: a
/// newer build that was killed before its last checkpoint leaves its version only there.
/// None: no file, or not a sound database header.
pub(super) fn file_version(path: &Path) -> Option<i32> {
    use std::io::Read;
    let mut head = [0u8; 100];
    std::fs::File::open(path).ok()?.read_exact(&mut head).ok()?;
    if &head[..16] != b"SQLite format 3\0" {
        return None;
    }
    let mut v = i32::from_be_bytes([head[60], head[61], head[62], head[63]]);
    let page = match u16::from_be_bytes([head[16], head[17]]) {
        1 => 65536usize,
        n => n as usize,
    };
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    if let Ok(mut f) = std::fs::File::open(std::path::PathBuf::from(wal)) {
        let mut all = Vec::new();
        if f.read_to_end(&mut all).is_ok() && all.len() >= 32 && page >= 512 {
            let salt = all[16..24].to_vec();
            let mut at = 32;
            while at + 24 + page <= all.len() {
                let fh = &all[at..at + 24];
                if fh[8..16] == salt[..] && fh[0..4] == [0, 0, 0, 1] {
                    let d = &all[at + 24..at + 24 + page];
                    v = i32::from_be_bytes([d[60], d[61], d[62], d[63]]);
                }
                at += 24 + page;
            }
        }
    }
    // Bytes that no version writes: a damaged header, not a newer Starbase.
    let sound = page.is_power_of_two() && page >= 512 && head[21..24] == [64, 32, 32] && head[18..20].iter().all(|b| (1..=2).contains(b));
    (sound && (0..=SCHEMA + 1000).contains(&v)).then_some(v)
}

/// Steps the schema up to [`SCHEMA`]. A newer schema than this server knows (a downgrade) is
/// refused and left exactly as it is ([`NewerIndex`]).
fn migrate(conn: &Connection, upto: i32) -> rusqlite::Result<()> {
    let v: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if v > SCHEMA {
        return Err(newer_error());
    }
    if v < 1 {
        conn.execute_batch(
            "BEGIN;
            CREATE TABLE photos(
                id INTEGER PRIMARY KEY,
                path TEXT NOT NULL UNIQUE,
                folder TEXT NOT NULL,
                name TEXT NOT NULL,
                size INTEGER NOT NULL,
                mtime_ns INTEGER NOT NULL,
                media TEXT NOT NULL,
                hash TEXT,
                state INTEGER NOT NULL DEFAULT 0,
                error TEXT,
                render TEXT,
                width INTEGER, height INTEGER, orientation INTEGER,
                taken TEXT, make TEXT, model TEXT,
                lat REAL, lon REAL, alt REAL,
                indexed_at INTEGER
            );
            CREATE INDEX photos_folder ON photos(folder);
            CREATE INDEX photos_hash ON photos(hash);
            CREATE INDEX photos_state ON photos(state);
            CREATE INDEX photos_taken ON photos(taken);
            -- Folders Photos is turned on for (with everything inside them): only these are
            -- indexed. Who turned it on, and when.
            CREATE TABLE folders(
                path TEXT PRIMARY KEY,
                enabled_by TEXT NOT NULL,
                enabled_at INTEGER NOT NULL
            );
            PRAGMA user_version = 1;
            COMMIT;",
        )?;
    }
    if v < 2 {
        // Edits (XMP sidecars): the thumbnails' key includes them.
        conn.execute_batch(
            "BEGIN;
            ALTER TABLE photos ADD COLUMN edits TEXT;
            ALTER TABLE photos ADD COLUMN side TEXT;
            ALTER TABLE photos ADD COLUMN thumb TEXT;
            UPDATE photos SET thumb = hash;
            CREATE INDEX photos_thumb ON photos(thumb);
            PRAGMA user_version = 2;
            COMMIT;",
        )?;
    }
    if v < 3 {
        // Faces and people (faces.rs, ml.rs): kept by thumbnail key, so a renamed or moved
        // picture keeps them; derived like everything here, except the names people give.
        conn.execute_batch(super::faces::SCHEMA_V3)?;
    }
    if v < 4 {
        // People's names, per account (faces.rs).
        conn.execute_batch(super::faces::SCHEMA_V4)?;
    }
    if v < 5 {
        // When each picture entered the index ("Scan now" says what is new since last time).
        conn.execute_batch(
            "BEGIN;
            ALTER TABLE photos ADD COLUMN added INTEGER NOT NULL DEFAULT 0;
            PRAGMA user_version = 5;
            COMMIT;",
        )?;
    }
    if v < 6 {
        // Which face finder looked at each picture (faces.rs `DETECT_VERSION`): older ones are
        // re-checked once for faces they missed.
        conn.execute_batch(super::faces::SCHEMA_V6)?;
    }
    if v < 7 {
        // Faces remember their picture's content hash (faces.rs `SCHEMA_V7`).
        conn.execute_batch(super::faces::SCHEMA_V7)?;
    }
    if v < 8 {
        // AI tags and picture fingerprints (tags.rs `SCHEMA_V8`).
        conn.execute_batch(super::tags::SCHEMA_V8)?;
    }
    if v < 9 {
        // The labels people typed, for search. Forgetting the sidecars' stamps makes the next
        // scan read every sidecar again (and so fill the labels); thumbnails keep their keys.
        conn.execute_batch(
            "BEGIN;
            ALTER TABLE photos ADD COLUMN labels TEXT;
            UPDATE photos SET side = NULL WHERE side IS NOT NULL;
            PRAGMA user_version = 9;
            COMMIT;",
        )?;
    }
    if v < 10 {
        // People's merge records, for undo (faces.rs `SCHEMA_V10`).
        conn.execute_batch(super::faces::SCHEMA_V10)?;
    }
    if v < 11 {
        // Look-alike sketches and suspect pairs (lookalike.rs `SCHEMA_V11`).
        conn.execute_batch(super::lookalike::SCHEMA_V11)?;
    }
    if v < 12 {
        // "Not duplicates" marks on look-alike pairs (lookalike_route.rs `SCHEMA_V12`).
        conn.execute_batch(super::lookalike_route::SCHEMA_V12)?;
    }
    if v < 13 {
        // Videos' length and shoot date, read once from the header (`video_read` = 1 once read,
        // so "read, has no date" differs from "not read yet"). Columns already there (an index
        // stepped down by hand) are kept, so the step can run again.
        let have: HashSet<String> =
            conn.prepare("SELECT name FROM pragma_table_info('photos')")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let mut sql = String::from("BEGIN;");
        for (col, ty) in [("duration", "REAL"), ("created", "TEXT"), ("video_read", "INTEGER NOT NULL DEFAULT 0")] {
            if !have.contains(col) {
                sql.push_str(&format!("ALTER TABLE photos ADD COLUMN {col} {ty};"));
            }
        }
        conn.execute_batch(&(sql + "PRAGMA user_version = 13; COMMIT;"))?;
    }
    if v < 14 {
        // Card 260: the file's own date, place and camera (JSON), while the columns hold the
        // sidecar's first. Forgetting the sidecars' stamps makes the next scan read them again.
        // A column already there (an index or kept copy stepped down by hand) is kept, so the
        // step can run again, like step 13.
        let has_own: bool = conn.query_row("SELECT COUNT(*) FROM pragma_table_info('photos') WHERE name = 'own'", [], |r| r.get::<_, i64>(0))? > 0;
        let add = if has_own { "" } else { "ALTER TABLE photos ADD COLUMN own TEXT;" };
        conn.execute_batch(&format!(
            "BEGIN;
            {add}
            UPDATE photos SET side = NULL WHERE side IS NOT NULL;
            PRAGMA user_version = 14;
            COMMIT;"
        ))?;
    }
    if v < 15 {
        // Card 320: look-alikes' sub-seconds and picture-data hashes (lookalike.rs `SCHEMA_V15`).
        conn.execute_batch(super::lookalike::SCHEMA_V15)?;
    }
    if v < 16 {
        // Card 319: the best-copy ranking's marks (lookalike.rs `schema_v16`, which may run again).
        super::lookalike::schema_v16(conn)?;
    }
    if v < 17 {
        // Card 312 P3.2: each picture's ThumbHash (`th`). Pictures read before have none: their
        // grey tile stays until the thumbnail is next made (nothing is worked out at start-up).
        // A column already there (stepped down by hand) is kept, so the step can run again.
        let has: bool = conn.query_row("SELECT COUNT(*) FROM pragma_table_info('photos') WHERE name = 'th'", [], |r| r.get::<_, i64>(0))? > 0;
        let add = if has { "" } else { "ALTER TABLE photos ADD COLUMN th BLOB;" };
        conn.execute_batch(&format!("BEGIN; {add} PRAGMA user_version = 17; COMMIT;"))?;
    }
    if v < 18 && upto >= 18 {
        // Card 332: decision lines, waiting face lines, person ids and each face's `fk`
        // (decisions_ix.rs `schema_v18`: additive only, may run again).
        super::decisions_ix::schema_v18(conn)?;
    }
    // Card 341 (R14): the thumbnail key (`COALESCE(thumb, hash)`) is looked up by a dozen
    // statements; with no index on that very expression each was a scan of the whole table.
    // NOT a schema step: an index changes no table, an older server ignores it (SQLite keeps it
    // up to date on its writes) and opens the file as before, so a rollback needs no rescan.
    // Idempotent, so it runs on every open (a no-op once there; one pass over the rows once).
    conn.execute_batch(&format!("CREATE INDEX IF NOT EXISTS {KEY_INDEX} ON photos(COALESCE(thumb, hash));"))?;
    // Card 332 S6b-2: the decision lines' `applied` flag, the same way (no schema step).
    super::decisions_ix::applied_flag(conn)?;
    // Card 666: who each "Yes, this is …" was about, the same way (no schema step).
    super::faces::confirmed_table(conn)?;
    // Card 653: what is known of earlier answers and scans, the same way (no schema step).
    super::same_faces::start(conn)?;
    // Card 390 S3a: each picture's date fact for Look-alikes, the same way (no schema step).
    super::date_facts::create(conn)?;
    // Card 390 S3b: each picture's details file bytes for Look-alikes, the same way.
    super::side_facts::create(conn)?;
    Ok(())
}

impl Index {
    /// Paths of the pictures that entered the index after `since` (Unix seconds).
    pub fn added_since(&self, since: i64) -> rusqlite::Result<Vec<String>> {
        let mut st = self.conn.prepare("SELECT path FROM photos WHERE added > ?1")?;
        st.query_map(params![since], |r| r.get(0))?.collect()
    }

    /// The change journal every write to this index notes in (library.rs).
    pub fn journal(&self) -> std::sync::Arc<super::library::Journal> {
        self.journal.clone()
    }

    /// The connection, for the faces tables (faces.rs).
    pub(super) fn conn(&self) -> &Connection {
        &self.conn
    }

    /// The same, for a test that counts SQLite's steps.
    #[cfg(test)]
    pub(super) fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    /// Opens (or makes) the index at `path`. Only this server uses it, so it holds the file
    /// for itself (`locking_mode=EXCLUSIVE`): then the write-ahead log needs no shared-memory
    /// file, which network file systems (a store on a NAS share) don't do reliably.
    pub fn open(path: &Path) -> rusqlite::Result<Index> {
        // Before any pragma: those can rewrite the header of a file this build must not touch.
        if file_version(path).is_some_and(|v| v > SCHEMA) {
            return Err(newer_error());
        }
        let mut conn = Connection::open(path)?;
        conn.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let ok: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if ok != "ok" {
            return Err(rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT), Some(ok)));
        }
        // Card 332: an index from before schema 18 (it holds People's decisions) gets a checked copy
        // of its own first (index_copy.rs `PRE_SCHEMA18`). No copy, no step: it stays on 17 (the
        // new tables are unused until card 332's writers arrive) and the next start tries again.
        let v: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if v > SCHEMA {
            let bad = rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT);
            return Err(rusqlite::Error::SqliteFailure(bad, Some("its header is damaged".into())));
        }
        let mut upto = SCHEMA;
        if (1..18).contains(&v)
            && let Err(why) = super::index_copy::pre_schema18_copy(&conn, path)
        {
            eprintln!("photos: index kept on schema {v} until the next start: the copy before the schema-18 change failed ({why})");
            upto = 17;
        }
        migrate(&conn, upto)?;
        let journal = super::library::Journal::new();
        conn.update_hook(Some(journal.hook()))?;
        Ok(Index { conn, journal })
    }

    /// [`Self::open`], and when the file can't be used (damaged, or not a database at all), it is
    /// moved aside (`index.sqlite.broken-<time>`, with its journal) and repaired from the first of
    /// `copies` that opens and passes the check (index_copy.rs, card 196); with none usable, a new
    /// one is started (pictures are read again). Only the newest two broken files are kept.
    pub fn open_or_rebuild(path: &Path, copies: &[std::path::PathBuf]) -> rusqlite::Result<(Index, Opened)> {
        match Index::open(path) {
            Ok(ix) => Ok((ix, Opened::default())),
            Err(e) if is_newer(&e) || is_place(&e) => Err(e),
            Err(e) => {
                let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let aside = path.with_extension(format!("sqlite.broken-{stamp}"));
                if std::fs::rename(path, &aside).is_err() {
                    return Err(e);
                }
                let sides = || {
                    for ext in ["-wal", "-shm", "-journal"] {
                        let mut side = path.as_os_str().to_owned();
                        side.push(ext);
                        let _ = std::fs::remove_file(std::path::PathBuf::from(side));
                    }
                };
                sides();
                super::index_copy::prune_broken(path);
                let mut unread = None;
                let tmp = super::index_copy::tmp_of(path);
                for c in copies {
                    match std::fs::metadata(c) {
                        Ok(m) if m.is_file() => {}
                        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                            unread = Some(format!("{}: {e}", c.display()));
                            continue;
                        }
                        _ => continue,
                    }
                    let age = std::fs::metadata(c).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).unwrap_or_default();
                    // Under another name until it says that it is a copy (card 702).
                    let mut noted = Ok(());
                    let put = std::fs::copy(c, &tmp).and_then(|_| {
                        noted = super::index_start::note_copied(&tmp);
                        std::fs::rename(&tmp, path)
                    });
                    if let Err(e) = put {
                        unread = Some(format!("{}: {e}", c.display()));
                    } else {
                        match Index::open(path).and_then(|ix| noted.map(|()| ix)) {
                            Ok(ix) => return Ok((ix, Opened { aside: Some(aside), restored: Some((c.clone(), age)) })),
                            Err(e) if is_newer(&e) => {
                                // A copy from a newer Starbase: keep it where it is, put the file back, refuse.
                                let _ = std::fs::remove_file(path);
                                sides();
                                let _ = std::fs::rename(&aside, path);
                                return Err(e);
                            }
                            Err(e) if is_place(&e) => unread = Some(format!("{}: {e}", c.display())),
                            Err(_) => {}
                        }
                    }
                    let _ = std::fs::remove_file(&tmp);
                    let _ = std::fs::remove_file(path);
                    sides();
                }
                // Card 702: a copy that is there but can't be read now may be a good one.
                if let Some(why) = unread {
                    let _ = std::fs::rename(&aside, path);
                    return Err(rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_IOERR), Some(why)));
                }
                Ok((Index::open(path)?, Opened { aside: Some(aside), restored: None }))
            }
        }
    }

    /// Turns Photos on for `folder` (and everything inside it).
    pub fn enable(&self, folder: &str, by: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO folders(path, enabled_by, enabled_at) VALUES (?1, ?2, strftime('%s','now')) ON CONFLICT(path) DO NOTHING",
            params![folder, by],
        )?;
        // A real switch takes over one made only for a share (card 292): it then stays on when
        // the share goes, and the owner's library shows it.
        if by != SHARE_ON {
            super::faces::set_setting(self, super::index_start::FILLED, "1")?;
            self.conn.execute("UPDATE folders SET enabled_by = ?2 WHERE path = ?1 AND enabled_by = ?3", params![folder, by, SHARE_ON])?;
        }
        Ok(())
    }

    /// The folders switched on by `by` alone (card 292: [`SHARE_ON`]).
    pub fn enabled_by(&self, by: &str) -> rusqlite::Result<Vec<String>> {
        let mut s = self.conn.prepare_cached("SELECT path FROM folders WHERE enabled_by = ?1 ORDER BY path")?;
        s.query_map(params![by], |r| r.get(0))?.collect()
    }

    /// Removes the switch at exactly `folder` when `by` made it (never the folders inside it,
    /// which someone may have switched on themselves). True when one was removed.
    pub fn drop_switch(&self, folder: &str, by: &str) -> rusqlite::Result<bool> {
        Ok(self.conn.execute("DELETE FROM folders WHERE path = ?1 AND enabled_by = ?2", params![folder, by])? > 0)
    }

    /// Turns Photos off for `folder` and every folder inside it, and forgets their pictures.
    /// Returns the thumbnail keys that were in use there (their thumbnails may now go).
    pub fn disable(&self, folder: &str) -> rusqlite::Result<Vec<String>> {
        let (lo, hi) = (format!("{folder}/"), format!("{folder}0"));
        let inside = if folder.is_empty() { "1" } else { "(path = ?1 OR (path >= ?2 AND path < ?3))" };
        self.conn.execute(&format!("DELETE FROM folders WHERE {inside}"), params![folder, lo, hi])?;
        let inside = if folder.is_empty() { "1" } else { "(folder = ?1 OR (folder >= ?2 AND folder < ?3))" };
        let mut s = self.conn.prepare(&format!("SELECT DISTINCT thumb FROM photos WHERE thumb IS NOT NULL AND {inside}"))?;
        let hashes: Vec<String> = s.query_map(params![folder, lo, hi], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        self.conn.execute(&format!("DELETE FROM photos WHERE {inside}"), params![folder, lo, hi])?;
        Ok(hashes)
    }

    /// Switched-on folders at or inside `from` now live under `to` (card 275). Returns their
    /// new paths. A switch already at the new path wins.
    pub fn moved_enabled(&self, from: &str, to: &str) -> rusqlite::Result<Vec<String>> {
        let fp = format!("{from}/");
        let n = fp.chars().count() as i64;
        let mut s = self.conn.prepare("SELECT path FROM folders WHERE path = ?1 OR substr(path, 1, ?3) = ?2")?;
        let old: Vec<String> = s.query_map(params![from, fp, n], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let mut moved = Vec::new();
        for path in old {
            let new = if path == from { to.to_string() } else { format!("{to}/{}", &path[fp.len()..]) };
            self.conn.execute("UPDATE OR IGNORE folders SET path = ?2 WHERE path = ?1", params![path, new])?;
            self.conn.execute("DELETE FROM folders WHERE path = ?1", params![path])?;
            moved.push(new);
        }
        Ok(moved)
    }

    /// The folders Photos is on for.
    pub fn enabled(&self) -> rusqlite::Result<Vec<String>> {
        let mut s = self.conn.prepare_cached("SELECT path FROM folders ORDER BY path")?;
        s.query_map([], |r| r.get(0))?.collect()
    }

    /// Card 312 P3.2: whether a ready picture with thumbnail key `key` still lacks its ThumbHash.
    pub fn thumbhash_missing(&self, key: &str) -> rusqlite::Result<bool> {
        self.conn.query_row(THUMBHASH_MISSING, params![key], |r| r.get(0))
    }

    /// Card 312 P3.2: the ThumbHash of thumbnail key `key`, for every picture with that key (copies
    /// share it). Only rows that change are written (each is a change the open lists pick up).
    pub fn put_thumbhash(&self, key: &str, th: &[u8]) -> rusqlite::Result<usize> {
        self.conn.execute(PUT_THUMBHASH, params![key, th])
    }

    /// Whether any picture still has thumbnails under this key (they are still wanted).
    pub fn thumb_used(&self, key: &str) -> rusqlite::Result<bool> {
        self.conn.query_row("SELECT EXISTS(SELECT 1 FROM photos WHERE thumb = ?1)", params![key], |r| r.get(0))
    }

    /// Pictures made with another renderer (an older server) are made again; failed ones too,
    /// since a newer server may read them.
    pub fn renderer_changed(&self, render: &str) -> rusqlite::Result<usize> {
        self.conn.execute("UPDATE photos SET state = 0 WHERE state IN (1, 2) AND (render IS NULL OR render != ?1)", params![render])
    }

    /// Pictures that failed only because their file couldn't be read (a network share that
    /// dropped out, card 221) are read again: they were never shown to be broken.
    pub fn retry_unreadable(&self) -> rusqlite::Result<usize> {
        self.conn.execute("UPDATE photos SET state = 0, error = NULL WHERE state = 2 AND error = ?1", params![UNREADABLE])
    }

    pub fn get(&self, path: &str) -> rusqlite::Result<Option<Row>> {
        self.conn.query_row(&format!("SELECT {COLUMNS} FROM photos WHERE path = ?1"), params![path], row).optional()
    }

    /// Every read picture with this content hash (the `photos_hash` index: no scan).
    pub fn by_hash(&self, hash: &str) -> rusqlite::Result<Vec<Row>> {
        let mut s = self.conn.prepare_cached(&by_hash_sql())?;
        s.query_map(params![hash], row)?.collect()
    }

    /// Card 341 (P2-4): the light columns (path, folder, hash, size) of every picture whose hash is
    /// shared with another row, for the Duplicates list. A library with few copies reads few rows:
    /// the `photos_hash` index finds the shared hashes, no full row is built.
    pub fn dup_candidates(&self) -> rusqlite::Result<Vec<(String, String, String, u64)>> {
        let mut s = self.conn.prepare_cached(
            "SELECT path, folder, hash, size FROM photos WHERE hash IN (SELECT hash FROM photos WHERE hash IS NOT NULL GROUP BY hash HAVING COUNT(*) > 1)",
        )?;
        s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? as u64)))?.collect()
    }

    /// Card 341 (P2-4): whether any picture passes `by_path` and `by_folder` (stops at the first).
    pub fn any_row(&self, by_path: impl Fn(&str) -> bool, mut by_folder: impl FnMut(&str, &str) -> bool) -> rusqlite::Result<bool> {
        let mut s = self.conn.prepare_cached("SELECT path, folder FROM photos")?;
        let mut rows = s.query([])?;
        let mut on: std::collections::HashMap<String, bool> = Default::default();
        while let Some(r) = rows.next()? {
            let (path, folder): (String, String) = (r.get(0)?, r.get(1)?);
            if by_path(&path) && *on.entry(folder.clone()).or_insert_with(|| by_folder(&folder, &path)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Card 341 (P2-4): the full rows (any state) of these content hashes, in a few queries.
    pub fn rows_of_hashes(&self, hashes: &[&str]) -> rusqlite::Result<Vec<Row>> {
        let mut out = Vec::new();
        for chunk in hashes.chunks(200) {
            let marks = vec!["?"; chunk.len()].join(",");
            let mut s = self.conn.prepare(&format!("SELECT {COLUMNS} FROM photos WHERE hash IN ({marks})"))?;
            for r in s.query_map(rusqlite::params_from_iter(chunk.iter()), row)? {
                out.push(r?);
            }
        }
        Ok(out)
    }

    /// Card 341 (P2-24): the full rows (any state) of these paths, in a few queries (the path
    /// index finds each one; the rest of the library is never read).
    pub fn rows_of_paths(&self, paths: &[&str]) -> rusqlite::Result<Vec<Row>> {
        let mut out = Vec::new();
        for chunk in paths.chunks(200) {
            let marks = vec!["?"; chunk.len()].join(",");
            let mut s = self.conn.prepare(&format!("SELECT {COLUMNS} FROM photos WHERE path IN ({marks})"))?;
            for r in s.query_map(rusqlite::params_from_iter(chunk.iter()), row)? {
                out.push(r?);
            }
        }
        Ok(out)
    }

    /// The path of each of these pictures and when it was taken: [`Self::rows_of_paths`] for a count and an order.
    pub fn taken_of_paths(&self, paths: &[&str]) -> rusqlite::Result<Vec<(String, Option<String>)>> {
        let mut out = Vec::with_capacity(paths.len());
        for chunk in paths.chunks(200) {
            let marks = vec!["?"; chunk.len()].join(",");
            let mut s = self.conn.prepare_cached(&format!("SELECT path, taken FROM photos WHERE path IN ({marks})"))?;
            for r in s.query_map(rusqlite::params_from_iter(chunk.iter()), |r| Ok((r.get(0)?, r.get(1)?)))? {
                out.push(r?);
            }
        }
        Ok(out)
    }

    /// Up to `limit` pictures with an id above `after`, by id: the whole index a batch at a time
    /// (card 364 S2: a 100k library's list no longer holds every row at once).
    pub fn rows_after(&self, after: i64, limit: usize) -> rusqlite::Result<Vec<Row>> {
        let mut s = self.conn.prepare_cached(&format!("SELECT {COLUMNS} FROM photos WHERE id > ?1 ORDER BY id LIMIT ?2"))?;
        s.query_map(params![after, limit as i64], row)?.collect()
    }

    /// The pictures in `folder` ("" = the top), and in every folder inside it with `deep`.
    pub fn in_folder(&self, folder: &str, deep: bool) -> rusqlite::Result<Vec<Row>> {
        if !deep {
            let mut s = self.conn.prepare_cached(&format!("SELECT {COLUMNS} FROM photos WHERE folder = ?1"))?;
            return s.query_map(params![folder], row)?.collect();
        }
        if folder.is_empty() {
            let mut s = self.conn.prepare_cached(&format!("SELECT {COLUMNS} FROM photos"))?;
            return s.query_map([], row)?.collect();
        }
        // "a/b/" up to "a/b0" ('0' comes right after '/'): every path inside, using the index.
        let mut s = self.conn.prepare_cached(&format!("SELECT {COLUMNS} FROM photos WHERE folder = ?1 OR (folder >= ?2 AND folder < ?3)"))?;
        s.query_map(params![folder, format!("{folder}/"), format!("{folder}0")], row)?.collect()
    }

    /// Notes a file as found with this size and modified time. A new file, or one whose size or
    /// time changed, is (again) waiting to be read. Returns true when it now waits.
    pub fn found(&self, path: &str, size: u64, mtime_ns: i64, media: &str, supported: bool) -> rusqlite::Result<bool> {
        let want = if supported { State::Pending } else { State::Unsupported } as i64;
        let (folder, name) = split(path);
        let had: Option<(i64, i64, i64)> = self
            .conn
            .query_row("SELECT size, mtime_ns, state FROM photos WHERE path = ?1", params![path], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        match had {
            None => {
                self.conn.execute(
                    "INSERT INTO photos(path, folder, name, size, mtime_ns, media, state, added) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, strftime('%s','now'))",
                    params![path, folder, name, size as i64, mtime_ns, media, want],
                )?;
                Ok(supported)
            }
            Some((s, t, st)) if s == size as i64 && t == mtime_ns && (st == want || (supported && st != State::Unsupported as i64)) => {
                Ok(st == State::Pending as i64)
            }
            Some(_) => {
                self.conn.execute(
                    "UPDATE photos SET size = ?2, mtime_ns = ?3, media = ?4, state = ?5, hash = NULL, error = NULL, render = NULL, edits = NULL, side = NULL, thumb = NULL, labels = NULL,
                     width = NULL, height = NULL, orientation = NULL, taken = NULL, make = NULL, model = NULL, lat = NULL, lon = NULL, alt = NULL,
                     duration = NULL, created = NULL, video_read = 0, th = NULL
                     WHERE path = ?1",
                    params![path, size as i64, mtime_ns, media, want],
                )?;
                Ok(supported)
            }
        }
    }

    /// A video's header was read: kept only if the file is still the one read (size and time).
    pub fn video_read(&self, path: &str, size: u64, mtime_ns: i64, info: &VideoInfo) -> rusqlite::Result<bool> {
        let n = self.conn.execute(
            "UPDATE photos SET duration = ?4, created = ?5, video_read = 1 WHERE path = ?1 AND size = ?2 AND mtime_ns = ?3",
            params![path, size as i64, mtime_ns, info.duration, info.created],
        )?;
        Ok(n > 0)
    }

    /// The picture at `path` was read: kept only if the file is still the one read.
    // One row's worth of columns.
    #[allow(clippy::too_many_arguments)]
    /// `meta` is the file's own (what it says in itself); the index keeps that in `own` and,
    /// in the columns everything else reads, the sidecar's date, place and camera first.
    pub fn done(&self, path: &str, size: u64, mtime_ns: i64, hash: &str, own: &Meta, render: &str, side: &Side) -> rusqlite::Result<bool> {
        let meta = &side.over.apply(own);
        let own_json = serde_json::to_string(own).ok();
        let n = self.conn.execute(
            "UPDATE photos SET state = 1, hash = ?4, error = NULL, render = ?5, width = ?6, height = ?7, orientation = ?8, taken = ?9,
             make = ?10, model = ?11, lat = ?12, lon = ?13, alt = ?14, edits = ?15, side = ?16, thumb = ?17, labels = ?18, own = ?19, indexed_at = strftime('%s','now'),
             th = CASE WHEN thumb IS ?17 THEN th ELSE (SELECT o.th FROM photos o WHERE o.thumb = ?17 AND o.th IS NOT NULL LIMIT 1) END
             WHERE path = ?1 AND size = ?2 AND mtime_ns = ?3",
            params![
                path,
                size as i64,
                mtime_ns,
                hash,
                render,
                meta.width,
                meta.height,
                meta.orientation,
                meta.taken,
                meta.make,
                meta.model,
                meta.lat,
                meta.lon,
                meta.alt,
                side.edits,
                side.stat,
                super::sidecar::thumb_key(hash, side.edits.as_deref()),
                side.labels,
                own_json
            ],
        )?;
        Ok(n > 0)
    }

    pub fn failed(&self, path: &str, size: u64, mtime_ns: i64, hash: Option<&str>, why: &str, render: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE photos SET state = 2, hash = ?4, error = ?5, render = ?6, thumb = NULL, th = NULL, indexed_at = strftime('%s','now') WHERE path = ?1 AND size = ?2 AND mtime_ns = ?3",
            params![path, size as i64, mtime_ns, hash, why, render],
        )?;
        Ok(())
    }

    /// The EXIF of another file with the same content, already read (a copy, or a file moved
    /// in a way that looked like a new one).
    pub fn meta_of_hash(&self, hash: &str) -> rusqlite::Result<Option<Meta>> {
        self.conn
            .query_row(&meta_of_hash_sql(), params![hash], |r| {
                let own: Option<String> = r.get(27)?;
                let effective = row(r)?.meta;
                // The file's own values, not another copy's sidecar (rows read before card 260
                // have none kept: no sidecar was applied to them then).
                Ok(own.and_then(|j| serde_json::from_str::<Meta>(&j).ok()).unwrap_or(effective))
            })
            .optional()
    }

    /// New edits were saved for the picture at `path`: its thumbnails' key changes with them.
    /// Returns the new key, None when the picture hasn't been read yet (it will be, with them).
    pub fn edits_saved(&self, path: &str, side: &Side) -> rusqlite::Result<Option<String>> {
        let Some(r) = self.get(path)? else { return Ok(None) };
        let Some(hash) = r.hash.filter(|_| r.state == State::Ready) else { return Ok(None) };
        let key = super::sidecar::thumb_key(&hash, side.edits.as_deref());
        self.conn.execute(
            "UPDATE photos SET edits = ?2, side = ?3, thumb = ?4, labels = ?5,
             th = CASE WHEN thumb IS ?4 THEN th ELSE (SELECT o.th FROM photos o WHERE o.thumb = ?4 AND o.th IS NOT NULL LIMIT 1) END
             WHERE path = ?1",
            params![path, side.edits, side.stat, key, side.labels],
        )?;
        self.sidecar_meta(path, &side.over)?;
        Ok(Some(key))
    }

    /// The sidecar of the picture at `path` now says `over`: its date, place and camera are the
    /// sidecar's first, then the file's own (kept when it was read).
    pub fn sidecar_meta(&self, path: &str, over: &super::sidecar_meta::Over) -> rusqlite::Result<()> {
        let own: Option<String> = self.conn.query_row("SELECT own FROM photos WHERE path = ?1", params![path], |r| r.get(0)).optional()?.flatten();
        let own = match own.and_then(|j| serde_json::from_str::<Meta>(&j).ok()) {
            Some(m) => m,
            // Read before card 260: what the columns hold is the file's own.
            None => match self.get(path)? {
                Some(_) if over.is_empty() => return Ok(()),
                Some(r) => {
                    let m = r.meta;
                    self.conn.execute("UPDATE photos SET own = ?2 WHERE path = ?1", params![path, serde_json::to_string(&m).ok()])?;
                    m
                }
                None => return Ok(()),
            },
        };
        let m = over.apply(&own);
        self.conn.execute(
            "UPDATE photos SET taken = ?2, make = ?3, model = ?4, lat = ?5, lon = ?6, alt = ?7 WHERE path = ?1",
            params![path, m.taken, m.make, m.model, m.lat, m.lon, m.alt],
        )?;
        Ok(())
    }

    pub fn remove(&self, path: &str) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM photos WHERE path = ?1", params![path])?;
        Ok(())
    }

    /// A file moved or renamed: its row (id, hash, EXIF) goes with it.
    pub fn moved(&self, from: &str, to: &str) -> rusqlite::Result<()> {
        let (folder, name) = split(to);
        // Already followed (the Drive told Photos before the scanner saw it, card 275): the row
        // at `to` is the picture, never dropped for a stale move.
        let known: bool = self.conn.query_row("SELECT EXISTS(SELECT 1 FROM photos WHERE path = ?1)", params![from], |r| r.get(0))?;
        if !known {
            return Ok(());
        }
        self.conn.execute("DELETE FROM photos WHERE path = ?1", params![to])?;
        self.conn.execute("UPDATE photos SET path = ?2, folder = ?3, name = ?4 WHERE path = ?1", params![from, to, folder, name])?;
        Ok(())
    }

    /// A folder the Drive moved or renamed (card 275): every row inside it follows, faces and
    /// names with them. Rows already at the new place (a stale copy) give way.
    pub fn moved_folder(&self, from: &str, to: &str) -> rusqlite::Result<()> {
        let (fp, tp) = (format!("{from}/"), format!("{to}/"));
        let (fnn, tn) = (fp.chars().count() as i64, tp.chars().count() as i64);
        // Already followed (a transfer redone after a crash): nothing left at `from`, so the rows
        // now at `to` are the pictures, never dropped.
        let known: bool =
            self.conn.query_row("SELECT EXISTS(SELECT 1 FROM photos WHERE substr(path, 1, ?2) = ?1)", params![fp, fnn], |r| r.get(0))?;
        if !known {
            return Ok(());
        }
        self.conn.execute("DELETE FROM photos WHERE substr(path, 1, ?2) = ?1", params![tp, tn])?;
        self.conn.execute(
            "UPDATE photos SET path = ?3 || substr(path, ?2 + 1),
                folder = CASE WHEN folder = ?4 THEN ?5 ELSE ?3 || substr(folder, ?2 + 1) END
             WHERE substr(path, 1, ?2) = ?1",
            params![fp, fnn, tp, from, to],
        )?;
        Ok(())
    }

    /// Up to `limit` videos whose length and date haven't been read yet (the background fill).
    pub fn unread_videos(&self, limit: usize) -> rusqlite::Result<Vec<Row>> {
        let mut s = self
            .conn
            .prepare_cached(&format!("SELECT {COLUMNS} FROM photos WHERE media LIKE 'video/%' AND video_read = 0 ORDER BY folder, name LIMIT ?1"))?;
        s.query_map(params![limit as i64], row)?.collect()
    }

    pub fn pending(&self) -> rusqlite::Result<Vec<String>> {
        let mut s = self.conn.prepare("SELECT path FROM photos WHERE state = 0 ORDER BY folder, name")?;
        s.query_map([], |r| r.get(0))?.collect()
    }

    /// How many pictures are in each state: [pending, ready, failed, unsupported].
    pub fn counts(&self) -> rusqlite::Result<[u64; 4]> {
        self.counts_where("1")
    }

    /// [`Self::counts`] without the shared drives' pictures (`+<id>/...` at the top, card 585).
    pub fn counts_without_drives(&self) -> rusqlite::Result<[u64; 4]> {
        self.counts_where(&format!("NOT {IN_A_DRIVE}"))
    }

    fn counts_where(&self, which: &str) -> rusqlite::Result<[u64; 4]> {
        let mut out = [0u64; 4];
        let mut s = self.conn.prepare(&format!("SELECT state, COUNT(*) FROM photos p WHERE {which} GROUP BY state"))?;
        for r in s.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
            let (st, n) = r?;
            if let Some(slot) = out.get_mut(st as usize) {
                *slot = n as u64;
            }
        }
        Ok(out)
    }

    /// Every thumbnail key in use (cache files for any other one can go).
    pub fn thumb_keys(&self) -> rusqlite::Result<HashSet<String>> {
        let mut s = self.conn.prepare("SELECT DISTINCT thumb FROM photos WHERE thumb IS NOT NULL")?;
        s.query_map([], |r| r.get(0))?.collect()
    }

    /// Runs `f` in one transaction (a folder's worth of changes at once is far quicker).
    pub fn batch<T>(&mut self, f: impl FnOnce(&Index) -> rusqlite::Result<T>) -> rusqlite::Result<T> {
        self.conn.execute_batch("BEGIN")?;
        match f(self) {
            Ok(v) => {
                self.conn.execute_batch("COMMIT")?;
                Ok(v)
            }
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The labels search uses: stored with the sidecar when a picture is read, replaced when its
    /// details are saved, forgotten when the file changes; the listing reads them back.
    #[test]
    fn labels_follow_the_sidecar() {
        let dir = crate::testapp::temp_folder("starbase-photo-index");
        std::fs::create_dir_all(&dir).unwrap();
        let ix = Index::open(&dir.join("index.sqlite")).unwrap();
        let labels = |ix: &Index| ix.get("ann/a.jpg").unwrap().unwrap().labels;
        assert!(ix.found("ann/a.jpg", 10, 1, "image/jpeg", true).unwrap());
        let side = Side { stat: Some("s1".into()), labels: Some("Holiday\nBoat trip".into()), ..Side::default() };
        assert!(ix.done("ann/a.jpg", 10, 1, "h1", &Meta::default(), "r1", &side).unwrap());
        assert_eq!(labels(&ix).as_deref(), Some("Holiday\nBoat trip"));
        let side = Side { stat: Some("s2".into()), labels: Some("Sea".into()), ..Side::default() };
        ix.edits_saved("ann/a.jpg", &side).unwrap();
        assert_eq!(labels(&ix).as_deref(), Some("Sea"));
        assert!(ix.found("ann/a.jpg", 11, 2, "image/jpeg", true).unwrap());
        assert_eq!(labels(&ix), None, "a changed file is read again");
        drop(ix);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A server folder (under the account's extra-folders directory) lists its nested folders
    /// with "Include subfolders" exactly like a home folder: Holiday 4 + Beach 3 = 7.
    #[test]
    fn server_folders_include_their_subfolders() {
        let dir = crate::testapp::temp_folder("starbase-photo-index");
        std::fs::create_dir_all(&dir).unwrap();
        let ix = Index::open(&dir.join("index.sqlite")).unwrap();
        let media = format!("ann/{}/Media", crate::mounts::DIRECTORY);
        for i in 0..4 {
            ix.found(&format!("{media}/Holiday/h{i}.jpg"), 10, 1, "image/jpeg", true).unwrap();
        }
        for i in 0..3 {
            ix.found(&format!("{media}/Holiday/Beach/b{i}.jpg"), 10, 1, "image/jpeg", true).unwrap();
        }
        ix.found(&format!("{media}/Holiday0/x.jpg"), 10, 1, "image/jpeg", true).unwrap();
        ix.found(&format!("{media}/Family/f.jpg"), 10, 1, "image/jpeg", true).unwrap();
        assert_eq!(ix.in_folder(&format!("{media}/Holiday"), false).unwrap().len(), 4);
        assert_eq!(ix.in_folder(&format!("{media}/Holiday"), true).unwrap().len(), 7);
        assert_eq!(ix.in_folder(&media, true).unwrap().len(), 9);
        drop(ix);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rows_follow_the_files() {
        let dir = crate::testapp::temp_folder("starbase-photo-index");
        std::fs::create_dir_all(&dir).unwrap();
        let ix = Index::open(&dir.join("index.sqlite")).unwrap();
        assert!(ix.found("ann/Trip/a.jpg", 10, 1, "image/jpeg", true).unwrap(), "new: waits");
        assert!(!ix.found("ann/Trip/raw.cr2", 10, 1, "image/x-canon-cr2", false).unwrap(), "unsupported: doesn't wait");
        assert!(ix.found("ann/Trip/a.jpg", 10, 1, "image/jpeg", true).unwrap(), "still waiting");
        let meta = Meta { width: 4, height: 3, orientation: 6, taken: Some("2026-01-02T03:04:05".into()), ..Meta::default() };
        assert!(!ix.done("ann/Trip/a.jpg", 11, 1, "h1", &meta, "r1", &Side::default()).unwrap(), "a changed file's result is dropped");
        assert!(ix.done("ann/Trip/a.jpg", 10, 1, "h1", &meta, "r1", &Side::default()).unwrap());
        assert!(!ix.found("ann/Trip/a.jpg", 10, 1, "image/jpeg", true).unwrap(), "unchanged: nothing to do");
        let id = ix.get("ann/Trip/a.jpg").unwrap().unwrap().id;
        ix.moved("ann/Trip/a.jpg", "ann/Trip/Best/a.jpg").unwrap();
        let r = ix.get("ann/Trip/Best/a.jpg").unwrap().unwrap();
        assert_eq!((r.id, r.folder.as_str(), r.state, r.meta.clone()), (id, "ann/Trip/Best", State::Ready, meta), "moved with its id");
        assert_eq!(ix.in_folder("ann/Trip", false).unwrap().len(), 1);
        assert_eq!(ix.in_folder("ann/Trip", true).unwrap().len(), 2);
        assert_eq!(ix.in_folder("ann/Tri", true).unwrap().len(), 0, "a prefix of a name isn't a folder");
        assert_eq!(ix.counts().unwrap(), [0, 1, 0, 1]);
        assert!(ix.found("ann/Trip/Best/a.jpg", 12, 2, "image/jpeg", true).unwrap(), "changed: waits again");
        assert_eq!(ix.get("ann/Trip/Best/a.jpg").unwrap().unwrap().hash, None);
        assert_eq!(ix.renderer_changed("r2").unwrap(), 0);
        drop(ix);
        let ix = Index::open(&dir.join("index.sqlite")).unwrap();
        assert_eq!(ix.pending().unwrap(), vec!["ann/Trip/Best/a.jpg".to_string()], "kept across restarts");
        ix.enable("ann/Trip", "ann").unwrap();
        ix.enable("ann/Trip", "boss").unwrap();
        ix.enable("ann/Other", "ann").unwrap();
        assert_eq!(ix.enabled().unwrap(), ["ann/Other", "ann/Trip"]);
        assert!(ix.done("ann/Trip/Best/a.jpg", 12, 2, "h2", &Meta::default(), "r1", &Side::default()).unwrap());
        assert!(ix.thumb_used("h2").unwrap());
        assert_eq!(ix.disable("ann/Trip").unwrap(), ["h2"]);
        assert_eq!(ix.enabled().unwrap(), ["ann/Other"], "off, with what was in it");
        assert!(!ix.thumb_used("h2").unwrap());
        assert_eq!(ix.in_folder("ann", true).unwrap().len(), 0);
        drop(ix);
        // A damaged index is moved aside and started again.
        std::fs::write(dir.join("index.sqlite"), b"this is not a database, just some bytes that are long enough to look like a header..........")
            .unwrap();
        let (ix, opened) = Index::open_or_rebuild(&dir.join("index.sqlite"), &[]).unwrap();
        assert!(opened.aside.is_some_and(|a| a.is_file()), "the broken file is kept aside");
        assert_eq!(ix.enabled().unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn shot_columns(ix: &Index) -> Vec<String> {
        ix.conn
            .prepare("SELECT name FROM pragma_table_info('lookalike_shot') ORDER BY cid")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|c| c.unwrap())
            .collect()
    }

    /// Card 319: a schema 15 index (card 320's `lookalike_shot`, no marks yet) steps up to 16
    /// with every marks column, and opening it again (a restart) is no error; a fresh index ends
    /// with the same columns, and a table that already has them (stepped down by hand) is kept.
    #[test]
    fn schema_16_upgrade_is_repeatable_and_matches_a_fresh_index() {
        let dir = crate::testapp::temp_folder("starbase-photo-index");
        std::fs::create_dir_all(&dir).unwrap();
        let fresh = Index::open(&dir.join("fresh.sqlite")).unwrap();
        let want = shot_columns(&fresh);
        for (col, _) in super::super::lookalike::SCHEMA_V16_COLUMNS {
            assert!(want.iter().any(|c| c == col), "fresh index has {col}");
        }
        let path = dir.join("index.sqlite");
        {
            let ix = Index::open(&path).unwrap();
            ix.conn.execute_batch("DROP TABLE lookalike_shot;").unwrap();
            ix.conn.execute_batch(super::super::lookalike::SCHEMA_V15).unwrap();
            let v: i32 = ix.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
            assert_eq!(v, 15, "set up as a schema 15 index");
            assert_eq!(shot_columns(&ix), ["thumb", "subsec", "scan"]);
        }
        for _ in 0..2 {
            let ix = Index::open(&path).unwrap();
            let v: i32 = ix.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
            assert_eq!(v, SCHEMA);
            assert_eq!(shot_columns(&ix), want, "upgrade gives a fresh index's columns");
        }
        // Stepped down by hand with the columns kept: the step runs again without an error.
        Index::open(&path).unwrap().conn.execute_batch("PRAGMA user_version = 15;").unwrap();
        let ix = Index::open(&path).unwrap();
        let v: i32 = ix.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, SCHEMA);
        assert_eq!(shot_columns(&ix), want);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Upgrading an index from before videos' details were kept (schema 12) keeps its rows, adds
    /// the columns as "not read yet", and the details then survive a reopen (a restart).
    #[test]
    fn video_details_upgrade_and_survive_a_restart() {
        let dir = crate::testapp::temp_folder("starbase-photo-index");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("index.sqlite");
        let ix = Index::open(&path).unwrap();
        ix.found("ann/v.mp4", 10, 1, "video/mp4", false).unwrap();
        ix.conn.execute_batch("ALTER TABLE photos DROP COLUMN duration; ALTER TABLE photos DROP COLUMN created; ALTER TABLE photos DROP COLUMN video_read; PRAGMA user_version = 12;").unwrap();
        drop(ix);
        let ix = Index::open(&path).unwrap();
        let v: i32 = ix.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, SCHEMA);
        assert_eq!(ix.get("ann/v.mp4").unwrap().unwrap().video, None, "kept, not read yet");
        let info = VideoInfo { duration: Some(3.5), created: None };
        assert!(!ix.video_read("ann/v.mp4", 11, 1, &info).unwrap(), "not the file that was read");
        assert!(ix.video_read("ann/v.mp4", 10, 1, &info).unwrap());
        drop(ix);
        let ix = Index::open(&path).unwrap();
        assert_eq!(ix.get("ann/v.mp4").unwrap().unwrap().video, Some(info.clone()), "read, no date: not read again");
        ix.found("ann/v.mp4", 10, 1, "video/mp4", false).unwrap();
        assert_eq!(ix.get("ann/v.mp4").unwrap().unwrap().video, Some(info), "unchanged file keeps it");
        ix.found("ann/v.mp4", 10, 2, "video/mp4", false).unwrap();
        assert_eq!(ix.get("ann/v.mp4").unwrap().unwrap().video, None, "changed file: read again");
        drop(ix);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
