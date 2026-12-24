//! Card 368 S4a-2 (spec S2, S7, E7, E13): a filling Keep (`"fill": 2`) when a giver goes away
//! between the page and the Keep, when a copy is still being read, and on big groups.
//! A giver that was deleted, moved, is no longer shared or was binned by its owner refuses the
//! WHOLE Keep with "This group changed" (nothing written, nothing binned): it is never skipped.
//! A copy still being read gives nothing and blocks nothing. Sixty copies are filled whole or
//! refused whole, and a kept stack of sixty identical files is written in ONE file. Every
//! refusal test first runs the same scene unbroken (the positive control: the same reads see
//! the date arrive). Through the real HTTP route.

use super::given_folder::take;
use super::http::send;
use super::lookalike_fill_fresh_tests::refused_whole;
use super::lookalike_fill_tests::{LESSER, MINE, NEW, date_of, four_held, give, id, keep_fill, shown, with_ben};
use super::lookalike_giver_followup_tests::still_reading;
use super::lookalike_giver_tests::{OLD, date_from, fresh, v3};
use super::lookalike_keep_moves_tests::{binned, four, ids_of, side_of};
use super::lookalike_v3_tests::{app_with, pairs};
use super::*;
use serde_json::json;

/// E7 / M9: d.jpg holds the earliest date but is still being read when the page is made, so the
/// page shows b.jpg's later date arriving. Keep writes that one: the unread copy gives nothing,
/// is not binned though ticked, and does not stop the Keep.
#[tokio::test]
async fn p5_a_column_still_being_read_gives_nothing() {
    let (app, th, _) = four("lk-gone-reading", &["ada"], "ada/T").await;
    super::hold_index_lag(&app.store.root);
    give(&app, "ada/T/b.jpg", NEW);
    give(&app, "ada/T/d.jpg", OLD);
    // Control: read, d.jpg's earlier date is the one the same page shows arriving.
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(v3(&p, "a.jpg", "plan")["added"], json!([date_from(&p, "d.jpg", OLD, None)]), "control: {g}");
    still_reading(&app, &th["ada/T/d.jpg"]);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!((v3(&p, "d.jpg", "default"), v3(&p, "d.jpg", "hard")), (json!("hard"), json!("reading")), "setup: {g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg"), &id(&p, "d.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "{}", r.json);
    assert_eq!(date_of(&app, "ada/T/c.jpg").as_deref(), Some(NEW), "c.jpg takes b.jpg's date, not the unread copy's earlier one");
    assert_eq!(date_of(&app, "ada/T/a.jpg").as_deref(), Some(NEW));
    assert!(app.store.full("ada/T/d.jpg").is_file(), "a copy still being read stays");
}

/// How the giver goes away between the page and the Keep (spec S2).
#[derive(Clone, Copy, Debug)]
enum Gone {
    Deleted,
    Moved,
    /// Ben's server folder is taken back from ada: it leaves her library.
    TakenBack,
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
            Gone::TakenBack | Gone::BenBins => {
                let (app, ben) = with_ben(&name, "ben/starbase-mounts/T").await;
                give(&app, &ben, OLD);
                let ben_id = ids_of(&app)[&ben].clone();
                let (g, p) = fresh(&app, "ada", "b.jpg").await;
                assert_eq!(v3(&p, "b.jpg", "plan")["added"], json!([date_from(&p, "a.jpg", OLD, None)]), "setup: {g}");
                if broken {
                    match how {
                        Gone::TakenBack => take(&app, "ben/starbase-mounts/T", "ada").await,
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
                    // Refused for Ben's copy by name.
                    if matches!(how, Gone::TakenBack) {
                        let why = r.json["changed"].as_str().unwrap_or("");
                        assert!(why.contains(&ben_id) && why.contains("can't be read"), "refused for Ben's copy: {}", r.json);
                    }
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
    giver_gone("lk-gone-deleted", Gone::Deleted).await;
}

#[tokio::test]
async fn s2_giver_moved_refuses() {
    giver_gone("lk-gone-moved", Gone::Moved).await;
}

#[tokio::test]
async fn s2_bens_folder_taken_back_refuses() {
    giver_gone("lk-gone-named", Gone::TakenBack).await;
}

/// S2 / D2 with the roles turned round: ada's copy lies in a server folder in her space that Ben
/// (who owns the server) has too, so it is in his library and gives its date to his kept copy.
/// The folder is taken back from him after his page was made, so it leaves his library: his
/// whole Keep is refused for that copy, by name. It is never left out of the plan (which would
/// let the Keep go on, or refuse only for some later difference). Control: the same scene, not
/// taken back, writes ada's date. (Card 548: such a folder is the one way another person's copy
/// is in anybody's Look-alikes.)
#[tokio::test]
async fn s2_a_giver_taken_back_from_the_caller_after_the_page_refuses() {
    let (a, e, adas) = ("ben/T/a.jpg", "ben/T/e.jpg", "ada/starbase-mounts/V/b.jpg");
    for broken in [false, true] {
        let name = if broken { "lk-gone-viewer-gone" } else { "lk-gone-viewer-there" };
        let (app, th) = app_with(name, &["ben", "ada"], &[(a, (80, 60)), (e, (72, 54)), (adas, (64, 48))]).await;
        super::hold_index_lag(&app.store.root);
        pairs(&app, &th, &[(a, e, "saved"), (a, adas, "saved"), (e, adas, "saved")]);
        give(&app, adas, OLD);
        let adas_id = ids_of(&app)[adas].clone();
        let before = (std::fs::read(app.store.full(adas)).unwrap(), side_of(&app, adas));
        let (g, p) = fresh(&app, "ben", "a.jpg").await;
        assert_eq!(v3(&p, "a.jpg", "plan")["added"], json!([date_from(&p, "b.jpg", OLD, None)]), "setup: {g}");
        if broken {
            take(&app, "ada/starbase-mounts/V", "ben").await;
        }
        let r = keep_fill(&app, "ben", &g, &[&id(&p, "e.jpg")]).await;
        if broken {
            refused_whole(&app, &r, &[a], &[a, e], "ada's folder is taken back from Ben");
            let why = r.json["changed"].as_str().unwrap_or("");
            assert!(why.contains(&adas_id), "refused for the giver that left his library, by name: {}", r.json);
        } else {
            assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "e.jpg")]), "control: {}", r.json);
            assert_eq!(date_of(&app, a).as_deref(), Some(OLD), "control: ada's date is written");
        }
        assert_eq!((std::fs::read(app.store.full(adas)).unwrap(), side_of(&app, adas)), before, "ada's files are byte-identical");
    }
}

/// The giver stays readable, but the page's "may change it" is no longer so: Ben, a member, had ada's
/// server folder as "Can change" and has it as "Can view" when he presses Keep: refused whole, for
/// that copy by name. Control: the same scene, not turned, writes ada's date.
#[tokio::test]
async fn s2_a_giver_turned_to_view_only_after_the_page_refuses() {
    let (a, e, dir) = ("ben/T/a.jpg", "ben/T/e.jpg", "ada/starbase-mounts/V");
    let adas = format!("{dir}/b.jpg");
    for broken in [false, true] {
        let name = if broken { "lk-gone-view-turned" } else { "lk-gone-view-there" };
        let f = [("zoe/Z/z.jpg", (40, 30)), (a, (80, 60)), (e, (72, 54)), (adas.as_str(), (64, 48))];
        // zoe owns the server: its owner may change every file, whatever a folder's setting says.
        let (app, th) = app_with(name, &["zoe", "ben", "ada"], &f).await;
        super::given_folder::give(&app, dir, "ben", "change").await;
        super::hold_index_lag(&app.store.root);
        pairs(&app, &th, &[(a, e, "saved"), (a, &adas, "saved"), (e, &adas, "saved")]);
        give(&app, &adas, OLD);
        let adas_id = ids_of(&app)[&adas].clone();
        let (g, p) = fresh(&app, "ben", "a.jpg").await;
        assert_eq!(v3(&p, "a.jpg", "plan")["added"], json!([date_from(&p, "b.jpg", OLD, None)]), "setup: {g}");
        if broken {
            super::given_folder::give(&app, dir, "ben", "view").await;
        }
        let r = keep_fill(&app, "ben", &g, &[&id(&p, "e.jpg")]).await;
        if broken {
            refused_whole(&app, &r, &[a], &[a, e], "ada's folder is Can view now");
            let why = r.json["changed"].as_str().unwrap_or("");
            assert!(why.contains(&adas_id) && why.contains("who may change"), "refused for ada's copy: {}", r.json);
        } else {
            assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "e.jpg")]), "control: {}", r.json);
            assert_eq!(date_of(&app, a).as_deref(), Some(OLD), "control: ada's date is written");
        }
    }
}

#[tokio::test]
async fn s2_ben_bins_his_copy_refuses() {
    giver_gone("lk-gone-benbins", Gone::BenBins).await;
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
        let (app, th) = app_with(if fail { "lk-gone-sixty-fail" } else { "lk-gone-sixty" }, &["ada"], &files).await;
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

/// E13 / James Q1 at size: a kept copy that is a stack of sixty identical files takes the date
/// of the binned re-save in ONE file, the one the page named; the other fifty-nine keep no
/// details file and stay where they are (S4a bins no identical copy: that is S8). The time one
/// such Keep takes is printed, not asserted (a loaded build box would make it a flaky test).
#[tokio::test]
async fn p5_a_stack_of_sixty_identical_files_is_written_in_one_file() {
    let twin = |i: usize| format!("ada/S{i:02}/a.jpg");
    let b = "ada/S00/b.jpg";
    let mut names: Vec<(String, (u32, u32))> = (0..60).map(|i| (twin(i), (80, 60))).collect();
    names.push((b.to_string(), (72, 54)));
    let files: Vec<(&str, (u32, u32))> = names.iter().map(|(n, s)| (n.as_str(), *s)).collect();
    let (app, th) = app_with("lk-gone-stack-sixty", &["ada"], &files).await;
    super::hold_index_lag(&app.store.root);
    let twins: Vec<String> = (0..60).map(twin).collect();
    let links: Vec<(&str, &str, &str)> = twins.iter().map(|t| (t.as_str(), b, "saved")).collect();
    pairs(&app, &th, &links);
    give(&app, b, OLD);
    let ids = ids_of(&app);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let in_stack = p["a.jpg"]["version"]["files"].as_array().map(Vec::len);
    assert_eq!(in_stack, Some(60), "setup: the sixty identical files are one copy: {g}");
    let one = v3(&p, "a.jpg", "plan")["keeper"].as_str().unwrap_or_else(|| panic!("setup: no file to write: {g}")).to_string();
    assert_eq!(shown(&g), vec![json!({"to": one, "field": "date", "from": id(&p, "b.jpg")})], "setup: one arrival, on the one file: {g}");
    let began = std::time::Instant::now();
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    eprintln!("S4A2-COST a filling Keep of a 60-file stack + 1 copy took {} ms", began.elapsed().as_millis());
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "{}", r.json);
    let dated: Vec<&String> = twins.iter().filter(|t| date_of(&app, t).as_deref() == Some(OLD)).collect();
    let written: Vec<&String> = twins.iter().filter(|t| side_of(&app, t).is_some()).collect();
    assert_eq!(dated.len(), 1, "exactly one file of the stack has the date: {dated:?}");
    assert_eq!(ids[dated[0]], one, "and it is the one file the page named");
    assert_eq!(written, dated, "no other file of the stack got a details file");
    assert!(twins.iter().all(|t| app.store.full(t).is_file()), "S4a bins no identical copy (that is S8)");
}
