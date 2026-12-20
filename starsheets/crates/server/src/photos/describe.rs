//! Descriptive search (card 144): "red car at night" finds pictures by what is in them, not only
//! by the fixed AI tag words.
//!
//! - **Owner's switch, off by default** (`photo_settings.ai_describe`). Needs AI tags on: it reuses
//!   the picture fingerprints AI tags already stored (`ai_fingerprints`).
//! - **Text half of SigLIP 2** (`siglip2-text` + its tokenizer, ml.rs `REGISTRY`, purpose
//!   [`Purpose::Describe`]): downloaded only after the owner turns this on, through the same one
//!   download at a time (with progress) as the other models.
//! - **Memory**: the text model is loaded on the first search and dropped again after
//!   [`IDLE`] without searches; a phrase's fingerprint is remembered ([`CACHE`] phrases).
//! - **Checked on load**: the model must give the word file's own fingerprints for its first
//!   words (cosine at least [`SELF_CHECK`]); otherwise searches say why and nothing is ranked.
//! - Off: the route answers 409 and the app does not offer it (tag-word search as before).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rusqlite::params;

use super::Photos;
use super::faces;
use super::index::Index;
use super::ml::Purpose;
use super::routes::tag;
use super::tags::FINGERPRINT_LEN;

/// The text the model reads for a phrase, the same as the word file's (README in
/// scripts/photos-models): lower case.
pub fn prompt(phrase: &str) -> String {
    format!("this is a photo of {}.", phrase.trim().to_lowercase())
}

/// Longest phrase taken (characters).
pub const MAX_PHRASE: usize = 120;
/// Most pictures one search may rank (the app sends its whole list's `v`s).
pub const MAX_ASK: usize = 200_000;
/// Best matches returned.
pub const MAX_FOUND: usize = 300;
/// Lowest similarity kept. Picture-to-sentence scores of SigLIP sit lower than word-to-word ones;
/// the tag words' cut-off is 0.10. To be tuned on real libraries.
pub const CUTOFF: f32 = 0.06;
/// The text model is dropped after this long without a search.
pub const IDLE: Duration = Duration::from_secs(300);
/// Phrases whose fingerprint is remembered.
pub const CACHE: usize = 64;
/// The load check's lowest cosine against the word file.
pub const SELF_CHECK: f32 = 0.99;

/// Whether descriptive search is switched on (off until the owner turns it on).
pub fn on(ix: &Index) -> bool {
    faces::setting(ix, "ai_describe").as_deref() == Some("on")
}

pub fn set_on(ix: &Index, on: bool) -> rusqlite::Result<()> {
    faces::set_setting(ix, "ai_describe", if on { "on" } else { "off" })
}

/// The text model: a token list in, a fingerprint out.
pub trait TextModel: Send {
    fn fingerprint(&mut self, text: &str) -> Result<Vec<f32>, String>;
}

/// The loaded model, its last use, remembered phrases and what to tell the owner.
#[derive(Default)]
pub struct DescribeState {
    model: Mutex<Option<(Box<dyn TextModel>, Instant)>>,
    cache: Mutex<HashMap<String, Vec<f32>>>,
    note: Mutex<String>,
    reaper: Mutex<bool>,
    /// Tests (card 398): the picture keys each search handed to the scoring, in order.
    #[cfg(test)]
    pub scored: Mutex<Vec<String>>,
}

impl DescribeState {
    /// Tests (card 398): a stand-in text model, so a search reaches its answer in a build
    /// without the real one.
    #[cfg(test)]
    pub fn use_model(&self, m: Box<dyn TextModel>) {
        *self.model.lock().unwrap_or_else(|e| e.into_inner()) = Some((m, Instant::now()));
    }
    pub fn note(&self) -> String {
        self.note.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn say(&self, s: impl Into<String>) {
        *self.note.lock().unwrap_or_else(|e| e.into_inner()) = s.into();
    }
    /// Whether the text model is in memory now (for the test hook / settings).
    pub fn loaded(&self) -> bool {
        self.model.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }
    /// Drops the model when it has not been used for `idle`. `true`: it is gone (or was).
    pub fn unload_if_idle(&self, idle: Duration) -> bool {
        let mut m = self.model.lock().unwrap_or_else(|e| e.into_inner());
        if m.as_ref().is_some_and(|(_, at)| at.elapsed() >= idle) {
            *m = None;
        }
        m.is_none()
    }
    /// Forgets the model and phrases (switched off).
    pub fn clear(&self) {
        *self.model.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

/// Scales `v` to length 1; `None` when it can't be.
fn unit(mut v: Vec<f32>) -> Option<Vec<f32>> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !n.is_finite() || n == 0.0 {
        return None;
    }
    v.iter_mut().for_each(|x| *x /= n);
    Some(v)
}

/// The ranking glue: each picture's similarity to the phrase (both scaled to length 1), those at
/// or over `cutoff`, best first (ties by key), at most `max`. Pictures with a fingerprint of the
/// wrong length are skipped.
pub fn rank(text: &[f32], pictures: impl IntoIterator<Item = (String, Vec<f32>)>, cutoff: f32, max: usize) -> Vec<(String, f32)> {
    let Some(t) = unit(text.to_vec()) else { return Vec::new() };
    let mut out: Vec<(String, f32)> = pictures
        .into_iter()
        .filter(|(_, e)| e.len() == t.len())
        .filter_map(|(k, e)| unit(e).map(|e| (k, e.iter().zip(&t).map(|(a, b)| a * b).sum::<f32>())))
        .filter(|(_, s)| *s >= cutoff)
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out.truncate(max);
    out
}

/// The stored fingerprints of `model` for the pictures with exactly these thumbnail keys, keyed
/// by each picture's `v` (the lists' first 16 characters of the key). A key without one is left
/// out.
pub fn fingerprints_of<'a>(ix: &Index, model: &str, keys: impl Iterator<Item = &'a str>) -> Vec<(String, Vec<f32>)> {
    let mut out = Vec::new();
    let Ok(mut st) = ix.conn().prepare_cached("SELECT emb FROM ai_fingerprints WHERE thumb = ?1 AND model = ?2") else {
        return out;
    };
    for k in keys {
        let got: Option<Vec<u8>> = st.query_row(params![k, model], |r| r.get(0)).ok();
        if let Some(b) = got {
            out.push((tag(k).to_string(), faces::blob_to_emb(&b)));
        }
    }
    out
}

/// Why a search can't run, for the HTTP side.
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// Switched off (or AI tags off): 409.
    Off,
    /// Bad request: 400.
    Bad(String),
    /// The model is missing, downloading or failed its check: 503.
    NotReady(String),
}

impl Photos {
    /// Whether descriptive search is on (and AI tags, which it needs).
    pub fn describe_on(&self) -> bool {
        self.with_db(|ix| on(ix) && super::tags::on(ix))
    }

    /// Ranks the pictures `vs` (the app's own list: full `v`s) against `phrase`: their `v`s and
    /// scores. Card 398: only pictures among `mine()` (the thumbnail keys of the pictures the
    /// asker can see, from the one Photos rule) are looked at, decided before anything is scored;
    /// any other `v`, a shortened one included, is treated as one that does not exist.
    pub fn describe_search(self: &Arc<Self>, phrase: &str, vs: &[String], mine: impl FnOnce() -> Vec<String>) -> Result<Vec<(String, f32)>, Refused> {
        if !self.describe_on() {
            return Err(Refused::Off);
        }
        let phrase = phrase.trim();
        if phrase.is_empty() || phrase.chars().count() > MAX_PHRASE {
            return Err(Refused::Bad(format!("Send a phrase of 1 to {MAX_PHRASE} characters.")));
        }
        if vs.len() > MAX_ASK {
            return Err(Refused::Bad(format!("At most {MAX_ASK} pictures per search.")));
        }
        let asked: HashSet<&str> = vs.iter().map(String::as_str).collect();
        let keys: Vec<String> = mine().into_iter().filter(|k| asked.contains(tag(k))).collect();
        let text = self.phrase_fingerprint(phrase)?;
        let model = self.tags_model();
        let prints = self.with_db(|ix| fingerprints_of(ix, model, keys.iter().map(String::as_str)));
        #[cfg(test)]
        self.ml.describe.scored.lock().unwrap_or_else(|e| e.into_inner()).extend(prints.iter().map(|(k, _)| k.clone()));
        // Two of my pictures may share a `v`: the page knows it once.
        let mut seen = HashSet::new();
        let mut out = rank(&text, prints, CUTOFF, usize::MAX);
        out.retain(|(v, _)| seen.insert(v.clone()));
        out.truncate(MAX_FOUND);
        Ok(out)
    }

    fn phrase_fingerprint(self: &Arc<Self>, phrase: &str) -> Result<Vec<f32>, Refused> {
        let key = phrase.to_lowercase();
        let d = &self.ml.describe;
        if let Some(v) = d.cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return Ok(v.clone());
        }
        let mut m = d.model.lock().unwrap_or_else(|e| e.into_inner());
        if m.is_none() {
            *m = Some((self.load_text_model()?, Instant::now()));
            self.start_reaper();
        }
        let (model, at) = m.as_mut().expect("just loaded");
        *at = Instant::now();
        let v = model.fingerprint(&prompt(phrase)).map_err(Refused::NotReady)?;
        drop(m);
        let mut c = d.cache.lock().unwrap_or_else(|e| e.into_inner());
        if c.len() >= CACHE {
            c.clear();
        }
        c.insert(key, v.clone());
        Ok(v)
    }

    fn load_text_model(&self) -> Result<Box<dyn TextModel>, Refused> {
        let d = &self.ml.describe;
        if let Some(m) = self.missing_models(Purpose::Describe).first() {
            let busy = self.ml.dl.lock().unwrap_or_else(|e| e.into_inner()).busy;
            let why = if busy { "The text model is still downloading.".to_string() } else { format!("{} is not on this server yet.", m.what) };
            return Err(Refused::NotReady(why));
        }
        let words = self.tag_words().map_err(Refused::NotReady)?;
        let mut model = load_text(&self.models_dir(), self.ml.cfg.threads).map_err(|e| {
            d.say(e.clone());
            Refused::NotReady(e)
        })?;
        // The model must agree with the word file it made (same tokens, same numbers).
        for (w, want) in words.first(2) {
            let got = model.fingerprint(&prompt(w)).map_err(Refused::NotReady)?;
            let cos = rank(&got, [(String::new(), want.to_vec())], f32::MIN, 1).first().map_or(0.0, |r| r.1);
            if cos < SELF_CHECK {
                let e = format!("The text model failed its check (\"{w}\": {cos:.3}); descriptive search is unavailable.");
                d.say(e.clone());
                return Err(Refused::NotReady(e));
            }
        }
        d.say("Ready.");
        Ok(model)
    }

    /// One thread per loaded model: drops it after [`IDLE`] without searches, then ends.
    fn start_reaper(self: &Arc<Self>) {
        let mut running = self.ml.describe.reaper.lock().unwrap_or_else(|e| e.into_inner());
        if *running {
            return;
        }
        *running = true;
        let me = Arc::downgrade(self);
        let _ = std::thread::Builder::new().name("describe-idle".into()).spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(30));
                let Some(p) = me.upgrade() else { return };
                if p.ml.describe.unload_if_idle(IDLE) {
                    *p.ml.describe.reaper.lock().unwrap_or_else(|e| e.into_inner()) = false;
                    eprintln!("describe: text model unloaded (idle).");
                    return;
                }
            }
        });
    }
}

#[cfg(not(feature = "ml"))]
fn load_text(_dir: &std::path::Path, _threads: usize) -> Result<Box<dyn TextModel>, String> {
    Err("This server was built without the `ml` feature: descriptive search can't run.".into())
}

#[cfg(feature = "ml")]
fn load_text(dir: &std::path::Path, threads: usize) -> Result<Box<dyn TextModel>, String> {
    onnx::SiglipText::load(dir, threads).map(|m| Box::new(m) as Box<dyn TextModel>)
}

/// Tokens per phrase (the model's fixed input length) and the tokenizer's padding and end ids.
// Used by the `ml` build (onnx below) and the tests only.
#[cfg_attr(not(feature = "ml"), allow(dead_code))]
pub const TEXT_LEN: usize = 64;
// Used by the `ml` build (onnx below) and the tests only.
#[cfg_attr(not(feature = "ml"), allow(dead_code))]
const PAD_ID: i64 = 0;
// Used by the `ml` build (onnx below) and the tests only.
#[cfg_attr(not(feature = "ml"), allow(dead_code))]
const EOS_ID: i64 = 1;

/// The model's input from the tokenizer's ids (which end with the end-of-text token): cut to
/// [`TEXT_LEN`] keeping that end token, padded after with [`PAD_ID`].
// Used by the `ml` build (onnx below) and the tests only.
#[cfg_attr(not(feature = "ml"), allow(dead_code))]
pub fn fit_ids(mut ids: Vec<i64>) -> Vec<i64> {
    if ids.len() > TEXT_LEN {
        ids.truncate(TEXT_LEN - 1);
        ids.push(EOS_ID);
    }
    ids.resize(TEXT_LEN, PAD_ID);
    ids
}

#[cfg(feature = "ml")]
mod onnx {
    use std::path::Path;

    use ort::session::Session;
    use ort::value::Tensor;

    use super::{TEXT_LEN, TextModel, fit_ids};
    use crate::photos::ml::model_file;

    pub struct SiglipText {
        session: Session,
        tokenizer: tokenizers::Tokenizer,
        input: String,
        output: String,
    }

    fn e(x: impl std::fmt::Display) -> String {
        format!("ONNX Runtime: {x}")
    }

    impl SiglipText {
        pub fn load(dir: &Path, threads: usize) -> Result<SiglipText, String> {
            let file = |n: &str| model_file(n).map(|m| dir.join(m.file)).ok_or_else(|| format!("unknown model {n}"));
            let mut tokenizer = tokenizers::Tokenizer::from_file(file("siglip2-tokenizer")?).map_err(|x| format!("tokenizer: {x}"))?;
            // We pad and cut ourselves (fit_ids), keeping the end token.
            tokenizer.with_padding(None);
            let _ = tokenizer.with_truncation(None);
            let session =
                Session::builder().map_err(e)?.with_intra_threads(threads).map_err(e)?.commit_from_file(file("siglip2-text")?).map_err(e)?;
            let input = session.inputs.first().map(|i| i.name.clone()).ok_or("the text model has no input")?;
            let names: Vec<String> = session.outputs.iter().map(|o| o.name.clone()).collect();
            let output = names.iter().find(|n| *n == "pooler_output").or(names.last()).cloned().ok_or("the text model has no output")?;
            Ok(SiglipText { session, tokenizer, input, output })
        }
    }

    impl TextModel for SiglipText {
        fn fingerprint(&mut self, text: &str) -> Result<Vec<f32>, String> {
            let enc = self.tokenizer.encode(text, true).map_err(|x| format!("tokenizer: {x}"))?;
            let ids = fit_ids(enc.get_ids().iter().map(|&i| i as i64).collect());
            let t = Tensor::from_array(([1usize, TEXT_LEN], ids)).map_err(e)?;
            let out = self.session.run(ort::inputs![self.input.as_str() => t]).map_err(e)?;
            let (_, d) = out.get(self.output.as_str()).ok_or("the text model gave no fingerprint")?.try_extract_tensor::<f32>().map_err(e)?;
            Ok(d.to_vec())
        }
    }
}

const _: () = assert!(FINGERPRINT_LEN == 768);
