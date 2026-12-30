//! Card 312 P2: the Look-alikes answer is worked out once and kept per person; a change (here a
//! "Not duplicates" mark) makes the next answer a new one (one working-out; the kept one is never
//! served after a change, review r895 round 3); a Keep from a page older than the newest answer
//! still gets 409; and one person's kept answer never shows another person's own pictures.

use super::http::{get, send};
use super::lookalike_cache::{computes, hold_next};
use super::lookalike_keep::owner;
use super::lookalike_v3_tests::{app_with, pairs, settle_marks};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

const LOOKS: &str = "/api/photos/lookalikes";

/// Ben has A and B (a re-save of A), Cy has C and D (a re-save of C), each in their own space.
pub(super) async fn two(what: &str) -> (Shared, HashMap<String, String>) {
    let f = [("ada/Z/z.jpg", (40, 30)), ("ben/T/a.jpg", (80, 60)), ("ben/T/b.jpg", (72, 54)), ("cy/Q/c.jpg", (64, 48)), ("cy/Q/d.jpg", (56, 42))];
    // Ada owns the server (and sees every account): the two people are not her.
    let (app, th) = app_with(what, &["ada", "ben", "cy"], &f).await;
    pairs(&app, &th, &[("ben/T/a.jpg", "ben/T/b.jpg", "saved"), ("cy/Q/c.jpg", "cy/Q/d.jpg", "saved")]);
    settled(&app).await;
    (app, th)
}

/// Waits until the close check is done: until then, its own writes are changes too. Done means
/// in the WHOLE index, not only Ben's "checking" count (which leaves out pairs with pictures he
/// can't see, yet such a pair still waiting keeps his picture its own version: card 185, CI 12
/// Dec). The test runs the worker's own step until it has nothing left, so it never waits on the
/// worker's nap (30 s with nothing to do).
pub(super) async fn settled(app: &Shared) {
    let svc = service(&app.store).unwrap();
    let left = |sql: &str| svc.with_db(|ix| ix.conn().query_row(sql, rusqlite::params![], |r| r.get::<_, i64>(0))).unwrap_or(-1);
    let waiting = format!("SELECT COUNT(*) FROM lookalike_pair WHERE {}", super::lookalike::not_final_sql());
    let unsearched = format!("SELECT COUNT(*) FROM lookalike_hash WHERE searched = 0 OR version <> {}", super::lookalike::HASH_VERSION);
    super::testkit::settle_async(&svc).await;
    let t = Instant::now();
    loop {
        settle_marks(app);
        while svc.lookalike_step() {}
        let (w, u) = (left(&waiting), left(&unsearched));
        let j = get(app, LOOKS, Some("ben"), &[]).await.json;
        let ben_done = j["checking"]["done"] == j["checking"]["total"] && j["checking"]["waiting"] == 0 && j["refreshing"] != json!(true);
        if ben_done && w == 0 && u == 0 {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(30), "close check never finished ({w} pairs waiting, {u} unsearched): {j}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// [`settled`] for the whole index only, whoever has an account: after a scan the worker judges the
/// new files' pairs again, so a test writes its own pairs after this.
/// Before it a picture can have its thumbnail key but no sketch yet, and the scan's clean-up then
/// takes the pairs a test wrote for it (card 604: "b.jpg missing").
pub(super) async fn worker_done(app: &Shared) {
    let svc = service(&app.store).unwrap();
    super::testkit::settle_async(&svc).await;
    let sql = format!(
        "SELECT (SELECT COUNT(*) FROM lookalike_pair WHERE {}) + (SELECT COUNT(*) FROM lookalike_hash WHERE searched = 0 OR version <> {})",
        super::lookalike::not_final_sql(),
        super::lookalike::HASH_VERSION
    );
    let t = Instant::now();
    loop {
        settle_marks(app);
        while svc.lookalike_step() {}
        let left = svc.with_db(|ix| ix.conn().query_row(&sql, rusqlite::params![], |r| r.get::<_, i64>(0))).unwrap_or(-1);
        if left == 0 {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(30), "the close check never finished ({left} left)");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Ben's picture `name` in the answer's first group: its version and its default.
fn v3_of(j: &Value, name: &str) -> (Value, Value) {
    let ps = j["groups"][0]["photos"].as_array().cloned().unwrap_or_default();
    let p = ps.into_iter().find(|p| p["name"] == name).unwrap_or_default();
    (p["v3"]["version"].clone(), p["v3"]["default"].clone())
}

/// Card 185 (CI flake of 12 Dec, run 48975263452): a pair Ben can't see (his b.jpg with Cy's
/// c.jpg) still waiting for the close check keeps b.jpg its own version (`lookalike_route`
/// `unfinal`), but Ben's "checking" count leaves it out. The wait before a test's first answer
/// must wait for it too, or the answer it compares with is dated by the close check's verdict.
#[tokio::test]
async fn the_wait_covers_pairs_with_pictures_the_person_cannot_see() {
    let (app, th) = two("lk-cache-unseen").await;
    let (tb, tc) = (th["ben/T/b.jpg"].clone(), th["cy/Q/c.jpg"].clone());
    let (x, y) = if tb <= tc { (tb, tc) } else { (tc, tb) };
    // As if the close check had not reached this pair yet (under load it is still busy).
    service(&app.store).unwrap().with_db(|ix| {
        ix.conn()
            .execute(
                "INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict) VALUES (?1, ?2, 0, 1, ?3, ?4)",
                rusqlite::params![x, y, super::lookalike::CHECK_VERSION, super::lookalike::WAITING],
            )
            .unwrap();
    });
    settled(&app).await;
    let j = get(&app, LOOKS, Some("ben"), &[]).await.json;
    assert_eq!(names(&j, false), ["a.jpg", "b.jpg"], "{j}");
    assert_eq!(v3_of(&j, "b.jpg"), (json!(0), json!("bin")), "b.jpg is a's lesser copy once every pair is judged: {j}");
}

/// Every picture name in the answer's groups (and, with `hidden`, its "Not duplicates" groups).
pub(super) fn names(j: &Value, hidden: bool) -> Vec<String> {
    let lists: &[&str] = if hidden { &["groups", "hidden"] } else { &["groups"] };
    let mut v: Vec<String> = lists
        .iter()
        .flat_map(|l| j[*l].as_array().cloned().unwrap_or_default())
        .flat_map(|g| g["photos"].as_array().cloned().unwrap_or_default())
        .filter_map(|p| p["name"].as_str().map(str::to_string))
        .collect();
    v.sort();
    v
}

/// The second request is answered from the kept answer: nothing worked out again (counted, not timed).
#[tokio::test]
async fn second_lookalikes_request_is_served_without_recomputing() {
    let (app, _) = two("lk-cache-second").await;
    let me = owner(&app.store.root, "ben");
    let first = get(&app, LOOKS, Some("ben"), &[]).await;
    assert_eq!(first.status, 200, "{}", first.json);
    assert_eq!(names(&first.json, false), ["a.jpg", "b.jpg"], "{}", first.json);
    // A background write (the close check, under load) may date the answer between two requests,
    // and then a new working-out is right: a pair of requests with nothing between them is the
    // proof, tried up to 5 times.
    let (mut second, mut ms) = (None, 0);
    let mut hit = false;
    for _ in 0..5 {
        let _ = get(&app, LOOKS, Some("ben"), &[]).await;
        let n = computes(&me);
        let t = Instant::now();
        let got = get(&app, LOOKS, Some("ben"), &[]).await;
        ms = t.elapsed().as_millis();
        second = Some(got.json);
        if computes(&me) == n {
            hit = true;
            break;
        }
    }
    let second = second.unwrap_or_default();
    eprintln!("lookalikes second request: {ms} ms");
    assert!(hit, "every second request worked the answer out again ({ms} ms)");
    // Not worked out again is the proof (the count above); no timing assertion (it is load-dependent).
    assert_eq!(second["groups"], first.json["groups"]);
    assert_eq!(second["refreshing"], json!(false), "{second}");
}

/// After a "Not duplicates" mark the next answer is a new one showing the mark (never the kept
/// one, review r895 round 3), from exactly one new working-out; a Keep from the page before the
/// mark is refused with 409 and bins nothing.
#[tokio::test]
async fn a_mark_makes_one_recompute_and_a_stale_keep_gets_409() {
    let (app, th) = two("lk-cache-stale").await;
    let me = owner(&app.store.root, "ben");
    let page = get(&app, LOOKS, Some("ben"), &[]).await.json;
    let old = page["groups"][0].clone();
    assert_eq!(names(&page, false), ["a.jpg", "b.jpg"], "{page}");
    let n = computes(&me);
    let (ta, tb) = (th["ben/T/a.jpg"].clone(), th["ben/T/b.jpg"].clone());
    let m = send(&app, "POST", "/api/photos/lookalikes/dismiss", Some("ben"), &[], &json!({"pairs": [[ta, tb]]}).to_string()).await;
    assert_eq!(m.status, 200, "{}", m.json);
    let fresh = get(&app, LOOKS, Some("ben"), &[]).await.json;
    assert_eq!(fresh["refreshing"], json!(false), "{fresh}");
    assert_eq!(computes(&me), n + 1, "exactly one working-out after the mark");
    assert!(names(&fresh, false).is_empty(), "the mark shows: {fresh}");
    assert_eq!(names(&fresh, true), ["a.jpg", "b.jpg"], "{fresh}");
    // Keep from the page shown before the mark: 409, nothing binned.
    let ids: HashMap<String, String> = app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let body = json!({"lookalike": {"key": old["key"], "stamp": old["stamp"]}, "bin": [ids["ben/T/b.jpg"]], "chosen": []}).to_string();
    let r = send(&app, "POST", "/api/photos/duplicates/keep", Some("ben"), &[], &body).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(app.store.full("ben/T/b.jpg").is_file(), "nothing binned");
}

/// Each person's answer is their own: Cy never sees Ben's pictures through a kept answer.
#[tokio::test]
async fn a_kept_answer_never_shows_another_persons_pictures() {
    let (app, _) = two("lk-cache-people").await;
    let ben = get(&app, LOOKS, Some("ben"), &[]).await.json;
    assert_eq!(names(&ben, true), ["a.jpg", "b.jpg"], "{ben}");
    for _ in 0..2 {
        let cy = get(&app, LOOKS, Some("cy"), &[]).await.json;
        assert_eq!(names(&cy, true), ["c.jpg", "d.jpg"], "{cy}");
    }
    let cy_builds = computes(&owner(&app.store.root, "cy"));
    let ben = get(&app, LOOKS, Some("ben"), &[]).await.json;
    assert_eq!(names(&ben, true), ["a.jpg", "b.jpg"], "{ben}");
    assert_eq!(computes(&owner(&app.store.root, "cy")), cy_builds);
}

/// REVIEW r895: after a change to who may see what, Cy's next answer never shows what the old one
/// did. Card 345 S4 (James 18 Dec: a picture shared with you by name shows only in Shared with
/// you): Ben's folder shared with Cy BY NAME is never in her Look-alikes, shared or after the
/// unshare, though she can open it. What the old answer showed and the change takes away is then
/// her OWN pair: she turns Photos off for her space, and the next answer has none of it.
#[tokio::test]
async fn review_unshare_never_serves_the_old_answer() {
    let (app, _) = two("lk-cache-unshare").await;
    let ids: HashMap<String, String> = app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let _ = app.store.synced_folders();
    let ok = |r: super::http::Got| assert_eq!(r.status, 200, "{}", r.json);
    let bens = |j: &Value| names(j, true).into_iter().filter(|n| n == "a.jpg" || n == "b.jpg").collect::<Vec<_>>();
    let cys = |j: &Value| names(j, true).into_iter().filter(|n| n == "c.jpg" || n == "d.jpg").collect::<Vec<_>>();
    // A current answer (not refreshing) for Cy.
    let current = || async {
        let t = Instant::now();
        loop {
            let j = get(&app, LOOKS, Some("cy"), &[]).await.json;
            if j["refreshing"] == json!(false) || t.elapsed() > Duration::from_secs(30) {
                return j;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    ok(send(&app, "POST", "/api/folders/sharing?path=ben%2FT", Some("ben"), &[], &json!({"people": {"cy": "view"}}).to_string()).await);
    // Positive control of the share: Cy can open Ben's picture now.
    ok(get(&app, &format!("/api/files/{}", ids["ben/T/a.jpg"]), Some("cy"), &[]).await);
    let j = current().await;
    assert_eq!(cys(&j), ["c.jpg", "d.jpg"], "positive control: Cy's own pair is a stack: {j}");
    assert!(bens(&j).is_empty(), "a folder shared with Cy by name is not in her Look-alikes: {j}");
    ok(send(&app, "POST", "/api/folders/sharing?path=ben%2FT", Some("ben"), &[], &json!({"people": {"cy": "remove"}}).to_string()).await);
    let j = get(&app, LOOKS, Some("cy"), &[]).await.json;
    eprintln!("REVIEW after unshare refreshing={} names={:?}", j["refreshing"], names(&j, true));
    assert!(bens(&j).is_empty(), "cy sees Ben's pictures after the unshare: {j}");
    assert_eq!(cys(&j), ["c.jpg", "d.jpg"], "after the unshare: her own pair still a stack: {j}");
    // The change that takes away what the old answer showed: the very next request never shows it.
    ok(send(&app, "POST", "/api/photos/disable?folder=cy", Some("cy"), &[], "").await);
    let j = get(&app, LOOKS, Some("cy"), &[]).await.json;
    assert!(cys(&j).is_empty(), "cy's next answer still shows her pair after Photos was turned off: {j}");
}

/// REVIEW r895 round 3 (stale-read race): a working-out that read Ben's library BEFORE his "Not
/// duplicates" mark is held between its read and its keep; his request made AFTER the mark is
/// never answered while it is held (only an answer from before the mark exists then; the server
/// used to give it after 500 ms), and gets an answer showing the mark once it is let go. The
/// hold is a channel hook in the working-out, not a sleep: any answer given while it is held is
/// from before the mark.
#[tokio::test]
async fn review_r3_an_answer_from_before_a_change_is_never_served_after_it() {
    let (app, th) = two("lk-cache-race").await;
    let root = app.store.root.clone();
    let first = get(&app, LOOKS, Some("ben"), &[]).await.json;
    assert_eq!(names(&first, false), ["a.jpg", "b.jpg"], "{first}");
    // A change that dates the kept answer (a star), then a request whose working-out is held.
    let ids: HashMap<String, String> = app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let star = send(&app, "POST", &format!("/api/files/{}/star", ids["ben/T/a.jpg"]), Some("ben"), &[], r#"{"on":true}"#).await;
    assert_eq!(star.status, 200, "{}", star.json);
    let (reached, go) = hold_next(&root);
    let a2 = app.clone();
    let early = tokio::spawn(async move { get(&a2, LOOKS, Some("ben"), &[]).await });
    let got = tokio::task::spawn_blocking(move || reached.recv_timeout(Duration::from_secs(30))).await.unwrap();
    assert!(got.is_ok(), "the working-out never reached the hold");
    // The mark lands while that working-out (which read the library before it) is held.
    let (ta, tb) = (th["ben/T/a.jpg"].clone(), th["ben/T/b.jpg"].clone());
    let m = send(&app, "POST", "/api/photos/lookalikes/dismiss", Some("ben"), &[], &json!({"pairs": [[ta, tb]]}).to_string()).await;
    assert_eq!(m.status, 200, "{}", m.json);
    let a3 = app.clone();
    let mut late = tokio::spawn(async move { get(&a3, LOOKS, Some("ben"), &[]).await });
    let during = tokio::time::timeout(Duration::from_secs(2), &mut late).await;
    if let Ok(r) = &during {
        let j = r.as_ref().map(|g| g.json.clone()).unwrap_or_default();
        panic!("answered while only an answer from before the mark existed: {j}");
    }
    let _ = go.send(());
    let late = late.await.unwrap();
    assert_eq!(late.status, 200, "{}", late.json);
    assert_eq!(late.json["refreshing"], json!(false), "{}", late.json);
    assert!(names(&late.json, false).is_empty(), "the mark shows: {}", late.json);
    assert_eq!(names(&late.json, true), ["a.jpg", "b.jpg"], "{}", late.json);
    assert_eq!(early.await.unwrap().status, 200);
    // The held (older) working-out never replaces the newer answer: the next one is the same.
    let again = get(&app, LOOKS, Some("ben"), &[]).await.json;
    assert!(names(&again, false).is_empty(), "an older answer came back: {again}");
}
