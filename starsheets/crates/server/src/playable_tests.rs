//! playable.rs: which videos are repackaged and which converted, the limits, and the routes
//! (access, one job at a time, the ready copy) with fake FFmpeg tools.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::json;

use super::*;
use crate::tests::{cookie_of, owned, post, send};

fn probe(video: Option<&str>, audio: Option<&str>, secs: Option<f64>) -> Probe {
    Probe { video: video.map(String::from), audio: audio.map(String::from), duration: secs }
}

const GB: u64 = 1 << 30;

#[test]
fn reads_ffprobe_answer() {
    let v = json!({
        "streams": [
            {"codec_type": "video", "codec_name": "mjpeg", "disposition": {"attached_pic": 1}},
            {"codec_type": "video", "codec_name": "HEVC", "disposition": {"attached_pic": 0}},
            {"codec_type": "audio", "codec_name": "ac3"},
            {"codec_type": "audio", "codec_name": "aac"}
        ],
        "format": {"duration": "61.500000"}
    });
    assert_eq!(parse_probe(&v), probe(Some("hevc"), Some("ac3"), Some(61.5)), "cover pictures aren't the video");
    assert_eq!(parse_probe(&json!({"format": {"duration": "N/A"}})), probe(None, None, None));
}

#[test]
fn repackage_or_convert() {
    let max = 10 * GB;
    // Browser-safe picture: repackaged, sound copied when safe, else turned into AAC.
    let p = decide(&probe(Some("h264"), Some("aac"), Some(60.0)), GB, max).unwrap();
    assert_eq!((p.mode(), p.copy_audio, p.has_audio), ("repackage", true, true));
    let p = decide(&probe(Some("h264"), Some("ac3"), Some(60.0)), GB, max).unwrap();
    assert_eq!((p.mode(), p.copy_audio), ("repackage", false));
    for v in ["vp9", "av1"] {
        assert_eq!(decide(&probe(Some(v), None, None), GB, max).unwrap().mode(), "repackage", "{v}");
    }
    // Anything else is converted.
    for v in ["hevc", "mpeg4", "wmv3", "mpeg2video"] {
        assert_eq!(decide(&probe(Some(v), Some("mp3"), Some(60.0)), GB, max).unwrap().mode(), "convert", "{v}");
    }
    // No picture: nothing to prepare.
    assert_eq!(decide(&probe(None, Some("aac"), Some(60.0)), GB, max), Err(Refused::NotVideo));
}

#[test]
fn limits() {
    let max = 10 * GB;
    let too_big = |r: Result<Plan, Refused>| matches!(r, Err(Refused::TooBig(_)));
    // Conversion: at most 4 GB and 3 hours, and a known length.
    assert!(decide(&probe(Some("hevc"), None, Some(MAX_CONVERT_SECS)), MAX_CONVERT_BYTES, 100 * GB).is_ok());
    assert!(too_big(decide(&probe(Some("hevc"), None, Some(MAX_CONVERT_SECS + 1.0)), GB, max)));
    assert!(too_big(decide(&probe(Some("hevc"), None, Some(60.0)), MAX_CONVERT_BYTES + 1, 100 * GB)));
    assert!(too_big(decide(&probe(Some("hevc"), None, None), GB, max)));
    // Repackaging: bigger files, but never more than half the store.
    assert!(decide(&probe(Some("h264"), None, Some(9.0 * 3600.0)), 5 * GB, max).is_ok());
    assert!(too_big(decide(&probe(Some("h264"), None, None), 5 * GB + 1, max)));
    assert!(too_big(decide(&probe(Some("h264"), None, None), MAX_REPACK_BYTES + 1, 100 * GB)));
}

#[test]
fn ffmpeg_is_locked_down() {
    let repack = ffmpeg_args(&Plan { copy_video: true, copy_audio: false, has_audio: true }, 123);
    let s = repack.join(" ");
    assert!(s.contains("-protocol_whitelist fd,pipe") && s.contains("-i fd:") && s.ends_with("-f mp4 fd:"), "{s}");
    assert!(s.contains("-c:v copy") && s.contains("-c:a aac") && s.contains("-fs 123"), "{s}");
    assert_eq!(repack.iter().filter(|a| *a == "-threads").count(), 2, "decoder and encoder threads both capped");
    assert!(!s.contains("libx264"));
    let args = ffmpeg_args(&Plan { copy_video: false, copy_audio: true, has_audio: false }, 9);
    let convert = args.join(" ");
    assert!(convert.contains("-c:v libx264") && convert.contains("yuv420p") && !convert.contains("-c:a"), "{convert}");
    assert!(args.iter().all(|a| !a.contains("://") && !a.starts_with("file:") && !a.starts_with('/')), "no network or paths");
    assert_eq!(progress_secs("out_time_us=2500000"), Some(2.5));
    assert_eq!(progress_secs("out_time_us=-9223372036854775807"), None);
    assert_eq!(progress_secs("progress=continue"), None);
}

#[test]
fn video_names() {
    for n in ["a.mkv", "a.MOV", "a.mp4", "a.avi", "a.wmv", "a.webm"] {
        assert!(is_video_name(n), "{n}");
    }
    for n in ["a.mp3", "a.png", "a.xlsx", "mkv"] {
        assert!(!is_video_name(n), "{n}");
    }
}

/// Held shut while a test wants the fake job to keep running.
static GATE: AtomicBool = AtomicBool::new(true);

/// The fake file's text says what is inside: "h264 aac 60" (picture, sound, seconds).
fn fake_probe(mut f: File) -> Result<Probe, String> {
    let mut s = String::new();
    f.read_to_string(&mut s).map_err(|e| e.to_string())?;
    let w: Vec<&str> = s.split_whitespace().collect();
    let some = |i: usize| w.get(i).filter(|x| **x != "-").map(|x| x.to_string());
    if w.first() == Some(&"broken") {
        return Err("This video can't be read.".into());
    }
    Ok(Probe { video: some(0), audio: some(1), duration: w.get(2).and_then(|d| d.parse().ok()) })
}

fn fake_run(_input: File, mut out: File, plan: &Plan, _max: u64, _limit: Duration, progress: &dyn Fn(f64)) -> Result<(), String> {
    progress(30.0);
    let until = Instant::now() + Duration::from_secs(20);
    while !GATE.load(Ordering::SeqCst) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    out.write_all(format!("MP4 {}", plan.mode()).as_bytes()).map_err(|e| e.to_string())
}

async fn until_settled(app: &Shared, ip: &str, url: &str, who: &str) -> Value {
    let t = std::time::Instant::now();
    // Card 185: a generous cap (only a real hang hits it), not a count of tries.
    while t.elapsed() < Duration::from_secs(60) {
        let v = send(app, ip, "GET", url, who, &[], vec![]).await.json;
        if v["state"] != "working" && v["state"] != "busy" {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("job never finished: {url}");
}

/// POSTs `url` until it isn't "busy": the last job's copy shows "ready" a moment before its
/// worker lets go of the queue (the viewers ask again the same way).
async fn start_when_free(app: &Shared, ip: &str, url: &str, who: &str) -> Value {
    let t = std::time::Instant::now();
    // Card 185: a generous cap (only a real hang hits it), not a count of tries.
    while t.elapsed() < Duration::from_secs(60) {
        let v = send(app, ip, "POST", url, who, &[], vec![]).await.json;
        if v["state"] != "busy" {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("queue never freed: {url}");
}

#[tokio::test(flavor = "multi_thread")]
async fn routes() {
    *TEST_TOOLS.lock().unwrap() = Some(Tools { probe: fake_probe, run: fake_run });
    let (app, ip, boss) = owned().await;
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "Ann", "password": "annpassword"})).await.status, 200);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let up = |name: &str| format!("/api/files?name={name}&as_is=1");
    let id = |g: crate::tests::Got| g.json["id"].as_str().unwrap().to_string();
    let hevc = id(send(&app, &ip, "POST", &up("phone.mov"), &boss, &[], b"hevc aac 120".to_vec()).await);
    let mkv = id(send(&app, &ip, "POST", &up("film.mkv"), &boss, &[], b"h264 ac3 60".to_vec()).await);
    let long = id(send(&app, &ip, "POST", &up("long.mkv"), &boss, &[], b"hevc aac 99999".to_vec()).await);
    let broken = id(send(&app, &ip, "POST", &up("bad.avi"), &boss, &[], b"broken".to_vec()).await);
    let song = id(send(&app, &ip, "POST", &up("song.mp3"), &boss, &[], b"- mp3 60".to_vec()).await);
    let at = |f: &str| format!("/api/files/{f}/playable");
    // A copy left in the storage folder from before copies moved to the cache disk.
    let old = old_dir(&app.store);
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("x.mp4"), b"left over").unwrap();

    // Same check as the file itself: no access, no copy, no status; only videos.
    for (m, url) in [("POST", at(&hevc)), ("GET", at(&hevc)), ("GET", format!("{}/raw", at(&hevc)))] {
        assert_eq!(send(&app, &ip, m, &url, &ann, &[], vec![]).await.status, 403, "{m} {url}");
    }
    assert_eq!(send(&app, &ip, "POST", &at(&song), &boss, &[], vec![]).await.status, 415);
    assert_eq!(send(&app, &ip, "GET", &at(&hevc), &boss, &[], vec![]).await.json["state"], "none", "GET only reports");
    assert_eq!(send(&app, &ip, "GET", &format!("{}/raw", at(&hevc)), &boss, &[], vec![]).await.status, 404);

    // One job at a time: while the HEVC film converts, another file is told "busy".
    GATE.store(false, Ordering::SeqCst);
    let g = send(&app, &ip, "POST", &at(&hevc), &boss, &[], vec![]).await;
    assert_eq!((g.status, g.json["state"].as_str()), (200, Some("working")), "{}", g.json);
    let mut seen = Value::Null;
    let t = std::time::Instant::now();
    while t.elapsed() < Duration::from_secs(60) {
        seen = send(&app, &ip, "GET", &at(&hevc), &boss, &[], vec![]).await.json;
        if seen["progress"].as_f64().unwrap_or(0.0) > 0.0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!((seen["mode"].as_str(), seen["progress"].as_f64()), (Some("convert"), Some(0.25)), "30 of 120 s: {seen}");
    assert_eq!(send(&app, &ip, "POST", &at(&mkv), &boss, &[], vec![]).await.json["state"], "busy");
    assert_eq!(send(&app, &ip, "POST", &at(&hevc), &boss, &[], vec![]).await.json["state"], "working", "not started twice");
    GATE.store(true, Ordering::SeqCst);
    let done = until_settled(&app, &ip, &at(&hevc), &boss).await;
    assert_eq!(done["state"], "ready", "{done}");

    // The ready copy: an MP4, byte ranges, sandboxed, never cached.
    let raw = format!("{}/raw", at(&hevc));
    let g = send(&app, &ip, "GET", &raw, &boss, &[], vec![]).await;
    assert_eq!((g.status, g.bytes.as_slice()), (200, b"MP4 convert".as_slice()));
    assert_eq!(g.headers[axum::http::header::CONTENT_TYPE], "video/mp4");
    assert_eq!(g.headers[axum::http::header::CACHE_CONTROL], "no-store");
    assert!(g.headers[axum::http::header::CONTENT_SECURITY_POLICY].to_str().unwrap().contains("sandbox"));
    assert!(g.headers[axum::http::header::CONTENT_DISPOSITION].to_str().unwrap().contains("phone.mp4"));
    let g = send(&app, &ip, "GET", &raw, &boss, &[("range", "bytes=4-6")], vec![]).await;
    assert_eq!((g.status, g.bytes.as_slice()), (206, b"con".as_slice()));
    assert!(!app.store.full("boss/phone.mp4").exists(), "copies stay out of the Drive");

    // Browser-safe picture with other sound: repackaged.
    start_when_free(&app, &ip, &at(&mkv), &boss).await;
    let done = until_settled(&app, &ip, &at(&mkv), &boss).await;
    assert_eq!(done["state"], "ready", "{done}");
    assert_eq!(send(&app, &ip, "GET", &format!("{}/raw", at(&mkv)), &boss, &[], vec![]).await.bytes, b"MP4 repackage");
    assert!(dir(&app.store).join(format!("{mkv}.mp4")).is_file(), "kept in the Photos cache folder");
    assert!(!old.exists(), "the old folder in the storage folder is gone once a copy is made");

    // Too long to convert: "download to watch", remembered rather than tried again.
    assert_eq!(start_when_free(&app, &ip, &at(&long), &boss).await["state"], "working");
    let done = until_settled(&app, &ip, &at(&long), &boss).await;
    assert_eq!(done["state"], "too_big", "{done}");
    assert!(done["message"].as_str().unwrap().contains("Download"));
    assert_eq!(send(&app, &ip, "POST", &at(&long), &boss, &[], vec![]).await.json["state"], "too_big");
    send(&app, &ip, "POST", &at(&broken), &boss, &[], vec![]).await;
    assert_eq!(until_settled(&app, &ip, &at(&broken), &boss).await["state"], "failed");

    // A changed original: the old copy is no longer served.
    assert_eq!(send(&app, &ip, "PUT", &format!("/api/files/{mkv}"), &boss, &[("if-match", "*")], b"vp9 opus 61".to_vec()).await.status, 200);
    assert_eq!(send(&app, &ip, "GET", &at(&mkv), &boss, &[], vec![]).await.json["state"], "none");
    assert_eq!(send(&app, &ip, "GET", &format!("{}/raw", at(&mkv)), &boss, &[], vec![]).await.status, 404);
    *TEST_TOOLS.lock().unwrap() = None;
}

#[tokio::test]
async fn trims_oldest_first() {
    let (app, _, _) = owned().await;
    let store = &app.store;
    let d = dir(store);
    std::fs::create_dir_all(&d).unwrap();
    for (i, name) in ["old", "mid", "new"].iter().enumerate() {
        std::fs::write(d.join(format!("{name}.mp4")), vec![0u8; 100]).unwrap();
        let ver = File::create(d.join(format!("{name}.ver"))).unwrap();
        ver.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1000 + i as u64)).unwrap();
    }
    trim(store, 200);
    let left: Vec<bool> = ["old", "mid", "new"].iter().map(|n| d.join(format!("{n}.mp4")).exists()).collect();
    assert_eq!(left, [false, true, true]);
}

#[tokio::test]
async fn copies_live_in_the_photos_cache_not_the_storage_folder() {
    let (app, _, _) = owned().await;
    let store = &app.store;
    let d = dir(store);
    assert_eq!(d, crate::photos::cache_root(store).join("playable"));
    assert_ne!(d, old_dir(store), "not the old folder inside the storage folder");
    assert!(!d.starts_with(store.root.join(".starsheets").join("playable")));
    // The Photos cache folder picked for a store on a local disk with nothing set is its own
    // "photos-cache" folder; with a volume at /cache it is /cache/photos (pick_cache's tests).
    let (picked, _) = crate::photos::pick_cache(None, true, &store.root, &store.meta(), |_| false, None, None);
    assert_eq!(picked.join("playable"), PathBuf::from("/cache/photos/playable"));
}
