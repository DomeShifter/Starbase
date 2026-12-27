//! Card 654: each photo once on a person's Faces tab (people_copies.rs). What counts as the same photo
//! on the index alone; the page's numbers, its privacy and the answers through the router.

use std::collections::{BTreeSet, HashMap, HashSet};

use rusqlite::params;

use super::http::{Got, get, send};
use super::people_undo_tests::{Ix, M, open, rng};
use super::*;
use crate::photos::faces::{self, Found, Who};
use crate::photos::lookalike::{CHECK_VERSION, DIFFERENT, SAME, WAITING};
use crate::photos::lookalike_route::dismiss;
use crate::photos::people_copies::{Tile, tiles, version};
use crate::{Shared, auth};

const E: [f32; 4] = [1.0, 0.0, 0.0, 0.0];

/// The close check's answer about two pictures.
fn judged(ix: &Ix, x: &str, y: &str, verdict: i64, reason: Option<&str>, crop: Option<i64>, ver: i64) {
    let (a, b) = if x <= y { (x, y) } else { (y, x) };
    ix.with(|ix| {
        ix.conn().execute(
            "INSERT OR REPLACE INTO lookalike_pair(a, b, turn, tier, version, verdict, reason, crop_pct) VALUES(?1, ?2, 0, 1, ?3, ?4, ?5, ?6)",
            params![a, b, ver, verdict, reason, crop],
        )
    });
}

fn copy(ix: &Ix, x: &str, y: &str) {
    judged(ix, x, y, SAME, Some("saved"), Some(0), CHECK_VERSION);
}

/// The face numbers of each tile of person `p` as `user` sees them.
fn seen(ix: &Ix, user: &str, p: i64, cover: Option<i64>) -> Vec<Vec<i64>> {
    ix.with(|ix| {
        let mine = faces::faces_of(ix, M, Who::Person(p))?;
        Ok(tiles(ix, M, user, &mine, cover)?.iter().map(|t| t.faces.iter().map(|&i| mine[i].id).collect()).collect())
    })
}

#[test]
fn only_the_same_photo_saved_again_smaller_or_recoloured_is_a_copy() {
    let ix = open();
    let (a, b) = (ix.face("a", 0.1, E), ix.face("b", 0.1, E));
    let p = ix.person("Sam", &[a, b], &[]);
    let one = |ix: &Ix| seen(ix, "ada", p, None) == vec![vec![a, b]];
    assert!(!one(&ix), "nothing is known about the two pictures");
    for r in ["saved", "smaller", "colours"] {
        judged(&ix, "a", "b", SAME, Some(r), Some(0), CHECK_VERSION);
        assert!(one(&ix), "{r}");
    }
    judged(&ix, "a", "b", SAME, Some("saved"), None, CHECK_VERSION);
    assert!(one(&ix), "nothing cut off");
    for r in ["moment", "turned", "cropped", "cropped bw", "cropped colours", "burst", "", "something new"] {
        judged(&ix, "a", "b", SAME, Some(r), Some(0), CHECK_VERSION);
        assert!(!one(&ix), "{r:?} is another photo, or a doubt");
    }
    for (verdict, reason, crop, ver, why) in [
        (SAME, None, Some(0), CHECK_VERSION, "no reason"),
        (SAME, Some("smaller"), Some(2), CHECK_VERSION, "something is cut off"),
        (DIFFERENT, Some("saved"), Some(0), CHECK_VERSION, "judged different"),
        (WAITING, Some("saved"), Some(0), CHECK_VERSION, "not judged yet"),
        (SAME, Some("saved"), Some(0), CHECK_VERSION - 1, "judged by an older check"),
    ] {
        judged(&ix, "a", "b", verdict, reason, crop, ver);
        assert!(!one(&ix), "{why}");
    }
}

#[test]
fn copies_of_a_copy_that_do_not_match_stay_apart() {
    let ix = open();
    let f: Vec<i64> = ["a", "b", "c"].iter().map(|t| ix.face(t, 0.1, E)).collect();
    let p = ix.person("Sam", &f, &[]);
    copy(&ix, "a", "b");
    copy(&ix, "b", "c");
    assert_eq!(seen(&ix, "ada", p, None), [vec![f[0], f[1]], vec![f[2]]]);
    judged(&ix, "a", "c", SAME, Some("moment"), Some(0), CHECK_VERSION);
    assert_eq!(seen(&ix, "ada", p, None).len(), 2, "taken a moment apart");
    copy(&ix, "a", "c");
    assert_eq!(seen(&ix, "ada", p, None), [f]);
}

#[test]
fn two_people_in_one_photo_are_never_one_tile() {
    let ix = open();
    // Two faces of "Sam" side by side in both copies (one is really somebody else).
    let (a1, a2, b1, b2) = (ix.face("a", 0.1, E), ix.face("a", 0.6, E), ix.face("b", 0.6, E), ix.face("b", 0.1, E));
    let p = ix.person("Sam", &[a1, a2, b1, b2], &[]);
    copy(&ix, "a", "b");
    assert_eq!(seen(&ix, "ada", p, None), [vec![a1, b2], vec![a2, b1]], "by their place in the picture");
    // Somewhere else in the picture: not the same face.
    let ix = open();
    let (a, b) = (ix.face("a", 0.1, E), ix.face("b", 0.5, E));
    let p = ix.person("Sam", &[a, b], &[]);
    copy(&ix, "a", "b");
    assert_eq!(seen(&ix, "ada", p, None).len(), 2);
    // Two that could both be it, whoever the second one is with and whichever copy has it: a doubt.
    for (extra_in, with_sam) in [("b", true), ("b", false), ("a", true), ("a", false)] {
        let ix = open();
        let (a, b, x) = (ix.face("a", 0.1, E), ix.face("b", 0.1, E), ix.face(extra_in, 0.13, E));
        let (sam, tom) = if with_sam { (vec![a, b, x], vec![]) } else { (vec![a, b], vec![x]) };
        let p = ix.person("Sam", &sam, &[]);
        ix.person("Tom", &tom, &[]);
        copy(&ix, "a", "b");
        assert!(seen(&ix, "ada", p, None).iter().all(|t| t.len() == 1), "{extra_in} {with_sam}");
    }
}

#[test]
fn not_duplicates_splits_a_tile_for_who_said_so() {
    let ix = open();
    let (a, b) = (ix.face("a", 0.1, E), ix.face("b", 0.1, E));
    let p = ix.person("Sam", &[a, b], &[]);
    copy(&ix, "a", "b");
    let pair = [("b".to_string(), "a".to_string())];
    ix.with(|ix| dismiss(ix, "ada", &pair, true));
    assert_eq!((seen(&ix, "ada", p, None).len(), seen(&ix, "bob", p, None).len()), (2, 1));
    ix.with(|ix| dismiss(ix, "ada", &pair, false));
    assert_eq!(seen(&ix, "ada", p, None).len(), 1);
    ix.with(|ix| dismiss(ix, "bob", &pair, true));
    assert_eq!((seen(&ix, "ada", p, None).len(), seen(&ix, "bob", p, None).len()), (1, 2), "the other way round too");
}

#[test]
fn a_tile_shows_the_chosen_face_else_the_largest() {
    let ix = open();
    let f: Vec<i64> = ["a", "b", "c"].iter().map(|t| ix.face(t, 0.1, E)).collect();
    let p = ix.person("Sam", &f, &[]);
    for (x, y) in [("a", "b"), ("b", "c"), ("a", "c")] {
        copy(&ix, x, y);
    }
    assert_eq!(seen(&ix, "ada", p, None), [[f[0], f[1], f[2]]], "the same size: the lowest number");
    ix.with(|ix| ix.conn().execute("UPDATE faces SET px = 200 WHERE id = ?1", [f[1]]));
    assert_eq!(seen(&ix, "ada", p, None), [[f[1], f[0], f[2]]]);
    assert_eq!(seen(&ix, "ada", p, Some(f[2])), [[f[2], f[0], f[1]]]);
    assert_eq!(seen(&ix, "ada", p, Some(999)), [[f[1], f[0], f[2]]], "chosen elsewhere");
}

#[test]
fn a_later_copy_leaves_the_tiles_alone_and_a_new_grouping_is_a_new_version() {
    let ix = open();
    let f: Vec<i64> = ["b", "c", "d"].iter().map(|t| ix.face(t, 0.1, E)).collect();
    let p = ix.person("Sam", &f, &[]);
    let ver = |ix: &Ix| {
        ix.with(|ix| {
            let mine = faces::faces_of(ix, M, Who::Person(p))?;
            let t: Vec<Tile> = tiles(ix, M, "ada", &mine, None)?;
            Ok(version(&mine, &t))
        })
    };
    let alone = ver(&ix);
    copy(&ix, "b", "c");
    let two = ver(&ix);
    assert_ne!(alone, two);
    copy(&ix, "c", "d");
    judged(&ix, "b", "c", SAME, Some("moment"), Some(0), CHECK_VERSION);
    assert_ne!(ver(&ix), two, "as many tiles, but others");
    copy(&ix, "b", "c");
    assert_eq!(ver(&ix), two);
    // "a" sorts before the others, and matches only one of the two.
    let late = ix.face("a", 0.1, E);
    ix.with(|ix| ix.conn().execute("UPDATE faces SET person = ?1 WHERE id = ?2", params![p, late]));
    copy(&ix, "a", "c");
    assert_eq!(seen(&ix, "ada", p, None), [vec![f[0], f[1]], vec![f[2]], vec![late]]);
}

/// The same photo by its pair, the same place, but a face that is nothing like it: a pair judged wrongly.
#[test]
fn faces_that_are_not_alike_are_never_one_tile() {
    let ix = open();
    let like = |s: f32| [s, (1.0 - s * s).sqrt(), 0.0, 0.0];
    let (a, b) = (ix.face("a", 0.1, E), ix.face("b", 0.1, E));
    let p = ix.person("Sam", &[a, b], &[]);
    copy(&ix, "a", "b");
    let one = |emb: Vec<u8>| {
        ix.with(|ix| ix.conn().execute("UPDATE faces SET emb = ?1 WHERE id = ?2", params![emb, b]));
        seen(&ix, "ada", p, None) == [[a, b]]
    };
    assert!(one(faces::emb_to_blob(&like(0.3501))));
    assert!(!one(faces::emb_to_blob(&like(0.34))));
    assert!(!one(Vec::new()) && !one(faces::emb_to_blob(&[0.0; 4])), "no face data: a doubt");
    // Each of the tile, not only the first: "c" is like "a" and not like "b".
    assert!(one(faces::emb_to_blob(&[0.6, 0.8, 0.0, 0.0])));
    let c = ix.face("c", 0.1, [0.6, -0.8, 0.0, 0.0]);
    ix.with(|ix| ix.conn().execute("UPDATE faces SET person = ?1 WHERE id = ?2", params![p, c]));
    copy(&ix, "a", "c");
    copy(&ix, "b", "c");
    assert_eq!(seen(&ix, "ada", p, None), [vec![a, b], vec![c]]);
}

#[test]
fn half_the_same_place_is_the_same_place_and_less_is_not() {
    let ix = open();
    let (a, b) = (ix.face("a", 0.0, E), ix.face("b", 0.0, E));
    let p = ix.person("Sam", &[a, b], &[]);
    copy(&ix, "a", "b");
    let one = |h: f64| {
        ix.with(|ix| ix.conn().execute("UPDATE faces SET x = 0, y = 0, w = 0.5, h = CASE id WHEN ?1 THEN 0.5 ELSE ?2 END", params![a, h]));
        seen(&ix, "ada", p, None) == [[a, b]]
    };
    assert!(one(0.25), "exactly half");
    assert!(!one(0.2499), "just under half");
}

/// Whatever the pairs say: every face is in one tile, and all faces of a tile match each other.
#[test]
fn any_set_of_pairs_gives_tiles_whose_faces_all_match() {
    let mut s = 0x654_u64;
    let mut joined = 0;
    for _ in 0..60 {
        let ix = open();
        let names: Vec<String> = (0..7).map(|i| format!("t{i}")).collect();
        let (mut ids, mut at) = (Vec::new(), HashMap::new());
        for t in &names {
            for x in [0.1, 0.13, 0.6] {
                if !rng(&mut s).is_multiple_of(3) {
                    let e = [E, E, E, [0.0, 1.0, 0.0, 0.0]][(rng(&mut s) % 4) as usize];
                    let id = ix.face(t, x, e);
                    ids.push(id);
                    at.insert(id, (t.clone(), x, e));
                }
            }
        }
        let p = ix.person("Sam", &ids, &[]);
        let mut yes: HashSet<(String, String)> = HashSet::new();
        for (i, a) in names.iter().enumerate() {
            for b in &names[i + 1..] {
                match rng(&mut s) % 5 {
                    0 => {}
                    1 => judged(&ix, a, b, SAME, Some("moment"), Some(0), CHECK_VERSION),
                    _ => {
                        copy(&ix, a, b);
                        yes.insert((a.clone(), b.clone()));
                    }
                }
            }
        }
        let got = seen(&ix, "ada", p, None);
        let mut all: Vec<i64> = got.iter().flatten().copied().collect();
        all.sort_unstable();
        assert_eq!(all, ids);
        for t in got.iter().filter(|t| t.len() > 1) {
            joined += 1;
            for i in t {
                for j in t.iter().filter(|j| *j > i) {
                    let (a, b) = (&at[i], &at[j]);
                    let k = if a.0 < b.0 { (a.0.clone(), b.0.clone()) } else { (b.0.clone(), a.0.clone()) };
                    assert!(yes.contains(&k), "{a:?} {b:?}");
                    assert!((a.1 < 0.5) == (b.1 < 0.5), "{a:?} {b:?}");
                    assert_eq!(a.2, b.2, "{a:?} {b:?}");
                }
            }
        }
    }
    assert!(joined > 50, "{joined}");
}

#[test]
fn undo_on_a_tile_gives_each_face_its_own_state() {
    for act in ["remove", "confirm", "ignore", "notface"] {
        let ix = open();
        let f: Vec<i64> = ["a", "b", "c"].iter().map(|t| ix.face(t, 0.1, E)).collect();
        let p = ix.person("Sam", &f[..1], &f[1..]);
        ix.act("ada", p, "confirm", "s0", &f[1..2]);
        for (x, y) in [("a", "b"), ("b", "c"), ("a", "c")] {
            copy(&ix, x, y);
        }
        let t = seen(&ix, "ada", p, None);
        assert_eq!(t, std::slice::from_ref(&f));
        let was: Vec<_> = f.iter().map(|&i| ix.state(i)).collect();
        assert!(was[0].auto == 0 && was[1].auto == 1 && was[2].auto == 1 && was[1].ok != was[2].ok, "three different ones: {was:?}");
        ix.act("ada", p, act, "s1", &t[0]);
        assert_ne!(f.iter().map(|&i| ix.state(i)).collect::<Vec<_>>(), was, "{act}");
        ix.undo("ada", "s1");
        assert_eq!(f.iter().map(|&i| ix.state(i)).collect::<Vec<_>>(), was, "{act}");
    }
}

// ---- Through the router ----

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

const FILES: [(&str, u32); 7] = [
    ("ada/Pics/big.jpg", 60),
    ("ada/Pics/Again/big.jpg", 60), // the same file twice
    ("ada/Pics/small.jpg", 44),
    ("ada/Pics/other.jpg", 52),
    ("bob/ZZBOBONLY/recoloured.jpg", 36),
    ("bob/ZZBOBONLY/big.jpg", 60),   // Bob has that file too
    ("bob/ZZBOBONLY/alone.jpg", 28), // a photo only Bob has
];

/// Ada and Bob with [`FILES`], each picture with one face of person 1. `big`, `small` and Bob's
/// `recoloured` are one photo; `other` is another one. Returns the face of each content (by width).
async fn world(name: &str) -> (Shared, std::path::PathBuf, HashMap<u32, i64>) {
    let root = tmp(name);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ada", "Ada", "adapassword").unwrap();
    auth::add(&s, "bob", "Bob", "bobpassword").unwrap();
    for (p, w) in FILES {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), jpeg(&halves(w, 40))).unwrap();
    }
    s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    for (u, f) in [("ada", "ada/Pics"), ("bob", "bob/ZZBOBONLY")] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={f}"), Some(u), &[], "").await.status, 200);
    }
    let ph = service(&app.store).unwrap();
    let t = Instant::now();
    while ph.with_db(faces::thumb_paths).unwrap_or_default().len() < FILES.len() {
        assert!(t.elapsed() < Duration::from_secs(60), "never read");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let paths = ph.with_db(faces::thumb_paths).unwrap();
    let model = ph.face_model().to_string();
    let (mut ids, mut thumbs) = (HashMap::new(), HashMap::new());
    ph.with_db(|ix| ix.conn().execute_batch("INSERT INTO people(id, name, created) VALUES(1, '', 0);")).unwrap();
    for (p, w) in FILES {
        let thumb = paths.iter().find(|x| x.1 == p).unwrap().0.clone();
        if thumbs.insert(w, thumb.clone()).is_some() {
            continue;
        }
        let found = Found {
            x: 0.1,
            y: 0.1,
            w: 0.2,
            h: 0.2,
            score: 0.95,
            px: w as f32,
            emb: if w == 52 { vec![0.7, -0.714, 0.0, 0.0] } else { vec![1.0, w as f32 * 0.001, 0.0, 0.0] },
        };
        ph.with_db(|ix| {
            faces::keep(ix, &thumb, &model, &[found])?;
            let id: i64 = ix.conn().query_row("SELECT id FROM faces WHERE thumb = ?1", [&thumb], |r| r.get(0))?;
            ix.conn().execute("UPDATE faces SET person = 1, grp = NULL WHERE id = ?1", [id])?;
            ids.insert(w, id);
            Ok::<_, rusqlite::Error>(())
        })
        .unwrap();
    }
    for (x, y) in [(60, 44), (60, 36), (44, 36)] {
        super::lookalike_route_tests::saved_pair(&app, &thumbs[&x], &thumbs[&y]);
    }
    (app, root, ids)
}

/// The tiles of a page: (shown face, sure, [(face, files)]).
type Seen = Vec<(i64, u64, Vec<(i64, usize)>)>;

async fn page(app: &Shared, who: &str, more: &str) -> (Seen, Value) {
    let g = get(app, &format!("/api/photos/people/p1/faces?copies=1{more}"), Some(who), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let t = g.json["faces"].as_array().unwrap().iter().map(|f| {
        let copies = f["copies"].as_array().into_iter().flatten();
        (
            f["face"].as_i64().unwrap(),
            f["sure"].as_u64().unwrap(),
            copies.map(|c| (c["face"].as_i64().unwrap(), c["files"].as_array().unwrap().len())).collect(),
        )
    });
    (t.collect(), g.json.clone())
}

/// Makes `face` one the computer is unsure about, though still somewhat like its copies.
fn doubt(app: &Shared, face: i64) {
    let ph = service(&app.store).unwrap();
    let e = faces::emb_to_blob(&[0.4, 0.917, 0.0, 0.0]);
    ph.with_db(|ix| ix.conn().execute("UPDATE faces SET emb = ?1 WHERE id = ?2", params![e, face])).unwrap();
    // The values are kept per set of faces, and the set is the same.
    ph.sure.lock().unwrap().clear();
}

#[tokio::test]
async fn a_photo_kept_three_times_is_one_tile_of_three_files() {
    let (app, root, f) = world("copies-page").await;
    let (t, _) = page(&app, "ada", "").await;
    let by: HashMap<i64, Vec<(i64, usize)>> = t.iter().map(|t| (t.0, t.2.clone())).collect();
    assert_eq!(by.len(), 2, "{t:?}");
    assert_eq!(by[&f[&60]], [(f[&60], 2), (f[&44], 1)], "the largest is shown, with every file");
    assert_eq!(by[&f[&52]], [], "nothing is said of a photo kept once");
    let she = get(&app, "/api/photos/people/p1?copies=1", Some("ada"), &[]).await.json;
    assert_eq!((she["faces_total"].as_u64(), she["photos_total"].as_u64()), (Some(2), Some(4)), "2 faces in 4 files");
    // A page that was open already asks without `copies`, and gets the old list.
    let old = get(&app, "/api/photos/people/p1/faces", Some("ada"), &[]).await.json;
    assert_eq!((old["total"].as_u64(), old["faces"].as_array().unwrap().len()), (Some(3), 3));
    assert!(!old.to_string().contains("copies") && !old.to_string().contains("files"), "{old}");
    let she = get(&app, "/api/photos/people/p1", Some("ada"), &[]).await.json;
    assert_eq!((she["faces_total"].as_u64(), she["faces"].as_array().unwrap().len()), (Some(3), 3));
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_copy_i_may_not_see_is_not_counted() {
    let (app, root, f) = world("copies-private").await;
    let numbers = async || {
        let she = get(&app, "/api/photos/people/p1?copies=1", Some("ada"), &[]).await.json;
        let (t, v) = page(&app, "ada", "").await;
        (she["faces_total"].as_u64(), she["to_check"].as_u64(), she["photos_total"].as_u64(), v["total"].as_u64(), t)
    };
    let before = numbers().await;
    assert_eq!((before.0, before.1, before.2, before.3), (Some(2), Some(0), Some(4), Some(2)));
    // Bob's own two faces are unsure ones: no number of Ada's tells.
    doubt(&app, f[&36]);
    doubt(&app, f[&28]);
    assert_eq!(numbers().await, before);
    let (ada, all) = page(&app, "ada", "").await;
    let (mut bob, his) = page(&app, "bob", "").await;
    bob.retain(|t| t.0 != f[&28]);
    assert_eq!(ada.iter().flat_map(|t| &t.2).map(|c| c.1).sum::<usize>(), 3, "{ada:?}");
    assert_eq!(bob, [(f[&60], bob[0].1, vec![(f[&60], 1), (f[&36], 1)])], "Bob's own two files");
    let ids = |v: &Value| -> BTreeSet<String> {
        let copies = v["faces"].as_array().unwrap().iter().flat_map(|f| f["copies"].as_array().into_iter().flatten().cloned().collect::<Vec<_>>());
        copies.flat_map(|c| c["files"].as_array().unwrap().iter().map(|i| i.as_str().unwrap().to_string()).collect::<Vec<_>>()).collect()
    };
    assert!(ids(&all).is_disjoint(&ids(&his)));
    let marker = [f[&36].to_string(), "ZZBOBONLY".into(), "recoloured".into()];
    for u in ["/api/photos/people/p1?copies=1", "/api/photos/people/p1/faces?copies=1", "/api/photos/people/p1/faces?copies=1&sort=new"] {
        let g = get(&app, u, Some("ada"), &[]).await;
        let text = g.json.to_string();
        assert!(!text.contains(&marker[1]) && !text.contains(&marker[2]) && !text.contains(&format!("\"face\":{},", marker[0])), "{u}: {text}");
        for id in ids(&his) {
            assert!(!text.contains(&id), "{u}: a file of Bob's");
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn the_number_to_check_is_what_the_page_shows() {
    let (app, root, f) = world("copies-check").await;
    doubt(&app, f[&44]);
    let numbers = async || {
        let she = get(&app, "/api/photos/people/p1?copies=1", Some("ada"), &[]).await.json;
        (she["to_check"].as_u64().unwrap(), she["faces_total"].as_u64().unwrap(), she["version"].clone())
    };
    let (check, total, ver) = numbers().await;
    let (all, a) = page(&app, "ada", "").await;
    let (only, c) = page(&app, "ada", "&check=1").await;
    assert_eq!((check, total), (1, 2));
    assert_eq!((c["total"].as_u64(), a["total"].as_u64()), (Some(check), Some(total)));
    assert_eq!((only.len(), all.len()), (1, 2));
    assert_eq!((ver.clone(), ver), (a["version"].clone(), c["version"].clone()));
    // The unsure one is a copy behind the picture: the tile is as unsure as it.
    assert_eq!((only[0].0, only[0].2.len()), (f[&60], 2));
    assert!(only[0].1 < 60, "{only:?}");
    assert_eq!(all[0], only[0], "least sure first");
    // Confirmed, the whole tile: no longer to check.
    let yes: Vec<i64> = only[0].2.iter().map(|c| c.0).collect();
    let r = post(&app, "/api/photos/people/p1/confirm", "ada", json!({"faces": yes, "send": "a1"})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(numbers().await.0, 0);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_copy_that_came_later_is_not_answered() {
    let (app, root, f) = world("copies-later").await;
    let (t, first) = page(&app, "ada", "").await;
    let sent: Vec<i64> = t.iter().find(|t| t.0 == f[&60]).unwrap().2.iter().map(|c| c.0).collect();
    // Meanwhile `other` turns out to be the same photo too.
    let ph = service(&app.store).unwrap();
    let thumb = |id: i64| ph.with_db(|ix| ix.conn().query_row("SELECT thumb FROM faces WHERE id = ?1", [id], |r| r.get::<_, String>(0))).unwrap();
    for w in [60, 44] {
        super::lookalike_route_tests::saved_pair(&app, &thumb(f[&w]), &thumb(f[&52]));
    }
    let (t, now) = page(&app, "ada", "").await;
    assert_eq!(t.len(), 1, "one tile now");
    assert_ne!(first["version"], now["version"], "the page starts again, though no face changed");
    let r = post(&app, "/api/photos/people/p1/remove", "ada", json!({"faces": sent, "send": "a1"})).await;
    assert_eq!((r.status, r.json["changed"].as_u64()), (200, Some(2)), "{}", r.json);
    let (t, _) = page(&app, "ada", "").await;
    assert_eq!(t.iter().map(|t| t.0).collect::<Vec<_>>(), [f[&52]], "the face nobody was asked about stays");
    let u = post(&app, "/api/photos/people/undo", "ada", json!({"sends": ["a1"]})).await;
    assert_eq!((u.status, u.json["back"].as_u64()), (200, Some(2)), "{}", u.json);
    let _ = std::fs::remove_dir_all(root);
}

/// Run by hand: what the grouping costs on a page of a person with 20,000 faces, half of them copies.
#[test]
#[ignore = "20,000 faces: run by hand"]
fn grouping_20000_faces() {
    let ix = open();
    let n = 20_000;
    let (p, mine) = ix.with(|ix| {
        let c = ix.conn();
        c.execute_batch("BEGIN")?;
        let p = faces::new_person(c)?;
        for i in 0..n {
            c.execute(
                "INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb, person) VALUES(?1, ?2, 0.1, 0.1, 0.2, 0.2, 0.95, 80.0, x'0000803f', ?3)",
                params![format!("{:064x}", i as u64 * 0x9E37_79B9), M, p],
            )?;
        }
        // Photos kept 2 or 5 times (every copy with every other), and as many pairs of other people.
        let t = |i: usize| format!("{:064x}", i as u64 * 0x9E37_79B9);
        for i in (0..n / 2).step_by(5) {
            for a in 0..5 {
                for b in a + 1..5 {
                    let (x, y) = (t(i + a).min(t(i + b)), t(i + a).max(t(i + b)));
                    for (x, y) in [(x.clone(), y.clone()), (format!("z{x}"), format!("z{y}"))] {
                        c.execute(
                            "INSERT INTO lookalike_pair(a, b, turn, tier, version, verdict, reason) VALUES(?1, ?2, 0, 1, ?3, 1, 'saved')",
                            params![x, y, CHECK_VERSION],
                        )?;
                    }
                }
            }
        }
        c.execute_batch("COMMIT")?;
        Ok((p, faces::faces_of(ix, M, Who::Person(p))?))
    });
    let mut took: Vec<Duration> = Vec::new();
    for _ in 0..12 {
        let t = Instant::now();
        let got = ix.with(|ix| tiles(ix, M, "ada", &mine, None));
        took.push(t.elapsed());
        assert_eq!(got.len(), n / 2 + n / 10);
    }
    took.sort();
    eprintln!("GROUPING person {p}: {n} faces, 40,000 pairs: median {:?}, from {:?} to {:?}", took[6], took[0], took[11]);
}
