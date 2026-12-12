//! Faces: grouping, thresholds, the people changes, and the pure parts of the face worker.
//! None of these need the models (they run in CI); a real model run needs `--features ml` and
//! the model files, and is checked by hand (see ml.rs).

use std::collections::{HashMap, HashSet};

use super::faces::{self, Found, Plan, Snapshot, Tuning, Who, average_linkage, entry_questions, plan, plan_with, similarity, thresholds};
use super::index::Index;
use super::ml::{self, Det, TEMPLATE, YuStride, align, nms, similarity_transform, yunet_decode};

/// A unit vector near `base` (a person), nudged by `k` in another direction.
fn near(base: usize, k: usize, amount: f32) -> Vec<f32> {
    let mut v = [0f32; 16];
    v[base] = 1.0;
    v[8 + (k % 8)] += amount;
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.iter().map(|x| x / n).collect()
}

#[test]
fn thresholds_are_the_measured_ones() {
    let a = thresholds("auraface");
    assert_eq!((a.group_cut, a.suggest, a.auto), (0.75, 0.45, 0.55));
    let s = thresholds("sface");
    assert_eq!((s.group_cut, s.suggest, s.auto), (0.67, 0.54, 0.64));
    assert!(a.suggest < a.auto && s.suggest < s.auto);
}

#[test]
fn similarity_basics() {
    assert!((similarity(&[1.0, 0.0], &[2.0, 0.0]) - 1.0).abs() < 1e-6);
    assert!(similarity(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
    assert_eq!(similarity(&[0.0, 0.0], &[1.0, 0.0]), 0.0);
}

#[test]
fn average_linkage_separates_people() {
    // Three people, four faces each.
    let mut e = Vec::new();
    for p in 0..3 {
        for k in 0..4 {
            e.push(near(p, k, 0.3));
        }
    }
    let l = average_linkage(&e, 0.75);
    for p in 0..3 {
        let g: HashSet<usize> = (0..4).map(|k| l[p * 4 + k]).collect();
        assert_eq!(g.len(), 1, "one person, one group: {l:?}");
    }
    let all: HashSet<usize> = l.iter().copied().collect();
    assert_eq!(all.len(), 3, "three groups: {l:?}");
    // A cut of 0 keeps every (different) face alone; a cut of 2 joins everything.
    assert_eq!(average_linkage(&e, 0.0).iter().collect::<HashSet<_>>().len(), 12);
    assert_eq!(average_linkage(&e, 2.0).iter().collect::<HashSet<_>>().len(), 1);
    assert!(average_linkage(&[], 0.75).is_empty());
    assert_eq!(average_linkage(&[vec![1.0, 0.0]], 0.75), vec![0]);
}

#[test]
fn average_linkage_does_not_chain() {
    // A line of faces each close to the next, ends far apart: single linkage (and DBSCAN) chain
    // them into one group; average linkage must not join the two ends.
    let e: Vec<Vec<f32>> = (0..10)
        .map(|i| {
            let a = i as f32 * 0.25;
            vec![a.cos(), a.sin()]
        })
        .collect();
    let l = average_linkage(&e, 0.3);
    assert_ne!(l[0], l[9], "{l:?}");
}

#[test]
fn plan_matches_people_then_groups() {
    let t = thresholds("auraface");
    let mut people = HashMap::new();
    people.insert(7, vec![near(0, 0, 0.0)]);
    let snap = Snapshot {
        loose: vec![
            (1, near(0, 1, 0.2), true), // very like person 7: joins
            (2, near(0, 2, 1.6), true), // somewhat like person 7: offered (sim ~0.53 > auto? see below)
            (3, near(1, 0, 0.1), true), // a new person, two faces: a group
            (4, near(1, 1, 0.1), true),
            (5, near(2, 0, 0.0), true),  // alone: no group
            (6, near(1, 2, 0.1), false), // like 3/4 but not good enough to group
        ],
        people,
        not: HashMap::new(),
        weak: HashSet::from([6]),
        ..Snapshot::default()
    };
    let s2 = similarity(&snap.loose[1].1, &snap.people[&7][0]);
    let p = plan(&snap, t);
    let row = |id: i64| *p.iter().find(|r| r.0 == id).unwrap();
    assert_eq!(row(1).1, Some(7));
    if s2 >= t.auto {
        assert_eq!(row(2).1, Some(7));
    } else if s2 >= t.suggest {
        assert_eq!((row(2).1, row(2).2), (None, Some(7)));
    }
    assert_eq!(row(3).3, Some(3));
    assert_eq!(row(4).3, Some(3), "a group is named by its smallest face id");
    assert_eq!(row(5).3, None, "groups of one stay loose");
    assert_eq!(row(6).3, None, "weak faces never group");
    // A face taken away from a person is never matched to them again.
    let mut snap = snap;
    snap.not.insert(1, HashSet::from([7]));
    assert_eq!(plan(&snap, t).iter().find(|r| r.0 == 1).unwrap().1, None);
}

/// Card 182 Rec 11 (a): a weak face joins an existing group like it (never starts one); (b) two
/// unnamed groups that are alike are asked about, unlike ones are not.
#[test]
fn weak_faces_join_groups_and_alike_groups_are_asked() {
    let t = thresholds("auraface");
    let snap = Snapshot {
        loose: vec![
            (1, near(1, 0, 0.1), true),
            (2, near(1, 1, 0.1), true),
            (3, near(1, 2, 0.1), false), // weak, like 1/2
            (4, near(2, 0, 0.1), false), // weak, alone
            (5, near(3, 0, 0.0), true),
            (6, near(3, 1, 0.0), true),
        ],
        weak: HashSet::from([3, 4]),
        ..Snapshot::default()
    };
    let row = |p: &Plan, id: i64| *p.iter().find(|r| r.0 == id).unwrap();
    let off = plan(&snap, t);
    assert_eq!(row(&off, 3).3, None, "off by default");
    let on = plan_with(&snap, t, Tuning { weak_join: true });
    assert_eq!(row(&on, 3).3, Some(1), "a weak face joins the group it is like");
    assert_eq!(row(&on, 4).3, None, "a weak face alone never starts a group");
    let q = entry_questions(&snap, &on, t, false);
    assert!(q.iter().all(|(a, b, sim)| a != b && *sim >= t.suggest), "{q:?}");
    let alike = similarity(&near(1, 0, 0.0), &near(3, 0, 0.0)) >= t.suggest;
    assert_eq!(q.iter().any(|(a, b, _)| (*a, *b) == (1, 5)), alike, "{q:?}");
}

/// Card 182 step 7b: two faces of one picture are never one person: never one group (even when
/// alike), never both put with one person, never asked about together, and a face of a picture a
/// person is confirmed in is never put with or offered that person.
#[test]
fn faces_of_one_picture_are_never_one_person() {
    let t = thresholds("auraface");
    let pic = |v: &[(i64, &str)]| v.iter().map(|(id, p)| (*id, p.to_string())).collect::<HashMap<_, _>>();
    // 1 and 2 are alike but in one picture; 3 is like both, in another picture.
    let snap = Snapshot {
        loose: vec![(1, near(1, 0, 0.0), true), (2, near(1, 1, 0.05), true), (3, near(1, 2, 0.05), true)],
        pic: pic(&[(1, "a"), (2, "a"), (3, "b")]),
        ..Snapshot::default()
    };
    let p = plan(&snap, t);
    let g = |p: &Plan, id: i64| p.iter().find(|r| r.0 == id).unwrap().3;
    assert!(g(&p, 1).is_none() || g(&p, 1) != g(&p, 2), "{p:?}");
    assert!(g(&p, 3).is_some(), "3 still groups with one of them: {p:?}");
    // Without pictures they would all be one group (the rule is what keeps 1 and 2 apart).
    let free = Snapshot { loose: snap.loose.clone(), ..Snapshot::default() };
    assert_eq!(g(&plan(&free, t), 1), g(&plan(&free, t), 2));
    // Questions: never between two entries sharing a picture.
    let ab = Snapshot { loose: snap.loose[..2].to_vec(), pic: pic(&[(1, "a"), (2, "a")]), ..Snapshot::default() };
    let pp = plan(&ab, t);
    assert!(entry_questions(&ab, &pp, t, true).is_empty(), "same picture is never asked");
    // People: two faces of one picture like person 7 → only the more alike joins; a face of a
    // picture 7 is confirmed in is neither put with 7 nor offered 7.
    let mut people = HashMap::new();
    people.insert(7, vec![near(0, 0, 0.0)]);
    let snap = Snapshot {
        loose: vec![(1, near(0, 1, 0.05), true), (2, near(0, 2, 0.15), true)],
        people: people.clone(),
        pic: pic(&[(1, "a"), (2, "a")]),
        ..Snapshot::default()
    };
    let p = plan(&snap, t);
    let row = |p: &Plan, id: i64| *p.iter().find(|r| r.0 == id).unwrap();
    assert_eq!(row(&p, 1).1, Some(7), "{p:?}");
    assert_eq!((row(&p, 2).1, row(&p, 2).2), (None, None), "{p:?}");
    let snap = Snapshot {
        loose: vec![(3, near(0, 3, 0.05), true)],
        people,
        pic: pic(&[(3, "c")]),
        person_pics: HashMap::from([(7, HashSet::from(["c".to_string()]))]),
        ..Snapshot::default()
    };
    let p = plan(&snap, t);
    assert_eq!((row(&p, 3).1, row(&p, 3).2), (None, None), "{p:?}");
}

fn found(e: Vec<f32>) -> Found {
    Found { x: 0.1, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: e }
}

fn index() -> std::sync::Mutex<Index> {
    let dir = std::env::temp_dir().join(format!("starbase-faces-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    std::sync::Mutex::new(Index::open(&dir.join("index.sqlite")).unwrap())
}

#[test]
fn name_merge_remove_and_regroup() {
    let lock = index();
    {
        let ix = lock.lock().unwrap();
        faces::keep(&ix, "aa", "auraface", &[found(near(0, 0, 0.1)), found(near(1, 0, 0.1))]).unwrap();
        faces::keep(&ix, "bb", "auraface", &[found(near(0, 1, 0.1)), found(near(1, 1, 0.1))]).unwrap();
        // Kept again: replaced, not doubled.
        faces::keep(&ix, "bb", "auraface", &[found(near(0, 1, 0.1)), found(near(1, 1, 0.1))]).unwrap();
        assert_eq!(faces::faces(&ix, "auraface").unwrap().len(), 4);
    }
    faces::regroup(&lock, "auraface").unwrap();
    let ix = lock.lock().unwrap();
    let all = faces::faces(&ix, "auraface").unwrap();
    let groups: HashSet<Who> = all.iter().filter_map(Who::of).collect();
    assert_eq!(groups.len(), 2, "{all:?}");
    // Name one group: it becomes a person.
    let g = *groups.iter().next().unwrap();
    let p = faces::name(&ix, g, "ada", "Ann").unwrap();
    assert_eq!(faces::people(&ix, "ada").unwrap()[&p], "Ann");
    // Names are per account: bob doesn't see ada's name, and his own doesn't change hers.
    assert!(faces::people(&ix, "bob").unwrap().is_empty());
    assert_eq!(faces::name(&ix, Who::Person(p), "bob", "Annie").unwrap(), p);
    assert_eq!(faces::people(&ix, "ada").unwrap()[&p], "Ann");
    assert_eq!(faces::people(&ix, "bob").unwrap()[&p], "Annie");
    let ann: Vec<_> = faces::faces(&ix, "auraface").unwrap().into_iter().filter(|f| f.person == Some(p)).collect();
    assert_eq!(ann.len(), 2);
    // Merge the other group into Ann, then take one wrong face out.
    let other = *groups.iter().find(|w| **w != g).unwrap();
    assert_eq!(faces::merge(&ix, other, Who::Person(p)).unwrap(), p);
    assert_eq!(faces::faces(&ix, "auraface").unwrap().iter().filter(|f| f.person == Some(p)).count(), 4);
    let wrong = faces::faces(&ix, "auraface").unwrap().into_iter().find(|f| f.person == Some(p)).unwrap().id;
    assert!(faces::remove(&ix, Who::Person(p), wrong).unwrap());
    assert!(!faces::remove(&ix, Who::Person(p), wrong).unwrap(), "already out");
    drop(ix);
    // Regrouping never puts it back with Ann.
    faces::regroup(&lock, "auraface").unwrap();
    let ix = lock.lock().unwrap();
    let f = faces::faces(&ix, "auraface").unwrap().into_iter().find(|f| f.id == wrong).unwrap();
    assert_eq!(f.person, None);
    // Progress: two thumbnails looked at.
    assert_eq!(faces::progress(&ix, "auraface").2, 4);
    assert!(faces::todo(&ix, "auraface", 10).unwrap().is_empty());
}

#[test]
fn who_ids_round_trip() {
    assert_eq!(Who::parse("p12"), Some(Who::Person(12)));
    assert_eq!(Who::parse("g3").map(Who::key).as_deref(), Some("g3"));
    assert_eq!(Who::parse("x1"), None);
    assert_eq!(Who::parse("p"), None);
    assert_eq!(Who::parse(""), None);
}

#[test]
fn similarity_transform_recovers_a_known_one() {
    let id = similarity_transform(&TEMPLATE, &TEMPLATE);
    assert!((id[0] - 1.0).abs() < 1e-4 && id[1].abs() < 1e-4 && id[2].abs() < 1e-3 && id[3].abs() < 1e-3, "{id:?}");
    // Landmarks at twice the size and shifted: the transform halves and shifts back.
    let src = TEMPLATE.map(|[x, y]| [2.0 * x + 50.0, 2.0 * y + 20.0]);
    let [a, b, tx, ty] = similarity_transform(&src, &TEMPLATE);
    assert!((a - 0.5).abs() < 1e-4 && b.abs() < 1e-4 && (tx + 25.0).abs() < 1e-2 && (ty + 10.0).abs() < 1e-2);
}

#[test]
fn align_takes_the_face() {
    // A picture whose left half is red: a face placed at the template in its left half comes out red.
    let img = image::RgbImage::from_fn(400, 200, |x, _| if x < 200 { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 0, 255]) });
    let kps = TEMPLATE.map(|[x, y]| [x + 40.0, y + 40.0]);
    let face = align(&img, &kps);
    assert_eq!(face.dimensions(), (112, 112));
    assert_eq!(face.get_pixel(56, 56).0, [255, 0, 0]);
}

#[test]
fn yunet_decoding_and_nms() {
    // One 32×32 input, stride 32: one cell with a face, score sqrt(0.9 × 0.9) = 0.9.
    let cls = [0.9f32];
    let obj = [0.9f32];
    let bbox = [0.5f32, 0.5, 0.0, 0.0]; // centre of the cell, 32×32
    let kps = [0.2f32, 0.3, 0.8, 0.3, 0.5, 0.5, 0.3, 0.7, 0.7, 0.7];
    let s = [YuStride { stride: 32, cls: &cls, obj: &obj, bbox: &bbox, kps: &kps }];
    let d = yunet_decode(&s, 32, 32, 0.7);
    assert_eq!(d.len(), 1);
    assert!((d[0].score - 0.9).abs() < 1e-5);
    assert_eq!((d[0].x, d[0].y, d[0].w, d[0].h), (0.0, 0.0, 32.0, 32.0));
    assert!((d[0].kps[1][0] - 25.6).abs() < 1e-4);
    // Below the score: dropped; short outputs: no panic.
    assert!(yunet_decode(&s, 32, 32, 0.95).is_empty());
    let short = [YuStride { stride: 8, cls: &cls, obj: &obj, bbox: &bbox, kps: &kps }];
    assert_eq!(yunet_decode(&short, 32, 32, 0.7).len(), 1);
    let a = Det { x: 0.0, y: 0.0, w: 10.0, h: 10.0, score: 0.9, kps: [[0.0; 2]; 5] };
    let b = Det { x: 1.0, y: 1.0, w: 10.0, h: 10.0, score: 0.8, kps: [[0.0; 2]; 5] };
    let c = Det { x: 50.0, y: 50.0, w: 10.0, h: 10.0, score: 0.7, kps: [[0.0; 2]; 5] };
    let kept = nms(vec![b, c.clone(), a.clone()], 0.3);
    assert_eq!(kept, vec![a, c]);
}

#[test]
fn inputs_have_the_right_shape() {
    let img = image::RgbImage::from_pixel(40, 33, image::Rgb([10, 20, 30]));
    let (scale, v) = ml::yunet_input(&img);
    let n = ml::YUNET_SIZE;
    assert_eq!(v.len(), 3 * n * n, "always the model's fixed square");
    assert!((scale - n as f32 / 40.0).abs() < 1e-6);
    assert_eq!((v[0], v[n * n], v[2 * n * n]), (30.0, 20.0, 10.0), "BGR");
    assert_eq!(v[n * n - 1], 0.0, "padding below the picture is black");
    let face = image::RgbImage::from_pixel(112, 112, image::Rgb([255, 0, 127]));
    let a = ml::embed_input(&face, "auraface");
    assert_eq!(a.len(), 3 * 112 * 112);
    assert!((a[0] - 1.0).abs() < 1e-6 && (a[112 * 112] + 1.0).abs() < 1e-6);
    assert_eq!(ml::embed_input(&face, "sface")[0], 255.0);
}

#[test]
fn registry_names_files_and_licences() {
    for n in ["yunet", "auraface", "sface"] {
        let m = ml::model_file(n).unwrap();
        assert!(m.file.ends_with(".onnx") && !m.licence.is_empty());
        assert!(!m.licence.contains("NC"), "only permissive models");
    }
    assert!(ml::model_file("buffalo_l").is_none());
    // The button's files are pinned: an exact https URL, a SHA-256 and a size.
    for n in ["yunet", "auraface"] {
        let g = ml::model_file(n).unwrap().get.as_ref().unwrap();
        assert!(g.url.starts_with("https://") && g.url.ends_with(ml::model_file(n).unwrap().file), "{}", g.url);
        assert!(g.sha256.len() == 64 && g.sha256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert!(g.size > 100_000);
    }
}

/// A unit vector `a`·e0 + `b`·e1 + `c`·e(2+k): faces of a "new person" e1 that look a bit like e0.
fn mix(a: f32, b: f32, k: usize, c: f32) -> Vec<f32> {
    let mut v = [0f32; 16];
    v[0] = a;
    v[1] = b;
    v[2 + k] += c;
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.iter().map(|x| x / n).collect()
}

/// James 2026-11-26: new scans only ever added faces to existing people. Cause: faces matched
/// automatically were used as the person's faces too, so one borderline match of a new person
/// pulled every later face of them in. Now a new person's faces, scanned in separate passes,
/// form a new group, like on a first scan.
#[test]
fn a_new_person_in_a_later_scan_becomes_a_new_group() {
    let t = thresholds("auraface");
    let lock = index();
    {
        let ix = lock.lock().unwrap();
        // First scan: Ann, named.
        faces::keep(&ix, "a1", "auraface", &[found(near(0, 0, 0.1))]).unwrap();
        faces::keep(&ix, "a2", "auraface", &[found(near(0, 1, 0.1))]).unwrap();
    }
    faces::regroup(&lock, "auraface").unwrap();
    let ann = {
        let ix = lock.lock().unwrap();
        let g = faces::faces(&ix, "auraface").unwrap().iter().find_map(Who::of).unwrap();
        faces::name(&ix, g, "ada", "Ann").unwrap()
    };
    // Later scan, one batch at a time: Bea's first face happens to look a bit like Ann.
    let b1 = mix(0.6, 0.8, 0, 0.0);
    assert!(similarity(&b1, &near(0, 0, 0.1)) >= t.auto, "the borderline match this test is about");
    lock.lock().map(|ix| faces::keep(&ix, "b1", "auraface", &[found(b1)]).unwrap()).unwrap();
    faces::regroup(&lock, "auraface").unwrap();
    for (k, key) in ["b2", "b3"].iter().enumerate() {
        lock.lock().map(|ix| faces::keep(&ix, key, "auraface", &[found(mix(0.15, 1.0, k + 1, 0.1))]).unwrap()).unwrap();
        faces::regroup(&lock, "auraface").unwrap();
    }
    let ix = lock.lock().unwrap();
    let all = faces::faces(&ix, "auraface").unwrap();
    let bea: Vec<_> = all.iter().filter(|f| f.thumb.starts_with('b')).collect();
    assert!(bea.iter().all(|f| f.person.is_none()), "none of Bea's faces is Ann: {all:?}");
    let g = bea[0].grp;
    assert!(g.is_some() && bea.iter().all(|f| f.grp == g), "Bea is one new group: {all:?}");
    assert_eq!(bea.iter().find(|f| f.thumb == "b1").unwrap().suggest, Some(ann), "Ann is only offered");
    assert_eq!(all.iter().filter(|f| f.person == Some(ann)).count(), 2);
}

/// New faces of a known person still join them without asking.
#[test]
fn new_faces_of_a_known_person_still_join() {
    let lock = index();
    // One face per picture: one person is never twice in a picture (card 182 step 7b).
    lock.lock()
        .map(|ix| {
            faces::keep(&ix, "a1", "auraface", &[found(near(0, 0, 0.1))]).unwrap();
            faces::keep(&ix, "a1b", "auraface", &[found(near(0, 1, 0.1))]).unwrap();
        })
        .unwrap();
    faces::regroup(&lock, "auraface").unwrap();
    let ann = {
        let ix = lock.lock().unwrap();
        let g = faces::faces(&ix, "auraface").unwrap().iter().find_map(Who::of).unwrap();
        faces::name(&ix, g, "ada", "Ann").unwrap()
    };
    lock.lock()
        .map(|ix| {
            faces::keep(&ix, "a2", "auraface", &[found(near(0, 2, 0.2))]).unwrap();
            faces::keep(&ix, "a2b", "auraface", &[found(near(0, 3, 0.2))]).unwrap();
        })
        .unwrap();
    faces::regroup(&lock, "auraface").unwrap();
    // Looked at again in later passes: they stay.
    faces::regroup(&lock, "auraface").unwrap();
    let ix = lock.lock().unwrap();
    assert_eq!(faces::faces(&ix, "auraface").unwrap().iter().filter(|f| f.person == Some(ann)).count(), 4);
}

/// Face pictures are cut from the big thumbnail: a face 10% of a 1024 px picture is ~154 px of
/// it (from the 256 one it was ~38 px), scaled to the 256 px People asks for.
#[test]
fn face_crop_is_square_and_sharp() {
    let mut img = image::RgbImage::new(1024, 768);
    for (x, y, p) in img.enumerate_pixels_mut() {
        *p = image::Rgb([(x / 4) as u8, (y / 3) as u8, 0]);
    }
    let c = faces::face_crop(&img, [0.45, 0.4, 0.1, 0.1], 256);
    assert_eq!(c.dimensions(), (256, 256));
    // The face's centre stays in the middle.
    let mid = c.get_pixel(128, 128);
    assert!((mid[0] as i32 - 128).abs() <= 2 && (mid[1] as i32 - 115).abs() <= 2, "{mid:?}");
    // Near an edge it moves inside the picture; bigger than the picture, it's the whole height.
    assert_eq!(faces::face_crop(&img, [0.95, 0.0, 0.05, 0.05], 256).dimensions(), (256, 256));
    assert_eq!(faces::face_crop(&img, [0.0, 0.0, 1.0, 1.0], 64).dimensions(), (64, 64));
    assert_eq!(faces::face_crop(&image::RgbImage::new(0, 0), [0.1, 0.1, 0.1, 0.1], 32).dimensions(), (32, 32));
}

/// Ann, named from two faces (near 0), in a fresh index.
fn with_ann() -> (std::sync::Mutex<Index>, i64) {
    let lock = index();
    // One face per picture: one person is never twice in a picture (card 182 step 7b).
    lock.lock()
        .map(|ix| {
            faces::keep(&ix, "a1", "auraface", &[found(near(0, 0, 0.1))]).unwrap();
            faces::keep(&ix, "a1b", "auraface", &[found(near(0, 1, 0.1))]).unwrap();
        })
        .unwrap();
    faces::regroup(&lock, "auraface").unwrap();
    let ann = {
        let ix = lock.lock().unwrap();
        let g = faces::faces(&ix, "auraface").unwrap().iter().find_map(Who::of).unwrap();
        faces::name(&ix, g, "ada", "Ann").unwrap()
    };
    (lock, ann)
}

fn by_thumb(lock: &std::sync::Mutex<Index>, thumb: &str) -> faces::Face {
    let ix = lock.lock().unwrap();
    faces::faces(&ix, "auraface").unwrap().into_iter().find(|f| f.thumb == thumb).unwrap()
}

/// James 2026-11-27: a face removed from a person comes back as its own unnamed group (it can be
/// named or merged) and is never put back with that person, however like them it is.
#[test]
fn a_removed_face_is_a_new_face_and_never_rejoins() {
    let (lock, ann) = with_ann();
    lock.lock().map(|ix| faces::keep(&ix, "a2", "auraface", &[found(near(0, 2, 0.1))]).unwrap()).unwrap();
    faces::regroup(&lock, "auraface").unwrap();
    let f = by_thumb(&lock, "a2");
    assert_eq!(f.person, Some(ann), "a sure match joins on its own");
    assert!(lock.lock().map(|ix| faces::remove(&ix, Who::Person(ann), f.id).unwrap()).unwrap());
    for _ in 0..2 {
        let g = by_thumb(&lock, "a2");
        assert_eq!((g.person, g.grp), (None, Some(f.id)), "its own unnamed group");
        faces::regroup(&lock, "auraface").unwrap();
    }
    let ix = lock.lock().unwrap();
    // Nameable: it becomes a person of its own.
    let p = faces::name(&ix, Who::Group(f.id), "ada", "Bea").unwrap();
    assert_ne!(p, ann);
    drop(ix);
    faces::regroup(&lock, "auraface").unwrap();
    assert_eq!(by_thumb(&lock, "a2").person, Some(p));
}

/// A face only somewhat like Ann (between "maybe" and "sure") isn't joined: it is asked about.
#[test]
fn a_borderline_match_is_asked_not_joined() {
    let t = thresholds("auraface");
    let (lock, ann) = with_ann();
    let e = mix(0.5, 0.866, 3, 0.0);
    let sim = similarity(&e, &near(0, 0, 0.1)).max(similarity(&e, &near(0, 1, 0.1)));
    assert!(sim >= t.suggest && sim < t.auto, "borderline: {sim}");
    lock.lock().map(|ix| faces::keep(&ix, "b1", "auraface", &[found(e)]).unwrap()).unwrap();
    faces::regroup(&lock, "auraface").unwrap();
    let f = by_thumb(&lock, "b1");
    assert_eq!((f.person, f.suggest), (None, Some(ann)));
    // Yes: it joins Ann, and stays there.
    assert!(lock.lock().map(|ix| faces::answer(&ix, f.id, ann, true).unwrap()).unwrap());
    faces::regroup(&lock, "auraface").unwrap();
    assert_eq!(by_thumb(&lock, "b1").person, Some(ann));
}

/// "No" is kept: never asked again, never joined, even after the person gets more faces.
#[test]
fn no_is_remembered() {
    let (lock, ann) = with_ann();
    lock.lock().map(|ix| faces::keep(&ix, "b1", "auraface", &[found(mix(0.5, 0.866, 3, 0.0))]).unwrap()).unwrap();
    faces::regroup(&lock, "auraface").unwrap();
    let f = by_thumb(&lock, "b1");
    assert_eq!(f.suggest, Some(ann));
    assert!(lock.lock().map(|ix| faces::answer(&ix, f.id, ann, false).unwrap()).unwrap());
    // Ann gets a face very like this one (it lands in b1's group; "Yes" to it): b1 is still
    // never joined or asked about.
    lock.lock().map(|ix| faces::keep(&ix, "a3", "auraface", &[found(mix(0.5, 0.866, 4, 0.05))]).unwrap()).unwrap();
    faces::regroup(&lock, "auraface").unwrap();
    let a3 = by_thumb(&lock, "a3");
    assert_eq!(a3.suggest, Some(ann));
    assert!(lock.lock().map(|ix| faces::answer(&ix, a3.id, ann, true).unwrap()).unwrap());
    assert_eq!(by_thumb(&lock, "a3").person, Some(ann));
    faces::regroup(&lock, "auraface").unwrap();
    let g = by_thumb(&lock, "b1");
    assert_eq!((g.person, g.suggest), (None, None), "{g:?}");
    assert!(!lock.lock().map(|ix| faces::answer(&ix, 999_999, ann, true).unwrap()).unwrap(), "no such face");
}

fn found_at(e: Vec<f32>, x: f32) -> Found {
    Found { x, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: e }
}

/// James 2026-11-27: ignoring a group takes it out of People and grouping; undoing brings the
/// same group back. Nothing is deleted.
#[test]
fn ignore_a_group_and_undo() {
    let lock = index();
    lock.lock()
        .map(|ix| {
            faces::keep(&ix, "s1", "auraface", &[found(near(2, 0, 0.1))]).unwrap();
            faces::keep(&ix, "s1b", "auraface", &[found(near(2, 1, 0.1))]).unwrap();
        })
        .unwrap();
    faces::regroup(&lock, "auraface").unwrap();
    let g = by_thumb(&lock, "s1").grp.expect("a group");
    let ids: Vec<i64> =
        lock.lock().map(|ix| faces::faces(&ix, "auraface").unwrap().iter().filter(|f| f.grp == Some(g)).map(|f| f.id).collect()).unwrap();
    assert_eq!(ids.len(), 2);
    assert_eq!(lock.lock().map(|ix| faces::mark(&ix, &ids, faces::IGNORED).unwrap()).unwrap(), 2);
    faces::regroup(&lock, "auraface").unwrap();
    {
        let ix = lock.lock().unwrap();
        assert!(faces::faces(&ix, "auraface").unwrap().is_empty(), "out of People and grouping");
        let m = faces::marked(&ix, "auraface").unwrap();
        assert_eq!(m.len(), 2);
        assert!(m.iter().all(|f| f.state == faces::IGNORED && f.grp == Some(g)));
        // Not on the "not a face" list: undoing that does nothing.
        assert_eq!(faces::unmark(&ix, &ids, faces::NOT_FACE, false).unwrap(), 0);
        assert_eq!(faces::unmark(&ix, &ids, faces::IGNORED, false).unwrap(), 2);
    }
    faces::regroup(&lock, "auraface").unwrap();
    let ix = lock.lock().unwrap();
    let all = faces::faces(&ix, "auraface").unwrap();
    assert!(all.len() == 2 && all.iter().all(|f| f.grp == Some(g)), "the same group again: {all:?}");
}

/// An ignored face of a person: never that person again, never asked about; "Assign to…" gives
/// it to someone; "Group again" lets grouping decide afresh.
#[test]
fn an_ignored_face_leaves_its_person_and_can_be_assigned_or_grouped_again() {
    let (lock, ann) = with_ann();
    let f = by_thumb(&lock, "a1");
    assert_eq!(f.person, Some(ann));
    lock.lock().map(|ix| faces::mark(&ix, &[f.id], faces::IGNORED).unwrap()).unwrap();
    faces::regroup(&lock, "auraface").unwrap();
    {
        let ix = lock.lock().unwrap();
        assert!(faces::faces(&ix, "auraface").unwrap().iter().all(|g| g.id != f.id));
        assert!(!faces::answer(&ix, f.id, ann, true).unwrap(), "no questions about an ignored face");
        // Group again: back without a group; regrouping never puts it with Ann (taken from her).
        assert_eq!(faces::unmark(&ix, &[f.id], faces::IGNORED, true).unwrap(), 1);
    }
    faces::regroup(&lock, "auraface").unwrap();
    let g = lock.lock().unwrap();
    let back = faces::face(&g, f.id).unwrap().unwrap();
    assert_eq!((back.person, back.state), (None, 0));
    // Ignore again, then assign it to Ann after all.
    faces::mark(&g, &[f.id], faces::IGNORED).unwrap();
    assert_eq!(faces::assign(&g, &[f.id], ann).unwrap(), 1);
    let back = faces::face(&g, f.id).unwrap().unwrap();
    assert_eq!((back.person, back.state), (Some(ann), 0));
    assert_eq!(faces::assign(&g, &[f.id], ann).unwrap(), 0, "only marked faces are assigned here");
}

/// "Not a face" survives the picture being looked at again (same box, a little off); a face
/// somewhere else in the picture is new. "It is a face" undoes it.
#[test]
fn not_a_face_is_not_found_again_on_a_rescan() {
    let lock = index();
    lock.lock().map(|ix| faces::keep(&ix, "d1", "auraface", &[found_at(near(3, 0, 0.1), 0.1), found_at(near(4, 0, 0.1), 0.6)]).unwrap()).unwrap();
    let doll = by_thumb(&lock, "d1")
        .id
        .min(lock.lock().map(|ix| faces::faces(&ix, "auraface").unwrap().iter().find(|f| f.bx[0] < 0.3).unwrap().id).unwrap());
    lock.lock().map(|ix| faces::mark(&ix, &[doll], faces::NOT_FACE).unwrap()).unwrap();
    // Looked at again: the doll's box a little moved, the other face still there.
    lock.lock().map(|ix| faces::keep(&ix, "d1", "auraface", &[found_at(near(3, 1, 0.1), 0.12), found_at(near(4, 1, 0.1), 0.6)]).unwrap()).unwrap();
    faces::regroup(&lock, "auraface").unwrap();
    let ix = lock.lock().unwrap();
    let shown = faces::faces(&ix, "auraface").unwrap();
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!((shown[0].bx[0] - 0.6).abs() < 1e-6);
    let m = faces::marked(&ix, "auraface").unwrap();
    assert_eq!((m.len(), m[0].state), (1, faces::NOT_FACE));
    assert!(faces::overlap([0.1, 0.1, 0.2, 0.2], [0.6, 0.1, 0.2, 0.2]) < faces::SAME_BOX);
    assert_eq!(faces::unmark(&ix, &[m[0].id], faces::NOT_FACE, false).unwrap(), 1);
    assert_eq!(faces::faces(&ix, "auraface").unwrap().len(), 2, "It is a face: back");
}

fn at(x: f32, y: f32, e: Vec<f32>) -> Found {
    Found { x, y, ..found(e) }
}

#[test]
fn recheck_adds_only_missed_faces() {
    let lock = index();
    {
        let ix = lock.lock().unwrap();
        // Looked at by the old finder: Ann's face and a doll; her friend next to her was missed.
        faces::keep(&ix, "aa", "auraface", &[at(0.1, 0.1, near(0, 0, 0.1)), at(0.6, 0.6, near(2, 0, 0.1))]).unwrap();
        faces::keep(&ix, "bb", "auraface", &[at(0.1, 0.1, near(0, 1, 0.1))]).unwrap();
        ix.conn().execute("UPDATE faces_done SET detect = 1", []).unwrap();
        assert_eq!(faces::recheck_progress(&ix, "auraface"), (0, 2));
    }
    faces::regroup(&lock, "auraface").unwrap();
    let ix = lock.lock().unwrap();
    let before = faces::faces(&ix, "auraface").unwrap();
    let ann_face = before.iter().find(|f| f.thumb == "aa" && f.bx[0] < 0.5).unwrap().clone();
    let doll = before.iter().find(|f| f.bx[0] > 0.5).unwrap().id;
    let ann = faces::name(&ix, Who::of(&ann_face).unwrap(), "ada", "Ann").unwrap();
    assert_eq!(faces::mark(&ix, &[doll], faces::NOT_FACE).unwrap(), 1);
    ix.conn().execute("INSERT INTO face_not(face, person) VALUES(?1, 99)", [ann_face.id]).unwrap();
    let todo = faces::recheck_todo(&ix, "auraface", 10).unwrap();
    assert_eq!(todo.len(), 2);
    assert!(faces::todo(&ix, "auraface", 10).unwrap().is_empty(), "the re-check is not new work");
    // The new finder finds Ann (moved a little), the doll, and the friend right next to Ann
    // (overlap 0.33: a different face).
    let again = [at(0.11, 0.1, near(0, 0, 0.1)), at(0.6, 0.61, near(2, 0, 0.1)), at(0.2, 0.1, near(1, 0, 0.1))];
    assert_eq!(faces::add_new(&ix, "aa", "auraface", &again).unwrap(), 1);
    assert_eq!(faces::add_new(&ix, "bb", "auraface", &[at(0.1, 0.1, near(0, 1, 0.1)), at(0.2, 0.1, near(1, 1, 0.1))]).unwrap(), 1);
    assert_eq!(faces::recheck_progress(&ix, "auraface"), (2, 2));
    assert!(faces::recheck_todo(&ix, "auraface", 10).unwrap().is_empty());
    // Nothing that was there changed: Ann's face, its name, the doll's mark, "not this person".
    let f = faces::face(&ix, ann_face.id).unwrap().unwrap();
    assert_eq!((f.person, f.bx), (Some(ann), ann_face.bx));
    assert_eq!(faces::people(&ix, "ada").unwrap()[&ann], "Ann");
    assert_eq!(faces::face(&ix, doll).unwrap().unwrap().state, faces::NOT_FACE);
    let nots: i64 = ix.conn().query_row("SELECT COUNT(*) FROM face_not WHERE face = ?1", [ann_face.id], |r| r.get(0)).unwrap();
    assert_eq!(nots, 1);
    let all = faces::faces(&ix, "auraface").unwrap();
    assert_eq!(all.len(), 4, "Ann and her friend in both (the doll is out of the list)");
    let friend = all.iter().find(|f| f.thumb == "aa" && f.id != ann_face.id).unwrap();
    assert_eq!(friend.person, None, "a new face is unnamed until grouped");
    // A second run adds nothing, even when asked directly.
    assert_eq!(faces::add_new(&ix, "aa", "auraface", &again).unwrap(), 0);
    drop(ix);
    // The friend goes through normal grouping: one new group, not Ann.
    faces::regroup(&lock, "auraface").unwrap();
    let ix = lock.lock().unwrap();
    let friends: Vec<_> = faces::faces(&ix, "auraface").unwrap().into_iter().filter(|f| f.bx[0] > 0.15).collect();
    assert_eq!(friends.len(), 2);
    assert!(friends.iter().all(|f| f.person.is_none() && f.grp.is_some() && f.grp == friends[0].grp), "{friends:?}");
}

#[test]
fn new_pictures_are_not_rechecked() {
    let lock = index();
    let ix = lock.lock().unwrap();
    faces::keep(&ix, "cc", "auraface", &[found(near(0, 0, 0.1))]).unwrap();
    assert!(faces::recheck_todo(&ix, "auraface", 10).unwrap().is_empty());
    assert_eq!(faces::recheck_progress(&ix, "auraface"), (1, 1));
}

// ---- Card 27: names after pictures are moved on disk with a file manager ----

fn faces_of(svc: &super::Photos, key: &str) -> Vec<faces::Face> {
    let model = svc.face_model().to_string();
    svc.with_db(|ix| faces::faces(ix, &model)).unwrap().into_iter().filter(|f| f.thumb == key).collect()
}

fn write_edit(svc_store: &crate::store::Store, path: &str) {
    let e: super::model::Edits = serde_json::from_str(r#"{"exposure": 0.5}"#).unwrap();
    let g = super::sidecar::Geo { width: 800, height: 600, orientation: 1 };
    let super::sidecar::Merged::Write(b) = super::sidecar::merge(None, Some(&e), &g).unwrap() else { panic!("no write") };
    std::fs::write(svc_store.full(&format!("{path}.xmp")), b).unwrap();
}

/// Names a picture's face (keyed as the face worker keys it) and returns the person's id.
fn name_face(svc: &super::Photos, key: &str, who: &str) -> i64 {
    let model = svc.face_model().to_string();
    svc.with_db(|ix| faces::keep(ix, key, &model, &[found(near(0, 0, 0.1)), found(near(0, 1, 0.1))])).unwrap();
    faces::regroup(svc.db_lock(), &model).unwrap();
    let f = faces_of(svc, key).remove(0);
    svc.with_db(|ix| faces::name(ix, Who::of(&f).unwrap_or(Who::Group(f.id)), "ann", who)).unwrap()
}

/// (a) A plain move keeps the name; (b) an edited picture moved WITHOUT its sidecar loses it (the
/// picture's key changes with its edits); (c) moved WITH its sidecar keeps it.
#[test]
fn names_survive_moves_on_disk() {
    let (store, svc) = super::tests::with_pictures();
    svc.enable("ann/Trip", "ann").unwrap();
    std::fs::create_dir_all(store.full("ann/Trip/Moved")).unwrap();
    super::tests::rescan(&svc);
    super::tests::settle(&svc);
    let key = |p: &str| svc.row(p).and_then(|r| r.thumb_key().map(str::to_string));
    // (a) unedited, moved.
    let beach = key("ann/Trip/beach.jpg").unwrap();
    let p = name_face(&svc, &beach, "Beach");
    std::fs::rename(store.full("ann/Trip/beach.jpg"), store.full("ann/Trip/Moved/beach.jpg")).unwrap();
    // (b) and (c): edited in Photos (a sidecar), then read again.
    for n in ["sunset.JPG", "map.png"] {
        write_edit(&store, &format!("ann/Trip/{n}"));
    }
    super::tests::rescan(&svc);
    super::tests::settle(&svc);
    assert_eq!(key("ann/Trip/Moved/beach.jpg"), Some(beach.clone()), "(a) same key after the move");
    assert!(faces_of(&svc, &beach).iter().any(|f| f.person == Some(p)), "(a) the name is still there");
    let (sunset, map) = (key("ann/Trip/sunset.JPG").unwrap(), key("ann/Trip/map.png").unwrap());
    let model0 = svc.face_model().to_string();
    svc.with_db(|ix| faces::add_new(ix, &sunset, &model0, &[found(near(0, 0, 0.1)), found(near(0, 1, 0.1))])).unwrap();
    faces::regroup(svc.db_lock(), &model0).unwrap();
    let f0 = faces_of(&svc, &sunset).remove(0);
    let ps = svc.with_db(|ix| faces::name(ix, Who::of(&f0).unwrap_or(Who::Group(f0.id)), "ann", "Sunset")).unwrap();
    let pm = name_face(&svc, &map, "Map");
    std::fs::rename(store.full("ann/Trip/sunset.JPG"), store.full("ann/Trip/Moved/sunset.JPG")).unwrap(); // (b) no sidecar
    std::fs::rename(store.full("ann/Trip/map.png"), store.full("ann/Trip/Moved/map.png")).unwrap(); // (c) with it
    std::fs::rename(store.full("ann/Trip/map.png.xmp"), store.full("ann/Trip/Moved/map.png.xmp")).unwrap();
    for _ in 0..3 {
        super::tests::rescan(&svc);
        super::tests::settle(&svc);
    }
    let (sunset2, map2) = (key("ann/Trip/Moved/sunset.JPG").unwrap(), key("ann/Trip/Moved/map.png").unwrap());
    eprintln!("REPRO (b) key {sunset} -> {sunset2}; faces under old key {}, new {}", faces_of(&svc, &sunset).len(), faces_of(&svc, &sunset2).len());
    eprintln!("REPRO (c) key {map} -> {map2}; faces under old key {}, new {}", faces_of(&svc, &map).len(), faces_of(&svc, &map2).len());
    assert!(faces_of(&svc, &map2).iter().any(|f| f.person == Some(pm)), "(c) moved with its sidecar: the name stays");
    // (b) The face worker finds the faces again under the new key (as it does for any new key).
    let model = svc.face_model().to_string();
    svc.with_db(|ix| faces::keep(ix, &sunset2, &model, &[found(near(0, 0, 0.1)), found(near(0, 1, 0.1))])).unwrap();
    assert!(faces_of(&svc, &sunset).is_empty(), "the old key's faces moved over, none left behind");
    assert!(faces_of(&svc, &sunset2).iter().any(|f| f.person == Some(ps)), "(b) moved without its sidecar: the name stays");
}

/// Two named people and one "ignored" face in one picture: after its key changes, each new face
/// gets exactly one of them (a person is never given to two faces), marks carry over too.
#[test]
fn a_changed_key_gives_each_orphan_to_one_new_face() {
    let (store, svc) = super::tests::with_pictures();
    svc.enable("ann/Trip", "ann").unwrap();
    super::tests::rescan(&svc);
    super::tests::settle(&svc);
    let key = |p: &str| svc.row(p).and_then(|r| r.thumb_key().map(str::to_string)).unwrap();
    write_edit(&store, "ann/Trip/sunset.JPG");
    super::tests::rescan(&svc);
    super::tests::settle(&svc);
    let old = key("ann/Trip/sunset.JPG");
    let model = svc.face_model().to_string();
    let set = vec![
        // Five different people: one person is never twice in a picture (card 182 step 7b).
        found_at(near(0, 0, 0.1), 0.05),
        found_at(near(5, 0, 0.1), 0.2),
        found_at(near(1, 0, 0.1), 0.4),
        found_at(near(6, 0, 0.1), 0.55),
        found_at(near(2, 0, 0.1), 0.75),
    ];
    svc.with_db(|ix| faces::keep(ix, &old, &model, &set)).unwrap();
    faces::regroup(svc.db_lock(), &model).unwrap();
    let fs = faces_of(&svc, &old);
    let who = |i: usize| Who::of(&fs[i]).unwrap_or(Who::Group(fs[i].id));
    let (pa, pb) = svc
        .with_db(|ix| Ok::<_, rusqlite::Error>((faces::name(ix, who(0), "ann", "A").unwrap(), faces::name(ix, who(2), "ann", "B").unwrap())))
        .unwrap();
    assert_ne!(pa, pb);
    // The other two people are named too, so every old face is someone's (or marked).
    svc.with_db(|ix| Ok::<_, rusqlite::Error>((faces::name(ix, who(1), "ann", "C").unwrap(), faces::name(ix, who(3), "ann", "D").unwrap()))).unwrap();
    svc.with_db(|ix| faces::mark(ix, &[fs[4].id], faces::IGNORED)).unwrap();
    std::fs::remove_file(store.full("ann/Trip/sunset.JPG.xmp")).unwrap();
    super::tests::rescan(&svc);
    super::tests::settle(&svc);
    let new = key("ann/Trip/sunset.JPG");
    assert_ne!(new, old);
    let mut again = set.clone();
    again.reverse(); // found in another order
    svc.with_db(|ix| faces::keep(ix, &new, &model, &again)).unwrap();
    let all = svc.with_db(|ix| faces::faces(ix, &model)).unwrap();
    let count = |p: i64| all.iter().filter(|f| f.thumb == new && f.person == Some(p)).count();
    assert_eq!((count(pa), count(pb)), (1, 1), "each orphan went to exactly one new face");
    let marked = svc.with_db(|ix| faces::marked(ix, &model)).unwrap();
    assert_eq!(marked.iter().filter(|f| f.thumb == new && f.state == faces::IGNORED).count(), 1, "the mark carried over");
    assert!(all.iter().all(|f| f.thumb != old), "none left behind");
}

#[test]
fn v7_migration_fills_hash_also_for_a_stale_pre_edit_key() {
    // A face found before the picture was edited sits under the picture's old key (= its content hash);
    // the photo's `thumb` is the edit-based key now. Both rows must get the content hash.
    let c = rusqlite::Connection::open_in_memory().unwrap();
    c.execute_batch(
        "CREATE TABLE photos(hash TEXT, thumb TEXT);
         CREATE TABLE faces(id INTEGER PRIMARY KEY, thumb TEXT);
         INSERT INTO photos VALUES('h1', NULL), ('h2', 't2-edited');
         INSERT INTO faces(thumb) VALUES('h1'), ('t2-edited'), ('h2');",
    )
    .unwrap();
    c.execute_batch(faces::SCHEMA_V7).unwrap();
    let nulls: i64 = c.query_row("SELECT COUNT(*) FROM faces WHERE hash IS NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(nulls, 0);
    let h: String = c.query_row("SELECT hash FROM faces WHERE thumb = 'h2'", [], |r| r.get(0)).unwrap();
    assert_eq!(h, "h2");
}

// Card 330: more groupable faces than one grouping pass takes (faces::MAX_GROUP).

/// A unit vector of `dim` values: mostly on axis `axis` (0 or 1), nudged by `k`.
fn on_axis(axis: usize, k: usize, dim: usize) -> Vec<f32> {
    let mut v = vec![0f32; dim];
    v[axis] = 1.0;
    v[2 + k % (dim - 2)] = 0.05;
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.iter().map(|x| x / n).collect()
}

/// Deterministic "random" unit vectors that never touch axes 0 and 1 (so they are nothing like
/// [`on_axis`] faces), `dim` values each.
fn noise(seed: &mut u64, dim: usize) -> Vec<f32> {
    let mut v = vec![0f32; dim];
    for x in v.iter_mut().skip(2) {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *x = (*seed % 2001) as f32 / 1000.0 - 1.0;
    }
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.iter().map(|x| x / n).collect()
}

/// Adds `count` unrelated faces, ten per picture, newer than every face already there.
fn add_strangers(lock: &std::sync::Mutex<Index>, count: usize, dim: usize) {
    let ix = lock.lock().unwrap();
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    ix.conn().execute_batch("BEGIN").unwrap();
    for (p, chunk) in (0..count).collect::<Vec<_>>().chunks(10).enumerate() {
        let list: Vec<Found> = chunk.iter().map(|_| found(noise(&mut seed, dim))).collect();
        faces::keep(&ix, &format!("stranger-{p}"), "auraface", &list).unwrap();
    }
    ix.conn().execute_batch("COMMIT").unwrap();
}

fn face_of(lock: &std::sync::Mutex<Index>, thumb: &str) -> faces::Face {
    let ix = lock.lock().unwrap();
    faces::faces(&ix, "auraface").unwrap().into_iter().find(|f| f.thumb == thumb).unwrap()
}

#[test]
fn faces_window_old_faces_get_grouped() {
    let lock = index();
    {
        let ix = lock.lock().unwrap();
        faces::keep(&ix, "old-a", "auraface", &[found(on_axis(0, 0, 64))]).unwrap();
        faces::keep(&ix, "old-b", "auraface", &[found(on_axis(0, 1, 64))]).unwrap();
    }
    add_strangers(&lock, faces::MAX_GROUP + 1, 64);
    // 3,003 groupable faces: one pass takes 3,000, so the two oldest wait; within two passes
    // every face has had its turn and the two alike old faces are a group.
    for _ in 0..(faces::MAX_GROUP + 3).div_ceil(faces::MAX_GROUP) {
        faces::regroup(&lock, "auraface").unwrap();
    }
    let (a, b) = (face_of(&lock, "old-a"), face_of(&lock, "old-b"));
    assert!(a.grp.is_some() && a.grp == b.grp, "old faces past the window never grouped: {a:?} {b:?}");
}

#[test]
fn faces_window_keeps_groups_outside_the_window() {
    let lock = index();
    {
        let ix = lock.lock().unwrap();
        faces::keep(&ix, "old-a", "auraface", &[found(on_axis(0, 0, 64))]).unwrap();
        faces::keep(&ix, "old-b", "auraface", &[found(on_axis(0, 1, 64))]).unwrap();
    }
    faces::regroup(&lock, "auraface").unwrap();
    let g = face_of(&lock, "old-a").grp;
    assert!(g.is_some() && g == face_of(&lock, "old-b").grp, "a group to start with");
    add_strangers(&lock, faces::MAX_GROUP, 64);
    // This pass takes the newest 3,000 faces only: the old group is outside it and stays.
    faces::regroup(&lock, "auraface").unwrap();
    let (a, b) = (face_of(&lock, "old-a"), face_of(&lock, "old-b"));
    assert_eq!((a.grp, b.grp), (g, g), "a group outside the window was dissolved");
    // And when its turn comes, it is still the same group.
    faces::regroup(&lock, "auraface").unwrap();
    let (a, b) = (face_of(&lock, "old-a"), face_of(&lock, "old-b"));
    assert_eq!((a.grp, b.grp), (g, g));
}

#[test]
fn faces_window_named_people_untouched() {
    let lock = index();
    {
        let ix = lock.lock().unwrap();
        for k in 0..3 {
            faces::keep(&ix, &format!("ann-{k}"), "auraface", &[found(on_axis(0, k, 64))]).unwrap();
        }
        faces::keep(&ix, "not-ann", "auraface", &[found(on_axis(0, 7, 64))]).unwrap();
    }
    faces::regroup(&lock, "auraface").unwrap();
    let (p, not_ann) = {
        let ix = lock.lock().unwrap();
        let g = faces::faces(&ix, "auraface").unwrap().into_iter().find(|f| f.thumb == "ann-0").unwrap().grp.unwrap();
        let p = faces::name(&ix, Who::Group(g), "ada", "Ann").unwrap();
        let x = faces::faces(&ix, "auraface").unwrap().into_iter().find(|f| f.thumb == "not-ann").unwrap();
        if x.person == Some(p) {
            assert!(faces::remove(&ix, Who::Person(p), x.id).unwrap());
        } else {
            assert!(faces::answer(&ix, x.id, p, false).unwrap());
        }
        (p, x.id)
    };
    let rows = |lock: &std::sync::Mutex<Index>| -> Vec<(i64, Option<i64>, i64)> {
        let ix = lock.lock().unwrap();
        let mut st = ix.conn().prepare("SELECT id, person, auto FROM faces WHERE person IS NOT NULL ORDER BY id").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect()
    };
    let nots = |lock: &std::sync::Mutex<Index>| -> Vec<(i64, i64)> {
        let ix = lock.lock().unwrap();
        let mut st = ix.conn().prepare("SELECT face, person FROM face_not ORDER BY face, person").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect()
    };
    let (before, nots_before) = (rows(&lock), nots(&lock));
    assert_eq!(before.iter().filter(|r| r.1 == Some(p) && r.2 == 0).count(), 3, "{before:?}");
    assert!(nots_before.contains(&(not_ann, p)), "{nots_before:?}");
    add_strangers(&lock, faces::MAX_GROUP + 1, 64);
    for _ in 0..3 {
        faces::regroup(&lock, "auraface").unwrap();
        assert_eq!(rows(&lock), before, "named faces changed");
        assert_eq!(nots(&lock), nots_before, "not-this-person marks changed");
    }
    let ix = lock.lock().unwrap();
    assert_eq!(faces::people(&ix, "ada").unwrap()[&p], "Ann");
}

#[test]
fn faces_window_pass_time_4700() {
    // Prod-shaped (card 330, 12 Dec: 4,647 groupable loose faces): 470 people of ten faces,
    // 512 values each, one face per picture. Each pass stays bounded by MAX_GROUP faces.
    let lock = index();
    let dim = 512;
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    {
        let ix = lock.lock().unwrap();
        ix.conn().execute_batch("BEGIN").unwrap();
        for person in 0..470 {
            let centre = noise(&mut seed, dim);
            for k in 0..10 {
                let jitter = noise(&mut seed, dim);
                let e: Vec<f32> = centre.iter().zip(&jitter).map(|(c, j)| c + 0.5 * j).collect();
                faces::keep(&ix, &format!("p{person}-{k}"), "auraface", &[found(e)]).unwrap();
            }
        }
        ix.conn().execute_batch("COMMIT").unwrap();
    }
    let mut times = Vec::new();
    for _ in 0..2 {
        let t = std::time::Instant::now();
        faces::regroup(&lock, "auraface").unwrap();
        times.push(t.elapsed());
    }
    eprintln!("PASS-TIME 4700 faces: {times:?}");
    let ix = lock.lock().unwrap();
    let all = faces::faces(&ix, "auraface").unwrap();
    assert_eq!(all.len(), 4700);
    assert!(all.iter().filter(|f| f.grp.is_some()).count() > 4000, "most faces grouped");
    assert!(times.iter().all(|t| t.as_secs() < 120), "a pass took too long: {times:?}");
}

/// Every face of every picture: (id, person, auto, group).
fn all_rows(lock: &std::sync::Mutex<Index>) -> Vec<(i64, Option<i64>, i64, Option<i64>)> {
    let ix = lock.lock().unwrap();
    let mut st = ix.conn().prepare("SELECT id, person, auto, grp FROM faces ORDER BY id").unwrap();
    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap().map(Result::unwrap).collect()
}

/// A unit vector `cos` alike to axis 0, the rest random (never touching axis 1).
fn toward_axis0(cos: f32, seed: &mut u64, dim: usize) -> Vec<f32> {
    let r = noise(seed, dim);
    let sin = (1.0 - cos * cos).sqrt();
    let mut v: Vec<f32> = r.iter().map(|x| x * sin).collect();
    v[0] = cos;
    v
}

#[test]
fn faces_stable_grouping_across_passes() {
    // Card 330 round 2 (review on a copy of the real index): with more groupable faces than one
    // pass takes, groups reshuffled every pass and automatic matches flipped. Here: one named
    // person, 40 faces near the auto line for her, and 4,700 faces of 470 loosely alike people
    // (close to the group cut, so the company a face is clustered in decides its group).
    let lock = index();
    let dim = 512;
    {
        let ix = lock.lock().unwrap();
        for k in 0..3 {
            faces::keep(&ix, &format!("ann-{k}"), "auraface", &[found(on_axis(0, k, dim))]).unwrap();
        }
    }
    faces::regroup(&lock, "auraface").unwrap();
    let p = {
        let ix = lock.lock().unwrap();
        let g = faces::faces(&ix, "auraface").unwrap().into_iter().find(|f| f.thumb == "ann-0").unwrap().grp.unwrap();
        faces::name(&ix, Who::Group(g), "ada", "Ann").unwrap()
    };
    let mut seed = 0x51f1_5eed_0330_0002u64;
    {
        let ix = lock.lock().unwrap();
        ix.conn().execute_batch("BEGIN").unwrap();
        for k in 0..40 {
            let e = toward_axis0(0.50 + 0.1 * k as f32 / 40.0, &mut seed, dim);
            faces::keep(&ix, &format!("near-ann-{k}"), "auraface", &[found(e)]).unwrap();
        }
        for person in 0..470 {
            let centre = noise(&mut seed, dim);
            for k in 0..10 {
                let jitter = noise(&mut seed, dim);
                let e: Vec<f32> = centre.iter().zip(&jitter).map(|(c, j)| c + 1.6 * j).collect();
                faces::keep(&ix, &format!("q{person}-{k}"), "auraface", &[found(e)]).unwrap();
            }
        }
        ix.conn().execute_batch("COMMIT").unwrap();
    }
    let named = |rows: &[(i64, Option<i64>, i64, Option<i64>)]| -> Vec<(i64, Option<i64>)> {
        rows.iter().filter(|r| r.2 == 0 && r.1.is_some()).map(|r| (r.0, r.1)).collect()
    };
    let mut before = all_rows(&lock);
    let named0 = named(&before);
    assert_eq!(named0.iter().filter(|r| r.1 == Some(p)).count(), 3);
    let mut auto_seen: HashMap<i64, Vec<Option<i64>>> = HashMap::new();
    let mut settled = None;
    for pass in 1..=8 {
        faces::regroup(&lock, "auraface").unwrap();
        let after = all_rows(&lock);
        assert_eq!(named(&after), named0, "named faces changed in pass {pass}");
        // A face in a group stays in it (it may only leave for a person).
        let moved: Vec<i64> = before.iter().zip(&after).filter(|(b, a)| b.3.is_some() && a.1.is_none() && a.3 != b.3).map(|(b, _)| b.0).collect();
        assert!(moved.is_empty(), "pass {pass}: {} faces left or changed their group", moved.len());
        for (b, a) in before.iter().zip(&after) {
            let auto = |r: &(i64, Option<i64>, i64, Option<i64>)| if r.2 == 1 { r.1 } else { None };
            if auto(a) != auto(b) {
                auto_seen.entry(a.0).or_default().push(auto(a));
            }
        }
        if after == before && pass > 1 {
            settled = Some(pass);
            break;
        }
        before = after;
    }
    // An automatic match changes at most once (found, or let go), never back and forth.
    let flips = auto_seen.values().filter(|v| v.len() > 1).count();
    assert_eq!(flips, 0, "automatic matches flipped: {auto_seen:?}");
    assert!(settled.is_some(), "two passes in a row never gave the same grouping");
    // And once settled, two more passes change nothing.
    faces::regroup(&lock, "auraface").unwrap();
    faces::regroup(&lock, "auraface").unwrap();
    assert!(all_rows(&lock) == before, "a settled grouping changed");
    let grouped = all_rows(&lock).iter().filter(|r| r.1.is_none() && r.3.is_some()).count();
    eprintln!("STABLE settled at pass {settled:?}, {grouped} faces grouped");
}

#[test]
fn faces_auto_match_keeps_its_person_unless_clearly_worse() {
    // Card 330 round 2: a face matched automatically stays with its person while within
    // KEEP_MARGIN under the auto line, and moves only to a person clearly more alike.
    let t = thresholds("auraface");
    let unit = |cos: f32, axis: usize| -> Vec<f32> {
        let mut v = vec![0f32; 8];
        v[axis] = cos;
        v[7] = (1.0 - cos * cos).sqrt();
        v
    };
    let mut e1 = vec![0f32; 8];
    e1[0] = 1.0;
    let mut e2 = vec![0f32; 8];
    e2[1] = 1.0;
    let people = HashMap::from([(1, vec![e1]), (2, vec![e2])]);
    let snap = |emb: Vec<f32>, auto: Option<i64>| Snapshot {
        loose: vec![(10, emb, true)],
        people: people.clone(),
        auto: auto.map(|p| HashMap::from([(10, p)])).unwrap_or_default(),
        ..Snapshot::default()
    };
    let join = |s: &Snapshot| plan(s, t)[0].1;
    let just_under = unit(t.auto - faces::KEEP_MARGIN / 2.0, 0);
    assert_eq!(join(&snap(just_under.clone(), Some(1))), Some(1), "kept just under the line");
    assert_eq!(join(&snap(just_under, None)), None, "a new face needs the line itself");
    assert_eq!(join(&snap(unit(t.auto - 2.0 * faces::KEEP_MARGIN, 0), Some(1))), None, "let go well under the line");
    // Alike to both: person 2 only a little more alike than person 1 → stays with 1.
    let mut both = [0f32; 8];
    both[0] = 0.70;
    both[1] = 0.71;
    let n = both.iter().map(|x| x * x).sum::<f32>().sqrt();
    let both: Vec<f32> = both.iter().map(|x| x / n).collect();
    assert_eq!(join(&snap(both, Some(1))), Some(1), "no flip for a small difference");
}

#[test]
fn faces_turn_key_is_per_model_and_ends() {
    // Card 330 round 2: the turn under way is kept per model and ends at the oldest face, so a
    // key of another model, or a finished round, never makes the worker loop.
    let lock = index();
    add_strangers(&lock, faces::MAX_GROUP + 5, 64);
    faces::regroup(&lock, "auraface").unwrap();
    {
        let ix = lock.lock().unwrap();
        assert!(faces::regroup_more(&ix, "auraface"), "a turn is under way");
        assert!(!faces::regroup_more(&ix, "sface"), "another model's turn is not this one's");
    }
    faces::regroup(&lock, "auraface").unwrap();
    assert!(!faces::regroup_more(&lock.lock().unwrap(), "auraface"), "the round ended at the oldest face");
}

/// Measures grouping passes on a COPY of a real index (counts only, never names): set
/// `S330_DB` to the copy's path and run with `--ignored --nocapture`. Card 330 round 2.
#[test]
#[ignore]
fn faces_real_run_counts() {
    let Ok(path) = std::env::var("S330_DB") else { return };
    let lock = std::sync::Mutex::new(Index::open(std::path::Path::new(&path)).unwrap());
    type Row = (i64, Option<i64>, i64, Option<i64>);
    let models: Vec<String> = {
        let ix = lock.lock().unwrap();
        let mut st = ix.conn().prepare("SELECT model FROM faces GROUP BY model ORDER BY count(*) DESC").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    };
    eprintln!("RR MODELS {}", models.len());
    let rows = |lock: &std::sync::Mutex<Index>| -> HashMap<i64, Row> {
        let ix = lock.lock().unwrap();
        let mut st = ix.conn().prepare("SELECT id, person, auto, grp FROM faces").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .map(|r| {
                let r: Row = r.unwrap();
                (r.0, r)
            })
            .collect()
    };
    type Fixed = (Vec<(i64, i64)>, Vec<(i64, i64)>, i64);
    let fixed = |lock: &std::sync::Mutex<Index>| -> Fixed {
        let ix = lock.lock().unwrap();
        let c = ix.conn();
        let mut st = c.prepare("SELECT id, person FROM faces WHERE person IS NOT NULL AND auto = 0 ORDER BY id").unwrap();
        let named = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect();
        let mut st = c.prepare("SELECT face, person FROM face_not ORDER BY face, person").unwrap();
        let nots = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect();
        let people: i64 = c.query_row("SELECT count(*) FROM people", [], |r| r.get(0)).unwrap_or(-1);
        (named, nots, people)
    };
    let summary = |r: &HashMap<i64, Row>| -> (usize, usize, usize, usize) {
        let unnamed: Vec<&Row> = r.values().filter(|x| x.1.is_none() && x.3.is_some()).collect();
        let mut sizes: HashMap<i64, usize> = HashMap::new();
        unnamed.iter().for_each(|x| *sizes.entry(x.3.unwrap()).or_default() += 1);
        let autos = r.values().filter(|x| x.1.is_some() && x.2 == 1).count();
        (unnamed.len(), sizes.len(), sizes.values().filter(|&&n| n == 1).count(), autos)
    };
    let fixed0 = fixed(&lock);
    let mut before = rows(&lock);
    let s = summary(&before);
    eprintln!("RR BEFORE grouped={} groups={} one_face_groups={} auto={}", s.0, s.1, s.2, s.3);
    let mut changes: HashMap<i64, usize> = HashMap::new();
    for pass in 1..=6 {
        let t = std::time::Instant::now();
        for m in &models {
            faces::regroup(&lock, m).unwrap();
        }
        let ms = t.elapsed().as_millis();
        let after = rows(&lock);
        let (mut moved, mut ungrouped, mut newly, mut auto_flips) = (0, 0, 0, 0);
        for (id, a) in &after {
            let b = &before[id];
            match (b.3, a.3) {
                (Some(x), Some(y)) if x != y => moved += 1,
                (Some(_), None) if a.1.is_none() => ungrouped += 1,
                (None, Some(_)) => newly += 1,
                _ => {}
            }
            let auto_of = |x: &Row| if x.2 == 1 { x.1 } else { None };
            if auto_of(a) != auto_of(b) {
                auto_flips += 1;
                *changes.entry(*id).or_default() += 1;
            }
        }
        let s = summary(&after);
        let people_changed = {
            let per = |r: &HashMap<i64, Row>| -> HashMap<i64, usize> {
                let mut m = HashMap::new();
                r.values().filter_map(|x| x.1).for_each(|p| *m.entry(p).or_default() += 1);
                m
            };
            let (pb, pa) = (per(&before), per(&after));
            pb.keys().chain(pa.keys()).collect::<HashSet<_>>().into_iter().filter(|p| pb.get(p) != pa.get(p)).count()
        };
        eprintln!(
            "RR PASS {pass} ms={ms} grouped={} groups={} one_face_groups={} auto={} moved={moved} lost_group={ungrouped} newly_grouped={newly} auto_flips={auto_flips} people_count_changed={people_changed}",
            s.0, s.1, s.2, s.3
        );
        assert!(fixed(&lock) == fixed0, "named faces, not-marks or people changed");
        before = after;
    }
    eprintln!(
        "RR AUTO faces changed once={} twice_or_more={}",
        changes.values().filter(|&&n| n == 1).count(),
        changes.values().filter(|&&n| n >= 2).count()
    );
    eprintln!("RR FIXED-DATA unchanged named={} nots={} people={}", fixed0.0.len(), fixed0.1.len(), fixed0.2);
}
