//! Card 390 S2 (review MUST 5): the whole Look-alikes answer of a person who is NOT the owner of
//! some copies and may not edit them is the one the build gave before the sidecars were read
//! once, 8 at a time. Every place that read a sidecar keeps its own gate: another person's
//! edited, rated or unreadable sidecar must change nothing it did not change before.
//!
//! The scene: Ben's folder ben/T (a.jpg, b.jpg, a re-save pair) is shared with Dan to VIEW.
//! b.jpg has a sidecar with a typed date; a.jpg's sidecar is a link (can't be read).
//! Dan has his own d.jpg (identical to Ben's a.jpg, with his own typed date) and e.jpg, a colour
//! change of it. The fixture is the answer the build gave on main before card 390 S2.

use super::http::{get, send};
use super::lookalike_keep_moves_tests::{EXIF, ids_of, set_side};
use super::lookalike_v3_tests::{app_with, only_pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

const FIXTURE: &str = include_str!("lookalikes_viewer_s390b.json");

/// Fields that differ from run to run whatever the code: the clock, and the stamp (a hash over
/// the file ids, which are new on every run), the files' times. Ids are put back as the file's
/// path; a file time written out ("...Z", the oldest-file check's value) is blanked too.
const BLANK: [&str; 5] = ["stamp", "saved", "built", "modified", "pid"];

fn clock(s: &str) -> bool {
    s.len() == 20 && s.ends_with('Z') && s.as_bytes()[10] == b'T'
}

fn normal(v: &Value, ids: &HashMap<String, String>) -> Value {
    let mut text = v.to_string();
    for (path, id) in ids {
        text = text.replace(&format!("\"{id}\""), &format!("\"<{path}>\""));
        text = text.replace(&format!("f:{id}\""), &format!("f:<{path}>\""));
    }
    let mut v: Value = serde_json::from_str(&text).unwrap();
    fn blank(v: &mut Value) {
        match v {
            Value::Object(m) => {
                for (k, x) in m.iter_mut() {
                    if BLANK.contains(&k.as_str()) { *x = json!("-") } else { blank(x) }
                }
            }
            Value::Array(a) => a.iter_mut().for_each(blank),
            Value::String(s) if clock(s) => *s = "-".into(),
            _ => {}
        }
    }
    blank(&mut v);
    v
}

pub(super) async fn viewer_scene(what: &str) -> (Shared, HashMap<String, String>) {
    let f = [("ben/T/a.jpg", (80, 60)), ("ben/T/b.jpg", (72, 54)), ("dan/D/d.jpg", (80, 60)), ("dan/D/e.jpg", (64, 48))];
    let (app, th) = app_with(what, &["ada", "ben", "dan"], &f).await;
    only_pairs(&app, &th, &[("ben/T/a.jpg", "ben/T/b.jpg", "saved"), ("dan/D/d.jpg", "dan/D/e.jpg", "colours")]).await;
    set_side(&app, "ben/T/b.jpg", &[(EXIF, "exif", "DateTimeOriginal", "2020:03:03 03:03:03")]);
    set_side(&app, "dan/D/d.jpg", &[(EXIF, "exif", "DateTimeOriginal", "2019:02:02 02:02:02")]);
    std::os::unix::fs::symlink(app.store.full("ben/T/b.jpg"), app.store.full("ben/T/a.jpg.xmp")).unwrap();
    let _ = app.store.synced_folders();
    let ok = send(&app, "POST", "/api/folders/sharing?path=ben%2FT", Some("ben"), &[], &json!({"people": {"dan": "view"}}).to_string()).await;
    assert_eq!(ok.status, 200, "{}", ok.json);
    (app, th)
}

/// Dan's whole answer, once it is fresh.
pub(super) async fn dans_answer(app: &Shared) -> Value {
    let t = std::time::Instant::now();
    loop {
        let r = get(app, "/api/photos/lookalikes", Some("dan"), &[]).await;
        let s = r.json.to_string();
        if r.status == 200 && r.json["refreshing"] != json!(true) && s.contains("e.jpg") {
            return r.json;
        }
        assert!(t.elapsed() < std::time::Duration::from_secs(30), "dan never fresh: {}", r.json);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn a_viewers_whole_answer_is_the_one_before_the_sidecars_were_gathered() {
    let (app, _) = viewer_scene("s390b-viewer").await;
    let got = normal(&dans_answer(&app).await, &ids_of(&app));
    let want: Value = serde_json::from_str(FIXTURE).expect("lookalikes_viewer_s390b.json is not JSON");
    assert_eq!(got, want, "Dan's answer changed. Now:\n{got}\n");
}

/// Card 390 S3a: the same whole answer with no stored date facts and with facts for other sizes
/// and times only (all ignored). This scene's index rows hold no date, so its builds store no
/// fact: its "full" table is the empty one (a full table on dated pictures:
/// `date_facts_tests::the_answer_is_the_same_with_empty_full_and_other_facts`).
#[tokio::test]
async fn a_viewers_whole_answer_is_the_same_whatever_date_facts_are_stored() {
    let (app, _) = viewer_scene("s390c-viewer").await;
    let want: Value = serde_json::from_str(FIXTURE).expect("lookalikes_viewer_s390b.json is not JSON");
    for state in ["empty", "other"] {
        super::date_facts_tests::facts_state(&app, state);
        let got = normal(&dans_answer(&app).await, &ids_of(&app));
        assert_eq!(got, want, "{state}: Dan's answer changed. Now:\n{got}\n");
    }
}

/// Card 390 S3b: Dan's whole answer (the fixture) with no kept details files, with the ones Ada
/// kept first (she owns the server and sees Ben's and Dan's files: her build keeps Ben's), and
/// with copies for other keys only (ignored). The rows record the details files (the walk).
#[tokio::test]
async fn a_viewers_whole_answer_is_the_same_whatever_details_files_are_kept() {
    let (app, _) = viewer_scene("s390g-viewer").await;
    let want: Value = serde_json::from_str(FIXTURE).expect("lookalikes_viewer_s390b.json is not JSON");
    super::side_facts_tests::index_sides(&app);
    for state in ["empty", "ada", "full", "other"] {
        if state == "ada" {
            super::lookalike_giver_tests::fresh(&app, "ada", "b.jpg").await;
        } else {
            super::side_facts_tests::sides_state(&app, state);
        }
        let got = normal(&dans_answer(&app).await, &ids_of(&app));
        assert_eq!(got, want, "{state}: Dan's answer changed. Now:\n{got}\n");
    }
}
