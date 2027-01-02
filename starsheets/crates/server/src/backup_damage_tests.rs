//! A piece of a backup that can't be read while its file is still in the backup folder: a changed
//! byte or a file cut short, not a file somebody deleted.
use super::*;

/// What a restore of james's folder in backup `id` gives, in one line.
fn holds(fx: &Fx, id: &str, dest: &str) -> String {
    let dest = fx.base.join(dest);
    let got = std::panic::catch_unwind(|| restore_skipping(&fx.base, id, "james", &dest, &|_| None));
    let files: Vec<String> = walk(&dest)
        .iter()
        .map(|p| {
            let name = p.strip_prefix(&dest).unwrap().to_string_lossy().into_owned();
            let want = std::fs::read(fx.base.join("was").join(&name)).unwrap_or_default();
            if std::fs::read(p).unwrap() == want { name } else { format!("{name} (WRONG CONTENTS)") }
        })
        .collect();
    match got {
        Ok(Ok((_, skipped, _))) => format!("has {files:?}, says missing {skipped:?}"),
        Ok(Err(e)) => format!("REFUSED: {e}"),
        Err(_) => "PANICKED".into(),
    }
}

/// Damages the piece with `name`'s list or contents where it lies: one byte of it changed, or the
/// file it is in cut off in the middle of it.
fn damage(fx: &Fx, id: &str, name: &str, cut: bool) -> PathBuf {
    let key = load(&fx.base)["key"].as_str().unwrap().to_string();
    let repo = open(fx.to.to_str().unwrap(), &key).unwrap().to_indexed().unwrap();
    let node = repo.node_from_snapshot_path(&format!("{id}:{AS_PATH}/{name}"), |_| true).unwrap();
    let at = node.subtree.map_or_else(|| repo.get_index_entry(&node.content.as_ref().unwrap()[0]), |t| repo.get_index_entry(&t)).unwrap().location;
    let pack = pack_of(fx, id, name);
    let mut all = std::fs::read(&pack).unwrap();
    let middle = (at.offset + at.length / 2) as usize;
    if cut { all.truncate(middle) } else { all[middle] ^= 1 }
    std::fs::write(&pack, all).unwrap();
    pack
}

/// The marks as a day later would find them.
fn a_day_passes(fx: &Fx) {
    let day = jiff::Span::new().hours(24);
    update(&fx.base, |s| {
        for m in s.get_mut("damaged").and_then(Value::as_object_mut).into_iter().flat_map(|d| d.values_mut()) {
            let since = m["since"].as_str().and_then(|t| t.parse::<jiff::Timestamp>().ok());
            if let Some(t) = since {
                m["since"] = json!((t - day).to_string());
            }
            if let Some(d) = m["again"].as_str().and_then(|d| d.parse::<jiff::civil::Date>().ok()) {
                m["again"] = json!(d.yesterday().unwrap().to_string());
            }
        }
    })
    .unwrap();
}

/// Nine nights after a piece went bad where it lies: no backup was written over, the newest one is
/// whole when its files are still there, and what an older one still has comes back from it.
#[test]
fn a_damaged_piece_that_is_still_there_costs_no_backup() {
    let (mut told, mut wrong) = (String::new(), Vec::new());
    for (name, still) in [("james/keep", true), ("james/old", false), ("james/f1.bin", true)] {
        for cut in [false, true] {
            let fx = three("c718-in-place");
            let key = load(&fx.base)["key"].as_str().unwrap().to_string();
            for dir in ["keep", "old"] {
                std::fs::create_dir_all(fx.root.join("james").join(dir)).unwrap();
                std::fs::write(fx.root.join(format!("james/{dir}/{dir}1.txt")), format!("first of {dir}")).unwrap();
                std::fs::write(fx.root.join(format!("james/{dir}/{dir}2.txt")), format!("second of {dir}")).unwrap();
            }
            dated(&fx.to, &key, &fx.root, -240);
            // So that the lists above those folders are in another file the second time.
            std::fs::write(fx.root.join("james/note.txt"), b"a note").unwrap();
            dated(&fx.to, &key, &fx.root, -216);
            let all = times(&fx);
            update(&fx.base, |s| {
                s.insert("made".into(), json!(all));
            })
            .unwrap();
            std::fs::create_dir_all(fx.base.join("was")).unwrap();
            for p in walk(&fx.root.join("james")) {
                let to = fx.base.join("was").join(p.strip_prefix(fx.root.join("james")).unwrap());
                std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                std::fs::copy(p, to).unwrap();
            }
            let (oldest, second) = (all.last().unwrap().clone(), all[all.len() - 2].clone());
            let (first, next) = (id_at(&fx, &oldest), id_at(&fx, &second));
            let case = format!("{name}, {}", if cut { "file cut short" } else { "one byte changed" });
            told += &format!("\n== {case}\n  before: second oldest {}\n", holds(&fx, &next, "r-before"));
            if !still {
                std::fs::remove_dir_all(fx.root.join(name)).unwrap();
            }
            let repo_id = open(fx.to.to_str().unwrap(), &key).unwrap().config().id.to_hex().to_string();
            let pack = damage(&fx, &next, name, cut);
            for night in 1..=9 {
                drop_cache(&repo_id);
                let said = run_one(&fx.base, &fx.root);
                drop_cache(&repo_id);
                let over = [(&oldest, &first), (&second, &next)].map(|(t, id)| id_at(&fx, t) != *id);
                if [1, 2, 8, 9].contains(&night) {
                    told += &format!("  night {night}: {said:?}\n    written over: oldest {}, second {}; file still there: {}\n", over[0], over[1], pack.exists());
                    let marks: Vec<String> = list(&fx.base).unwrap().iter().map(|b| b["damaged"].to_string()).collect();
                    told += &format!("    marks, newest first: {marks:?}\n");
                    for (what, id) in [("newest", ids(&fx)[0].clone()), ("second", id_at(&fx, &second)), ("oldest", id_at(&fx, &oldest))] {
                        let has = holds(&fx, &id, &format!("r-{night}-{what}"));
                        told += &format!("    {what} {has}\n");
                        if what == "newest" && still && !(has.contains("keep/keep2.txt") && has.contains("f1.bin") && has.ends_with("missing []")) {
                            wrong.push(format!("{case}, night {night}: the newest backup isn't whole"));
                        }
                    }
                }
                if over.contains(&true) && night == 9 {
                    wrong.push(format!("{case}: written over {over:?}"));
                }
                a_day_passes(&fx);
            }
        }
    }
    // On one line: the build log keeps no more of it.
    assert!(wrong.is_empty(), "{}", format!("{wrong:?}{told}").replace('\n', " ~ "));
}
