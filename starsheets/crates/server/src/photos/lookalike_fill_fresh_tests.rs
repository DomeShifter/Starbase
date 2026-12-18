//! Card 368 S4a, the freshness half (spec M9, D2, S2, S7, E7): a filling Keep (`"fill": 2`)
//! writes only what the page showed. The server works the plan out again from the disk under
//! the person's Keep lock and refuses the WHOLE Keep with "This group changed" (nothing written,
//! nothing binned) when a copy's details are not what the page showed, when its own arrivals
//! differ from the list the app sent, or when a giver is gone, moved or no longer shared. Every
//! refusal test first runs the same scene unbroken (the positive control: the same reads see
//! the date arrive). Through the real HTTP route.

use super::http::send;
use super::lookalike_fill_tests::{LESSER, MINE, NEW, date_of, fill_body, four_held, give, id, keep_fill, shown, with_ben};
use super::lookalike_giver_followup_tests::still_reading;
use super::lookalike_giver_tests::{OLD, date_from, fresh, v3};
use super::lookalike_keep_moves_tests::{KEEP, binned, four, ids_of, side_of};
use super::lookalike_v3_tests::{app_with, app_with_bytes, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

const CHANGED: &str = "This group changed";

/// The Keep was refused whole: the group's own words, and no file in `kept` has a details file.
fn refused_whole(app: &Shared, r: &super::http::Got, kept: &[&str], still_there: &[&str], what: &str) {
    assert_eq!(r.status, 409, "{what}: {}", r.json);
    assert!(r.json["error"].as_str().unwrap_or("").contains(CHANGED), "{what}: {}", r.json);
    for k in kept {
        assert_eq!(side_of(app, k), None, "{what}: {k} was written by a refused Keep");
    }
    for f in still_there {
        assert!(app.store.full(f).is_file(), "{what}: {f} was binned by a refused Keep");
    }
}

/// M9: the page was made before b.jpg's date was read (the index has none), so it showed
/// nothing arriving. The picture itself records a date: Keep reads it from the disk, sees more
/// than the page showed and refuses. Control: once the page shows the date, the same Keep fills.
#[tokio::test]
async fn p5_a_file_read_after_the_page_loaded_refuses_the_keep() {
    let (a, b) = ("ada/T/a.jpg", "ada/T/b.jpg");
    let dated = with_exif(&jpeg(&halves(72, 54)), &exif_block(1, "2013:05:16 10:00:00", None));
    let (app, th) = app_with_bytes("lk-fresh-late", &["ada"], &[(a, jpeg(&halves(80, 60))), (b, dated)], None).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(a, b, "saved")]);
    // What the reader stored for b.jpg (its date, and the camera the same EXIF names), then
    // the index as it was before b.jpg was read: none of it.
    type Read = (Option<String>, Option<String>, Option<String>);
    let set = |v: &Read| {
        service(&app.store).unwrap().with_db(|ix| {
            let q = "UPDATE photos SET taken = ?2, make = ?3, model = ?4 WHERE path = ?1";
            assert_eq!(ix.conn().execute(q, rusqlite::params![b, v.0, v.1, v.2]).unwrap(), 1);
        });
    };
    let read: Read = service(&app.store).unwrap().with_db(|ix| {
        ix.conn().query_row("SELECT taken, make, model FROM photos WHERE path = ?1", [b], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap()
    });
    // The date as the reader stored it (with the time zone it gives a picture's own date).
    let own = read.0.clone().unwrap_or_default();
    assert!(own.starts_with(OLD), "setup: the reader read b.jpg's own date: {own}");
    set(&(None, None, None));
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "b.jpg", "default"), v3(&p, "a.jpg", "plan")["added"].clone()), (json!("bin"), json!([])), "setup: nothing shown: {g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    refused_whole(&app, &r, &[a], &[a, b], "a date the page never showed");
    // Control: the page has read b.jpg and shows its date arriving.
    set(&read);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let added = v3(&p, "a.jpg", "plan")["added"].clone();
    assert!(added.as_array().is_some_and(|l| l.contains(&date_from(&p, "b.jpg", &own, None))), "control setup: the date is shown: {g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "control: {}", r.json);
    assert_eq!(date_of(&app, a), Some(own), "control: the shown date is written");
}

/// M9, E7: a copy still being read gives nothing, even the earliest date; it is never binned.
#[tokio::test]
async fn p5_a_column_still_being_read_gives_nothing() {
    let (app, th, _) = four("lk-fresh-reading", &["ada"], "ada/T").await;
    super::hold_index_lag(&app.store.root);
    give(&app, "ada/T/b.jpg", NEW);
    give(&app, "ada/T/d.jpg", OLD);
    still_reading(&app, &th["ada/T/d.jpg"]);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "d.jpg", "default"), v3(&p, "d.jpg", "hard")), (json!("hard"), json!("reading")), "setup: {g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg"), &id(&p, "d.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "{}", r.json);
    assert_eq!(date_of(&app, "ada/T/c.jpg").as_deref(), Some(NEW), "c.jpg takes b.jpg's date, not the unread copy's earlier one");
    assert_eq!(date_of(&app, "ada/T/a.jpg").as_deref(), Some(NEW));
    assert!(app.store.full("ada/T/d.jpg").is_file(), "a copy still being read stays");
}

/// D2: the app's list of the arrivals it showed must equal the server's own, or the Keep is
/// refused: an empty list, the wrong giver, the wrong receiver, one arrival too many. Control:
/// the right list goes through.
#[tokio::test]
async fn p5_the_apps_shown_arrivals_must_match_or_it_is_refused() {
    let app = four_held("lk-fresh-shown").await;
    give(&app, "ada/T/b.jpg", OLD);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let [a, b, c, d] = ["a.jpg", "b.jpg", "c.jpg", "d.jpg"].map(|n| id(&p, n));
    let right = shown(&g);
    assert_eq!(right.len(), 2, "setup: the date arrives on a.jpg and on c.jpg: {g}");
    let arrival = |to: &str, field: &str, from: &str| json!({"to": to, "field": field, "from": from});
    let wrong: Vec<(&str, Vec<Value>)> = vec![
        ("nothing shown", vec![]),
        ("one arrival missing", vec![arrival(&a, "date", &b)]),
        ("the wrong giver", vec![arrival(&a, "date", &d), arrival(&c, "date", &b)]),
        ("the wrong receiver", vec![arrival(&a, "date", &b), arrival(&d, "date", &b)]),
        ("the wrong detail", vec![arrival(&a, "place", &b), arrival(&c, "date", &b)]),
        ("one arrival too many", [right.clone(), vec![arrival(&a, "camera", &b)]].concat()),
    ];
    for (what, list) in &wrong {
        let r = send(&app, "POST", KEEP, Some("ada"), &[], &fill_body(&g, &[&b, &d], list)).await;
        refused_whole(&app, &r, &["ada/T/a.jpg", "ada/T/c.jpg"], &["ada/T/b.jpg", "ada/T/d.jpg"], what);
    }
    // A body with the flag and no list at all is refused too.
    let no_list = json!({"lookalike": {"key": g["key"], "stamp": g["stamp"]}, "bin": [b, d], "chosen": [], "fill": 2});
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &no_list.to_string()).await;
    refused_whole(&app, &r, &["ada/T/a.jpg", "ada/T/c.jpg"], &["ada/T/b.jpg", "ada/T/d.jpg"], "no shown list");
    // Control: the right list (a refusal changed nothing, so the page's stamp still holds).
    let (g, _) = fresh(&app, "ada", "a.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &fill_body(&g, &[&b, &d], &right)).await;
    assert_eq!((r.status, binned(&r.json).len()), (200, 2), "control: {}", r.json);
    assert_eq!((date_of(&app, "ada/T/a.jpg").as_deref(), date_of(&app, "ada/T/c.jpg").as_deref()), (Some(OLD), Some(OLD)), "control");
}

/// D2, checklist class 4: a value in the body is never written: every value comes from the
/// server's own read of the giver at Keep time.
#[tokio::test]
async fn p5_values_in_the_body_are_never_written() {
    let app = four_held("lk-fresh-values").await;
    give(&app, "ada/T/b.jpg", OLD);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let forged = "1999-09-09T09:09:09";
    let list: Vec<Value> = shown(&g)
        .into_iter()
        .map(|mut s| {
            (s["value"], s["date"], s["taken"]) = (json!(forged), json!(forged), json!(forged));
            s
        })
        .collect();
    let mut body: Value = serde_json::from_str(&fill_body(&g, &[&id(&p, "b.jpg"), &id(&p, "d.jpg")], &list)).unwrap();
    (body["value"], body["date"], body["details"]) = (json!(forged), json!(forged), json!({"date": forged, "taken": forged}));
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body.to_string()).await;
    assert_eq!(r.status, 200, "{}", r.json);
    for kept in ["ada/T/a.jpg", "ada/T/c.jpg"] {
        assert_eq!(date_of(&app, kept).as_deref(), Some(OLD), "{kept}: the date the server read from b.jpg");
        let side = String::from_utf8_lossy(&side_of(&app, kept).unwrap()).to_string();
        assert!(!side.contains(forged), "{kept}: a value from the body was written: {side}");
    }
}

/// How the giver goes away between the page and the Keep (spec S2).
#[derive(Clone, Copy, Debug)]
enum Gone {
    Deleted,
    Moved,
    Unshared,
    BenBins,
}

/// S2: the scene is run twice. Unbroken (control): the giver's date is written. Broken after
/// the page was made: the whole Keep is refused, never carried out without the giver.
async fn giver_gone(what: &str, how: Gone) {
    for broken in [false, true] {
        let name = format!("{what}-{}", if broken { "gone" } else { "there" });
        match how {
            // ada's kept copy c.jpg gives its date to her kept copy a.jpg.
            Gone::Deleted | Gone::Moved => {
                let app = four_held(&name).await;
                give(&app, "ada/T/c.jpg", OLD);
                let (g, p) = fresh(&app, "ada", "a.jpg").await;
                assert_eq!(v3(&p, "a.jpg", "plan")["added"], json!([date_from(&p, "c.jpg", OLD, None)]), "setup: {g}");
                if broken {
                    for f in ["ada/T/c.jpg", "ada/T/c.jpg.xmp"] {
                        match how {
                            Gone::Deleted => std::fs::remove_file(app.store.full(f)).unwrap(),
                            _ => {
                                std::fs::create_dir_all(app.store.full("ada/Elsewhere")).unwrap();
                                std::fs::rename(app.store.full(f), app.store.full(&f.replace("/T/", "/Elsewhere/"))).unwrap();
                            }
                        }
                    }
                }
                let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg"), &id(&p, "d.jpg")]).await;
                if broken {
                    refused_whole(&app, &r, &["ada/T/a.jpg"], &["ada/T/a.jpg", "ada/T/b.jpg", "ada/T/d.jpg"], &format!("{how:?}"));
                } else {
                    assert_eq!(r.status, 200, "control: {}", r.json);
                    assert_eq!(date_of(&app, "ada/T/a.jpg").as_deref(), Some(OLD), "control: the giver's date is written");
                }
            }
            // Ben's copy gives its date to ada's kept copy.
            Gone::Unshared | Gone::BenBins => {
                let (app, ben) = with_ben(&name, "ben/T").await;
                give(&app, &ben, OLD);
                let ben_id = ids_of(&app)[&ben].clone();
                let (g, p) = fresh(&app, "ada", "b.jpg").await;
                assert_eq!(v3(&p, "b.jpg", "plan")["added"], json!([date_from(&p, "a.jpg", OLD, None)]), "setup: {g}");
                if broken {
                    match how {
                        Gone::Unshared => super::lookalike_fill_tests::share(&app, "ben/T", "ada", false),
                        _ => {
                            let del = send(&app, "DELETE", &format!("/api/files/{ben_id}"), Some("ben"), &[], "").await;
                            assert_eq!(del.status, 200, "setup: Ben bins his copy: {}", del.json);
                            assert!(!app.store.full(&ben).exists(), "setup: Ben's copy is in his Bin");
                        }
                    }
                }
                let r = keep_fill(&app, "ada", &g, &[&id(&p, "c.jpg")]).await;
                if broken {
                    refused_whole(&app, &r, &[MINE], &[MINE, LESSER], &format!("{how:?}"));
                } else {
                    assert_eq!(r.status, 200, "control: {}", r.json);
                    assert_eq!(date_of(&app, MINE).as_deref(), Some(OLD), "control: Ben's date is written");
                }
            }
        }
    }
}

#[tokio::test]
async fn s2_giver_deleted_refuses() {
    giver_gone("lk-fresh-deleted", Gone::Deleted).await;
}

#[tokio::test]
async fn s2_giver_moved_refuses() {
    giver_gone("lk-fresh-moved", Gone::Moved).await;
}

#[tokio::test]
async fn s2_ben_stops_sharing_refuses() {
    giver_gone("lk-fresh-unshared", Gone::Unshared).await;
}

#[tokio::test]
async fn s2_ben_bins_his_copy_refuses() {
    giver_gone("lk-fresh-benbins", Gone::BenBins).await;
}

/// S7: sixty copies (thirty versions, each a best and its re-save). One re-save has the only
/// date: all thirty kept copies get it, or (one write fails) none does and nothing is binned.
#[tokio::test]
async fn p5_sixty_columns_fill_whole_or_refuse_whole() {
    let best = |i: usize| format!("ada/T/k{i:02}.jpg");
    let less = |i: usize| format!("ada/T/l{i:02}.jpg");
    for fail in [false, true] {
        let names: Vec<(String, (u32, u32))> = (0..30).flat_map(|i| [(best(i), (100 + 2 * i as u32, 80)), (less(i), (40 + i as u32, 30))]).collect();
        let files: Vec<(&str, (u32, u32))> = names.iter().map(|(n, s)| (n.as_str(), *s)).collect();
        let (app, th) = app_with(if fail { "lk-fresh-sixty-fail" } else { "lk-fresh-sixty" }, &["ada"], &files).await;
        super::hold_index_lag(&app.store.root);
        let mut links: Vec<(String, String, &str)> = Vec::new();
        for i in 0..names.len() {
            for j in i + 1..names.len() {
                let same_version = i / 2 == j / 2;
                links.push((names[i].0.clone(), names[j].0.clone(), if same_version { "saved" } else { "colours" }));
            }
        }
        let links: Vec<(&str, &str, &str)> = links.iter().map(|(x, y, k)| (x.as_str(), y.as_str(), *k)).collect();
        pairs(&app, &th, &links);
        give(&app, &less(0), OLD);
        if fail {
            keep_merge::fail_write(&app.store.full(&best(29)).to_string_lossy());
        }
        let (g, _) = fresh(&app, "ada", "k00.jpg").await;
        assert_eq!(g["photos"].as_array().map(Vec::len), Some(60), "setup: one group of sixty copies: {g}");
        assert_eq!(shown(&g).len(), 30, "setup: the date is shown arriving on thirty kept copies: {g}");
        let ids = ids_of(&app);
        let bin: Vec<&str> = (0..30).map(|i| ids[&less(i)].as_str()).collect();
        let r = keep_fill(&app, "ada", &g, &bin).await;
        let dated = (0..30).filter(|&i| date_of(&app, &best(i)).as_deref() == Some(OLD)).count();
        let left = (0..30).filter(|&i| app.store.full(&less(i)).is_file()).count();
        if fail {
            assert_eq!((r.status, dated, left), (409, 0, 30), "refused whole: no copy written, none binned: {}", r.json);
            assert!((0..30).all(|i| side_of(&app, &best(i)).is_none()), "a details file was left behind");
        } else {
            assert_eq!((r.status, dated, left), (200, 30, 0), "whole: every kept copy has the date: {}", r.json);
        }
    }
}
