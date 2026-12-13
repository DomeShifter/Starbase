//! Card 319 S7a: Look-alikes words and versions on screen (spec table B). Every string is found
//! by its label; one grep test keeps the old words ("Stays", "Left:", "Will be kept", "Why kept")
//! out of the Look-alikes code. Scenes are the S6a/S6b ones (lookalike_v3_tests.rs).
use super::header_tests::{page, reply};
use super::v3_tests::{A, B, C, D, scene};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value as Json, json};

/// Scene A with version numbers as the server sends them (0-based: A/B = version 1 on screen,
/// C/D = version 2), version 2's best named, and version 2 a crop.
fn versions(g: &mut Json) {
    scene(g);
    let photos = g["photos"].as_array_mut().unwrap();
    for (k, (v, best)) in [(0, A), (0, A), (1, C), (1, C)].iter().enumerate() {
        photos[k]["v3"]["version"] = (*v).into();
        photos[k]["v3"]["version_best"] = (*best).into();
    }
    for k in [2, 3] {
        photos[k]["version"]["kind"] = "changed".into();
        photos[k]["version"]["change"] = "cropped".into();
    }
}

fn count(h: &egui_kittest::Harness<'static, super::super::PhotoMode>, label: &str) -> usize {
    h.query_all_by_label(label).count()
}

#[test]
fn kittest_v3_words_version_labels_rule_line_and_no_kind_line() {
    let h = page(&reply(versions));
    assert_eq!(count(&h, "Version 1 \u{b7} Original colours"), 1, "the first version, once");
    assert_eq!(count(&h, "Version 2 \u{b7} Cropped"), 1, "the second version, once");
    assert_eq!(count(&h, "Each version keeps its best copy. A copy that adds a date, place or camera is kept too."), 1, "the rule line");
    assert!(h.query_by_label_contains("Best of").is_none() && h.query_by_label_contains("Same picture").is_none(), "the per-tile kind line is gone");
    assert!(h.query_by_label_contains("Saved again").is_none() && h.query_by_label_contains("Changed:").is_none());
    assert!(
        h.query_by_label("Keep 2 files").is_some() && h.query_by_label("Bin 5 files").is_some() && h.query_by_label("= 7 files").is_some(),
        "tally"
    );
    assert!(h.query_by_label("Keep 2 files, bin 5").is_some(), "button");
    assert!(h.query_by_label("Goes to the Bin. You can restore it.").is_some(), "button sub-line");
    assert_eq!(count(&h, "Why binned:"), 1, "chips label");
}

#[test]
fn kittest_v3_words_a_split_version_repeats_its_label_with_continued() {
    // Columns shown A, C, B, D: version 1 is split by version 2.
    let mut h = page(&reply(versions));
    let g = &h.state().dups.look.groups[0];
    let labels = g.version_labels(&[0, 2, 1, 3]);
    assert_eq!(labels[0].as_deref(), Some("Version 1 \u{b7} Original colours"));
    assert_eq!(labels[2].as_deref(), Some("Version 2 \u{b7} Cropped"));
    assert_eq!(labels[1].as_deref(), Some("Version 1 \u{b7} Original colours (continued)"));
    assert_eq!(labels[3].as_deref(), Some("Version 2 \u{b7} Cropped (continued)"));
    h.run_steps(1);
}

#[test]
fn kittest_v3_wrap_a_version_that_wraps_onto_the_next_row_says_continued() {
    // Columns A, B (version 1) then C, D (version 2), one to a row: B and D start a row inside the
    // version the row above ended with, so each repeats its version's label with "(continued)".
    let mut h = page(&reply(versions));
    let g = &h.state().dups.look.groups[0];
    let l = g.version_labels_wrapped(&[0, 1, 2, 3], 1);
    assert_eq!(l[0].as_deref(), Some("Version 1 \u{b7} Original colours"));
    assert_eq!(l[1].as_deref(), Some("Version 1 \u{b7} Original colours (continued)"));
    assert_eq!(l[2].as_deref(), Some("Version 2 \u{b7} Cropped"));
    assert_eq!(l[3].as_deref(), Some("Version 2 \u{b7} Cropped (continued)"));
    // Two to a row: each version fills its own row, nothing is continued.
    let l = g.version_labels_wrapped(&[0, 1, 2, 3], 2);
    assert!(l[1].is_none() && l[3].is_none(), "{l:?}");
    h.run_steps(1);
}

#[test]
fn kittest_v3_words_kept_binned_and_override_reasons() {
    let mut h = page(&reply(|g| {
        versions(g);
        // C is a lesser copy kept because it adds the date and place; D has nothing to add.
        g["photos"][2]["v3"]["version_best"] = "other".into();
        g["photos"][2]["v3"]["default_reason"] = "moves:date+place".into();
        g["photos"][2]["v3"]["default"] = "keep".into();
    }));
    assert!(count(&h, "Biggest picture") >= 1, "best copy: what it won");
    assert!(h.query_by_label("No people tags").is_some(), "binned reason, no prefix");
    assert!(h.query_by_label("Smaller picture").is_some());
    assert!(h.query_by_label("Adds date and place").is_some(), "a kept copy that adds details");
    assert!(h.query_by_label_contains("Why kept").is_none() && h.query_by_label_contains("Why it stays").is_none());
    // Override words: untick D (chose Keep), tick A's version-2 best C (chose Bin).
    h.get_by_label_contains("Bin this copy (3 files)").click();
    h.run_steps(3);
    assert!(h.query_by_label("You chose Keep").is_some());
    h.get_by_label_contains("Bin this copy (1 file): c.jpg").click();
    h.run_steps(3);
    assert!(h.query_by_label("You chose Bin").is_some());
    assert!(h.query_by_label("Keep \u{b7} 3 files").is_some() && h.query_by_label("Bin \u{b7} 1 file").is_some(), "verdict words");
}

#[test]
fn kittest_v3_words_adds_one_field_says_the_field() {
    let h = page(&reply(|g| {
        versions(g);
        g["photos"][2]["v3"]["default_reason"] = "moves:camera".into();
        g["photos"][2]["v3"]["default"] = "keep".into();
        g["photos"][2]["v3"]["version_best"] = "other".into();
    }));
    assert!(h.query_by_label("Adds the camera").is_some());
}

#[test]
fn kittest_v3_words_hard_keeps_and_partial_lines() {
    for (hard, text) in [
        ("reading", "Still reading its details"),
        ("not_compared", "Not compared yet"),
        ("shared", "Shared with you, so it is kept"),
        ("unchecked", "Couldn't check its edits, so it's kept"),
    ] {
        let h = page(&reply(|g| {
            versions(g);
            g["photos"][3]["v3"]["default"] = "hard".into();
            g["photos"][3]["v3"]["hard"] = hard.into();
        }));
        assert!(h.query_by_label(text).is_some(), "hard keep {hard}: {text}");
    }
    // Ben's file inside a binned column: the partial line names him; a shared one says shared.
    for (stay, owner, text) in
        [("theirs", Some("Ben"), "1 file is Ben's, so it is kept"), ("shared", None, "1 file is shared with you, so it is kept")]
    {
        let h = page(&reply(|g| {
            versions(g);
            let p = &mut g["photos"][3];
            p["copies"] = json!([D[1]]);
            p["version"]["files"][2]["bucket"] = "stay".into();
            p["version"]["files"][2]["stay"] = stay.into();
            p["version"]["files"][2]["owner"] = owner.map_or(Json::Null, Into::into);
        }));
        assert!(h.query_by_label(text).is_some(), "{text}");
        assert!(h.query_by_label("Bin \u{b7} 2 of 3 files").is_some());
    }
}

#[test]
fn kittest_v3_words_moment_tile_and_tick_words() {
    let h = page(&reply(|g| {
        versions(g);
        g["kind_id"] = "moment".into();
        g["photos"][3]["why_not"] = "Kept unless you tick it".into();
        g["photos"][3]["ticked"] = false.into();
        g["photos"][3]["v3"]["default"] = "moment".into();
        g["photos"][3]["v3"]["moment"] = true.into();
    }));
    assert!(h.query_by_label("Kept unless you tick it").is_some(), "moment tile");
    assert!(h.query_by_label_contains("Bin this photo (3 files)").is_some(), "moment tick words");
    let h = page(&reply(versions));
    assert!(h.query_by_label_contains("Bin this copy (3 files)").is_some());
}

#[test]
fn kittest_v3_words_last_kept_hover_and_best_copy_hover() {
    let mut h = page(&reply(versions));
    h.ctx.all_styles_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    h.get_by_label_contains("Bin this copy (1 file): c.jpg").click();
    h.run_steps(3);
    assert!(h.get_by_label("Bin this copy (1 file): best.jpg in A").accesskit_node().is_disabled());
    h.get_by_label("Bin this copy (1 file): best.jpg in A").hover();
    h.run_steps(6);
    assert!(h.query_by_label("A group always keeps at least one copy. To bin this one, untick another copy first.").is_some(), "last kept hover");
    assert_eq!(super::super::lookalike_v3::BEST_HOVER, "Keep this copy as its version's best. To keep both, untick \"Bin this copy\" instead.");
    assert_eq!(super::super::lookalikes::SAME_PICTURE_HOVER, "Only the details saved in the file differ. Nothing in the picture is lost.");
    let _ = (B, C);
}

#[test]
fn kittest_v3_words_exact_best_tile_says_keep_one_file() {
    // Exact copies' best tile (not rich, no verdict): "Keep · 1 file" in place of "Will be kept".
    let mut p = super::tests::base(0);
    p.dups.take(super::ALL, &super::tests::exact_page(1, &["A", "B"]));
    let mut h = super::tests::harness(p);
    h.run_steps(3);
    assert!(h.query_by_label("Keep \u{b7} 1 file").is_some(), "the best tile");
    assert!(h.query_by_label_contains("Will be kept").is_none());
}

/// The details line in versions: A and B hold the date and camera, C and D do not.
#[test]
fn kittest_v3_words_details_line_uses_version_wording() {
    let mut p = super::tests::base(1);
    p.dups.look.take(super::ALL, &reply(versions));
    let full = json!({"taken": "2019-06-01T14:03:00", "make": "Canon", "model": "EOS"});
    let copy = |id: &str, d: &Json| json!({"id": id, "folder": "james/X", "d": d});
    let pv = json!({
        "copies": [copy(A, &full), copy(B[0], &full)],
        "all": [copy(A, &full), copy(B[0], &full), copy(C, &json!({})), copy(D[0], &json!({}))],
        "new": {}, "added": [], "etag": "t1", "writable": true
    });
    let g = &mut std::rc::Rc::make_mut(&mut p.dups.look.groups)[0];
    g.preview_for = g.keep_body("").or_else(|| g.v3_keep_body()).map(|b| b.to_string()).unwrap_or_default();
    g.preview = Some(super::super::keepdetails::Preview::parse(&pv));
    let mut h = super::tests::harness(p);
    h.run_steps(3);
    assert!(h.query_by_label("Date and camera: version 1 only. Place: not recorded in any file.").is_some());
    assert!(h.query_by_label_contains("copies only").is_none(), "no count wording once versions are known");
}

/// Strings only: the old words never come back to the Look-alikes code (literals in the page and
/// the server's reasons; comments and test code are not read).
#[test]
fn kittest_v3_words_no_stays_left_or_will_be_kept_in_lookalikes() {
    let files: [(&str, &str); 8] = [
        ("dupcard.rs", include_str!("dupcard.rs")),
        ("lookalikes.rs", include_str!("lookalikes.rs")),
        ("lookalike_v3.rs", include_str!("lookalike_v3.rs")),
        ("keepdetails.rs", include_str!("keepdetails.rs")),
        ("lookalike_route.rs", include_str!("../../../../crates/server/src/photos/lookalike_route.rs")),
        ("keep_merge.rs", include_str!("../../../../crates/server/src/photos/keep_merge.rs")),
        ("lookalike_keep.rs", include_str!("../../../../crates/server/src/photos/lookalike_keep.rs")),
        ("keep_moves.rs", include_str!("../../../../crates/server/src/photos/keep_moves.rs")),
    ];
    let bad = ["Stays", "Stay ", "Stay:", "Left:", "Will be kept", "Why kept", "Why it stays", "Why the others lost"];
    let mut found = Vec::new();
    let mut read = 0;
    for (name, src) in files {
        let body = src.split("#[cfg(test)]").next().unwrap_or(src);
        let code: String = body.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        let code = code.replace("\\\"", "\u{1}");
        for lit in code.split('"').skip(1).step_by(2) {
            read += 1;
            for b in bad {
                if lit.contains(b) {
                    found.push(format!("{name}: {lit:?} has {b:?}"));
                }
            }
        }
    }
    assert!(read > 100, "the scan read {read} string literals: it is not blind");
    assert!(found.is_empty(), "old words found: {found:#?}");
}
