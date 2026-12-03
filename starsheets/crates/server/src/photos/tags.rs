//! AI tags: words a model suggests for what a picture shows ("dog", "beach"), and the picture's
//! fingerprint they come from. This file is the storage and the settings; the worker step that
//! fills the tables is tag_worker.rs (it runs after faces, never alongside).
//!
//! - **Apart from people's labels.** AI tags live only in the index. They are never written to a
//!   picture or its sidecar and never mixed into the labels someone typed.
//! - **Keyed by content**, like faces: `thumb` is the picture's thumbnail key, so a moved or
//!   renamed picture keeps its tags and fingerprint.
//! - **Fingerprints are kept** (`ai_fingerprints`, [`FINGERPRINT_LEN`] numbers, 4 bytes each): a
//!   better word list re-tags every picture without looking at it again, and search by meaning
//!   later needs no second scan.
//! - **Removed stays removed** ([`remove`], `ai_tags_removed`): a wrong tag someone took off a
//!   picture is not brought back by a re-scan or another model.
//! - **Off until the owner turns it on** (setting `ai_tags`), with the model size the owner picked
//!   (setting `ai_tags_model`, see [`MODELS`]).
use rusqlite::{OptionalExtension, params};

use super::Photos;
use super::faces;
use super::index::Index;

/// The AI tags tables (index schema version 8).
pub const SCHEMA_V8: &str = "BEGIN;
    -- A word the model suggests for a picture, with its score.
    CREATE TABLE IF NOT EXISTS ai_tags(
        thumb TEXT NOT NULL, word TEXT NOT NULL, score REAL NOT NULL, model TEXT NOT NULL,
        PRIMARY KEY(thumb, model, word)
    );
    CREATE INDEX IF NOT EXISTS ai_tags_word ON ai_tags(word);
    -- Pictures a model has looked at (with or without tags): the worker's progress. `version` is
    -- the tagging version (word list and cut-off) the tags were made with.
    CREATE TABLE IF NOT EXISTS ai_tags_done(thumb TEXT NOT NULL, model TEXT NOT NULL, version INTEGER NOT NULL, PRIMARY KEY(thumb, model));
    -- A tag someone took off a picture: never suggested for it again, by any model.
    CREATE TABLE IF NOT EXISTS ai_tags_removed(thumb TEXT NOT NULL, word TEXT NOT NULL, PRIMARY KEY(thumb, word));
    -- The picture's fingerprint: 768 little-endian f32, unit length.
    CREATE TABLE IF NOT EXISTS ai_fingerprints(thumb TEXT NOT NULL, model TEXT NOT NULL, emb BLOB NOT NULL, PRIMARY KEY(thumb, model));
    PRAGMA user_version = 8;
    COMMIT;";

/// The numbers in a picture's fingerprint (SigLIP 2 Base `pooler_output`).
pub const FINGERPRINT_LEN: usize = 768;

/// The lowest score a tag is kept at: the cosine similarity between the picture's fingerprint and
/// the word's. Measured in the trial (docs: card 31, 37 pictures, standard model): 0.10 kept 105
/// tags, 79% of them right. To be tuned on more pictures; change it here and raise
/// [`TAGS_VERSION`].
pub const TAG_CUTOFF: f32 = 0.10;

/// The most tags one picture gets.
pub const MAX_TAGS: usize = 5;

/// The tagging version, kept per picture in `ai_tags_done.version`. Raise it when the word list,
/// [`TAG_CUTOFF`] or [`MAX_TAGS`] change: pictures done with an older one are tagged again from
/// their stored fingerprint.
pub const TAGS_VERSION: i64 = 1;

/// The model sizes the owner can pick: the setting's value and the registry name (ml.rs
/// `REGISTRY`). The first is the default.
pub const MODELS: [(&str, &str); 2] = [("standard", "siglip2-standard"), ("light", "siglip2-light")];

/// The registry name for a model setting; anything unknown is the default.
pub fn model_name(setting: Option<&str>) -> &'static str {
    MODELS.iter().find(|(k, _)| Some(*k) == setting).unwrap_or(&MODELS[0]).1
}

/// Whether AI tags are on (off until the owner turns them on).
pub fn on(ix: &Index) -> bool {
    faces::setting(ix, "ai_tags").as_deref() == Some("on")
}

pub fn set_on(ix: &Index, on: bool) -> rusqlite::Result<()> {
    faces::set_setting(ix, "ai_tags", if on { "on" } else { "off" })
}

/// Picks the model size ("standard" or "light"). `false`: no such size, nothing changed.
pub fn set_model(ix: &Index, size: &str) -> rusqlite::Result<bool> {
    if !MODELS.iter().any(|(k, _)| *k == size) {
        return Ok(false);
    }
    faces::set_setting(ix, "ai_tags_model", size)?;
    Ok(true)
}

impl Photos {
    /// Whether AI tags are on.
    pub fn tags_on(&self) -> bool {
        self.with_db(on)
    }

    /// Whether the owner has picked a model (card 110): nothing is downloaded until they have.
    /// A model already in the models folder counts as picked, so servers set up before this keep
    /// working.
    pub fn tags_model_chosen(&self) -> bool {
        self.with_db(|ix| faces::setting(ix, "ai_tags_model")).is_some() || self.missing_models(super::ml::Purpose::Tags).is_empty()
    }

    /// The tags model in use, as the registry names it ("siglip2-standard" or "siglip2-light").
    pub fn tags_model(&self) -> &'static str {
        model_name(self.with_db(|ix| faces::setting(ix, "ai_tags_model")).as_deref())
    }
}

/// The tags to keep from a picture's scores (word, cosine similarity): those at or over
/// [`TAG_CUTOFF`], best first, at most [`MAX_TAGS`].
pub fn pick(scores: &[(&str, f32)]) -> Vec<(String, f32)> {
    let mut v: Vec<(String, f32)> = scores.iter().filter(|(_, s)| s.is_finite() && *s >= TAG_CUTOFF).map(|(w, s)| (w.to_string(), *s)).collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v.truncate(MAX_TAGS);
    v
}

/// Keeps what `model` made of thumbnail `thumb`: its fingerprint and tags (replacing that model's
/// earlier ones), and marks the picture done. Tags someone removed from the picture are left out.
pub fn keep(ix: &Index, thumb: &str, model: &str, emb: &[f32], tags: &[(String, f32)]) -> rusqlite::Result<()> {
    if emb.len() != FINGERPRINT_LEN {
        return Err(rusqlite::Error::ToSqlConversionFailure(format!("a fingerprint is {FINGERPRINT_LEN} numbers, not {}", emb.len()).into()));
    }
    let c = ix.conn();
    c.execute_batch("SAVEPOINT tags_keep")?;
    let r = (|| {
        c.execute(
            "INSERT INTO ai_fingerprints(thumb, model, emb) VALUES(?1, ?2, ?3) ON CONFLICT(thumb, model) DO UPDATE SET emb = excluded.emb",
            params![thumb, model, faces::emb_to_blob(emb)],
        )?;
        retag_in(ix, thumb, model, tags)
    })();
    c.execute_batch(if r.is_ok() { "RELEASE tags_keep" } else { "ROLLBACK TO tags_keep; RELEASE tags_keep" })?;
    r
}

/// Replaces `model`'s tags for a picture (its fingerprint stays) and marks it done at
/// [`TAGS_VERSION`]: tagging again from the stored fingerprint after the word list changed.
pub fn retag(ix: &Index, thumb: &str, model: &str, tags: &[(String, f32)]) -> rusqlite::Result<()> {
    let c = ix.conn();
    c.execute_batch("SAVEPOINT tags_retag")?;
    let r = retag_in(ix, thumb, model, tags);
    c.execute_batch(if r.is_ok() { "RELEASE tags_retag" } else { "ROLLBACK TO tags_retag; RELEASE tags_retag" })?;
    r
}

fn retag_in(ix: &Index, thumb: &str, model: &str, tags: &[(String, f32)]) -> rusqlite::Result<()> {
    let c = ix.conn();
    c.execute("DELETE FROM ai_tags WHERE thumb = ?1 AND model = ?2", params![thumb, model])?;
    let mut add = c.prepare_cached(
        "INSERT OR REPLACE INTO ai_tags(thumb, word, score, model)
         SELECT ?1, ?2, ?3, ?4 WHERE NOT EXISTS (SELECT 1 FROM ai_tags_removed WHERE thumb = ?1 AND word = ?2)",
    )?;
    for (word, score) in tags {
        add.execute(params![thumb, word, score, model])?;
    }
    c.execute(
        "INSERT INTO ai_tags_done(thumb, model, version) VALUES(?1, ?2, ?3) ON CONFLICT(thumb, model) DO UPDATE SET version = excluded.version",
        params![thumb, model, TAGS_VERSION],
    )?;
    Ok(())
}

/// The tagging version `model` did a picture at, or `None`: not looked at yet.
#[cfg_attr(not(test), allow(dead_code))]
pub fn done(ix: &Index, thumb: &str, model: &str) -> rusqlite::Result<Option<i64>> {
    ix.conn().query_row("SELECT version FROM ai_tags_done WHERE thumb = ?1 AND model = ?2", params![thumb, model], |r| r.get(0)).optional()
}

/// A picture's AI tags from `model`, best first.
pub fn tags_of(ix: &Index, thumb: &str, model: &str) -> rusqlite::Result<Vec<(String, f32)>> {
    let mut st = ix.conn().prepare_cached("SELECT word, score FROM ai_tags WHERE thumb = ?1 AND model = ?2 ORDER BY score DESC, word")?;
    st.query_map(params![thumb, model], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
}

/// A picture's fingerprint from `model`.
pub fn fingerprint(ix: &Index, thumb: &str, model: &str) -> rusqlite::Result<Option<Vec<f32>>> {
    let b: Option<Vec<u8>> =
        ix.conn().query_row("SELECT emb FROM ai_fingerprints WHERE thumb = ?1 AND model = ?2", params![thumb, model], |r| r.get(0)).optional()?;
    Ok(b.map(|b| faces::blob_to_emb(&b)))
}

/// Takes a wrong tag off a picture, for good: every model's copy goes and it is never suggested
/// for that picture again.
pub fn remove(ix: &Index, thumb: &str, word: &str) -> rusqlite::Result<()> {
    let c = ix.conn();
    c.execute("INSERT OR IGNORE INTO ai_tags_removed(thumb, word) VALUES(?1, ?2)", params![thumb, word])?;
    c.execute("DELETE FROM ai_tags WHERE thumb = ?1 AND word = ?2", params![thumb, word])?;
    Ok(())
}

/// (pictures `model` has looked at, all ready pictures, tags given) for the progress line.
/// How many of `thumbs` have their AI tags done at the current [`TAGS_VERSION`] for `model`.
pub fn done_in(ix: &Index, model: &str, thumbs: &std::collections::HashSet<String>) -> u64 {
    let c = ix.conn();
    let Ok(mut st) = c.prepare("SELECT thumb FROM ai_tags_done WHERE model = ?1 AND version >= ?2") else { return 0 };
    let Ok(rows) = st.query_map(params![model, TAGS_VERSION], |r| r.get::<_, String>(0)) else { return 0 };
    rows.flatten().filter(|t| thumbs.contains(t)).count() as u64
}

pub fn progress(ix: &Index, model: &str) -> (u64, u64, u64) {
    let c = ix.conn();
    let q = |sql: &str, args: &[&dyn rusqlite::ToSql]| -> u64 { c.query_row(sql, args, |r| r.get::<_, i64>(0)).unwrap_or(0) as u64 };
    let all = q("SELECT COUNT(DISTINCT COALESCE(thumb, hash)) FROM photos WHERE state = 1", &[]);
    let done = q("SELECT COUNT(*) FROM ai_tags_done WHERE model = ?1 AND version >= ?2", &[&model, &TAGS_VERSION]);
    let tags = q("SELECT COUNT(*) FROM ai_tags WHERE model = ?1", &[&model]);
    (done.min(all), all, tags)
}

/// The AI tag words of the pictures whose thumbnail keys start with the given 16-character tags
/// (the `v` of the picture lists), best first.
pub fn words_by_tag<'a>(ix: &Index, model: &str, want: impl Iterator<Item = &'a str>) -> std::collections::HashMap<String, Vec<String>> {
    let mut out = std::collections::HashMap::new();
    let Ok(mut st) = ix.conn().prepare_cached("SELECT word FROM ai_tags WHERE thumb >= ?1 AND thumb < ?2 AND model = ?3 ORDER BY score DESC, word")
    else {
        return out;
    };
    for t in want {
        if t.is_empty() || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        // Keys are lowercase hex: every key that starts with `t` lies between `t` and `t` + "g".
        let words: Vec<String> =
            st.query_map(params![t, format!("{t}g"), model], |r| r.get(0)).map(|rows| rows.filter_map(Result::ok).collect()).unwrap_or_default();
        if !words.is_empty() {
            out.insert(t.to_string(), words);
        }
    }
    out
}
