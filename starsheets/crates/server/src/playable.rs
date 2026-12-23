//! Prepared copies of videos the browser can't play (cards #30 and #38, step 3 of the media plan).
//!
//! - `POST /api/files/ID/playable` starts making a playable MP4 copy of video file ID (or reports
//!   the one already made or being made); `GET` of the same address only reports. The answer is
//!   `{"state": "ready"|"working"|"busy"|"failed"|"too_big", "mode", "progress", "size", "message"}`.
//! - `GET /api/files/ID/playable/raw` is that copy's bytes, like `/raw` (byte ranges, so seeking
//!   works; the same sandbox headers).
//!
//! How a copy is made: ffprobe reads which codecs are inside. When the picture is H.264, VP9 or AV1
//! it is **repackaged** (moved into an MP4 wrapper without recompressing: fast, no quality lost;
//! sound that isn't AAC, MP3 or Opus is turned into AAC on the way, which is light). Otherwise
//! the picture is **converted** to H.264 (slow and heavy, so it has lower limits). The original is
//! never changed.
//!
//! Limits, so one film can't starve the server: one job at a time (another file's request is told
//! "busy" and asks again later); FFmpeg at the lowest CPU and disk priority, two threads, a memory
//! cap, a time limit and an output size limit; no network or file paths (input and output are
//! open file descriptors, as for video posters). A conversion is refused above MAX_CONVERT_BYTES
//! or MAX_CONVERT_SECS ("download to watch"). Copies live in the server's cache folder beside the
//! Photos index (a local disk, normally the volume at /cache), never in anyone's Drive, and together stay under the store limit (oldest watched dropped first).
//!
//! Who may: anyone who may view the file, checked on every request, including for a ready copy.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

use axum::body::Body;
use axum::http::{HeaderMap, Response};
use serde_json::{Value, json};

use crate::store::Store;
use crate::{Shared, auth, blocking, error, send_json, sharing};

/// Bumped when the way copies are made changes: older copies are made again.
const TAG: &str = "p1";
/// The store of copies, at most (STARBASE_PLAYABLE_MAX_GB overrides; plan question 2: 10 GB).
const STORE_DEFAULT: u64 = 10 * 1024 * 1024 * 1024;
/// Videos bigger or longer than this are not converted (plan question 6: 4 GB or 3 hours).
pub const MAX_CONVERT_BYTES: u64 = 4 * 1024 * 1024 * 1024;
pub const MAX_CONVERT_SECS: f64 = 3.0 * 3600.0;
/// Repackaging only copies, so it may take bigger files (still at most half the store).
pub const MAX_REPACK_BYTES: u64 = 16 * 1024 * 1024 * 1024;
/// FFprobe is given up on when it makes no progress (no CPU time, no bytes read) for this long...
const PROBE_STALL: Duration = Duration::from_secs(30);
/// ...or when it runs this long in all, however busy it looks.
const PROBE_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const REPACK_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const CONVERT_TIMEOUT: Duration = Duration::from_secs(8 * 3600);
const PROBE_MEMORY: libc::rlim_t = 512 * 1024 * 1024;
const JOB_MEMORY: libc::rlim_t = 3 * 1024 * 1024 * 1024;
/// Failed attempts remembered (so a broken file isn't tried again on every request).
const FAILED_KEPT: usize = 256;

/// Picture codecs both browsers play inside MP4 (as ffprobe names them).
const SAFE_VIDEO: &[&str] = &["h264", "vp9", "av1"];
/// Sound codecs both browsers play inside MP4.
const SAFE_AUDIO: &[&str] = &["aac", "mp3", "opus"];

/// What ffprobe found inside a file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Probe {
    pub video: Option<String>,
    pub audio: Option<String>,
    pub duration: Option<f64>,
}

/// How a copy is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// The picture is copied as it is (repackage) rather than converted to H.264.
    pub copy_video: bool,
    /// The sound is copied as it is (or there is none) rather than turned into AAC.
    pub copy_audio: bool,
    pub has_audio: bool,
}

impl Plan {
    pub fn mode(&self) -> &'static str {
        if self.copy_video { "repackage" } else { "convert" }
    }
}

/// Why no copy is made.
#[derive(Clone, Debug, PartialEq)]
pub enum Refused {
    NotVideo,
    TooBig(String),
}

/// Reads ffprobe's `-show_streams -show_format -of json` answer.
pub fn parse_probe(v: &Value) -> Probe {
    let streams = v["streams"].as_array().cloned().unwrap_or_default();
    let first = |kind: &str| {
        streams
            .iter()
            .find(|s| s["codec_type"] == kind && s["disposition"]["attached_pic"].as_i64().unwrap_or(0) == 0)
            .and_then(|s| s["codec_name"].as_str())
            .map(str::to_ascii_lowercase)
    };
    let duration = v["format"]["duration"].as_str().and_then(|d| d.parse::<f64>().ok()).filter(|d| d.is_finite() && *d >= 0.0);
    Probe { video: first("video"), audio: first("audio"), duration }
}

/// Repackage or convert, or refuse: `size` is the file's size in bytes.
pub fn decide(p: &Probe, size: u64, store_max: u64) -> Result<Plan, Refused> {
    let Some(video) = &p.video else { return Err(Refused::NotVideo) };
    let copy_video = SAFE_VIDEO.contains(&video.as_str());
    let copy_audio = p.audio.as_deref().is_none_or(|a| SAFE_AUDIO.contains(&a));
    let plan = Plan { copy_video, copy_audio, has_audio: p.audio.is_some() };
    let download = "This video is too big to prepare for the browser. Download it to watch.";
    if copy_video {
        if size > MAX_REPACK_BYTES.min(store_max / 2) {
            return Err(Refused::TooBig(download.into()));
        }
    } else if size > MAX_CONVERT_BYTES.min(store_max / 2) || p.duration.is_none_or(|d| d > MAX_CONVERT_SECS) {
        // Without a length, how long a conversion runs is unknown: refused too.
        return Err(Refused::TooBig(download.into()));
    }
    Ok(plan)
}

/// FFmpeg's arguments for `plan`: input on fd 0, the MP4 written to fd 1 (a regular file, so
/// seekable), progress lines on fd 2. `max_out` caps the output's size.
pub fn ffmpeg_args(plan: &Plan, max_out: u64) -> Vec<String> {
    let mut a: Vec<String> = [
        "-nostdin",
        "-v",
        "error",
        "-nostats",
        "-progress",
        "pipe:2",
        "-protocol_whitelist",
        "fd,pipe",
        "-max_alloc",
        "268435456",
        "-threads",
        "2",
        "-i",
        "fd:",
        "-map",
        "0:V:0",
        "-map",
        "0:a:0?",
        "-sn",
        "-dn",
        "-map_metadata",
        "-1",
        "-filter_threads",
        "1",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if plan.copy_video {
        a.extend(["-c:v", "copy"].map(String::from));
    } else {
        // At most 1920 on the long side; even sizes; the profile every browser decodes.
        let scale = "scale='if(gte(iw,ih),min(1920,iw),-2)':'if(gte(iw,ih),-2,min(1920,ih))'";
        a.extend(
            ["-vf", scale, "-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p", "-profile:v", "high"].map(String::from),
        );
    }
    if plan.has_audio {
        if plan.copy_audio {
            a.extend(["-c:a", "copy"].map(String::from));
        } else {
            a.extend(["-c:a", "aac", "-b:a", "160k", "-ac", "2"].map(String::from));
        }
    }
    a.extend(["-threads", "2", "-max_muxing_queue_size", "1024", "-fs"].map(String::from));
    a.push(max_out.to_string());
    a.extend(["-f", "mp4", "fd:"].map(String::from));
    a
}

/// Seconds done, from one `-progress` line (`out_time_us=…`), if it is one.
pub fn progress_secs(line: &str) -> Option<f64> {
    let (k, v) = line.trim().split_once('=')?;
    (k == "out_time_us" || k == "out_time_ms").then(|| v.parse::<i64>().ok()).flatten().filter(|n| *n >= 0).map(|n| n as f64 / 1e6)
}

/// Makes the copy from `input` into `out` (plan, output size cap, time limit), calling the last
/// argument with seconds done.
pub type Run = fn(File, File, &Plan, u64, Duration, &dyn Fn(f64)) -> Result<(), String>;

/// The tools that do the work (real FFmpeg; tests put in fakes).
#[derive(Clone, Copy)]
pub struct Tools {
    pub probe: fn(File) -> Result<Probe, String>,
    pub run: Run,
}

pub const FFMPEG: Tools = Tools { probe: ffprobe, run: ffmpeg };

#[cfg(test)]
pub static TEST_TOOLS: Mutex<Option<Tools>> = Mutex::new(None);

fn tools() -> Tools {
    #[cfg(test)]
    if let Some(t) = *TEST_TOOLS.lock().unwrap_or_else(|e| e.into_inner()) {
        return t;
    }
    FFMPEG
}

/// Lowest CPU and disk priority and a memory cap, in the child before it runs.
fn capped(command: &mut Command, memory: libc::rlim_t) {
    // SAFETY: the post-fork hook uses only system calls.
    unsafe {
        command.pre_exec(move || {
            let limit = libc::rlimit { rlim_cur: memory, rlim_max: memory };
            if libc::setrlimit(libc::RLIMIT_AS, &limit) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            libc::setpriority(libc::PRIO_PROCESS, 0, 19);
            // ioprio_set(IOPRIO_WHO_PROCESS, self, IOPRIO_CLASS_IDLE): best effort.
            libc::syscall(libc::SYS_ioprio_set, 1, 0, 3 << 13);
            Ok(())
        });
    }
}

fn ffprobe(file: File) -> Result<Probe, String> {
    Ok(parse_probe(&ffprobe_json(file)?))
}

/// What a running process has used so far: CPU ticks and bytes read (None once it is gone).
fn progress_of(pid: u32) -> Option<(u64, u64)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // Fields after the ")" that ends the name: state is first, utime and stime are the 12th and 13th.
    let mut f = stat.rsplit_once(')')?.1.split_whitespace().skip(11);
    let cpu = f.next()?.parse::<u64>().ok()? + f.next()?.parse::<u64>().ok()?;
    let read = std::fs::read_to_string(format!("/proc/{pid}/io"))
        .ok()
        .and_then(|io| io.lines().find_map(|l| l.strip_prefix("rchar: ")?.trim().parse::<u64>().ok()))
        .unwrap_or(0);
    Some((cpu, read))
}

/// Like `wait`, but a slow machine gets more time: the child is only given up on after `stall`
/// without progress (it nice-19, idle-I/O, so a busy build machine can starve it for a while), or
/// after `limit` in all. Killed when late. Ok(success).
pub(crate) fn wait_progress(child: &mut std::process::Child, stall: Duration, limit: Duration) -> Result<bool, String> {
    #[cfg(not(test))]
    let (start, mut seen, mut last) = (Instant::now(), None, Instant::now());
    #[cfg(test)]
    let (start, mut seen, mut last) = {
        let n = script::now().unwrap_or_else(Instant::now);
        (n, None, n)
    };
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => return Ok(status.success()),
            None => {
                let now = Instant::now();
                #[cfg(test)]
                let now = script::now().unwrap_or(now);
                let p = progress_of(child.id());
                #[cfg(test)]
                let p = script::progress().unwrap_or(p);
                if p != seen {
                    (seen, last) = (p, now);
                }
                if now.duration_since(last) >= stall || now.duration_since(start) >= limit {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("FFprobe took too long.".into());
                }
                #[cfg(test)]
                if script::nap() {
                    continue;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

/// Tests only (card 384): a scripted clock and scripted progress for `wait_progress` on THIS thread,
/// so a test shows when it gives up by counting polls and virtual time, never by how fast a loaded
/// box ran a real child. Every nap is 50 ms of virtual time and costs none.
#[cfg(test)]
pub(crate) mod script {
    use super::{Duration, Instant};
    use std::cell::RefCell;

    struct Script {
        base: Instant,
        off: Duration,
        polls: usize,
        progress: Box<dyn FnMut(usize) -> Option<(u64, u64)>>,
    }
    thread_local! { static SCRIPT: RefCell<Option<Script>> = const { RefCell::new(None) }; }

    pub(super) fn now() -> Option<Instant> {
        SCRIPT.with(|s| s.borrow().as_ref().map(|s| s.base + s.off))
    }
    pub(super) fn progress() -> Option<Option<(u64, u64)>> {
        SCRIPT.with(|s| {
            s.borrow_mut().as_mut().map(|s| {
                s.polls += 1;
                (s.progress)(s.polls)
            })
        })
    }
    pub(super) fn nap() -> bool {
        SCRIPT.with(|s| s.borrow_mut().as_mut().map(|s| s.off += Duration::from_millis(50)).is_some())
    }

    /// Runs `body` with `progress(n)` answering the n-th (1-based) progress read; returns the body's
    /// result, how many reads were made and the virtual time that passed.
    pub(crate) fn run<R>(progress: impl FnMut(usize) -> Option<(u64, u64)> + 'static, body: impl FnOnce() -> R) -> (R, usize, Duration) {
        SCRIPT.with(|s| *s.borrow_mut() = Some(Script { base: Instant::now(), off: Duration::ZERO, polls: 0, progress: Box::new(progress) }));
        let r = body();
        let s = SCRIPT.with(|s| s.borrow_mut().take()).expect("script");
        (r, s.polls, s.off)
    }
}

/// ffprobe's whole answer (streams and format with their tags), under the probe limits. Also used
/// for sound-file tags (audiotags.rs).
pub fn ffprobe_json(mut file: File) -> Result<Value, String> {
    file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let mut command = Command::new("ffprobe");
    command
        .args(["-v", "error", "-protocol_whitelist", "fd,pipe", "-show_streams", "-show_format", "-of", "json", "-i", "fd:"])
        .stdin(Stdio::from(file))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env_clear();
    capped(&mut command, PROBE_MEMORY);
    let mut child = command.spawn().map_err(|e| format!("Couldn't start FFprobe: {e}"))?;
    let stdout = child.stdout.take().ok_or("No FFprobe output.")?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.take(4 * 1024 * 1024).read_to_end(&mut bytes);
        bytes
    });
    let ok = wait_progress(&mut child, PROBE_STALL, PROBE_TIMEOUT)?;
    let bytes = reader.join().map_err(|_| "Couldn't read FFprobe's answer.")?;
    if !ok {
        return Err("This file can't be read.".into());
    }
    serde_json::from_slice(&bytes).map_err(|_| "Couldn't read FFprobe's answer.".to_string())
}

fn ffmpeg(input: File, out: File, plan: &Plan, max_out: u64, limit: Duration, progress: &dyn Fn(f64)) -> Result<(), String> {
    let mut command = Command::new("ffmpeg");
    command.args(ffmpeg_args(plan, max_out)).stdin(Stdio::from(input)).stdout(Stdio::from(out)).stderr(Stdio::piped()).env_clear();
    capped(&mut command, JOB_MEMORY);
    let mut child = command.spawn().map_err(|e| format!("Couldn't start FFmpeg: {e}"))?;
    let stderr = child.stderr.take().ok_or("No FFmpeg output.")?;
    let (send, receive) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Some(s) = progress_secs(&line) {
                let _ = send.send(s);
            }
        }
    });
    let deadline = Instant::now() + limit;
    let ok = loop {
        while let Ok(s) = receive.try_recv() {
            progress(s);
        }
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status.success(),
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Preparing this video took too long.".into());
            }
            None => std::thread::sleep(Duration::from_millis(200)),
        }
    };
    let _ = reader.join();
    if ok { Ok(()) } else { Err("This video couldn't be prepared.".into()) }
}

/// The job running now, and attempts that failed.
#[derive(Default)]
struct Jobs {
    running: Option<Running>,
    failed: HashMap<String, (String, String, bool)>,
}

#[derive(Clone)]
struct Running {
    id: String,
    version: String,
    /// None until ffprobe has said what is inside.
    mode: Option<&'static str>,
    done: f64,
    length: Option<f64>,
}

static JOBS: LazyLock<Mutex<Jobs>> = LazyLock::new(Default::default);

fn jobs() -> std::sync::MutexGuard<'static, Jobs> {
    JOBS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where prepared copies are kept: beside the Photos index and thumbnails, on the server's local
/// cache disk (normally the volume at /cache), never in the storage folder with people's files.
fn dir(store: &Store) -> PathBuf {
    static DIRS: LazyLock<Mutex<HashMap<PathBuf, PathBuf>>> = LazyLock::new(Default::default);
    let mut all = DIRS.lock().unwrap_or_else(|e| e.into_inner());
    all.entry(store.root.clone()).or_insert_with(|| crate::photolink::cache_root(store).join("playable")).clone()
}

/// Where copies were kept before they moved to the cache disk (inside the storage folder).
fn old_dir(store: &Store) -> PathBuf {
    store.meta().join("playable")
}

fn store_max() -> u64 {
    std::env::var("STARBASE_PLAYABLE_MAX_GB").ok().and_then(|v| v.parse::<u64>().ok()).map_or(STORE_DEFAULT, |g| g.saturating_mul(1 << 30))
}

/// The kept copy of `id` if it is of `version`.
fn ready(store: &Store, id: &str, version: &str) -> Option<(PathBuf, u64)> {
    let d = dir(store);
    let ver = std::fs::read_to_string(d.join(format!("{id}.ver"))).ok()?;
    let mp4 = d.join(format!("{id}.mp4"));
    let len = std::fs::symlink_metadata(&mp4).ok().filter(|m| m.is_file())?.len();
    (ver.trim() == format!("{TAG}/{version}")).then_some((mp4, len))
}

/// Drops the least recently watched copies until all fit under `max`.
fn trim(store: &Store, max: u64) {
    let Ok(rd) = std::fs::read_dir(dir(store)) else { return };
    let mut all: Vec<(SystemTime, PathBuf, u64)> = rd
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".mp4"))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let ver = e.path().with_extension("ver");
            let used = std::fs::metadata(&ver).and_then(|v| v.modified()).or_else(|_| m.modified()).ok()?;
            Some((used, e.path(), m.len()))
        })
        .collect();
    all.sort_by_key(|(t, ..)| *t);
    let mut total: u64 = all.iter().map(|(_, _, n)| n).sum();
    for (_, p, n) in all {
        if total <= max {
            break;
        }
        let _ = std::fs::remove_file(p.with_extension("ver"));
        let _ = std::fs::remove_file(&p);
        total -= n;
    }
}

/// The answer for `id` at `version` (`size` = the original's bytes).
fn status(store: &Store, id: &str, version: &str) -> Value {
    // The job list is locked BEFORE looking for the copy: a job writes its copy and only then
    // clears `running` under this lock, so either it is still listed or its copy is complete.
    // Looking first let a job finish in between, and the answer was "none" (card 233).
    let j = jobs();
    if let Some((_, len)) = ready(store, id, version) {
        return json!({"state": "ready", "size": len, "progress": 1.0});
    }
    if let Some(r) = &j.running
        && r.id == id
        && r.version == version
    {
        let progress = r.length.filter(|l| *l > 0.0).map_or(0.0, |l| (r.done / l).clamp(0.0, 0.99));
        return json!({"state": "working", "mode": r.mode, "progress": progress});
    }
    if let Some((v, msg, too_big)) = j.failed.get(id)
        && v == version
    {
        return json!({"state": if *too_big { "too_big" } else { "failed" }, "message": msg});
    }
    if j.running.is_some() {
        return json!({"state": "busy", "message": "Another video is being prepared. Try again in a moment."});
    }
    json!({"state": "none"})
}

/// Starts making the copy unless it exists, is being made, failed, or another job runs.
fn start(app: Shared, id: String, path: String, version: String, tools: Tools) -> Value {
    let now = status(&app.store, &id, &version);
    if now["state"] != "none" {
        return now;
    }
    {
        let mut j = jobs();
        if j.running.is_some() {
            drop(j);
            return status(&app.store, &id, &version);
        }
        j.running = Some(Running { id: id.clone(), version: version.clone(), mode: None, done: 0.0, length: None });
    }
    let (sid, sver) = (id.clone(), version.clone());
    let spawned = std::thread::Builder::new().name("playable".into()).spawn(move || {
        let got = make(&app.store, &sid, &path, &sver, tools);
        let mut j = jobs();
        j.running = None;
        if let Err((msg, too_big)) = got {
            if j.failed.len() >= FAILED_KEPT {
                j.failed.clear();
            }
            j.failed.insert(sid, (sver, msg, too_big));
        }
    });
    if spawned.is_err() {
        jobs().running = None;
        return json!({"state": "failed", "message": "Couldn't start preparing the video."});
    }
    status_after_start(&id, &version)
}

fn status_after_start(id: &str, version: &str) -> Value {
    let j = jobs();
    match &j.running {
        Some(r) if r.id == id && r.version == version => json!({"state": "working", "mode": r.mode, "progress": 0.0}),
        _ => json!({"state": "working", "progress": 0.0}),
    }
}

/// The job itself. Err((message, too_big)).
fn make(store: &Store, id: &str, path: &str, version: &str, tools: Tools) -> Result<(), (String, bool)> {
    let fail = |m: &str| (m.to_string(), false);
    let unchanged = |f: &File| f.metadata().ok().is_some_and(|m| m.is_file() && Store::file_version(&m) == version);
    let file = store.open_safe(path).ok_or_else(|| fail("no such file"))?;
    if !unchanged(&file) {
        return Err(fail("The video changed. Try again."));
    }
    let size = file.metadata().map(|m| m.len()).unwrap_or(u64::MAX);
    let probe = (tools.probe)(file.try_clone().map_err(|e| fail(&e.to_string()))?).map_err(|e| fail(&e))?;
    let max = store_max();
    let plan = match decide(&probe, size, max) {
        Ok(p) => p,
        Err(Refused::NotVideo) => return Err(fail("This file has no picture to play.")),
        Err(Refused::TooBig(m)) => return Err((m, true)),
    };
    if let Some(r) = jobs().running.as_mut() {
        r.mode = Some(plan.mode());
        r.length = probe.duration;
    }
    let d = dir(store);
    std::fs::create_dir_all(&d).map_err(|e| fail(&e.to_string()))?;
    // Copies made before they moved to the cache disk would only fill the storage folder: drop them.
    if old_dir(store) != d {
        let _ = std::fs::remove_dir_all(old_dir(store));
    }
    // Only one job runs, so any half-made copy left over is from a server that stopped mid-job.
    if let Ok(rd) = std::fs::read_dir(&d) {
        for e in rd.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let tmp = d.join(format!(".{id}.tmp"));
    let out = File::options().write(true).read(true).create(true).truncate(true).open(&tmp).map_err(|e| fail(&e.to_string()))?;
    // Room for this copy: the rest are trimmed to fit beside it.
    let max_out = (max / 2).min(if plan.copy_video { MAX_REPACK_BYTES } else { MAX_CONVERT_BYTES });
    let limit = if plan.copy_video { REPACK_TIMEOUT } else { CONVERT_TIMEOUT };
    let mut input = file;
    input.seek(SeekFrom::Start(0)).map_err(|e| fail(&e.to_string()))?;
    let progress = |s: f64| {
        if let Some(r) = jobs().running.as_mut() {
            r.done = s;
        }
    };
    let ran = (tools.run)(input, out, &plan, max_out, limit, &progress);
    let made = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
    let kept = ran.map_err(|e| fail(&e)).and_then(|()| {
        if made == 0 {
            return Err(fail("This video couldn't be prepared."));
        }
        if made >= max_out {
            return Err(("The prepared copy would be too big. Download the video to watch.".into(), true));
        }
        // The original changed while the copy was made: the copy is of the old one.
        if store.safe_file(path).and_then(|p| store.version_of(&p).ok()).as_deref() != Some(version) {
            return Err(fail("The video changed. Try again."));
        }
        trim(store, max.saturating_sub(made));
        let _ = std::fs::remove_file(d.join(format!("{id}.ver")));
        std::fs::rename(&tmp, d.join(format!("{id}.mp4"))).map_err(|e| fail(&e.to_string()))?;
        std::fs::write(d.join(format!("{id}.ver")), format!("{TAG}/{version}")).map_err(|e| fail(&e.to_string()))
    });
    if kept.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    kept
}

/// Video file names a copy may be made of.
pub fn is_video_name(name: &str) -> bool {
    starsheets_sync::is_video_name(name)
}

/// The file `id` for `me` (who must be able to view it): (path, version, name).
async fn find(app: &Shared, me: Option<auth::User>, id: String) -> Result<(String, String, String), Response<Body>> {
    blocking(app, move |a| {
        let acc = sharing::Access::new(&a.store, a.auth, me.as_ref());
        if acc.file_role(&id) < sharing::Role::View {
            return Err(error(403, "You don't have access to that."));
        }
        let path = sharing::Access::path_for(&a.store, a.auth, me.as_ref(), &id).ok_or_else(|| error(404, "no such file"))?;
        let full = a.store.safe_file(&path).ok_or_else(|| error(404, "no such file"))?;
        let version = a.store.version_of(&full).map_err(|_| error(404, "no such file"))?;
        let name = crate::store::base_of(&path);
        if !is_video_name(&name) {
            return Err(error(415, "Only videos can be prepared for the browser."));
        }
        Ok((path, version, name))
    })
    .await
    .unwrap_or_else(|| Err(error(500, "server error")))
}

/// GET (report) or POST (start) /api/files/ID/playable.
pub async fn route(app: &Shared, me: Option<auth::User>, id: String, begin: bool) -> Response<Body> {
    let (path, version, _) = match find(app, me, id.clone()).await {
        Ok(f) => f,
        Err(r) => return r,
    };
    let app = app.clone();
    let v = crate::lockstat::spawn_blocking(move || if begin { start(app, id, path, version, tools()) } else { status(&app.store, &id, &version) })
        .await
        .unwrap_or_else(|_| json!({"state": "failed", "message": "server error"}));
    send_json(&v, 200)
}

/// GET /api/files/ID/playable/raw: the ready copy, streamed like `/raw`.
pub async fn raw(app: &Shared, me: Option<auth::User>, id: String, headers: &HeaderMap) -> Response<Body> {
    let who = me.as_ref().map(|u| u.username.clone()).unwrap_or_default();
    let (_, version, name) = match find(app, me, id.clone()).await {
        Ok(f) => f,
        Err(r) => return r,
    };
    let Some((mp4, _)) = ready(&app.store, &id, &version) else {
        return error(404, "This video hasn't been prepared yet.");
    };
    let Ok(file) = File::open(&mp4) else { return error(404, "This video hasn't been prepared yet.") };
    // Watched now: kept longer than copies not watched for a while.
    let _ = File::options().write(true).open(mp4.with_extension("ver")).and_then(|f| f.set_modified(SystemTime::now()));
    let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
    crate::preview::stream_mp4(file, format!("{stem}.mp4"), format!("{version}-{TAG}"), who, headers).await
}

#[cfg(test)]
#[path = "playable_tests.rs"]
mod tests;
