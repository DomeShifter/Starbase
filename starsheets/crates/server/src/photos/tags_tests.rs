//! AI tags: the tables, the settings, the cut-off and the model registry entries. None of these
//! need the model files (they run in CI).

use super::index::Index;
use super::ml::{self, Purpose};
use super::tags::{self, FINGERPRINT_LEN, MAX_TAGS, TAG_CUTOFF, TAGS_VERSION};

fn index() -> Index {
    let dir = std::env::temp_dir().join(format!("starbase-tags-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    Index::open(&dir.join("index.sqlite")).unwrap()
}

/// A fingerprint whose numbers are told apart by `seed`.
fn print(seed: f32) -> Vec<f32> {
    (0..FINGERPRINT_LEN).map(|i| seed + i as f32 / 1000.0).collect()
}

fn t(v: &[(&str, f32)]) -> Vec<(String, f32)> {
    v.iter().map(|(w, s)| (w.to_string(), *s)).collect()
}

#[test]
fn the_cut_off_is_the_measured_one() {
    // Tune these on more pictures; a change must also raise TAGS_VERSION (pictures tagged again).
    assert_eq!((TAG_CUTOFF, MAX_TAGS, TAGS_VERSION), (0.10, 5, 1));
}

#[test]
fn pick_keeps_the_best_over_the_cut_off() {
    let scores = [
        ("tree", 0.09),
        ("dog", 0.14),
        ("beach", 0.10),
        ("sea", 0.12),
        ("sand", 0.11),
        ("sky", 0.105),
        ("ball", 0.13),
        ("nan", f32::NAN),
        ("cat", 0.0999),
    ];
    let got = tags::pick(&scores);
    let words: Vec<&str> = got.iter().map(|(w, _)| w.as_str()).collect();
    assert_eq!(words, ["dog", "ball", "sea", "sand", "sky"], "best first, at most MAX_TAGS, none under the cut-off");
    // Exactly at the cut-off is kept; nothing over it gives no tags at all.
    assert_eq!(tags::pick(&[("beach", TAG_CUTOFF), ("tree", 0.09)]), t(&[("beach", TAG_CUTOFF)]));
    assert!(tags::pick(&[("tree", 0.09)]).is_empty());
    // Equal scores come out in the same order every time.
    assert_eq!(tags::pick(&[("b", 0.2), ("a", 0.2)]), t(&[("a", 0.2), ("b", 0.2)]));
}

#[test]
fn a_fresh_index_has_the_tables_and_tags_are_off() {
    let ix = index();
    let v: i64 = ix.conn().query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert!(v >= 8);
    for table in ["ai_tags", "ai_tags_done", "ai_tags_removed", "ai_fingerprints"] {
        let n: i64 = ix.conn().query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1", [table], |r| r.get(0)).unwrap();
        assert_eq!(n, 1, "{table}");
    }
    assert!(!tags::on(&ix), "off until the owner turns it on");
    tags::set_on(&ix, true).unwrap();
    assert!(tags::on(&ix));
    tags::set_on(&ix, false).unwrap();
    assert!(!tags::on(&ix));
}

#[test]
fn an_older_index_gains_the_tables_and_keeps_its_data() {
    let dir = std::env::temp_dir().join(format!("starbase-tags-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("index.sqlite");
    {
        let ix = Index::open(&path).unwrap();
        super::faces::set_setting(&ix, "faces", "on").unwrap();
        ix.conn()
            .execute_batch(
                "DROP TABLE ai_tags; DROP TABLE ai_tags_done; DROP TABLE ai_tags_removed; DROP TABLE ai_fingerprints; ALTER TABLE photos DROP COLUMN labels; PRAGMA user_version = 7;",
            )
            .unwrap();
    }
    let ix = Index::open(&path).unwrap();
    assert_eq!(super::faces::setting(&ix, "faces").as_deref(), Some("on"), "the step up keeps what was there");
    tags::keep(&ix, "t1", "siglip2-standard", &print(0.5), &t(&[("dog", 0.2)])).unwrap();
    assert_eq!(tags::tags_of(&ix, "t1", "siglip2-standard").unwrap().len(), 1);
}

#[test]
fn every_model_choice_is_in_the_registry() {
    assert_eq!(tags::model_name(None), "siglip2-standard", "standard is the default");
    assert_eq!(tags::model_name(Some("nonsense")), "siglip2-standard");
    let ix = index();
    for (size, name) in tags::MODELS {
        assert!(tags::set_model(&ix, size).unwrap());
        assert_eq!(tags::model_name(super::faces::setting(&ix, "ai_tags_model").as_deref()), name);
        let m = ml::model_file(name).unwrap_or_else(|| panic!("{name} is not in the registry"));
        assert_eq!(m.purpose, Purpose::Tags);
        assert!(m.file.ends_with(".onnx") && m.licence == "Apache-2.0");
        // Pinned: an asset of one release of this project, a SHA-256 and a size.
        let g = m.get.as_ref().unwrap();
        assert!(
            g.url.starts_with("https://")
                && g.url.starts_with("https://github.com/DomeShifter/Starbase/releases/download/models-")
                && g.url.ends_with(m.file),
            "{}",
            g.url
        );
        assert!(g.sha256.len() == 64 && g.sha256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert!(g.size > 50_000_000);
    }
    assert!(!tags::set_model(&ix, "huge").unwrap(), "an unknown size is refused");
    assert_eq!(super::faces::setting(&ix, "ai_tags_model").as_deref(), Some("light"), "and changes nothing");
}

#[test]
fn registry_files_and_purposes() {
    // No two entries save to the same file, and each belongs to one feature.
    let mut files: Vec<&str> = ml::REGISTRY.iter().map(|(_, m)| m.file).collect();
    files.sort_unstable();
    files.dedup();
    assert_eq!(files.len(), ml::REGISTRY.len());
    let of = |p: Purpose| -> Vec<&str> { ml::REGISTRY.iter().filter(|(_, m)| m.purpose == p).map(|(n, _)| *n).collect() };
    assert_eq!(of(Purpose::Faces), ["yunet", "auraface", "sface"]);
    assert_eq!(of(Purpose::Tags), ["siglip2-standard", "siglip2-light"]);
    assert_eq!(of(Purpose::Describe), ["siglip2-text", "siglip2-tokenizer"]);
}

#[test]
fn keep_stores_the_fingerprint_and_tags_per_model() {
    let ix = index();
    let (full, light) = ("siglip2-standard", "siglip2-light");
    assert_eq!(tags::done(&ix, "t1", full).unwrap(), None);
    tags::keep(&ix, "t1", full, &print(0.25), &t(&[("beach", 0.11), ("dog", 0.14)])).unwrap();
    assert_eq!(tags::done(&ix, "t1", full).unwrap(), Some(TAGS_VERSION));
    assert_eq!(tags::tags_of(&ix, "t1", full).unwrap(), t(&[("dog", 0.14), ("beach", 0.11)]), "best first");
    // The fingerprint comes back exactly (full 4-byte numbers), 3,072 bytes in the index.
    assert_eq!(tags::fingerprint(&ix, "t1", full).unwrap().unwrap(), print(0.25));
    let bytes: i64 = ix.conn().query_row("SELECT LENGTH(emb) FROM ai_fingerprints WHERE thumb = 't1'", [], |r| r.get(0)).unwrap();
    assert_eq!(bytes, 3072);
    // Another model's results sit beside, not on top.
    tags::keep(&ix, "t1", light, &print(0.75), &t(&[("sand", 0.12)])).unwrap();
    assert_eq!(tags::tags_of(&ix, "t1", full).unwrap().len(), 2);
    assert_eq!(tags::tags_of(&ix, "t1", light).unwrap(), t(&[("sand", 0.12)]));
    assert_eq!(tags::fingerprint(&ix, "t1", full).unwrap().unwrap(), print(0.25));
    // Looked at again: that model's tags and fingerprint are replaced, not added to.
    tags::keep(&ix, "t1", full, &print(0.5), &t(&[("sea", 0.13)])).unwrap();
    assert_eq!(tags::tags_of(&ix, "t1", full).unwrap(), t(&[("sea", 0.13)]));
    assert_eq!(tags::fingerprint(&ix, "t1", full).unwrap().unwrap(), print(0.5));
    // A picture with nothing over the cut-off is still done, with its fingerprint.
    tags::keep(&ix, "t2", full, &print(0.1), &[]).unwrap();
    assert_eq!(tags::done(&ix, "t2", full).unwrap(), Some(TAGS_VERSION));
    assert!(tags::tags_of(&ix, "t2", full).unwrap().is_empty());
    assert!(tags::fingerprint(&ix, "t2", full).unwrap().is_some());
    assert_eq!(tags::fingerprint(&ix, "t3", full).unwrap(), None);
}

#[test]
fn a_wrong_size_fingerprint_stores_nothing() {
    let ix = index();
    assert!(tags::keep(&ix, "t1", "siglip2-standard", &[0.5; 16], &t(&[("dog", 0.2)])).is_err());
    assert_eq!(tags::done(&ix, "t1", "siglip2-standard").unwrap(), None);
    assert!(tags::tags_of(&ix, "t1", "siglip2-standard").unwrap().is_empty());
}

#[test]
fn a_removed_tag_never_comes_back() {
    let ix = index();
    let (full, light) = ("siglip2-standard", "siglip2-light");
    tags::keep(&ix, "t1", full, &print(0.25), &t(&[("dog", 0.14), ("pepper", 0.12)])).unwrap();
    tags::keep(&ix, "t1", light, &print(0.75), &t(&[("pepper", 0.11)])).unwrap();
    tags::keep(&ix, "t2", full, &print(0.5), &t(&[("pepper", 0.2)])).unwrap();
    tags::remove(&ix, "t1", "pepper").unwrap();
    tags::remove(&ix, "t1", "pepper").unwrap();
    assert_eq!(tags::tags_of(&ix, "t1", full).unwrap(), t(&[("dog", 0.14)]));
    assert!(tags::tags_of(&ix, "t1", light).unwrap().is_empty(), "gone for every model");
    assert_eq!(tags::tags_of(&ix, "t2", full).unwrap(), t(&[("pepper", 0.2)]), "only on that picture");
    // A re-scan, a re-tag from the stored fingerprint and the other model all leave it out.
    tags::keep(&ix, "t1", full, &print(0.25), &t(&[("dog", 0.14), ("pepper", 0.12)])).unwrap();
    tags::retag(&ix, "t1", light, &t(&[("pepper", 0.11), ("cat", 0.1)])).unwrap();
    assert_eq!(tags::tags_of(&ix, "t1", full).unwrap(), t(&[("dog", 0.14)]));
    assert_eq!(tags::tags_of(&ix, "t1", light).unwrap(), t(&[("cat", 0.1)]));
    assert_eq!(tags::fingerprint(&ix, "t1", light).unwrap().unwrap(), print(0.75), "a re-tag keeps the fingerprint");
}
