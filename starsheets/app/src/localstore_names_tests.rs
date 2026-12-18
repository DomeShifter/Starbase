//! Card 340 slice 1: this computer's own files name a new file exactly as the server does
//! (`starbase_templates::names`): same refusals, same words, same endings. Old long names stay.

use std::fs;
use std::path::{Path, PathBuf};

use starbase_templates::names;

use crate::localstore::answer;
use crate::store::{Method, enc};

fn temp(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("s340a-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn new(root: &Path, kind: &str, name: &str, n: usize) -> (u16, serde_json::Value) {
    let url = format!("api/new?kind={kind}&name={}&folder=&token=t{n}", enc(name));
    let (s, b) = answer(root, &root.join(".data"), Method::Post, &url, None).unwrap();
    (s, serde_json::from_slice(&b).unwrap_or_default())
}

#[test]
fn a_new_name_is_refused_with_the_servers_words() {
    let root = temp("words");
    let long = "x".repeat(names::MAX_NAME + 1);
    let accents = "é".repeat(names::MAX_BYTES / 2 + 1);
    for (i, name) in ["", "a/b", "a\\b", long.as_str(), accents.as_str()].into_iter().enumerate() {
        let want = names::problem(name).unwrap();
        let (s, v) = new(&root, "doc", name, i);
        assert_eq!((s, v["error"].as_str()), (400, Some(want)), "{name:.20?}");
    }
    let made = fs::read_dir(&root).unwrap().filter_map(Result::ok).filter(|e| !e.file_name().to_string_lossy().starts_with('.')).count();
    assert_eq!(made, 0, "nothing was made");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_limit_edge_and_every_ending_match_the_table() {
    let root = temp("edge");
    let (s, _) = new(&root, "doc", &"x".repeat(names::MAX_NAME), 0);
    assert_eq!(s, 201, "200 characters fit");
    for (i, kind) in ["doc", "sheet", "slides", "board"].into_iter().enumerate() {
        let (s, v) = new(&root, kind, "Parity", i + 1);
        let want = format!("Parity{}", names::ending(kind).unwrap());
        assert_eq!((s, v["name"].as_str()), (201, Some(want.as_str())), "{kind}");
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn an_old_long_name_still_lists_and_new_names_beside_it_work() {
    let root = temp("old");
    let old = format!("{}.docx", "o".repeat(230));
    fs::write(root.join(&old), b"x").unwrap();
    let (s, b) = answer(&root, &root.join(".data"), Method::Get, "api/files", None).unwrap();
    assert_eq!(s, 200);
    assert!(String::from_utf8_lossy(&b).contains(&old), "listed");
    assert_eq!(new(&root, "doc", "Next", 0).0, 201);
    let _ = fs::remove_dir_all(&root);
}
