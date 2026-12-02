//! Card 182, Rec 11: how well People groups faces, measured on labelled picture sets. Run by
//! `testing/people_grouping_eval.py` (needs `--features ml` and the face models):
//! `FACE_EVAL_SETS="nasa=/dir,trial=/dir" STARBASE_ML_MODELS=/models cargo test --features ml
//! faces_eval -- --ignored --nocapture`. A picture's label is its file name without the
//! trailing number (`aldrin2.jpg` → `aldrin`); only the biggest face of a picture gets the label.
//! Prints one `EVAL` line per set and variant.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use super::faces::{self, Found, Plan, Snapshot, Thresholds, Tuning};

/// The size the server looks for faces at (its 1024 px thumbnail).
const THUMB: u32 = 1024;

fn label_of(path: &Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    stem.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_' || c == '-').to_lowercase()
}

/// Every face of every picture in `dir`: (label when it is the picture's main face, face).
fn faces_in(eng: &mut dyn super::Engine, dir: &Path) -> Vec<(Option<String>, Found)> {
    let mut files: Vec<_> = std::fs::read_dir(dir).expect("set dir").filter_map(|e| e.ok().map(|e| e.path())).collect();
    files.sort();
    let mut out = Vec::new();
    for f in files {
        let Ok(img) = image::open(&f) else { continue };
        let img = if img.width().max(img.height()) > THUMB { img.thumbnail(THUMB, THUMB) } else { img };
        let found = super::look_img(eng, &img.to_rgb8()).expect("look");
        let main = found.iter().enumerate().max_by(|a, b| a.1.px.total_cmp(&b.1.px)).map(|(i, _)| i);
        for (i, face) in found.into_iter().enumerate() {
            out.push(((Some(i) == main).then(|| label_of(&f)), face));
        }
    }
    out
}

/// A first scan's snapshot: every face loose, nobody named.
fn snapshot(faces: &[(Option<String>, Found)]) -> Snapshot {
    let mut s = Snapshot::default();
    for (i, (_, f)) in faces.iter().enumerate().rev() {
        let id = i as i64 + 1;
        let ok = faces::good(f.score, f.px);
        if !ok {
            s.weak.insert(id);
        }
        s.loose.push((id, f.emb.clone(), ok));
    }
    s
}

/// The most common label of each entry (group id, or the face id of a one-face entry).
fn entries(p: &Plan) -> BTreeMap<i64, Vec<i64>> {
    let mut e: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for (id, _, _, grp) in p {
        e.entry(grp.unwrap_or(*id)).or_default().push(*id);
    }
    e
}

fn report(set: &str, variant: &str, faces: &[(Option<String>, Found)], p: &Plan, questions: &[(i64, i64, f32)]) {
    let label = |id: i64| faces[(id - 1) as usize].0.clone();
    let e = entries(p);
    let mut major: HashMap<i64, Option<String>> = HashMap::new();
    let (mut wrong, mut singles) = (0, 0);
    let mut per: BTreeMap<String, usize> = BTreeMap::new();
    for (k, ids) in &e {
        if ids.len() == 1 {
            singles += 1;
        }
        let mut count: BTreeMap<String, usize> = BTreeMap::new();
        for l in ids.iter().filter_map(|&id| label(id)) {
            *count.entry(l).or_default() += 1;
        }
        let top = count.iter().max_by_key(|(_, n)| **n).map(|(l, n)| (l.clone(), *n));
        wrong += count.values().sum::<usize>() - top.as_ref().map_or(0, |t| t.1);
        for l in count.keys() {
            *per.entry(l.clone()).or_default() += 1;
        }
        major.insert(*k, top.map(|t| t.0));
    }
    let (mut same, mut bad, mut unknown) = (0, 0, 0);
    for (a, b, _) in questions {
        match (&major[a], &major[b]) {
            (Some(x), Some(y)) if x == y => same += 1,
            (Some(_), Some(_)) => bad += 1,
            _ => unknown += 1,
        }
    }
    let per: Vec<String> = per.iter().map(|(l, n)| format!("{l}:{n}")).collect();
    println!(
        "EVAL set={set} variant={variant} faces={} entries={} one_face={singles} wrong_joins={wrong} q_same={same} q_wrong={bad} q_unknown={unknown} per_person={}",
        faces.len(),
        e.len(),
        per.join(",")
    );
}

#[test]
#[ignore = "needs the face models and labelled picture sets (testing/people_grouping_eval.py)"]
fn faces_eval() {
    let sets = std::env::var("FACE_EVAL_SETS").expect("FACE_EVAL_SETS=name=dir,...");
    let cfg = super::MlConfig::from_env();
    let models = cfg.models.clone().expect("STARBASE_ML_MODELS");
    let mut eng = super::load_engine(&models, &cfg.embedder, cfg.threads).expect("engine");
    let base = faces::thresholds(&cfg.embedder);
    for set in sets.split(',') {
        let (name, dir) = set.split_once('=').expect("name=dir");
        let faces = faces_in(eng.as_mut(), Path::new(dir));
        let s = snapshot(&faces);
        let weak = s.weak.len();
        println!("EVAL set={name} model={} faces={} weak={weak} thresholds={base:?}", cfg.embedder, faces.len());
        let run = |variant: &str, t: Thresholds, tuning: Tuning, ask: Option<bool>| {
            let p = faces::plan_with(&s, t, tuning);
            let q = ask.map_or_else(Vec::new, |singles| faces::entry_questions(&s, &p, t, singles));
            report(name, variant, &faces, &p, &q);
        };
        run("baseline", base, Tuning::default(), None);
        run("a_weak_join", base, Tuning { weak_join: true }, None);
        run("b_group_questions", base, Tuning::default(), Some(false));
        run("b_all_questions", base, Tuning::default(), Some(true));
        run("ab_all_questions", base, Tuning { weak_join: true }, Some(true));
        for cut in [0.65, 0.70, 0.80, 0.85] {
            run(&format!("c_cut_{cut:.2}"), Thresholds { group_cut: cut, ..base }, Tuning::default(), None);
        }
        for sug in [0.35, 0.40, 0.50] {
            run(&format!("c_suggest_{sug:.2}_all_q"), Thresholds { suggest: sug, ..base }, Tuning::default(), Some(true));
        }
        // Raw similarities of the main faces, for reading the numbers above.
        let main: Vec<(usize, &String)> = faces.iter().enumerate().filter_map(|(i, (l, _))| l.as_ref().map(|l| (i, l))).collect();
        let (mut same, mut diff) = (Vec::new(), Vec::new());
        for (x, (i, a)) in main.iter().enumerate() {
            for (j, b) in &main[x + 1..] {
                let sim = faces::similarity(&faces[*i].1.emb, &faces[*j].1.emb);
                if a == b { same.push(sim) } else { diff.push(sim) }
            }
        }
        let stat = |v: &mut Vec<f32>| {
            v.sort_by(f32::total_cmp);
            v.first().map_or("-".into(), |lo| format!("min={lo:.3} median={:.3} max={:.3}", v[v.len() / 2], v[v.len() - 1]))
        };
        println!("EVAL set={name} sims same_person {} | different {}", stat(&mut same), stat(&mut diff));
        let small: Vec<String> = faces.iter().map(|(l, f)| format!("{}:{:.2}/{:.0}", l.as_deref().unwrap_or("?"), f.score, f.px)).collect();
        println!("EVAL set={name} faces score/px {}", small.join(" "));
    }
}
