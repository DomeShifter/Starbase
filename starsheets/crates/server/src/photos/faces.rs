//! Faces and people (Photos roadmap items 7 and 8): the tables in the photo index, the grouping
//! of faces into people, and the changes people make (name, merge, remove a wrong face).
//!
//! - **Where**: in the photo index (`index.sqlite` in the cache folder), never in anyone's folder.
//!   Faces are kept by the picture's thumbnail key (its content, with its edits), so a renamed,
//!   moved or copied picture keeps them. Each face has its box (0..1 of the thumbnail), the
//!   detector's score, its size in pixels, the model that made its embedding and the embedding.
//! - **Grouping** ([`regroup`]): faces are first matched against named people (the most similar
//!   of a person's faces; a face someone removed from a person is never matched to them again):
//!   at or above the model's `auto` ("sure") similarity they join the person; at or above
//!   `suggest` ("maybe") they don't join: People asks "Same person?" ([`answer`]), and a "No"
//!   is kept as "not this person" like a removed face. After any answer the faces already in the
//!   index are only asked about, however alike ([`super::same_faces::answered`]). The rest are grouped by **average linkage** (not DBSCAN: the face trial of
//!   2026-11 found DBSCAN chains people together) and cut at the model's `group_cut` distance.
//!   Only good faces (score and size, see [`good`]) start or join a group.
//! - **Thresholds** ([`thresholds`]): the trial's (2026-11) group cuts, AuraFace 0.75 and SFace
//!   0.67. Its join line (AuraFace 0.45, SFace 0.54) blended two friends into one person
//!   (James 2026-11-27), so that line is now only "maybe" (ask), and "sure" is 0.10 above it.
//! - **Removing a face from a person** makes it a new face again: its own unnamed group (it can
//!   be named, merged or grouped with others), and never that person again (`face_not`).
//! - **Ignored and "not a face"** ([`mark`], `hidden` [`IGNORED`] / [`NOT_FACE`]): strangers and
//!   dolls leave People, suggestions, questions and grouping, but nothing is deleted: [`unmark`]
//!   puts them back (with the group they were in), [`assign`] gives them to a person, and
//!   [`keep`] carries the mark over to the same box when a picture is looked at again, so a
//!   re-scan never brings a doll back.

use std::collections::{HashMap, HashSet, VecDeque};

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;

use super::decisions_ix;
use super::face_sums::{Packed, SIDE, norm2};
use super::index::Index;

/// The faces tables (index schema version 3).
pub const SCHEMA_V3: &str = "BEGIN;
    CREATE TABLE IF NOT EXISTS faces(
        id INTEGER PRIMARY KEY,
        thumb TEXT NOT NULL,
        model TEXT NOT NULL,
        x REAL NOT NULL, y REAL NOT NULL, w REAL NOT NULL, h REAL NOT NULL,
        score REAL NOT NULL,
        px REAL NOT NULL,
        emb BLOB NOT NULL,
        -- The person it belongs to (people.id), whether that was the matcher's doing (auto = 1),
        -- the person offered, and the group of unnamed faces (the smallest face id in it).
        person INTEGER, auto INTEGER NOT NULL DEFAULT 0, suggest INTEGER, grp INTEGER,
        -- 0: normal; 2: taken out of its group by someone (never grouped again, may still be
        -- matched to a named person); 3: ignored (a stranger); 4: not a face. 3 and 4 keep `grp`
        -- (their old group, so undoing brings the group back) and are in no list but their own.
        hidden INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX IF NOT EXISTS faces_thumb ON faces(thumb);
    CREATE INDEX IF NOT EXISTS faces_person ON faces(person);
    CREATE INDEX IF NOT EXISTS faces_grp ON faces(grp);
    -- Pictures looked at by a model (with or without faces): the worker's progress, so it resumes.
    CREATE TABLE IF NOT EXISTS faces_done(thumb TEXT NOT NULL, model TEXT NOT NULL, PRIMARY KEY(thumb, model));
    CREATE TABLE IF NOT EXISTS people(id INTEGER PRIMARY KEY, name TEXT NOT NULL, created INTEGER NOT NULL);
    -- \"Not this person\": never matched again.
    CREATE TABLE IF NOT EXISTS face_not(face INTEGER NOT NULL, person INTEGER NOT NULL, PRIMARY KEY(face, person));
    CREATE TABLE IF NOT EXISTS settings(k TEXT PRIMARY KEY, v TEXT NOT NULL);
    PRAGMA user_version = 3;
    COMMIT;";

/// Names are per account (index schema version 4): `people.name` is no longer used. Everyone
/// names the people in their own pictures; a person in a picture two accounts can see has a
/// name for each of them (or none), never one shared name.
pub const SCHEMA_V4: &str = "BEGIN;
    CREATE TABLE IF NOT EXISTS person_names(person INTEGER NOT NULL, user TEXT NOT NULL, name TEXT NOT NULL, PRIMARY KEY(person, user));
    PRAGMA user_version = 4;
    COMMIT;";

/// Which face finder looked at a picture (index schema version 6): `faces_done.detect`. Pictures
/// looked at before the column existed are version 1.
pub const SCHEMA_V6: &str = "BEGIN;
    ALTER TABLE faces_done ADD COLUMN detect INTEGER NOT NULL DEFAULT 1;
    PRAGMA user_version = 6;
    COMMIT;";

/// The picture's content hash on each face (index schema version 7): a picture whose edits
/// change (or whose sidecar was left behind when it was moved) gets a new thumbnail key, so its
/// faces are found again under that key; `hash` lets [`keep`] give them the names, people and
/// marks of the faces the old key left behind. Backfilled from the pictures still in the index.
pub const SCHEMA_V7: &str = "BEGIN;
    ALTER TABLE faces ADD COLUMN hash TEXT;
    CREATE INDEX IF NOT EXISTS faces_hash ON faces(hash);
    UPDATE faces SET hash = (SELECT p.hash FROM photos p WHERE COALESCE(p.thumb, p.hash) = faces.thumb OR p.hash = faces.thumb LIMIT 1);
    PRAGMA user_version = 7;
    COMMIT;";

/// Merge records (index schema version 10): every merge People makes (by hand, by the batch
/// merge or by a "Same person?" yes) is kept with what it changed ([`Kept`], as JSON), so the
/// account that made it can undo its latest one ([`undo`]). Records are never deleted (a later
/// "Split back out" reads them); undone ones are marked.
pub const SCHEMA_V10: &str = "BEGIN;
    CREATE TABLE IF NOT EXISTS merges(
        id INTEGER PRIMARY KEY, at INTEGER NOT NULL, user TEXT NOT NULL,
        -- The person everything went into; kept: [`Kept`] as JSON.
        person INTEGER NOT NULL, undone INTEGER NOT NULL DEFAULT 0, kept TEXT NOT NULL
    );
    CREATE INDEX IF NOT EXISTS merges_user ON merges(user, undone);
    PRAGMA user_version = 10;
    COMMIT;";

/// The face finder's version, kept per picture in `faces_done.detect`. Raise it when the finder
/// changes so that it finds faces it missed before: pictures looked at by an older one are
/// looked at once more ([`recheck_todo`]), and only new faces are added ([`add_new`]).
/// - 1: duplicate boxes merged above 0.3 overlap (lost a face right next to another).
/// - 2: merged above 0.5 (PR #179, 2026-11-27).
pub const DETECT_VERSION: i64 = 2;

/// Similarities and distances (cosine) for one embedding model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thresholds {
    /// Average-linkage cut: faces closer than this (1 − similarity) form a group.
    pub group_cut: f32,
    /// "Maybe": at or above this similarity (and below `auto`) People asks "Same person?".
    pub suggest: f32,
    /// "Sure": put the face with the person without asking at or above this similarity.
    pub auto: f32,
}

/// SQL: the face of `faces` is with the person somebody confirmed it as (card 255, "Yes, this is
/// Sam"): never "to check" again, and the grouping leaves it where it is (card 666). A row without
/// a person (from before card 666, or back from the decisions file) doesn't say whom it was about:
/// it counts on a face given by hand, never on a guess, which may be another one by now.
pub(super) const CONFIRMED_NOW: &str = "EXISTS (SELECT 1 FROM face_confirmed ok WHERE ok.face = faces.id AND faces.person IS NOT NULL
    AND faces.hidden IN (0, 2) AND (ok.person = faces.person OR ok.person IS NULL AND faces.auto = 0))";

/// The confirmed faces' own table, made when first used (no schema step). `person` came with card
/// 666: an older version of the program ignores it. A row from before whose face was with nobody
/// by then was about a person it left since, so it must not count for the next one: person 0.
pub(super) fn confirmed_table(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS face_confirmed(face INTEGER PRIMARY KEY, person INTEGER)")?;
    let has: bool =
        c.prepare_cached("SELECT COUNT(*) FROM pragma_table_info('face_confirmed') WHERE name = 'person'")?.query_row([], |r| r.get(0))?;
    if !has {
        c.execute_batch(
            "SAVEPOINT confirmed_person;
             ALTER TABLE face_confirmed ADD COLUMN person INTEGER;
             UPDATE face_confirmed SET person = 0 WHERE face NOT IN (SELECT id FROM faces WHERE person IS NOT NULL AND hidden IN (0, 2));
             RELEASE confirmed_person;",
        )?;
    }
    Ok(())
}

/// Confirms those of faces `ids` that are with person `p` now; how many were not confirmed yet.
pub fn confirm(ix: &Index, p: i64, ids: &[i64]) -> rusqlite::Result<usize> {
    let c = conn(ix);
    confirmed_table(c)?;
    atomic(ix, "confirm", || {
        let mut n = 0;
        for id in ids {
            n += c.execute(
                "INSERT INTO face_confirmed(face, person) SELECT id, person FROM faces WHERE id = ?1 AND person = ?2 AND hidden IN (0, 2)
                 ON CONFLICT(face) DO UPDATE SET person = excluded.person WHERE face_confirmed.person IS NOT excluded.person",
                params![id, p],
            )?;
        }
        decisions_ix::note_faces(c, ids, "")?; // s3-confirm
        Ok(n)
    })
}

/// Which of `ids` are confirmed as the person they are with.
pub fn confirmed(ix: &Index, ids: &HashSet<i64>) -> rusqlite::Result<HashSet<i64>> {
    let c = conn(ix);
    confirmed_table(c)?;
    let mut st = c.prepare(&format!("SELECT id FROM faces WHERE id IN (SELECT face FROM face_confirmed) AND {CONFIRMED_NOW}"))?;
    let all = st.query_map([], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(all.into_iter().filter(|f| ids.contains(f)).collect())
}

/// A face that leaves its person is confirmed as nobody.
fn unconfirm(c: &Connection, face: i64) -> rusqlite::Result<()> {
    c.prepare_cached("DELETE FROM face_confirmed WHERE face = ?1")?.execute([face]).map(|_| ())
}

/// The thresholds of a model. The group cuts are the face trial's (2026-11, RESULTS.md). Its
/// join line (AuraFace 0.45, SFace 0.54) still joined look-alike friends on real pictures
/// (2026-11-27), so it became the "maybe" line (ask first), and "sure" is 0.10 above it: in the
/// trial nearly all same-person matches of good faces scored well above that, so sure matches
/// still join on their own while the borderline band is asked about. The trial's old offer
/// line (0.35 / 0.43) is dropped: too many wrong questions.
pub fn thresholds(model: &str) -> Thresholds {
    match model.split_once(':').map_or(model, |(engine, _)| engine) {
        "sface" => Thresholds { group_cut: 0.67, suggest: 0.54, auto: 0.64 },
        _ => Thresholds { group_cut: 0.75, suggest: 0.45, auto: 0.55 },
    }
}

/// `faces.hidden`: ignored by someone (a stranger): out of People until they undo it.
pub const IGNORED: i64 = 3;
/// `faces.hidden`: "not a face" (a doll, a poster): out of People until someone says it is one.
pub const NOT_FACE: i64 = 4;
/// SQL: a face People shows and groups (not ignored, not "not a face").
pub(super) const SHOWN: &str = "hidden IN (0, 2)";

/// How much two boxes (x, y, w, h) overlap: intersection over union, 0..1.
pub fn overlap(a: [f32; 4], b: [f32; 4]) -> f32 {
    let iw = ((a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0])).max(0.0);
    let ih = ((a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1])).max(0.0);
    let i = iw * ih;
    let u = a[2] * a[3] + b[2] * b[3] - i;
    if u <= 0.0 { 0.0 } else { i / u }
}

/// Boxes at least this alike ([`overlap`]) are the same face when a picture is looked at again.
pub const SAME_BOX: f32 = 0.5;

/// The most faces clustered at once (average linkage needs n² memory: 3,000 faces is 36 MB).
/// With more, [`group_labels`] clusters the newest first and the older ones in turns of this
/// many, after each older face had the chance to join a group already made (card 330: only the
/// newest 3,000 were ever grouped).
pub const MAX_GROUP: usize = 3000;
/// The most faces of one person compared with a new face.
const PROTOTYPES: usize = 64;

/// A face good enough to start or join a group: a confident detection, not tiny. Weaker faces
/// can still be matched to a named person.
pub fn good(score: f32, px: f32) -> bool {
    score >= 0.8 && px >= 28.0
}

/// Cosine similarity.
pub fn similarity(a: &[f32], b: &[f32]) -> f32 {
    let (mut d, mut na, mut nb) = (0.0f32, 0.0f32, 0.0f32);
    for (x, y) in a.iter().zip(b) {
        d += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 { 0.0 } else { d / (na.sqrt() * nb.sqrt()) }
}

/// Average-linkage (UPGMA) grouping of `embs`, cut at distance `cut` (1 − cosine similarity):
/// a group label for each item (labels are 0.. in no particular order). Uses the
/// nearest-neighbour chain, O(n²) time and memory.
#[cfg(test)]
pub fn average_linkage(embs: &[Vec<f32>], cut: f32) -> Vec<usize> {
    average_linkage_apart(embs, &vec![None; embs.len()], cut)
}

/// [`average_linkage`] where two items with the same `pics` entry (faces from one picture) are
/// never in one group: one person is never twice in the same picture (card 182 step 7b: with
/// every NASA face labelled, the 0.75 cut put Armstrong with the man beside him in his photo).
/// Their distance is infinite, so every average over a group holding both is too.
pub fn average_linkage_apart(embs: &[Vec<f32>], pics: &[Option<&str>], cut: f32) -> Vec<usize> {
    let n = embs.len();
    if n == 0 {
        return Vec::new();
    }
    let mut d = vec![0f32; n * n];
    let mut put = |i: usize, j: usize, sim: f32| {
        let same_pic = matches!((pics.get(i), pics.get(j)), (Some(Some(a)), Some(Some(b))) if a == b);
        let v = if same_pic { f32::INFINITY } else { 1.0 - sim };
        d[i * n + j] = v;
        d[j * n + i] = v;
    };
    match Packed::new(embs) {
        Some(packed) => {
            for (i, e) in embs.iter().enumerate() {
                packed.similarities(e, packed.norm(i), i + 1).for_each(|(j, sim)| put(i, j, sim));
            }
        }
        None => {
            for i in 0..n {
                (i + 1..n).for_each(|j| put(i, j, similarity(&embs[i], &embs[j])));
            }
        }
    }
    let mut size = vec![1usize; n];
    let mut active = vec![true; n];
    let mut left = n;
    let mut chain: Vec<usize> = Vec::new();
    let mut merges: Vec<(usize, usize, f32)> = Vec::with_capacity(n - 1);
    while left > 1 {
        if chain.is_empty() {
            chain.push(active.iter().position(|a| *a).unwrap_or(0));
        }
        let (a, b) = loop {
            let a = chain[chain.len() - 1];
            let prev = if chain.len() >= 2 { Some(chain[chain.len() - 2]) } else { None };
            // Ties go to the previous link, so the chain always ends.
            let mut best = prev.map(|p| (p, d[a * n + p]));
            for k in 0..n {
                if k != a && active[k] && best.is_none_or(|(_, bd)| d[a * n + k] < bd) {
                    best = Some((k, d[a * n + k]));
                }
            }
            let (b, _) = best.unwrap_or((a, 0.0));
            if Some(b) == prev {
                chain.truncate(chain.len() - 2);
                break (a, b);
            }
            chain.push(b);
        };
        merges.push((a, b, d[a * n + b]));
        let (sa, sb) = (size[a] as f32, size[b] as f32);
        for k in 0..n {
            if active[k] && k != a && k != b {
                let v = (sa * d[a * n + k] + sb * d[b * n + k]) / (sa + sb);
                d[a * n + k] = v;
                d[k * n + a] = v;
            }
        }
        size[a] += size[b];
        active[b] = false;
        left -= 1;
    }
    // Average linkage is monotone: the merges at or under the cut are exactly the flat groups.
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    for (a, b, dist) in merges {
        if dist <= cut {
            let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
            parent[rb] = ra;
        }
    }
    let mut label: HashMap<usize, usize> = HashMap::new();
    (0..n)
        .map(|i| {
            let r = find(&mut parent, i);
            let next = label.len();
            *label.entry(r).or_insert(next)
        })
        .collect()
}

/// Every named person's prototypes ready to be compared [`SIDE`] at a time, made once for a whole
/// plan (card 341, C0-27: `best_person` recomputed each prototype's length for every face).
pub struct PersonNorms(HashMap<i64, Packed>);

impl PersonNorms {
    pub fn new(people: &HashMap<i64, Vec<Vec<f32>>>) -> Self {
        PersonNorms(people.iter().filter_map(|(p, protos)| Some((*p, Packed::new(protos)?))).collect())
    }

    /// How like person `p` a face is: the best of `protos`, theirs. `na` is `norm2(emb)`.
    fn like(&self, emb: &[f32], na: f32, p: i64, protos: &[Vec<f32>]) -> f32 {
        match self.0.get(&p).filter(|k| k.count() == protos.len() && k.fits(emb)) {
            Some(packed) => packed.similarities(emb, na, 0).map(|(_, sim)| sim).fold(f32::MIN, f32::max),
            None => protos.iter().map(|q| similarity(emb, q)).fold(f32::MIN, f32::max),
        }
    }
}

/// What a face matches among named people: `(person, similarity)` of the best one, leaving out
/// the people it was taken away from. `norms` must come from the same `people`.
pub fn best_person(emb: &[f32], people: &HashMap<i64, Vec<Vec<f32>>>, norms: &PersonNorms, not: &HashSet<i64>) -> Option<(i64, f32)> {
    let na = norm2(emb);
    let mut best: Option<(i64, f32)> = None;
    for (p, protos) in people {
        if not.contains(p) {
            continue;
        }
        let s = norms.like(emb, na, *p, protos);
        if best.is_none_or(|(_, bs)| s > bs) {
            best = Some((*p, s));
        }
    }
    best
}

pub fn emb_to_blob(e: &[f32]) -> Vec<u8> {
    e.iter().flat_map(|f| f.to_le_bytes()).collect()
}

pub fn blob_to_emb(b: &[u8]) -> Vec<f32> {
    b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()
}

/// A face found by the worker, in thumbnail coordinates 0..1.
#[derive(Clone, Debug)]
pub struct Found {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub score: f32,
    pub px: f32,
    pub emb: Vec<f32>,
}

/// One face as the People view needs it.
#[derive(Clone, Debug)]
pub struct Face {
    pub id: i64,
    pub thumb: String,
    pub bx: [f32; 4],
    pub person: Option<i64>,
    pub grp: Option<i64>,
    pub suggest: Option<i64>,
    /// `faces.hidden` (0 or 2 shown, [`IGNORED`], [`NOT_FACE`]).
    pub state: i64,
    /// How large it is in its picture (pixels).
    pub px: f32,
}

fn conn(ix: &Index) -> &Connection {
    ix.conn()
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// A setting kept in the index.
pub fn setting(ix: &Index, k: &str) -> Option<String> {
    conn(ix).query_row("SELECT v FROM settings WHERE k = ?1", [k], |r| r.get(0)).optional().ok().flatten()
}

pub fn set_setting(ix: &Index, k: &str, v: &str) -> rusqlite::Result<()> {
    conn(ix).execute("INSERT INTO settings(k, v) VALUES(?1, ?2) ON CONFLICT(k) DO UPDATE SET v = excluded.v", params![k, v])?;
    Ok(())
}

/// The next thumbnails the worker should look at for `model`: ready pictures not done yet.
pub fn todo(ix: &Index, model: &str, n: usize) -> rusqlite::Result<Vec<String>> {
    let mut st = conn(ix).prepare(
        "SELECT DISTINCT COALESCE(p.thumb, p.hash) AS t FROM photos p
         WHERE p.state = 1 AND COALESCE(p.thumb, p.hash) IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM faces_done d WHERE d.thumb = COALESCE(p.thumb, p.hash) AND d.model = ?1)
         ORDER BY p.taken DESC LIMIT ?2",
    )?;
    st.query_map(params![model, n as i64], |r| r.get(0))?.collect()
}

/// How many thumbnails [`todo_next`] asks for at once.
const AHEAD: usize = 256;

/// The next `n` thumbnails of [`todo`], none of `skip`, in the same order. [`todo`] goes through
/// every ready picture, so it is asked for [`AHEAD`] at once and `ahead` keeps the rest for the
/// next calls (card 552). Each one is looked up again before it is given: what was deleted, looked
/// at or put in `skip` since then is not. Empty only when [`todo`] itself, asked now, has none.
pub fn todo_next(ix: &Index, model: &str, n: usize, skip: &HashSet<String>, ahead: &mut VecDeque<String>) -> rusqlite::Result<Vec<String>> {
    let mut due = conn(ix).prepare_cached(
        "SELECT EXISTS(SELECT 1 FROM photos WHERE COALESCE(thumb, hash) = ?1 AND +state = 1)
            AND NOT EXISTS(SELECT 1 FROM faces_done WHERE thumb = ?1 AND model = ?2)",
    )?;
    let mut out = Vec::new();
    for asked in [false, true] {
        if asked {
            // As many more as may be left out, so those never hide what comes after them.
            ahead.extend(todo(ix, model, AHEAD + skip.len())?);
        }
        while out.len() < n
            && let Some(t) = ahead.pop_front()
        {
            if !skip.contains(&t) && due.query_row(params![t, model], |r| r.get(0))? {
                out.push(t);
            }
        }
        if !out.is_empty() {
            break;
        }
    }
    Ok(out)
}

/// Thumbnails of ready pictures that lie only in shared drives (card 585: nobody's faces are
/// learned from those). A picture with a copy anywhere else is not one of them. Only for a server
/// with spaces: elsewhere a folder named `+...` is an ordinary one.
pub fn only_in_drives(ix: &Index) -> rusqlite::Result<HashSet<String>> {
    let (p, o) = (super::index::IN_A_DRIVE, super::index::IN_A_DRIVE.replace("p.", "o."));
    let mut st = conn(ix).prepare(&format!(
        "SELECT DISTINCT COALESCE(p.thumb, p.hash) FROM photos p
         WHERE {p} AND p.state = 1 AND COALESCE(p.thumb, p.hash) IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM photos o WHERE COALESCE(o.thumb, o.hash) = COALESCE(p.thumb, p.hash) AND o.state = 1 AND NOT {o})"
    ))?;
    st.query_map([], |r| r.get(0))?.collect()
}

/// Candidate thumbnails for the active libraries, with unfinished detection ahead of rechecks;
/// none of `skip` ([`only_in_drives`]).
pub fn scoped_jobs(
    ix: &Index,
    active: &HashMap<String, HashSet<String>>,
    skip: &HashSet<String>,
    limit: usize,
) -> rusqlite::Result<(bool, Vec<(String, String)>)> {
    let mut state = conn(ix).prepare_cached("SELECT detect FROM faces_done WHERE thumb = ?1 AND model = ?2")?;
    let mut fresh = Vec::new();
    let mut older = Vec::new();
    for (model, thumbs) in active {
        for thumb in thumbs.difference(skip) {
            match state.query_row(params![thumb, model], |r| r.get::<_, i64>(0)).optional()? {
                None => {
                    fresh.push((thumb.clone(), model.clone()));
                    if fresh.len() == limit {
                        return Ok((false, fresh));
                    }
                }
                Some(detect) if detect < DETECT_VERSION && older.len() < limit => older.push((thumb.clone(), model.clone())),
                _ => {}
            }
        }
    }
    Ok(if fresh.is_empty() { (true, older) } else { (false, fresh) })
}

/// The next `n` of [`scoped_jobs`], which looks up every picture of `active` when few are new: new
/// ones are asked for [`AHEAD`] at once, `ahead` keeps the rest (card 552). One is only given while
/// `active`, as it is now, has it for that model, and it was not looked at since.
pub fn scoped_next(
    ix: &Index,
    active: &HashMap<String, HashSet<String>>,
    skip: &HashSet<String>,
    n: usize,
    ahead: &mut VecDeque<(String, String)>,
) -> rusqlite::Result<(bool, Vec<(String, String)>)> {
    let mut done = conn(ix).prepare_cached("SELECT EXISTS(SELECT 1 FROM faces_done WHERE thumb = ?1 AND model = ?2)")?;
    let mut out = Vec::new();
    for asked in [false, true] {
        if asked {
            let (recheck, mut jobs) = scoped_jobs(ix, active, skip, AHEAD)?;
            if recheck {
                jobs.truncate(n);
                return Ok((true, jobs));
            }
            ahead.extend(jobs);
        }
        while out.len() < n
            && let Some((t, model)) = ahead.pop_front()
        {
            let mine = !skip.contains(&t) && active.get(&model).is_some_and(|thumbs| thumbs.contains(&t));
            if mine && !done.query_row(params![t, model], |r| r.get::<_, bool>(0))? {
                out.push((t, model));
            }
        }
        if !out.is_empty() {
            break;
        }
    }
    Ok((false, out))
}

/// Every ready picture: (thumbnail key, path).
pub fn thumb_paths(ix: &Index) -> rusqlite::Result<Vec<(String, String)>> {
    let mut st = conn(ix).prepare("SELECT COALESCE(thumb, hash), path FROM photos WHERE state = 1 AND COALESCE(thumb, hash) IS NOT NULL")?;
    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
}

/// (looked at, all ready pictures, faces) for `model`.
pub fn progress(ix: &Index, model: &str) -> (u64, u64, u64) {
    let c = conn(ix);
    let q = |sql: &str| -> u64 { c.query_row(sql, [model], |r| r.get::<_, i64>(0)).unwrap_or(0) as u64 };
    let done = q("SELECT COUNT(*) FROM faces_done WHERE model = ?1");
    let all = c.query_row("SELECT COUNT(DISTINCT COALESCE(thumb, hash)) FROM photos WHERE state = 1", [], |r| r.get::<_, i64>(0)).unwrap_or(0) as u64;
    let faces = q("SELECT COUNT(*) FROM faces WHERE model = ?1");
    (done.min(all), all, faces)
}

/// Detection and recheck counts for the thumbnails currently visible in a library.
pub fn progress_in(ix: &Index, model: &str, thumbs: &HashSet<String>) -> rusqlite::Result<(u64, u64, u64, u64)> {
    let c = conn(ix);
    let mut scans = c.prepare("SELECT thumb, detect FROM faces_done WHERE model = ?1")?;
    let mut done = 0;
    let mut rechecked = 0;
    for row in scans.query_map([model], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (thumb, detect) = row?;
        if thumbs.contains(&thumb) {
            done += 1;
            rechecked += u64::from(detect >= DETECT_VERSION);
        }
    }
    let mut rows = c.prepare("SELECT thumb FROM faces WHERE model = ?1")?;
    let mut found = 0;
    for row in rows.query_map([model], |r| r.get::<_, String>(0))? {
        found += u64::from(thumbs.contains(&row?));
    }
    Ok((done, thumbs.len() as u64, found, rechecked))
}

/// A face the picture had when it was looked at before, at this key or at one no photo has now.
struct Left {
    id: i64,
    emb: Vec<f32>,
    person: Option<i64>,
    hidden: i64,
    /// Its stored line identity.
    fk: Option<String>,
    auto: i64,
    /// Where it was, when that was in the same picture.
    place: Option<[f32; 4]>,
    /// Somebody decided something about it, or it is a guess at somebody.
    decided: bool,
}

const LEFT: &str = "SELECT id, emb, person, hidden, fk, auto, thumb = ?3, x, y, w, h,
    person IS NOT NULL OR hidden IN (3, 4) OR id IN (SELECT face FROM face_not), thumb FROM faces WHERE model = ?2";

fn left_row(r: &rusqlite::Row) -> rusqlite::Result<Left> {
    let place = [r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?];
    Ok(Left {
        id: r.get(0)?,
        emb: blob_to_emb(&r.get::<_, Vec<u8>>(1)?),
        person: r.get(2)?,
        hidden: r.get(3)?,
        fk: r.get(4)?,
        auto: r.get(5)?,
        place: r.get::<_, bool>(6)?.then_some(place),
        decided: r.get(11)?,
    })
}

/// The picture `hash` has the key `thumb` now, and another account still has it at an earlier key (only
/// one of the two edited theirs). What was decided about its faces there stays there, and counts here
/// too: for each face of `found` the one to copy from, one with somebody first. Shared drives are nobody's
/// own, and without a sign-in there are no accounts.
fn decided_elsewhere(c: &Connection, hash: &str, model: &str, thumb: &str, found: &[Found]) -> rusqlite::Result<Vec<Option<Left>>> {
    let mut st = c.prepare_cached(&format!(
        "{LEFT} AND hash = ?1 AND thumb != ?3 AND EXISTS (SELECT 1 FROM person_names WHERE user != '')
         AND EXISTS (SELECT 1 FROM photos o JOIN photos m WHERE COALESCE(o.thumb, o.hash) = +faces.thumb AND COALESCE(m.thumb, m.hash) = ?3
           AND substr(o.path, 1, instr(o.path, '/')) != substr(m.path, 1, instr(m.path, '/')) AND substr(o.path, 1, 1) != '+' AND substr(m.path, 1, 1) != '+')"
    ))?;
    let mut at: std::collections::BTreeMap<String, Vec<Left>> = Default::default();
    for r in st.query_map(params![hash, model, thumb], |r| Ok((r.get(12)?, left_row(r)?)))? {
        let (key, l) = r?;
        at.entry(key).or_default().push(l);
    }
    let mut out: Vec<Option<Left>> = found.iter().map(|_| None).collect();
    for left in at.into_values() {
        let same = same_as(&left, found, thresholds(model).auto);
        let mut left: Vec<Option<Left>> = left.into_iter().map(Some).collect();
        for (out, i) in out.iter_mut().zip(same) {
            let new = i.and_then(|i| left[i].take()).filter(|l| l.decided);
            let rank = |l: &Option<Left>| l.as_ref().map(|l| (l.person.is_some(), l.auto == 0));
            if rank(&new) > rank(out) {
                *out = new;
            }
        }
    }
    Ok(out)
}

/// Which face of `left` each face of `found` is, each at most once. In the same picture the face
/// in the same place is the same face (when it is like it at all). The others go by likeness, the most alike pair first over
/// all pairs: a face nobody named that is there again is itself, and never takes the name of one
/// like it. So `left` must have those too, not only the decided ones.
fn same_as(left: &[Left], found: &[Found], least: f32) -> Vec<Option<usize>> {
    let mut pairs: Vec<(bool, f32, usize, usize)> = Vec::new();
    for (i, l) in left.iter().enumerate() {
        for (j, f) in found.iter().enumerate() {
            let near = l.place.map_or(0.0, |b| overlap(b, [f.x, f.y, f.w, f.h]));
            let sim = similarity(&l.emb, &f.emb);
            if sim >= least {
                let here = near >= SAME_BOX;
                pairs.push((here, if here { near } else { sim }, i, j));
            }
        }
    }
    pairs.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.total_cmp(&a.1)));
    let mut taken = vec![false; left.len()];
    let mut out = vec![None; found.len()];
    for (_, _, i, j) in pairs {
        if !taken[i] && out[j].is_none() {
            taken[i] = true;
            out[j] = Some(i);
        }
    }
    out
}

/// Keeps the faces found in thumbnail `thumb` (replacing any earlier ones of that model).
pub fn keep(ix: &Index, thumb: &str, model: &str, faces: &[Found]) -> rusqlite::Result<()> {
    let c = conn(ix);
    c.execute_batch("SAVEPOINT keep")?;
    let r = (|| {
        // Ignored and "not a face" boxes are remembered: the same box found again keeps its mark.
        let mut st = c.prepare("SELECT x, y, w, h, hidden FROM faces WHERE thumb = ?1 AND model = ?2 AND hidden IN (3, 4)")?;
        let marked: Vec<([f32; 4], i64)> = st
            .query_map(params![thumb, model], |r| Ok(([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?], r.get(4)?)))?
            .collect::<rusqlite::Result<_>>()?;
        // The picture's content (None when it is not in the index): its faces under an older key
        // (its edits changed, or its sidecar did not move with it) are the same people.
        let hash: Option<String> =
            c.query_row("SELECT hash FROM photos WHERE COALESCE(thumb, hash) = ?1 LIMIT 1", [thumb], |r| r.get(0)).optional()?.flatten();
        super::same_faces::table(c)?;
        let late = super::same_faces::seen_before(c, model, hash.as_deref().unwrap_or(thumb))?;
        confirmed_table(c)?;
        if let Some(h) = &hash {
            // A photo that gets its earlier key back (turned, and turned back) is looked at again:
            // what was decided meanwhile is with the faces of the key it leaves now.
            super::same_faces::look_again(c, model, h, thumb)?;
        }
        let mut st = c.prepare(&format!(
            "{LEFT} AND (thumb = ?3 OR hash = ?1 AND NOT EXISTS (SELECT 1 FROM photos p WHERE COALESCE(p.thumb, p.hash) = faces.thumb))"
        ))?;
        let left: Vec<Left> = st.query_map(params![hash, model, thumb], left_row)?.collect::<rusqlite::Result<_>>()?;
        let copies = match &hash {
            Some(h) => decided_elsewhere(c, h, model, thumb, faces)?,
            None => Vec::new(),
        };
        let mut copied = Vec::new();
        let same = same_as(&left, faces, thresholds(model).auto);
        for (n, (f, same)) in faces.iter().zip(&same).enumerate() {
            let inherit = same.map(|i| &left[i]);
            // What was decided about this picture itself goes first.
            let copy = copies.get(n).and_then(Option::as_ref).filter(|_| !inherit.is_some_and(|l| l.decided));
            let bx = [f.x, f.y, f.w, f.h];
            let hidden = marked
                .iter()
                .filter(|(m, _)| overlap(*m, bx) >= SAME_BOX)
                .max_by(|a, b| overlap(a.0, bx).total_cmp(&overlap(b.0, bx)))
                .map_or(0, |m| m.1);
            // A guess stays a guess: only a face given by hand is an example for new ones.
            let (person, hidden, auto) = match copy.or(inherit) {
                Some(l) if l.decided => (l.person, if hidden == 0 { l.hidden } else { hidden }, l.auto),
                // Taken out of its group (2) is an answer too.
                Some(l) => (None, if hidden == 0 { l.hidden } else { hidden }, 0),
                None => (None, hidden, 0),
            };
            c.execute(
                "INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb, hidden, person, hash, auto) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![thumb, model, f.x, f.y, f.w, f.h, f.score, f.px, emb_to_blob(&f.emb), hidden, person, hash, auto],
            )?;
            let id = c.last_insert_rowid();
            super::same_faces::came(c, id, late)?;
            if let Some(l) = copy {
                c.execute(
                    "INSERT OR REPLACE INTO face_confirmed(face, person) SELECT ?1, person FROM face_confirmed WHERE face = ?2",
                    params![id, l.id],
                )?;
                c.execute("INSERT OR IGNORE INTO face_not(face, person) SELECT ?1, person FROM face_not WHERE face = ?2", params![id, l.id])?;
                copied.push(id);
            }
            if let Some(l) = inherit {
                // Its decisions follow it: the old face's line identity now means this face.
                if let Some(old) = &l.fk {
                    let new = decisions_ix::fk(model, thumb, bx);
                    c.execute("UPDATE faces SET fk = ?1 WHERE id = ?2", params![new, id])?;
                    decisions_ix::note_alias(c, old, &new, "")?; // s3-alias
                }
                c.execute("UPDATE OR REPLACE face_confirmed SET face = ?1 WHERE face = ?2", params![id, l.id])?;
                // And "not Ann", also of a face that is with nobody.
                c.execute("UPDATE OR IGNORE face_not SET face = ?1 WHERE face = ?2", params![id, l.id])?;
                super::people_record::keep_up(c, l.id, id)?;
                c.execute("DELETE FROM faces WHERE id = ?1", [l.id])?;
            }
        }
        // The key's own open faces that aren't there now go. One somebody decided about, or a guess at
        // somebody, stays: it is the same picture, and no thumbnail or a read error is "no faces" too.
        for (i, l) in left.iter().enumerate() {
            if l.place.is_some() && !l.decided && !same.contains(&Some(i)) {
                c.execute("DELETE FROM face_confirmed WHERE face = ?1", [l.id])?; // its number is given out again
                c.execute("DELETE FROM faces WHERE id = ?1", [l.id])?;
            }
        }
        // Choices from the decisions file waiting for these faces are theirs now (card 332).
        super::decisions_apply::arrived(c, thumb)?; // s6b3-keep
        decisions_ix::note_faces(c, &copied, "")?;
        c.execute("INSERT OR REPLACE INTO faces_done(thumb, model, detect) VALUES(?1, ?2, ?3)", params![thumb, model, DETECT_VERSION])?;
        Ok(())
    })();
    c.execute_batch(if r.is_ok() { "RELEASE keep" } else { "ROLLBACK TO keep; RELEASE keep" })?;
    r
}

/// Thumbnails `model` looked at with an older face finder ([`DETECT_VERSION`]): the re-check's
/// next ones, newest first. Runs after every new picture is done, so it never holds them up.
pub fn recheck_todo(ix: &Index, model: &str, n: usize) -> rusqlite::Result<Vec<String>> {
    let mut st = conn(ix).prepare("SELECT thumb FROM faces_done WHERE model = ?1 AND detect < ?2 ORDER BY rowid DESC LIMIT ?3")?;
    st.query_map(params![model, DETECT_VERSION, n as i64], |r| r.get(0))?.collect()
}

/// The re-check's progress for `model`: (pictures looked at by this finder, all pictures looked
/// at). Equal when there is nothing (left) to re-check.
pub fn recheck_progress(ix: &Index, model: &str) -> (u64, u64) {
    conn(ix)
        .query_row("SELECT COALESCE(SUM(detect >= ?2), 0), COUNT(*) FROM faces_done WHERE model = ?1", params![model, DETECT_VERSION], |r| {
            Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64))
        })
        .unwrap_or((0, 0))
}

/// Adds the faces found again in thumbnail `thumb` that are not there yet, and notes the picture
/// as looked at by this finder. Never deletes or changes a face: one that overlaps any face of
/// that picture ([`SAME_BOX`]: named, grouped, ignored or "not a face" alike) is the same face
/// and is left out, so names, "not this person", groups and marks all stay. Returns how many
/// were added; they are new unnamed faces for [`regroup`], which asks "Same person?" about them but
/// puts them with nobody by itself: the photo is an old one.
pub fn add_new(ix: &Index, thumb: &str, model: &str, found: &[Found]) -> rusqlite::Result<usize> {
    let c = conn(ix);
    c.execute_batch("SAVEPOINT add_new")?;
    let r = (|| {
        let mut st = c.prepare("SELECT x, y, w, h FROM faces WHERE thumb = ?1 AND model = ?2")?;
        let mut have: Vec<[f32; 4]> =
            st.query_map(params![thumb, model], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?]))?.collect::<rusqlite::Result<_>>()?;
        super::same_faces::table(c)?;
        let mut n = 0;
        for f in found {
            let bx = [f.x, f.y, f.w, f.h];
            if have.iter().any(|h| overlap(*h, bx) >= SAME_BOX) {
                continue;
            }
            c.execute(
                "INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb, hash) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
                    (SELECT hash FROM photos WHERE COALESCE(thumb, hash) = ?1 LIMIT 1))",
                params![thumb, model, f.x, f.y, f.w, f.h, f.score, f.px, emb_to_blob(&f.emb)],
            )?;
            super::same_faces::came(c, c.last_insert_rowid(), true)?;
            have.push(bx);
            n += 1;
        }
        if n > 0 {
            super::decisions_apply::arrived(c, thumb)?; // s6b3-add
        }
        c.execute(
            "INSERT INTO faces_done(thumb, model, detect) VALUES(?1, ?2, ?3) ON CONFLICT(thumb, model) DO UPDATE SET detect = excluded.detect",
            params![thumb, model, DETECT_VERSION],
        )?;
        Ok(n)
    })();
    c.execute_batch(if r.is_ok() { "RELEASE add_new" } else { "ROLLBACK TO add_new; RELEASE add_new" })?;
    r
}

const FACE_COLS: &str = "id, thumb, x, y, w, h, person, grp, suggest, hidden, px";

fn face_row(r: &rusqlite::Row) -> rusqlite::Result<Face> {
    Ok(Face {
        id: r.get(0)?,
        thumb: r.get(1)?,
        bx: [r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?],
        person: r.get(6)?,
        grp: r.get(7)?,
        suggest: r.get(8)?,
        state: r.get(9)?,
        px: r.get(10)?,
    })
}

/// Every face of `model` People shows (without embeddings): not ignored, not "not a face".
pub fn faces(ix: &Index, model: &str) -> rusqlite::Result<Vec<Face>> {
    let mut st = conn(ix).prepare(&format!("SELECT {FACE_COLS} FROM faces WHERE model = ?1 AND {SHOWN}"))?;
    st.query_map([model], face_row)?.collect()
}

/// The faces of `model` in `who` People shows, oldest first: [`faces`] narrowed to
/// `Who::of(f) == Some(who)` by the database (indexed), not by reading every face.
pub fn faces_of(ix: &Index, model: &str, who: Who) -> rusqlite::Result<Vec<Face>> {
    let (cond, n) = match who {
        Who::Person(n) => ("person = ?2", n),
        Who::Group(n) => ("grp = ?2 AND person IS NULL", n),
        Who::Loose(n) => ("id = ?2 AND person IS NULL AND grp IS NULL", n),
    };
    let mut st = conn(ix).prepare(&format!("SELECT {FACE_COLS} FROM faces WHERE model = ?1 AND {SHOWN} AND {cond} ORDER BY id"))?;
    st.query_map(params![model, n], face_row)?.collect()
}

/// The ignored ([`IGNORED`]) and "not a face" ([`NOT_FACE`]) faces of `model`, newest first.
pub fn marked(ix: &Index, model: &str) -> rusqlite::Result<Vec<Face>> {
    let mut st = conn(ix).prepare(&format!("SELECT {FACE_COLS} FROM faces WHERE model = ?1 AND hidden IN (3, 4) ORDER BY id DESC"))?;
    st.query_map([model], face_row)?.collect()
}

/// Face `id` in any state (ignored and "not a face" too: their pictures still show), or none.
pub fn face(ix: &Index, id: i64) -> rusqlite::Result<Option<Face>> {
    let mut st = conn(ix).prepare(&format!("SELECT {FACE_COLS} FROM faces WHERE id = ?1"))?;
    st.query_map([id], face_row)?.next().transpose()
}

/// Read a direct face ID only within the caller's face model and library.
pub fn face_in_model(ix: &Index, id: i64, model: &str) -> rusqlite::Result<Option<Face>> {
    let mut st = conn(ix).prepare(&format!("SELECT {FACE_COLS} FROM faces WHERE id = ?1 AND model = ?2"))?;
    st.query_map(params![id, model], face_row)?.next().transpose()
}

/// The square People shows around face box `bx` (0..1 of `img`): 1.5 times the face's longer
/// side, moved inside the picture when it would stick out, scaled to `size` × `size`.
pub fn face_crop(img: &image::RgbImage, bx: [f32; 4], size: u32) -> image::RgbImage {
    let (iw, ih) = (img.width(), img.height());
    if iw == 0 || ih == 0 {
        return image::RgbImage::new(size, size);
    }
    let (w, h) = (iw as f32, ih as f32);
    let side = ((bx[2] * w).max(bx[3] * h) * 1.5).clamp(1.0, w.min(h));
    let (cx, cy) = ((bx[0] + bx[2] / 2.0) * w, (bx[1] + bx[3] / 2.0) * h);
    let x0 = (cx - side / 2.0).clamp(0.0, w - side).round() as u32;
    let y0 = (cy - side / 2.0).clamp(0.0, h - side).round() as u32;
    let s = (side.round() as u32).max(1).min(iw - x0.min(iw - 1)).min(ih - y0.min(ih - 1));
    let sub = image::imageops::crop_imm(img, x0.min(iw - 1), y0.min(ih - 1), s, s).to_image();
    image::imageops::resize(&sub, size, size, image::imageops::FilterType::CatmullRom)
}

/// The people `user` named: id → name (`user` is the account name, "" without sign-in).
pub fn people(ix: &Index, user: &str) -> rusqlite::Result<HashMap<i64, String>> {
    let mut st = conn(ix).prepare("SELECT person, name FROM person_names WHERE user = ?1")?;
    st.query_map([user], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
}

/// Every "not this person": (face, person).
pub(super) fn not_pairs(ix: &Index) -> rusqlite::Result<HashSet<(i64, i64)>> {
    conn(ix).prepare("SELECT face, person FROM face_not")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
}

/// A group as the People view names it: `p<person id>` or `g<group id>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    Person(i64),
    Group(i64),
    /// A face with neither a person nor a group (automatic grouping leaves singletons without a
    /// group): its own single-face entry in People, keyed by the face id (`f<face id>`).
    Loose(i64),
}

impl Who {
    pub fn parse(s: &str) -> Option<Who> {
        let n: i64 = s.get(1..)?.parse().ok()?;
        match s.as_bytes().first()? {
            b'p' => Some(Who::Person(n)),
            b'g' => Some(Who::Group(n)),
            b'f' => Some(Who::Loose(n)),
            _ => None,
        }
    }
    pub fn key(self) -> String {
        match self {
            Who::Person(n) => format!("p{n}"),
            Who::Group(n) => format!("g{n}"),
            Who::Loose(n) => format!("f{n}"),
        }
    }
    pub fn of(f: &Face) -> Option<Who> {
        Some(f.person.map(Who::Person).or(f.grp.map(Who::Group)).unwrap_or(Who::Loose(f.id)))
    }
}

/// The faces in `who`.
pub(super) fn ids_of(c: &Connection, who: Who) -> rusqlite::Result<Vec<i64>> {
    let (sql, n) = match who {
        Who::Person(n) => ("SELECT id FROM faces WHERE person = ?1 AND hidden IN (0, 2)", n),
        Who::Group(n) => ("SELECT id FROM faces WHERE grp = ?1 AND person IS NULL AND hidden IN (0, 2)", n),
        Who::Loose(n) => ("SELECT id FROM faces WHERE id = ?1 AND person IS NULL AND grp IS NULL AND hidden IN (0, 2)", n),
    };
    let mut st = c.prepare(sql)?;
    st.query_map([n], |r| r.get(0))?.collect()
}

/// Names `who` for `user` only (others keep their own name, or none): a group becomes a person;
/// a person is renamed. An empty name names nobody (a group still becomes a person). Returns the
/// person.
pub fn name(ix: &Index, who: Who, user: &str, name: &str) -> rusqlite::Result<i64> {
    let c = conn(ix);
    atomic(ix, "name", || {
        let ids = match who {
            Who::Person(_) => Vec::new(),
            _ => ids_of(c, who)?,
        };
        let p = name_in(c, who, user, name)?;
        decisions_ix::note_faces(c, &ids, user)?; // s3-name
        decisions_ix::note_names(c, p, user)?; // s3-name
        // Another name for a person changes nothing about faces.
        if !ids.is_empty() {
            super::same_faces::answered(c)?;
        }
        Ok(p)
    })
}

/// Every person id ever used: in `people`, in `person_sid` (whose sid lines are permanent) and in
/// every merge record (the people an Undo can put back, the person it kept or made, the faces'
/// people before).
const TOP_ID: &str =
    "SELECT MAX(COALESCE((SELECT MAX(id) FROM people), 0), COALESCE((SELECT MAX(person) FROM person_sid), 0), COALESCE((SELECT MAX(v) FROM (
        SELECT person AS v FROM merges
        UNION ALL SELECT json_extract(kept, '$.made') FROM merges WHERE json_valid(kept)
        UNION ALL SELECT json_extract(j.value, '$[0]') FROM merges, json_each(merges.kept, '$.people') j WHERE json_valid(merges.kept)
        UNION ALL SELECT json_extract(j.value, '$[0]') FROM merges, json_each(merges.kept, '$.names') j WHERE json_valid(merges.kept)
        UNION ALL SELECT json_extract(j.value, '$[1]') FROM merges, json_each(merges.kept, '$.faces') j WHERE json_valid(merges.kept))), 0))";

/// Makes a new, unnamed person. Its id is above every id ever used ([`TOP_ID`]): `people.id`
/// has no AUTOINCREMENT, so `MAX(id) + 1` would give a merged-away or deleted person's id (and
/// its sid, and its Undo record) to someone else. Every path that makes a person uses this.
pub(super) fn new_person(c: &Connection) -> rusqlite::Result<i64> {
    let top: i64 = c.query_row(TOP_ID, [], |r| r.get(0))?;
    c.execute("INSERT INTO people(id, name, created) VALUES(?1, '', ?2)", params![top + 1, now()])?;
    Ok(top + 1)
}

/// Whether a person Undo would put back has its id taken by someone else now (an older build
/// reused it): putting it back would join two different people.
fn id_taken(c: &Connection, k: &Kept) -> rusqlite::Result<bool> {
    for (pid, _, _) in &k.people {
        if c.query_row("SELECT 1 FROM people WHERE id = ?1", [pid], |_| Ok(())).optional()?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// [`name`] without its lines (a merge notes the whole change at its end).
fn name_in(c: &Connection, who: Who, user: &str, name: &str) -> rusqlite::Result<i64> {
    let p = match who {
        Who::Person(p) => p,
        Who::Group(_) | Who::Loose(_) => {
            let ids = ids_of(c, who)?;
            let p = new_person(c)?;
            for id in ids {
                c.execute("UPDATE faces SET person = ?1, auto = 0, grp = NULL, suggest = NULL WHERE id = ?2", params![p, id])?;
            }
            p
        }
    };
    if !name.is_empty() {
        c.execute("INSERT OR REPLACE INTO person_names(person, user, name) VALUES(?1, ?2, ?3)", params![p, user, name])?;
    }
    Ok(p)
}

/// A face as a merge found it: (id, person, auto, grp, suggest, hidden).
pub type FaceWas = (i64, Option<i64>, i64, Option<i64>, Option<i64>, i64);

/// What a merge changed, so [`undo`] can put it back (the `kept` JSON of a `merges` row).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Kept {
    /// Every face it moved, as it was.
    pub faces: Vec<FaceWas>,
    /// The people rows it deleted: (id, name, created).
    pub people: Vec<(i64, String, i64)>,
    /// Their names (per account): (person, user, name).
    pub names: Vec<(i64, String, String)>,
    /// The accounts whose name for the merged person came from a deleted one.
    pub took: Vec<String>,
    /// "Not this person" rows of a deleted person: (face, person, moved onto the merged one).
    pub face_not: Vec<(i64, i64, bool)>,
    /// The person the merge made out of a group (deleted again when undo leaves it empty).
    pub made: Option<i64>,
    /// Faces answered "not this person" in the same batch (card 650), as they were: (id, grp,
    /// suggest, hidden).
    #[serde(default)]
    pub no: Vec<(i64, Option<i64>, Option<i64>, i64)>,
    /// Faces of a deleted person's open question, asked about the merged one now: (face, person).
    #[serde(default)]
    pub open: Vec<(i64, i64)>,
    /// The merge's random id in its decision lines (`merge:<mid>`); empty in records made before
    /// card 332.
    #[serde(default)]
    pub mid: String,
    /// Not a merge: a face taken out, hidden, marked or confirmed (card 666, people_record.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<super::people_record::Fix>,
    /// The page's own name for this action: the same one sent again is not done twice, and one that
    /// was undone before it arrived is not done at all (card 666).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub send: String,
    /// Somebody asked to undo it: the faces that left where they are (all of them when it was
    /// refused). None: nobody asked, or a version before card 666 undid it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stayed: Option<HashSet<i64>>,
    /// Which other accounts had named the people the faces went to, right after it (person, account):
    /// Undo leaves a face with somebody that another account named since (others.rs). None: a record
    /// from before this was noted, or made without a sign-in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub others: Option<Vec<(i64, String)>>,
    /// Each moved face's decision before the merge (for its line; not stored in the record).
    #[serde(skip)]
    pub before: Vec<(i64, serde_json::Value)>,
}

/// Remembers face `id` as it is now (once).
fn keep_face(c: &Connection, k: &mut Kept, id: i64) -> rusqlite::Result<()> {
    if k.faces.iter().any(|f| f.0 == id) {
        return Ok(());
    }
    let f = c.query_row("SELECT id, person, auto, grp, suggest, hidden FROM faces WHERE id = ?1", [id], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
    })?;
    k.faces.push(f);
    k.before.push((id, decisions_ix::face_now(c, id)?.unwrap_or_default()));
    Ok(())
}

/// Puts faces `ids` with person `p` (remembered in `k` first). `asked`: the answer to "Same
/// person?": a face someone said isn't `p` stays out, and taken-out faces count again.
pub(super) fn move_faces(c: &Connection, k: &mut Kept, ids: &[i64], p: i64, asked: bool) -> rusqlite::Result<()> {
    confirmed_table(c)?;
    for &id in ids {
        if asked && c.query_row("SELECT 1 FROM face_not WHERE face = ?1 AND person = ?2", params![id, p], |_| Ok(())).optional()?.is_some() {
            continue;
        }
        keep_face(c, k, id)?;
        // Confirmed as the person who is merged: it is confirmed as the merged one now.
        c.execute(
            &format!("DELETE FROM face_confirmed WHERE face = ?1 AND NOT EXISTS (SELECT 1 FROM faces WHERE id = ?1 AND {CONFIRMED_NOW})"),
            [id],
        )?;
        c.execute("UPDATE face_confirmed SET person = ?2 WHERE face = ?1", params![id, p])?;
        let hidden = if asked { ", hidden = 0" } else { "" };
        c.execute(&format!("UPDATE faces SET person = ?1, auto = 0, grp = NULL, suggest = NULL{hidden} WHERE id = ?2"), params![p, id])?;
    }
    Ok(())
}

/// One step of a merge: every face of `from` with `into` (a group becomes a person first, and a
/// person merged into a group goes the other way, so the named one is kept). Returns the person.
fn merge_step(ix: &Index, k: &mut Kept, from: Who, into: Who, asked: bool) -> rusqlite::Result<i64> {
    let c = conn(ix);
    let (from, into) = match (from, into) {
        (Who::Person(_), Who::Group(_) | Who::Loose(_)) => (into, from),
        x => x,
    };
    let p = match into {
        Who::Person(p) => p,
        Who::Group(_) | Who::Loose(_) => {
            for id in ids_of(c, into)? {
                keep_face(c, k, id)?;
            }
            let p = name_in(c, into, "", "")?;
            k.made.get_or_insert(p);
            p
        }
    };
    move_faces(c, k, &ids_of(c, from)?, p, asked)?;
    if let Who::Person(old) = from
        && old != p
    {
        // "Not this person" for the old one holds for the merged one too.
        let mut st = c.prepare("SELECT face FROM face_not WHERE person = ?1")?;
        let nots: Vec<i64> = st.query_map([old], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        for face in nots {
            let moved = c.execute("UPDATE OR IGNORE face_not SET person = ?1 WHERE face = ?2 AND person = ?3", params![p, face, old])? > 0;
            c.execute("DELETE FROM face_not WHERE face = ?1 AND person = ?2", params![face, old])?;
            k.face_not.push((face, old, moved));
        }
        // A half-answered "Is this …?" about the old one is about the merged one now (card 650).
        super::same_faces::table(c)?;
        let mut st = c.prepare("SELECT face FROM face_open WHERE person = ?1")?;
        for face in st.query_map([old], |r| r.get(0))? {
            k.open.push((face?, old));
        }
        c.execute("UPDATE face_open SET person = ?1 WHERE person = ?2", params![p, old])?;
        // Each account keeps its name for the merged person (or takes the one it gave `from`).
        let mut st = c.prepare("SELECT user, name FROM person_names WHERE person = ?1")?;
        let names: Vec<(String, String)> = st.query_map([old], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        for (user, n) in names {
            if c.execute("INSERT OR IGNORE INTO person_names(person, user, name) VALUES(?1, ?2, ?3)", params![p, user, n])? > 0 {
                k.took.push(user.clone());
            }
            k.names.push((old, user, n));
        }
        c.execute("DELETE FROM person_names WHERE person = ?1", [old])?;
        if let Some(row) =
            c.query_row("SELECT id, name, created FROM people WHERE id = ?1", [old], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?
        {
            k.people.push(row);
        }
        c.execute("DELETE FROM people WHERE id = ?1", [old])?;
    }
    Ok(p)
}

/// Runs `f` in a savepoint: all of it is kept, or none of it.
pub(super) fn atomic<T>(ix: &Index, name: &str, f: impl FnOnce() -> rusqlite::Result<T>) -> rusqlite::Result<T> {
    let c = conn(ix);
    c.execute_batch(&format!("SAVEPOINT {name}"))?;
    let r = f();
    c.execute_batch(&if r.is_ok() { format!("RELEASE {name}") } else { format!("ROLLBACK TO {name}; RELEASE {name}") })?;
    r
}

/// Writes the record of an answer (in its savepoint), which only offers faces from then on. Returns
/// its id.
pub(super) fn record(c: &Connection, user: &str, p: i64, k: &mut Kept) -> rusqlite::Result<i64> {
    k.others = super::others::at_record(c, user, p, k)?;
    super::same_faces::answered(c)?;
    c.execute("INSERT INTO merges(at, user, person, kept) VALUES(?1, ?2, ?3, ?4)", params![now(), user, p, kept_json(k)?])?;
    Ok(c.last_insert_rowid())
}

/// Every person a merge (or its undo) touched: the kept one, the ones it deleted, the one it made.
fn persons_of(p: i64, k: &Kept) -> Vec<i64> {
    let mut v: Vec<i64> = std::iter::once(p).chain(k.people.iter().map(|x| x.0)).chain(k.names.iter().map(|x| x.0)).chain(k.made).collect();
    v.extend(k.faces.iter().filter_map(|f| f.1));
    v.sort_unstable();
    v.dedup();
    v
}

/// The lines of a change to faces and people that `k` describes: each face's, each touched
/// person's names (every account's), in the caller's savepoint.
fn note_kept(c: &Connection, user: &str, p: i64, k: &Kept) -> rusqlite::Result<()> {
    let mut ids: Vec<i64> = k.faces.iter().map(|f| f.0).collect();
    ids.extend(k.face_not.iter().map(|f| f.0));
    ids.extend(k.no.iter().map(|f| f.0));
    decisions_ix::note_faces(c, &ids, user)?;
    for q in persons_of(p, k) {
        decisions_ix::note_names(c, q, user)?;
    }
    Ok(())
}

/// [`record`], then the merge's lines: its faces, names and `merge:<mid>` (who did it is the
/// line's `by`; the person it kept; each face's value before; the names it moved).
pub(super) fn record_noted(c: &Connection, user: &str, p: i64, k: &mut Kept) -> rusqlite::Result<i64> {
    k.mid = format!("{:016x}", rand::random::<u64>());
    let m = record(c, user, p, k)?;
    note_kept(c, user, p, k)?;
    let mut faces = Vec::new();
    for (id, before) in &k.before {
        faces.push(json!([decisions_ix::face_fk(c, *id)?, before]));
    }
    let mut names = Vec::new();
    for (q, u, n) in &k.names {
        names.push(json!([u, decisions_ix::sid(c, *q)?, n]));
    }
    let v = json!({"into": decisions_ix::sid(c, p)?, "faces": faces, "names": names, "undone": false});
    decisions_ix::note(c, &format!("merge:{}", k.mid), v, user)?;
    Ok(m)
}

/// What a merge did: the person kept, its record, and how many entries were left apart.
#[derive(Debug)]
pub struct Merged {
    pub person: i64,
    pub record: i64,
    pub apart: usize,
}

/// Puts every face of each of `froms` with `into`, as one change made by `user` (kept in
/// `merges`, all or nothing). When `into` is a group and one of `froms` is a person, that
/// person is kept instead (the named one wins); a group kept becomes a person. A person that
/// another account calls something else than the kept one is left out ([`super::others::both_named`]);
/// None when that leaves nothing to join.
pub fn merge_told(ix: &Index, user: &str, froms: &[Who], into: Who) -> rusqlite::Result<Option<Merged>> {
    let mut all: Vec<Who> = vec![into];
    for &w in froms {
        if !all.contains(&w) {
            all.push(w);
        }
    }
    if all.len() < 2 {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    if !matches!(into, Who::Person(_))
        && let Some(i) = all.iter().position(|w| matches!(w, Who::Person(_)))
    {
        all.swap(0, i);
    }
    atomic(ix, "merge", || {
        let mut k = Kept::default();
        let (mut target, mut apart) = (all[0], 0);
        for &from in &all[1..] {
            if let (Who::Person(a), Who::Person(b)) = (from, target)
                && a != b
                && super::others::both_named(conn(ix), user, a, b)?
            {
                apart += 1;
            } else if from != target {
                target = Who::Person(merge_step(ix, &mut k, from, target, false)?);
            }
        }
        if apart == all.len() - 1 {
            return Ok(None);
        }
        let Who::Person(person) = target else { return Err(rusqlite::Error::QueryReturnedNoRows) };
        let record = record_noted(conn(ix), user, person, &mut k)?; // s3-merge
        Ok(Some(Merged { person, record, apart }))
    })
}

/// [`merge_told`] as (person, record), an error when nothing was joined (tests).
#[cfg(test)]
pub fn merge_many(ix: &Index, user: &str, froms: &[Who], into: Who) -> rusqlite::Result<(i64, i64)> {
    merge_told(ix, user, froms, into)?.map(|m| (m.person, m.record)).ok_or(rusqlite::Error::QueryReturnedNoRows)
}

/// [`merge_many`] of one, without an account (tests). Returns the person.
#[cfg(test)]
pub fn merge(ix: &Index, from: Who, into: Who) -> rusqlite::Result<i64> {
    merge_many(ix, "", &[from], into).map(|(p, _)| p)
}

/// How an undo went.
#[derive(Debug, PartialEq, Eq)]
pub enum Undo {
    /// Put back: the person the merge had made.
    Done(i64),
    /// No such merge of this account.
    Gone,
    /// Already undone.
    Undone,
    /// The account made another merge since (only the latest is undone).
    Newer,
    /// None of its faces are still with the merged person.
    Changed,
}

/// How many faces an undo put back, and how many it left alone because they changed since.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Undone {
    pub back: usize,
    pub left: usize,
    /// Of `left`: a "Yes" that stays, as nothing else says any more why the face is with that person.
    pub yes: usize,
}

/// A `merges` row's `kept`.
pub(super) fn kept(json: &str) -> rusqlite::Result<Kept> {
    serde_json::from_str(json).map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))
}

pub(super) fn kept_json(k: &Kept) -> rusqlite::Result<String> {
    serde_json::to_string(k).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}

/// SQL: this `merges` row is a merge or an "Is this Sam?" answer, not a [`Kept::fix`].
pub(super) const A_MERGE: &str = "NOT (json_valid(kept) AND json_extract(kept, '$.fix') IS NOT NULL)";

/// [`undo_told`] without the numbers (tests).
#[cfg(test)]
pub fn undo(ix: &Index, user: &str, id: i64) -> rusqlite::Result<Undo> {
    undo_told(ix, user, id).map(|u| u.0)
}

/// Undoes merge `id` of `user`, when it is that account's latest one not undone: the faces
/// still with the merged person go back to where they were (a regroup never moves them: they
/// are not `auto`), with the people, names and "not this person" rows the merge deleted. A face
/// somebody decided about since stays as it is. A [`Kept::fix`] needn't be the latest: it looks at
/// each face by itself (people_record.rs).
pub fn undo_told(ix: &Index, user: &str, id: i64) -> rusqlite::Result<(Undo, Undone)> {
    let none = |u: Undo| Ok((u, Undone::default()));
    let c = conn(ix);
    let Some((p, undone, kept)) = c
        .query_row("SELECT person, undone, kept FROM merges WHERE id = ?1 AND user = ?2", params![id, user], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?))
        })
        .optional()?
    else {
        return none(Undo::Gone);
    };
    if undone != 0 {
        return none(Undo::Undone);
    }
    let k = self::kept(&kept)?;
    if let Some(fix) = &k.fix {
        return atomic(ix, "undo", || {
            let n = super::people_record::undo(c, user, id, fix, k.others.as_deref())?; // s3-undo
            Ok((if n.back == 0 { Undo::Changed } else { Undo::Done(p) }, n))
        });
    }
    let last: Option<i64> = c.query_row(&format!("SELECT MAX(id) FROM merges WHERE user = ?1 AND undone = 0 AND {A_MERGE}"), [user], |r| r.get(0))?;
    let mut stayed: HashSet<i64> = k.faces.iter().map(|f| f.0).collect();
    if last != Some(id) {
        super::people_record::mark_asked(c, id, false, &stayed)?;
        return none(Undo::Newer);
    }
    atomic(ix, "undo", || {
        // Refused plainly, before any change, rather than restored under a new id: the record's
        // faces, names and "not this person" rows all name the old id.
        if id_taken(c, &k)? {
            super::people_record::mark_asked(c, id, false, &stayed)?;
            return none(Undo::Changed);
        }
        confirmed_table(c)?;
        let mut since = super::people_record::changed_since(c, id)?;
        since.extend(super::others::named_since(c, user, k.others.as_deref(), k.faces.iter().map(|f| f.0))?);
        let hand: Vec<(i64, i64)> = k.faces.iter().filter(|f| f.2 == 0).filter_map(|f| Some((f.0, f.1?))).collect();
        let nobodys = super::people_record::unfounded(c, id, &hand)?;
        let guesses: Vec<(i64, i64)> = k.faces.iter().filter(|f| f.2 != 0).filter_map(|f| Some((f.0, f.1?))).collect();
        let no_yes = super::people_record::yes_taken_back(c, id, &guesses)?;
        let mut back = 0;
        for (fid, person, auto, grp, suggest, hidden) in k.faces.iter().filter(|f| !since.contains(&f.0) && !nobodys.contains(&f.0)) {
            let n = c.execute(
                "UPDATE faces SET person = ?2, auto = ?3, grp = ?4, suggest = ?5, hidden = ?6 WHERE id = ?1 AND person = ?7 AND auto = 0 AND hidden IN (0, 2)",
                params![fid, person, auto, grp, suggest, hidden, p],
            )?;
            if n > 0 {
                stayed.remove(fid);
                if no_yes.contains(fid) {
                    unconfirm(c, *fid)?;
                }
                c.execute("UPDATE face_confirmed SET person = ?2 WHERE face = ?1 AND person = ?3", params![fid, person, p])?;
            }
            back += n;
        }
        super::same_faces::table(c)?;
        // A batch of "not Sam" only (card 650) moved no face: what counts is its refusals.
        if k.faces.is_empty() && !k.no.is_empty() {
            back = super::same_faces::undo_no(c, user, p, &k, &since)?;
        }
        if back == 0 {
            super::people_record::mark_asked(c, id, false, &stayed)?;
            return none(Undo::Changed);
        }
        for (pid, n, created) in &k.people {
            c.execute("INSERT OR IGNORE INTO people(id, name, created) VALUES(?1, ?2, ?3)", params![pid, n, created])?;
        }
        for (pid, u, n) in &super::others::names_back(c, user, p, &k)? {
            c.execute("INSERT OR IGNORE INTO person_names(person, user, name) VALUES(?1, ?2, ?3)", params![pid, u, n])?;
        }
        for u in &k.took {
            if !super::others::still_named(c, user, u, p, stayed.iter().chain(&since))? {
                c.execute("DELETE FROM person_names WHERE person = ?1 AND user = ?2", params![p, u])?;
            }
        }
        for (face, old, moved) in &k.face_not {
            c.execute("INSERT OR IGNORE INTO face_not(face, person) VALUES(?1, ?2)", params![face, old])?;
            // "Not Bo" said since is somebody's own word: it stays.
            if *moved && !since.contains(face) {
                c.execute("DELETE FROM face_not WHERE face = ?1 AND person = ?2", params![face, p])?;
            }
        }
        if let Some(m) = k.made
            && c.query_row("SELECT 1 FROM faces WHERE person = ?1 LIMIT 1", [m], |_| Ok(())).optional()?.is_none()
        {
            c.execute("DELETE FROM person_names WHERE person = ?1", [m])?;
            c.execute("DELETE FROM face_not WHERE person = ?1", [m])?;
            c.execute("DELETE FROM people WHERE id = ?1", [m])?;
        }
        for (face, old) in &k.open {
            c.execute("UPDATE face_open SET person = ?2 WHERE face = ?1 AND person = ?3", params![face, old, p])?;
        }
        super::same_faces::undo_no(c, user, p, &k, &since)?;
        super::people_record::mark_asked(c, id, true, &stayed)?;
        note_kept(c, user, p, &k)?; // s3-undo
        if !k.mid.is_empty() {
            decisions_ix::note(c, &format!("merge:{}", k.mid), json!({"undone": true}), user)?; // s3-undo
        }
        let all = if k.faces.is_empty() { k.no.len() } else { k.faces.len() };
        Ok((Undo::Done(p), Undone { back, left: all.saturating_sub(back), yes: 0 }))
    })
}

/// The mean embedding of each person, group and loose face of `model` People shows, from at
/// most [`MAX_GROUP`] faces each, counting only faces in thumbnails `seen` says yes to.
pub fn means(ix: &Index, model: &str, seen: &dyn Fn(&str) -> bool) -> rusqlite::Result<HashMap<Who, Vec<f32>>> {
    let mut st = conn(ix).prepare(&format!("SELECT id, thumb, person, grp, emb FROM faces WHERE model = ?1 AND {SHOWN}"))?;
    let mut rows = st.query([model])?;
    let mut sums: HashMap<Who, (Vec<f32>, usize)> = HashMap::new();
    while let Some(r) = rows.next()? {
        let thumb: String = r.get(1)?;
        if !seen(&thumb) {
            continue;
        }
        let (id, person, grp): (i64, Option<i64>, Option<i64>) = (r.get(0)?, r.get(2)?, r.get(3)?);
        let who = person.map(Who::Person).or(grp.map(Who::Group)).unwrap_or(Who::Loose(id));
        let e = blob_to_emb(&r.get::<_, Vec<u8>>(4)?);
        let s = sums.entry(who).or_insert_with(|| (vec![0.0; e.len()], 0));
        if s.1 < MAX_GROUP && s.0.len() == e.len() {
            let norm = e.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
            s.0.iter_mut().zip(&e).for_each(|(a, b)| *a += b / norm);
            s.1 += 1;
        }
    }
    Ok(sums.into_iter().map(|(w, (v, _))| (w, v)).collect())
}

/// Takes face `face` out of `who`. Out of a person it is a new face again: its own unnamed
/// group (until a regroup finds it others), never matched to that person again. Out of a group,
/// it is never grouped again. False if the face isn't in `who`.
#[cfg(test)]
pub fn remove(ix: &Index, who: Who, face: i64) -> rusqlite::Result<bool> {
    Ok(!remove_many(ix, who, &[face])?.is_empty())
}

/// [`remove`] for each face of `list` in turn, with `who`'s faces read once (card 257: not once
/// per face). Returns the faces taken out, in `list` order (a face listed twice counts once).
#[cfg(test)]
pub fn remove_many(ix: &Index, who: Who, list: &[i64]) -> rusqlite::Result<Vec<i64>> {
    let c = conn(ix);
    atomic(ix, "remove", || {
        let gone = remove_in(c, who, list)?;
        decisions_ix::note_faces(c, &gone, "")?; // s3-remove
        Ok(gone)
    })
}

/// [`remove_many`] without its lines (people_page::remove_and_move notes the whole change).
pub(super) fn remove_in(c: &Connection, who: Who, list: &[i64]) -> rusqlite::Result<Vec<i64>> {
    let mut inside: std::collections::HashSet<i64> = ids_of(c, who)?.into_iter().collect();
    confirmed_table(c)?;
    let mut gone = Vec::new();
    for &face in list {
        // Taken out, it is in `who` no more (its own group, or no group): as `ids_of` would say.
        if !inside.remove(&face) {
            continue;
        }
        match who {
            Who::Person(p) => {
                c.execute("INSERT OR IGNORE INTO face_not(face, person) VALUES(?1, ?2)", params![face, p])?;
                c.execute("UPDATE faces SET person = NULL, auto = 0, suggest = NULL, grp = ?1, hidden = 0 WHERE id = ?1", [face])?;
                unconfirm(c, face)?;
            }
            Who::Group(_) | Who::Loose(_) => {
                c.execute("UPDATE faces SET grp = NULL, hidden = 2 WHERE id = ?1", [face])?;
            }
        }
        gone.push(face);
    }
    Ok(gone)
}

/// The answer to a card of at most three faces about face `face` and person `p` (tests; the app's
/// answers go through same_faces.rs): whether it was answered.
#[cfg(test)]
pub fn answer(ix: &Index, face: i64, p: i64, yes: bool) -> rusqlite::Result<bool> {
    let model: Option<String> = conn(ix).query_row("SELECT model FROM faces WHERE id = ?1", [face], |r| r.get(0)).optional()?;
    super::same_faces::answer_card(ix, &model.unwrap_or_default(), face, p, yes)
}

/// Marks faces `ids` as [`IGNORED`] or [`NOT_FACE`]: out of their person or group (a face that
/// was someone's is never matched to them again, like a removed one), out of every question.
/// They keep `grp` (the group they came from, or their own id when they were someone's), so
/// [`unmark`] brings a group back together. Nothing is deleted.
pub fn mark(ix: &Index, ids: &[i64], state: i64) -> rusqlite::Result<usize> {
    let c = conn(ix);
    let mut found: Vec<Face> = Vec::new();
    for &id in ids {
        // A read error fails the whole call (it runs in one transaction), never a silent partial mark.
        if let Some(f) = self::face(ix, id)?
            && (f.state == 0 || f.state == 2)
        {
            found.push(f);
        }
    }
    // A person's marked faces stay together as one group (named by its smallest face id); only
    // faces taken from a person who keeps others are "not this person".
    let mut of_person: HashMap<i64, Vec<i64>> = HashMap::new();
    for f in &found {
        if let Some(p) = f.person {
            of_person.entry(p).or_default().push(f.id);
        }
    }
    let mut whole = HashSet::new();
    for (p, mine) in &of_person {
        let mine: HashSet<i64> = mine.iter().copied().collect(); // not Vec::contains: n² inside the index lock
        if ids_of(c, Who::Person(*p))?.iter().all(|i| mine.contains(i)) {
            whole.insert(*p);
        }
    }
    atomic(ix, "mark", || {
        confirmed_table(c)?;
        let mut n = 0;
        for f in &found {
            let id = f.id;
            if let Some(p) = f.person
                && !whole.contains(&p)
            {
                c.execute("INSERT OR IGNORE INTO face_not(face, person) VALUES(?1, ?2)", params![id, p])?;
            }
            let grp = match f.person {
                Some(p) => of_person.get(&p).and_then(|v| v.iter().min().copied()),
                None => f.grp,
            };
            n +=
                c.execute("UPDATE faces SET hidden = ?2, person = NULL, auto = 0, suggest = NULL, grp = ?3 WHERE id = ?1", params![id, state, grp])?;
            unconfirm(c, id)?;
        }
        decisions_ix::note_faces(c, &found.iter().map(|f| f.id).collect::<Vec<_>>(), "")?; // s3-mark
        Ok(n)
    })
}

/// Undoes [`mark`] for faces `ids` that are in `state`: back to the unnamed faces, in the group
/// they were in. `fresh`: without that group, so the next regroup finds them a group ("Group
/// again").
pub fn unmark(ix: &Index, ids: &[i64], state: i64, fresh: bool) -> rusqlite::Result<usize> {
    let c = conn(ix);
    let sql = if fresh {
        "UPDATE faces SET hidden = 0, grp = NULL WHERE id = ?1 AND hidden = ?2"
    } else {
        "UPDATE faces SET hidden = 0 WHERE id = ?1 AND hidden = ?2"
    };
    atomic(ix, "unmark", || {
        let mut n = 0;
        for &id in ids {
            n += c.execute(sql, params![id, state])?;
        }
        decisions_ix::note_faces(c, ids, "")?; // s3-unmark
        super::same_faces::answered(c)?;
        Ok(n)
    })
}

/// Gives ignored or "not a face" faces `ids` to person `p` (confirmed, like naming them).
pub fn assign(ix: &Index, ids: &[i64], p: i64) -> rusqlite::Result<usize> {
    let c = conn(ix);
    atomic(ix, "assign", || {
        confirmed_table(c)?;
        let mut n = 0;
        for &id in ids {
            c.execute("DELETE FROM face_not WHERE face = ?1 AND person = ?2", params![id, p])?;
            n += c.execute(
                "UPDATE faces SET person = ?2, auto = 0, grp = NULL, suggest = NULL, hidden = 0 WHERE id = ?1 AND hidden IN (3, 4)",
                params![id, p],
            )?;
        }
        decisions_ix::note_faces(c, ids, "")?; // s3-assign
        super::same_faces::answered(c)?;
        Ok(n)
    })
}

/// What [`regroup`] needs, read under the index lock in one go.
#[derive(Default)]
pub struct Snapshot {
    /// Faces not with a person, and the newest [`RECHECK`] put with one automatically:
    /// (id, embedding, may it be grouped), newest first.
    pub loose: Vec<(i64, Vec<f32>, bool)>,
    /// People's faces that someone confirmed (named, merged), at most [`PROTOTYPES`] each.
    /// Faces put with a person automatically are never compared with: one wrong automatic match
    /// would otherwise pull in every later face of that other person (2026-11-26: new people in
    /// new scans all vanished into existing ones).
    pub people: HashMap<i64, Vec<Vec<f32>>>,
    /// Face → people it was taken away from.
    pub not: HashMap<i64, HashSet<i64>>,
    /// Loose faces that are shown but fail [`good`] (small or unsure): they never start a group.
    pub weak: HashSet<i64>,
    /// Loose face → its picture (thumbnail key). Two faces of one picture are never one person:
    /// never one group, never one person in one regroup, never asked about together.
    pub pic: HashMap<i64, String>,
    /// Person → pictures someone confirmed them in: another face of such a picture is never put
    /// with, or offered, that person.
    pub person_pics: HashMap<i64, HashSet<String>>,
    /// Faces that may be offered to a person but not join one by themselves, except the person
    /// they are with already ([`super::same_faces::asked_only`]).
    pub asked_only: HashMap<i64, Option<i64>>,
}

/// The most automatically matched faces looked at again in one pass (newest first).
pub const RECHECK: usize = 1000;

#[cfg(test)]
pub(super) fn snapshot_in(ix: &Index, model: &str, active: Option<&HashSet<String>>) -> rusqlite::Result<Snapshot> {
    snapshot_window(ix, model, active, RECHECK)
}

/// [`snapshot_in`], looking at `recheck` joined faces again ([`RECHECK`]; the tests take less).
fn snapshot_window(ix: &Index, model: &str, active: Option<&HashSet<String>>, recheck: usize) -> rusqlite::Result<Snapshot> {
    let c = conn(ix);
    // Faces of an opened "Is this …?" are left alone until somebody answers them (card 650).
    super::same_faces::table(c)?;
    confirmed_table(c)?;
    let held = super::same_faces::HELD;
    let allowed = |thumb: &str| active.is_none_or(|thumbs| thumbs.contains(thumb));
    let mut st = c.prepare(&format!(
        "SELECT id, emb, score, px, hidden, thumb FROM faces WHERE model = ?1 AND person IS NULL AND hidden IN (0, 2) AND NOT {held}
         UNION ALL SELECT * FROM (SELECT id, emb, score, px, hidden, thumb FROM faces
           WHERE model = ?1 AND person IS NOT NULL AND auto = 1 AND hidden IN (0, 2) AND NOT {CONFIRMED_NOW} ORDER BY id DESC LIMIT ?2)
         ORDER BY id DESC"
    ))?;
    let (mut loose, mut weak, mut pic) = (Vec::new(), HashSet::new(), HashMap::new());
    for row in st.query_map(params![model, recheck as i64], |r| {
        let (score, px, hidden): (f32, f32, i64) = (r.get(2)?, r.get(3)?, r.get(4)?);
        Ok((
            r.get::<_, String>(5)?,
            hidden == 0 && !good(score, px),
            (r.get(0)?, blob_to_emb(&r.get::<_, Vec<u8>>(1)?), hidden == 0 && good(score, px)),
        ))
    })? {
        let (thumb, is_weak, entry) = row?;
        if allowed(&thumb) {
            if is_weak {
                weak.insert(entry.0);
            }
            pic.insert(entry.0, thumb);
            loose.push(entry);
        }
    }
    let mut people: HashMap<i64, Vec<Vec<f32>>> = HashMap::new();
    let mut person_pics: HashMap<i64, HashSet<String>> = HashMap::new();
    let mut st = c.prepare("SELECT person, emb, thumb FROM faces WHERE model = ?1 AND person IS NOT NULL AND auto = 0 ORDER BY id DESC")?;
    for r in st.query_map([model], |r| Ok((r.get::<_, i64>(0)?, blob_to_emb(&r.get::<_, Vec<u8>>(1)?), r.get::<_, String>(2)?)))? {
        let (p, e, thumb) = r?;
        if !allowed(&thumb) {
            continue;
        }
        person_pics.entry(p).or_default().insert(thumb);
        let v = people.entry(p).or_default();
        if v.len() < PROTOTYPES {
            v.push(e);
        }
    }
    // A confirmed face is no example for others, but it does say who is in its picture: no other
    // face there is that person.
    let mut st = c.prepare(&format!("SELECT person, thumb FROM faces WHERE model = ?1 AND auto = 1 AND {CONFIRMED_NOW}"))?;
    for r in st.query_map([model], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        let (p, thumb) = r?;
        if allowed(&thumb) {
            person_pics.entry(p).or_default().insert(thumb);
        }
    }
    let mut not: HashMap<i64, HashSet<i64>> = HashMap::new();
    let mut st = c.prepare("SELECT face, person FROM face_not")?;
    for r in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        let (f, p) = r?;
        not.entry(f).or_default().insert(p);
    }
    let asked_only = super::same_faces::asked_only(c, model)?;
    Ok(Snapshot { loose, people, not, weak, pic, person_pics, asked_only })
}

/// What a regroup decided for each loose face: (face, person it joins, person offered, group).
pub type Plan = Vec<(i64, Option<i64>, Option<i64>, Option<i64>)>;
pub type PlanRow = (i64, Option<i64>, Option<i64>, Option<i64>);

/// Groups the loose faces the way a first scan does, then matches them to people: a face joins
/// its best person (at [`Thresholds::auto`]) unless it is in a group of two or more that, on
/// average, isn't like that person: then the group stays a new, unnamed group and the person is
/// only offered. Pure (no index lock held).
#[cfg(test)]
pub fn plan(s: &Snapshot, t: Thresholds) -> Plan {
    plan_with(s, t, Tuning::default())
}

/// Grouping changes measured by `testing/people_grouping_eval.py` (card 182, Rec 11) before any
/// of them is turned on: [`plan`] uses the default (all off).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tuning {
    /// (a) A weak face (fails [`good`]) may JOIN an existing group of two or more when it is
    /// within the group cut of it on average (it still never starts a group).
    pub weak_join: bool,
}

/// [`plan`] with the measured changes of `tuning`.
#[cfg(test)]
pub fn plan_with(s: &Snapshot, t: Thresholds, tuning: Tuning) -> Plan {
    plan_turns(s, t, tuning, MAX_GROUP)
}

/// [`plan_with`], clustering at most `most` faces at once ([`MAX_GROUP`]; the tests take less).
pub(super) fn plan_turns(s: &Snapshot, t: Thresholds, tuning: Tuning, most: usize) -> Plan {
    let n = s.loose.len();
    let pic = |i: usize| s.pic.get(&s.loose[i].0).map(String::as_str);
    // People a face can't be: taken away from them, or already confirmed in the same picture.
    let nots: Vec<HashSet<i64>> = (0..n)
        .map(|i| {
            let mut v = s.not.get(&s.loose[i].0).cloned().unwrap_or_default();
            if let Some(pc) = pic(i) {
                v.extend(s.person_pics.iter().filter(|(_, ps)| ps.contains(pc)).map(|(p, _)| *p));
            }
            v
        })
        .collect();
    let not = |i: usize| &nots[i];
    let norms = PersonNorms::new(&s.people);
    let mut best: Vec<Option<(i64, f32)>> = (0..n).map(|i| best_person(&s.loose[i].1, &s.people, &norms, not(i))).collect();
    let (label_of, members) = group_labels(s, t.group_cut, most);
    // How like person `p` face `i` is (its best face of `p`; nothing when taken away from `p`).
    let like = |i: usize, p: i64| -> f32 {
        match s.people.get(&p) {
            Some(protos) if !not(i).contains(&p) => norms.like(&s.loose[i].1, norm2(&s.loose[i].1), p, protos),
            _ => 0.0,
        }
    };
    let mut mean: HashMap<(usize, i64), f32> = HashMap::new();
    let mut joins: Vec<Option<i64>> = vec![None; n];
    for i in 0..n {
        let Some((p, _)) = best[i].filter(|(_, sim)| *sim >= t.auto) else { continue };
        let ok = match label_of[i].and_then(|l| members.get(&l).map(|m| (l, m))) {
            Some((l, m)) if m.len() >= 2 => {
                *mean.entry((l, p)).or_insert_with(|| m.iter().map(|&j| like(j, p)).sum::<f32>() / m.len() as f32) >= t.auto
            }
            _ => true,
        };
        let may = s.asked_only.get(&s.loose[i].0).is_none_or(|now| *now == Some(p));
        if ok && may {
            joins[i] = Some(p);
        }
    }
    // One picture, one face per person: of several faces of a picture matching the same person,
    // only the most alike joins; the others are not offered that person either.
    let mut top: HashMap<(&str, i64), usize> = HashMap::new();
    for i in 0..n {
        if let (Some(pc), Some((p, sim))) = (pic(i), best[i]) {
            let e = top.entry((pc, p)).or_insert(i);
            if best[*e].is_none_or(|(_, bs)| sim > bs) {
                *e = i;
            }
        }
    }
    for i in 0..n {
        if let (Some(pc), Some((p, _))) = (pic(i), best[i])
            && top.get(&(pc, p)) != Some(&i)
        {
            joins[i] = None;
            best[i] = None;
        }
    }
    // Groups of what is left, named by their smallest face id; groups of one stay loose.
    let mut left: HashMap<usize, Vec<i64>> = HashMap::new();
    for i in 0..n {
        if let (None, Some(l)) = (joins[i], label_of[i]) {
            left.entry(l).or_default().push(s.loose[i].0);
        }
    }
    let mut grp_of: HashMap<i64, i64> = HashMap::new();
    if tuning.weak_join {
        // Average similarity of each weak, unjoined face to each group of two or more; the best
        // group within the cut takes it (the same rule average linkage uses for groups).
        let groups: Vec<(usize, Vec<usize>)> = {
            let ix: HashMap<i64, usize> = (0..n).map(|i| (s.loose[i].0, i)).collect();
            let mut g: Vec<(usize, Vec<usize>)> =
                left.iter().filter(|(_, ids)| ids.len() >= 2).map(|(l, ids)| (*l, ids.iter().map(|id| ix[id]).collect())).collect();
            g.sort_by_key(|(l, _)| *l);
            g
        };
        for i in (0..n).filter(|&i| joins[i].is_none() && label_of[i].is_none() && s.weak.contains(&s.loose[i].0)) {
            let best = groups
                .iter()
                .filter(|(l, _)| left[l].iter().all(|id| pic(i).is_none() || s.pic.get(id).map(String::as_str) != pic(i)))
                .map(|(l, m)| (*l, m.iter().map(|&j| similarity(&s.loose[i].1, &s.loose[j].1)).sum::<f32>() / m.len() as f32))
                .fold(None, |acc: Option<(usize, f32)>, x| if acc.is_none_or(|a| x.1 > a.1) { Some(x) } else { acc });
            if let Some((l, _)) = best.filter(|(_, sim)| 1.0 - sim < t.group_cut) {
                left.entry(l).or_default().push(s.loose[i].0);
            }
        }
    }
    for ids in left.values() {
        if ids.len() >= 2 {
            let g = *ids.iter().min().unwrap_or(&0);
            for id in ids {
                grp_of.insert(*id, g);
            }
        }
    }
    (0..n)
        .map(|i| {
            let id = s.loose[i].0;
            match joins[i] {
                Some(p) => (id, Some(p), None, None),
                // A face taken out of a person stays its own group when nothing else is like it.
                None => {
                    let own = s.not.contains_key(&id).then_some(id);
                    (id, None, best[i].filter(|(_, sim)| *sim >= t.suggest).map(|(p, _)| p), grp_of.get(&id).copied().or(own))
                }
            }
        })
        .collect()
}

/// Every groupable face's group label, and each label's faces (card 330). The newest
/// [`MAX_GROUP`] are clustered at once (as before); then, a turn at a time, each older face joins
/// the group made so far that it is most like on average ([`attach`]), and the older faces left
/// are clustered, [`MAX_GROUP`] at a time. A pure function of the faces, with no state kept
/// between passes: the same faces always give the same groups, so a pass with nothing new
/// changes nothing (round 1 kept a turn between passes, and groups reshuffled every pass).
///
/// A group that didn't grow since the older faces were last compared with it is left out of the
/// next turn (card 552): each face still waiting was turned down by exactly this group (too far
/// on average, or in a picture of it, and a group never loses a picture), so it would be again.
/// Not so with numbers that aren't finite: a comparison can then end in "not a number", which
/// also keeps a face out of the other groups ([`attach`]), so then every group is compared.
fn group_labels(s: &Snapshot, cut: f32, most: usize) -> (Vec<Option<usize>>, HashMap<usize, Vec<usize>>) {
    let n = s.loose.len();
    let pic = |i: usize| s.pic.get(&s.loose[i].0).map(String::as_str);
    let mut label_of: Vec<Option<usize>> = vec![None; n];
    let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut pending: Vec<usize> = (0..n).filter(|&i| s.loose[i].2).collect();
    // The length of each face's list of numbers, worked out once for all turns.
    let lens: Vec<f32> = s.loose.iter().map(|f| if f.2 { norm2(&f.1).sqrt() } else { 0.0 }).collect();
    let finite = lens.iter().all(|l| l.is_finite());
    // Group → how many faces it had when the waiting faces were last compared with it.
    let mut compared: HashMap<usize, usize> = HashMap::new();
    let mut base = 0;
    while !pending.is_empty() {
        if base > 0 {
            let grew = |l: &usize, m: &[usize]| !finite || compared.get(l) != Some(&m.len());
            let groups: HashMap<usize, Vec<usize>> =
                members.iter().filter(|(l, m)| m.len() >= 2 && grew(l, m)).map(|(l, m)| (*l, m.clone())).collect();
            #[cfg(test)]
            super::regroup_same_tests::SKIPPED
                .set(super::regroup_same_tests::SKIPPED.get() + members.values().filter(|m| m.len() >= 2).count() - groups.len());
            compared.extend(groups.iter().map(|(l, m)| (*l, m.len())));
            for (i, l) in attach(s, &lens, &pending, &groups, cut) {
                label_of[i] = Some(l);
                members.entry(l).or_default().push(i);
            }
            pending.retain(|&i| label_of[i].is_none());
        }
        let win: Vec<usize> = pending.drain(..pending.len().min(most)).collect();
        let embs: Vec<Vec<f32>> = win.iter().map(|&i| s.loose[i].1.clone()).collect();
        let pics: Vec<Option<&str>> = win.iter().map(|&i| pic(i)).collect();
        let labels = average_linkage_apart(&embs, &pics, cut);
        for (k, &i) in win.iter().enumerate() {
            label_of[i] = Some(base + labels[k]);
            members.entry(base + labels[k]).or_default().push(i);
        }
        base += labels.iter().max().map_or(0, |m| m + 1);
    }
    (label_of, members)
}

/// Faces without a group (`faces`, indices into `s.loose`) that join a group already made
/// (`groups`: label → its faces): the one most alike on average (the rule average linkage uses),
/// when within `cut` and no picture has a face in both. Each group is taken as it was before
/// this turn, so a face's turn doesn't change what the next face is compared with. `lens`: the
/// length of each face's list of numbers.
fn attach(s: &Snapshot, lens: &[f32], faces: &[usize], groups: &HashMap<usize, Vec<usize>>, cut: f32) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if groups.is_empty() || faces.is_empty() {
        return out;
    }
    let unit = |i: usize| -> Vec<f32> {
        let n = lens[i];
        s.loose[i].1.iter().map(|x| if n > 0.0 { x / n } else { 0.0 }).collect()
    };
    let pic = |i: usize| s.pic.get(&s.loose[i].0).map(String::as_str);
    let mut by_label: Vec<(usize, &Vec<usize>)> = groups.iter().map(|(l, m)| (*l, m)).collect();
    by_label.sort_by_key(|g| g.0);
    // Sum of unit vectors: the mean cosine of a face and a set is face · sum / |set|.
    let sums: Vec<Vec<f32>> = by_label
        .iter()
        .map(|(_, m)| {
            let mut sum = vec![0f32; s.loose[m[0]].1.len()];
            for &j in *m {
                sum.iter_mut().zip(unit(j)).for_each(|(a, b)| *a += b);
            }
            sum
        })
        .collect();
    let packed = Packed::new(&sums);
    let mut pics: Vec<HashSet<&str>> = by_label.iter().map(|(_, m)| m.iter().filter_map(|&j| pic(j)).collect()).collect();
    for &i in faces {
        let u = unit(i);
        let pc = pic(i);
        let mut found: Option<(usize, f32)> = None;
        let mut look = |k: usize, dot: f32| {
            let sim = dot / by_label[k].1.len() as f32;
            if found.is_none_or(|(_, b)| sim > b) && !pc.is_some_and(|p| pics[k].contains(p)) {
                found = Some((k, sim));
            }
        };
        match packed.as_ref().filter(|p| p.fits(&u)) {
            Some(packed) => {
                for block in 0..sums.len().div_ceil(SIDE) {
                    let from = block * SIDE;
                    packed.dots(&u, block).iter().take(sums.len() - from).enumerate().for_each(|(l, dot)| look(from + l, *dot));
                }
            }
            None => sums.iter().enumerate().for_each(|(k, sum)| look(k, u.iter().zip(sum).map(|(a, b)| a * b).sum())),
        }
        if let Some((k, _)) = found.filter(|(_, sim)| 1.0 - sim <= cut) {
            if let Some(p) = pc {
                pics[k].insert(p);
            }
            out.push((i, by_label[k].0));
        }
    }
    out
}

/// (b) "Same person?" between two unnamed entries of a plan (groups of two or more, and one-face
/// entries when `singles`): every pair whose mean embeddings are at least [`Thresholds::suggest`]
/// alike, most alike first, as (entry a, entry b, similarity). An entry is its group id, or the
/// face id of a one-face entry. Measured only (card 182): nothing asks these yet.
#[cfg_attr(not(test), allow(dead_code, reason = "measured only (card 182 Rec 11): not asked yet"))]
pub fn entry_questions(s: &Snapshot, p: &Plan, t: Thresholds, singles: bool) -> Vec<(i64, i64, f32)> {
    let emb: HashMap<i64, &Vec<f32>> = s.loose.iter().map(|(id, e, _)| (*id, e)).collect();
    let mut entries: HashMap<i64, Vec<f32>> = HashMap::new();
    for (id, person, _, grp) in p {
        if person.is_some() {
            continue;
        }
        let key = match grp {
            Some(g) => *g,
            None if singles => *id,
            None => continue,
        };
        let e = emb[id];
        let m = entries.entry(key).or_insert_with(|| vec![0.0; e.len()]);
        m.iter_mut().zip(e.iter()).for_each(|(a, b)| *a += b);
    }
    // Pictures of each entry: two entries with a face in the same picture are two people.
    let mut pics: HashMap<i64, HashSet<&str>> = HashMap::new();
    for (id, person, _, grp) in p {
        if let (None, Some(pc)) = (person, s.pic.get(id)) {
            pics.entry(grp.unwrap_or(*id)).or_default().insert(pc.as_str());
        }
    }
    let mut keys: Vec<i64> = entries.keys().copied().collect();
    keys.sort_unstable();
    let mut out = Vec::new();
    for (x, a) in keys.iter().enumerate() {
        for b in &keys[x + 1..] {
            if let (Some(pa), Some(pb)) = (pics.get(a), pics.get(b))
                && !pa.is_disjoint(pb)
            {
                continue;
            }
            let sim = similarity(&entries[a], &entries[b]);
            if sim >= t.suggest {
                out.push((*a, *b, sim));
            }
        }
    }
    out.sort_by(|x, y| y.2.total_cmp(&x.2));
    out
}

/// Plan rows written per chunk: the index lock is held for one chunk at a time, so People
/// requests never wait behind a whole regroup (card 257: 72k rows in one go held it for 69 s).
pub const CHUNK: usize = 500;

/// Setting present while a chunked [`apply`] is under way: written with the first chunk, removed
/// with the last. Left behind by a crash, it makes the face worker regroup again at start, so a
/// half-written plan never stays half-written.
pub const REGROUP_UNFINISHED: &str = "regroup_unfinished";

/// What [`apply_chunks`] did.
#[derive(Debug, Default)]
pub struct Applied {
    /// Rows that really changed (rows already as planned are not written).
    pub changed: usize,
    pub chunks: usize,
    /// Longest time the index lock was held for one chunk.
    pub longest: std::time::Duration,
}

/// Writes one chunk of a plan in one transaction. Only rows that are still loose or put with a
/// person automatically (faces changed by someone since the snapshot are left alone) AND whose
/// values differ from the plan are written.
fn apply_chunk(ix: &Index, rows: &[PlanRow], first: bool, last: bool) -> rusqlite::Result<usize> {
    let c = conn(ix);
    c.execute_batch("SAVEPOINT regroup")?;
    let r = (|| {
        if first {
            set_setting(ix, REGROUP_UNFINISHED, "1")?;
        }
        // Not a face whose question was opened since the snapshot either, and never to (or offered
        // to) a person somebody said it is not, also when that was said after the plan was made. And
        // after an answer the plan didn't know of, it puts no face with anybody any more.
        super::same_faces::table(c)?;
        confirmed_table(c)?;
        let (held, asked) = (super::same_faces::HELD, super::same_faces::ASKED);
        let mut st = c.prepare_cached(&format!(
            "UPDATE faces SET person = ?2, auto = ?3, suggest = ?4, grp = ?5 WHERE id = ?1 AND (person IS NULL OR auto = 1) AND hidden IN (0, 2)
               AND (person IS NOT ?2 OR auto IS NOT ?3 OR suggest IS NOT ?4 OR grp IS NOT ?5)
               AND NOT (person IS NULL AND {held}) AND NOT {CONFIRMED_NOW}
               AND (?2 IS NULL OR person IS ?2 OR NOT {asked})
               AND NOT EXISTS (SELECT 1 FROM face_not no WHERE no.face = ?1 AND no.person IN (?2, ?4))"
        ))?;
        let mut n = 0;
        for (id, person, sug, grp) in rows {
            n += st.execute(params![id, person, person.is_some() as i64, sug, grp])?;
        }
        if last {
            c.execute("DELETE FROM settings WHERE k = ?1", [REGROUP_UNFINISHED])?;
        }
        Ok(n)
    })();
    c.execute_batch(if r.is_ok() { "RELEASE regroup" } else { "ROLLBACK TO regroup; RELEASE regroup" })?;
    r
}

/// Writes a plan in chunks of `size` rows, taking `lock` once per chunk. Every chunk is its own
/// transaction: a crash between chunks leaves each face either as it was or as planned (never
/// half a row) and [`REGROUP_UNFINISHED`] set. `stop_after` (tests) stops after that many chunks
/// as a crash would.
pub fn apply_chunks(lock: &std::sync::Mutex<Index>, plan: &Plan, size: usize, stop_after: Option<usize>) -> rusqlite::Result<Applied> {
    let mut out = Applied::default();
    let n = plan.len().div_ceil(size.max(1)).max(1);
    for (k, rows) in plan.chunks(size.max(1)).chain(plan.is_empty().then_some(&plan[..])).enumerate() {
        if stop_after == Some(k) {
            break;
        }
        let ix = lock.lock().unwrap_or_else(|e| e.into_inner());
        let t = std::time::Instant::now();
        out.changed += apply_chunk(&ix, rows, k == 0, k + 1 == n)?;
        out.longest = out.longest.max(t.elapsed());
        out.chunks += 1;
    }
    Ok(out)
}

/// Writes a whole plan in [`CHUNK`]-row chunks.
pub fn apply(lock: &std::sync::Mutex<Index>, plan: &Plan) -> rusqlite::Result<Applied> {
    apply_chunks(lock, plan, CHUNK, None)
}

/// Was a chunked regroup cut short (crash, stop)? Then the next one must run.
pub fn regroup_unfinished(ix: &Index) -> bool {
    setting(ix, REGROUP_UNFINISHED).is_some()
}

/// Whether a run looks again at a face that joined by itself before the last answer in People. Once
/// out of its person such a face never joins again ([`super::same_faces::ASKED`]), so each run can
/// only take some away: how many runs there are decides what is left.
pub(super) fn rechecks_asked(ix: &Index, model: &str, recheck: usize) -> rusqlite::Result<bool> {
    let c = conn(ix);
    super::same_faces::table(c)?;
    confirmed_table(c)?;
    let asked = super::same_faces::ASKED;
    c.query_row(
        &format!(
            "SELECT EXISTS(SELECT 1 FROM faces WHERE {asked} AND id IN (SELECT id FROM faces
               WHERE model = ?1 AND person IS NOT NULL AND auto = 1 AND hidden IN (0, 2) AND NOT {CONFIRMED_NOW} ORDER BY id DESC LIMIT ?2))"
        ),
        params![model, recheck as i64],
        |r| r.get(0),
    )
}

/// Groups all loose faces of `model` again (holding `lock` only to read and to write).
#[cfg(test)]
pub fn regroup(lock: &std::sync::Mutex<Index>, model: &str) -> rusqlite::Result<usize> {
    regroup_in(lock, model, None)
}

pub fn regroup_in(lock: &std::sync::Mutex<Index>, model: &str, active: Option<&HashSet<String>>) -> rusqlite::Result<usize> {
    regroup_sized(lock, model, active, RECHECK, MAX_GROUP)
}

/// [`regroup_in`] with its two limits ([`RECHECK`], [`MAX_GROUP`]): the tests take smaller ones.
pub(super) fn regroup_sized(
    lock: &std::sync::Mutex<Index>,
    model: &str,
    active: Option<&HashSet<String>>,
    recheck: usize,
    most: usize,
) -> rusqlite::Result<usize> {
    let snap = {
        let ix = lock.lock().unwrap_or_else(|e| e.into_inner());
        atomic(&ix, "regather", || super::same_faces::regather(ix.conn()))?;
        snapshot_window(&ix, model, active, recheck)?
    };
    let p = plan_turns(&snap, thresholds(model), Tuning::default(), most);
    apply(lock, &p)?;
    Ok(p.len())
}
