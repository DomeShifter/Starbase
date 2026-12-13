//! The AI tags worker step: makes a picture's fingerprint with the picture model and compares it
//! with the fingerprints of a list of words, keeping the best matches as the picture's AI tags
//! (storage and cut-off: tags.rs).
//!
//! - **Only when the owner turned AI tags on** (setting `ai_tags`).
//! - **One slow thread, shared with faces.** The step runs on the face worker's thread when faces
//!   have nothing to do, so the two never run side by side, with the same low priority and thread
//!   cap (`STARBASE_ML_THREADS`). The face models are unloaded before the picture model is loaded,
//!   and the picture model is unloaded when the step ends.
//! - **Can stop and carry on.** Every picture is marked done as soon as it is tagged; the step
//!   gives way to new thumbnails, to face work and to the server stopping.
//! - **A picture is looked at once.** Its fingerprint is kept, so a picture marked at an older
//!   [`TAGS_VERSION`] is tagged again from the stored fingerprint, without the model.
//! - **The word file** ([`Words`]) is not part of the program. It is fetched once into the models
//!   folder (`tag_words.bin`) from this project's release ([`WORDS_URL`]) and must have the
//!   pinned SHA-256 ([`WORDS_SHA256`]). `STARBASE_TAGS_WORDS` names another file instead: a path
//!   (a checksum is optional) or an `https://` address (`STARBASE_TAGS_WORDS_SHA256` required).
//!   Without a word file the step says so once and does nothing.
#![cfg_attr(not(feature = "ml"), allow(dead_code))]

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::Photos;
use super::index::Index;
use super::ml::{self, Purpose};
use super::tags::{self, FINGERPRINT_LEN, TAGS_VERSION};

/// The word file's name in the models folder.
pub const WORDS_FILE: &str = "tag_words.bin";
/// Where the word file comes from unless `STARBASE_TAGS_WORDS` names another: an asset of one
/// release of this project, made by `scripts/photos-models/convert_siglip2.py`.
pub const WORDS_URL: &str = "https://github.com/DomeShifter/Starbase/releases/download/models-2026-11/tag_words.bin";
/// The SHA-256 (hex) of the file at [`WORDS_URL`]. A new word file gets a new address and
/// checksum here, and a higher [`TAGS_VERSION`] so pictures are tagged again.
pub const WORDS_SHA256: &str = "2f4777f7c2f7d046ac9d13e36eb08cda954009371168e78f1f732783a7fd0545";
/// The first word of a word file's header line.
pub const WORDS_MAGIC: &str = "starbase-tag-words";
/// The biggest word file read or fetched.
pub const WORDS_MAX_BYTES: u64 = 64 << 20;
/// The most words in a word file.
pub const WORDS_MAX: usize = 20_000;
/// The picture model's input is a square of this many pixels.
pub const SIZE: u32 = 256;
/// Pictures taken from the index at a time.
const BATCH: usize = 16;
/// A failed fetch of the word file is tried again after this long.
const RETRY: Duration = Duration::from_secs(3600);

/// Where the word file comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WordsSource {
    /// A path, or an `https://` address fetched once into the models folder. `None`: the models
    /// folder's [`WORDS_FILE`].
    pub at: Option<String>,
    /// The SHA-256 (lower-case hex) the file must have.
    pub sha256: Option<String>,
}

impl WordsSource {
    pub fn from_env() -> WordsSource {
        let var = |k: &str| std::env::var(k).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let at = var("STARBASE_TAGS_WORDS");
        // The pinned checksum belongs to our own file only: another file brings its own.
        let pinned = at.is_none().then(|| WORDS_SHA256.to_string());
        WordsSource { at, sha256: var("STARBASE_TAGS_WORDS_SHA256").map(|s| s.to_ascii_lowercase()).or(pinned) }
    }

    /// The address to fetch the file from: ours ([`WORDS_URL`]) unless another file is named,
    /// which is fetched only when it is an address.
    pub fn url(&self) -> Option<&str> {
        match self.at.as_deref() {
            Some(a) => Some(a).filter(|a| a.contains("://")),
            None => Some(WORDS_URL),
        }
    }

    /// The file on disk (`models`: the models folder).
    pub fn path(&self, models: &Path) -> PathBuf {
        match &self.at {
            Some(a) if self.url().is_none() => PathBuf::from(a),
            _ => models.join(WORDS_FILE),
        }
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The word list and each word's fingerprint (unit length).
///
/// The file: a header line `starbase-tag-words 1 <words> <numbers per word>`, then one word per
/// line, then every word's fingerprint in the same order as little-endian 32-bit floats.
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    words: Vec<String>,
    /// `words.len()` rows of [`FINGERPRINT_LEN`] numbers.
    embs: Vec<f32>,
}

impl Words {
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.words.len()
    }

    pub fn parse(bytes: &[u8]) -> Result<Words, String> {
        fn line(rest: &[u8]) -> Result<(&str, &[u8]), String> {
            let nl = rest.iter().position(|b| *b == b'\n').ok_or("it is cut short")?;
            let s = std::str::from_utf8(&rest[..nl]).map_err(|_| "it isn't text where words are expected")?;
            Ok((s.trim(), &rest[nl + 1..]))
        }
        let (head, mut rest) = line(bytes)?;
        let mut it = head.split(' ');
        if it.next() != Some(WORDS_MAGIC) || it.next() != Some("1") {
            return Err("it isn't a Starbase word file (version 1)".into());
        }
        let mut number = || it.next().and_then(|n| n.parse::<usize>().ok()).ok_or("its header line is wrong");
        let (count, dim) = (number()?, number()?);
        if dim != FINGERPRINT_LEN {
            return Err(format!("its fingerprints are {dim} numbers long, not {FINGERPRINT_LEN}"));
        }
        if count == 0 || count > WORDS_MAX {
            return Err(format!("it has {count} words (1 to {WORDS_MAX} allowed)"));
        }
        let mut words = Vec::with_capacity(count);
        for _ in 0..count {
            let (w, after) = line(rest)?;
            if w.is_empty() || w.len() > 64 {
                return Err("it has an empty or over-long word".into());
            }
            words.push(w.to_string());
            rest = after;
        }
        if rest.len() != count * dim * 4 {
            return Err("its fingerprints don't match its word count".into());
        }
        let mut embs: Vec<f32> = rest.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        for row in embs.chunks_exact_mut(dim) {
            if !unit(row) {
                return Err("one of its fingerprints is empty or not a number".into());
            }
        }
        Ok(Words { words, embs })
    }

    /// Reads and checks the word file. An error says why there are no words (the file is not
    /// there, too big, not the expected one, or broken).
    pub fn load(src: &WordsSource, models: &Path) -> Result<Words, String> {
        let path = src.path(models);
        let len = std::fs::metadata(&path).map_err(|_| format!("The word file for AI tags isn't there yet ({}).", path.display()))?.len();
        if len > WORDS_MAX_BYTES {
            return Err(format!("The word file {} is too big.", path.display()));
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("Couldn't read the word file {}: {e}", path.display()))?;
        if let Some(want) = &src.sha256
            && sha256_hex(&bytes) != *want
        {
            return Err(format!("The word file {} isn't the expected one (SHA-256 checksum differs), so it isn't used.", path.display()));
        }
        Words::parse(&bytes).map_err(|e| format!("The word file {} can't be used: {e}.", path.display()))
    }

    /// The tags for a picture's fingerprint (unit length): each word's cosine similarity, then
    /// The first `n` words and their fingerprints (the text model's load check, describe.rs).
    pub fn first(&self, n: usize) -> Vec<(&str, &[f32])> {
        self.words.iter().map(String::as_str).zip(self.embs.as_chunks::<FINGERPRINT_LEN>().0.iter().map(|e| e.as_slice())).take(n).collect()
    }
    /// the cut-off ([`tags::pick`]).
    pub fn tags(&self, emb: &[f32]) -> Vec<(String, f32)> {
        let scores: Vec<(&str, f32)> = self
            .words
            .iter()
            .zip(self.embs.as_chunks::<FINGERPRINT_LEN>().0)
            .map(|(w, e)| (w.as_str(), e.iter().zip(emb).map(|(a, b)| a * b).sum()))
            .collect();
        tags::pick(&scores)
    }
}

/// Scales `v` to unit length; `false` when it can't be (all zero, or not a number).
fn unit(v: &mut [f32]) -> bool {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !n.is_finite() || n == 0.0 {
        return false;
    }
    v.iter_mut().for_each(|x| *x /= n);
    true
}

/// The picture model: a picture in, its fingerprint out.
pub trait Tagger: Send {
    fn fingerprint(&mut self, img: &image::RgbImage) -> Result<Vec<f32>, String>;
}

/// The picture model's input: the picture squeezed to [`SIZE`]×[`SIZE`], as red, green and blue
/// planes of numbers from -1 to 1.
pub fn siglip_input(img: &image::RgbImage) -> Vec<f32> {
    let n = SIZE as usize;
    let small = image::imageops::resize(img, SIZE, SIZE, image::imageops::FilterType::Triangle);
    let mut data = vec![0f32; 3 * n * n];
    for (x, y, px) in small.enumerate_pixels() {
        for c in 0..3 {
            data[c * n * n + y as usize * n + x as usize] = (px[c] as f32 / 255.0 - 0.5) / 0.5;
        }
    }
    data
}

/// The fingerprint of a thumbnail (JPEG/PNG bytes).
pub fn look(eng: &mut dyn Tagger, bytes: &[u8]) -> Result<Vec<f32>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?.to_rgb8();
    eng.fingerprint(&img)
}

/// Where [`todo_after`] stopped: the last picture it looked at, in the order newest first
/// (`taken` descending, pictures with no date last, then `id` descending).
#[derive(Clone, Debug, PartialEq)]
pub struct After {
    taken: Option<String>,
    id: i64,
}

/// The next thumbnails to tag for `model`: ready pictures not done at this [`TAGS_VERSION`],
/// newest first, whose path `allow` lets through.
pub fn todo(ix: &Index, model: &str, n: usize, allow: &dyn Fn(&str) -> bool) -> rusqlite::Result<Vec<String>> {
    Ok(todo_after(ix, model, n, allow, None)?.0)
}

/// The next batch, continuing from `cursor`; when that runs dry, one look from the top catches
/// pictures added or let through since. Moves `cursor` on.
pub fn todo_next(ix: &Index, model: &str, n: usize, allow: &dyn Fn(&str) -> bool, cursor: &mut Option<After>) -> rusqlite::Result<Vec<String>> {
    let (mut got, mut at) = todo_after(ix, model, n, allow, cursor.as_ref())?;
    if got.is_empty() && cursor.is_some() {
        (got, at) = todo_after(ix, model, n, allow, None)?;
    }
    *cursor = at;
    Ok(got)
}

/// [`todo`] starting after `after` (the cursor an earlier call returned), plus the cursor to
/// pass to the next call. Seeks in the `photos_taken` index instead of sorting the whole table,
/// so a long run costs the library once, not once per batch of [`BATCH`].
pub fn todo_after(
    ix: &Index,
    model: &str,
    n: usize,
    allow: &dyn Fn(&str) -> bool,
    after: Option<&After>,
) -> rusqlite::Result<(Vec<String>, Option<After>)> {
    use rusqlite::types::Value;
    let sql = |cond: &str, order: &str| {
        format!(
            "SELECT COALESCE(p.thumb, p.hash), p.path, p.taken, p.id FROM photos p INDEXED BY photos_taken
             WHERE p.state = 1 AND COALESCE(p.thumb, p.hash) IS NOT NULL {cond}
               AND NOT EXISTS (SELECT 1 FROM ai_tags_done d WHERE d.thumb = COALESCE(p.thumb, p.hash) AND d.model = ?1 AND d.version >= ?2)
             ORDER BY {order}"
        )
    };
    let (mut seen, mut out, mut last) = (HashSet::new(), Vec::new(), after.cloned());
    // Dated pictures first (newest first), then the undated ones.
    let dated = after.is_none_or(|a| a.taken.is_some());
    let phases: [(String, Vec<Value>); 2] = [
        match after.filter(|_| dated) {
            Some(a) => (
                sql("AND p.taken IS NOT NULL AND (p.taken, p.id) < (?3, ?4)", "p.taken DESC, p.id DESC"),
                vec![Value::Text(a.taken.clone().unwrap_or_default()), Value::Integer(a.id)],
            ),
            None => (sql("AND p.taken IS NOT NULL", "p.taken DESC, p.id DESC"), vec![]),
        },
        match after.filter(|a| a.taken.is_none()) {
            Some(a) => (sql("AND p.taken IS NULL AND p.id < ?3", "p.id DESC"), vec![Value::Integer(a.id)]),
            None => (sql("AND p.taken IS NULL", "p.id DESC"), vec![]),
        },
    ];
    for (i, (q, extra)) in phases.iter().enumerate() {
        if i == 0 && !dated {
            continue;
        }
        let mut st = ix.conn().prepare_cached(q)?;
        let mut args = vec![Value::Text(model.to_string()), Value::Integer(TAGS_VERSION)];
        args.extend(extra.iter().cloned());
        let mut rows = st.query(rusqlite::params_from_iter(args))?;
        while out.len() < n {
            let Some(r) = rows.next()? else { break };
            let (thumb, path, taken, id): (String, String, Option<String>, i64) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
            last = Some(After { taken, id });
            if allow(&path) && seen.insert(thumb.clone()) {
                out.push(thumb);
            }
        }
        if out.len() >= n {
            break;
        }
    }
    Ok((out, last))
}

/// Whether tagging `thumb` needs the model (no fingerprint of it is stored yet).
pub fn needs_model(ix: &Index, thumb: &str, model: &str) -> bool {
    !matches!(tags::fingerprint(ix, thumb, model), Ok(Some(e)) if e.len() == FINGERPRINT_LEN)
}

/// Tags one picture and marks it done. With a stored fingerprint only the words are compared
/// again; otherwise `look` makes the fingerprint (`Ok(None)`: the thumbnail is gone). A picture
/// that can't be looked at is marked done with no tags, and why is returned to be shown.
pub fn tag_thumb(
    db: &Mutex<Index>,
    thumb: &str,
    model: &str,
    words: &Words,
    look: impl FnOnce() -> Result<Option<Vec<f32>>, String>,
) -> rusqlite::Result<Option<String>> {
    // The index is not held while the model runs.
    let ix = || db.lock().unwrap_or_else(|e| e.into_inner());
    let stored = tags::fingerprint(&ix(), thumb, model)?;
    if let Some(emb) = stored.filter(|e| e.len() == FINGERPRINT_LEN) {
        tags::retag(&ix(), thumb, model, &words.tags(&emb))?;
        return Ok(None);
    }
    let why = match look() {
        Ok(Some(mut emb)) => {
            if emb.len() == FINGERPRINT_LEN && unit(&mut emb) {
                tags::keep(&ix(), thumb, model, &emb, &words.tags(&emb))?;
                return Ok(None);
            }
            Some(format!("the model gave {} numbers that can't be a fingerprint", emb.len()))
        }
        Ok(None) => None,
        Err(e) => Some(e),
    };
    tags::retag(&ix(), thumb, model, &[])?;
    Ok(why)
}

/// The tags step's state, shared with the HTTP side.
#[derive(Default)]
pub struct TagState {
    note: Mutex<String>,
    /// The reason it can't work was logged: it is not logged again until it has worked.
    told: AtomicBool,
    /// When fetching the word file last failed, and why.
    failed: Mutex<Option<(Instant, String)>>,
    /// When the picture model's download was last started (tried again after [`RETRY`]).
    model_tried: Mutex<Option<Instant>>,
}

impl TagState {
    fn say(&self, s: impl Into<String>) {
        *self.note.lock().unwrap_or_else(|e| e.into_inner()) = s.into();
    }

    /// What the step is doing, or why it can't.
    pub fn note(&self) -> String {
        self.note.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The step can't work: noted, and logged once.
    pub(super) fn stuck(&self, why: impl Into<String>) {
        let why = why.into();
        if !self.told.swap(true, Ordering::Relaxed) {
            eprintln!("tags: {why}");
        }
        self.say(why);
    }

    /// Whether the reason it can't work has been logged.
    #[cfg(test)]
    pub fn told(&self) -> bool {
        self.told.load(Ordering::Relaxed)
    }
}

/// Fetches the word file from `url` into `dest`: at most [`WORDS_MAX_BYTES`], kept only when its
/// SHA-256 is `sha256`.
fn fetch_words(url: &str, sha256: &str, dest: &Path) -> Result<(), String> {
    use std::io::Read;
    let resp = ml::agent(Duration::from_secs(300)).get(url).call().map_err(|e| format!("Couldn't download the word file for AI tags: {e}"))?;
    let mut body = resp.into_body();
    let mut bytes = Vec::new();
    body.with_config().limit(WORDS_MAX_BYTES).reader().read_to_end(&mut bytes).map_err(|e| format!("The word file download broke off: {e}"))?;
    if sha256_hex(&bytes) != sha256 {
        return Err("The downloaded word file isn't the expected one (SHA-256 checksum differs), so it wasn't kept.".into());
    }
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't make the models folder {}: {e}", dir.display()))?;
    }
    let part = dest.with_extension("bin.part");
    std::fs::write(&part, &bytes)
        .and_then(|_| std::fs::rename(&part, dest))
        .map_err(|e| format!("Couldn't save the word file {}: {e}", dest.display()))
}

impl Photos {
    /// The words to tag with, fetching the file first when it comes from an address and is not
    /// here yet, or is our own file from an older version (a failed fetch is tried again after
    /// [`RETRY`]).
    pub(super) fn tag_words(&self) -> Result<Words, String> {
        let (src, dir) = (WordsSource::from_env(), self.models_dir());
        let path = src.path(&dir);
        // Our own file from an older version (another checksum) is fetched again.
        let old = src.at.is_none() && src.sha256.as_ref().is_some_and(|want| std::fs::read(&path).is_ok_and(|b| sha256_hex(&b) != *want));
        if let Some(url) = src.url().filter(|_| old || !path.is_file()) {
            let mut failed = self.ml.tags.failed.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((_, why)) = failed.as_ref().filter(|(at, _)| at.elapsed() < RETRY) {
                return Err(why.clone());
            }
            let got = match (url.starts_with("https://"), &src.sha256) {
                (false, _) => Err("STARBASE_TAGS_WORDS must be a file path or an https:// address.".to_string()),
                (true, None) => {
                    Err("STARBASE_TAGS_WORDS is a web address, so STARBASE_TAGS_WORDS_SHA256 must give the file's SHA-256 checksum.".to_string())
                }
                (true, Some(sha)) => fetch_words(url, sha, &path),
            };
            if let Err(why) = got {
                *failed = Some((Instant::now(), why.clone()));
                return Err(why);
            }
            *failed = None;
        }
        Words::load(&src, &dir)
    }

    /// Which pictures may be tagged: with per-user libraries, only pictures inside their owner's
    /// Photos folder (as for faces).
    fn tags_allow(&self) -> impl Fn(&str) -> bool {
        let libraries: HashMap<String, Vec<crate::mounts::Root>> = if self.store.spaces {
            crate::auth::users(&self.store)
                .into_iter()
                .filter_map(|user| {
                    let scope = crate::mounts::photo_scope(&self.store, &user)?;
                    Some((user.username, scope))
                })
                .collect()
        } else {
            HashMap::new()
        };
        move |path: &str| libraries.is_empty() || Self::library_allows(path, libraries.get(crate::store::space_of(path)).map(Vec::as_slice))
    }

    /// Test hook (card 342, `testkit::settle`): the tag worker has pictures it will tag (tags on,
    /// model file present, something due). False with no model, where the worker never starts.
    #[cfg(test)]
    pub(super) fn tags_waiting(&self) -> bool {
        if !self.tags_on() || !self.missing_models(Purpose::Tags).is_empty() {
            return false;
        }
        let model = self.tags_model();
        let allow = self.tags_allow();
        self.with_db(|ix| todo(ix, model, 1, &allow)).is_ok_and(|v| !v.is_empty())
    }

    /// AI tags are on, a model is picked (card 110) and its file isn't in the models folder: the
    /// owner's go-ahead to download it (the worker below, and at once on the switch, card 203).
    pub(super) fn tag_model_wanted(&self) -> bool {
        self.tags_on() && self.tags_model_chosen() && !self.missing_models(Purpose::Tags).is_empty()
    }

    /// AI tags are on and their picture model isn't in the models folder: starts its download
    /// (the pinned release file, size and SHA-256 checked, like the word file). Turning AI tags
    /// on AND picking a model (card 110) is the owner's go-ahead for this outgoing request. A download that failed is started
    /// again after [`RETRY`], not in a loop.
    pub(super) fn fetch_tag_model(self: &std::sync::Arc<Self>) {
        if !self.tag_model_wanted() {
            return;
        }
        let mut tried = self.ml.tags.model_tried.lock().unwrap_or_else(|e| e.into_inner());
        if tried.is_some_and(|at| at.elapsed() < RETRY) {
            return;
        }
        // Another download running, or a file that must be copied by hand: `tag_step` says why.
        if self.clone().fetch_models(Purpose::Tags).is_ok() {
            *tried = Some(Instant::now());
            eprintln!("tags: downloading the picture model ({}).", self.tags_model());
        }
    }

    /// The AI tags step of the worker thread: tags pictures until none are left or something
    /// else is due (new thumbnails, face work, the server stopping, AI tags turned off). Returns
    /// whether it tagged anything, so the caller looks again instead of sleeping.
    ///
    /// `face_engine` is unloaded before the picture model is loaded: the two are never in memory
    /// together. The picture model is dropped when the step returns.
    pub(super) fn tag_step(&self, face_engine: &mut Option<Box<dyn ml::Engine>>) -> bool {
        let t = &self.ml.tags;
        if !self.tags_on() {
            t.say("Off.");
            return false;
        }
        // Thumbnails first, as for faces.
        if self.queued() != (0, 0) {
            return false;
        }
        let model = self.tags_model();
        let allow = self.tags_allow();
        // Each batch continues where the last stopped (see `todo_next`).
        let cursor = std::cell::RefCell::new(None::<After>);
        let next = || self.with_db(|ix| todo_next(ix, model, BATCH, &allow, &mut cursor.borrow_mut())).unwrap_or_default();
        let mut batch = next();
        if batch.is_empty() {
            t.say("Up to date.");
            return false;
        }
        let words = match self.tag_words() {
            Ok(w) => w,
            Err(why) => {
                t.stuck(why);
                return false;
            }
        };
        if let Some(m) = self.missing_models(Purpose::Tags).first() {
            let d = self.ml.dl.lock().unwrap_or_else(|e| e.into_inner());
            if d.busy {
                t.say(format!("Downloading the picture model ({} of {} MB).", d.got >> 20, d.total >> 20));
                return false;
            }
            if let Some(e) = &d.error {
                t.stuck(format!("The picture model couldn't be downloaded: {e}"));
                return false;
            }
            drop(d);
            t.stuck(format!("Model file missing in {}: {} ({}, {}, from {}).", self.models_dir().display(), m.file, m.what, m.licence, m.url));
            return false;
        }
        let mut tagger: Option<Box<dyn Tagger>> = None;
        let mut did = false;
        loop {
            for thumb in &batch {
                let faces_due = || self.faces_on() && self.ml.dirty.load(Ordering::Relaxed);
                if self.stopped() || !self.tags_on() || self.queued() != (0, 0) || faces_due() {
                    return did;
                }
                if tagger.is_none() && self.with_db(|ix| needs_model(ix, thumb, model)) {
                    *face_engine = None;
                    match load_tagger(&self.models_dir(), model, self.ml.cfg.threads) {
                        Ok(e) => tagger = Some(e),
                        Err(why) => {
                            t.stuck(why);
                            return false;
                        }
                    }
                }
                let see = || {
                    // No thumbnail (cleared from the cache): done with no tags, like faces.
                    let Some(bytes) = self.thumb_file(thumb, 1024).and_then(|(p, _)| std::fs::read(p).ok()) else { return Ok(None) };
                    let Some(eng) = tagger.as_mut() else { return Err("the picture model isn't loaded".to_string()) };
                    look(eng.as_mut(), &bytes).map(Some)
                };
                match tag_thumb(self.db_lock(), thumb, model, &words, see) {
                    Ok(None) => {
                        t.told.store(false, Ordering::Relaxed);
                        t.say("Suggesting tags.");
                        self.ml.bg.finished(super::progress::Kind::Tags);
                    }
                    // Shown, not swallowed (a silent error would look like "nothing to tag").
                    Ok(Some(why)) => {
                        eprintln!("tags: {thumb}: {why}");
                        t.say(format!("Couldn't suggest tags for a photo: {why}"));
                    }
                    // The picture couldn't be marked done: stop, or the same one comes round for ever.
                    Err(e) => {
                        t.stuck(format!("Couldn't save AI tags in the photo index: {e}"));
                        return false;
                    }
                }
                did = true;
            }
            batch = next();
            if batch.is_empty() {
                t.say("Up to date.");
                return did;
            }
        }
    }
}

#[cfg(not(feature = "ml"))]
fn load_tagger(_dir: &Path, _model: &str, _threads: usize) -> Result<Box<dyn Tagger>, String> {
    Err("This server was built without the `ml` feature: AI tags can't be made.".into())
}

#[cfg(feature = "ml")]
fn load_tagger(dir: &Path, model: &str, threads: usize) -> Result<Box<dyn Tagger>, String> {
    onnx::Siglip::load(dir, model, threads).map(|e| Box::new(e) as Box<dyn Tagger>)
}

#[cfg(feature = "ml")]
mod onnx {
    use std::path::Path;

    use ort::session::Session;
    use ort::value::Tensor;

    use super::{SIZE, Tagger, siglip_input};
    use crate::photos::ml::model_file;

    /// SigLIP 2's picture half.
    pub struct Siglip {
        session: Session,
        input: String,
        output: String,
    }

    fn e(x: impl std::fmt::Display) -> String {
        format!("ONNX Runtime: {x}")
    }

    impl Siglip {
        pub fn load(dir: &Path, model: &str, threads: usize) -> Result<Siglip, String> {
            let file = model_file(model).ok_or_else(|| format!("unknown model {model}"))?.file;
            let session = Session::builder().map_err(e)?.with_intra_threads(threads).map_err(e)?.commit_from_file(dir.join(file)).map_err(e)?;
            let input = session.inputs.first().map(|i| i.name.clone()).ok_or("the picture model has no input")?;
            // The pooled output is the picture's fingerprint (the other one is per patch).
            let names: Vec<String> = session.outputs.iter().map(|o| o.name.clone()).collect();
            let output = names.iter().find(|n| *n == "pooler_output").or(names.last()).cloned().ok_or("the picture model has no output")?;
            Ok(Siglip { session, input, output })
        }
    }

    impl Tagger for Siglip {
        fn fingerprint(&mut self, img: &image::RgbImage) -> Result<Vec<f32>, String> {
            let n = SIZE as usize;
            let t = Tensor::from_array(([1usize, 3, n, n], siglip_input(img))).map_err(e)?;
            let out = self.session.run(ort::inputs![self.input.as_str() => t]).map_err(e)?;
            let (_, d) = out.get(self.output.as_str()).ok_or("the picture model gave no fingerprint")?.try_extract_tensor::<f32>().map_err(e)?;
            Ok(d.to_vec())
        }
    }
}
