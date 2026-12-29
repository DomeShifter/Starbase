//! Card 348 H5: the quick finder still opens, runs a command and closes from its place in `SearchState`.

use super::View;
use super::driver::{Driver, FakeServer};

/// Card 540: Alt+/ doesn't open the menu search on top of the About window.
#[test]
fn no_menu_search_over_the_about_window() {
    let s = FakeServer::new();
    let mut d = Driver::drive(&s);
    starbase_design::about::open(&d.h.ctx);
    d.frames(1);
    d.h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Slash);
    d.frames(3);
    assert!(!d.home().finder.palette.is_open());
}

#[test]
fn kittest_search_palette_opens_runs_a_command_and_escape_closes_it() {
    let s = FakeServer::new();
    let mut d = Driver::drive(&s);
    let open = |d: &mut Driver| {
        assert!(!d.home().finder.palette.is_open(), "closed before Alt+/");
        d.h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Slash);
        d.frames(3);
        assert!(d.home().finder.palette.is_open(), "Alt+/ opens it");
    };
    open(&mut d);
    d.key(egui::Key::Escape);
    d.frames(2);
    assert!(!d.home().finder.palette.is_open(), "Escape closes it");
    assert!(d.home().view != Some(View::Starred));
    open(&mut d);
    d.type_text("starred");
    d.frames(2);
    d.key(egui::Key::Enter);
    d.frames(2);
    assert!(d.home().view == Some(View::Starred), "Enter runs the command that was typed");
    assert!(!d.home().finder.palette.is_open(), "and closes it");
    assert!(d.home().finder.search.is_empty(), "the words typed there never reach the search box");
}

/// Card 693 PR 7: the look inside the files, part by part.
mod inside_files {
    use serde_json::{Value, json};

    use super::*;
    use crate::home::driver::Reply;
    use crate::house;
    use crate::store::Method;

    const URL: &str = "api/content-search";
    const NOTHING: &str = "Nothing matches";
    const LOOKING: &str = "Looking inside your files";
    const STILL: &str = "Still looking inside files";
    const FAILED: &str = "look inside";

    /// ada's Drive with `names`, their ids "f0", "f1"…; every look inside the files waits for its answer.
    fn drive(names: &[&str]) -> Driver {
        let s = FakeServer::new();
        let file = |(i, name): (usize, &&str)| json!({"changed_by": "ada", "folder": "ada", "id": format!("f{i}"), "modified": 1796921719, "name": name, "owner": "ada", "role": "owner", "shared": false, "size": 4, "starred": false, "version": "18eff2c8a4eef00b-4"});
        s.on(
            Method::Get,
            "api/files",
            json!({"admin": true, "extra_folders": [], "files": names.iter().enumerate().map(file).collect::<Vec<_>>(), "folder_info": {},
                "folders": ["ada"], "moving": {}, "people": [], "shared": {"files": [], "folders": [], "roles": {}}, "space": "ada"}),
        );
        s.on_fn(Method::Get, URL, |_| Reply::Hold);
        Driver::drive(&s)
    }

    /// `words` in the search box, and the typing over.
    fn look_for(d: &mut Driver, words: &str) {
        d.home_mut().finder.search = words.into();
        d.frames(1);
        d.home_mut().typed.1 = -1e9;
        d.frames(2);
    }

    /// (words, after) of every question so far.
    fn asked(d: &Driver) -> Vec<(String, String)> {
        d.server.sent(Method::Get, URL).iter().map(|r| (r.query("q").unwrap(), r.query("after").unwrap_or_default())).collect()
    }

    /// Whether the file is among the results (names are painted: the target of its tile says it).
    fn listed(d: &Driver, name: &str) -> bool {
        let stem = name.rsplit_once('.').unwrap().0;
        [name, stem].iter().any(|n| house::targets(&d.h.ctx).get(format!("item:{n}")).is_some())
    }

    fn answer(d: &mut Driver, status: u16, body: Value) {
        assert_eq!(d.server.answer_held(URL, |_| Reply::Json(status, body.clone())), 1, "one question is out");
        d.frames(3);
    }

    fn hit(id: &str) -> Value {
        json!([{"id": id, "snippet": format!("words in {id}")}])
    }

    fn pair(words: &str, after: &str) -> (String, String) {
        (words.into(), after.into())
    }

    #[test]
    fn nothing_matches_is_said_after_the_last_part_only() {
        let mut d = drive(&["a.txt", "b.txt"]);
        d.home_mut().finder.search = "kangaroo".into();
        d.frames(1);
        let still_looking = |d: &Driver| {
            d.expect_text(LOOKING);
            d.expect_no_text(NOTHING);
        };
        still_looking(&d);
        look_for(&mut d, "kangaroo");
        still_looking(&d);
        answer(&mut d, 200, json!({"hits": [], "next": "f0"}));
        still_looking(&d);
        assert_eq!(asked(&d), [pair("kangaroo", ""), pair("kangaroo", "f0")], "it goes on where the part ended");
        answer(&mut d, 200, json!({"hits": []}));
        d.expect_text(NOTHING);
        d.expect_no_text(LOOKING);
        assert_eq!(asked(&d).len(), 2, "that was all");
    }

    #[test]
    fn hits_show_as_they_come() {
        let mut d = drive(&["a.txt", "b.txt"]);
        look_for(&mut d, "kangaroo");
        answer(&mut d, 200, json!({"hits": hit("f0"), "next": "f0"}));
        assert!(listed(&d, "a.txt"));
        d.expect_text(STILL);
        answer(&mut d, 200, json!({"hits": hit("f1")}));
        assert!(listed(&d, "a.txt"));
        assert!(listed(&d, "b.txt"));
        d.expect_no_text(STILL);
    }

    /// A server from before the parts gives everything at once, without `next`.
    #[test]
    fn a_server_without_parts_is_done_after_one_answer() {
        let mut d = drive(&["a.txt"]);
        look_for(&mut d, "kangaroo");
        answer(&mut d, 200, json!({"hits": hit("f0")}));
        assert!(listed(&d, "a.txt"));
        d.expect_no_text(STILL);
        assert_eq!(asked(&d).len(), 1);
    }

    #[test]
    fn one_question_at_a_time_and_then_the_newest_words() {
        let mut d = drive(&["a.txt", "b.txt"]);
        for words in ["kang", "kanga", "kangaroo"] {
            look_for(&mut d, words);
        }
        assert_eq!(asked(&d), [pair("kang", "")]);
        answer(&mut d, 200, json!({"hits": hit("f0"), "next": "f0"}));
        assert!(!listed(&d, "a.txt"));
        d.expect_no_text(NOTHING);
        assert_eq!(asked(&d), [pair("kang", ""), pair("kangaroo", "")], "the words between are never sent");
        answer(&mut d, 200, json!({"hits": hit("f1")}));
        assert!(listed(&d, "b.txt"));
        assert!(!listed(&d, "a.txt"));
    }

    /// The answer came while other words stood there for a moment: it is asked for again, not waited for.
    #[test]
    fn words_that_come_back_are_looked_for_to_the_end() {
        let mut d = drive(&["a.txt"]);
        look_for(&mut d, "kangaroo");
        d.home_mut().finder.search = "kangaroos".into();
        d.frames(1);
        answer(&mut d, 200, json!({"hits": hit("f0")}));
        look_for(&mut d, "kangaroo");
        answer(&mut d, 200, json!({"hits": hit("f0")}));
        assert!(listed(&d, "a.txt"));
        d.expect_no_text(STILL);
    }

    /// The box emptied and the same words typed again: the second part of the first look is not taken for the
    /// first part of the new one.
    #[test]
    fn a_late_part_of_an_earlier_look_for_the_same_words_is_dropped() {
        let mut d = drive(&["a.txt", "b.txt"]);
        look_for(&mut d, "kangaroo");
        answer(&mut d, 200, json!({"hits": hit("f0"), "next": "f0"}));
        d.home_mut().finder.search.clear();
        d.frames(2);
        look_for(&mut d, "kangaroo");
        answer(&mut d, 200, json!({"hits": []}));
        d.expect_text(LOOKING);
        d.expect_no_text(NOTHING);
        assert_eq!(asked(&d).last(), Some(&pair("kangaroo", "")));
        answer(&mut d, 200, json!({"hits": hit("f0")}));
        assert!(listed(&d, "a.txt"));
    }

    #[test]
    fn a_failed_part_says_so_and_try_again_goes_on_there() {
        for answered in [(500, json!({"error": "server error"})), (200, json!("a page of something else"))] {
            let mut d = drive(&["a.txt", "b.txt"]);
            look_for(&mut d, "kangaroo");
            answer(&mut d, 200, json!({"hits": [], "next": "f0"}));
            answer(&mut d, answered.0, answered.1);
            d.expect_text(FAILED);
            d.expect_no_text(NOTHING);
            d.frames(5);
            assert_eq!(asked(&d).len(), 2, "it does not ask again by itself");
            d.click("Try again");
            d.frames(2);
            assert_eq!(asked(&d)[2], pair("kangaroo", "f0"));
            d.expect_text(LOOKING);
            answer(&mut d, 200, json!({"hits": hit("f1")}));
            assert!(listed(&d, "b.txt"));
            d.expect_no_text(FAILED);
        }
    }

    #[test]
    fn a_failure_under_results_says_so_too() {
        let mut d = drive(&["a.txt", "kangaroo.txt"]);
        look_for(&mut d, "kangaroo");
        assert!(listed(&d, "kangaroo.txt"));
        d.expect_text(STILL);
        answer(&mut d, 500, json!({"error": "server error"}));
        assert!(listed(&d, "kangaroo.txt"));
        d.expect_text(FAILED);
        let at = house::targets(&d.h.ctx);
        let y = |t: &str| at[t][1].as_f64().unwrap();
        assert!((y("home:search_inside") - y("home:search_again")).abs() < 1.5, "the words and the button stand in one line: {at}");
        d.click("Try again");
        d.frames(2);
        answer(&mut d, 200, json!({"hits": hit("f0")}));
        assert!(listed(&d, "a.txt"));
        d.expect_no_text(FAILED);
    }

    #[test]
    fn files_that_could_not_be_read_are_never_nothing_matches() {
        let mut d = drive(&["a.txt", "b.txt"]);
        look_for(&mut d, "kangaroo");
        answer(&mut d, 200, json!({"hits": [], "next": "f0", "unread": 1}));
        d.expect_text(LOOKING);
        answer(&mut d, 200, json!({"hits": [], "unread": 1}));
        d.expect_text("look inside 2 of your files");
        d.expect_no_text(NOTHING);
        d.click("Try again");
        d.frames(2);
        assert_eq!(asked(&d).last(), Some(&pair("kangaroo", "")), "all of them again");
        answer(&mut d, 200, json!({"hits": []}));
        d.expect_text(NOTHING);
    }

    /// More matches than a page shows: it stops asking, and goes on when a filter leaves fewer.
    #[test]
    fn it_stops_when_the_page_is_full_and_goes_on_for_a_filter() {
        let names: Vec<String> = (0..super::super::SEARCH_SHOWN + 5).map(|n| format!("kangaroo {n:03}.txt")).chain(["plan.docx".into()]).collect();
        let last = format!("f{}", names.len() - 1);
        let mut d = drive(&names.iter().map(String::as_str).collect::<Vec<_>>());
        look_for(&mut d, "kangaroo");
        answer(&mut d, 200, json!({"hits": [], "next": "f0"}));
        d.frames(5);
        assert_eq!(asked(&d).len(), 1);
        assert_eq!(d.home().inside().name(), "enough");
        d.home_mut().filters.kind = Some(crate::home::filters::kind_of("plan.docx"));
        d.frames(3);
        d.expect_no_text(NOTHING);
        assert_eq!(asked(&d).len(), 2, "the page has room now");
        answer(&mut d, 200, json!({"hits": hit(&last)}));
        assert!(listed(&d, "plan.docx"));
    }

    /// Words changed, answers late or failed, parts of any size, in any order (seeded): never two questions at
    /// once, never "Nothing matches" while there is something, and at rest every hit is there.
    #[test]
    fn whatever_the_order_it_ends_with_every_hit() {
        const FILES: usize = 12;
        const WORDS: [&str; 4] = ["kangaroo", "wombat", "platypus", "nowhere"];
        // Which files hold which words; "nowhere" is in none.
        let holds = |word: &str, f: usize| WORDS.iter().position(|w| *w == word).is_some_and(|w| w < 3 && f % (w + 2) == 0);
        // Ids in the server's order, as text.
        let names: Vec<String> = (0..FILES).map(|n| format!("{n}.txt")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut order: Vec<usize> = (0..FILES).collect();
        order.sort_by_key(|n| format!("f{n}"));
        for seed in 1..=40u64 {
            let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut roll = move |n: u64| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x % n
            };
            let mut d = drive(&names);
            let reply = |r: &crate::home::driver::Req, size: usize, fail: bool| {
                if fail {
                    return Reply::Json(500, json!({"error": "server error"}));
                }
                let (word, after) = (r.query("q").unwrap(), r.query("after").unwrap());
                let left: Vec<usize> = order.iter().copied().filter(|n| format!("f{n}") > after).collect();
                let part = &left[..size.min(left.len())];
                let hits: Vec<Value> = part.iter().filter(|n| holds(&word, **n)).map(|n| json!({"id": format!("f{n}"), "snippet": word})).collect();
                let mut v = json!({"hits": hits});
                if part.len() < left.len() {
                    v["next"] = json!(format!("f{}", part.last().unwrap()));
                }
                Reply::Json(200, v)
            };
            let check = |d: &Driver, what: &str| {
                let word = d.home().finder.search.clone();
                let some = (0..FILES).any(|n| holds(&word, n));
                assert!(!(some && d.count_text(NOTHING) > 0), "seed {seed}, {what}: {word:?} is there");
            };
            for step in 0..40 {
                match roll(6) {
                    0 => d.home_mut().finder.search = WORDS[roll(4) as usize].into(),
                    1 => look_for(&mut d, WORDS[roll(4) as usize]),
                    2 => d.home_mut().finder.search.clear(),
                    3 if d.count_text("Try again") == 1 => d.click("Try again"),
                    _ => {
                        let (size, fail) = (1 + roll(5) as usize, roll(5) == 0);
                        assert!(d.server.answer_held(URL, |r| reply(r, size, fail)) <= 1, "seed {seed}, step {step}: two questions at once");
                    }
                }
                d.frames(1 + roll(2) as usize);
                check(&d, &format!("step {step}"));
            }
            let word = WORDS[roll(4) as usize];
            look_for(&mut d, word);
            for _ in 0..40 {
                if d.count_text("Try again") == 1 {
                    d.click("Try again");
                }
                d.server.answer_held(URL, |r| reply(r, 5, false));
                d.frames(2);
                check(&d, "at the end");
            }
            assert_eq!(d.home().inside().name(), "done", "seed {seed}: {word}");
            let mut found: Vec<&String> = d.home().finder.found.keys().collect();
            found.sort();
            let want: Vec<String> = order.iter().filter(|n| holds(word, **n)).map(|n| format!("f{n}")).collect();
            assert_eq!(found, want.iter().collect::<Vec<_>>(), "seed {seed}: {word}");
            assert_eq!(d.count_text(NOTHING) > 0, want.is_empty(), "seed {seed}: {word}");
        }
    }
}
