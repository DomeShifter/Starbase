//! Descriptive search (card 144): the off path and the ranking glue, with made-up fingerprints.

use super::describe::{self, CUTOFF, Refused, fingerprints_by_tag, fit_ids, prompt, rank};
use super::faces;
use super::index::Index;
use super::tags::{self, FINGERPRINT_LEN};

fn index() -> Index {
    let dir = std::env::temp_dir().join(format!("starbase-describe-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    Index::open(&dir.join("index.sqlite")).unwrap()
}

/// A fingerprint pointing mostly along axis `i`, a little along `j`.
fn along(i: usize, j: usize, w: f32) -> Vec<f32> {
    let mut v = vec![0.0; FINGERPRINT_LEN];
    v[i] = 1.0;
    v[j] += w;
    v
}

#[test]
fn off_by_default_and_switchable() {
    let ix = index();
    assert!(!describe::on(&ix));
    describe::set_on(&ix, true).unwrap();
    assert!(describe::on(&ix));
    describe::set_on(&ix, false).unwrap();
    assert!(!describe::on(&ix));
    assert_eq!(faces::setting(&ix, "ai_describe").as_deref(), Some("off"));
}

#[test]
fn ranks_best_first_and_cuts_off() {
    let text = along(0, 1, 0.0);
    let pics = vec![
        ("aaaa".to_string(), along(0, 2, 0.5)),           // close
        ("bbbb".to_string(), along(0, 2, 0.1)),           // closest
        ("cccc".to_string(), along(3, 0, 0.01)),          // nearly unrelated: under the cut-off
        ("dddd".to_string(), vec![1.0; 3]),               // wrong length: skipped
        ("eeee".to_string(), vec![0.0; FINGERPRINT_LEN]), // all zero: skipped
    ];
    let got = rank(&text, pics.clone(), CUTOFF, 10);
    let keys: Vec<&str> = got.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["bbbb", "aaaa"], "{got:?}");
    assert!(got[0].1 > got[1].1 && got[1].1 >= CUTOFF);
    // Scaling a fingerprint changes nothing (cosine).
    let scaled: Vec<_> = pics.iter().map(|(k, v)| (k.clone(), v.iter().map(|x| x * 7.0).collect())).collect();
    assert_eq!(rank(&text, scaled, CUTOFF, 10).iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), keys);
    // At most `max`; an empty phrase fingerprint finds nothing.
    assert_eq!(rank(&text, pics.clone(), CUTOFF, 1).len(), 1);
    assert!(rank(&vec![0.0; FINGERPRINT_LEN], pics, CUTOFF, 10).is_empty());
}

#[test]
fn equal_scores_sort_by_key() {
    let text = along(0, 1, 0.0);
    let got = rank(&text, [("b".to_string(), along(0, 1, 0.0)), ("a".to_string(), along(0, 1, 0.0))], CUTOFF, 10);
    assert_eq!(got.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), ["a", "b"]);
}

#[test]
fn fingerprints_found_by_v_prefix_only() {
    let ix = index();
    let model = "siglip2-standard";
    let key = format!("{}{}", "0123456789abcdef", "77".repeat(24));
    tags::keep(&ix, &key, model, &along(5, 6, 0.0), &[]).unwrap();
    tags::keep(&ix, &"f".repeat(64), "siglip2-light", &along(5, 6, 0.0), &[]).unwrap();
    let want = ["0123456789abcdef", "ffffffffffffffff", "not-hex!", ""];
    let got = fingerprints_by_tag(&ix, model, want.iter().copied());
    assert_eq!(got.len(), 1, "only the asked model's picture");
    assert_eq!(got[0].0, "0123456789abcdef");
    assert_eq!(got[0].1.len(), FINGERPRINT_LEN);
}

#[test]
fn prompt_and_token_fitting() {
    assert_eq!(prompt("  Red Car at Night "), "this is a photo of red car at night.");
    let short = fit_ids(vec![10, 11, 1]);
    assert_eq!(short.len(), describe::TEXT_LEN);
    assert_eq!(&short[..4], &[10, 11, 1, 0]);
    let long = fit_ids((2..200).collect());
    assert_eq!(long.len(), describe::TEXT_LEN);
    assert_eq!(long[describe::TEXT_LEN - 1], 1, "the end token stays");
}

#[test]
fn refused_reasons_are_distinct() {
    assert_ne!(Refused::Off, Refused::Bad(String::new()));
}
