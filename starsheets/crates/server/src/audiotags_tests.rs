//! audiotags.rs: reading ffprobe's tags, and the routes (access, kinds, cover, kept per version)
//! with small sound files made by the real FFmpeg.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::process::Command;

use serde_json::json;

use super::*;
use crate::tests::{cookie_of, owned, post, send};

#[test]
fn reads_tags_in_any_case_and_from_streams() {
    let v = json!({
        "streams": [{"codec_type": "audio", "tags": {"ARTIST": "Stream Artist", "ALBUM": "Stream Album"}}],
        "format": {"duration": "12.5", "tags": {"TITLE": " Song ", "track": "3/12", "artist": "  "}}
    });
    let t = parse_tags(&v);
    assert_eq!(t["title"], "Song");
    assert_eq!(t["artist"], "Stream Artist", "an empty format tag falls back to the stream's");
    assert_eq!(t["album"], "Stream Album");
    assert_eq!((t["track"].as_u64(), t["length"].as_f64()), (Some(3), Some(12.5)));
    let none = parse_tags(&json!({"format": {"duration": "N/A", "tags": {"track": "x"}}}));
    assert_eq!(none, json!({"title": null, "artist": null, "album": null, "track": null, "length": null}));
    assert!(is_audio_name("A.MP3") && is_audio_name("b.opus") && !is_audio_name("c.mp4") && !is_audio_name("mp3"));
}

/// A one-second tone in `ext`, with tags, and a cover picture when `cover` (for formats that hold one).
fn make(dir: &std::path::Path, ext: &str, title: &str, cover: bool) -> Vec<u8> {
    let out = dir.join(format!("{title}.{ext}"));
    let png = dir.join("cover.png");
    if cover && !png.exists() {
        let o = Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i", "color=c=red:s=600x400:d=1", "-frames:v", "1"])
            .arg(&png)
            .output()
            .unwrap();
        assert!(o.status.success(), "ffmpeg makes the cover picture: {}", String::from_utf8_lossy(&o.stderr));
    }
    let mut c = Command::new("ffmpeg");
    c.args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=1"]);
    if cover {
        c.arg("-i").arg(&png).args(["-map", "0:a", "-map", "1:v", "-c:v", "copy", "-disposition:v", "attached_pic"]);
        if ext == "mp3" {
            c.args(["-id3v2_version", "3"]);
        }
    }
    c.args(["-metadata", &format!("title={title}"), "-metadata", "artist=The Band", "-metadata", "album=First Album", "-metadata", "track=4/10"]);
    if ext == "opus" {
        c.args(["-c:a", "libopus"]);
    }
    let o = c.arg(&out).output().unwrap();
    assert!(o.status.success(), "ffmpeg makes {ext}: {}", String::from_utf8_lossy(&o.stderr));
    std::fs::read(out).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn routes() {
    let tmp = std::env::temp_dir().join(format!("audiotags-test-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let (app, ip, boss) = owned().await;
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "Ann", "password": "annpassword"})).await.status, 200);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let up = |name: &str| format!("/api/files?name={name}&as_is=1");
    let id = |g: crate::tests::Got| g.json["id"].as_str().unwrap().to_string();

    // Every kind in the plan: tags read; mp3, m4a and flac carry a cover.
    for (ext, cover) in [("mp3", true), ("m4a", true), ("flac", true), ("ogg", false), ("opus", false), ("wav", false)] {
        let bytes = make(&tmp, ext, "Tune", cover);
        let f = id(send(&app, &ip, "POST", &up(&format!("tune.{ext}")), &boss, &[], bytes).await);
        let g = send(&app, &ip, "GET", &format!("/api/files/{f}/tags"), &boss, &[], vec![]).await;
        assert_eq!(g.status, 200, "{ext}: {}", g.json);
        if ext != "wav" {
            assert_eq!(
                (g.json["title"].as_str(), g.json["artist"].as_str(), g.json["album"].as_str()),
                (Some("Tune"), Some("The Band"), Some("First Album")),
                "{ext}: {}",
                g.json
            );
            assert_eq!(g.json["track"], 4, "{ext}");
        }
        assert!((g.json["length"].as_f64().unwrap() - 1.0).abs() < 0.2, "{ext}: {}", g.json);
        assert_eq!(g.json["has_cover"], cover, "{ext}: {}", g.json);
        let c = send(&app, &ip, "GET", &format!("/api/files/{f}/cover"), &boss, &[], vec![]).await;
        if cover {
            assert_eq!((c.status, &c.bytes[1..4]), (200, b"PNG".as_slice()), "{ext}");
            assert_eq!(c.headers[axum::http::header::CONTENT_TYPE], "image/png");
            let (w, h) = crate::thumbs::png_size(&c.bytes).unwrap();
            assert!(w.max(h) <= 256 && w > h, "{ext}: scaled down, shape kept: {w}x{h}");
        } else {
            assert_eq!(c.status, 404, "{ext}");
        }
    }

    // Same check as the file itself: no access, nothing; only sound files.
    let song = id(send(&app, &ip, "POST", &up("one.mp3"), &boss, &[], make(&tmp, "mp3", "One", true)).await);
    for url in [format!("/api/files/{song}/tags"), format!("/api/files/{song}/cover")] {
        assert_eq!(send(&app, &ip, "GET", &url, &ann, &[], vec![]).await.status, 403, "{url}");
    }
    let doc = id(send(&app, &ip, "POST", &up("notes.txt"), &boss, &[], b"hello".to_vec()).await);
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{doc}/tags"), &boss, &[], vec![]).await.status, 415);
    let junk = id(send(&app, &ip, "POST", &up("junk.mp3"), &boss, &[], b"not sound".to_vec()).await);
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{junk}/tags"), &boss, &[], vec![]).await.status, 422);

    // Kept per file version: asked again, the kept answer; a changed file, read again.
    let at = format!("/api/files/{song}/tags");
    assert_eq!(send(&app, &ip, "GET", &at, &boss, &[], vec![]).await.json["title"], "One");
    assert!(dir(&app.store).join(format!("{song}.png")).exists(), "the cover is kept");
    let new = make(&tmp, "mp3", "Two", false);
    assert_eq!(send(&app, &ip, "PUT", &format!("/api/files/{song}"), &boss, &[("if-match", "*")], new).await.status, 200);
    let g = send(&app, &ip, "GET", &at, &boss, &[], vec![]).await;
    assert_eq!((g.json["title"].as_str(), g.json["has_cover"].as_bool()), (Some("Two"), Some(false)), "{}", g.json);
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{song}/cover"), &boss, &[], vec![]).await.status, 404);
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Card 384: counts and virtual time, never a wall-clock bar (19 Dec: a starved busy child ran only
/// 1.149 s against a 2 s bar). `playable::script` answers every progress read and every 50 ms nap on
/// this thread, so a loaded box changes nothing: the give-up point is a POLL COUNT.
#[test]
fn probe_wait_gives_up_only_when_nothing_moves() {
    use crate::playable::{script, wait_progress};
    use std::time::Duration;
    let spawn = |sh: &str| Command::new("sh").args(["-c", sh]).spawn().unwrap();
    // A quick child finishes within the stall time (real child, real clock; stall 5 s is far away).
    assert_eq!(wait_progress(&mut spawn("exit 0"), Duration::from_secs(5), Duration::from_secs(60)), Ok(true));
    assert_eq!(wait_progress(&mut spawn("exit 3"), Duration::from_secs(5), Duration::from_secs(60)), Ok(false));
    // A reply to every poll with a fresh number is progress; a script that is asked far too often means
    // the wait never gave up (the mutant), so it fails here instead of hanging.
    let moving = |upto: usize| {
        move |n: usize| {
            assert!(n < 5000, "never gave up");
            Some((n.min(upto) as u64, 0))
        }
    };
    let stall = Duration::from_millis(600); // 12 naps of 50 ms
    let run = |child: &mut std::process::Child, upto: usize, stall: Duration, limit: Duration| {
        let (r, polls, took) = script::run(moving(upto), || wait_progress(child, stall, limit));
        assert!(child.try_wait().unwrap().is_some(), "a child given up on is killed and reaped");
        (r.is_err(), polls, took)
    };
    // Nothing moves from the first read (a sleeping child: no CPU, no reads): given up after exactly the
    // stall time, 12 naps after the one read that saw the (unchanging) numbers.
    let (gave_up, polls, took) = run(&mut spawn("sleep 30"), 0, stall, Duration::from_secs(60));
    assert_eq!((gave_up, polls, took), (true, 13, Duration::from_millis(600)), "nothing moves: given up after the stall time");
    // It keeps moving for 100 reads (5 s of virtual time, far more than the stall time): not given up
    // while it moves, then given up the stall time after the LAST change.
    let (gave_up, polls, took) = run(&mut spawn("sleep 30"), 100, stall, Duration::from_secs(60));
    assert_eq!((gave_up, polls, took), (true, 112, Duration::from_millis(5550)), "moving: given up only after it stopped moving");
    // Always moving: only the overall limit ends it (2 s = 40 naps after the first read).
    let (gave_up, polls, took) = run(&mut spawn("sleep 30"), usize::MAX, stall, Duration::from_secs(2));
    assert_eq!((gave_up, polls, took), (true, 41, Duration::from_secs(2)), "always moving: the overall limit ends it");
}
