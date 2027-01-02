//! The face worker (Photos roadmap item 7): one background thread at low priority that looks
//! for faces in the pictures of the photo index and keeps their boxes and embeddings in the
//! index (faces.rs), then groups them. Off until turned on.
//!
//! - **On/off**: `STARBASE_PHOTOS_FACES=on|off` decides; without it, the server's owner turns it on
//!   in Photos › People (`POST /api/photos/faces {"on": true}`, kept in the index). Off by default.
//! - **Models** (ONNX) are never in the program: they are looked for in `STARBASE_ML_MODELS`
//!   (default `<photos cache>/models`). See [`REGISTRY`] for the file names, licences and where to
//!   download them. Missing files are named in Photos › People for the owner. The embedder is
//!   `STARBASE_FACES_MODEL=auraface` (default, better) or `sface` (much faster, for weak CPUs).
//! - **Input**: the picture's own 1024 px thumbnail, already decoded (in a child process, within
//!   limits) and turned upright by the thumbnail worker: no picture file is decoded here.
//!   Detection is YuNet on that thumbnail (the trial found 720 px and 1280 px+tiles find the same
//!   faces; 1280 px is a follow-up).
//! - **Priority**: low CPU and idle I/O priority, one thread, `STARBASE_ML_THREADS` ONNX threads
//!   (default a quarter of the cores); waits while thumbnails are being made. Resumable: each
//!   picture looked at is noted in the index (`faces_done`), with the face finder's version.
//! - **Re-check**: when every new picture is done, pictures an older face finder looked at
//!   (`faces::DETECT_VERSION`) are looked at once more, and only faces not there yet are added
//!   (`faces::add_new`): names, marks and groups are never changed.
//! - The ONNX Runtime is only in builds with the `ml` feature (`cargo build --features ml`);
//!   other builds say so in the People view.

// The pure helpers (YuNet decoding, alignment, model inputs) are only called by the ONNX engine,
// which is in `--features ml` builds; the tests use them in every build.
#![cfg_attr(not(feature = "ml"), allow(dead_code))]

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use super::Photos;
use super::faces;
use super::owed::{self, Library, Owed};

/// Face model -> the thumbnails it covers.
pub(super) type Thumbs = HashMap<String, HashSet<String>>;

/// What [`Photos::keep_active`] worked out, and from what.
pub(super) struct Active {
    /// Account -> its Photos folders and its face model.
    libraries: HashMap<String, (Vec<crate::mounts::Root>, String)>,
    /// The index journal's number.
    at: u64,
    pub(super) thumbs: Thumbs,
}

/// The pictures the face worker takes next ([`faces::todo_next`], [`faces::scoped_next`]). Only in
/// memory: a restart asks again.
#[derive(Default)]
pub(super) struct Ahead {
    all: VecDeque<String>,
    scoped: VecDeque<(String, String)>,
}

/// What a model file is for: each feature has its own on/off, "missing files" and download.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// People: the face finder and the face embedder.
    Faces,
    /// AI tags (tags.rs): the picture model that makes a picture's fingerprint.
    Tags,
    /// Descriptive search (describe.rs): the text model and its tokenizer.
    Describe,
}

/// A model file the worker uses.
pub struct ModelFile {
    pub purpose: Purpose,
    pub file: &'static str,
    pub what: &'static str,
    pub licence: &'static str,
    pub url: &'static str,
    /// Where the download button fetches it from (pinned), or `None`: by hand only. The source of
    /// a file is this one entry: swap the URL, SHA-256 and size together to change it.
    pub get: Option<Fetch>,
}

/// A pinned download: the exact file's URL, its SHA-256 (hex) and size in bytes.
pub struct Fetch {
    pub url: &'static str,
    pub sha256: &'static str,
    pub size: u64,
}

/// The owner's model download, for the People view.
#[derive(Clone, Debug, Default)]
pub struct Download {
    pub busy: bool,
    /// The file being fetched now.
    pub file: String,
    /// Bytes fetched and to fetch, over all files.
    pub got: u64,
    pub total: u64,
    pub error: Option<String>,
}

/// Fetches one pinned file into `part`: at most its size, checked against its SHA-256.
fn fetch_one(agent: &ureq::Agent, g: &Fetch, part: &Path, mut got: impl FnMut(u64)) -> Result<(), String> {
    use sha2::Digest;
    use std::io::{Read, Write};
    let resp = agent.get(g.url).call().map_err(|e| format!("couldn't download it: {e}"))?;
    let mut body = resp.into_body();
    let mut rd = body.with_config().limit(g.size + 1).reader();
    let mut out = std::fs::File::create(part).map_err(|e| format!("couldn't write {}: {e}", part.display()))?;
    let mut h = sha2::Sha256::new();
    let (mut buf, mut n) = (vec![0u8; 1 << 16], 0u64);
    loop {
        let k = rd.read(&mut buf).map_err(|e| format!("the download broke off: {e}"))?;
        if k == 0 {
            break;
        }
        n += k as u64;
        if n > g.size {
            return Err("the file is bigger than expected".into());
        }
        h.update(&buf[..k]);
        out.write_all(&buf[..k]).map_err(|e| format!("couldn't write {}: {e}", part.display()))?;
        got(k as u64);
    }
    out.sync_all().map_err(|e| format!("couldn't write {}: {e}", part.display()))?;
    let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if n != g.size || hex != g.sha256 {
        return Err("the file isn't the expected one (size or SHA-256 checksum differs), so it wasn't kept".into());
    }
    Ok(())
}

/// The HTTPS-only client the downloads use; `whole` is the longest one download may take.
pub(super) fn agent(whole: Duration) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(5)
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_global(Some(whole))
            .user_agent(concat!("Starbase/", env!("CARGO_PKG_VERSION")))
            .tls_config(tls)
            .build(),
    )
}

/// The model registry: only permissively licensed models (photos-mode.md §7).
pub const REGISTRY: [(&str, ModelFile); 7] = [
    (
        "yunet",
        ModelFile {
            purpose: Purpose::Faces,
            file: "face_detection_yunet_2023mar.onnx",
            what: "YuNet face detector",
            licence: "MIT",
            url: "https://github.com/opencv/opencv_zoo/tree/main/models/face_detection_yunet",
            get: Some(Fetch {
                url: "https://media.githubusercontent.com/media/opencv/opencv_zoo/f12e12798e8314f7c074a6656816c048dcc95b7a/models/face_detection_yunet/face_detection_yunet_2023mar.onnx",
                sha256: "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4",
                size: 232_589,
            }),
        },
    ),
    (
        "auraface",
        ModelFile {
            purpose: Purpose::Faces,
            file: "glintr100.onnx",
            what: "AuraFace v1 face embedder",
            licence: "Apache-2.0",
            url: "https://huggingface.co/fal/AuraFace-v1 (only glintr100.onnx: not the SCRFD file beside it)",
            get: Some(Fetch {
                url: "https://huggingface.co/fal/AuraFace-v1/resolve/af6d057c9b0ec4071d4c49c80e3539258798b609/glintr100.onnx",
                sha256: "a7933ea5330113b01c9b60351d8f4c33003f145d8470ac5f0e52ee2effe25c60",
                size: 260_694_151,
            }),
        },
    ),
    (
        "sface",
        ModelFile {
            purpose: Purpose::Faces,
            file: "face_recognition_sface_2021dec.onnx",
            what: "SFace face embedder",
            licence: "Apache-2.0",
            url: "https://github.com/opencv/opencv_zoo/tree/main/models/face_recognition_sface",
            get: None,
        },
    ),
    // SigLIP 2 Base, the picture half only, in two sizes (the owner picks one: tags.rs `MODELS`).
    // Google's release is Apache-2.0; we convert its weights to ONNX ourselves
    // (scripts/photos-models/convert_siglip2.py, which also checks them against the original) and
    // publish the files as assets of one release of this project.
    (
        "siglip2-standard",
        ModelFile {
            purpose: Purpose::Tags,
            file: "siglip2_base_patch16_256_vision.onnx",
            what: "SigLIP 2 Base picture model (standard)",
            licence: "Apache-2.0",
            url: "https://huggingface.co/google/siglip2-base-patch16-256 (converted to ONNX by scripts/photos-models/convert_siglip2.py)",
            get: Some(Fetch {
                url: "https://github.com/DomeShifter/Starbase/releases/download/models-2026-11/siglip2_base_patch16_256_vision.onnx",
                sha256: "01612793077b95594092cd0ce99d260ddb0c36158c91bc76cdb971852e12752c",
                size: 371_941_281,
            }),
        },
    ),
    (
        "siglip2-light",
        ModelFile {
            purpose: Purpose::Tags,
            file: "siglip2_base_patch16_256_vision_quantized.onnx",
            what: "SigLIP 2 Base picture model (light)",
            licence: "Apache-2.0",
            url: "https://huggingface.co/google/siglip2-base-patch16-256 (converted to ONNX by scripts/photos-models/convert_siglip2.py)",
            get: Some(Fetch {
                url: "https://github.com/DomeShifter/Starbase/releases/download/models-2026-11/siglip2_base_patch16_256_vision_quantized.onnx",
                sha256: "54d92bd57667ef3996055f61e65d28ea1a6b6de04b10f90bdb5b4d3893e3b7ad",
                size: 101_391_515,
            }),
        },
    ),
    // SigLIP 2 Base, the text half, for descriptive search (card 144): downloaded only after the
    // owner turns that on. Same conversion and release as the picture half.
    (
        "siglip2-text",
        ModelFile {
            purpose: Purpose::Describe,
            file: "siglip2_base_patch16_256_text.onnx",
            what: "SigLIP 2 Base text model",
            licence: "Apache-2.0",
            url: "https://huggingface.co/google/siglip2-base-patch16-256 (converted to ONNX by scripts/photos-models/convert_siglip2.py)",
            get: Some(Fetch {
                url: "https://github.com/DomeShifter/Starbase/releases/download/models-2026-11/siglip2_base_patch16_256_text.onnx",
                sha256: "66266e7ed82b533fef666bc74ec1894df87ce0e498742803a732af4d7191432d",
                size: 1_129_409_018,
            }),
        },
    ),
    (
        "siglip2-tokenizer",
        ModelFile {
            purpose: Purpose::Describe,
            file: "siglip2_tokenizer.json",
            what: "SigLIP 2 tokenizer (Gemma)",
            licence: "Apache-2.0",
            url: "https://huggingface.co/google/siglip2-base-patch16-256 (tokenizer.json, pinned revision)",
            get: Some(Fetch {
                url: "https://huggingface.co/google/siglip2-base-patch16-256/resolve/3f9f96cb90da5dbc758b01813f2f6f1aee24c1ab/tokenizer.json",
                sha256: "cb9140fae3ac5122c972d37adf83e1248471a38147ad76f8215c8872c6fd8322",
                size: 34_363_039,
            }),
        },
    ),
];

pub fn model_file(name: &str) -> Option<&'static ModelFile> {
    REGISTRY.iter().find(|(n, _)| *n == name).map(|(_, m)| m)
}

/// The worker's settings (from the environment).
#[derive(Clone, Debug)]
pub struct MlConfig {
    /// `Some(on)` when the environment decides; `None`: the owner's toggle.
    pub forced: Option<bool>,
    pub models: Option<PathBuf>,
    /// "auraface" or "sface".
    pub embedder: String,
    pub threads: usize,
}

impl MlConfig {
    pub fn from_env() -> MlConfig {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        let forced = var("STARBASE_PHOTOS_FACES").map(|v| matches!(v.trim(), "on" | "1" | "true" | "yes"));
        let embedder = match var("STARBASE_FACES_MODEL").as_deref().map(str::trim) {
            Some("sface") => "sface",
            _ => "auraface",
        };
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        let threads = var("STARBASE_ML_THREADS").and_then(|v| v.trim().parse().ok()).unwrap_or((cores / 4).max(1)).clamp(1, 64);
        MlConfig { forced, models: var("STARBASE_ML_MODELS").map(PathBuf::from), embedder: embedder.into(), threads }
    }
}

/// The worker's state, shared with the HTTP side.
pub struct State {
    pub cfg: MlConfig,
    /// What the worker is doing, or why it can't (for the People view).
    pub note: Mutex<String>,
    /// Faces changed by someone: group again soon.
    pub dirty: AtomicBool,
    /// The owner's "Download face models": what is being fetched, how far, or why it failed.
    pub dl: Mutex<Download>,
    /// The AI tags step's own note and "said it once" marks (tag_worker.rs).
    pub tags: super::tag_worker::TagState,
    /// Progress rates and the per-person answer of `api/photos/background` (progress.rs).
    pub bg: super::progress::Background,
    /// Descriptive search's text model, phrases and note (describe.rs).
    pub describe: super::describe::DescribeState,
    wake: Condvar,
    sleep: Mutex<()>,
    /// A poke that came while the worker was busy: its next nap is skipped.
    kicked: AtomicBool,
    /// When somebody last used People.
    people_at: Mutex<Option<Instant>>,
}

impl State {
    pub fn new(cfg: MlConfig) -> State {
        State {
            cfg,
            note: Mutex::new("Not started.".into()),
            dirty: AtomicBool::new(false),
            dl: Mutex::new(Download::default()),
            tags: Default::default(),
            bg: Default::default(),
            describe: Default::default(),
            wake: Condvar::new(),
            sleep: Mutex::new(()),
            kicked: AtomicBool::new(false),
            people_at: Mutex::new(None),
        }
    }
    /// Somebody uses People: until a while after this, new faces are grouped after every round.
    pub fn people_used(&self) {
        *self.people_at.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }
    #[cfg(test)]
    pub(super) fn people_forget(&self) {
        *self.people_at.lock().unwrap() = None;
    }
    pub(super) fn people_open(&self, now: Instant) -> bool {
        self.people_at.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|at| now.duration_since(at) < owed::PEOPLE)
    }
    /// Wakes the worker (turned on, faces changed, new pictures, "Scan now").
    pub fn poke(&self) {
        // Under the nap's lock, so a poke between the worker's check and its wait isn't lost.
        let _g = self.sleep.lock().unwrap_or_else(|e| e.into_inner());
        self.kicked.store(true, Ordering::Relaxed);
        self.wake.notify_all();
    }
    fn nap(&self, d: Duration) {
        let g = self.sleep.lock().unwrap_or_else(|e| e.into_inner());
        if self.kicked.swap(false, Ordering::Relaxed) {
            return;
        }
        let _ = self.wake.wait_timeout(g, d);
        self.kicked.store(false, Ordering::Relaxed);
    }
    fn say(&self, s: impl Into<String>) {
        *self.note.lock().unwrap_or_else(|e| e.into_inner()) = s.into();
    }
    pub fn note(&self) -> String {
        self.note.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// What the face worker keeps from one turn to the next.
#[derive(Default)]
pub(super) struct FaceTurn {
    pub engine: Option<Box<dyn Engine>>,
    ahead: Ahead,
    kept: Option<Active>,
    owed: Owed,
}

impl Photos {
    /// The folder the models are looked for in.
    pub fn models_dir(&self) -> PathBuf {
        self.ml.cfg.models.clone().unwrap_or_else(|| self.cache_dir().join("models"))
    }

    /// The embedding model in use ("auraface" or "sface").
    pub fn face_model(&self) -> &str {
        &self.ml.cfg.embedder
    }

    /// Whether face recognition is on.
    pub fn faces_on(&self) -> bool {
        self.ml.cfg.forced.unwrap_or_else(|| self.with_db(|ix| faces::setting(ix, "faces").as_deref() == Some("on")))
    }

    /// The model files `purpose` needs that are missing.
    pub fn missing_models(&self, purpose: Purpose) -> Vec<&'static ModelFile> {
        let dir = self.models_dir();
        let names = match purpose {
            Purpose::Faces => vec!["yunet", self.face_model()],
            Purpose::Tags => vec![self.tags_model()],
            Purpose::Describe => vec!["siglip2-text", "siglip2-tokenizer"],
        };
        names.iter().filter_map(|n| model_file(n)).filter(|m| m.purpose == purpose && !dir.join(m.file).is_file()).collect()
    }

    /// Starts fetching `purpose`'s missing model files in a thread (the owner's download button).
    /// One download runs at a time, whatever it is for.
    pub fn fetch_models(self: Arc<Self>, purpose: Purpose) -> Result<(), String> {
        let want = self.missing_models(purpose);
        if want.is_empty() {
            return Err("The model files are already here.".into());
        }
        if let Some(m) = want.iter().find(|m| m.get.is_none()) {
            return Err(format!("{} can't be downloaded from here: copy it into {} by hand ({}).", m.file, self.models_dir().display(), m.url));
        }
        // Tests never reach the internet: the photo worker (always running, `ml` or not) starts
        // this download as soon as AI tags are on with a model picked (card 203), which turned a
        // test's "no download yet" check into a race with a real fetch (main red 2026-12-03).
        if cfg!(test) {
            return Err("Tests never download models.".into());
        }
        {
            let mut d = self.ml.dl.lock().unwrap_or_else(|e| e.into_inner());
            if d.busy {
                return Err("The models are already being downloaded.".into());
            }
            *d = Download { busy: true, total: want.iter().filter_map(|m| m.get.as_ref()).map(|g| g.size).sum(), ..Download::default() };
        }
        let me = self.clone();
        std::thread::Builder::new()
            .name("ml-models".into())
            .spawn(move || {
                let r = me.fetch_all(&want);
                let mut d = me.ml.dl.lock().unwrap_or_else(|e| e.into_inner());
                d.busy = false;
                d.error = r.err();
                drop(d);
                me.ml.poke();
            })
            .map(|_| ())
            .map_err(|e| {
                self.ml.dl.lock().unwrap_or_else(|e| e.into_inner()).busy = false;
                format!("Couldn't start the download: {e}")
            })
    }

    fn fetch_all(&self, want: &[&'static ModelFile]) -> Result<(), String> {
        let dir = self.models_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make the models folder {}: {e}", dir.display()))?;
        let agent = agent(Duration::from_secs(3600));
        for m in want {
            let Some(g) = m.get.as_ref() else { continue };
            self.ml.dl.lock().unwrap_or_else(|e| e.into_inner()).file = m.file.to_string();
            let part = dir.join(format!("{}.part", m.file));
            let r = fetch_one(&agent, g, &part, |n| self.ml.dl.lock().unwrap_or_else(|e| e.into_inner()).got += n);
            if let Err(e) = r {
                let _ = std::fs::remove_file(&part);
                return Err(format!("{} ({}): {e}", m.file, m.what));
            }
            std::fs::rename(&part, dir.join(m.file)).map_err(|e| format!("Couldn't save {}: {e}", m.file))?;
        }
        Ok(())
    }

    /// Thumbnails the face worker leaves alone: those that lie only in shared drives (card 585).
    fn faceless(&self) -> rusqlite::Result<std::collections::HashSet<String>> {
        if !self.store.spaces {
            return Ok(Default::default());
        }
        self.with_db(faces::only_in_drives)
    }

    /// The next (at most 16) thumbnails to look for faces in, with their model, and whether they
    /// are re-checks (so nothing new is left). `active`: [`Self::active_face_libraries`]. Only this
    /// choice leaves the drives' pictures out, never the regrouping: a confirmed face whose picture
    /// was moved into a drive still names the same person's other faces. The database can't be
    /// read: no work this round, and nothing said about what is left.
    pub(super) fn face_jobs(&self, active: Option<&Thumbs>, model: &str, ahead: &mut Ahead) -> (bool, Vec<(String, String)>) {
        const AT_ONCE: usize = 16;
        let Ok(skip) = self.faceless() else { return Default::default() };
        let jobs = |thumbs: Vec<String>| thumbs.into_iter().map(|t| (t, model.to_string())).collect::<Vec<_>>();
        self.with_db(|ix| -> rusqlite::Result<_> {
            if let Some(active) = active {
                return faces::scoped_next(ix, active, &skip, AT_ONCE, &mut ahead.scoped);
            }
            let fresh = faces::todo_next(ix, model, AT_ONCE, &skip, &mut ahead.all)?;
            if !fresh.is_empty() {
                return Ok((false, jobs(fresh)));
            }
            // Asked for as many more as may be left out, so those never hide what comes after them.
            let older = faces::recheck_todo(ix, model, AT_ONCE + skip.len())?;
            Ok((true, jobs(older.into_iter().filter(|t| !skip.contains(t)).take(AT_ONCE).collect())))
        })
        .unwrap_or_default()
    }

    /// (looked at, all, faces) of the whole server ([`faces::progress`]), without the pictures the
    /// worker leaves alone: counted, they would look like work that never ends.
    pub(super) fn face_progress(&self, model: &str) -> (u64, u64, u64) {
        let skip = self.faceless().map_or(0, |s| s.len() as u64);
        let (done, all, faces) = self.with_db(|ix| faces::progress(ix, model));
        let all = all.saturating_sub(skip);
        (done.min(all), all, faces)
    }

    /// The thumbnails each face model covers, for a server where somebody chose Photos folders.
    pub(super) fn active_face_libraries(&self, engine: &str) -> Option<Thumbs> {
        let mut now = None;
        self.keep_active(engine, &mut now).ok()?;
        now.map(|a| a.thumbs)
    }

    /// [`Self::active_face_libraries`], worked out again only when something it is made from changed
    /// (card 552): the accounts with their folders and face model, read afresh each time, and the
    /// rows of `photos`, whose every write SQLite itself reports to the index's journal. So no
    /// writer has to remember this. An error leaves nothing kept.
    pub(super) fn keep_active(&self, engine: &str, kept: &mut Option<Active>) -> rusqlite::Result<()> {
        let libraries: HashMap<_, _> = if self.store.spaces { crate::auth::users(&self.store) } else { Vec::new() }
            .into_iter()
            .filter_map(|user| {
                let root = crate::mounts::photo_scope(&self.store, &user)?;
                let model = crate::mounts::face_model(&self.store, Some(&user), engine);
                Some((user.username, (root, model)))
            })
            .collect();
        let old = kept.take().filter(|k| k.libraries == libraries);
        if libraries.is_empty() {
            return Ok(());
        }
        let (at, paths) = {
            let ix = self.db();
            let journal = ix.journal();
            if let Some(mut k) = old
                && let Some(new) = journal.since(k.at)
                && new.rows.is_empty()
            {
                k.at = new.now;
                *kept = Some(k);
                return Ok(());
            }
            (journal.now(), faces::thumb_paths(&ix)?)
        };
        let mut thumbs = Thumbs::new();
        for (thumb, path) in paths {
            let library = libraries.get(crate::store::space_of(&path));
            let root = library.map(|(root, _)| root.as_slice());
            if Self::library_allows(&path, root) {
                let model = library.map_or(engine, |(_, model)| model);
                if !model.ends_with(":unavailable") {
                    thumbs.entry(model.to_string()).or_default().insert(thumb);
                }
            }
        }
        *kept = Some(Active { libraries, at, thumbs });
        Ok(())
    }

    /// Notes that every photo was looked at once: no new one is left (`none_new`), nothing waits to
    /// be read, and all folders were gone through since the start.
    pub(super) fn note_first_scan(&self, none_new: bool) {
        if none_new && self.queued() == (0, 0) && self.last_scan.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
            self.with_db(|ix| super::same_faces::first_scan_over(ix.conn())).ok();
        }
    }

    /// The face worker thread.
    pub(super) fn face_worker(self: Arc<Self>) {
        super::low_priority();
        let mut kept = self.face_start();
        while !self.stopped() {
            self.face_turn(&mut kept);
        }
    }

    /// What the worker begins with.
    pub(super) fn face_start(&self) -> FaceTurn {
        // A regroup cut short by a crash or stop is finished first (faces::REGROUP_UNFINISHED).
        // So is one that was owed (owed.rs).
        let owed = self.with_db(|ix| Owed::start(ix, Instant::now()));
        if owed.any() {
            self.ml.dirty.store(true, Ordering::Relaxed);
        }
        FaceTurn { owed, ..FaceTurn::default() }
    }

    /// Groups the faces of a library again, for [`Owed`].
    fn regroup_library(&self, model: &str, thumbs: Option<&HashSet<String>>) -> bool {
        // Stopping: it stays owed.
        !self.stopped()
            && faces::regroup_in(self.db_lock(), model, thumbs).inspect_err(|e| eprintln!("faces: couldn't group them again: {e}")).is_ok()
    }

    /// Whether a run that is owed can't wait: somebody uses People, or a run still looks again at
    /// faces from before their last answer.
    fn every_round(&self, now: Instant, owed: &Owed, libraries: &[Library]) -> bool {
        owed.any()
            && (self.ml.people_open(now)
                || libraries.iter().any(|(model, _)| self.with_db(|ix| faces::rechecks_asked(ix, model, faces::RECHECK)).unwrap_or(true)))
    }

    /// Every run that is owed, now. False: one failed, or it can't be known which pictures to group.
    fn settle_owed(&self, owed: &mut Owed, libraries: &[Library]) -> bool {
        if !owed.any() {
            return true;
        }
        let ok = owed.rest(Instant::now(), libraries, |m, t| self.regroup_library(m, t));
        self.with_db(|ix| owed.end(ix));
        ok
    }

    /// One turn of the worker: at most 16 pictures, or the next of the other work.
    pub(super) fn face_turn(self: &Arc<Self>, turn: &mut FaceTurn) {
        let model = self.face_model().to_string();
        let FaceTurn { engine, ahead, kept, owed } = turn;
        if !self.faces_on() {
            *engine = None;
            if owed.any() && self.keep_active(&model, kept).is_ok() {
                self.settle_owed(owed, &libraries(kept, &model));
            }
            self.ml.say("Off.");
            // AI tags have their own switch: they run with faces off too.
            // Look-alike pictures need no model: before AI tags (lookalike.rs).
            if self.queued() == (0, 0) && self.lookalike_step() {
                return;
            }
            self.fetch_tag_model();
            if self.tag_step(engine) {
                return;
            }
            self.ml.nap(Duration::from_secs(30));
            return;
        }
        if let Err(e) = self.keep_active(&model, kept) {
            self.ml.say(format!("Couldn't read the list of photos: {e}"));
            self.ml.nap(Duration::from_secs(60));
            return;
        }
        let active = kept.as_ref().map(|k| &k.thumbs);
        let libraries = libraries(kept, &model);
        let (now, answered) = (Instant::now(), self.ml.dirty.swap(false, Ordering::Relaxed));
        let settled = owed.turn(now, self.every_round(now, owed, &libraries), answered, &libraries, |m, t| self.regroup_library(m, t));
        self.with_db(|ix| owed.end(ix));
        if engine.is_none() {
            let missing = self.missing_models(Purpose::Faces);
            if !missing.is_empty() {
                if settled {
                    self.settle_owed(owed, &libraries);
                }
                self.ml.say(format!(
                    "Model files missing in {}: {}.",
                    self.models_dir().display(),
                    missing.iter().map(|m| format!("{} ({}, {}, from {})", m.file, m.what, m.licence, m.url)).collect::<Vec<_>>().join("; ")
                ));
                self.ml.nap(Duration::from_secs(60));
                return;
            }
            match load_engine(&self.models_dir(), &model, self.ml.cfg.threads) {
                Ok(e) => *engine = Some(e),
                Err(e) => {
                    if settled {
                        self.settle_owed(owed, &libraries);
                    }
                    self.ml.say(e);
                    self.ml.nap(Duration::from_secs(300));
                    return;
                }
            }
        }
        // Thumbnails first: wait while they are being made.
        let (q, w) = self.queued();
        if q + w > 0 {
            self.ml.say("Waiting for thumbnails to be made.");
            // New pictures are coming: ask again, so that the newest still go first.
            *ahead = Ahead::default();
            self.ml.nap(Duration::from_secs(5));
            return;
        }
        // New pictures first; then, once, pictures an older face finder looked at
        // (faces::DETECT_VERSION): only faces it missed are added, nothing is changed.
        let (recheck, todo) = self.face_jobs(active, &model, ahead);
        // Nothing new is left: what is owed comes before all other work, and before names from the
        // decisions file count as answers. Then asked again: more may have come meanwhile.
        if settled && (owed.any() && todo.is_empty() || owed.fresh() && recheck) && self.settle_owed(owed, &libraries) {
            return;
        }
        if !owed.fresh() {
            self.note_first_scan(recheck);
        }
        if todo.is_empty() {
            self.ml.say("Up to date.");
            // Faces are done: AI tags get the thread (and the memory: the face models are
            // unloaded while the picture model is in use, and loaded again afterwards).
            if self.lookalike_step() {
                return;
            }
            self.fetch_tag_model();
            if self.tag_step(engine) {
                return;
            }
            self.ml.nap(Duration::from_secs(60));
            return;
        }
        self.ml.say(if recheck { "Checking older photos for faces missed before." } else { "Looking for faces." });
        let Some(eng) = engine.as_mut() else { return };
        let mut changed = std::collections::BTreeSet::new();
        let (mut pictures, mut new) = (0, 0);
        self.with_db(|ix| owed.note(ix));
        for (thumb, scoped_model) in todo {
            if self.stopped() || !self.faces_on() {
                break;
            }
            // The re-check runs only while nothing new is waiting.
            if recheck && self.queued() != (0, 0) {
                break;
            }
            let found = match self.thumb_file(&thumb, 1024).and_then(|(p, _)| std::fs::read(p).ok()) {
                Some(bytes) => match look(eng.as_mut(), &bytes) {
                    Ok(f) => f,
                    // Shown, not swallowed: a silent error here once made every photo "no faces".
                    Err(err) => {
                        eprintln!("faces: {thumb}: {err}");
                        self.ml.say(format!("Couldn't look for faces in a photo: {err}"));
                        Vec::new()
                    }
                },
                // No thumbnail (cleared from the cache): noted as done, it comes back if remade.
                None => Vec::new(),
            };
            if recheck {
                new += self.with_db(|ix| faces::add_new(ix, &thumb, &scoped_model, &found)).unwrap_or(0);
            } else {
                new += self.with_db(|ix| faces::keep(ix, &thumb, &scoped_model, &found)).map_or(0, |()| found.len());
            }
            self.ml.bg.finished(super::progress::Kind::Faces);
            pictures += 1;
            changed.insert(scoped_model);
        }
        let now = Instant::now();
        owed.round(now, pictures, new, changed, !recheck);
        owed.turn(now, self.every_round(now, owed, &libraries), false, &libraries, |m, t| self.regroup_library(m, t));
        self.with_db(|ix| owed.end(ix));
    }
}

/// What the worker groups now: each library somebody chose, or the whole server with `engine`'s model.
fn libraries<'a>(kept: &'a Option<Active>, engine: &'a str) -> Vec<Library<'a>> {
    match kept {
        Some(k) => k.thumbs.iter().map(|(model, thumbs)| (model.as_str(), Some(thumbs))).collect(),
        None => vec![(engine, None)],
    }
}

/// Finds faces in a thumbnail (JPEG/PNG bytes) and embeds them.
fn look(eng: &mut dyn Engine, bytes: &[u8]) -> Result<Vec<faces::Found>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?.to_rgb8();
    look_img(eng, &img)
}

/// [`look`] on a decoded picture.
fn look_img(eng: &mut dyn Engine, img: &image::RgbImage) -> Result<Vec<faces::Found>, String> {
    let (w, h) = img.dimensions();
    let mut out = Vec::new();
    for d in eng.detect(img)? {
        let crop = align(img, &d.kps);
        let mut emb = eng.embed(&crop)?;
        let n = emb.iter().map(|x| x * x).sum::<f32>().sqrt();
        if n > 0.0 {
            emb.iter_mut().for_each(|x| *x /= n);
        }
        out.push(faces::Found { x: d.x / w as f32, y: d.y / h as f32, w: d.w / w as f32, h: d.h / h as f32, score: d.score, px: d.w.min(d.h), emb });
    }
    Ok(out)
}

/// A face the detector found, in pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Det {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub score: f32,
    /// Eyes (right, left as seen), nose, mouth corners.
    pub kps: [[f32; 2]; 5],
}

/// A face detector + embedder.
pub trait Engine: Send {
    fn detect(&mut self, img: &image::RgbImage) -> Result<Vec<Det>, String>;
    /// The embedding of a 112×112 aligned face.
    fn embed(&mut self, face: &image::RgbImage) -> Result<Vec<f32>, String>;
}

/// The lowest detection score kept.
pub const MIN_SCORE: f32 = 0.7;

/// Boxes overlapping a stronger one by more than this IoU are dropped as duplicates. Measured on a
/// photo of two close faces: the neighbour's box overlapped the stronger face by 0.377 (a real
/// second face, wrongly dropped at the old 0.3), while extra boxes on one face overlap their best
/// box by 0.82 or more. 0.5 sits safely between.
pub const NMS_IOU: f32 = 0.5;

/// YuNet's raw outputs for one stride: class, objectness, box (4) and landmarks (10) per cell.
pub struct YuStride<'a> {
    pub stride: usize,
    pub cls: &'a [f32],
    pub obj: &'a [f32],
    pub bbox: &'a [f32],
    pub kps: &'a [f32],
}

/// Decodes YuNet (2023mar) outputs for an input of `w`×`h` (multiples of 32), as OpenCV's
/// FaceDetectorYN does, then drops duplicate boxes (IoU > `NMS_IOU`).
pub fn yunet_decode(strides: &[YuStride], w: usize, h: usize, min_score: f32) -> Vec<Det> {
    let mut out = Vec::new();
    for s in strides {
        let (cols, rows) = (w / s.stride, h / s.stride);
        let st = s.stride as f32;
        for r in 0..rows {
            for c in 0..cols {
                let i = r * cols + c;
                if i >= s.cls.len() || i >= s.obj.len() || i * 4 + 3 >= s.bbox.len() || i * 10 + 9 >= s.kps.len() {
                    continue;
                }
                let score = (s.cls[i].clamp(0.0, 1.0) * s.obj[i].clamp(0.0, 1.0)).sqrt();
                if score < min_score {
                    continue;
                }
                let cx = (c as f32 + s.bbox[i * 4]) * st;
                let cy = (r as f32 + s.bbox[i * 4 + 1]) * st;
                let bw = s.bbox[i * 4 + 2].exp() * st;
                let bh = s.bbox[i * 4 + 3].exp() * st;
                let mut kps = [[0f32; 2]; 5];
                for (n, k) in kps.iter_mut().enumerate() {
                    *k = [(s.kps[i * 10 + 2 * n] + c as f32) * st, (s.kps[i * 10 + 2 * n + 1] + r as f32) * st];
                }
                out.push(Det { x: cx - bw / 2.0, y: cy - bh / 2.0, w: bw, h: bh, score, kps });
            }
        }
    }
    nms(out, NMS_IOU)
}

fn iou(a: &Det, b: &Det) -> f32 {
    let ix = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let iy = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    if ix <= 0.0 || iy <= 0.0 {
        return 0.0;
    }
    let inter = ix * iy;
    inter / (a.w * a.h + b.w * b.h - inter)
}

/// Non-maximum suppression: the best box of each overlapping set.
pub fn nms(mut d: Vec<Det>, t: f32) -> Vec<Det> {
    d.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut keep: Vec<Det> = Vec::new();
    for x in d {
        if keep.iter().all(|k| iou(k, &x) <= t) {
            keep.push(x);
        }
    }
    keep
}

/// Where the five landmarks go in a 112×112 face (the ArcFace template, as OpenCV's alignCrop).
pub const TEMPLATE: [[f32; 2]; 5] = [[38.2946, 51.6963], [73.5318, 51.5014], [56.0252, 71.7366], [41.5493, 92.3655], [70.7299, 92.2041]];

/// The least-squares similarity transform (rotation, uniform scale, shift; no mirroring) taking
/// `src` to `dst`: `[a, b, tx, ty]` for x' = a·x − b·y + tx, y' = b·x + a·y + ty.
pub fn similarity_transform(src: &[[f32; 2]; 5], dst: &[[f32; 2]; 5]) -> [f32; 4] {
    let n = src.len() as f32;
    let ms = src.iter().fold([0.0, 0.0], |m, p| [m[0] + p[0] / n, m[1] + p[1] / n]);
    let md = dst.iter().fold([0.0, 0.0], |m, p| [m[0] + p[0] / n, m[1] + p[1] / n]);
    let (mut num_a, mut num_b, mut den) = (0.0f32, 0.0f32, 0.0f32);
    for (s, d) in src.iter().zip(dst) {
        let (sx, sy, dx, dy) = (s[0] - ms[0], s[1] - ms[1], d[0] - md[0], d[1] - md[1]);
        num_a += sx * dx + sy * dy;
        num_b += sx * dy - sy * dx;
        den += sx * sx + sy * sy;
    }
    if den == 0.0 {
        return [1.0, 0.0, md[0] - ms[0], md[1] - ms[1]];
    }
    let (a, b) = (num_a / den, num_b / den);
    [a, b, md[0] - (a * ms[0] - b * ms[1]), md[1] - (b * ms[0] + a * ms[1])]
}

/// The 112×112 face for landmarks `kps` (bilinear; black outside the picture).
pub fn align(img: &image::RgbImage, kps: &[[f32; 2]; 5]) -> image::RgbImage {
    let [a, b, tx, ty] = similarity_transform(kps, &TEMPLATE);
    let k = a * a + b * b;
    let (w, h) = (img.width() as i64, img.height() as i64);
    let px = |x: i64, y: i64| -> [f32; 3] {
        if x < 0 || y < 0 || x >= w || y >= h {
            return [0.0; 3];
        }
        let p = img.get_pixel(x as u32, y as u32).0;
        [p[0] as f32, p[1] as f32, p[2] as f32]
    };
    image::RgbImage::from_fn(112, 112, |u, v| {
        if k == 0.0 {
            return image::Rgb([0, 0, 0]);
        }
        // Back from the face to the picture: the inverse of the similarity.
        let (du, dv) = (u as f32 - tx, v as f32 - ty);
        let sx = (a * du + b * dv) / k;
        let sy = (-b * du + a * dv) / k;
        let (x0, y0) = (sx.floor() as i64, sy.floor() as i64);
        let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
        let (p00, p10, p01, p11) = (px(x0, y0), px(x0 + 1, y0), px(x0, y0 + 1), px(x0 + 1, y0 + 1));
        let mut o = [0u8; 3];
        for c in 0..3 {
            let top = p00[c] * (1.0 - fx) + p10[c] * fx;
            let bot = p01[c] * (1.0 - fx) + p11[c] * fx;
            o[c] = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
        }
        image::Rgb(o)
    })
}

/// A picture as YuNet takes it: BGR, 0..255, NCHW, padded to multiples of 32.
/// YuNet (2023mar) takes exactly this square input: the ONNX file fixes it at 640×640, so any
/// other size fails with "Got invalid dimensions for input" (which left People finding no faces).
pub const YUNET_SIZE: usize = 640;

/// The picture scaled to fit YUNET_SIZE (aspect kept, padded right/bottom with black), as BGR
/// NCHW, plus the scale used: divide detections by it to get back to the picture's pixels.
pub fn yunet_input(img: &image::RgbImage) -> (f32, Vec<f32>) {
    let n = YUNET_SIZE;
    let scale = n as f32 / img.width().max(img.height()).max(1) as f32;
    let (w, h) =
        (((img.width() as f32 * scale).round() as u32).clamp(1, n as u32), ((img.height() as f32 * scale).round() as u32).clamp(1, n as u32));
    let small = image::imageops::resize(img, w, h, image::imageops::FilterType::Triangle);
    let mut v = vec![0f32; 3 * n * n];
    for (x, y, p) in small.enumerate_pixels() {
        let i = y as usize * n + x as usize;
        v[i] = p.0[2] as f32;
        v[n * n + i] = p.0[1] as f32;
        v[2 * n * n + i] = p.0[0] as f32;
    }
    (scale, v)
}

/// A 112×112 face as an embedder takes it: RGB NCHW; AuraFace scaled to −1..1, SFace 0..255.
pub fn embed_input(face: &image::RgbImage, model: &str) -> Vec<f32> {
    let n = 112 * 112;
    let mut v = vec![0f32; 3 * n];
    for (x, y, p) in face.enumerate_pixels() {
        let i = y as usize * 112 + x as usize;
        for c in 0..3 {
            let val = p.0[c] as f32;
            v[c * n + i] = if model == "sface" { val } else { (val - 127.5) / 127.5 };
        }
    }
    v
}

#[cfg(not(feature = "ml"))]
fn load_engine(_dir: &Path, _model: &str, _threads: usize) -> Result<Box<dyn Engine>, String> {
    Err("This server was built without face recognition (the `ml` feature): faces can't be found.".into())
}

#[cfg(feature = "ml")]
fn load_engine(dir: &Path, model: &str, threads: usize) -> Result<Box<dyn Engine>, String> {
    onnx::Onnx::load(dir, model, threads).map(|e| Box::new(e) as Box<dyn Engine>)
}

#[cfg(feature = "ml")]
mod onnx {
    use std::path::Path;

    use ort::session::Session;
    use ort::value::Tensor;

    use super::{Det, Engine, MIN_SCORE, YUNET_SIZE, YuStride, embed_input, model_file, yunet_decode, yunet_input};

    pub struct Onnx {
        det: Session,
        emb: Session,
        model: String,
    }

    fn e(x: impl std::fmt::Display) -> String {
        format!("ONNX Runtime: {x}")
    }

    fn session(path: &Path, threads: usize) -> Result<Session, String> {
        Session::builder().map_err(e)?.with_intra_threads(threads).map_err(e)?.commit_from_file(path).map_err(e)
    }

    impl Onnx {
        pub fn load(dir: &Path, model: &str, threads: usize) -> Result<Onnx, String> {
            let f = |n: &str| model_file(n).map(|m| dir.join(m.file)).ok_or_else(|| format!("unknown model {n}"));
            Ok(Onnx { det: session(&f("yunet")?, threads)?, emb: session(&f(model)?, threads)?, model: model.to_string() })
        }
    }

    impl Engine for Onnx {
        fn detect(&mut self, img: &image::RgbImage) -> Result<Vec<Det>, String> {
            let (scale, data) = yunet_input(img);
            let n = YUNET_SIZE;
            let t = Tensor::from_array(([1usize, 3, n, n], data)).map_err(e)?;
            let out = self.det.run(ort::inputs![t]).map_err(e)?;
            let mut got: Vec<(usize, [Vec<f32>; 4])> = Vec::new();
            for s in [8usize, 16, 32] {
                let mut part: [Vec<f32>; 4] = Default::default();
                for (k, name) in ["cls", "obj", "bbox", "kps"].iter().enumerate() {
                    let v = out.get(format!("{name}_{s}").as_str()).ok_or_else(|| format!("YuNet: no output {name}_{s}"))?;
                    let (_, d) = v.try_extract_tensor::<f32>().map_err(e)?;
                    part[k] = d.to_vec();
                }
                got.push((s, part));
            }
            let strides: Vec<YuStride> = got.iter().map(|(s, p)| YuStride { stride: *s, cls: &p[0], obj: &p[1], bbox: &p[2], kps: &p[3] }).collect();
            let mut found = yunet_decode(&strides, n, n, MIN_SCORE);
            for d in &mut found {
                d.x /= scale;
                d.y /= scale;
                d.w /= scale;
                d.h /= scale;
                d.kps.iter_mut().for_each(|k| k.iter_mut().for_each(|c| *c /= scale));
            }
            Ok(found)
        }

        fn embed(&mut self, face: &image::RgbImage) -> Result<Vec<f32>, String> {
            let t = Tensor::from_array(([1usize, 3, 112, 112], embed_input(face, &self.model))).map_err(e)?;
            let out = self.emb.run(ort::inputs![t]).map_err(e)?;
            let (_, d) = out[0].try_extract_tensor::<f32>().map_err(e)?;
            Ok(d.to_vec())
        }
    }
}

#[cfg(all(test, feature = "ml"))]
#[path = "faces_eval.rs"]
mod faces_eval;

#[cfg(test)]
mod nms_tests {
    use super::{Det, NMS_IOU, nms};

    fn det(x: f32, w: f32, score: f32) -> Det {
        Det { x, y: 0.0, w, h: 100.0, score, kps: [[0.0; 2]; 5] }
    }

    #[test]
    fn close_faces_kept_duplicates_merged() {
        // Two 100x100 boxes shifted by 45: IoU = 55/145 = 0.379 -> both kept.
        assert_eq!(nms(vec![det(0.0, 100.0, 0.9), det(45.0, 100.0, 0.8)], NMS_IOU).len(), 2);
        // Shifted by 8: IoU = 92/108 = 0.852 -> merged, strongest kept.
        let m = nms(vec![det(8.0, 100.0, 0.7), det(0.0, 100.0, 0.9)], NMS_IOU);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].score, 0.9);
    }
}
