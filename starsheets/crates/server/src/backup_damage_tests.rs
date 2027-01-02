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
    if cut {
        all.truncate(middle)
    } else {
        all[middle] ^= 1
    }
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

/// Nine nights after a piece went bad where it lies: no backup was written over, every new one has
/// the folder whose list is bad when it is still on the disk, and nobody is told that somebody
/// deleted something. `also`: another pack is really gone, so that the index is made anew, and then
/// a pack cut short is in no index any more. The damaged file pack is the control.
#[test]
fn a_damaged_piece_that_is_still_there_costs_no_backup() {
    let (mut told, mut wrong) = (String::new(), Vec::new());
    let cases = [("james/keep", true, false), ("james/old", false, false), ("james/old", false, true), ("james/f1.bin", true, false)];
    for (name, still, also) in cases {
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
            // The newest one, of last night, has what the disk has, as it always is.
            dated(&fx.to, &key, &fx.root, -12);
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
            let case = format!("{name}, {}{}", if cut { "file cut short" } else { "one byte changed" }, if also { ", another gone" } else { "" });
            told += &format!("\n== {case}\n  before: second oldest {}\n", holds(&fx, &next, "r-before"));
            if !still {
                std::fs::remove_dir_all(fx.root.join(name)).unwrap();
            }
            let repo_id = open(fx.to.to_str().unwrap(), &key).unwrap().config().id.to_hex().to_string();
            let other = pack_of(&fx, &next, "james/f2.bin");
            let pack = damage(&fx, &next, name, cut);
            if also {
                assert_ne!(pack, other);
                std::fs::remove_file(other).unwrap();
            }
            for night in 1..=9 {
                drop_cache(&repo_id);
                let said = run_one(&fx.base, &fx.root);
                drop_cache(&repo_id);
                let over = [(&oldest, &first), (&second, &next)].map(|(t, id)| id_at(&fx, t) != *id);
                if [1, 2, 8, 9].contains(&night) {
                    told += &format!(
                        "  night {night}: {said:?}\n    written over: oldest {}, second {}; file still there: {}\n",
                        over[0],
                        over[1],
                        pack.exists()
                    );
                    let marks: Vec<String> = list(&fx.base).unwrap().iter().map(|b| b["damaged"].to_string()).collect();
                    told += &format!("    marks, newest first: {marks:?}\n");
                    for (what, id) in [("newest", ids(&fx)[0].clone()), ("second", id_at(&fx, &second)), ("oldest", id_at(&fx, &oldest))] {
                        let has = holds(&fx, &id, &format!("r-{night}-{what}"));
                        told += &format!("    {what} {has}\n");
                        if what == "newest"
                            && name != "james/f1.bin"
                            && !(has.contains("keep/keep2.txt") && has.contains("f1.bin") && has.ends_with("missing []"))
                        {
                            wrong.push(format!("{case}, night {night}: the newest backup isn't whole"));
                        }
                    }
                }
                let told_it = said.as_ref().is_ok_and(|s| s.contains("older backups are damaged") && s.contains("keep the old one"));
                if said.is_err() || (night == 1 && told_it == (name == "james/f1.bin")) || format!("{said:?}").contains("deleted") {
                    wrong.push(format!("{case}, night {night}: said {said:?}"));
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

/// When the new backup itself lacks a folder, it isn't called made: it says it is damaged, which
/// folder isn't in it, and no older backup goes. The night after, the folder is in it again.
/// (Here the settings don't know who made the backups, so the bad list isn't looked for in time.)
#[test]
fn a_new_backup_that_lacks_a_folder_says_so() {
    let fx = three("c718-new-lacks");
    let key = load(&fx.base)["key"].as_str().unwrap().to_string();
    std::fs::create_dir_all(fx.root.join("james/keep")).unwrap();
    std::fs::write(fx.root.join("james/keep/k.txt"), "kept").unwrap();
    dated(&fx.to, &key, &fx.root, -1);
    update(&fx.base, |s| {
        s.insert("made".into(), json!([]));
    })
    .unwrap();
    damage(&fx, &ids(&fx)[0], "james/keep", false);
    let n = ids(&fx).len();
    assert_eq!(run_one(&fx.base, &fx.root), Err(NEW_DAMAGED.to_string()));
    let l = list(&fx.base).unwrap();
    assert_eq!((l.len(), &l[0]["damaged"]["files"]), (n + 1, &json!(["james/keep"])));
    let said = run_one(&fx.base, &fx.root).unwrap();
    assert!(said.starts_with("Backed up"), "{said}");
    let l = list(&fx.base).unwrap();
    assert!(l[0]["damaged"].is_null() && l[1]["damaged"].is_object(), "{l:?}");
    assert_eq!(restore_skipping(&fx.base, &ids(&fx)[0], "james", &fx.base.join("back"), &|_| None), Ok((4, vec![], 0)));
    // Bad again, and again: each time another way of writing them, so an old name doesn't come back.
    for again in 0..2 {
        damage(&fx, &ids(&fx)[0], "james/keep", false);
        run_one(&fx.base, &fx.root).unwrap();
        let dest = fx.base.join(format!("again{again}"));
        assert_eq!(restore_skipping(&fx.base, &ids(&fx)[0], "james", &dest, &|_| None), Ok((4, vec![], 0)), "{again}");
    }
}
