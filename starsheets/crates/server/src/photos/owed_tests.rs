//! Card 552: when a run is owed, when it comes, and that it is never forgotten. The worker's turns are
//! taken by hand, with an engine that reads who is on a picture from its colour.

use std::collections::{BTreeSet, HashSet};
use std::time::{Duration, Instant};

use super::faces::{self, Who};
use super::http::{get, send};
use super::ml::{Det, Engine, FaceTurn};
use super::owed::{KEY, LONGEST, Library, Owed};
use super::*;
use crate::{Shared, auth};
use serde_json::json;

fn models(m: &[&str]) -> BTreeSet<String> {
    m.iter().map(|m| m.to_string()).collect()
}

/// Something owed and noted, as after `rounds` rounds of one picture each.
fn owed(now: Instant, rounds: usize, m: &[&str]) -> (Index, Owed) {
    let dir = crate::testapp::temp_folder("starbase-owed");
    std::fs::create_dir_all(&dir).unwrap();
    let ix = Index::open(&dir.join("index.sqlite")).unwrap();
    let mut o = Owed::default();
    for _ in 0..rounds {
        o.note(&ix);
        o.round(now, 1, 1, models(m), true);
    }
    (ix, o)
}

fn noted(ix: &Index) -> bool {
    faces::setting(ix, KEY).is_some()
}

#[test]
fn due_after_so_many_faces_or_pictures_or_so_long() {
    let now = Instant::now();
    let due = |pictures: usize, faces: usize, at, people| {
        let (_, mut o) = owed(now, 1, &["a"]);
        o.round(now, pictures - 1, faces - 1, models(&["a"]), true);
        o.due(at, people)
    };
    assert!(!due(16, 499, now, false));
    assert!(due(16, 500, now, false));
    assert!(!due(249, 2, now, false));
    assert!(due(250, 2, now, false));
    assert!(!due(2, 2, now + LONGEST - Duration::from_secs(1), false));
    assert!(due(2, 2, now + LONGEST, false));
    assert!(due(2, 2, now, true), "People is in use");
    assert!(!Owed::default().due(now + LONGEST, true), "nothing is owed");
    let mut unnoted = Owed::default();
    unnoted.round(now, 1, 1, models(&["a"]), true);
    assert!(unnoted.due(now, false), "a restart wouldn't know: not put off");
}

/// One round: one run. More: one run more, which comes later or at the end.
#[test]
fn a_run_over_several_rounds_is_followed_by_one_more() {
    let now = Instant::now();
    for (rounds, runs) in [(0, 0), (1, 1), (2, 2), (9, 2)] {
        let (ix, mut o) = owed(now, rounds, &["a"]);
        let mut n = 0;
        assert!(o.rest(now, &[("a", None)], |_, _| {
            n += 1;
            true
        }));
        o.end(&ix);
        assert_eq!((n, o.any(), noted(&ix)), (runs, false, false), "{rounds} rounds");
    }
    let (ix, mut o) = owed(now, 3, &["a"]);
    assert!(o.turn(now, true, false, &[("a", None)], |_, _| true));
    o.end(&ix);
    assert!(o.any() && noted(&ix), "one more is owed, also after a restart");
}

/// Two libraries, the second fails or the server stops there: all of it stays owed.
#[test]
fn a_failed_run_stays_owed() {
    let now = Instant::now();
    let both: [Library; 2] = [("a", None), ("b", None)];
    let (ix, mut o) = owed(now, 1, &["a", "b"]);
    assert!(!o.rest(now, &both, |m, _| m == "a"));
    o.end(&ix);
    assert!(o.any() && noted(&ix));
    let mut seen = vec![];
    assert!(o.rest(now, &both, |m, _| {
        seen.push(m.to_string());
        true
    }));
    assert_eq!(seen, ["a", "b"]);
    // The run after an answer fails: owed from then on, for every library.
    let (ix, mut o) = owed(now, 0, &[]);
    assert!(!o.turn(now, false, true, &both, |_, _| false));
    o.note(&ix);
    o.end(&ix);
    assert!(o.any() && noted(&ix));
}

/// A library whose folder is gone is never grouped as "every picture"; back again, it is.
#[test]
fn a_library_that_is_gone_waits_until_it_is_back() {
    let now = Instant::now();
    let (ix, mut o) = owed(now, 3, &["a", "b"]);
    let (pa, pb) = (HashSet::from(["1".to_string()]), HashSet::from(["2".to_string()]));
    let mut seen = vec![];
    let mut run = |m: &str, t: Option<&HashSet<String>>| {
        assert!(t.is_some(), "{m} was grouped over every picture of the server");
        seen.push(m.to_string());
        true
    };
    assert!(o.rest(now, &[("a", Some(&pa))], &mut run));
    o.end(&ix);
    assert!(noted(&ix), "b is still owed its run");
    o.turn(now, true, false, &[("a", Some(&pa)), ("b", Some(&pb))], &mut run);
    assert!(o.rest(now, &[("a", Some(&pa)), ("b", Some(&pb))], &mut run));
    o.end(&ix);
    assert!(!noted(&ix));
    assert_eq!(seen, ["a", "a", "b", "b"]);
}

/// An index of the version before: nothing, or a run cut short.
#[test]
fn an_index_of_the_version_before() {
    let now = Instant::now();
    let (ix, _) = owed(now, 0, &[]);
    assert!(!Owed::start(&ix, now).any());
    faces::set_setting(&ix, faces::REGROUP_UNFINISHED, "1").unwrap();
    assert!(Owed::start(&ix, now).any());
}

/// One face in the middle; who it is, is the picture's red (see [`file`]).
struct StandIn;
impl Engine for StandIn {
    fn detect(&mut self, img: &image::RgbImage) -> Result<Vec<Det>, String> {
        let (x, y, s) = (img.width() as f32 / 4.0, img.height() as f32 / 4.0, img.width() as f32 / 2.0);
        let kps = [[0.3, 0.4], [0.7, 0.4], [0.5, 0.6], [0.35, 0.8], [0.65, 0.8]].map(|[a, b]| [x + a * s, y + b * s]);
        Ok(vec![Det { x, y, w: s, h: s, score: 0.95, kps }])
    }
    fn embed(&mut self, face: &image::RgbImage) -> Result<Vec<f32>, String> {
        let who = (face.get_pixel(56, 56).0[0] as usize + 20) / 40;
        Ok((0..8).map(|i| if i == who { 1.0 } else { 0.0 }).collect())
    }
}

/// Two accounts, each with Photos only in Pics; the worker's turns are taken by the test. Picture
/// `N-K.jpg`: number K of person N.
async fn world(name: &str, files: &[&str]) -> (Shared, Arc<Photos>) {
    let s = Store { root: tmp(&format!("owed-{name}")), keep: 3, spaces: true };
    WITHOUT_FACES.lock().unwrap().insert(s.root.clone());
    for u in ["ada", "bob"] {
        auth::add(&s, u, u, &format!("{u}password1")).unwrap();
        std::fs::create_dir_all(s.full(&format!("{u}/Pics"))).unwrap();
    }
    for f in files {
        let n = f.rsplit('/').next().unwrap().trim_end_matches(".jpg").split('-').map(|n| n.parse().unwrap()).collect::<Vec<u8>>();
        let img = image::RgbImage::from_pixel(400, 400, image::Rgb([n[0] * 40, n[1] * 20, 90]));
        std::fs::write(s.full(f), jpeg(&img)).unwrap();
    }
    s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    for u in ["ada", "bob"] {
        for (uri, body) in [
            ("/api/library-paths/photos-mode".to_string(), json!({"mode": "only"})),
            ("/api/library-paths/photos-only".to_string(), json!({"path": format!("{u}/Pics")})),
            (format!("/api/photos/enable?folder={u}/Pics"), json!({})),
        ] {
            let r = send(&app, "POST", &uri, Some(u), &[], &body.to_string()).await;
            assert_eq!(r.status, 200, "{uri}: {}", r.json);
        }
    }
    let ph = service(&app.store).unwrap();
    testkit::settle_async(&ph).await;
    ph.with_db(|ix| faces::set_setting(ix, "faces", "on")).unwrap();
    (app, ph)
}

fn begin(ph: &Photos) -> FaceTurn {
    let mut t = ph.face_start();
    t.engine = Some(Box::new(StandIn));
    t
}
fn turn(ph: &Arc<Photos>, t: &mut FaceTurn) {
    ph.ml.poke(); // no nap
    ph.face_turn(t);
}
/// The picture counts as looked at, without faces; [`come`] makes it a new one.
fn hold(ph: &Photos, path: &str) -> String {
    let thumb = ph.with_db(faces::thumb_paths).unwrap().into_iter().find(|(_, p)| p == path).expect(path).0;
    let libraries = ph.active_face_libraries(ph.face_model()).unwrap();
    let model = libraries.iter().find(|(_, t)| t.contains(&thumb)).unwrap().0;
    ph.with_db(|ix| faces::keep(ix, &thumb, model, &[])).unwrap();
    thumb
}
fn come(ph: &Photos, thumb: &str) {
    assert_eq!(ph.db().conn().execute("DELETE FROM faces_done WHERE thumb = ?1", [thumb]).unwrap(), 1);
    ph.db().conn().execute("DELETE FROM face_seen", []).unwrap(); // else its faces count as old ones
}
/// The person of the picture's one face.
fn person(ph: &Photos, thumb: &str) -> Option<i64> {
    ph.db().conn().query_row("SELECT person FROM faces WHERE thumb = ?1", [thumb], |r| r.get(0)).unwrap()
}
fn is_noted(ph: &Photos) -> bool {
    ph.with_db(noted)
}

/// Ann is named in ada/Pics/1-1.jpg and everything is settled; 1-2.jpg, also Ann, has just been looked
/// at, in a round of its own. Gives its thumbnail and Ann.
async fn just_looked_at(name: &str, people: bool) -> (Shared, Arc<Photos>, FaceTurn, String, i64) {
    let (app, ph) = world(name, &["ada/Pics/1-1.jpg", "ada/Pics/1-2.jpg"]).await;
    let second = hold(&ph, "ada/Pics/1-2.jpg");
    let mut t = begin(&ph);
    for _ in 0..3 {
        turn(&ph, &mut t);
    }
    assert!(!is_noted(&ph), "control: nothing is owed");
    let ann = ph.with_db(|ix| {
        let id: i64 = ix.conn().query_row("SELECT id FROM faces", [], |r| r.get(0)).unwrap();
        faces::name(ix, Who::Loose(id), "ada", "Ann").unwrap()
    });
    come(&ph, &second);
    if people {
        ph.ml.people_used();
    }
    turn(&ph, &mut t);
    (app, ph, t, second, ann)
}

/// An answer makes a question of every face that waits. So while People is used none waits.
#[tokio::test]
async fn while_people_is_used_a_face_joins_in_its_own_round() {
    let (_app, ph, _, second, ann) = just_looked_at("people", true).await;
    assert_eq!(person(&ph, &second), Some(ann));
    assert!(!is_noted(&ph));
}

#[tokio::test]
async fn people_counts_as_used_by_its_own_calls_only() {
    let (app, ph) = world("calls", &["ada/Pics/1-1.jpg"]).await;
    for (uri, used) in [("/api/photos/faces", false), ("/api/photos/people", true), ("/api/photos/faces/ada%2FPics%2F1-1.jpg", true)] {
        ph.ml.people_forget();
        get(&app, uri, Some("ada"), &[]).await;
        assert_eq!(ph.ml.people_open(Instant::now()), used, "{uri}");
        assert!(!ph.ml.people_open(Instant::now() + owed::PEOPLE), "{uri}: not for ever");
    }
}

#[tokio::test]
async fn with_nothing_new_left_the_run_comes_at_once() {
    let (_app, ph, mut t, second, ann) = just_looked_at("end", false).await;
    assert_eq!((person(&ph, &second), is_noted(&ph)), (None, true), "control: it waits");
    turn(&ph, &mut t);
    assert_eq!((person(&ph, &second), is_noted(&ph)), (Some(ann), false));
}

/// A face that joined before an answer never comes back once a run has taken it out. So as long as
/// the runs look at such faces again, there are as many of them as before.
#[tokio::test]
async fn after_an_answer_the_runs_come_as_often_as_before() {
    for answer in [false, true] {
        let (_app, ph) = world(&format!("answer-{answer}"), &["ada/Pics/1-1.jpg", "ada/Pics/1-2.jpg", "ada/Pics/1-3.jpg"]).await;
        let later = ["ada/Pics/1-2.jpg", "ada/Pics/1-3.jpg"].map(|p| hold(&ph, p));
        let mut t = begin(&ph);
        (0..3).for_each(|_| turn(&ph, &mut t));
        let ann = ph.with_db(|ix| faces::name(ix, Who::Loose(1), "ada", "Ann")).unwrap();
        come(&ph, &later[0]);
        (0..3).for_each(|_| turn(&ph, &mut t));
        assert_eq!(person(&ph, &later[0]), Some(ann), "control: joined by itself");
        if answer {
            ph.with_db(|ix| same_faces::answered(ix.conn())).unwrap();
        }
        come(&ph, &later[1]);
        turn(&ph, &mut t);
        assert_eq!(person(&ph, &later[1]), answer.then_some(ann), "answer {answer}");
    }
}

/// Stopped between the round and its run.
#[tokio::test]
async fn a_restart_knows_what_is_owed() {
    let (_app, ph, t, second, ann) = just_looked_at("restart", false).await;
    drop(t);
    assert_eq!(person(&ph, &second), None, "control: it waits");
    let mut t = begin(&ph);
    for _ in 0..3 {
        turn(&ph, &mut t);
    }
    assert_eq!((person(&ph, &second), is_noted(&ph)), (Some(ann), false));
}

#[tokio::test]
async fn faces_switched_off_or_no_model_files_still_ends_with_the_run() {
    for off in [true, false] {
        let (_app, ph, mut t, second, ann) = just_looked_at(&format!("off-{off}"), false).await;
        if off {
            ph.with_db(|ix| faces::set_setting(ix, "faces", "off")).unwrap();
        } else {
            t.engine = None;
        }
        turn(&ph, &mut t);
        assert_eq!((person(&ph, &second), is_noted(&ph)), (Some(ann), false), "off {off}");
    }
}

/// The run comes before older pictures are looked at again.
#[tokio::test]
async fn the_run_comes_before_the_re_check() {
    let (_app, ph, mut t, second, ann) = just_looked_at("recheck", false).await;
    ph.db().conn().execute("UPDATE faces_done SET detect = 0", []).unwrap();
    turn(&ph, &mut t);
    let old: i64 = ph.db().conn().query_row("SELECT COUNT(*) FROM faces_done WHERE detect = 0", [], |r| r.get(0)).unwrap();
    assert_eq!((person(&ph, &second), old), (Some(ann), 2));
}
